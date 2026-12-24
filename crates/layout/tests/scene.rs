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
    paragraph::{Control, ControlKind, Inline},
    style::{self, LineKind, SolidFill},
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
fn 화살표가_달린_끝은_머리의_안쪽까지만_긋는다() {
    let mut own = line(120).unwrap();
    own.end = Some(Arrow {
        kind: ArrowKind::Arrow,
        filled: true,
        width: ArrowSize::Medium,
        length: ArrowSize::Medium,
    });
    let own = paths(Shape {
        kind: ShapeKind::Line {
            start: point(0, 0),
            end: point(4000, 0),
            reversed: false,
        },
        placing: placed(0.0, 0.0, vec![step((1.0, 1.0))]),
        original: size(400, 300),
        line: Some(own),
        ..Shape::default()
    });
    let [shaft, head] = &own[..] else { panic!() };
    let tip = points(head)[0];
    // 원래 크기 400이 그대로인 개체라 좌표도 그대로다.
    assert_eq!(tip, (5000.0, 2000.0));
    let end = points(shaft)[1];
    let back = points(head)[1].0;
    assert_eq!(end, (back, 2000.0));
    assert!(back < tip.0 && head.fill.is_some());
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
