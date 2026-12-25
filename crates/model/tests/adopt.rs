//! 원본이 없는 문서를 빈 문서에 얹을 때 저장된 줄을 지키는가

#![allow(clippy::unwrap_used)]

use doocom_geom::unit::HwpUnit;
use doocom_model::{
    document::{Document, Section},
    paragraph::{Control, ControlKind, Inline, List, ListRole, Paragraph, Setting},
    position::{ParagraphPath, Position},
    save::adopt,
    stored_layout::{Line, SettledLayout},
};
use std::sync::Arc;

fn text(own: &str) -> Paragraph {
    let mut out = Paragraph::new(Default::default(), Default::default(), Default::default());
    out.insert_text(0, own, None);
    out
}

fn document(first: Paragraph) -> Document {
    let mut section = Section {
        page: Default::default(),
        outline: None,
        setup: Default::default(),
        paragraphs: vec![Arc::new(first), Arc::new(text("다음"))],
        source: None,
    };
    section.setup.hide_empty_lines = true;
    Document {
        sections: vec![Arc::new(section)],
        ..Document::default()
    }
}

fn inside(offset: usize) -> ParagraphPath {
    let path = ParagraphPath::body(0, 0);
    ParagraphPath::inside(&Position { path, offset }, 0, 0)
}

fn lines(starts: &[usize]) -> Arc<[Line]> {
    let line = |(index, start): (usize, &usize)| Line {
        start: *start,
        top: HwpUnit(60_000 + index as i32 * 1600),
        ..Line::default()
    };
    starts.iter().enumerate().map(line).collect()
}

#[test]
fn 앞에_정의를_놓으면_저장된_줄의_자리도_그만큼_밀린다() {
    // `가나다[표]라마`. 표의 칸에도 저장된 줄이 있다.
    let mut first = text("가나다라마");
    let mut table = Control::of(ControlKind::Other, None);
    table.lists.push(List {
        role: ListRole::Other,
        paragraphs: vec![Arc::new(text("칸"))],
    });
    first.insert_inline(3, Inline::Control(Arc::new(table)), None);
    let mut settled = SettledLayout::default();
    settled.lines.insert(ParagraphPath::body(0, 0), lines(&[0, 4]));
    settled.lines.insert(inside(3), lines(&[0]));
    settled.lines.insert(ParagraphPath::body(0, 1), lines(&[0]));

    let mut blank = text("");
    for (at, kind, setting) in [
        (0, ControlKind::SectionStart, None),
        (1, ControlKind::Columns, Some(Setting::Columns(Default::default()))),
    ] {
        blank.insert_inline(at, Inline::Control(Arc::new(Control::of(kind, setting))), None);
    }
    let (made, moved, _) = adopt(&document(first), &settled, &document(blank));
    // 구역 정의와 단 설정이 앞에 놓여 둘씩 밀린다. 첫 줄은 그것들까지 품으므로 0에서 시작한다.
    assert_eq!(made.sections[0].paragraphs[0].len(), 8);
    let mut expected = SettledLayout::default();
    expected.lines.insert(ParagraphPath::body(0, 0), lines(&[0, 6]));
    expected.lines.insert(inside(5), lines(&[0]));
    expected.lines.insert(ParagraphPath::body(0, 1), lines(&[0]));
    assert_eq!(moved, expected);
}
