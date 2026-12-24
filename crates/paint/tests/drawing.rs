//! 그린 점의 색을 재 본다. 기대하는 색은 명령에 적은 색이다.

#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used)]

use doocom_fonts::Fonts;
use doocom_geom::{color::Color, drawing::*};
use doocom_paint::Painter;
use objc2_core_foundation::CGAffineTransform;
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo};

/// 한 변이 100점인 화면. HWPUNIT 100이 한 점이다.
const SIDE: usize = 100;

const RED: Color = Color {
    red: 255,
    green: 0,
    blue: 0,
};
const BLUE: Color = Color {
    red: 0,
    green: 0,
    blue: 255,
};
const WHITE: [u8; 3] = [255; 3];

fn paint(color: Color) -> Paint {
    Paint { color, opacity: 1.0 }
}

fn point(x: f64, y: f64) -> Point {
    Point {
        x: x * 100.0,
        y: y * 100.0,
    }
}

fn square(from: f64, to: f64) -> Vec<Segment> {
    vec![
        Segment::Move(point(from, from)),
        Segment::Line(point(to, from)),
        Segment::Line(point(to, to)),
        Segment::Line(point(from, to)),
        Segment::Close,
    ]
}

fn filled(segments: Vec<Segment>, fill: impl Into<Fill>) -> Item {
    Item::Path(Path {
        segments,
        fill: Some(fill.into()),
        rule: FillRule::EvenOdd,
        stroke: None,
    })
}

/// 흰 바탕에 그린 뒤 점의 색을 돌려주는 함수
fn drawn(items: Vec<Item>) -> impl Fn(usize, usize) -> [u8; 3] {
    let mut data = vec![255u8; SIDE * SIDE * 4];
    let space = CGColorSpace::new_device_rgb().unwrap();
    let info = CGImageAlphaInfo::PremultipliedLast.0;
    // SAFETY: 줄마다 `SIDE * 4`바이트씩 `SIDE`줄이 있고, 그리는 동안 `data`는 살아 있다.
    let context =
        unsafe { CGBitmapContextCreate(data.as_mut_ptr().cast(), SIDE, SIDE, 8, SIDE * 4, Some(&space), info) };
    let context = context.unwrap();
    let down = CGAffineTransform {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: -1.0,
        tx: 0.0,
        ty: SIDE as f64,
    };
    CGContext::concat_ctm(Some(&context), down);
    let drawing = Drawing {
        width: 10_000.0,
        height: 10_000.0,
        items,
    };
    Painter::new(&Fonts::installed().unwrap()).draw_drawing(&context, &drawing, Point::default());
    drop(context);
    move |x, y| {
        let at = (y * SIDE + x) * 4;
        [data[at], data[at + 1], data[at + 2]]
    }
}

#[test]
fn 겹친_길은_채우기_규칙대로_비운다() {
    let ring = [square(10.0, 90.0), square(30.0, 70.0)].concat();
    let at = drawn(vec![filled(ring, paint(RED))]);
    assert_eq!((at(20, 20), at(50, 50), at(5, 5)), ([255, 0, 0], WHITE, WHITE));
}

#[test]
fn 불투명도는_바탕과_섞인다() {
    let half = Paint {
        color: BLUE,
        opacity: 0.5,
    };
    let [red, _, blue] = drawn(vec![filled(square(0.0, 100.0), half)])(50, 50);
    assert!(red.abs_diff(128) <= 1 && blue == 255);
}

#[test]
fn 그러데이션은_정한_자리에서_정한_색이다() {
    let at = |shape| {
        let stops = vec![(0.0, paint(RED)), (1.0, paint(BLUE))];
        drawn(vec![filled(
            square(0.0, 100.0),
            Fill::Gradient(Gradient { shape, stops }),
        )])
    };
    let center = point(50.0, 50.0);
    let is_red = |[red, _, blue]: [u8; 3]| red > 230 && blue < 25;
    let is_blue = |[red, _, blue]: [u8; 3]| red < 25 && blue > 230;

    // 끝을 벗어난 곳은 그 끝의 색으로 채운다.
    let linear = at(GradientShape::Linear {
        from: point(20.0, 0.0),
        to: point(80.0, 0.0),
    });
    assert!(is_red(linear(2, 50)) && is_blue(linear(97, 50)));
    let radial = at(GradientShape::Radial { center, radius: 3000.0 });
    assert!(is_red(radial(50, 50)) && is_blue(radial(2, 2)));
    let squared = at(GradientShape::Square {
        center,
        half_width: 3000.0,
        half_height: 3000.0,
    });
    assert!(is_red(squared(50, 50)) && is_blue(squared(2, 50)));
    // 오른쪽에서 시작해 시계 방향으로 돈다: 바로 아래가 처음, 바로 위가 끝이다.
    let conical = at(GradientShape::Conical { center, angle: 0.0 });
    assert!(is_red(conical(90, 52)) && is_blue(conical(90, 47)));
}

/// 그림은 첫 줄이 위에 오고, 투명한 점은 바탕이 보인다.
#[test]
fn 그림은_뒤집히지_않는다() {
    let pixels = Pixels {
        width: 1,
        height: 2,
        data: vec![255, 0, 0, 255, 0, 0, 255, 0].into(),
    };
    let area = Rect {
        x: 0.0,
        y: 0.0,
        width: 10_000.0,
        height: 10_000.0,
    };
    let at = drawn(vec![Item::Picture(Picture { area, pixels })]);
    assert_eq!((at(50, 10), at(50, 95)), ([255, 0, 0], WHITE));
}

#[test]
fn 묶음은_옮기고_자른다() {
    let group = Group {
        transform: Transform {
            tx: 5000.0,
            ..Transform::IDENTITY
        },
        clip: Some((square(0.0, 20.0), FillRule::NonZero)),
        items: vec![filled(square(0.0, 100.0), paint(RED))],
    };
    let at = drawn(vec![Item::Group(group), filled(square(80.0, 90.0), paint(BLUE))]);
    assert_eq!((at(55, 5), at(45, 5), at(55, 30)), ([255, 0, 0], WHITE, WHITE));
    // 묶음 밖의 것은 옮긴 자리와 자르기의 영향을 받지 않는다.
    assert_eq!(at(85, 85), [0, 0, 255]);
}

/// 폭이 0인 선도 보여야 하고, 깨진 점선과 빈 그림이 그리기를 멈추게 하지 않는다.
#[test]
fn 이상한_값에도_그린다() {
    let line = |width, dash: Vec<f64>| {
        Item::Path(Path {
            segments: vec![Segment::Move(point(0.0, 50.0)), Segment::Line(point(100.0, 50.0))],
            stroke: Some(Stroke {
                paint: paint(BLUE),
                width,
                cap: Cap::Butt,
                join: Join::Miter,
                dash,
            }),
            ..Path::default()
        })
    };
    let at = drawn(vec![line(0.0, vec![0.0, -5.0])]);
    assert_ne!((at(50, 49), at(50, 50)), (WHITE, WHITE));
    let empty = Pixels {
        width: 9,
        height: 9,
        data: vec![].into(),
    };
    let nowhere = Picture {
        area: Rect::default(),
        pixels: empty.clone(),
    };
    let pattern = Pattern {
        tile: empty,
        area: Rect::default(),
    };
    let at = drawn(vec![
        Item::Picture(nowhere),
        filled(square(0.0, 50.0), Fill::Pattern(pattern)),
        filled(vec![Segment::Close, Segment::Line(point(1.0, 1.0))], paint(RED)),
    ]);
    assert_eq!(at(25, 25), WHITE);
}
