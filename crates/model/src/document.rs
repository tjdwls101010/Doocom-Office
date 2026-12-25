use crate::{
    document_setup::DocumentSetup,
    information::Information,
    paragraph::Paragraph,
    position::ParagraphPath,
    protection::Protection,
    resource::Resource,
    section_setup::SectionSetup,
    source_token::SourceToken,
    style::{FromOne, NumberingId, Styles},
};
use doocom_geom::unit::HwpUnit;
use std::sync::Arc;

/// 문서 하나. 복제해도 문단은 공유하므로 싸다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Document {
    pub sections: Vec<Arc<Section>>,
    pub setup: DocumentSetup,
    pub styles: Arc<Styles>,
    pub resources: Arc<FromOne<Resource>>,
    pub information: Arc<Information>,
    pub protection: Protection,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub page: PageSetup,
    /// 개요 문단에 번호를 매기는 문단 번호. 없으면 매기지 않는다.
    pub outline: Option<NumberingId>,
    pub setup: SectionSetup,
    pub paragraphs: Vec<Arc<Paragraph>>,
    pub source: Option<SourceToken>,
}

/// 편집 용지. 너비와 높이는 용지 방향까지 반영한 값이다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageSetup {
    pub width: HwpUnit,
    pub height: HwpUnit,
    pub left: HwpUnit,
    pub right: HwpUnit,
    pub top: HwpUnit,
    pub bottom: HwpUnit,
    pub header: HwpUnit,
    pub footer: HwpUnit,
    pub gutter: HwpUnit,
}

impl PageSetup {
    /// 용지가 적혀 있지 않은 문서에 한글이 쓰는 것: A4, 왼쪽과 오른쪽 30mm, 위 20mm, 아래·머리말·꼬리말 15mm
    pub const A4: PageSetup = PageSetup {
        width: HwpUnit(59528),
        height: HwpUnit(84188),
        left: HwpUnit(8504),
        right: HwpUnit(8504),
        top: HwpUnit(5668),
        bottom: HwpUnit(4252),
        header: HwpUnit(4252),
        footer: HwpUnit(4252),
        gutter: HwpUnit(0),
    };
}

impl Document {
    pub fn paragraph(&self, path: &ParagraphPath) -> Option<&Arc<Paragraph>> {
        let Some((owner, list)) = path.owner() else {
            return self.sections.get(path.section())?.paragraphs.get(path.index());
        };
        let outer = self.paragraph(&owner.path)?;
        let (_, control) = outer.controls().find(|(at, _)| *at == owner.offset)?;
        control.lists.get(list)?.paragraphs.get(path.index())
    }

    /// `path`가 든 문단 목록. 고치면 그 목록을 품은 문단들도 새것이 되지만 자기 글은 그대로다.
    pub fn list_mut(&mut self, path: &ParagraphPath) -> Option<&mut Vec<Arc<Paragraph>>> {
        let Some((owner, list)) = path.owner() else {
            let section = self.sections.get_mut(path.section())?;
            return Some(&mut Arc::make_mut(section).paragraphs);
        };
        let outer = self.list_mut(&owner.path)?.get_mut(owner.path.index())?;
        let control = Arc::make_mut(outer).control_mut(owner.offset)?;
        Some(&mut control.lists.get_mut(list)?.paragraphs)
    }

    /// 컨트롤 안의 것까지 모든 문단을 문서 순서대로. 바깥 문단이 그 안의 문단보다 먼저 나온다.
    pub fn every_paragraph(&self) -> impl Iterator<Item = (ParagraphPath, &Arc<Paragraph>)> {
        let mut pending: Vec<_> = self.paragraphs().collect();
        pending.reverse();
        std::iter::from_fn(move || {
            let (path, paragraph) = pending.pop()?;
            let at = pending.len();
            pending.extend(paragraph.inside(&path));
            pending[at..].reverse();
            Some((path, paragraph))
        })
    }

    /// 본문 문단을 문서 순서대로
    pub fn paragraphs(&self) -> impl Iterator<Item = (ParagraphPath, &Arc<Paragraph>)> {
        self.sections.iter().enumerate().flat_map(|(section, content)| {
            let path = move |(index, content)| (ParagraphPath::body(section, index), content);
            content.paragraphs.iter().enumerate().map(path)
        })
    }
}
