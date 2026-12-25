//! 구역과 바탕쪽 파트

use super::{
    Fresh,
    control::{Saving, tokens},
    master_path, splice,
};
use crate::{
    paragraph::InlineSource,
    section::{PartKind, SectionSource, Source},
    setup::{Definition, master_attributes},
    sub_list::{TextFrame, attributes},
    xml::{Writer, declarations, name_of, prefix_of, with_attribute},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    columns::Columns,
    document::Section,
    number::MasterPage,
    paragraph::{Control, ControlKind, ListRole, Paragraph, Setting},
    position::{ParagraphPath, Position},
    save::{self, SaveReport},
    source_token::SourceToken,
    stored_layout::SettledLayout,
};
use std::{borrow::Cow, collections::HashSet, sync::Arc};

pub const CORE: &str = "http://www.hancom.co.kr/hwpml/2011/core";

/// 문서를 저장하는 동안 구역을 넘어 이어지는 것
pub struct Writing<'a> {
    source: &'a Source,
    settled: &'a SettledLayout,
    /// 새 문서에도 남은 컨트롤과 탭의 이름표
    pub alive: HashSet<SourceToken>,
    /// 이미 적은 원본 구역. 구역을 복사해 넣으면 바탕쪽 파트를 따로 만들어야 한다.
    seen: HashSet<SourceToken>,
}

impl<'a> Writing<'a> {
    pub fn new(source: &'a Source, settled: &'a SettledLayout) -> Self {
        Writing {
            source,
            settled,
            alive: HashSet::new(),
            seen: HashSet::new(),
        }
    }

    /// 구역 파트의 새 글과, 그 구역의 바탕쪽 가운데 바뀐 파트들
    pub fn section(
        &mut self,
        index: usize,
        section: &Section,
        fresh: &mut Fresh<'_>,
        report: &mut SaveReport,
    ) -> (String, Vec<(String, String)>) {
        let token = section.source.filter(|token| self.source.order.contains(token));
        let own = token.map(|token| &self.source.sections[&token]);
        // 새 구역은 첫 구역의 뿌리를 빌려 쓴다. 이름 공간의 선언이 거기 있다.
        let home = own.unwrap_or(&self.source.sections[&self.source.order[0]]);
        let (paragraphs, shifted) = defined(section, own);
        let mut settled = Cow::Borrowed(self.settled);
        for at in shifted {
            settled.to_mut().shift(&ParagraphPath::body(index, 0), at);
        }
        self.alive.extend(paragraphs.iter().flat_map(|own| tokens(own)));
        let mut saving = Saving {
            settled: &settled,
            nested_lines: settled.lines.keys().any(|path| !path.is_body()),
            home,
            section,
            definition: first_definition(&paragraphs).map(|own| &**own),
            repeated: token.is_some_and(|token| !self.seen.insert(token)),
            parts: vec![],
            report,
            fresh,
        };
        let path = |at| ParagraphPath::body(index, at);
        let body = self.source.list_xml(&paragraphs, &path, &mut saving);
        let xml = match own {
            Some(own) => format!("{}{body}{}", &own.text[..own.body.start], &own.text[own.body.end..]),
            None => {
                let tag = home.text[..home.root.end].trim_end_matches("/>").trim_end_matches('>');
                format!("{tag}>{body}</{}>", name_of(&home.text[home.root.clone()]))
            }
        };
        let masters = saving.parts;
        let mut homes: Vec<SourceToken> = masters.iter().map(|(home, _)| *home).collect();
        homes.dedup();
        let masters = homes.into_iter().map(|home| {
            let part = &self.source.sections[&home];
            let edits = masters
                .iter()
                .filter(|(own, _)| *own == home)
                .map(|(_, edit)| edit.clone());
            let xml = splice(&part.text, 0..part.text.len(), edits.collect());
            (part.part.clone(), with_core(xml, part))
        });
        let masters = masters.collect();
        (with_core(xml, home), masters)
    }
}

/// 새로 적은 도형이 쓰는 이름 공간을 뿌리에 선언한 것. 한글은 늘 선언하지만 다른 프로그램은 쓰는 것만 선언하기도 한다.
fn with_core(xml: String, home: &SectionSource) -> String {
    let tag = &home.text[home.root.clone()];
    if prefix_of(tag, CORE).is_some() || !xml.contains("<hc:") {
        return xml;
    }
    let tag = with_attribute(tag, "xmlns:hc", CORE);
    splice(&xml, 0..xml.len(), vec![(home.root.clone(), tag)])
}

/// 구역의 문단들과, 첫 문단에서 정의를 놓은 자리들
fn defined<'a>(section: &'a Section, own: Option<&SectionSource>) -> (Cow<'a, [Arc<Paragraph>]>, Vec<usize>) {
    let kept = match own.map(|own| &own.kind) {
        // 정의가 없던 구역은 값을 바꿨을 때만 놓는다.
        Some(PartKind::Section { values, definition }) => definition.is_none() && *values == values_of(section),
        _ => false,
    };
    if kept || own.is_some() && first_definition(&section.paragraphs).is_some() {
        return (Cow::Borrowed(&section.paragraphs), vec![]);
    }
    let control = |kind, setting| {
        Arc::new(Control {
            kind,
            pair: None,
            source: None,
            lists: vec![],
            table: None,
            frame: None,
            object: None,
            setting,
        })
    };
    let columns = control(ControlKind::Columns, Some(Setting::Columns(Columns::default())));
    let definitions = [control(ControlKind::SectionStart, None), columns];
    let needed = if own.is_some() { 1 } else { 2 };
    let mut paragraphs = section.paragraphs.clone();
    if paragraphs.is_empty() {
        let blank = Paragraph::new(Default::default(), Default::default(), Default::default());
        paragraphs.push(Arc::new(blank));
    }
    let mut first = Paragraph::clone(&paragraphs[0]);
    let added = save::define(&mut first, &definitions[..needed]);
    if added.is_empty() {
        return (Cow::Borrowed(&section.paragraphs), added);
    }
    paragraphs[0] = Arc::new(first);
    (Cow::Owned(paragraphs), added)
}

pub fn values_of(section: &Section) -> Definition {
    Definition {
        page: section.page,
        outline: section.outline,
        setup: section.setup,
    }
}

/// 문서 순서로 첫 구역 정의. 읽을 때 구역의 값을 정한 것과 같은 자리다.
fn first_definition(paragraphs: &[Arc<Paragraph>]) -> Option<&Arc<Control>> {
    let controls = paragraphs.iter().flat_map(|own| own.controls());
    controls.into_iter().find_map(|(_, control)| {
        if control.kind == ControlKind::SectionStart {
            return Some(control);
        }
        control.lists.iter().find_map(|list| first_definition(&list.paragraphs))
    })
}

impl Source {
    /// 구역 정의의 바탕쪽들을 적고, 구역 정의가 부를 이름들을 준다. `matched`는 글 목록마다 원본의 순번이다. 짝이 있으면 그 파트를 고치고 없으면 새 파트를 만든다.
    pub(super) fn masters(
        &self,
        control: &Control,
        source: Option<&InlineSource>,
        matched: &[Option<usize>],
        at: &Position,
        saving: &mut Saving,
    ) -> Vec<String> {
        let pages: &[MasterPage] = match &control.setting {
            Some(Setting::MasterPages(pages)) => pages,
            _ => &[],
        };
        let lists = control.lists.iter().enumerate();
        let lists = lists.filter(|(_, list)| list.role == ListRole::MasterPage);
        let mut names = vec![];
        for (nth, (index, list)) in lists.enumerate() {
            let page = pages.get(nth).copied().unwrap_or_else(|| {
                let place = save::place(&at.path);
                let lost = format!("{place}: {}번째 바탕쪽을 어느 쪽에 쓰는지", nth + 1);
                saving.report.lost.push(lost);
                MasterPage::default()
            });
            let own = matched.get(index).copied().flatten().filter(|_| !saving.repeated);
            let own = own.and_then(|from| Some((from, source?.lists.get(from)?)));
            let part = own.and_then(|(from, own)| Some((from, own.home?, self.sections.get(&own.home?)?)));
            let Some((from, home, part)) = part else {
                names.push(self.new_master(control, index, page, at, saving));
                continue;
            };
            let PartKind::Master { id, page: old } = &part.kind else {
                continue;
            };
            names.push(id.clone());
            if page != *old {
                let tag = part.text[part.root.clone()].to_owned();
                let values = master_attributes(page).into_iter().zip(master_attributes(*old));
                let changed = values.filter(|(new, old)| new != old);
                let tag = changed.fold(tag, |tag, ((name, value), _)| with_attribute(&tag, name, &value));
                saving.parts.push((home, (part.root.clone(), tag)));
            }
            if let Some((home, edit)) = self.master_edit(list, source, from, index, at, saving) {
                saving.parts.push((home, edit));
            }
        }
        names
    }

    fn new_master(
        &self,
        control: &Control,
        index: usize,
        page: MasterPage,
        at: &Position,
        saving: &mut Saving,
    ) -> String {
        let taken = &mut saving.fresh.taken_masters;
        let id = (0..).map(|number| format!("masterpage{number}"));
        let id = id
            .into_iter()
            .find(|id| !taken.contains(id) && !self.package.has(&master_path(id)));
        let id = id.unwrap_or_default();
        taken.insert(id.clone());
        let root = &saving.home.text[saving.home.root.clone()];
        let prefix = saving.home.prefix.clone();
        let paper = saving.section.page;
        let rest = |whole: HwpUnit, parts: &[HwpUnit]| {
            HwpUnit(
                parts
                    .iter()
                    .fold(whole.0, |rest, part| rest.saturating_sub(part.0))
                    .max(0),
            )
        };
        let frame = TextFrame {
            width: rest(paper.width, &[paper.left, paper.right, paper.gutter]),
            height: rest(paper.height, &[paper.top, paper.bottom, paper.header, paper.footer]),
            ..TextFrame::default()
        };
        let mut writer = Writer {
            out: format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?><masterPage{} id="{id}""#,
                declarations(root)
            ),
        };
        for (name, value) in master_attributes(page) {
            writer.out.push_str(&format!(" {name}=\"{value}\""));
        }
        writer.out.push('>');
        let attributes = attributes(frame);
        let attributes: Vec<_> = attributes
            .iter()
            .map(|(name, value)| (*name, value as &dyn std::fmt::Display))
            .collect();
        let tag = format!("{prefix}subList");
        writer.open(&tag, &attributes);
        let body = self.new_list(control, index, at, saving);
        writer.out.push_str(&body);
        writer.close(&tag);
        writer.close("masterPage");
        let xml = writer.out;
        saving.fresh.masters.push((id.clone(), xml));
        id
    }
}
