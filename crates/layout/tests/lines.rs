//! 저장된 줄이 없을 때의 줄 나눔과 줄 높이

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_fonts::Fonts;
use doocom_geom::unit::HwpUnit;
use doocom_layout::Layouter;
use doocom_model::{paragraph::Paragraph, style::*};
use std::sync::Arc;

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
    // 4000 + 500 + 4000 + 500 = 9000이라 세 글자(3000)는 넘친다.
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
    // 9자와 빈칸 넷 = 11000. 빈칸을 원래의 50%까지 줄이면 10000이라 한 줄에 든다.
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
    // "가 나다라마바사아자차카": 어절 단위라 첫 줄은 "가 "(1500, 끝 빈칸을 빼면 1000)
    let xs = |alignment| -> Vec<f64> {
        let shape = ParaShape { alignment, ..by_word() };
        let pages = Sample::with_shapes(vec![char_shape()], vec![shape])
            .paragraph("가나 다라 마바사아자차카타")
            .layout();
        let first = pages.iter().next().unwrap();
        first.glyphs().iter().take(5).map(|glyph| glyph.x).collect()
    };
    // 본문은 왼쪽 여백 1000에서 시작한다. 첫 줄 "가나 다라"의 폭은 4500이다. 글꼴의 빈칸은 300이지만 한글은 빈칸을 늘 반각으로 센다.
    assert_eq!(xs(Alignment::Left), [1000.0, 2000.0, 3000.0, 3500.0, 4500.0]);
    assert_eq!(xs(Alignment::Right)[0], 1000.0 + 5500.0);
    assert_eq!(xs(Alignment::Center)[0], 1000.0 + 2750.0);
    // 양쪽 정렬은 남는 5500을 빈칸이 갖는다.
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
    assert_eq!(xs, [1500.0, 3000.0, 1000.0, 2500.0]);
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

#[test]
fn 자간은_글자의_폭에_비례하고_줄의_마지막_글자는_세지_않는다() {
    let spaced = |percent| CharShape {
        spacing: PerScript([percent; 7]),
        ..char_shape()
    };
    // 로마자는 500이라 10%면 50이고, 1/1800인치 격자에 맞춰 52가 된다. 552 × 17 + 500 = 9884라 18자가 든다. 글자 크기에 비례한다면 16자다.
    assert_eq!(starts(&"a".repeat(40), para_shape(), spaced(10)), [0, 18, 36]);
    // 1112 × 8 + 1000 = 9896이라 9자가 든다. 마지막 자간까지 세면 10008이라 넘친다.
    assert_eq!(starts(&hangul(12), para_shape(), spaced(11)), [0, 9]);
}

#[test]
fn 빈칸을_줄여_채운_줄에는_새_낱말을_넣지_않는다() {
    let shape = ParaShape {
        condense: 100,
        ..by_word()
    };
    // "마바사아"까지 정확히 10000이다. 빈칸을 다 줄이면 "자"도 들어갈 자리가 생기지만 한글은 넣지 않는다.
    assert_eq!(starts("가 나 다 라 마바사아 자", shape, char_shape()), [0, 13]);
}

#[test]
fn 줄_끝에_매다는_빈칸은_둘까지다() {
    let text = format!("{}    나", hangul(10));
    assert_eq!(starts(&text, para_shape(), char_shape()), [0, 12]);
}

#[test]
fn 여는_부호는_그다음_글자를_따라_붙거나_나뉜다() {
    let with = |count, rest: &str| starts(&format!("{}{rest}", hangul(count)), para_shape(), char_shape());
    // 숫자 뒤의 괄호 안이 한글이면 괄호 앞에서 나뉘고, 영문과 숫자면 한 낱말이다.
    assert_eq!(with(8, "30(가나)"), [0, 10]);
    assert_eq!(with(7, "Rec(2006)"), [0, 7]);
    // 금칙 목록에 없는 부호는 줄 머리에 온다.
    assert_eq!(with(10, "/"), [0, 10]);
    assert_eq!(with(10, "."), [0, 9]);
}

#[test]
fn 탭은_단의_왼쪽_끝에서_잰_자리에_선다() {
    let x_of = |stops: Vec<TabStop>, text: &str| {
        let mut sample = Sample::new();
        let own = TabStops {
            stops,
            ..TabStops::default()
        };
        Arc::make_mut(&mut sample.document.styles).tab_stops = vec![own];
        let pages = sample.paragraph(text).layout();
        let page = pages.iter().next().unwrap().clone();
        page.glyphs().iter().find(|glyph| glyph.character == '나').unwrap().x
    };
    let stop = |position, alignment| TabStop {
        position: HwpUnit(position).into(),
        alignment,
        leader: None,
    };
    // 본문은 1000에서 시작한다. 정한 자리가 없으면 4000마다 선다.
    assert_eq!(x_of(vec![], "가\t나다"), 1000.0 + 4000.0);
    assert_eq!(x_of(vec![stop(6000, TabAlignment::Left)], "가\t나다"), 7000.0);
    assert_eq!(x_of(vec![stop(8000, TabAlignment::Right)], "가\t나다"), 9000.0 - 2000.0);
    assert_eq!(
        x_of(vec![stop(8000, TabAlignment::Center)], "가\t나다"),
        9000.0 - 1000.0
    );
    // 오른쪽 탭의 자리가 줄 밖이면 줄 끝에 맞춘다. 차례의 쪽 번호가 그렇다.
    assert_eq!(
        x_of(vec![stop(30000, TabAlignment::Right)], "가\t나다"),
        11000.0 - 2000.0
    );
}

#[test]
fn 탭_채움은_가운뎃점을_탭의_끝에_맞춰_놓는다() {
    let mut sample = Sample::new();
    let own = TabStops {
        stops: vec![TabStop {
            position: HwpUnit(8000).into(),
            alignment: TabAlignment::Right,
            leader: Some(LineKind::Dot),
        }],
        ..TabStops::default()
    };
    Arc::make_mut(&mut sample.document.styles).tab_stops = vec![own];
    let pages = sample.paragraph("가\t나").layout();
    let page = pages.iter().next().unwrap().clone();
    let glyphs = page.glyphs();
    let dots: Vec<f64> = glyphs
        .iter()
        .filter(|own| own.character == '·')
        .map(|own| own.x)
        .collect();
    // '가'는 2000에서 끝나고 '나'는 8000에서 시작한다. 그 사이를 글자 크기의 1/4(250)마다 채우고 마지막 점의 다음 자리가 '나'다.
    assert_eq!((dots.len(), dots[0], dots[dots.len() - 1]), (24, 2000.0, 7750.0));
}

#[test]
fn 세로_정렬은_줄의_기준선을_옮기고_글자는_제자리에_있다() {
    let of = |vertical_alignment| {
        let shape = ParaShape {
            vertical_alignment,
            ..para_shape()
        };
        let pages = Sample::with_shapes(vec![char_shape()], vec![shape])
            .paragraph("가")
            .layout();
        let page = pages.iter().next().unwrap().clone();
        (page.lines()[0].line.baseline.0, page.glyphs()[0].y)
    };
    let (baseline, y) = of(VerticalAlignment::Baseline);
    assert_eq!(baseline, 850);
    // 줄에 글자 크기가 하나뿐이면 어느 정렬이든 글자는 같은 곳에 그려진다.
    assert_eq!(of(VerticalAlignment::Top), (0, y));
    assert_eq!(of(VerticalAlignment::Center), (500, y));
    assert_eq!(of(VerticalAlignment::Bottom), (1000, y));
}

#[test]
fn 글머리표만큼_줄이_좁아진다() {
    let with = |auto_indent| {
        let shape = ParaShape {
            heading: Heading::Bullet {
                bullet: BulletId(1),
                level: 0,
            },
            ..para_shape()
        };
        let mut sample = Sample::with_shapes(vec![char_shape()], vec![shape]);
        let bullet = Bullet {
            head: ParaHead {
                auto_indent,
                text_offset: TextOffset::Percent(50),
                ..ParaHead::default()
            },
            character: '●',
            ..Bullet::default()
        };
        Arc::make_mut(&mut sample.document.styles).bullets = vec![bullet].into();
        let pages = sample.paragraph(&hangul(25)).layout();
        let page = pages.iter().next().unwrap().clone();
        page.lines().iter().map(|line| line.line.start).collect::<Vec<_>>()
    };
    // 기호는 전각 1000이고 본문과의 거리가 500이라 첫 줄에 8500이 남는다.
    assert_eq!(with(false), [0, 8, 18]);
    assert_eq!(with(true), [0, 8, 16, 24]);
}

#[test]
fn 한_줄로_입력하는_칸에서는_스스로_끊은_곳에서만_나뉜다() {
    let mut paragraph = Paragraph::new(ParaShapeId(0), StyleId(0), CharShapeId(0));
    paragraph.insert_text(0, &format!("{}\n나", hangul(15)), None);
    let sample = Sample::new();
    let styles = &sample.document.styles;
    let mut layouter = sample.layouter();
    let mut of = |wrap| {
        let (lines, _) = layouter.break_paragraph(&paragraph, styles, HwpUnit(10000), wrap);
        lines.iter().map(|line| line.start).collect::<Vec<_>>()
    };
    assert_eq!(of(Wrap::Break), [0, 10, 16]);
    assert_eq!(of(Wrap::Squeeze), [0, 16]);
}

/// `KoPub돋움체 Light`의 한글은 0.872em이라 한 줄에 11자, 적힌 대체 글꼴 `한컴바탕`은 1em이라 10자다. 파일에는 대체 글꼴이 적혀 있어도 저장된 줄이 11자씩이면 원래 글꼴로 잰 것이다.
#[test]
fn 저장된_줄로_어느_글꼴로_쟀는지_안다() {
    let face = FontFace {
        name: "KoPub돋움체 Light".into(),
        kind: FontKind::TrueType,
        substitute: Some(("한컴바탕".into(), FontKind::TrueType)),
    };
    let build = |starts: [usize; 3]| {
        let mut sample = Sample::new();
        Arc::make_mut(&mut sample.document.styles).fonts = PerScript([const { vec![] }; 7]);
        for fonts in &mut Arc::make_mut(&mut sample.document.styles).fonts.0 {
            fonts.push(face.clone());
        }
        (0..6).fold(sample, |sample, _| {
            sample.stored_paragraph(&hangul(30), &starts.map(|start| (start, start as i32 * 100)))
        })
    };
    let new_line = |starts| {
        let sample = build(starts);
        let mut layouter = Layouter::new(sample.stored_layout(), Fonts::installed().unwrap());
        let paragraph = &sample.document.sections[0].paragraphs[0];
        let (lines, known) = layouter.break_paragraph(paragraph, &sample.document.styles, HwpUnit(10000), Wrap::Break);
        assert!(known);
        lines.iter().map(|line| line.start).collect::<Vec<_>>()
    };
    assert_eq!(new_line([0, 11, 22]), [0, 11, 22]);
    assert_eq!(new_line([0, 10, 20]), [0, 10, 20]);
}

/// "글꼴에 어울리는 빈칸"을 켜면 글꼴의 빈칸을 쓴다. 시험 글꼴의 빈칸은 300이다. 한글의 글꼴 `고딕`에는 빈칸의 폭이 없어 절반으로 센다.
#[test]
fn 글꼴에_어울리는_빈칸은_글꼴의_폭이다() {
    let own_space = CharShape {
        font_space: true,
        ..char_shape()
    };
    // 9000 + 300이라 열째 글자가 넘친다. 반각이면 9500이다.
    let text = format!("{} {}", hangul(9), "aa");
    assert_eq!(starts(&text, by_word(), own_space.clone()), [0, 10]);
    let text = format!("{} {}", hangul(9), "a");
    assert_eq!(starts(&text, by_word(), own_space.clone()), [0]);

    let mut sample = Sample::with_shapes(vec![own_space], vec![by_word()]);
    let gothic = FontFace {
        name: "고딕".into(),
        kind: FontKind::Hancom,
        substitute: None,
    };
    Arc::make_mut(&mut sample.document.styles).fonts = PerScript([(); 7].map(|()| vec![gothic.clone()]));
    let mut paragraph = Paragraph::new(ParaShapeId(0), StyleId(0), CharShapeId(0));
    // 빈칸과 로마자가 모두 반각이라 스무 자가 한 줄에 든다.
    paragraph.insert_text(0, "aaaa aaaa aaaa aaaaa aaaa", None);
    let mut layouter = Layouter::new(sample.stored_layout(), Fonts::installed().unwrap());
    let (lines, _) = layouter.break_paragraph(&paragraph, &sample.document.styles, HwpUnit(10000), Wrap::Break);
    assert_eq!(lines.iter().map(|line| line.start).collect::<Vec<_>>(), [0, 21]);
}
