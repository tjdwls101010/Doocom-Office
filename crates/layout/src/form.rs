//! 양식 개체의 모습. 한글 2020이 만든 PDF(`form-002`, `basic/request`)와 2022의 `basic/calendar_year`를 따른다.
//!
//! 성진: 단추의 입체 테두리를 두 겹이 아니라 한 겹으로 그린다. 화면에서 고칠 수 있게 되면(양식 편집) 시스템의 단추로 바꾼다.

use crate::{
    decor::{DOT, filled, polyline},
    line_break::BASELINE,
    pages::Frame,
    scene::Mark,
};
use doocom_geom::{
    color::Color,
    drawing::{Point, Rect, Segment},
};
use doocom_model::{
    form::{ButtonState, EditAlignment, Form, FormKind},
    style::CharShape,
};

/// 단추의 네모나 동그라미와 글 사이(글자 크기에 대한 비율)
const GAP: f64 = 0.25;
/// 입력 상자의 글이 테두리에서 떨어진 거리(HWPUNIT). `calendar_year`에서 1.6pt다.
const INSET: f64 = 160.0;
/// 단추의 표시가 차지하는 자리와, 그 가운데에 그리는 동그라미와 네모의 크기(글자 크기에 대한 비율). `request`에서 8.52pt 글자에 자리가 8.25pt다.
const CELL: f64 = 0.96;
const RADIO: f64 = 0.7;
const BOX: f64 = 0.8;

/// 글 한 토막과 그 왼쪽 끝, 기준선
pub(crate) struct Words {
    pub text: String,
    pub x: f64,
    pub base: f64,
}

fn gray(level: u8) -> Color {
    Color {
        red: level,
        green: level,
        blue: level,
    }
}

fn boxed(area: Rect) -> Vec<Segment> {
    let (right, bottom) = (area.x + area.width, area.y + area.height);
    let line = |x, y| Segment::Line(Point { x, y });
    vec![
        Segment::Move(Point { x: area.x, y: area.y }),
        line(right, area.y),
        line(right, bottom),
        line(area.x, bottom),
        Segment::Close,
    ]
}

fn circle(center: (f64, f64), radius: f64) -> Vec<Segment> {
    let area = [
        (center.0 - radius, center.1 - radius),
        (center.0 + radius, center.1 - radius),
        (center.0 + radius, center.1 + radius),
        (center.0 - radius, center.1 + radius),
    ];
    crate::figure::rounded(area.map(|(x, y)| Point { x, y }), radius)
}

/// 테두리와 배경을 `out`에 그리고 쓸 글을 준다. `width`는 글의 폭을 잰다.
pub(crate) fn draw(
    form: &Form,
    area: Frame,
    shape: &CharShape,
    width: &mut dyn FnMut(&str) -> f64,
    out: &mut Vec<Mark>,
) -> Vec<Words> {
    let area = Rect::from(area);
    let size = f64::from(shape.size.0);
    // 글의 가운데를 개체의 가운데에 맞춘다.
    let base = area.y + area.height / 2.0 + (BASELINE - 0.5) * size;
    let words = |text: &str, x: f64| Words {
        text: text.to_owned(),
        x,
        base,
    };
    let edges = [area.x, area.y, area.x + area.width, area.y + area.height];
    let fill = |out: &mut Vec<Mark>| out.push(Mark::Item(filled(edges, form.background)));
    match &form.kind {
        FormKind::CheckBox(button) => {
            if button.opaque {
                fill(out);
            }
            let side = BOX * size;
            let left = area.x + (CELL - BOX) / 2.0 * size;
            let own = Rect {
                x: left,
                y: area.y + (area.height - side) / 2.0,
                width: side,
                height: side,
            };
            out.push(Mark::Item(polyline(boxed(own), form.color, DOT * 4.0)));
            let at = |x: f64, y: f64| Point {
                x: own.x + side * x,
                y: own.y + side * y,
            };
            let strokes: &[(f64, f64)] = match button.state {
                ButtonState::Off => &[],
                ButtonState::On => &[(0.15, 0.5), (0.42, 0.8), (0.42, 0.8), (0.88, 0.15)],
                ButtonState::Mixed => &[(0.15, 0.15), (0.85, 0.85), (0.85, 0.15), (0.15, 0.85)],
            };
            for pair in strokes.chunks(2) {
                let line = vec![
                    Segment::Move(at(pair[0].0, pair[0].1)),
                    Segment::Line(at(pair[1].0, pair[1].1)),
                ];
                out.push(Mark::Item(polyline(line, form.color, DOT * 8.0)));
            }
            vec![words(&form.text, area.x + (CELL + GAP) * size)]
        }
        FormKind::RadioButton(button) => {
            if button.opaque {
                fill(out);
            }
            let radius = RADIO * size / 2.0;
            let center = (area.x + CELL * size / 2.0, area.y + area.height / 2.0);
            out.push(Mark::Item(polyline(circle(center, radius), gray(0x69), DOT * 4.0)));
            if button.state != ButtonState::Off {
                let mut dot = circle(center, radius * 0.4);
                dot.push(Segment::Close);
                out.push(Mark::Item(crate::decor::solid(dot, form.color)));
            }
            vec![words(&form.text, area.x + (CELL + GAP) * size)]
        }
        FormKind::PushButton(_) => {
            fill(out);
            out.push(Mark::Item(polyline(boxed(area), gray(0x69), DOT * 4.0)));
            let own = width(&form.text);
            vec![words(&form.text, area.x + (area.width - own) / 2.0)]
        }
        FormKind::ComboBox { .. } => {
            fill(out);
            out.push(Mark::Item(polyline(boxed(area), gray(0xAA), DOT * 6.0)));
            // 오른쪽 끝의 펼치는 단추
            let side = area.height.min(area.width);
            let (x, y) = (area.x + area.width - side / 2.0, area.y + area.height / 2.0);
            let reach = side * 0.2;
            let arrow = vec![
                Segment::Move(Point {
                    x: x - reach,
                    y: y - reach / 2.0,
                }),
                Segment::Line(Point {
                    x: x + reach,
                    y: y - reach / 2.0,
                }),
                Segment::Line(Point { x, y: y + reach / 2.0 }),
                Segment::Close,
            ];
            out.push(Mark::Item(crate::decor::solid(arrow, form.color)));
            vec![words(&form.text, area.x + INSET)]
        }
        FormKind::Edit(edit) => {
            fill(out);
            out.push(Mark::Item(polyline(boxed(area), gray(0xAA), DOT * 6.0)));
            let text = match edit.password.chars().next() {
                Some(mask) => mask.to_string().repeat(form.text.chars().count()),
                None => form.text.clone(),
            };
            let room = area.width - 2.0 * INSET - width(&text);
            let x = match edit.alignment {
                EditAlignment::Left => 0.0,
                EditAlignment::Center => room / 2.0,
                EditAlignment::Right => room,
            };
            vec![words(&text, area.x + INSET + x)]
        }
    }
}
