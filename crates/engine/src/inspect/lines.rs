//! 문단마다 한 줄로 적은 글과, 모양의 요약. AI가 읽는 꼴이다. 같은 문서를 JSON으로 적으면 네 배쯤 된다.

use super::{contents::Looking, word};
use crate::{
    address::{Address, ObjectAddress},
    alike,
    edit::floats,
    format::{char::CharFormat, json, para::ParaFormat},
    formats::ListFormat,
    heads::Heads,
    marked::{Marks, shape},
    registry::CommandError,
};
use doocom_model::{
    field::FieldKind,
    frame::Extent,
    paragraph::{Control, ControlKind, ListRole, OBJECT, Paragraph},
    position::{ParagraphPath, Position},
    shown::{Shown, blanks, shown},
    style::{CharShapeId, ParaShapeId, StyleId},
    table::{Cell, Table},
};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};

/// 한 번에 적을 글자 수의 어림. 넘으면 끊고 이어 읽을 곳을 말한다.
const ROOM: usize = 16_000;
/// 모양의 요약에서 한 모양이 놓인 곳을 이만큼까지만 적는다.
const PLACES: usize = 6;

/// 한 줄과, 거기 든 문단들
struct Line {
    /// 이어 읽을 때 부르는 말. 첫 문단의 주소다.
    key: String,
    /// 첫 문단이 보이는 쪽
    page: Option<usize>,
    /// 대괄호 안의 주소와 사실들
    head: Vec<String>,
    text: String,
    /// 이 가운데 하나라도 볼 범위에 들면 보이는 줄이다.
    holds: Vec<ParagraphPath>,
    /// 이 줄에 글이 적힌 문단들. 표의 머리 줄과 `c3↓`에는 칸의 글이 없다.
    tells: Vec<ParagraphPath>,
}

struct Writer<'a, 'd> {
    looking: &'a Looking<'d>,
    heads: Heads,
    /// 가장 많은 문단이 쓰는 스타일. 이것은 적지 않는다.
    usual: Option<StyleId>,
    out: Vec<Line>,
}

impl Looking<'_> {
    pub fn lines(&self, read: &mut Vec<ParagraphPath>) -> Result<Value, CommandError> {
        let document = self.document;
        let mut counts: HashMap<StyleId, usize> = HashMap::new();
        for (_, own) in document.every_paragraph() {
            *counts.entry(own.style).or_default() += 1;
        }
        let usual = counts
            .into_iter()
            .max_by_key(|(id, count)| (*count, std::cmp::Reverse(id.0)));
        let mut writer = Writer {
            looking: self,
            heads: Heads::of(document),
            usual: usual.map(|(id, _)| id),
            out: vec![],
        };
        for (section, own) in document.sections.iter().enumerate() {
            writer.list(&ParagraphPath::body(section, 0), &own.paragraphs, None);
        }
        let shown = |line: &Line| {
            line.holds.iter().any(|path| {
                let words = document
                    .paragraph(path)
                    .is_some_and(|own| self.view.has_words(&own.plain_text()));
                words && self.within.holds(path) && self.view.shows(self.places.of_paragraph(path))
            })
        };
        let name = |id: StyleId| document.styles.named.get(id.0 as usize).map(|own| own.name.clone());
        let usual = writer.usual.and_then(name);
        let mut lines: Vec<Line> = writer.out.into_iter().filter(shown).collect();
        let total = lines.len();
        if let Some(cursor) = &self.view.cursor {
            let start = lines.iter().position(|own| own.key == *cursor).ok_or_else(|| {
                CommandError::BadParams(format!(
                    "`{cursor}`에서 이어 읽을 것이 없다. 앞 결과의 next를 그대로 주고, 범위도 그때와 같게 준다"
                ))
            })?;
            lines.drain(..start);
        }
        let limit = self.view.limit.unwrap_or(usize::MAX);
        let mut room = ROOM;
        let mut count = 0;
        while count < lines.len().min(limit) {
            let head = lines[count]
                .head
                .iter()
                .map(|own| own.chars().count() + 3)
                .sum::<usize>();
            let size = head + lines[count].text.chars().count();
            // 한 줄이 아무리 길어도 하나는 적는다. 아니면 이어 읽어도 나아가지 못한다.
            if count > 0 && size > room {
                break;
            }
            room = room.saturating_sub(size);
            count += 1;
        }
        let next = lines.get(count).map(|own| own.key.clone());
        read.extend(lines[..count].iter().flat_map(|own| own.tells.iter().cloned()));
        // 쪽은 앞줄과 다를 때만 적는다. 첫 줄에는 늘 적는다.
        let mut now = None;
        let lines = lines.into_iter().take(count).map(|mut own| {
            if let Some(page) = own.page.filter(|page| now != Some(*page)) {
                now = Some(page);
                own.head.insert(1, format!("{page}쪽"));
            }
            // 끝의 빈칸은 서명란처럼 문서의 글이다. 돌려줄 때 지워지지 않게 그대로 둔다.
            let space = if own.text.is_empty() { "" } else { " " };
            format!("[{}]{space}{}", own.head.join(" · "), own.text)
        });
        let lines: Vec<String> = lines.collect();
        Ok(json!({ "total": total, "next": next, "usual_style": usual, "lines": lines }))
    }

    /// 어느 모양이 어느 문단들에 있는가. 첫 모양은 온전히 적고, 나머지는 그것과 다른 것만 적는다.
    pub fn looks(&self) -> Result<Value, CommandError> {
        let styles = &self.document.styles;
        let mut groups: Vec<((StyleId, ParaShapeId, CharShapeId), Vec<ParagraphPath>)> = vec![];
        let mut known: HashMap<(StyleId, ParaShapeId, CharShapeId), usize> = HashMap::new();
        for (path, own) in self.chosen_paragraphs() {
            // 글이 없는 문단의 모양은 보이지 않는다.
            if own.plain_text().trim().is_empty() {
                continue;
            }
            let key = (own.style, own.para_shape, Marks::of(self.document, &path, own).looks[0]);
            let at = *known.entry(key).or_insert_with(|| {
                groups.push((key, vec![]));
                groups.len() - 1
            });
            groups[at].1.push(path);
        }
        // 번호는 달라도 적으면 같은 모양들을 합친다.
        let mut told: Vec<(Value, Vec<ParagraphPath>)> = vec![];
        for ((style, para, char), mut paths) in groups {
            let para_told = json(&ParaFormat::of(
                &styles.para_shape(para).cloned().unwrap_or_default(),
                styles,
            ));
            let list = ListFormat::of(para, styles);
            let mut char = super::formats::brief(json(&CharFormat::of(&shape(styles, char), styles)));
            if let Some(char) = char.as_object_mut() {
                char.retain(|name, _| !["spacing", "ratio"].contains(&&name[..]));
            }
            let mut look = json!({
                "style": styles.named.get(style.0 as usize).map(|own| &own.name),
                "para": para_told,
                "char": char,
            });
            if list != ListFormat::None {
                look["list"] = json!(list);
            }
            match told.iter_mut().find(|(own, _)| *own == look) {
                Some((_, all)) => all.append(&mut paths),
                None => told.push((look, paths)),
            }
        }
        told.sort_by_key(|(_, own)| std::cmp::Reverse(own.len()));
        let first = told.first().map(|(own, _)| own.clone());
        for (_, paths) in &mut told {
            paths.sort();
        }
        let key = |own: &(Value, Vec<ParagraphPath>)| {
            let path = own.1.first();
            path.map_or(String::new(), |own| Address::of(self.document, own).to_string())
        };
        let (told, total, next) = super::cut(told, key, self.view, self.part)?;
        let shown = told.into_iter().map(|(look, paths)| {
            let look = match first.as_ref().filter(|first| **first != look) {
                Some(first) => differing(first, &look),
                None => look,
            };
            format!("{}문단({}) {look}", paths.len(), self.told_places(&paths))
        });
        let mut out = json!({ "total": total, "next": next, "looks": shown.collect::<Vec<_>>() });
        // 이어 읽을 때 되풀이하지 않는다.
        if self.view.cursor.is_none() {
            let chosen: HashSet<ParagraphPath> = self.chosen_paragraphs().map(|(path, _)| path).collect();
            let alike = alike::told(self.document, |own| chosen.contains(own), |own| self.told_places(own));
            if !alike.is_empty() {
                out["alike"] = json!(alike);
            }
        }
        Ok(out)
    }

    /// `s1/p2~p9`처럼 이어진 것은 묶는다. 표의 칸은 표마다 수로 적는다.
    fn told_places(&self, paths: &[ParagraphPath]) -> String {
        let mut out: Vec<String> = vec![];
        let mut run: Option<(ParagraphPath, usize)> = None;
        let address = |path: &ParagraphPath| Address::of(self.document, path).to_string();
        let told = |(first, last): (ParagraphPath, usize)| match first.index() == last {
            true => address(&first),
            false => format!("{}~p{}", address(&first), last + 1),
        };
        let mut boxes: Vec<(String, usize)> = vec![];
        for path in paths {
            let holder = path
                .owner()
                .and_then(|(owner, _)| ObjectAddress::of(self.document, &owner));
            if let Some(holder) = holder.map(|own| own.to_string()) {
                match boxes.iter_mut().find(|(own, _)| *own == holder) {
                    Some((_, count)) => *count += 1,
                    None => boxes.push((holder, 1)),
                }
                continue;
            }
            match &mut run {
                Some((first, last)) if path.same_list(first) && path.index() == *last + 1 => *last += 1,
                _ => {
                    out.extend(run.take().map(told));
                    run = Some((path.clone(), path.index()));
                }
            }
        }
        out.extend(run.map(told));
        out.extend(boxes.into_iter().map(|(own, count)| format!("{own} 안 {count}문단")));
        let rest = out.len().saturating_sub(PLACES);
        out.truncate(PLACES);
        if rest > 0 {
            out.push(format!("그 밖의 {rest}곳"));
        }
        out.join(", ")
    }
}

/// `first`와 다른 것만. 안쪽의 묶음까지 들어간다.
pub fn differing(first: &Value, own: &Value) -> Value {
    let (Some(old), Some(new)) = (first.as_object(), own.as_object()) else {
        return own.clone();
    };
    let mut out = Map::new();
    for (name, own) in new {
        match old.get(name) {
            Some(old) if old == own => {}
            // `{"percent":160}`과 `{"fixed":"20pt"}`처럼 이름이 다른 묶음은 하나를 고른 것이라 통째로 적는다.
            Some(old) if old.is_object() && own.is_object() && !is_other_choice(old, own) => {
                out.insert(name.clone(), differing(old, own));
            }
            _ => _ = out.insert(name.clone(), own.clone()),
        }
    }
    for name in old.keys().filter(|name| !new.contains_key(*name)) {
        out.insert(name.clone(), Value::Null);
    }
    Value::Object(out)
}

fn is_other_choice(old: &Value, own: &Value) -> bool {
    let only = |own: &Value| {
        own.as_object()
            .filter(|own| own.len() == 1)
            .and_then(|own| own.keys().next().cloned())
    };
    matches!((only(old), only(own)), (Some(old), Some(own)) if old != own)
}

impl Writer<'_, '_> {
    /// `extra`는 머리말이나 각주처럼 이 글이 무엇의 글인지다.
    fn list(&mut self, first: &ParagraphPath, own: &[Arc<Paragraph>], extra: Option<&str>) {
        for (index, own) in own.iter().enumerate() {
            let path = first.with_index(index);
            self.paragraph(&path, own, extra);
            self.inside(&path, own);
        }
    }

    fn address(&self, path: &ParagraphPath) -> String {
        Address::of(self.looking.document, path).to_string()
    }

    fn paragraph(&mut self, path: &ParagraphPath, own: &Arc<Paragraph>, extra: Option<&str>) {
        let marks = Marks::of(self.looking.document, path, own);
        let key = self.address(path);
        let mut head = vec![key.clone()];
        head.extend(extra.map(str::to_owned));
        head.extend(self.facts(path, own, &marks));
        self.out.push(Line {
            page: self.looking.places.of_paragraph(path).first().copied(),
            head,
            text: marks.text(),
            key,
            holds: vec![path.clone()],
            tells: vec![path.clone()],
        });
    }

    /// 글만 보아서는 모르는 것
    fn facts(&self, path: &ParagraphPath, own: &Arc<Paragraph>, marks: &Marks<'_>) -> Vec<String> {
        let styles = &self.looking.document.styles;
        let mut out = vec![];
        if Some(own.style) != self.usual {
            let style = styles.named.get(own.style.0 as usize);
            out.extend(style.map(|own| format!("스타일 {}", own.name)));
        }
        // 저절로 매긴 번호는 글이 아니다. 새 글에 적으면 두 번 보인다.
        out.extend(self.heads.of_paragraph(own).map(|own| format!("번호 {own}")));
        let char = |id: CharShapeId| {
            let mut own = super::formats::brief(json(&CharFormat::of(&shape(styles, id), styles)));
            // 자간과 장평만 다른 것은 표식이 되지 않으므로, 표식의 뜻에도 적지 않는다.
            if let Some(own) = own.as_object_mut() {
                own.retain(|name, _| !["spacing", "ratio"].contains(&&name[..]));
            }
            own
        };
        let base = char(marks.looks[0]);
        for (index, id) in marks.looks.iter().enumerate().skip(1) {
            out.push(format!("⟦{index}⟧={}", differing(&base, &char(*id))));
        }
        out.extend(self.anchors(path, own, marks));
        out.extend(self.dead(own));
        out
    }

    /// 변경 추적으로 지웠지만 아직 문서에 있는 글. 산 글과 함께 적히므로 어느 것인지 말한다.
    fn dead(&self, own: &Paragraph) -> Vec<String> {
        let shown = shown(own, false);
        let is_dead = |at: &usize| matches!(shown.get(*at), Some(Shown::Deleted | Shown::Hidden));
        let (mut out, mut at) = (vec![], 0);
        while let Some(start) = (at..shown.len()).find(is_dead) {
            at = (start..shown.len()).find(|at| !is_dead(at)).unwrap_or(shown.len());
            // 지운 곳을 여는 표시는 글이 아니다.
            let start = (start..at).find(|at| own.units()[*at] != OBJECT).unwrap_or(at);
            let text = text_in(own, start..at);
            if !text.is_empty() {
                out.push(format!("변경 추적으로 지운 글 @{start}~{at} `{text}`"));
            }
        }
        out
    }

    /// 글 사이의 표식이 무엇인지와, 떠 있어서 글에 표식이 없는 것
    fn anchors(&self, path: &ParagraphPath, own: &Paragraph, marks: &Marks<'_>) -> Vec<String> {
        let mut out = vec![];
        let blanks = blanks(own);
        for anchor in &marks.anchors {
            let blank = blanks.iter().find(|own| own.begin == anchor.range.start);
            let control = own
                .controls()
                .find(|(at, _)| *at == anchor.range.start)
                .map(|(_, own)| own);
            let what = match (blank, control) {
                (Some(blank), Some(control)) => {
                    let name = control
                        .field()
                        .map(|own| own.name.clone())
                        .filter(|own| !own.is_empty());
                    let name = name.map_or(String::new(), |own| format!(" `{own}`"));
                    format!("빈 누름틀{name}(안내문 `{}`)", blank.guide)
                }
                (_, Some(control)) => what(control),
                _ => continue,
            };
            out.push(format!("⟦{}⟧={what}", anchor.name));
        }
        for (offset, control) in own.controls().filter(|(_, own)| floats(own)) {
            let owner = Position {
                path: path.clone(),
                offset,
            };
            let address = ObjectAddress::of(self.looking.document, &owner).map(|own| own.to_string());
            let name = address.as_deref().and_then(|own| own.rsplit('/').next()).unwrap_or("");
            out.push(format!("떠 있는 {} {name}", what(control)));
        }
        // 채운 누름틀과 링크는 글이 그대로 보인다. 그 글이 필드 안에 있다는 것을 말한다.
        for (at, control) in own.controls() {
            let Some(field) = control.field() else { continue };
            let kind = match field.kind {
                FieldKind::ClickHere if !blanks.iter().any(|own| own.begin == at) => "누름틀",
                FieldKind::Hyperlink => "링크",
                _ => continue,
            };
            let name = Some(&field.name).filter(|own| !own.is_empty() && field.kind == FieldKind::ClickHere);
            let name = name.map_or(String::new(), |own| format!(" `{own}`"));
            let end = own
                .controls()
                .find(|(end, own)| *end > at && own.kind == ControlKind::FieldEnd && own.pair == control.pair);
            let text = text_in(own, at + 1..end.map_or(own.len(), |(end, _)| end));
            out.push(format!("{kind}{name} 안의 글 `{text}`"));
        }
        out
    }

    fn inside(&mut self, path: &ParagraphPath, own: &Paragraph) {
        for (offset, control) in own.controls().filter(|(_, own)| !own.lists.is_empty()) {
            let owner = Position {
                path: path.clone(),
                offset,
            };
            if let Some(table) = control.table.as_deref() {
                self.table(&owner, control, table);
                continue;
            }
            for (list, own) in control.lists.iter().enumerate() {
                let extra = match own.role {
                    ListRole::Caption => "캡션",
                    ListRole::HeaderFooter => what_edge(control),
                    ListRole::Note => "주석",
                    ListRole::MasterPage => "바탕쪽",
                    ListRole::Memo => "메모",
                    _ if control.kind == ControlKind::HiddenComment => "숨은 설명",
                    _ if control.kind == ControlKind::Shape => "글상자",
                    _ => "그 밖의 글",
                };
                self.list(&ParagraphPath::inside(&owner, list, 0), &own.paragraphs, Some(extra));
            }
        }
    }

    /// 표의 머리 한 줄과, 줄마다 한 줄. 칸에 든 표는 그 줄의 뒤에 따로 온다.
    fn table(&mut self, owner: &Position, control: &Control, table: &Table) {
        let Some(address) = ObjectAddress::of(self.looking.document, owner).map(|own| own.to_string()) else {
            return;
        };
        let every = |lists: std::ops::Range<usize>| -> Vec<ParagraphPath> {
            let lists = lists.filter_map(|list| Some((list, control.lists.get(list)?)));
            let paths = lists.flat_map(|(list, own)| (0..own.paragraphs.len()).map(move |index| (list, index)));
            paths
                .map(|(list, index)| ParagraphPath::inside(owner, list, index))
                .collect()
        };
        self.out.push(Line {
            key: address.clone(),
            page: self.looking.places.of_object(owner).first().copied(),
            head: vec![address.clone()],
            text: format!("표 {}줄 {}칸", table.rows, table.columns),
            holds: every(0..control.lists.len()),
            tells: vec![],
        });
        let mut rows: BTreeMap<u16, Vec<usize>> = BTreeMap::new();
        for (list, cell) in table
            .cells
            .iter()
            .enumerate()
            .filter(|(list, _)| *list < control.lists.len())
        {
            rows.entry(cell.row).or_default().push(list);
        }
        for (row, cells) in rows {
            let holds: Vec<_> = cells.iter().flat_map(|list| every(*list..*list + 1)).collect();
            let (mut told, mut apart) = (vec![], vec![]);
            for list in &cells {
                let own = &control.lists[*list].paragraphs;
                let path = |index| ParagraphPath::inside(owner, *list, index);
                let place = self.cell(&table.cells[*list], &path(0));
                // 칸을 나누는 글자가 글에 들어 있으면 어디까지가 칸인지 알 수 없다.
                if own.iter().any(|own| own.plain_text().contains(['|', '¶'])) {
                    told.push(format!("{place}↓"));
                    apart.push(*list);
                    continue;
                }
                let mut line = place;
                for (index, own) in own.iter().enumerate() {
                    let marks = Marks::of(self.looking.document, &path(index), own);
                    let mut facts = self.facts(&path(index), own, &marks);
                    let name = &table.cells[*list].name;
                    if index == 0 && !name.is_empty() {
                        facts.insert(0, format!("이름 `{name}`"));
                    }
                    let facts = match facts.is_empty() {
                        true => String::new(),
                        false => format!("[{}]", facts.join(" · ")),
                    };
                    let text = marks.text();
                    let space = if text.is_empty() { "" } else { " " };
                    line += &match index {
                        0 => format!("{facts}:{space}{text}"),
                        _ => format!(" ¶{facts}{space}{text}"),
                    };
                }
                told.push(line);
            }
            self.out.push(Line {
                key: holds.first().map_or(String::new(), |own| self.address(own)),
                page: holds
                    .first()
                    .and_then(|own| self.looking.places.of_paragraph(own).first().copied()),
                head: vec![format!("{address}/r{}", u32::from(row) + 1)],
                text: told.join(" | "),
                tells: cells
                    .iter()
                    .filter(|list| !apart.contains(list))
                    .flat_map(|list| every(*list..*list + 1))
                    .collect(),
                holds,
            });
            for list in cells {
                for (index, own) in control.lists[list].paragraphs.iter().enumerate() {
                    let path = ParagraphPath::inside(owner, list, index);
                    if apart.contains(&list) {
                        self.paragraph(&path, own, None);
                    }
                    self.inside(&path, own);
                }
            }
        }
        for (list, own) in control
            .lists
            .iter()
            .enumerate()
            .filter(|(_, own)| own.role == ListRole::Caption)
        {
            self.list(&ParagraphPath::inside(owner, list, 0), &own.paragraphs, Some("캡션"));
        }
    }
}

impl Writer<'_, '_> {
    /// 칸을 부르는 말. 자리로 부를 수 없는 칸(표의 정보가 어긋난 문서)은 차례로 부른다.
    fn cell(&self, cell: &Cell, first: &ParagraphPath) -> String {
        let address = self.address(first);
        let own = address.rsplit('/').nth(1).unwrap_or("");
        if own.starts_with('b') {
            return own.to_owned();
        }
        let span = |from: u16, count: u16, letter: char| match count {
            0 | 1 => format!("{letter}{}", u32::from(from) + 1),
            count => format!("{letter}{}-{}", u32::from(from) + 1, u32::from(from) + u32::from(count)),
        };
        let columns = span(cell.column, cell.column_span, 'c');
        match cell.row_span > 1 {
            true => span(cell.row, cell.row_span, 'r') + &columns,
            false => columns,
        }
    }
}

fn text_in(own: &Paragraph, range: std::ops::Range<usize>) -> String {
    let units: Vec<u16> = own.units()[range]
        .iter()
        .copied()
        .filter(|own| *own != OBJECT)
        .collect();
    String::from_utf16_lossy(&units)
}

fn what_edge(control: &Control) -> &'static str {
    match &control.setting {
        Some(doocom_model::paragraph::Setting::HeaderFooter(own))
            if own.edge == doocom_model::number::PageEdge::Bottom =>
        {
            "꼬리말"
        }
        _ => "머리말",
    }
}

/// 글 사이에 놓인 것을 부르는 말
fn what(control: &Control) -> String {
    let size = control.frame.as_deref().and_then(|own| match (own.width, own.height) {
        (Extent::Length(width), Extent::Length(height)) => {
            let told = |own: doocom_geom::unit::HwpUnit| (f64::from(own.0) / 283.465).round();
            Some(format!(" {}×{}mm", told(width), told(height)))
        }
        _ => None,
    });
    let name = match control.kind {
        ControlKind::Table => "표",
        ControlKind::Equation => "수식",
        ControlKind::Note => return "주석".into(),
        ControlKind::Overlap | ControlKind::Ruby => {
            return format!("겹친 글자나 덧말 `{}`", control.letters().unwrap_or(""));
        }
        ControlKind::Number => return "저절로 매기는 번호".into(),
        _ => match word(control) {
            "picture" => "그림",
            "text_box" => "글상자",
            _ => "개체",
        },
    };
    format!("{name}{}", size.unwrap_or_default())
}
