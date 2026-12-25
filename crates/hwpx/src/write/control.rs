//! 문단과 컨트롤. 바깥이 그대로인 문단은 원본에서 컨트롤의 자리만 고치고, 컨트롤도 바뀐 값만 원본에 고쳐 넣는다.

use super::{
    Edit, Edits, Fresh,
    mark::Opened,
    section::{CORE, values_of},
    splice,
};
use crate::{
    content, frame,
    merge::{FROM, LIST, Merge, PLACE},
    paragraph::{self, Fragment, InlineSource, ListSource, OpenSpans, Place, same_but_controls},
    section::{PartKind, SectionSource, Source},
    setup::Definition,
    shell::Shell,
    xml::{Element, Writer, parse, prefix_of},
};
use doocom_model::{
    document::Section,
    paragraph::{Control, ControlKind, Inline, List, ListRole, Paragraph},
    position::{ParagraphPath, Position},
    save::{self, SaveReport},
    source_token::SourceToken,
    stored_layout::SettledLayout,
};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// 파트 하나를 저장하는 동안의 주변
pub struct Saving<'a, 'b> {
    pub settled: &'a SettledLayout,
    /// 본문 밖의 문단에도 줄 배치가 정해졌는가. 아니면 컨트롤 안을 훑지 않아도 된다.
    pub nested_lines: bool,
    /// 지금 적고 있는 파트
    pub home: &'a SectionSource,
    pub section: &'a Section,
    /// 이 구역의 값을 정하는 컨트롤. 구역 정의가 여럿이면 첫 것이다.
    pub definition: Option<&'a Control>,
    /// 같은 원본 구역을 앞에서 이미 적었다.
    pub repeated: bool,
    /// 다른 파트에 있는 바탕쪽이 바뀐 자리
    pub parts: Vec<(SourceToken, Edit)>,
    pub report: &'a mut SaveReport,
    pub fresh: &'a mut Fresh<'b>,
}

/// 적은 조각과, 거기에 담지 못한 것
struct Shaped {
    xml: String,
    lost: Vec<&'static str>,
}

impl Saving<'_, '_> {
    fn lose(&mut self, place: &str, what: &str) {
        self.report.lost.push(format!("{place}: {what}"));
    }

    pub fn shell<'c>(&self, control: &'c Control, id: u32) -> Shell<'c>
    where
        Self: 'c,
    {
        Shell {
            writer: Writer { out: String::new() },
            names: self.fresh.names,
            lists: &control.lists,
            id,
            page: self.section.page,
            no_border: self.fresh.no_border,
            uses_no_border: false,
            lost: vec![],
        }
    }

    /// 이 파트의 접두사로 바꾼 조각
    pub fn fitted(&self, xml: String) -> String {
        fit(xml, self.home)
    }

    /// 모델만으로 적은 컨트롤의 요소. 안의 글은 자리만 있다.
    fn shape(&mut self, control: &Control, id: u32, definition: Option<(&Definition, &[String])>) -> Shaped {
        let mut shell = self.shell(control, id);
        content::write(&mut shell, control, definition);
        let Shell {
            writer,
            uses_no_border,
            lost,
            ..
        } = shell;
        self.fresh.uses_no_border |= uses_no_border;
        let xml = self.fitted(writer.out);
        Shaped { xml, lost }
    }

    /// 새 번호로 적은 필드의 시작을 기억해 둔다. 끝이 그 번호를 가리킨다.
    fn remember(&mut self, control: &Control, id: u32) {
        if let (Some(pair), Some(own)) = (control.pair, control.field()) {
            let opened = Opened::Field { id, kind: own.kind };
            self.fresh.open.insert(pair, opened);
        }
    }
}

/// 이 파트가 쓰는 접두사로 바꾼 조각. 글과 속성 값에는 `<`가 그대로 있지 않다.
fn fit(xml: String, home: &SectionSource) -> String {
    let core = prefix_of(&home.text[home.root.clone()], CORE).unwrap_or_else(|| "hc:".into());
    let mut xml = xml;
    for (usual, own) in [("hp:", &home.prefix), ("hc:", &core)] {
        if usual != own {
            xml = xml.replace(&format!("<{usual}"), &format!("<{own}"));
            xml = xml.replace(&format!("</{usual}"), &format!("</{own}"));
            xml = xml.replace(
                &format!(" {usual}required-namespace="),
                &format!(" {own}required-namespace="),
            );
        }
    }
    xml
}

/// 우리가 적은 조각이나 원본에서 떼어 낸 조각. 원본은 한 번 읽힌 것이라 늘 읽힌다.
fn parsed(xml: &str) -> Option<Element> {
    parse("컨트롤", xml, &mut usize::MAX.clone()).ok()
}

/// 조각에 자리가 있는 글 목록들의 순번
fn placed(xml: &Element) -> HashSet<usize> {
    let places = xml.descendants().filter(|own| own.name == PLACE);
    places.filter_map(|own| own.attribute(LIST)?.parse().ok()).collect()
}

/// 새 글 목록마다 원본의 어느 목록에서 왔는지. 칸을 넣거나 빼면 순번이 밀리므로 그 안의 문단이 온 곳으로 짝을 찾는다. 글까지 새것인 칸은 새 칸이다.
fn matched(control: &Control, source: &InlineSource) -> Vec<Option<usize>> {
    let place = |control: &Control, at: usize| {
        let cell = control.table.as_ref().and_then(|table| table.cells.get(at));
        cell.map_or((at, 0), |cell| (cell.row.into(), cell.column.into()))
    };
    let was = |at: usize| source.control.as_deref().map_or((at, 0), |own| place(own, at));
    let mut origins: HashMap<SourceToken, usize> = HashMap::new();
    for (at, own) in source.lists.iter().enumerate() {
        origins.extend(own.list.paragraphs.iter().filter_map(|own| Some((own.source?, at))));
    }
    let origin = |own: &Arc<Paragraph>| origins.get(&own.source?).copied();
    let same = |at: usize, list: &List| {
        let own = source.lists.get(at).map(|own| own.list.role);
        let first = list.paragraphs.iter().find_map(origin);
        own == Some(list.role) && place(control, at) == was(at) && first.is_none_or(|own| own == at)
    };
    let lists = &control.lists;
    if lists.len() == source.lists.len() && lists.iter().enumerate().all(|(at, list)| same(at, list)) {
        return (0..lists.len()).map(Some).collect();
    }
    let mut used = vec![false; source.lists.len()];
    let mut take = |at: usize, list: &List| {
        let free = !used[at] && source.lists[at].list.role == list.role;
        used[at] |= free;
        free.then_some(at)
    };
    let from = |list: &List| list.paragraphs.iter().filter_map(origin).find_map(|at| take(at, list));
    lists.iter().map(from).collect()
}

impl Source {
    /// 이어진 문단들. `path`는 목록에서의 순번을 길로 바꾼다.
    pub(super) fn list_xml(
        &self,
        paragraphs: &[Arc<Paragraph>],
        path: &dyn Fn(usize) -> ParagraphPath,
        saving: &mut Saving,
    ) -> String {
        let mut open = OpenSpans::default();
        let mut xml = String::new();
        for (at, paragraph) in paragraphs.iter().enumerate() {
            xml.push_str(&self.paragraph_xml(paragraph, &path(at), &mut open, saving));
            if at + 1 < paragraphs.len() {
                let gap = paragraph.source.and_then(|token| self.gaps.get(&token));
                xml.push_str(gap.map_or("", String::as_str));
            }
        }
        xml
    }

    fn paragraph_xml(
        &self,
        paragraph: &Arc<Paragraph>,
        path: &ParagraphPath,
        open: &mut OpenSpans,
        saving: &mut Saving,
    ) -> String {
        let settled = saving.settled;
        let lines = settled.lines.get(path).map(|lines| &lines[..]);
        let original = paragraph.source.and_then(|token| {
            let source = self.paragraphs.get(&token)?;
            Some((source, self.text_of(token)?))
        });
        let place = save::place(path);
        if let Some((source, text)) = original
            // 앞 문단에서 시작한 영역이 지나가면 그 속성을 이 문단에도 적어야 한다.
            && open.is_empty()
            && (Arc::ptr_eq(&source.paragraph, paragraph) || same_but_controls(&source.paragraph, paragraph))
        {
            // 바깥이 그대로면 바뀐 컨트롤과 그 안의 바뀐 문단만 원본의 그 자리에 끼운다.
            let mut edits = self.inside_edits(paragraph, path, saving);
            let same_lines = lines.is_none() || lines == source.lines.as_deref();
            if !same_lines {
                saving.report.rewritten.push(format!("{place}의 줄 배치"));
                edits.push(paragraph::line_edit(source, text, lines, &saving.home.prefix));
            } else if edits.is_empty() {
                saving.report.preserved += 1;
            }
            return splice(text, source.range.clone(), edits);
        }
        let prefix = saving.home.prefix.clone();
        let mut fragment = |inline: &Inline, offset: usize| {
            let at = Position {
                path: path.clone(),
                offset,
            };
            let own = match inline {
                Inline::Tab(tab) => tab.source,
                Inline::Control(control) => control.source,
            };
            let place = save::control_place(paragraph, &at);
            let known = own.and_then(|token| Some((token, self.inlines.get(&token)?)));
            match (inline, known) {
                (Inline::Control(control), None) => {
                    let own = self.new_control(control, &at, &place, saving);
                    if own.is_none() {
                        saving.lose(&place, &format!("원본이 없는 컨트롤 {:?}", control.kind));
                    }
                    own
                }
                (_, None) => None,
                (Inline::Tab(_), Some((token, source))) => Some(source.fragment(self.text_of(token)?)),
                (Inline::Control(control), Some((token, source))) => {
                    let duplicated = !saving.fresh.ids.mark_control(token);
                    let begins =
                        control.kind == ControlKind::Mark && control.pair.is_some() && control.setting.is_some();
                    // 뜻이 바뀐 구간은 원본의 표시를 고치지 않고 새 짝으로 적는다.
                    let is_changed = source
                        .control
                        .as_deref()
                        .is_some_and(|own| own.setting != control.setting);
                    if saving.closes_new(control) || begins && (duplicated || is_changed) {
                        return saving.paired(control);
                    }
                    let changed = self.changed_control(control, source, token, duplicated, &at, &place, saving);
                    let xml = match changed {
                        Some(xml) => xml,
                        None => {
                            if let Some(doocom_model::object::Object::Shape(shape)) = control.object.as_deref() {
                                saving.fresh.ids.mark_shape(shape);
                            }
                            if control.lists.is_empty() && source.lists.is_empty() {
                                return Some(source.fragment(self.text_of(token)?));
                            }
                            let edits = self.list_edits(control, source, &at, &place, saving);
                            splice(self.text_of(token)?, source.range(), edits)
                        }
                    };
                    Some(Fragment {
                        place: source.place(),
                        xml,
                        is_new: false,
                    })
                }
            }
        };
        let written = paragraph::rewrite(paragraph, lines, original, &mut fragment, &prefix, open);
        let lost = written.lost.into_iter().map(|what| format!("{place}: {what}"));
        saving.report.lost.extend(lost);
        saving.report.rewritten.push(place);
        written.xml
    }

    /// 문단의 컨트롤들에서 설정이나 안의 글이 바뀐 자리와 새 글
    fn inside_edits(&self, paragraph: &Paragraph, path: &ParagraphPath, saving: &mut Saving) -> Edits {
        let mut edits = vec![];
        for (offset, control) in paragraph.controls() {
            let at = Position {
                path: path.clone(),
                offset,
            };
            let known = control
                .source
                .and_then(|token| Some((token, self.inlines.get(&token)?)));
            let Some((token, source)) = known else { continue };
            let place = save::control_place(paragraph, &at);
            let duplicated = !saving.fresh.ids.mark_control(token);
            match self.changed_control(control, source, token, duplicated, &at, &place, saving) {
                Some(xml) => edits.push((source.range(), xml)),
                None => {
                    if let Some(doocom_model::object::Object::Shape(shape)) = control.object.as_deref() {
                        saving.fresh.ids.mark_shape(shape);
                    }
                    edits.extend(self.list_edits(control, source, &at, &place, saving));
                }
            }
        }
        edits
    }

    /// 원본이 없는 컨트롤. 모델에 뜻이 담기지 않은 종류면 `None`이다.
    fn new_control(&self, control: &Control, at: &Position, place: &str, saving: &mut Saving) -> Option<Fragment> {
        let is_definition = saving.definition.is_some_and(|own| std::ptr::eq(own, control));
        if matches!(control.kind, ControlKind::FieldEnd | ControlKind::Mark) && control.pair.is_some() {
            return saving.paired(control);
        }
        if !is_definition && !content::is_whole(control) {
            return None;
        }
        // 다른 문서에서 붙여 넣은 것이면 모델이 모르는 값은 그 문서에 남아 있다.
        if control.source.is_some() && !saving.fresh.converting {
            saving.lose(place, "다른 문서에서 온 컨트롤의, 모델에 없는 값");
        }
        let xml = self.whole_control(control, is_definition, at, place, saving);
        let place = match control.kind {
            ControlKind::Mark => Place::Text,
            kind if content::stands_alone(kind) => Place::Run,
            _ => Place::Ctrl,
        };
        Some(Fragment {
            place,
            xml,
            is_new: true,
        })
    }

    /// 모델만으로 적은 컨트롤
    fn whole_control(
        &self,
        control: &Control,
        is_definition: bool,
        at: &Position,
        place: &str,
        saving: &mut Saving,
    ) -> String {
        let mut control = content::completed(control, None, &mut || saving.fresh.ids.next());
        if let Some(doocom_model::object::Object::Shape(shape)) = control.object.as_deref_mut() {
            saving.fresh.ids.dedup_shape(shape, false);
        }
        let id = saving.fresh.ids.next();
        saving.remember(&control, id);
        let shaped = if is_definition {
            let masters = self.masters(&control, None, &[], at, saving);
            saving.shape(&control, id, Some((&values_of(saving.section), &masters)))
        } else {
            saving.shape(&control, id, None)
        };
        let shaped = self.checked(shaped, &control, is_definition, &[], saving);
        shaped
            .lost
            .iter()
            .for_each(|what| saving.lose(place, &format!("이 형식에 담지 못한 {what}")));
        self.filled(&shaped.xml, &control, None, at, place, saving)
    }

    /// 다시 읽어 모델과 견준다. 잃은 까닭을 이미 알면 그것만 말한다. `kept`는 원본의 자리에 이미 있는 글 목록들이다.
    fn checked(
        &self,
        mut shaped: Shaped,
        control: &Control,
        is_definition: bool,
        kept: &[usize],
        saving: &Saving,
    ) -> Shaped {
        let no_border = saving.fresh.no_border;
        let mut lost = match parsed(&shaped.xml) {
            None => vec!["모든 것"],
            Some(written) if is_definition => {
                let own = Definition::read(Some(&written));
                own.differences(&values_of(saving.section), no_border)
            }
            Some(written) => content::differences(&written, control, saving.fresh.names, no_border),
        };
        let places = parsed(&shaped.xml).map(|written| placed(&written)).unwrap_or_default();
        // 바탕쪽은 다른 파트에 있다.
        let gone = |(index, list): (usize, &List)| {
            list.role != ListRole::MasterPage && !places.contains(&index) && !kept.contains(&index)
        };
        if control.lists.iter().enumerate().any(gone) {
            lost.push("안의 글");
        }
        for what in lost {
            if !shaped.lost.contains(&what) {
                shaped.lost.push(what);
            }
        }
        shaped
    }

    /// 원본의 컨트롤에서 바뀐 설정만 고친 것. 설정이 그대로이고 복사본도 아니면 `None`이다.
    #[allow(clippy::too_many_arguments)]
    fn changed_control(
        &self,
        control: &Control,
        source: &InlineSource,
        token: SourceToken,
        duplicated: bool,
        at: &Position,
        place: &str,
        saving: &mut Saving,
    ) -> Option<String> {
        let own = source.control.as_deref()?;
        let is_definition = saving.definition.is_some_and(|own| std::ptr::eq(own, control));
        let mut what = control.changed_settings(own);
        if control.lists.len() != source.lists.len() {
            what.push("안의 글 목록");
        }
        if is_definition {
            let now = values_of(saving.section);
            let kept = match &saving.home.kind {
                PartKind::Section { values, definition } => *definition == Some(token) && *values == now,
                PartKind::Master { .. } => true,
            };
            let copied = saving.repeated && !control.lists.is_empty();
            what.extend((!kept || copied).then_some("구역 설정"));
        }
        if what.is_empty() && !duplicated {
            return None;
        }
        // 구간을 두르는 표시의 뜻은 요소가 아니라 속성에 있기도 해서 그 자리에서 고칠 수 없다. 바꾸려면 새 짝을 놓는다.
        let is_mark = control.kind == ControlKind::Mark && control.pair.is_some();
        let kind_kept =
            own.kind == control.kind && !is_mark && (is_definition || control.kind != ControlKind::SectionStart);
        if !kind_kept {
            if !what.is_empty() {
                let lost = what.iter().map(|what| format!("{place}: 바뀐 {what}"));
                saving.report.lost.extend(lost);
            }
            return None;
        }
        if what.is_empty() {
            saving.report.rewritten.push(format!("{place}의 복사한 컨트롤"));
        } else {
            saving.report.rewritten.push(format!("{place}의 {}", what.join(", ")));
        }

        let text = &self.text_of(token)?[source.range()];
        let mut raw = parsed(text)?;
        let from = matched(control, source);
        let mut now = content::completed(control, Some(own), &mut || saving.fresh.ids.next());
        if let Some(doocom_model::object::Object::Shape(shape)) = now.object.as_deref_mut() {
            if duplicated {
                saving.fresh.ids.dedup_shape(shape, true);
            } else {
                saving.fresh.ids.mark_shape(shape);
            }
        }
        // 바뀌지 않은 것은 두 조각에서 같아야 하므로 번호는 0으로 둔다. 복사본이면 새 번호를 준다.
        let new_id = if duplicated { saving.fresh.ids.next() } else { 0 };
        if duplicated {
            saving.remember(control, new_id);
        }
        let (old, new) = if is_definition {
            let known = |own: &ListSource| match &self.sections.get(&own.home?)?.kind {
                PartKind::Master { id, .. } => Some(id.clone()),
                PartKind::Section { .. } => None,
            };
            let olds: Vec<String> = source.lists.iter().filter_map(known).collect();
            let news = self.masters(&now, Some(source), &from, at, saving);
            let old = saving.shape(own, 0, Some((&Definition::read(Some(&raw)), &olds)));
            let new = saving.shape(&now, new_id, Some((&values_of(saving.section), &news)));
            (old, new)
        } else {
            (saving.shape(own, 0, None), saving.shape(&now, new_id, None))
        };
        // 모델이 자리를 모르는 글(구역 정의 안에 적힌 머리말 등)은 원본의 그 자리에서 고친다.
        let known = placed(&parsed(&old.xml)?);
        let elsewhere = |(index, own): &(usize, &ListSource)| own.home.is_none() && !known.contains(index);
        let mut kept = vec![];
        let mut edits = vec![];
        for (at_raw, own) in source.lists.iter().enumerate().filter(elsewhere) {
            let Some(index) = from.iter().position(|from| *from == Some(at_raw)) else {
                continue;
            };
            kept.push(index);
            let edit = self.list_edit(&control.lists[index], source, at_raw, index, at, place, saving);
            let start = source.range().start;
            let inside = own.body.start - start..own.body.end - start;
            edits.extend(edit.map(|(_, xml)| (inside, xml)));
        }
        edits.extend(frame::length_edit(&raw, text, &now));
        let patched = if edits.is_empty() {
            Cow::Borrowed(text)
        } else {
            Cow::Owned(splice(text, 0..text.len(), edits))
        };
        if let Cow::Owned(patched) = &patched {
            raw = parsed(patched)?;
        }
        // 그림의 효과처럼 원본에 이미 있던 것은 원본에 그대로 남는다.
        let lost: Vec<_> = new.lost.into_iter().filter(|what| !old.lost.contains(what)).collect();
        let (old_root, new_root) = (parsed(&old.xml)?, parsed(&new.xml)?);
        if old_root.name != new_root.name {
            // 원본의 목록은 요소의 이름으로 세므로, 종류를 바꾼 것은 옛 종류를 지운 것으로 적는다.
            saving.report.removed.push(source.name.clone());
        }
        let branches = [&raw, &old_root, &new_root].map(|own| own.name == "switch");
        if branches[0] != branches[1] || branches[1] != branches[2] {
            saving.lose(place, "종류를 바꾼 개체의, 원본에만 있던 값");
            return Some(self.whole_control(control, is_definition, at, place, saving));
        }
        for (cell, name) in &source.unmodeled {
            if cell.is_some_and(|cell| !from.contains(&Some(cell))) {
                saving.fresh.dropped.push(name);
            }
        }
        let cells = now.lists.iter().take_while(|list| list.role == ListRole::Cell).count();
        let merge = Merge {
            raw: &patched,
            new: &new.xml,
            cells: &from[..cells],
        };
        let xml = merge.element(&raw, &old_root, &new_root);
        let shaped = self.checked(Shaped { xml, lost }, &now, is_definition, &kept, saving);
        shaped
            .lost
            .iter()
            .for_each(|what| saving.lose(place, &format!("담지 못한 {what}")));
        Some(self.filled(&shaped.xml, &now, Some(source), at, place, saving))
    }

    /// 글의 자리마다 그 목록의 문단들을 채운 것
    fn filled(
        &self,
        xml: &str,
        control: &Control,
        source: Option<&InlineSource>,
        at: &Position,
        place: &str,
        saving: &mut Saving,
    ) -> String {
        let mark = format!("<{PLACE} {LIST}=\"");
        let mut out = String::with_capacity(xml.len());
        let mut pieces = xml.split(&mark[..]);
        out.push_str(pieces.next().unwrap_or_default());
        for piece in pieces {
            let (marker, rest) = piece.split_once("/>").unwrap_or((piece, ""));
            let mut numbers = marker.split('"');
            let list = numbers.next().and_then(|own| own.parse().ok());
            let from = numbers.next().filter(|own| own.trim() == format!("{FROM}="));
            let from: Option<usize> = from.and(numbers.next()).and_then(|own| own.parse().ok());
            let own = list.and_then(|index: usize| Some((index, control.lists.get(index)?)));
            let body = match (own, from.zip(source)) {
                (Some((index, list)), Some((from, source))) => {
                    let edit = self.list_edit(list, source, from, index, at, place, saving);
                    let kept = || {
                        let token = control.source?;
                        Some(self.text_of(token)?[source.lists.get(from)?.body.clone()].to_owned())
                    };
                    edit.map(|(_, xml)| xml).or_else(kept).unwrap_or_default()
                }
                (Some((index, _)), None) => self.new_list(control, index, at, saving),
                (None, _) => blank_paragraph(&saving.home.prefix),
            };
            out.push_str(&body);
            out.push_str(rest);
        }
        out
    }

    /// 원본에 자리가 없던 글 목록의 문단들
    pub(super) fn new_list(&self, control: &Control, index: usize, at: &Position, saving: &mut Saving) -> String {
        let paragraphs = &control.lists[index].paragraphs;
        // 두 형식 모두 문단이 하나는 있어야 한다.
        if paragraphs.is_empty() {
            return blank_paragraph(&saving.home.prefix);
        }
        self.list_xml(paragraphs, &|inside| ParagraphPath::inside(at, index, inside), saving)
    }

    /// 설정은 그대로인 컨트롤에서, 안의 글이 바뀐 자리와 새 글
    fn list_edits(
        &self,
        control: &Control,
        source: &InlineSource,
        at: &Position,
        place: &str,
        saving: &mut Saving,
    ) -> Edits {
        let mut edits = vec![];
        for (index, (list, own)) in control.lists.iter().zip(&source.lists).enumerate() {
            if own.home.is_some() {
                let edit = self.master_edit(list, Some(source), index, index, at, saving);
                saving.parts.extend(edit);
            } else {
                edits.extend(self.list_edit(list, source, index, index, at, place, saving));
            }
        }
        edits
    }

    /// 다른 파트에 적힌 바탕쪽이 바뀌었으면 그 파트와 자리와 새 글
    pub(super) fn master_edit(
        &self,
        list: &List,
        source: Option<&InlineSource>,
        from: usize,
        index: usize,
        at: &Position,
        saving: &mut Saving,
    ) -> Option<(SourceToken, Edit)> {
        let source = source?;
        let home = source.lists.get(from)?.home?;
        let mut inside = Saving {
            home: self.sections.get(&home)?,
            parts: vec![],
            report: &mut *saving.report,
            fresh: &mut *saving.fresh,
            ..*saving
        };
        let place = save::place(&at.path);
        Some((
            home,
            self.list_edit(list, source, from, index, at, &place, &mut inside)?,
        ))
    }

    /// 원본의 `from`번째 목록에서 온 글이 바뀌었으면 그 자리와 새 글. `index`는 지금의 순번이다.
    #[allow(clippy::too_many_arguments)]
    fn list_edit(
        &self,
        list: &List,
        source: &InlineSource,
        from: usize,
        index: usize,
        at: &Position,
        place: &str,
        saving: &mut Saving,
    ) -> Option<Edit> {
        let own = source.lists.get(from)?;
        let path = |inside| ParagraphPath::inside(at, index, inside);
        // 문단이 하나도 없는 목록은 두 형식 모두 적을 수 없다.
        if list.paragraphs.is_empty() {
            saving.lose(place, &format!("{}번째 글을 비운 것", index + 1));
            return None;
        }
        let new_lines = |saving: &Saving| {
            let mut own = list.paragraphs.iter().enumerate();
            own.any(|(inside, p)| self.line_change(p, &path(inside), saving.settled))
        };
        let changed = list.paragraphs != own.list.paragraphs || (saving.nested_lines && new_lines(saving));
        changed.then(|| (own.body.clone(), self.list_xml(&list.paragraphs, &path, saving)))
    }

    /// 이 문단이나 그 안의 문단에 원본과 다른 줄 배치가 정해졌는가
    fn line_change(&self, paragraph: &Paragraph, path: &ParagraphPath, settled: &SettledLayout) -> bool {
        let stored = paragraph
            .source
            .and_then(|token| self.paragraphs.get(&token)?.lines.as_deref());
        let own = settled.lines.get(path);
        own.is_some_and(|lines| Some(&lines[..]) != stored) || self.has_new_lines(paragraph, path, settled)
    }

    fn has_new_lines(&self, paragraph: &Paragraph, path: &ParagraphPath, settled: &SettledLayout) -> bool {
        paragraph
            .inside(path)
            .any(|(path, inside)| self.line_change(inside, &path, settled))
    }
}

fn blank_paragraph(prefix: &str) -> String {
    format!(
        r#"<{prefix}p id="0" paraPrIDRef="0" styleIDRef="0" pageBreak="0" columnBreak="0" merged="0"><{prefix}run charPrIDRef="0"/></{prefix}p>"#
    )
}

/// 문단과 그 안의 문단들에 있는 컨트롤과 탭의 이름표
pub fn tokens(paragraph: &Paragraph) -> Vec<SourceToken> {
    let mut out = vec![];
    for inline in paragraph.inlines() {
        match inline {
            Inline::Control(control) => {
                out.extend(control.source);
                let inside = control.lists.iter().flat_map(|list| &list.paragraphs);
                inside.for_each(|paragraph| out.extend(tokens(paragraph)));
            }
            Inline::Tab(tab) => out.extend(tab.source),
        }
    }
    out
}
