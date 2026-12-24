use crate::{
    paragraph::Paragraph,
    position::ParagraphPath,
    source_token::SourceToken,
    style::{NumberingId, Styles},
};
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
    /// 개요 문단에 번호를 매기는 문단 번호. 없으면 매기지 않는다.
    pub outline: Option<NumberingId>,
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
        // 성진: 컨트롤 안의 목록은 아직 모델에 없다. 표의 내용을 담는 M2에서 여기부터 넓힌다.
        path.is_body()
            .then(|| self.sections.get(path.section())?.paragraphs.get(path.index()))?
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
