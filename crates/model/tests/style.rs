//! 모양 표

use doocom_geom::unit::HwpUnit;
use doocom_model::style::{CharShape, CharShapeId, Measure, NamedStyle, ParaShapeId, StyleId, StyleKind, Styles};

/// 기대값은 한글 2020이 만든 PDF에서 잰 왼쪽 자리다(`issue7816`의 `base_charpr0_20pt`와 `base_style_charpr_20pt`).
#[test]
fn 글자_수로_정한_길이는_바탕글의_글자_크기를_따른다() {
    let of_size = |size| CharShape {
        size: HwpUnit(size),
        ..CharShape::default()
    };
    let styles = |base| Styles {
        char_shapes: vec![of_size(2000), of_size(1000)],
        named: vec![NamedStyle {
            name: "바탕글".into(),
            english_name: "Normal".into(),
            kind: StyleKind::Paragraph,
            para_shape: ParaShapeId(0),
            char_shape: CharShapeId(base),
            next: StyleId(0),
            language: 1042,
            locked: false,
        }],
        ..Styles::default()
    };
    for (count, at_ten_points, at_twenty_points) in [(100, 500, 1000), (500, 2500, 5000), (2000, 10_000, 20_000)] {
        assert_eq!(styles(1).length(Measure::Characters(count)), HwpUnit(at_ten_points));
        assert_eq!(styles(0).length(Measure::Characters(count)), HwpUnit(at_twenty_points));
    }
    assert_eq!(styles(0).length(Measure::Length(HwpUnit(300))), HwpUnit(300));
    // 바탕글이 없는 깨진 문서와 터무니없는 값
    assert_eq!(Styles::default().length(Measure::Characters(100)), HwpUnit(500));
    assert_eq!(styles(0).length(Measure::Characters(i32::MAX)), HwpUnit(i32::MAX));
}
