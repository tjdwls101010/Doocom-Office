//! 쪽에 그리는 차례와 도형의 모양. 기대값은 손으로 계산한 것이다. 본문의 왼쪽 위는 쪽의 (1000, 2000)이다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_geom::{
    color::Color,
    drawing::{self, Fill, Item, Path, Transform},
    unit::HwpUnit,
};
use doocom_layout::Mark;
use doocom_model::{
    frame::{Area, Extent, Frame, Position, TextWrap},
    object::*,
    paragraph::{Control, ControlKind, Inline, List, ListRole},
    style::{self, CharShapeId, LineKind, ParaShapeId, SolidFill, StyleId},
    table::{CellAlignment, Sides},
};
use std::sync::Arc;

const RED: Color = Color {
    red: 255,
    green: 0,
    blue: 0,
};

fn point(x: i32, y: i32) -> Point {
    Point {
        x: HwpUnit(x),
        y: HwpUnit(y),
    }
}

fn size(width: i32, height: i32) -> Size {
    Size {
        width: HwpUnit(width),
        height: HwpUnit(height),
    }
}

fn filled(red: u8) -> style::Fill {
    style::Fill {
        solid: Some(SolidFill {
            color: Some(Color { red, green: 0, blue: 0 }),
            hatch: None,
            alpha: 0,
        }),
        ..Default::default()
    }
}

fn line(width: i32) -> Option<Line> {
    Some(Line {
        kind: LineKind::Solid,
        width: HwpUnit(width),
        color: RED,
        cap: LineCap::Flat,
        alignment: LineAlignment::Center,
        start: None,
        end: None,
        alpha: 0,
    })
}

fn square(side: i32) -> ShapeKind {
    ShapeKind::Rectangle {
        corners: [point(0, 0), point(side, 0), point(side, side), point(0, side)],
        roundness: 0,
    }
}

/// 본문의 왼쪽 위에 놓인, 너비 400에 높이 300인 개체
fn holding(objects: Vec<(TextWrap, i32, Shape)>) -> Sample {
    let mut sample = Sample::new();
    sample = sample.paragraph_with("가", vec![], |paragraph| {
        for (wrap, z_order, shape) in objects {
            let start = Position {
                area: Area::Page,
                ..Position::default()
            };
            let control = Control {
                kind: ControlKind::Shape,
                pair: None,
                source: None,
                lists: vec![],
                table: None,
                frame: Some(Box::new(Frame {
                    width: Extent::Length(HwpUnit(400)),
                    height: Extent::Length(HwpUnit(300)),
                    wrap,
                    z_order,
                    horizontal: start,
                    vertical: start,
                    ..Frame::default()
                })),
                object: Some(Box::new(Object::Shape(shape))),
                setting: None,
            };
            paragraph.insert_inline(0, Inline::Control(Arc::new(control)), None);
        }
    });
    sample
}

fn scene(shape: Shape) -> Vec<Mark> {
    let sample = holding(vec![(TextWrap::InFrontOfText, 0, shape)]);
    let scene = sample.layout().iter().next().unwrap().scene();
    scene
        .into_iter()
        .filter(|mark| !matches!(mark, Mark::Glyph(_)))
        .collect()
}

fn paths(shape: Shape) -> Vec<Path> {
    let path = |mark| match mark {
        Mark::Item(Item::Path(path)) => path,
        other => panic!("{other:?}"),
    };
    scene(shape).into_iter().map(path).collect()
}

/// 길이 지나는 점들
fn points(path: &Path) -> Vec<(f64, f64)> {
    let at = |own: &drawing::Point| (own.x.round(), own.y.round());
    let end = |segment: &drawing::Segment| match segment {
        drawing::Segment::Move(own) | drawing::Segment::Line(own) | drawing::Segment::Curve(_, _, own) => Some(at(own)),
        drawing::Segment::Close => None,
    };
    path.segments.iter().filter_map(end).collect()
}

fn step(scale: (f64, f64)) -> Step {
    let scale = Transform {
        a: scale.0,
        d: scale.1,
        ..Transform::IDENTITY
    };
    Step {
        scale: Matrix::new(scale).unwrap(),
        turn: Matrix::default(),
    }
}

fn placed(x: f64, y: f64, steps: Vec<Step>) -> Placing {
    let shift = Transform {
        tx: x,
        ty: y,
        ..Transform::IDENTITY
    };
    Placing::new(Matrix::new(shift).unwrap(), steps).unwrap()
}

#[test]
fn 닫지_않은_다각형도_안을_채우고_선은_닫지_않는다() {
    let own = paths(Shape {
        kind: ShapeKind::Polygon(vec![point(0, 0), point(400, 0), point(400, 300)]),
        original: size(400, 300),
        fill: filled(1),
        line: line(12),
        ..Shape::default()
    });
    let [inside, edge] = &own[..] else { panic!() };
    assert!(inside.fill.is_some() && inside.stroke.is_none());
    assert_eq!(points(inside), [(1000.0, 2000.0), (1400.0, 2000.0), (1400.0, 2300.0)]);
    assert!(edge.fill.is_none() && !edge.segments.contains(&drawing::Segment::Close));
}

/// 규칙 "겹치는 차례"
#[test]
fn 글_뒤의_개체_글_글_앞의_개체의_차례로_그린다() {
    let own = |red| Shape {
        kind: square(300),
        fill: filled(red),
        ..Shape::default()
    };
    // 문서에 놓인 차례와 z 차례를 일부러 어긋나게 했다.
    let sample = holding(vec![
        (TextWrap::InFrontOfText, 9, own(4)),
        (TextWrap::BehindText, 5, own(2)),
        (TextWrap::InFrontOfText, 3, own(3)),
        (TextWrap::BehindText, 1, own(1)),
    ]);
    let name = |mark: &Mark| match mark {
        Mark::Glyph(own) => own.character.to_string(),
        Mark::Item(Item::Path(Path {
            fill: Some(Fill::Solid(paint)),
            ..
        })) => paint.color.red.to_string(),
        other => panic!("{other:?}"),
    };
    let order: Vec<String> = sample
        .layout()
        .iter()
        .next()
        .unwrap()
        .scene()
        .iter()
        .map(name)
        .collect();
    assert_eq!(order, ["1", "2", "가", "3", "4"]);
}

#[test]
fn 선의_굵기는_점으로_맞추고_자리는_행렬이_정한다() {
    let shape = Shape {
        kind: ShapeKind::Line {
            start: point(0, 0),
            end: point(100, 50),
            reversed: false,
        },
        original: size(100, 50),
        placing: placed(10.0, 20.0, vec![step((3.0, 4.0))]),
        line: line(113),
        ..Shape::default()
    };
    let own = paths(shape);
    // (100, 50)을 늘이면 (300, 200), 옮기면 (310, 220), 본문의 자리를 더하면 (1310, 2220)이다. 113은 9점(108)이다.
    assert_eq!(points(&own[0]), [(1010.0, 2020.0), (1310.0, 2220.0)]);
    assert_eq!(own[0].stroke.as_ref().unwrap().width, 108.0);
}

#[test]
fn 둥근_모서리의_반지름은_짧은_변의_비율이다() {
    let own = paths(Shape {
        kind: ShapeKind::Rectangle {
            corners: [point(0, 0), point(400, 0), point(400, 300), point(0, 300)],
            roundness: 20,
        },
        original: size(400, 300),
        fill: filled(1),
        ..Shape::default()
    });
    // 300의 20%인 60만큼 모서리에서 물러난다.
    let expected = [
        (1060, 2000),
        (1340, 2000),
        (1400, 2060),
        (1400, 2240),
        (1340, 2300),
        (1060, 2300),
        (1000, 2240),
        (1000, 2060),
        (1060, 2000),
    ];
    let expected: Vec<_> = expected.iter().map(|(x, y)| (f64::from(*x), f64::from(*y))).collect();
    assert_eq!(points(&own[0]), expected);
}

#[test]
fn 타원의_호는_두_점_사이만_남긴다() {
    let ellipse = |arc| Shape {
        kind: ShapeKind::Ellipse {
            center: point(200, 150),
            axes: [point(400, 150), point(200, 300)],
            arc,
        },
        original: size(400, 300),
        line: line(12),
        ..Shape::default()
    };
    let whole = paths(ellipse(None));
    let around = [
        (1400.0, 2150.0),
        (1200.0, 2300.0),
        (1000.0, 2150.0),
        (1200.0, 2000.0),
        (1400.0, 2150.0),
    ];
    assert_eq!(points(&whole[0]), around);
    let pie = paths(ellipse(Some(ArcRange {
        kind: ArcKind::Pie,
        start: point(200, 300),
        end: point(0, 150),
    })));
    // 아래에서 왼쪽까지 돌고 가운데로 이어 닫는다.
    assert_eq!(points(&pie[0]), [(1200.0, 2300.0), (1000.0, 2150.0), (1200.0, 2150.0)]);
    assert_eq!(pie[0].segments.last(), Some(&drawing::Segment::Close));
}

#[test]
fn 묶음_안의_도형은_제_행렬로_바로_놓인다() {
    let child = |x: f64| Shape {
        kind: square(100),
        fill: filled(1),
        // 바깥 묶음의 두 배와 제 것의 반이 함께 적혀 있다.
        placing: placed(x, 0.0, vec![step((2.0, 2.0)), step((0.5, 0.5))]),
        ..Shape::default()
    };
    let group = Shape {
        kind: ShapeKind::Group(vec![child(0.0), child(200.0)]),
        // 묶음의 행렬을 또 곱하면 안 된다.
        placing: placed(0.0, 0.0, vec![step((2.0, 2.0))]),
        ..Shape::default()
    };
    let corners: Vec<_> = paths(group)
        .iter()
        .map(|own| (points(own)[0], points(own)[2]))
        .collect();
    assert_eq!(
        corners,
        [
            ((1000.0, 2000.0), (1100.0, 2100.0)),
            ((1200.0, 2000.0), (1300.0, 2100.0))
        ]
    );
}

#[test]
fn 그림은_네_모서리가_정한_네모에_놓인다() {
    let crop = Crop::new(HwpUnit(0), HwpUnit(0), HwpUnit(750), HwpUnit(600));
    let picture = Picture {
        corners: [point(0, 0), point(400, 0), point(400, 300), point(0, 300)],
        crop,
        source: Some(size(1500, 1200)),
        alpha: 51,
        ..Picture::default()
    };
    let shape = Shape {
        kind: ShapeKind::Picture(Box::new(picture)),
        original: size(400, 300),
        ..Shape::default()
    };
    let own = scene(shape);
    let [Mark::Picture(own)] = &own[..] else {
        panic!("{own:?}")
    };
    let corner = own.place.apply(drawing::Point { x: 1.0, y: 1.0 });
    assert_eq!((corner.x, corner.y), (1400.0, 2300.0));
    // 투명도 51은 255의 20%다.
    assert!((own.opacity - 0.8).abs() < 1e-9);
    assert_eq!(own.crop, crop.map(|crop| (crop, Some(size(1500, 1200)))));
}

#[test]
fn 차트는_놓이는_크기로_짠다() {
    let shape = Shape {
        kind: ShapeKind::Embedded(Box::default()),
        original: size(100, 100),
        ..Shape::default()
    };
    let own = scene(shape);
    let [Mark::Embedded(own)] = &own[..] else {
        panic!("{own:?}")
    };
    assert_eq!((own.width, own.height), (400.0, 300.0));
    let corner = own.place.apply(drawing::Point { x: 400.0, y: 300.0 });
    assert_eq!((corner.x, corner.y), (1400.0, 2300.0));
}

/// 글이 한 줄(높이 1000)씩 든 글상자들을 본문의 왼쪽 위에 놓고, 그 글의 첫 글자들의 (x, 기준선)
fn text_at(width: i32, height: i32, shape: Shape, lists: usize) -> Vec<(f64, f64)> {
    let glyphs = with_text(width, height, shape, lists).iter().next().unwrap().glyphs();
    let own = glyphs.iter().filter(|own| own.character == '나');
    own.map(|own| (own.x, own.y)).collect()
}

fn with_text(width: i32, height: i32, shape: Shape, lists: usize) -> doocom_layout::Pages {
    let text = || {
        let mut own = doocom_model::paragraph::Paragraph::new(ParaShapeId(0), StyleId(0), CharShapeId(0));
        own.insert_text(0, "나", None);
        Arc::new(own)
    };
    let list = |_| List {
        role: ListRole::TextBox,
        paragraphs: vec![text()],
    };
    let mut sample = holding(vec![(TextWrap::InFrontOfText, 0, shape)]);
    sample.document = edit(&sample.document, 0, |paragraph| {
        let mut own = paragraph.controls().next().unwrap().1.as_ref().clone();
        own.lists = (0..lists).map(list).collect();
        let frame = own.frame.as_mut().unwrap();
        frame.width = Extent::Length(HwpUnit(width));
        frame.height = Extent::Length(HwpUnit(height));
        paragraph.remove(0..1);
        paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
    });
    sample.layout()
}

fn text_box(list: usize, vertical_alignment: CellAlignment) -> Option<TextBox> {
    Some(TextBox {
        list: Some(list),
        margin: Sides {
            left: HwpUnit(100),
            right: HwpUnit(200),
            top: HwpUnit(300),
            bottom: HwpUnit(400),
        },
        width: HwpUnit(0),
        vertical_alignment,
        direction: Default::default(),
        wrap: Default::default(),
    })
}

#[test]
fn 글상자의_글은_적힌_여백과_세로_정렬대로_놓인다() {
    let own = |alignment| Shape {
        kind: square(5000),
        original: size(5000, 5000),
        text: text_box(0, alignment),
        ..Shape::default()
    };
    let at = |alignment| text_at(5000, 5000, own(alignment), 1);
    // 안쪽은 위 300, 아래 400을 뺀 4300이고 줄은 1000이라 3300이 남는다. 기준선은 줄의 위에서 850이다.
    assert_eq!(at(CellAlignment::Top), [(1100.0, 2000.0 + 300.0 + 850.0)]);
    assert_eq!(at(CellAlignment::Center), [(1100.0, 2000.0 + 300.0 + 1650.0 + 850.0)]);
    assert_eq!(at(CellAlignment::Bottom), [(1100.0, 2000.0 + 300.0 + 3300.0 + 850.0)]);
}

#[test]
fn 묶음_안의_글상자는_제_네모에_글을_놓는다() {
    let child = |x: f64, list| Shape {
        kind: square(1500),
        original: size(1500, 1000),
        placing: placed(x, 0.0, vec![step((2.0, 3.0))]),
        text: text_box(list, CellAlignment::Top),
        ..Shape::default()
    };
    let group = Shape {
        kind: ShapeKind::Group(vec![child(0.0, 0), child(4000.0, 1)]),
        ..Shape::default()
    };
    let baseline = 2000.0 + 300.0 + 850.0;
    assert_eq!(
        text_at(7000, 3000, group.clone(), 2),
        [(1100.0, baseline), (5100.0, baseline)]
    );
    // 누른 글상자에 커서가 선다. 묶음의 네모를 저마다의 것으로 보면 늘 마지막 글상자다.
    let pages = with_text(7000, 3000, group, 2);
    for (x, list) in [(1500.0, 0), (5500.0, 1)] {
        let spot = pages.hit(0, x, baseline).unwrap();
        assert_eq!(spot.position.path.owner().unwrap().1, list);
    }
}

#[test]
fn 늘인_네모의_모서리도_둥글다() {
    // 200×100인 네모를 가로로만 두 배 늘여 400×100이 된다. 짧은 변의 20%는 가로세로 모두 20이다.
    let own = paths(Shape {
        kind: ShapeKind::Rectangle {
            corners: [point(0, 0), point(200, 0), point(200, 100), point(0, 100)],
            roundness: 20,
        },
        original: size(200, 100),
        placing: placed(0.0, 0.0, vec![step((2.0, 1.0))]),
        fill: filled(1),
        ..Shape::default()
    });
    assert_eq!(
        points(&own[0])[..3],
        [(1020.0, 2000.0), (1380.0, 2000.0), (1400.0, 2020.0)]
    );
}

/// 한글 PDF에서 잰 크기: 작은 머리는 0.08인치, 보통은 0.16인치이고 선의 굵기와 상관없다. 선은 끝에서 2.88pt 물러난다.
#[test]
fn 화살표의_머리는_선의_굵기와_상관없는_크기다() {
    for (size, long) in [(ArrowSize::Small, 576.0), (ArrowSize::Medium, 1152.0)] {
        for width in [33, 140] {
            let mut own = line(width).unwrap();
            own.end = Some(Arrow {
                kind: ArrowKind::ConcaveArrow,
                filled: true,
                width: size,
                length: size,
            });
            let own = paths(Shape {
                kind: ShapeKind::Line {
                    start: point(0, 0),
                    end: point(4000, 0),
                    reversed: false,
                },
                placing: placed(0.0, 0.0, vec![step((2.0, 1.0))]),
                line: Some(own),
                ..Shape::default()
            });
            let [shaft, head] = &own[..] else { panic!() };
            assert_eq!(points(shaft)[1], (9000.0 - 288.0, 2000.0));
            // 홈은 밑변에서 길이의 3분의 1만큼 들어간다.
            let half = long / 2.0;
            let expected = [(0.0, 0.0), (long, half), (long * 2.0 / 3.0, 0.0), (long, -half)];
            assert_eq!(
                points(head),
                expected.map(|(back, down)| (9000.0 - back, 2000.0 + down))
            );
        }
    }
}

/// 세 점 (0,0), (1,1), (2,0)의 자연 스플라인: 접선은 (1, 1.5), (1, 0), (1, −1.5)다.
#[test]
fn 곡선은_점들을_지나는_자연_스플라인이다() {
    let own = paths(Shape {
        kind: ShapeKind::Curve {
            start: point(0, 0),
            segments: vec![
                Segment {
                    to: point(300, 300),
                    curved: true,
                },
                Segment {
                    to: point(600, 0),
                    curved: true,
                },
            ],
        },
        placing: placed(1.0, 0.0, vec![]),
        line: line(12),
        ..Shape::default()
    });
    let at = |x: f64, y: f64| drawing::Point { x, y };
    let expected = [
        drawing::Segment::Move(at(1001.0, 2000.0)),
        drawing::Segment::Curve(at(1101.0, 2150.0), at(1201.0, 2300.0), at(1301.0, 2300.0)),
        drawing::Segment::Curve(at(1401.0, 2300.0), at(1501.0, 2150.0), at(1601.0, 2000.0)),
    ];
    assert_eq!(own[0].segments, expected);
}

/// 한글이 만든 `shadow-presets.hwpx`의 PDF: 너비 120pt, 높이 80pt인 네모의 자리와 그림자의 자리를 잰 것
#[test]
fn 그림자가_왼쪽이나_위로_나오면_도형이_밀린다() {
    let own = |kind| {
        let own = paths(Shape {
            kind: ShapeKind::Rectangle {
                corners: [point(0, 0), point(12000, 0), point(12000, 8000), point(0, 8000)],
                roundness: 0,
            },
            placing: placed(1.0, 0.0, vec![]),
            fill: filled(1),
            shadow: Some(Shadow {
                kind,
                color: RED,
                x: HwpUnit(0),
                y: HwpUnit(0),
                alpha: 0,
            }),
            ..Shape::default()
        });
        let from = |path: &Path| {
            let own = points(path);
            [own[0], own[2]].map(|(x, y)| (x - 1001.0, y - 2000.0))
        };
        [from(&own[0]), from(&own[1])]
    };
    let shape = |x: f64, y: f64| [(x, y), (x + 12000.0, y + 8000.0)];
    let left_top = own(ShadowKind::Parallel(Corner::LeftTop));
    assert_eq!(left_top, [shape(0.0, 0.0), shape(600.0, 600.0)]);
    let right_bottom = own(ShadowKind::Parallel(Corner::RightBottom));
    assert_eq!(right_bottom, [shape(600.0, 600.0), shape(0.0, 0.0)]);
    // 아래 변은 도형의 아래 변이고 위 변은 높이의 반만큼 위에서 45.34pt 왼쪽으로 기운다.
    let [[top, bottom], own_place] = own(ShadowKind::Shear(Corner::LeftTop));
    assert_eq!((top, bottom), ((0.0, 4000.0), (16536.0, 8000.0)));
    assert_eq!(own_place, shape(4536.0, 0.0));
    let [smaller, _] = own(ShadowKind::Smaller);
    assert_eq!(smaller, [(0.0, 0.0), (9000.0, 6000.0)]);
    let [larger, own_place] = own(ShadowKind::Larger);
    assert_eq!(larger, [(0.0, 0.0), (15000.0, 10000.0)]);
    assert_eq!(own_place, shape(3600.0, 2600.0));
}

/// 한글 PDF의 4.25pt(35점) 선: 바깥 굵은 줄, 틈, 안쪽 가는 줄이 5:3:2다.
#[test]
fn 이중선으로_두른_도형은_바깥이_굵다() {
    let mut own = line(425).unwrap();
    own.kind = LineKind::ThickThin;
    let own = paths(Shape {
        kind: square(5000),
        original: size(5000, 5000),
        placing: placed(1.0, 0.0, vec![]),
        line: Some(own),
        ..Shape::default()
    });
    let look = |path: &Path| (points(path)[0], path.stroke.as_ref().unwrap().width);
    // 굵은 줄은 18점이라 가운데가 윤곽에서 8.5점(102) 밖이고, 가는 줄은 7점이라 14점(168) 안이다.
    let expected = [((899.0, 1898.0), 216.0), ((1169.0, 2168.0), 84.0)];
    assert_eq!(own.iter().map(look).collect::<Vec<_>>(), expected);
}

/// `issue5714/1490000-200800034_vietnam_labor_report`의 PDF: 번짐의 중심이 80이면 두 색의 한가운데 색이 반지름의 0.8배에 온다(동심원 80개).
#[test]
fn 번짐의_중심에_두_색의_한가운데_색이_온다() {
    let color = |red| Color { red, green: 0, blue: 0 };
    let gradient = style::Gradient {
        kind: style::GradientKind::Radial,
        angle: 0,
        center_x: 50,
        center_y: 50,
        steps: 80,
        step_center: 80,
        stops: vec![(color(200), None), (color(100), None)],
        alpha: 0,
    };
    let own = paths(Shape {
        kind: square(400),
        placing: placed(1.0, 0.0, vec![]),
        fill: style::Fill {
            gradient: Some(gradient),
            ..Default::default()
        },
        ..Shape::default()
    });
    let Some(Fill::Gradient(own)) = &own[0].fill else {
        panic!()
    };
    let stops: Vec<_> = own.stops.iter().map(|(at, paint)| (*at, paint.color.red)).collect();
    assert_eq!(stops, [(0.0, 200), (0.8, 150), (1.0, 100)]);
}

/// `tbox-v-flow-01.hwpx`의 PDF: 세로로 쓴 글상자는 첫 줄이 오른쪽이고 한글은 서 있다.
#[test]
fn 세로로_쓴_글상자는_오른쪽_줄부터_아래로_쓴다() {
    let of = |direction, alignment| {
        let mut own = text_box(0, alignment);
        own.as_mut().unwrap().direction = direction;
        let shape = Shape {
            kind: square(5000),
            original: size(5000, 5000),
            text: own,
            ..Shape::default()
        };
        text_at(5000, 5000, shape, 1)
    };
    use doocom_model::table::TextDirection::Vertical;
    // 안쪽은 (1100, 2300)에서 (5800, 6600)까지다. 줄의 높이가 1000이라 오른쪽 끝 5800에서 1000만큼이 첫 줄이고, 글자 상자는 2300에서 시작한다.
    assert_eq!(of(Vertical, CellAlignment::Top), [(4800.0, 2300.0 + 850.0)]);
    // 너비 4700에서 한 줄을 뺀 3700의 절반만큼 왼쪽이다.
    assert_eq!(of(Vertical, CellAlignment::Center), [(4800.0 - 1850.0, 2300.0 + 850.0)]);
}

/// 한글 PDF의 결재 문서(`36384689`, `issue2083_hide_fill_page`)에서 단보다 넓은 표는 가운데나 오른쪽 정렬이어도 왼쪽 끝에서 시작한다.
#[test]
fn 줄보다_넓은_것은_정렬과_상관없이_왼쪽_끝에서_시작한다() {
    for alignment in [style::Alignment::Center, style::Alignment::Right] {
        let own = Shape {
            kind: square(12000),
            original: size(12000, 300),
            ..Shape::default()
        };
        let mut sample = holding(vec![(TextWrap::TopAndBottom, 0, own)]);
        Arc::make_mut(&mut sample.document.styles).para_shapes[0].alignment = alignment;
        sample.document = edit(&sample.document, 0, |paragraph| {
            let mut own = paragraph.controls().next().unwrap().1.as_ref().clone();
            let frame = own.frame.as_mut().unwrap();
            frame.as_character = true;
            frame.width = Extent::Length(HwpUnit(12000));
            paragraph.remove(0..paragraph.len());
            paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        });
        let pages = sample.layout();
        assert_eq!(pages.iter().next().unwrap().objects()[0].area.left, HwpUnit(1000));
    }
}
