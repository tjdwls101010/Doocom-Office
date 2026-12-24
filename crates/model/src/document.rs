use crate::{paragraph::Paragraph, position::ParagraphPath, source_token::SourceToken, style::Styles};
use doocom_geom::unit::HwpUnit;
use std::sync::Arc;

/// 문서 하나. 복제해도 문단은 공유하므로 싸다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Document {
    pub sections: Vec<Arc<Section>>,
    pub styles: Arc<Styles>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub page: PageSetup,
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

impl Document {
    pub fn paragraph(&self, path: &ParagraphPath) -> Option<&Arc<Paragraph>> {
        self.sections.get(path.section)?.paragraphs.get(path.paragraph)
    }

    /// 본문 문단을 문서 순서대로
    pub fn paragraphs(&self) -> impl Iterator<Item = (ParagraphPath, &Arc<Paragraph>)> {
        self.sections.iter().enumerate().flat_map(|(section, content)| {
            let path = move |(paragraph, content)| (ParagraphPath { section, paragraph }, content);
            content.paragraphs.iter().enumerate().map(path)
        })
    }
}
