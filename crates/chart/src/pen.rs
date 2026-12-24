//! 그리기 명령을 쌓는 붓

use crate::TextMeasure;
use crate::ink::Ink;
use crate::model::{Line, Symbol, TextStyle};
use doocom_geom::drawing::*;

/// 원의 4분의 1을 3차 곡선 하나로 흉내 낼 때 조절점까지의 거리
const ARC: f64 = 0.552_284_749_830_793_4;

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Start,
    Middle,
    End,
}

pub struct Pen<'a> {
    pub items: Vec<Item>,
    measure: &'a dyn TextMeasure,
}

pub fn at(x: f64, y: f64) -> Point {
    Point { x, y }
}

/// 문서가 정하지 않은 색과 굵기를 채워 선으로 만든다. 없애라고 한 선이면 `None`이다.
pub fn stroke(line: &Line, paint: Paint, width: f64) -> Option<Stroke> {
    Some(Stroke {
        paint: line.paint.or(paint)?,
        width: line.width.unwrap_or(width),
        cap: Cap::Butt,
        join: Join::Miter,
        dash: line.dash.clone(),
    })
}

impl<'a> Pen<'a> {
    pub fn new(measure: &'a dyn TextMeasure) -> Self {
        Pen {
            items: Vec::new(),
            measure,
        }
    }

    pub fn width(&self, text: &str, style: &TextStyle) -> f64 {
        let width = self
            .measure
            .width(text, font_for(text, style), style.size, style.bold, style.italic);
        if width.is_finite() { width.max(0.0) } else { 0.0 }
    }

    pub fn widest<'t>(&self, texts: impl IntoIterator<Item = &'t str>, style: &TextStyle) -> f64 {
        texts
            .into_iter()
            .map(|text| self.width(text, style))
            .fold(0.0, f64::max)
    }

    pub fn text(&mut self, text: &str, style: &TextStyle, x: f64, baseline: f64, align: Align) {
        let item = self.text_item(text, style, x, baseline, align);
        self.items.extend(item);
    }

    fn text_item(&self, text: &str, style: &TextStyle, x: f64, baseline: f64, align: Align) -> Option<Item> {
        if text.trim().is_empty() {
            return None;
        }
        let shift = match align {
            Align::Start => 0.0,
            Align::Middle => self.width(text, style) / 2.0,
            Align::End => self.width(text, style),
        };
        Some(Item::Text(Text {
            text: text.to_owned(),
            origin: at(x - shift, baseline),
            font: font_for(text, style).to_owned(),
            size: style.size,
            bold: style.bold,
            italic: style.italic,
            paint: style.paint,
            advances: Vec::new(),
        }))
    }

    /// 글을 `(x, y)`를 축으로 시계 방향 `degrees`만큼 돌린다. `y`는 돌리기 전 기준선이다.
    pub fn turned_text(&mut self, text: &str, style: &TextStyle, pivot: Point, degrees: f64, down: f64, align: Align) {
        let Some(item) = self.text_item(text, style, 0.0, down, align) else {
            return;
        };
        let (sin, cos) = degrees.to_radians().sin_cos();
        self.items.push(Item::Group(Group {
            transform: Transform {
                a: cos,
                b: sin,
                c: -sin,
                d: cos,
                tx: pivot.x,
                ty: pivot.y,
            },
            clip: None,
            items: vec![item],
        }));
    }

    /// 글자를 한 자씩 위에서 아래로 쌓는다.
    pub fn stacked_text(&mut self, text: &str, style: &TextStyle, center: f64, top: f64) {
        let step = stacked_step(style);
        for (i, c) in text.chars().enumerate() {
            let baseline = top + step * i as f64 + style.size * 0.86;
            self.text(&c.to_string(), style, center, baseline, Align::Middle);
        }
    }

    pub fn path(&mut self, segments: Vec<Segment>, fill: Option<Ink>, stroke: Option<Stroke>) {
        if fill.is_some() || stroke.is_some() {
            self.items.push(Item::Path(Path {
                fill: fill.map(|ink| match ink {
                    Ink::Solid(paint) => Fill::Solid(paint),
                    ink => ink.over(area_of(&segments)),
                }),
                segments,
                rule: FillRule::NonZero,
                stroke,
            }));
        }
    }

    pub fn rect(&mut self, area: Rect, fill: Option<Ink>, stroke: Option<Stroke>) {
        self.path(rect_path(area), fill, stroke);
    }

    pub fn polygon(&mut self, points: &[Point], fill: Option<Ink>, stroke: Option<Stroke>) {
        let mut segments = open_path(points);
        segments.push(Segment::Close);
        self.path(segments, fill, stroke);
    }

    pub fn line(&mut self, from: Point, to: Point, stroke: Stroke) {
        self.path(vec![Segment::Move(from), Segment::Line(to)], None, Some(stroke));
    }

    pub fn group(&mut self, clip: Vec<Segment>, items: Vec<Item>) {
        if !items.is_empty() {
            self.items.push(Item::Group(Group {
                transform: Transform::IDENTITY,
                clip: Some((clip, FillRule::NonZero)),
                items,
            }));
        }
    }

    /// `size`는 표식을 감싸는 정사각형의 한 변이다.
    pub fn marker(&mut self, symbol: Symbol, center: Point, size: f64, fill: Option<Ink>, outline: Option<Stroke>) {
        // 같은 크기를 적어도 모양마다 차지하는 폭이 다르다(7pt에서 네모 600, 마름모 570, 세모 700).
        let r = size / 2.0
            * match symbol {
                Symbol::Square | Symbol::Circle => 0.857,
                Symbol::Diamond => 0.81,
                _ => 1.0,
            };
        let Point { x, y } = center;
        let bare = |paint: Paint| Stroke {
            paint,
            width: 75.0,
            cap: Cap::Butt,
            join: Join::Miter,
            dash: Vec::new(),
        };
        let mut bars = |lines: &[(f64, f64, f64, f64)]| {
            let Some(stroke) = outline.clone().or(fill.as_ref().and_then(Ink::flat).map(bare)) else {
                return;
            };
            let segments = lines
                .iter()
                .flat_map(|(x1, y1, x2, y2)| {
                    [
                        Segment::Move(at(x + x1 * r, y + y1 * r)),
                        Segment::Line(at(x + x2 * r, y + y2 * r)),
                    ]
                })
                .collect();
            self.path(segments, None, Some(stroke));
        };
        const DIAGONALS: [(f64, f64, f64, f64); 2] = [(-1.0, -1.0, 1.0, 1.0), (-1.0, 1.0, 1.0, -1.0)];
        const UPRIGHT: (f64, f64, f64, f64) = (0.0, -1.0, 0.0, 1.0);
        match symbol {
            Symbol::Cross => bars(&DIAGONALS),
            Symbol::Star => bars(&[DIAGONALS[0], DIAGONALS[1], UPRIGHT]),
            Symbol::Plus => bars(&[UPRIGHT, (-1.0, 0.0, 1.0, 0.0)]),
            Symbol::Diamond => self.polygon(&[at(x, y - r), at(x + r, y), at(x, y + r), at(x - r, y)], fill, outline),
            Symbol::Square => self.polygon(
                &[at(x - r, y - r), at(x + r, y - r), at(x + r, y + r), at(x - r, y + r)],
                fill,
                outline,
            ),
            Symbol::Triangle => self.polygon(&[at(x, y - r), at(x + r, y + r), at(x - r, y + r)], fill, outline),
            Symbol::Circle => self.path(ellipse(center, r, r), fill, outline),
            Symbol::Dash | Symbol::Dot => {
                let half = if symbol == Symbol::Dash { r } else { r / 2.0 };
                let (top, bottom) = (y - r / 4.0, y + r / 4.0);
                self.polygon(
                    &[at(x, top), at(x + half, top), at(x + half, bottom), at(x, bottom)],
                    fill,
                    outline,
                );
            }
        }
    }
}

/// 도형을 감싸는 상자. 곡선은 위의 점을 몇 개 잡아 어림한다.
fn area_of(segments: &[Segment]) -> Rect {
    const STEPS: u32 = 12;
    let (mut low, mut high) = (at(f64::MAX, f64::MAX), at(f64::MIN, f64::MIN));
    let mut last = at(0.0, 0.0);
    let mut cover = |p: Point| {
        low = at(low.x.min(p.x), low.y.min(p.y));
        high = at(high.x.max(p.x), high.y.max(p.y));
    };
    for segment in segments {
        match *segment {
            Segment::Move(p) | Segment::Line(p) => {
                cover(p);
                last = p;
            }
            Segment::Curve(a, b, end) => {
                for step in 1..=STEPS {
                    let t = f64::from(step) / f64::from(STEPS);
                    let u = 1.0 - t;
                    let mix = |p: f64, q: f64, r: f64, s: f64| {
                        u * u * u * p + 3.0 * u * u * t * q + 3.0 * u * t * t * r + t * t * t * s
                    };
                    cover(at(mix(last.x, a.x, b.x, end.x), mix(last.y, a.y, b.y, end.y)));
                }
                last = end;
            }
            Segment::Close => {}
        }
    }
    Rect {
        x: low.x,
        y: low.y,
        width: (high.x - low.x).max(0.0),
        height: (high.y - low.y).max(0.0),
    }
}

pub fn stacked_step(style: &TextStyle) -> f64 {
    style.size * 1.0
}

fn font_for<'s>(text: &str, style: &'s TextStyle) -> &'s str {
    if text.is_ascii() { &style.latin } else { &style.font }
}

pub fn rect_path(area: Rect) -> Vec<Segment> {
    let (right, bottom) = (area.x + area.width, area.y + area.height);
    vec![
        Segment::Move(at(area.x, area.y)),
        Segment::Line(at(right, area.y)),
        Segment::Line(at(right, bottom)),
        Segment::Line(at(area.x, bottom)),
        Segment::Close,
    ]
}

pub fn open_path(points: &[Point]) -> Vec<Segment> {
    points
        .iter()
        .enumerate()
        .map(|(i, point)| {
            if i == 0 {
                Segment::Move(*point)
            } else {
                Segment::Line(*point)
            }
        })
        .collect()
}

/// 점들을 지나는 부드러운 곡선. 끝점은 한 번 더 쓴다.
pub fn smooth_path(points: &[Point]) -> Vec<Segment> {
    let mut segments: Vec<Segment> = points.first().map(|p| Segment::Move(*p)).into_iter().collect();
    for i in 1usize..points.len() {
        let before = points[i.saturating_sub(2)];
        let (from, to) = (points[i - 1], points[i]);
        let after = points[(i + 1).min(points.len() - 1)];
        segments.push(Segment::Curve(
            at(from.x + (to.x - before.x) / 6.0, from.y + (to.y - before.y) / 6.0),
            at(to.x - (after.x - from.x) / 6.0, to.y - (after.y - from.y) / 6.0),
            to,
        ));
    }
    segments
}

pub fn ellipse(center: Point, rx: f64, ry: f64) -> Vec<Segment> {
    let mut segments = vec![Segment::Move(on_ellipse(center, rx, ry, 0.0))];
    segments.extend(arc(center, rx, ry, 0.0, 360.0));
    segments.push(Segment::Close);
    segments
}

/// 12시에서 시계 방향으로 잰 각도(도)에 있는 점
pub fn on_ellipse(center: Point, rx: f64, ry: f64, degrees: f64) -> Point {
    let (sin, cos) = degrees.to_radians().sin_cos();
    at(center.x + rx * sin, center.y - ry * cos)
}

/// `from`에 있는 붓이 `to`까지 시계 방향(`to`가 작으면 반대 방향)으로 도는 호
pub fn arc(center: Point, rx: f64, ry: f64, from: f64, to: f64) -> Vec<Segment> {
    let count = ((to - from).abs() / 90.0).ceil().clamp(1.0, 8.0);
    let step = (to - from) / count;
    // 90도에서 ARC가 되는 일반식
    let handle = if step.abs() == 90.0 {
        ARC * step.signum()
    } else {
        4.0 / 3.0 * (step.to_radians() / 4.0).tan()
    };
    (0..count as usize)
        .map(|i| {
            let (a, b) = (from + step * i as f64, from + step * (i + 1) as f64);
            let (start, end) = (on_ellipse(center, rx, ry, a), on_ellipse(center, rx, ry, b));
            let ((sa, ca), (sb, cb)) = (a.to_radians().sin_cos(), b.to_radians().sin_cos());
            Segment::Curve(
                at(start.x + rx * ca * handle, start.y + ry * sa * handle),
                at(end.x - rx * cb * handle, end.y - ry * sb * handle),
                end,
            )
        })
        .collect()
}
