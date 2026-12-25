//! 문단마다 한 줄로 적은 글과, 모양의 요약. AI가 읽는 꼴이다. 같은 문서를 JSON으로 적으면 네 배쯤 된다.

use super::{contents::Looking, word};
use crate::{
    address::{Address, ObjectAddress},
    format::{char::CharFormat, json, para::ParaFormat},
    formats::ListFormat,
    heads::Heads,
    marked::{Marks, shape},
    registry::CommandError,
};
use doocom_model::{
    field::FieldKind,
    frame::Extent,
    paragraph::{Control, ControlKind, ListRole, Paragraph},
    position::{ParagraphPath, Position},
    shown::blanks,
    style::{CharShapeId, ParaShapeId, StyleId},
    table::Table,
};
use serde_json::{Map, Value, json};
use std::{collections::HashMap, sync::Arc};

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
    holds: Vec<ParagraphPath>,
}

struct Writer<'a, 'd> {
    looking: &'a Looking<'d>,
    heads: Heads,
    /// 가장 많은 문단이 쓰는 스타일. 이것은 적지 않는다.
    usual: Option<StyleId>,
    out: Vec<Line>,
}

impl Looking<'_> {
    pub fn lines(&self) -> Result<Value, CommandError> {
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
            let size = lines[count].text.chars().count();
            // 한 줄이 아무리 길어도 하나는 적는다. 아니면 이어 읽어도 나아가지 못한다.
            if count > 0 && size > room {
                break;
            }
            room = room.saturating_sub(size);
            count += 1;
        }
        let next = lines.get(count).map(|own| own.key.clone());
        // 쪽은 앞줄과 다를 때만 적는다. 첫 줄에는 늘 적는다.
        let mut now = None;
        let lines = lines.into_iter().take(count).map(|mut own| {
            if let Some(page) = own.page.filter(|page| now != Some(*page)) {
                now = Some(page);
                own.head.insert(1, format!("{page}쪽"));
            }
            format!("[{}] {}", own.head.join(" · "), own.text).trim_end().to_owned()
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
            let mut para_told = json(&ParaFormat::of(
                &styles.para_shape(para).cloned().unwrap_or_default(),
                styles,
            ));
            let list = ListFormat::of(para, styles);
            if list != ListFormat::None {
                para_told["list"] = json!(list);
            }
            let mut char = super::formats::brief(json(&CharFormat::of(&shape(styles, char), styles)));
            if let Some(char) = char.as_object_mut() {
                char.retain(|name, _| !["spacing", "ratio"].contains(&&name[..]));
            }
            let look = json!({
                "style": styles.named.get(style.0 as usize).map(|own| &own.name),
                "para": para_told,
                "char": char,
            });
            match told.iter_mut().find(|(own, _)| *own == look) {
                Some((_, all)) => all.append(&mut paths),
                None => told.push((look, paths)),
            }
        }
        told.sort_by_key(|(_, own)| std::cmp::Reverse(own.len()));
        let (total, limit) = (told.len(), self.view.limit.unwrap_or(self.part.usual()));
        let first = told.first().map(|(own, _)| own.clone());
        let shown = told
            .into_iter()
            .take(limit)
            .enumerate()
            .map(|(index, (look, mut paths))| {
                paths.sort();
                let look = match (index, &first) {
                    (0, _) | (_, None) => look,
                    (_, Some(first)) => differing(first, &look),
                };
                format!("{}문단({}) {look}", paths.len(), self.told_places(&paths))
            });
        Ok(json!({ "total": total, "looks": shown.collect::<Vec<_>>() }))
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
fn differing(first: &Value, own: &Value) -> Value {
    let (Some(old), Some(new)) = (first.as_object(), own.as_object()) else {
        return own.clone();
    };
    let mut out = Map::new();
    for (name, own) in new {
        match old.get(name) {
            Some(old) if old == own => {}
            Some(old) if old.is_object() && own.is_object() => {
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
        let document = self.looking.document;
        let marks = Marks::of(document, path, own);
        let key = self.address(path);
        let mut head = vec![key.clone()];
        head.extend(extra.map(str::to_owned));
        if Some(own.style) != self.usual {
            let style = document.styles.named.get(own.style.0 as usize);
            head.extend(style.map(|own| format!("스타일 {}", own.name)));
        }
        // 저절로 매긴 번호는 글이 아니다. 새 글에 적으면 두 번 보인다.
        head.extend(self.heads.of_paragraph(own).map(|own| format!("번호 {own}")));
        let char = |id: CharShapeId| {
            super::formats::brief(json(&CharFormat::of(&shape(&document.styles, id), &document.styles)))
        };
        let mut base = char(marks.looks[0]);
        for (index, id) in marks.looks.iter().enumerate().skip(1) {
            // 자간과 장평만 다른 것은 표식이 되지 않으므로, 표식의 뜻에도 적지 않는다.
            let mut own = char(*id);
            for name in ["spacing", "ratio"] {
                for own in [&mut base, &mut own] {
                    own.as_object_mut().and_then(|own| own.remove(name));
                }
            }
            head.push(format!("⟦{index}⟧={}", differing(&base, &own)));
        }
        head.extend(self.anchors(own, &marks));
        self.out.push(Line {
            page: self.looking.places.of_paragraph(path).first().copied(),
            head,
            text: marks.text(),
            key,
            holds: vec![path.clone()],
        });
    }

    /// 글 사이의 표식이 무엇인지와, 떠 있어서 글에 표식이 없는 것
    fn anchors(&self, own: &Paragraph, marks: &Marks<'_>) -> Vec<String> {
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
        // 채운 누름틀과 링크는 글이 그대로 보인다. 그것이 필드라는 것만 말한다.
        for (_, control) in own.controls() {
            if let Some(field) = control
                .field()
                .filter(|own| own.modified && own.kind == FieldKind::ClickHere && !own.name.is_empty())
            {
                out.push(format!("채운 누름틀 `{}`", field.name));
            }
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
                    _ => "글상자",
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
        });
        for row in 0..table.rows {
            let cells: Vec<usize> = (0..table.cells.len())
                .filter(|list| table.cells[*list].row == row)
                .collect();
            if cells.is_empty() {
                continue;
            }
            let mut told = vec![];
            for list in &cells {
                let (cell, Some(own)) = (&table.cells[*list], control.lists.get(*list)) else {
                    continue;
                };
                let span = |from: u16, count: u16, letter: char| match count {
                    0 | 1 => format!("{letter}{}", from + 1),
                    count => format!("{letter}{}-{}", from + 1, from + count),
                };
                let place = match cell.row_span > 1 {
                    true => span(cell.row, cell.row_span, 'r') + &span(cell.column, cell.column_span, 'c'),
                    false => span(cell.column, cell.column_span, 'c'),
                };
                let texts = own.paragraphs.iter().enumerate().map(|(index, own)| {
                    let path = ParagraphPath::inside(owner, *list, index);
                    let marks = Marks::of(self.looking.document, &path, own);
                    let mut text = marks.text();
                    let anchors = self.anchors(own, &marks);
                    if !anchors.is_empty() {
                        text += &format!(" ({})", anchors.join(" · "));
                    }
                    self.heads
                        .of_paragraph(own)
                        .map_or(text.clone(), |head| format!("{{번호 {head}}} {text}"))
                });
                let name = if cell.name.is_empty() {
                    String::new()
                } else {
                    format!("(이름 `{}`)", cell.name)
                };
                told.push(
                    format!("{place}{name}: {}", texts.collect::<Vec<_>>().join(" ¶ "))
                        .trim_end()
                        .to_owned(),
                );
            }
            let holds: Vec<_> = cells.iter().flat_map(|list| every(*list..*list + 1)).collect();
            self.out.push(Line {
                key: holds.first().map_or(String::new(), |own| self.address(own)),
                page: holds
                    .first()
                    .and_then(|own| self.looking.places.of_paragraph(own).first().copied()),
                head: vec![format!("{address}/r{}", row + 1)],
                text: told.join(" | "),
                holds,
            });
            for list in cells {
                let own = control.lists.get(list).map_or(&[][..], |own| &own.paragraphs);
                for (index, own) in own.iter().enumerate() {
                    self.inside(&ParagraphPath::inside(owner, list, index), own);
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
