//! WMF·EMF·EMF+가 함께 쓰는 GDI 도형·색·변환 도우미.

use doocom_geom::color::Color;
use doocom_geom::drawing::{
    Cap, Fill, FillRule, Item, Join, Paint, Path, Pixels, Point, Rect, Segment, Stroke, Transform,
};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

/// 0.01mm 한 단위를 HWPUNIT(1/7200인치)로 바꾸는 비율: `7200 / 2540`.
pub(crate) const HIMETRIC_TO_HWPUNIT: f64 = 7200.0 / 2540.0;

/// 96 DPI 1픽셀의 HWPUNIT 크기: `7200 / 96 = 75`.
pub(crate) const PX96_TO_HWPUNIT: f64 = 75.0;

/// GDI `COLORREF` (`0x00BBGGRR`)를 `Color`로 바꾼다.
pub(crate) fn color_from_colorref(cr: u32) -> Color {
    Color {
        red: (cr & 0xFF) as u8,
        green: ((cr >> 8) & 0xFF) as u8,
        blue: ((cr >> 16) & 0xFF) as u8,
    }
}

/// ARGB (`0xAARRGGBB`, EMF+ 색)을 `Paint`로 바꾼다.
pub(crate) fn paint_from_argb(argb: u32) -> Paint {
    let a = ((argb >> 24) & 0xFF) as f64 / 255.0;
    Paint {
        color: Color {
            red: ((argb >> 16) & 0xFF) as u8,
            green: ((argb >> 8) & 0xFF) as u8,
            blue: (argb & 0xFF) as u8,
        },
        opacity: a,
    }
}

/// 불투명한 `Paint`를 만든다.
pub(crate) fn opaque_paint(color: Color) -> Paint {
    Paint { color, opacity: 1.0 }
}

/// 두 아핀 변환을 합성한다: `outer`를 나중에 적용 (`outer(inner(p))`).
pub(crate) fn compose_transform(outer: Transform, inner: Transform) -> Transform {
    Transform {
        a: outer.a * inner.a + outer.c * inner.b,
        b: outer.b * inner.a + outer.d * inner.b,
        c: outer.a * inner.c + outer.c * inner.d,
        d: outer.b * inner.c + outer.d * inner.d,
        tx: outer.a * inner.tx + outer.c * inner.ty + outer.tx,
        ty: outer.b * inner.tx + outer.d * inner.ty + outer.ty,
    }
}

/// 점 `origin`을 중심으로 `angle_rad`만큼 회전하는 변환.
pub(crate) fn rotation_around(origin: Point, angle_rad: f64) -> Transform {
    let (sin, cos) = angle_rad.sin_cos();
    Transform {
        a: cos,
        b: sin,
        c: -sin,
        d: cos,
        tx: origin.x - cos * origin.x + sin * origin.y,
        ty: origin.y - sin * origin.x - cos * origin.y,
    }
}

/// GDI 펜 스타일(`PS_*`)에 맞는 점선 길이를 돌려준다.
pub(crate) fn pen_dash_pattern(style: u32, width: f64) -> Vec<f64> {
    let u = width.max(75.0);
    match style & 0x0F {
        1 => vec![u * 6.0, u * 3.0],                                     // PS_DASH
        2 => vec![u * 1.5, u * 2.0],                                     // PS_DOT
        3 => vec![u * 6.0, u * 2.0, u * 1.5, u * 2.0],                   // PS_DASHDOT
        4 => vec![u * 6.0, u * 2.0, u * 1.5, u * 2.0, u * 1.5, u * 2.0], // PS_DASHDOTDOT
        _ => Vec::new(),
    }
}

/// GDI 확장 펜 끝 모양(`PS_ENDCAP_*`)을 `Cap`으로 바꾼다.
pub(crate) fn pen_cap(style: u32) -> Cap {
    match style & 0x0F00 {
        0x0100 => Cap::Square, // PS_ENDCAP_SQUARE
        0x0200 => Cap::Butt,   // PS_ENDCAP_FLAT
        _ => Cap::Round,       // PS_ENDCAP_ROUND (기본값)
    }
}

/// GDI 확장 펜 꺾임 모양(`PS_JOIN_*`)을 `Join`으로 바꾼다.
pub(crate) fn pen_join(style: u32) -> Join {
    match style & 0xF000 {
        0x1000 => Join::Bevel, // PS_JOIN_BEVEL
        0x2000 => Join::Miter, // PS_JOIN_MITER
        _ => Join::Round,      // PS_JOIN_ROUND (기본값)
    }
}

/// 사각형 경로 세그먼트.
pub(crate) fn rect_segments(r: Rect) -> Vec<Segment> {
    vec![
        Segment::Move(Point { x: r.x, y: r.y }),
        Segment::Line(Point {
            x: r.x + r.width,
            y: r.y,
        }),
        Segment::Line(Point {
            x: r.x + r.width,
            y: r.y + r.height,
        }),
        Segment::Line(Point {
            x: r.x,
            y: r.y + r.height,
        }),
        Segment::Close,
    ]
}

/// 둥근 사각형 경로 세그먼트 (`rx`, `ry`는 모서리 반지름).
pub(crate) fn round_rect_segments(r: Rect, rx: f64, ry: f64) -> Vec<Segment> {
    let rx = rx.abs().min(r.width * 0.5);
    let ry = ry.abs().min(r.height * 0.5);
    if rx <= 1e-6 || ry <= 1e-6 {
        return rect_segments(r);
    }
    const K: f64 = 0.552_284_749_830_793_6;
    let kx = rx * K;
    let ky = ry * K;
    let x0 = r.x;
    let y0 = r.y;
    let x1 = r.x + r.width;
    let y1 = r.y + r.height;
    vec![
        Segment::Move(Point { x: x0 + rx, y: y0 }),
        Segment::Line(Point { x: x1 - rx, y: y0 }),
        Segment::Curve(
            Point { x: x1 - rx + kx, y: y0 },
            Point { x: x1, y: y0 + ry - ky },
            Point { x: x1, y: y0 + ry },
        ),
        Segment::Line(Point { x: x1, y: y1 - ry }),
        Segment::Curve(
            Point { x: x1, y: y1 - ry + ky },
            Point { x: x1 - rx + kx, y: y1 },
            Point { x: x1 - rx, y: y1 },
        ),
        Segment::Line(Point { x: x0 + rx, y: y1 }),
        Segment::Curve(
            Point { x: x0 + rx - kx, y: y1 },
            Point { x: x0, y: y1 - ry + ky },
            Point { x: x0, y: y1 - ry },
        ),
        Segment::Line(Point { x: x0, y: y0 + ry }),
        Segment::Curve(
            Point { x: x0, y: y0 + ry - ky },
            Point { x: x0 + rx - kx, y: y0 },
            Point { x: x0 + rx, y: y0 },
        ),
        Segment::Close,
    ]
}

/// 타원 경로 세그먼트(3차 베지어 4조각).
pub(crate) fn ellipse_segments(r: Rect) -> Vec<Segment> {
    const K: f64 = 0.552_284_749_830_793_6;
    let cx = r.x + r.width * 0.5;
    let cy = r.y + r.height * 0.5;
    let rx = r.width * 0.5;
    let ry = r.height * 0.5;
    let kx = rx * K;
    let ky = ry * K;
    vec![
        Segment::Move(Point { x: cx + rx, y: cy }),
        Segment::Curve(
            Point { x: cx + rx, y: cy + ky },
            Point { x: cx + kx, y: cy + ry },
            Point { x: cx, y: cy + ry },
        ),
        Segment::Curve(
            Point { x: cx - kx, y: cy + ry },
            Point { x: cx - rx, y: cy + ky },
            Point { x: cx - rx, y: cy },
        ),
        Segment::Curve(
            Point { x: cx - rx, y: cy - ky },
            Point { x: cx - kx, y: cy - ry },
            Point { x: cx, y: cy - ry },
        ),
        Segment::Curve(
            Point { x: cx + kx, y: cy - ry },
            Point { x: cx + rx, y: cy - ky },
            Point { x: cx + rx, y: cy },
        ),
        Segment::Close,
    ]
}

/// 타원 호를 3차 베지어 곡선으로 근사한다.
///
/// `start_angle`에서 `sweep_angle`만큼(라디안, 화면 좌표계 시계 방향 양수) 호를 만든다.
pub(crate) fn arc_segments(
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    start_angle: f64,
    sweep_angle: f64,
    move_to_start: bool,
) -> Vec<Segment> {
    if rx.abs() < 1e-6 || ry.abs() < 1e-6 || sweep_angle.abs() < 1e-9 {
        return Vec::new();
    }
    let sweep = sweep_angle.clamp(-TAU, TAU);
    let steps = ((sweep.abs() / FRAC_PI_2).ceil() as usize).clamp(1, 8);
    let dt = sweep / steps as f64;
    let alpha = (4.0 / 3.0) * (dt * 0.25).tan();

    let mut segs = Vec::with_capacity(steps + 1);
    let p0 = Point {
        x: cx + rx * start_angle.cos(),
        y: cy + ry * start_angle.sin(),
    };
    if move_to_start {
        segs.push(Segment::Move(p0));
    } else {
        segs.push(Segment::Line(p0));
    }
    let mut a = start_angle;
    for _ in 0..steps {
        let a2 = a + dt;
        let (s1, c1) = a.sin_cos();
        let (s2, c2) = a2.sin_cos();
        let cp1 = Point {
            x: cx + rx * (c1 - alpha * s1),
            y: cy + ry * (s1 + alpha * c1),
        };
        let cp2 = Point {
            x: cx + rx * (c2 + alpha * s2),
            y: cy + ry * (s2 - alpha * c2),
        };
        let end = Point {
            x: cx + rx * c2,
            y: cy + ry * s2,
        };
        segs.push(Segment::Curve(cp1, cp2, end));
        a = a2;
    }
    segs
}

/// GDI `Arc`·`Chord`·`Pie`의 방사선 끝점 두 개로 호 각도를 구해 세그먼트를 만든다.
///
/// `counterclockwise`가 참이면 화면 좌표계(Y 아래) 기준 반시계 방향(각도 감소)으로 그린다.
pub(crate) fn gdi_arc_segments(
    r: Rect,
    start_radial: Point,
    end_radial: Point,
    counterclockwise: bool,
    mode: GdiArcMode,
) -> Vec<Segment> {
    let cx = r.x + r.width * 0.5;
    let cy = r.y + r.height * 0.5;
    let rx = r.width * 0.5;
    let ry = r.height * 0.5;
    if rx.abs() < 1e-6 || ry.abs() < 1e-6 {
        return Vec::new();
    }
    let a1 = ((start_radial.y - cy) / ry).atan2((start_radial.x - cx) / rx);
    let a2 = ((end_radial.y - cy) / ry).atan2((end_radial.x - cx) / rx);
    let mut sweep = if counterclockwise {
        // Y-down 좌표계에서 반시계 방향은 각도가 줄어드는 방향이다.
        let mut d = a2 - a1;
        while d > 0.0 {
            d -= TAU;
        }
        if d.abs() < 1e-6 { -TAU } else { d }
    } else {
        let mut d = a2 - a1;
        while d < 0.0 {
            d += TAU;
        }
        if d.abs() < 1e-6 { TAU } else { d }
    };
    if sweep.abs() > TAU {
        sweep = sweep.signum() * TAU;
    }
    let mut segs = arc_segments(cx, cy, rx, ry, a1, sweep, true);
    match mode {
        GdiArcMode::Arc => {}
        GdiArcMode::Chord => segs.push(Segment::Close),
        GdiArcMode::Pie => {
            segs.push(Segment::Line(Point { x: cx, y: cy }));
            segs.push(Segment::Close);
        }
    }
    segs
}

#[derive(Clone, Copy)]
pub(crate) enum GdiArcMode {
    Arc,
    Chord,
    Pie,
}

/// 두 사각형의 교집합을 구한다. 겹치지 않으면 폭·높이 0 사각형을 돌려준다.
pub(crate) fn intersect_rect(a: Rect, b: Rect) -> Rect {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.width).min(b.x + b.width);
    let y1 = (a.y + a.height).min(b.y + b.height);
    Rect {
        x: x0,
        y: y0,
        width: (x1 - x0).max(0.0),
        height: (y1 - y0).max(0.0),
    }
}

/// 두 모서리 점으로 양수 폭·높이의 `Rect`를 만든다.
pub(crate) fn rect_from_corners(p1: Point, p2: Point) -> Rect {
    let x0 = p1.x.min(p2.x);
    let y0 = p1.y.min(p2.y);
    let x1 = p1.x.max(p2.x);
    let y1 = p1.y.max(p2.y);
    Rect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    }
}

pub(crate) fn estimate_text_width(text: &str, font_size: f64, advances: &[f64]) -> f64 {
    if let Some(&last_x) = advances.last() {
        let last_char_w = text
            .chars()
            .last()
            .map(|c| estimate_char_width(c, font_size))
            .unwrap_or(0.0);
        last_x + last_char_w
    } else {
        text.chars().map(|c| estimate_char_width(c, font_size)).sum()
    }
}

/// GDI `TextAlign` 플래그를 반영해 `Drawing::Text.origin`(기준선 왼쪽 시작점)을 보정한다.
pub(crate) fn adjust_text_origin(
    origin: Point,
    text_align: u32,
    font_size: f64,
    text: &str,
    advances: &[f64],
) -> Point {
    let mut x = origin.x;
    let mut y = origin.y;

    // 수직 정렬: TA_TOP(0), TA_BOTTOM(8), TA_BASELINE(24).
    match text_align & 0x18 {
        0x18 => {}                    // TA_BASELINE: 이미 기준선
        0x08 => y -= font_size * 0.2, // TA_BOTTOM: 아래쪽에서 descent만큼 위로
        _ => y += font_size * 0.8,    // TA_TOP: 위쪽에서 ascent만큼 아래로
    }

    // 수평 정렬: TA_LEFT(0), TA_RIGHT(2), TA_CENTER(6).
    let horiz = text_align & 0x06;
    if horiz == 0x02 || horiz == 0x06 {
        let total_w = if let Some(&last_x) = advances.last() {
            // advances는 각 글자 시작 x이므로 마지막 글자 폭을 더한다.
            let last_char_w = text
                .chars()
                .last()
                .map(|c| estimate_char_width(c, font_size))
                .unwrap_or(0.0);
            last_x + last_char_w
        } else {
            text.chars().map(|c| estimate_char_width(c, font_size)).sum()
        };
        if horiz == 0x06 {
            x -= total_w * 0.5;
        } else {
            x -= total_w;
        }
    }

    Point { x, y }
}

fn estimate_char_width(c: char, font_size: f64) -> f64 {
    if c.is_ascii() {
        font_size * 0.55
    } else {
        font_size * 0.95
    }
}

/// 문자열의 `dx` 간격 배열을 `Drawing::Text.advances`(각 글자 시작 x)로 바꾼다.
pub(crate) fn dx_to_advances(dx: &[f64]) -> Vec<f64> {
    if dx.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(dx.len());
    let mut acc = 0.0;
    for &step in dx {
        out.push(acc);
        acc += step;
    }
    out
}

/// 사각형 채우기 경로 `Item`을 만든다.
pub(crate) fn make_filled_rect(r: Rect, fill: Fill, stroke: Option<Stroke>) -> Item {
    Item::Path(Path {
        segments: rect_segments(r),
        fill: Some(fill),
        rule: FillRule::NonZero,
        stroke,
    })
}

/// 두 사각형이 거의 같은 위치·크기인지 확인한다(마스크-컬러 쌍 매칭용).
pub(crate) fn rects_approx_eq(a: Rect, b: Rect) -> bool {
    let eps = 1.0;
    (a.x - b.x).abs() <= eps
        && (a.y - b.y).abs() <= eps
        && (a.width - b.width).abs() <= eps
        && (a.height - b.height).abs() <= eps
}

/// 부분 클리핑된 원본 비율 `(u0, v0, u1, v1)`에 맞춰 목적지 사각형을 줄인다.
pub(crate) fn sub_rect(dst: Rect, uv: (f64, f64, f64, f64)) -> Rect {
    Rect {
        x: dst.x + dst.width * uv.0,
        y: dst.y + dst.height * uv.1,
        width: dst.width * (uv.2 - uv.0),
        height: dst.height * (uv.3 - uv.1),
    }
}

/// GDI 각도(0.1도 단위, 반시계 방향 양수)를 화면 좌표계(Y-down, 시계 방향 양수) 라디안으로 바꾼다.
pub(crate) fn escapement_to_radians(escapement_tenths_deg: i32) -> f64 {
    -(escapement_tenths_deg as f64) * 0.1 * (PI / 180.0)
}

/// GDI 빗금 스타일(`HS_*` 0..=5)을 8×8 RGBA 타일 `Pixels`로 만든다.
pub(crate) fn hatch_pattern_tile(hatch: u32, fg: Paint, bg: Option<Paint>) -> Pixels {
    let fg_px = [
        fg.color.red,
        fg.color.green,
        fg.color.blue,
        (fg.opacity.clamp(0.0, 1.0) * 255.0).round() as u8,
    ];
    let bg_px = match bg {
        Some(b) => [
            b.color.red,
            b.color.green,
            b.color.blue,
            (b.opacity.clamp(0.0, 1.0) * 255.0).round() as u8,
        ],
        None => [0, 0, 0, 0],
    };
    let mut data = vec![0u8; 8 * 8 * 4];
    for y in 0..8usize {
        for x in 0..8usize {
            let hit = match hatch {
                0 => y == 4,               // HS_HORIZONTAL
                1 => x == 4,               // HS_VERTICAL
                2 => x == y,               // HS_FDIAGONAL (\)
                3 => x + y == 7,           // HS_BDIAGONAL (/)
                4 => x == 4 || y == 4,     // HS_CROSS
                5 => x == y || x + y == 7, // HS_DIAGCROSS
                _ => (x + y) % 2 == 0,
            };
            let o = (y * 8 + x) * 4;
            data[o..o + 4].copy_from_slice(if hit { &fg_px } else { &bg_px });
        }
    }
    Pixels {
        width: 8,
        height: 8,
        data: Arc::from(data),
    }
}
