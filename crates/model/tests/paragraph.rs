#![allow(clippy::unwrap_used)]

use doocom_model::{
    paragraph::{Control, ControlKind, Inline, OBJECT, Paragraph, ShapeRun, Tab},
    source_token::SourceTokens,
    style::{CharShapeId, ParaShapeId, StyleId},
};
use std::sync::Arc;

const A: CharShapeId = CharShapeId(1);
const B: CharShapeId = CharShapeId(2);
const C: CharShapeId = CharShapeId(3);

/// "가나다라마바": 앞의 셋은 A, 뒤의 셋은 B, 끝 표시도 B
fn two_shapes() -> Paragraph {
    let mut p = Paragraph::new(ParaShapeId(7), StyleId(0), A);
    p.insert_text(0, "가나다라마바", None);
    p.set_shape(3..6, B);
    p.set_end_shape(B);
    p
}

fn runs(p: &Paragraph) -> Vec<(usize, CharShapeId)> {
    p.shapes()
        .iter()
        .map(|ShapeRun { start, shape }| (*start, *shape))
        .collect()
}

fn table() -> Inline {
    Inline::Control(Arc::new(Control {
        kind: ControlKind::Table,
        pair: None,
        source: None,
        lists: vec![],
        table: None,
        frame: None,
        object: None,
        setting: None,
    }))
}

#[test]
fn 경계에_넣은_글은_앞_글자의_모양을_따른다() {
    let mut p = two_shapes();
    p.insert_text(3, "x", None);
    assert_eq!(p.plain_text(), "가나다x라마바");
    assert_eq!(runs(&p), [(0, A), (4, B)]);
}

#[test]
fn 문단_처음에_넣은_글은_뒤_글자의_모양을_따른다() {
    let mut p = two_shapes();
    p.insert_text(0, "xy", None);
    assert_eq!(runs(&p), [(0, A), (5, B)]);
}

#[test]
fn 모양을_주면_넣은_글에만_쓴다() {
    let mut p = two_shapes();
    p.insert_text(1, "xy", Some(C));
    assert_eq!(runs(&p), [(0, A), (1, C), (3, A), (5, B)]);
    p.insert_text(8, "끝", Some(C));
    assert_eq!(runs(&p), [(0, A), (1, C), (3, A), (5, B), (8, C), (9, B)]);
}

#[test]
fn 넣었다_지우면_처음과_같다() {
    let original = two_shapes();
    for at in 0..=6 {
        for shape in [None, Some(C)] {
            let mut p = original.clone();
            let count = p.insert_text(at, "가\t나", shape);
            p.remove(at..at + count);
            assert_eq!(p, original, "{at}");
        }
    }
}

#[test]
fn 모양의_경계를_걸쳐_지운다() {
    let mut p = two_shapes();
    p.remove(2..4);
    assert_eq!(p.plain_text(), "가나마바");
    assert_eq!(runs(&p), [(0, A), (2, B)]);
    p.remove(0..4);
    assert!(p.is_empty());
    assert_eq!(runs(&p), [(0, B)]);
}

#[test]
fn 컨트롤과_탭은_글자_한_자리다() {
    let mut p = two_shapes();
    p.insert_inline(2, table(), None);
    p.insert_text(1, "\t", None);
    assert_eq!(p.len(), 8);
    assert_eq!(p.units()[3], OBJECT);
    assert_eq!(p.inlines(), [Inline::Tab(Tab::default()), table()]);
    assert_eq!(p.plain_text(), "가\t나다라마바");
    p.remove(1..2);
    assert_eq!(p.inlines(), [table()]);
}

#[test]
fn 문서에_담을_수_없는_글자는_넣지_않는다() {
    let mut p = Paragraph::new(ParaShapeId(0), StyleId(0), A);
    assert_eq!(p.insert_text(0, "a\u{0}b\u{fffc}c\nd\u{1b}", None), 5);
    assert_eq!(p.plain_text(), "abc\nd");
    assert!(p.inlines().is_empty());
}

#[test]
fn 나눴다_이으면_처음과_같다() {
    let mut original = two_shapes();
    original.insert_inline(4, table(), None);
    for at in 0..=original.len() {
        let mut head = original.clone();
        let tail = head.split_off(at);
        assert_eq!(head.len(), at);
        assert_eq!(tail.para_shape, original.para_shape);
        head.append(&tail);
        assert_eq!(head, original, "{at}");
    }
}

#[test]
fn 나뉜_뒷문단은_원본_이름표를_물려받지_않는다() {
    let mut p = two_shapes();
    let token = SourceTokens::new().issue();
    p.source = Some(token);
    let tail = p.split_off(2);
    assert_eq!((p.source, tail.source), (Some(token), None));
    assert_eq!(runs(&p), [(0, A)]);
}

#[test]
fn 보충_문자_사이는_자리가_아니다() {
    let mut p = Paragraph::new(ParaShapeId(0), StyleId(0), A);
    p.insert_text(0, "a😀b", None);
    let boundaries: Vec<bool> = (0..=5).map(|at| p.is_boundary(at)).collect();
    assert_eq!(boundaries, [true, true, false, true, true, false]);
}

#[test]
fn 문서에_담을_수_없는_글자는_빼고_넣는다() {
    let mut p = Paragraph::new(ParaShapeId(0), StyleId(0), A);
    // XML 1.0은 제어 문자와 U+FFFE, U+FFFF를 금지한다. U+FFFC는 컨트롤의 자리로 쓴다.
    assert_eq!(p.insert_text(0, "가\u{1}\u{fffc}\u{fffe}\u{ffff}나\t😀", None), 5);
    assert_eq!(p.plain_text(), "가나\t😀");
    assert_eq!(doocom_model::paragraph::storable("\u{1}가\u{ffff}"), "가");
}
