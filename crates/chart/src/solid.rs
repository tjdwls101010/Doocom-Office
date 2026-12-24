//! 3차원 막대. 한글은 앞면을 그대로 두고 깊이만 오른쪽 위로 비스듬히 민다(`rAngAx`).

use crate::ink::Ink;
use crate::pen::{Pen, at};
use doocom_geom::drawing::{Join, Point, Rect, Stroke};

/// 앞면의 상자와, 앞에서 뒤로 가는 벡터
#[derive(Clone, Copy, Debug)]
pub struct Box3 {
    pub front: Rect,
    pub depth: Point,
}

/// 평면 차트라면 썼을 자리 안에 상자를 놓는다. 비율은 기본 각도(rotX 15, rotY 20)로 찍은 PDF 14개에서 잰 값이다.
///
/// 세로 막대의 가운데는 숫자의 폭과 상관없이 숫자가 한 자리일 때의 가운데 `middle`에 온다.
pub fn fit(area: Rect, middle: f64, count: usize, horizontal: bool) -> Box3 {
    let count = count.max(1) as f64;
    if horizontal {
        let (left, right) = (area.x + 0.034 * area.width, area.x + 0.947 * area.width);
        let (top, bottom) = (area.y + 0.085 * area.height, area.y + 0.954 * area.height);
        let height = (bottom - top) / (1.0 + 0.163 / count);
        let depth = at(0.245 * height / count, -0.163 * height / count);
        return Box3 {
            front: Rect {
                x: left,
                y: bottom - height,
                width: (right - left - depth.x).max(1.0),
                height,
            },
            depth,
        };
    }
    let (top, bottom) = (area.y + 78.0, area.y + area.height - 180.0);
    let tall = (bottom - top).max(1.0);
    let mut height = tall / (1.0 + 0.386 / count);
    let mut width = 2.02 * height;
    let widest = 0.95 * area.width / (1.0 + 0.278 / count);
    if width > widest {
        width = widest;
        height = (tall - 0.193 * width / count).max(1.0);
    }
    let depth = at(0.278 * width / count, -0.193 * width / count);
    Box3 {
        front: Rect {
            x: (middle - (width + depth.x) / 2.0).max(area.x),
            y: bottom - height,
            width,
            height,
        },
        depth,
    }
}

/// 깊이의 0.3에서 0.7까지를 차지하는 막대 하나(깊이 간격 150%)
pub fn bar(front: Rect, depth: Point, ink: &Ink, pen: &mut Pen) {
    let near = at(depth.x * 0.3, depth.y * 0.3);
    let deep = at(depth.x * 0.4, depth.y * 0.4);
    let (left, top) = (front.x + near.x, front.y + near.y);
    let (right, bottom) = (left + front.width, top + front.height);
    // 모서리의 선은 앞면의 색이라 단색일 때만 긋는다.
    let edge = match ink {
        Ink::Solid(paint) => Some(Stroke {
            paint: *paint,
            join: Join::Round,
            ..crate::frame::rule()
        }),
        _ => None,
    };
    let tone = |factor: f64| Some(ink.shaded(factor));
    pen.polygon(
        &[
            at(right, top),
            at(right + deep.x, top + deep.y),
            at(right + deep.x, bottom + deep.y),
            at(right, bottom),
        ],
        tone(0.5),
        edge.clone(),
    );
    pen.polygon(
        &[
            at(left, top),
            at(left + deep.x, top + deep.y),
            at(right + deep.x, top + deep.y),
            at(right, top),
        ],
        tone(0.73),
        edge.clone(),
    );
    pen.rect(
        Rect {
            x: left,
            y: top,
            width: front.width,
            height: front.height,
        },
        Some(ink.clone()),
        edge,
    );
}
