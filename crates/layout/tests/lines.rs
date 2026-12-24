//! 저장된 줄이 없을 때의 줄 나눔과 줄 높이

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    paragraph::Paragraph,
    style::{Alignment, BreakUnit, CharShape, CharShapeId, LineSpacing, ParaShape, PerScript},
};

/// 한 문단의 줄 시작 자리들
fn starts(text: &str, para: ParaShape, shape: CharShape) -> Vec<usize> {
    let pages = Sample::with_shapes(vec![shape], vec![para]).paragraph(text).layout();
    pages
        .iter()
        .flat_map(|page| page.lines().iter().map(|line| line.line.start))
        .collect()
}

fn by_word() -> ParaShape {
    ParaShape {
        hangul_break: BreakUnit::Word,
        ..para_shape()
    }
}

#[test]
fn 글자_단위로는_꽉_찰_때까지_넣는다() {
    assert_eq!(starts(&hangul(25), para_shape(), char_shape()), [0, 10, 20]);
    assert_eq!(starts("", para_shape(), char_shape()), [0]);
}

#[test]
fn 어절_단위로는_빈칸_뒤에서_나눈다() {
    // 4000 + 300 + 4000 + 300 = 8600이라 세 글자(3000)는 넘친다.
    assert_eq!(starts("가나다라 마바사아 자차카", by_word(), char_shape()), [0, 10]);
    // 영어 낱말은 글자 단위에서도 나누지 않는다: 한글 8자(8000) + 다섯 자(2500)
    assert_eq!(starts("가나다라마바사아hello", para_shape(), char_shape()), [0, 8]);
}

#[test]
fn 줄_끝의_빈칸은_넘쳐도_다음_줄로_가지_않는다() {
    assert_eq!(starts("가나다라마바사아자차  카", para_shape(), char_shape()), [0, 12]);
}

#[test]
fn 한_줄보다_긴_낱말은_글자에서_나눈다() {
    assert_eq!(starts(&hangul(25), by_word(), char_shape()), [0, 10, 20]);
    assert_eq!(starts(&"a".repeat(45), para_shape(), char_shape()), [0, 20, 40]);
}

#[test]
fn 닫는_부호는_줄_머리에_여는_부호는_줄_끝에_오지_않는다() {
    assert_eq!(starts("가나다라마바사아자차.카", para_shape(), char_shape()), [0, 9]);
    // 9자(9000) + 여는 괄호(300) 뒤의 글자가 넘치면 괄호째 넘긴다.
    assert_eq!(starts("가나다라마바사아자(차)", para_shape(), char_shape()), [0, 9]);
}

#[test]
fn 줄_나눔_글자_뒤에서_새_줄이_시작한다() {
    assert_eq!(starts("가\n나\n", para_shape(), char_shape()), [0, 2, 4]);
}

#[test]
fn 들여쓰기는_첫_줄을_내어쓰기는_나머지_줄을_좁힌다() {
    let indent = |value| ParaShape {
        indent: HwpUnit(value).into(),
        ..para_shape()
    };
    assert_eq!(starts(&hangul(25), indent(2000), char_shape()), [0, 8, 18]);
    assert_eq!(starts(&hangul(25), indent(-2000), char_shape()), [0, 10, 18]);
    let margins = ParaShape {
        margin_left: HwpUnit(1000).into(),
        margin_right: HwpUnit(2000).into(),
        ..para_shape()
    };
    assert_eq!(starts(&hangul(16), margins, char_shape()), [0, 7, 14]);
}

/// 남는 폭 1500이면 들여 쓰고 1050이면 들여 쓰지 않는다(`issue7816/indent_room_boundary`를 한글 2020이 만든 PDF).
#[test]
fn 들여_쓰고_남는_자리가_없으면_들여_쓰지_않는다() {
    let indent = |value| ParaShape {
        indent: HwpUnit(value).into(),
        ..para_shape()
    };
    assert_eq!(starts(&hangul(5), indent(8500), char_shape()), [0, 1]);
    assert_eq!(starts(&hangul(5), indent(8950), char_shape()), [0]);
    assert_eq!(starts(&hangul(12), indent(-8500), char_shape()), [0, 10, 11]);
    assert_eq!(starts(&hangul(12), indent(-8950), char_shape()), [0, 10]);
    // 그릴 때도 같다.
    let first_x = |value| {
        let sample = Sample::with_shapes(vec![char_shape()], vec![indent(value)]).paragraph("가나");
        let page = sample.layout().iter().next().unwrap().clone();
        page.glyphs()[0].x
    };
    assert_eq!((first_x(8500), first_x(8950)), (9500.0, 1000.0));
}

#[test]
fn 장평과_자간과_상대_크기가_폭을_바꾼다() {
    let shape = |ratio, spacing, relative| CharShape {
        ratio: PerScript([ratio; 7]),
        spacing: PerScript([spacing; 7]),
        relative_size: PerScript([relative; 7]),
        ..char_shape()
    };
    assert_eq!(starts(&hangul(25), para_shape(), shape(50, 0, 100)), [0, 20]);
    // 글자마다 1100이라 9자(9900)
    assert_eq!(starts(&hangul(12), para_shape(), shape(100, 10, 100)), [0, 9]);
    assert_eq!(starts(&hangul(25), para_shape(), shape(100, 0, 50)), [0, 20]);
}

#[test]
fn 빈칸을_줄일_수_있으면_더_넣는다() {
    // 9자와 빈칸 넷 = 10200. 빈칸을 원래의 50%까지 줄이면 9600이라 한 줄에 든다.
    let text = "가 나 다 라 마바사아자";
    assert_eq!(starts(text, by_word(), char_shape()), [0, 8]);
    assert_eq!(
        starts(
            text,
            ParaShape {
                condense: 50,
                ..by_word()
            },
            char_shape()
        ),
        [0]
    );
}

#[test]
fn 줄_높이는_가장_큰_글자를_따르고_간격은_줄_간격_설정을_따른다() {
    let line_of = |line_spacing| {
        let big = CharShape {
            size: HwpUnit(2000),
            ..char_shape()
        };
        let sample = Sample::with_shapes(
            vec![char_shape(), big],
            vec![ParaShape {
                line_spacing,
                ..para_shape()
            }],
        );
        let pages = sample
            .paragraph_with("가나다", vec![], |p: &mut Paragraph| {
                p.set_shape(1..2, CharShapeId(1))
            })
            .layout();
        let line = pages.iter().next().unwrap().lines()[0].line;
        (line.height.0, line.baseline.0, line.spacing.0)
    };
    assert_eq!(line_of(LineSpacing::Percent(160)), (2000, 1700, 1200));
    assert_eq!(line_of(LineSpacing::Fixed(HwpUnit(2500))), (2000, 1700, 500));
    assert_eq!(line_of(LineSpacing::BetweenLines(HwpUnit(300))), (2000, 1700, 300));
    assert_eq!(line_of(LineSpacing::AtLeast(HwpUnit(1500))), (2000, 1700, 0));
}

#[test]
fn 쪽이_차면_다음_쪽으로_넘긴다() {
    let pages = Sample::new().paragraph(&hangul(75)).layout();
    let expected: Vec<Vec<(usize, usize, i32)>> = vec![
        (0..6).map(|i| (0, i * 10, 1600 * i as i32)).collect(),
        vec![(0, 60, 0), (0, 70, 1600)],
    ];
    // 여섯째 줄은 8000에서 시작해 9000에서 끝난다. 줄 아래의 간격은 쪽을 넘쳐도 된다.
    assert_eq!(places(&pages), expected);
}

#[test]
fn 문단_위아래_간격을_둔다() {
    let shape = ParaShape {
        space_before: HwpUnit(300).into(),
        space_after: HwpUnit(200).into(),
        ..para_shape()
    };
    let pages = Sample::with_shapes(vec![char_shape()], vec![shape])
        .paragraph("가")
        .paragraph("나")
        .layout();
    assert_eq!(places(&pages), [[(0, 0, 300), (1, 0, 300 + 1600 + 200 + 300)]]);
}

#[test]
fn 글자의_자리는_정렬을_따른다() {
    // "가 나다라마바사아자차카": 어절 단위라 첫 줄은 "가 "(1300, 끝 빈칸을 빼면 1000)
    let xs = |alignment| -> Vec<f64> {
        let shape = ParaShape { alignment, ..by_word() };
        let pages = Sample::with_shapes(vec![char_shape()], vec![shape])
            .paragraph("가나 다라 마바사아자차카타")
            .layout();
        let first = pages.iter().next().unwrap();
        first.glyphs().iter().take(5).map(|glyph| glyph.x).collect()
    };
    // 본문은 왼쪽 여백 1000에서 시작한다. 첫 줄 "가나 다라"의 폭은 4300이다.
    assert_eq!(xs(Alignment::Left), [1000.0, 2000.0, 3000.0, 3300.0, 4300.0]);
    assert_eq!(xs(Alignment::Right)[0], 1000.0 + 5700.0);
    assert_eq!(xs(Alignment::Center)[0], 1000.0 + 2850.0);
    // 양쪽 정렬은 남는 5700을 빈칸이 갖는다.
    assert_eq!(xs(Alignment::Justify), [1000.0, 2000.0, 3000.0, 9000.0, 10000.0]);
}

#[test]
fn 양쪽_정렬의_마지막_줄은_벌리지_않는다() {
    let shape = ParaShape {
        alignment: Alignment::Justify,
        indent: HwpUnit(500).into(),
        ..by_word()
    };
    let sample = Sample::with_shapes(vec![char_shape()], vec![shape]).paragraph("가 나\n다 라");
    let page = sample.layout().iter().next().unwrap().clone();
    let xs: Vec<f64> = page
        .glyphs()
        .iter()
        .filter(|g| g.character != ' ')
        .map(|g| g.x)
        .collect();
    // 첫 줄은 들여쓰기 500만큼 밀리고, 스스로 끊은 줄도 문단 끝처럼 벌리지 않는다.
    assert_eq!(xs, [1500.0, 2800.0, 1000.0, 2300.0]);
}

#[test]
fn 보충_문자는_두_줄로_쪼개지지_않는다() {
    // 𠀀은 UTF-16으로 두 단위다. 한 줄에 한 글자가 들어가는 너비와, 한 글자도 다 들어가지 않는 너비에서 본다.
    for margin in [8500, 9500] {
        let narrow = ParaShape {
            margin_right: HwpUnit(margin).into(),
            ..para_shape()
        };
        assert_eq!(starts("𠀀𠀀가", narrow, char_shape()), [0, 2, 4], "{margin}");
    }
}
