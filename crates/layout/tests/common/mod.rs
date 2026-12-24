//! 손으로 계산하기 쉬운 문서. 본문 너비 10,000에 10pt(1,000)라서 시험용 글꼴의 한글이 한 줄에 10자 들어간다. 본문 높이는 10,000이고 줄마다 1,600(높이 1,000 + 간격 600)이라 한 쪽에 6줄이다.

#![allow(dead_code, clippy::unwrap_used)]

use doocom_fonts::Fonts;
use doocom_geom::{color::Color, unit::HwpUnit};
use doocom_layout::{Layouter, Pages};
use doocom_model::{
    document::{Document, PageSetup, Section},
    paragraph::Paragraph,
    position::{ParagraphPath, Position},
    source_token::SourceTokens,
    stored_layout::{Line, StoredLayout},
    style::*,
};
use std::sync::Arc;

pub const HANGUL: &str = "가나다라마바사아자차카타파하거너더러머버서어저처커터퍼허고노도로모보소오조초코토포호";

pub fn char_shape() -> CharShape {
    CharShape {
        font: PerScript::default(),
        size: HwpUnit(1000),
        ratio: PerScript([100; 7]),
        spacing: PerScript::default(),
        relative_size: PerScript([100; 7]),
        offset: PerScript::default(),
        bold: false,
        italic: false,
        color: Color::BLACK,
    }
}

pub fn para_shape() -> ParaShape {
    ParaShape {
        alignment: Alignment::Left,
        indent: HwpUnit(0),
        margin_left: HwpUnit(0),
        margin_right: HwpUnit(0),
        space_before: HwpUnit(0),
        space_after: HwpUnit(0),
        line_spacing: LineSpacing::Percent(160),
        hangul_break: BreakUnit::Character,
        condense: 0,
    }
}

pub struct Sample {
    pub document: Document,
    stored: StoredLayout,
    tokens: SourceTokens,
}

impl Sample {
    pub fn new() -> Self {
        Self::with_shapes(vec![char_shape()], vec![para_shape()])
    }

    pub fn with_shapes(char_shapes: Vec<CharShape>, para_shapes: Vec<ParaShape>) -> Self {
        let mut tokens = SourceTokens::new();
        let page = PageSetup {
            width: HwpUnit(12000),
            height: HwpUnit(14000),
            left: HwpUnit(1000),
            right: HwpUnit(1000),
            top: HwpUnit(1500),
            bottom: HwpUnit(1500),
            header: HwpUnit(500),
            footer: HwpUnit(500),
            gutter: HwpUnit(0),
        };
        let section = Section {
            page,
            paragraphs: vec![],
            source: Some(tokens.issue()),
        };
        let styles = Arc::new(Styles {
            fonts: PerScript::default(),
            char_shapes,
            para_shapes,
        });
        let document = Document {
            sections: vec![Arc::new(section)],
            styles,
        };
        Sample {
            document,
            stored: StoredLayout::default(),
            tokens,
        }
    }

    /// 저장된 줄이 없는 문단
    pub fn paragraph(self, text: &str) -> Self {
        self.stored_paragraph(text, &[])
    }

    /// 줄마다 (시작 자리, 위치)가 저장돼 있던 문단
    pub fn stored_paragraph(self, text: &str, lines: &[(usize, i32)]) -> Self {
        let line = |(start, top): &(usize, i32)| Line {
            start: *start,
            top: HwpUnit(*top),
            ..stored_line()
        };
        self.paragraph_with(text, lines.iter().map(line).collect(), |_| {})
    }

    pub fn paragraph_with(mut self, text: &str, lines: Vec<Line>, change: impl FnOnce(&mut Paragraph)) -> Self {
        let mut paragraph = Paragraph::new(ParaShapeId(0), StyleId(0), CharShapeId(0));
        paragraph.insert_text(0, text, None);
        change(&mut paragraph);
        let token = self.tokens.issue();
        paragraph.source = Some(token);
        if !lines.is_empty() {
            self.stored.lines.insert(token, lines.into());
        }
        Arc::make_mut(&mut self.document.sections[0])
            .paragraphs
            .push(Arc::new(paragraph));
        self
    }

    pub fn layouter(&self) -> Layouter {
        let stored = StoredLayout {
            opened: self.document.clone(),
            lines: self.stored.lines.clone(),
        };
        Layouter::new(stored, fonts())
    }

    pub fn layout(&self) -> Pages {
        self.layouter().layout(&self.document, None)
    }
}

/// 한글이 적었을 법한 줄. 우리 계산과 구별되도록 기준선만 다르다.
pub fn stored_line() -> Line {
    Line {
        start: 0,
        top: HwpUnit(0),
        height: HwpUnit(1000),
        text_height: HwpUnit(1000),
        baseline: HwpUnit(777),
        spacing: HwpUnit(600),
        left: HwpUnit(0),
        width: HwpUnit(10000),
        flags: 0x60000,
    }
}

pub fn fonts() -> Fonts {
    Fonts::from_file(std::fs::read("../../tests/fonts/test.ttf").unwrap().into(), 0).unwrap()
}

pub fn hangul(count: usize) -> String {
    HANGUL.chars().cycle().take(count).collect()
}

pub fn edit(document: &Document, index: usize, change: impl FnOnce(&mut Paragraph)) -> Document {
    let mut document = document.clone();
    change(Arc::make_mut(
        &mut Arc::make_mut(&mut document.sections[0]).paragraphs[index],
    ));
    document
}

pub fn at(paragraph: usize, offset: usize) -> Position {
    Position {
        path: ParagraphPath { section: 0, paragraph },
        offset,
    }
}

/// 쪽마다 줄의 (문단, 시작 자리, 위치)
pub fn places(pages: &Pages) -> Vec<Vec<(usize, usize, i32)>> {
    let line = |line: &doocom_layout::PageLine| (line.path.paragraph, line.line.start, line.line.top.0);
    pages
        .iter()
        .map(|page| page.lines().iter().map(line).collect())
        .collect()
}
