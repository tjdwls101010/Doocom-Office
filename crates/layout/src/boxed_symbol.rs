//! 네모나 동그라미 안에 글이 든, 한글만 쓰는 문자. 같은 모양의 표준 문자가 없어 틀과 글을 따로 그린다. 모양은 한글이 만든 PDF에서 잰 것이다(`docs/layout-rules.md`의 「한컴 전용 문자」).

use crate::decor::{DOT, polyline};
use doocom_geom::{
    color::Color,
    drawing::{Fill, FillRule, Item, Paint, Path, Point, Rect, Segment},
};

pub(crate) struct BoxedSymbol {
    /// 문서에 적힌 글자
    pub character: char,
    kind: Kind,
    text: &'static str,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Square,
    Rounded,
    Circle,
    /// 검은 네모 안의 흰 화살표. 참이면 아래쪽이다.
    Arrow(bool),
}

/// 틀의 왼쪽과 오른쪽에 비는 폭, 기준선에서 잰 위와 아래. 모두 글자 크기에 대한 비율이다.
const BESIDE: f64 = 0.05;
const ABOVE: f64 = 0.81;
const BELOW: f64 = 0.05;

impl BoxedSymbol {
    pub fn of(c: char) -> Option<BoxedSymbol> {
        const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
        let (kind, text) = match c {
            '\u{f02b0}'..='\u{f02b9}' => (Kind::Square, DIGITS[c as usize - 0xf02b0]),
            '\u{f00c1}' => (Kind::Rounded, "끝"),
            '\u{f00da}' => (Kind::Rounded, "예"),
            '\u{f00e1}' => (Kind::Rounded, "인"),
            '\u{f03a0}' => (Kind::Rounded, "Enter↵"),
            '\u{f03a7}' => (Kind::Rounded, "−"),
            '\u{f03a8}' => (Kind::Rounded, "+"),
            '\u{f012b}' => (Kind::Circle, "인"),
            '\u{f007e}' => (Kind::Arrow(false), ""),
            '\u{f007f}' => (Kind::Arrow(true), ""),
            _ => return None,
        };
        Some(BoxedSymbol {
            character: c,
            kind,
            text,
        })
    }

    pub fn text(&self) -> &'static str {
        self.text
    }

    /// 틀 안의 글의 크기. 네모 안의 숫자는 본문의 숫자와 같은 크기다.
    pub fn scale(&self) -> f64 {
        match self.kind {
            Kind::Square => 1.0,
            Kind::Circle => 0.65,
            _ => 0.75,
        }
    }

    /// 글의 기준선이 줄의 기준선에서 내려가는 거리(글자 크기에 대한 비율). 글의 가운데를 틀의 가운데에 맞춘다.
    pub fn drop(&self) -> f64 {
        let middle = (BELOW - ABOVE) / 2.0;
        middle + 0.35 * self.scale()
    }

    /// 틀. `left`와 `right`는 문자가 차지하는 자리다.
    pub fn frame(&self, [left, right, base]: [f64; 3], size: f64, color: Color) -> Option<Item> {
        let area = Rect {
            x: left + BESIDE * size,
            y: base - ABOVE * size,
            width: right - left - 2.0 * BESIDE * size,
            height: (ABOVE + BELOW) * size,
        };
        if area.width <= 0.0 {
            return None;
        }
        let width = (0.02 * size / DOT).round().max(1.0) * DOT;
        let side = area.width.min(area.height);
        Some(match self.kind {
            Kind::Square => polyline(rounded(area, 0.0), color, width),
            Kind::Rounded => polyline(rounded(area, 0.12 * side), color, width),
            Kind::Circle => polyline(rounded(area, side / 2.0), color, width),
            Kind::Arrow(down) => {
                let mut segments = rounded(area, 0.0);
                segments.extend(arrow(area, down));
                Item::Path(Path {
                    segments,
                    fill: Some(Fill::Solid(Paint { color, opacity: 1.0 })),
                    rule: FillRule::EvenOdd,
                    stroke: None,
                })
            }
        })
    }
}

/// 귀퉁이가 둥근 네모
fn rounded(area: Rect, radius: f64) -> Vec<Segment> {
    let (right, bottom) = (area.x + area.width, area.y + area.height);
    let corners = [(area.x, area.y), (right, area.y), (right, bottom), (area.x, bottom)];
    crate::figure::rounded(corners.map(|(x, y)| Point { x, y }), radius)
}

/// 네모 안에 그리는 두꺼운 화살표
fn arrow(area: Rect, down: bool) -> Vec<Segment> {
    // 오른쪽을 향한 화살표를 네모의 가운데에서 잰 자리
    const SHAPE: [(f64, f64); 7] = [
        (-0.32, -0.18),
        (0.02, -0.18),
        (0.02, -0.36),
        (0.36, 0.0),
        (0.02, 0.36),
        (0.02, 0.18),
        (-0.32, 0.18),
    ];
    let at = |(along, aside): (f64, f64)| {
        let (x, y) = if down { (-aside, along) } else { (along, aside) };
        Point {
            x: area.x + area.width * (0.5 + x),
            y: area.y + area.height * (0.5 + y),
        }
    };
    let points = SHAPE.map(at).into_iter().enumerate();
    let mut out: Vec<Segment> = points
        .map(|(index, own)| {
            if index == 0 {
                Segment::Move(own)
            } else {
                Segment::Line(own)
            }
        })
        .collect();
    out.push(Segment::Close);
    out
}
