//! 문단과 쪽을 두르는 테두리와 배경. 기대값은 한글 PDF에서 잰 규칙(`docs/layout-rules.md`의 「문단의 테두리와 배경」, 「쪽의 테두리와 배경」)으로 손으로 계산한 것이다. 본문은 쪽의 (1000, 2000)에서 (11000, 12000)까지다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_geom::{
    color::Color,
    drawing::{Fill as Paint, Item, Path, Segment},
    unit::HwpUnit,
};
use doocom_layout::{Mark, Page};
use doocom_model::{
    columns::{ColumnWidths, Columns},
    number::Hidden,
    paragraph::{Control, ControlKind, Inline, Setting},
    section_setup::{BorderBase, FirstPage, PageBorder, Shown},
    style::*,
    table::Sides,
};
use std::sync::Arc;

const RED: Color = Color {
    red: 255,
    green: 0,
    blue: 0,
};

/// 0.12mm(3점)의 선으로 두르고 붉게 칠한다.
fn boxed() -> BorderFill {
    let border = Some(Border {
        kind: LineKind::Solid,
        width: 1,
        color: RED,
    });
    BorderFill {
        left: border,
        right: border,
        top: border,
        bottom: border,
        fill: Fill {
            solid: Some(SolidFill {
                color: Some(RED),
                hatch: None,
                alpha: 0,
            }),
            ..Fill::default()
        },
        ..BorderFill::default()
    }
}

fn paths(page: &Page) -> Vec<Path> {
    let path = |mark| match mark {
        Mark::Item(Item::Path(path)) => Some(path),
        _ => None,
    };
    page.scene().into_iter().filter_map(path).collect()
}

fn ends(path: &Path) -> Vec<f64> {
    let at = |segment: &Segment| match segment {
        Segment::Move(at) | Segment::Line(at) => vec![at.x, at.y],
        _ => vec![],
    };
    path.segments.iter().flat_map(at).collect()
}

/// 선마다의 (x1, y1, x2, y2)
fn strokes(page: &Page) -> Vec<Vec<f64>> {
    paths(page)
        .iter()
        .filter(|own| own.stroke.is_some())
        .map(ends)
        .collect()
}

/// 칠한 네모의 왼쪽 위와 오른쪽 아래
fn faces(page: &Page) -> Vec<[f64; 4]> {
    let filled = |own: &Path| matches!(own.fill, Some(Paint::Solid(_)));
    let corners = |own: Vec<f64>| [own[0], own[1], own[4], own[5]];
    paths(page)
        .iter()
        .filter(|own| filled(own))
        .map(|own| corners(ends(own)))
        .collect()
}

fn with_border(border: ParaBorder, change: impl FnOnce(&mut ParaShape)) -> Sample {
    let mut shape = ParaShape {
        border: ParaBorder {
            fill: Some(BorderFillId(1)),
            ..border
        },
        ..para_shape()
    };
    change(&mut shape);
    let mut sample = Sample::with_shapes(vec![char_shape()], vec![shape]);
    Arc::make_mut(&mut sample.document.styles).border_fills.push(boxed());
    sample
}

#[test]
fn 문단_테두리는_단의_너비와_줄_간격까지_두른다() {
    let border = ParaBorder {
        left: HwpUnit(100),
        right: HwpUnit(200),
        top: HwpUnit(300),
        bottom: HwpUnit(400),
        ..ParaBorder::default()
    };
    let shape = |shape: &mut ParaShape| {
        shape.margin_left = HwpUnit(500).into();
        shape.space_after = HwpUnit(700).into();
    };
    let pages = with_border(border, shape).paragraph("가나").layout();
    let page = pages.iter().next().unwrap();
    // 위는 2000 − 300, 아래는 줄(1000)과 줄 간격(600)과 문단 아래 간격(700)에 400을 더한 2000 + 2700이다.
    assert_eq!(faces(page), [[900.0, 1700.0, 11200.0, 4700.0]]);
    // 세 점인 선은 모서리에서 앞으로 한 점(12), 뒤로 두 점(24) 더 나간다. 표와 달리 세로선도 그렇다.
    assert_eq!(
        strokes(page),
        [
            [900.0, 1688.0, 900.0, 4724.0],
            [11200.0, 1688.0, 11200.0, 4724.0],
            [888.0, 1700.0, 11224.0, 1700.0],
            [888.0, 4700.0, 11224.0, 4700.0],
        ]
    );
}

#[test]
fn 문단_여백을_무시하면_글만_두른다() {
    let border = ParaBorder {
        left: HwpUnit(100),
        ignore_margin: true,
        ..ParaBorder::default()
    };
    let shape = |shape: &mut ParaShape| {
        shape.margin_left = HwpUnit(500).into();
        shape.margin_right = HwpUnit(800).into();
        shape.indent = HwpUnit(300).into();
        shape.space_after = HwpUnit(700).into();
    };
    let pages = with_border(border, shape).paragraph("가나").layout();
    assert_eq!(faces(pages.iter().next().unwrap()), [[1400.0, 2000.0, 10200.0, 3000.0]]);
}

#[test]
fn 이어진_문단은_한_네모이고_쪽을_넘는_자리는_열려_있다() {
    let border = ParaBorder {
        connect: true,
        ..ParaBorder::default()
    };
    // 한 쪽에 여섯 줄이다. 넷과 넷이라 둘째 문단이 쪽을 넘는다.
    let sample = with_border(border, |_| {})
        .paragraph(&hangul(40))
        .paragraph(&hangul(40));
    let pages = sample.layout();
    let pages: Vec<_> = pages.iter().collect();
    let horizontal = |page: &Page| -> Vec<f64> {
        let own = strokes(page).into_iter().filter(|own| own[1] == own[3]);
        own.map(|own| own[1]).collect()
    };
    assert_eq!(faces(pages[0]).len(), 1);
    assert_eq!(horizontal(pages[0]), [2000.0]);
    assert_eq!(horizontal(pages[1]), [2000.0 + 2.0 * 1600.0]);
    // 쪽이 문단 사이에서 바뀌어도 이어진 것이다.
    let sample = with_border(border, |_| {})
        .paragraph(&hangul(60))
        .paragraph(&hangul(10));
    let pages = sample.layout();
    let pages: Vec<_> = pages.iter().collect();
    assert_eq!(horizontal(pages[0]), [2000.0]);
    assert_eq!(horizontal(pages[1]), [2000.0 + 1600.0]);
    // 잇지 않으면 문단마다 네모다.
    let sample = with_border(ParaBorder::default(), |_| {})
        .paragraph("가")
        .paragraph("나");
    assert_eq!(faces(sample.layout().iter().next().unwrap()).len(), 2);
}

fn with_page_border(border: PageBorder, first_page: FirstPage) -> Sample {
    let mut sample = Sample::new();
    Arc::make_mut(&mut sample.document.styles).border_fills.push(boxed());
    let setup = &mut Arc::make_mut(&mut sample.document.sections[0]).setup;
    setup.first_page = first_page;
    setup.borders.every = Some(PageBorder {
        border_fill: Some(BorderFillId(1)),
        margin: Sides {
            left: HwpUnit(100),
            right: HwpUnit(200),
            top: HwpUnit(300),
            bottom: HwpUnit(400),
        },
        ..border
    });
    sample.paragraph(&hangul(70))
}

/// 가로선의 왼쪽 끝과 높이, 세로선의 자리로 본 네모
fn frame_of(page: &Page) -> Option<[f64; 4]> {
    let own = strokes(page);
    (!own.is_empty()).then(|| [own[0][0], own[2][1], own[1][0], own[3][1]])
}

#[test]
fn 쪽_테두리는_종이에서_안쪽으로나_본문에서_바깥쪽으로_떨어진다() {
    let first = |border| {
        frame_of(
            with_page_border(border, FirstPage::default())
                .layout()
                .iter()
                .next()
                .unwrap(),
        )
    };
    // 종이는 12000×14000이다.
    let paper = PageBorder {
        from: BorderBase::Paper,
        ..PageBorder::default()
    };
    assert_eq!(first(paper), Some([100.0, 300.0, 11800.0, 13600.0]));
    let body = PageBorder {
        from: BorderBase::Body,
        ..paper
    };
    assert_eq!(first(body), Some([900.0, 1700.0, 11200.0, 12400.0]));
    // 머리말과 꼬리말의 높이는 500씩이다.
    let both = PageBorder {
        around_header: true,
        around_footer: true,
        ..body
    };
    assert_eq!(first(both), Some([900.0, 1200.0, 11200.0, 12900.0]));
}

#[test]
fn 쪽_배경은_종이보다_한_점_넓게_글보다_먼저_칠한다() {
    let pages = with_page_border(PageBorder::default(), FirstPage::default()).layout();
    let page = pages.iter().next().unwrap();
    assert_eq!(faces(page), [[-12.0, -12.0, 12012.0, 14012.0]]);
    assert!(matches!(&page.scene()[0], Mark::Item(Item::Path(own)) if own.fill.is_some()));
}

#[test]
fn 첫_쪽만의_배경과_감춘_테두리를_지킨다() {
    let first_page = FirstPage {
        border: Shown::ExceptFirst,
        background: Shown::OnlyFirst,
        ..FirstPage::default()
    };
    let shown = |sample: Sample| -> Vec<(bool, bool)> {
        let own = |page: &Arc<Page>| (frame_of(page).is_some(), !faces(page).is_empty());
        sample.layout().iter().map(own).collect()
    };
    let sample = with_page_border(PageBorder::default(), first_page);
    assert_eq!(shown(sample), [(false, true), (true, false)]);
    // 둘째 쪽의 줄에 놓인 감추기
    let mut sample = with_page_border(PageBorder::default(), FirstPage::default());
    let hidden = Control {
        kind: ControlKind::Other,
        pair: None,
        source: None,
        lists: vec![],
        table: None,
        object: None,
        frame: None,
        setting: Some(Setting::Hidden(Hidden {
            border: true,
            ..Hidden::default()
        })),
    };
    sample.document = edit(&sample.document, 0, |paragraph| {
        paragraph.insert_inline(65, Inline::Control(Arc::new(hidden)), None);
    });
    assert_eq!(shown(sample), [(true, true), (false, true)]);
}

#[test]
fn 이중선은_귀퉁이에서_바깥_줄끼리_안쪽_줄끼리_만난다() {
    let mut sample = with_page_border(
        PageBorder {
            from: BorderBase::Paper,
            ..PageBorder::default()
        },
        FirstPage::default(),
    );
    let own = Arc::make_mut(&mut sample.document.styles)
        .border_fills
        .get_mut(1)
        .unwrap();
    // 0.5mm(12점)의 이중선은 세 점의 줄 둘이 가운데에서 4.5점(54)씩 떨어진 것이다.
    let double = Some(Border {
        kind: LineKind::Double,
        width: 7,
        color: RED,
    });
    *own = BorderFill {
        left: double,
        right: double,
        top: double,
        bottom: double,
        ..BorderFill::default()
    };
    let lines = strokes(sample.layout().iter().next().unwrap());
    // 왼쪽 위 귀퉁이는 (100, 300), 오른쪽 아래는 (11800, 13600)이다. 줄마다 한 점 앞에서 시작해 두 점 뒤에서 끝난다.
    let (outer, inner) = ([46.0, 246.0, 11854.0, 13654.0], [154.0, 354.0, 11746.0, 13546.0]);
    for [left, top, right, bottom] in [outer, inner] {
        for line in [
            [left, top - 12.0, left, bottom + 24.0],
            [right, top - 12.0, right, bottom + 24.0],
            [left - 12.0, top, right + 24.0, top],
            [left - 12.0, bottom, right + 24.0, bottom],
        ] {
            assert!(lines.contains(&line.to_vec()), "{line:?} {lines:?}");
        }
    }
}

/// 한글 PDF의 `3-09월_교육_통합`에서 단 사이의 선은 본문의 끝이 아니라 가장 긴 단의 마지막 줄에서 끝난다.
#[test]
fn 단_사이의_선은_가장_긴_단이_끝나는_곳까지다() {
    let columns = Control {
        kind: ControlKind::Columns,
        pair: None,
        source: None,
        lists: vec![],
        table: None,
        object: None,
        frame: None,
        setting: Some(Setting::Columns(Columns {
            widths: ColumnWidths::Equal { gap: HwpUnit(2000) },
            count: 2,
            line: boxed().left,
            ..Columns::default()
        })),
    };
    // 단의 너비가 4000이라 한 줄에 넉 자다. 여섯 줄이 첫 단을 채우고 두 줄이 넘어간다.
    let sample = Sample::new().paragraph_with(&hangul(32), vec![], |paragraph| {
        paragraph.insert_inline(0, Inline::Control(Arc::new(columns)), None);
    });
    let pages = sample.layout();
    // 여섯째 줄은 2000 + 5 × 1600에서 시작해 1000 높이다. 줄 간격은 세지 않는다.
    assert_eq!(
        strokes(pages.iter().next().unwrap()),
        [[6000.0, 2000.0, 6000.0, 11000.0]]
    );
}
