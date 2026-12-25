//! 쪽에 그리는 선과 면: 표의 테두리와 배경, 구분선. 좌표는 쪽의 왼쪽 위에서 잰 HWPUNIT이다. 규칙은 `docs/layout-rules.md`의 「선과 면」에 있다.

use crate::{
    pages::{Frame, PageObject},
    scene::{BackdropMark, Mark},
};
use doocom_geom::{
    color::Color,
    drawing::{
        Cap, Fill, FillRule, Gradient, GradientShape, Group, Item, Paint, Path, Point, Rect, Segment, Stroke, Transform,
    },
};
use doocom_model::{
    style::{self, Border, BorderFill, CenterLine, GradientKind, Hatch, LineKind, Styles},
    table::Table,
};

/// 한글이 선과 자리를 맞추는 600dpi의 한 점
pub(crate) const DOT: f64 = 12.0;

/// 명세의 굵기 번호마다의 굵기(점). `mm ÷ 25.4 × 600`을 반올림한 것이다.
const WIDTHS: [u8; 16] = [2, 3, 4, 5, 6, 7, 9, 12, 14, 17, 24, 35, 47, 71, 94, 118];

pub(crate) fn dots(border: &Border) -> f64 {
    f64::from(WIDTHS[usize::from(border.width).min(WIDTHS.len() - 1)])
}

fn paint(color: Color) -> Paint {
    Paint { color, opacity: 1.0 }
}

/// 선 하나를 이루는 줄들: 가운데에서 벗어난 거리와 굵기(점). 위나 왼쪽이 앞이다.
pub(crate) fn stripes(kind: LineKind, whole: f64) -> Vec<(f64, f64)> {
    match kind {
        // 규칙 "이중선": 선, 틈, 선이 1:2:1이고 칸의 경계가 가운데다.
        LineKind::Double => {
            let own = (whole / 4.0).floor().max(1.0);
            vec![(-1.5 * own, own), (1.5 * own, own)]
        }
        LineKind::ThinThick | LineKind::ThickThin => {
            let thick = (whole * 0.54).round().max(1.0);
            let thin = (whole * 0.23).round().max(1.0);
            let (thin_at, thick_at) = ((thin - whole) / 2.0, (whole - thick) / 2.0);
            match kind {
                LineKind::ThinThick => vec![(thin_at, thin), (thick_at, thick)],
                _ => vec![(-thick_at, thick), (-thin_at, thin)],
            }
        }
        // 성진: 삼중선은 그려진 문서를 보지 못해 1:1:2:1:1로 어림했다. 한글의 PDF가 생기면 잰다.
        LineKind::ThinThickThin => {
            let thin = (whole / 6.0).round().max(1.0);
            let aside = (whole - thin) / 2.0;
            vec![(-aside, thin), (0.0, (whole / 3.0).round().max(1.0)), (aside, thin)]
        }
        // 성진: 물결과 입체 선은 곧은 선으로 그린다. 그려진 문서를 보지 못했다.
        _ => vec![(0.0, whole)],
    }
}

/// 그은 길이와 뗀 길이(HWPUNIT)
pub(crate) fn dash(kind: LineKind, width: f64) -> (Vec<f64>, Cap) {
    // 짧은 선 하나의 길이
    let unit = (1.44 * width).round();
    let own = match kind {
        LineKind::Dash => vec![unit, (1.5 * unit).floor()],
        LineKind::Dot => vec![(6.5 * width).round(), (3.75 * width).round()],
        LineKind::DashDot => vec![10.0 * unit, 3.0 * unit, unit, 3.0 * unit],
        LineKind::DashDotDot => vec![10.0 * unit, 3.0 * unit, unit, 3.0 * unit, unit, 3.0 * unit],
        LineKind::LongDash => vec![10.0 * unit, 3.0 * unit],
        // 지름이 굵기와 같은 동그라미가 지름의 두 배마다 온다.
        LineKind::Circle => return (vec![0.0, 2.0 * width * DOT], Cap::Round),
        _ => vec![],
    };
    (own.into_iter().map(|length| length * DOT).collect(), Cap::Butt)
}

/// `from`에서 `to`까지, 굵기가 `whole`점인 선. `across`는 선에 수직인 방향이다.
pub(crate) fn line(
    kind: LineKind,
    color: Color,
    whole: f64,
    from: Point,
    to: Point,
    across: Point,
) -> impl Iterator<Item = Item> {
    let own = stripes(kind, whole).into_iter();
    own.map(move |own| stripe(kind, color, own, from, to, across))
}

/// 선 하나를 이루는 줄 가운데 하나
fn stripe(kind: LineKind, color: Color, (aside, width): (f64, f64), from: Point, to: Point, across: Point) -> Item {
    let shifted = |point: Point| Point {
        x: point.x + across.x * aside * DOT,
        y: point.y + across.y * aside * DOT,
    };
    let (dash, cap) = dash(kind, width);
    Item::Path(Path {
        segments: vec![Segment::Move(shifted(from)), Segment::Line(shifted(to))],
        stroke: Some(Stroke {
            paint: paint(color),
            width: width * DOT,
            cap,
            join: Default::default(),
            dash,
        }),
        ..Path::default()
    })
}

/// 꺾이는 선 하나
pub(crate) fn polyline(segments: Vec<Segment>, color: Color, width: f64) -> Item {
    Item::Path(Path {
        segments,
        stroke: Some(Stroke {
            paint: paint(color),
            width,
            cap: Cap::Butt,
            join: Default::default(),
            dash: vec![],
        }),
        ..Path::default()
    })
}

fn border_line(border: &Border, from: Point, to: Point, across: Point) -> impl Iterator<Item = Item> + use<> {
    line(border.kind, border.color, dots(border), from, to, across)
}

/// 한 색으로 칠한 네모. 왼쪽, 위, 오른쪽, 아래의 차례다.
pub(crate) fn solid(segments: Vec<Segment>, color: Color) -> Item {
    Item::Path(Path {
        segments,
        fill: Some(Fill::Solid(paint(color))),
        ..Path::default()
    })
}

pub(crate) fn filled([left, top, right, bottom]: [f64; 4], color: Color) -> Item {
    let area = Edges {
        left,
        top,
        right,
        bottom,
    };
    Item::Path(Path {
        segments: corners(area),
        fill: Some(Fill::Solid(paint(color))),
        ..Path::default()
    })
}

/// 네모의 배경과 둘레의 선
pub(crate) fn boxed(area: Rect, own: &BorderFill) -> Vec<Mark> {
    let lines = borders(area.into(), own, false).into_iter().map(Mark::Item);
    fills(&corners(area.into()), area, &own.fill)
        .into_iter()
        .chain(lines)
        .collect()
}

pub(crate) fn corners(area: Edges) -> Vec<Segment> {
    let point = |x, y| Point { x, y };
    vec![
        Segment::Move(point(area.left, area.top)),
        Segment::Line(point(area.right, area.top)),
        Segment::Line(point(area.right, area.bottom)),
        Segment::Line(point(area.left, area.bottom)),
        Segment::Close,
    ]
}

/// 네모의 네 변(HWPUNIT)
#[derive(Clone, Copy)]
pub(crate) struct Edges {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl From<Frame> for Edges {
    fn from(area: Frame) -> Self {
        Rect::from(area).into()
    }
}

impl From<Edges> for Rect {
    fn from(area: Edges) -> Self {
        Rect {
            x: area.left,
            y: area.top,
            width: area.right - area.left,
            height: area.bottom - area.top,
        }
    }
}

impl From<Rect> for Edges {
    fn from(area: Rect) -> Self {
        Edges {
            left: area.x,
            top: area.y,
            right: area.x + area.width,
            bottom: area.y + area.height,
        }
    }
}

impl From<Frame> for Rect {
    fn from(area: Frame) -> Self {
        let [x, y, width, height] = [area.left, area.top, area.width, area.height].map(|own| f64::from(own.0));
        Rect { x, y, width, height }
    }
}

const RIGHTWARD: Point = Point { x: 1.0, y: 0.0 };
pub(crate) const DOWNWARD: Point = Point { x: 0.0, y: 1.0 };

/// 네모를 두르는 선과 대각선. `tall`이면 세로선도 모서리 밖까지 긋는다.
pub(crate) fn borders(area: Edges, own: &BorderFill, tall: bool) -> Vec<Item> {
    let point = |x, y| Point { x, y };
    let mut out = vec![];
    let (across, down) = ([area.left, area.right], [area.top, area.bottom]);
    let (beside, level) = ([&own.left, &own.right], [&own.top, &own.bottom]);
    for (side, border) in beside.into_iter().enumerate() {
        for (own, [top, bottom]) in edge(border, side, level, down, tall) {
            let (from, to) = (point(across[side], top), point(across[side], bottom));
            out.extend(border.map(|border| stripe(border.kind, border.color, own, from, to, RIGHTWARD)));
        }
    }
    for (side, border) in level.into_iter().enumerate() {
        for (own, [left, right]) in edge(border, side, beside, across, true) {
            let (from, to) = (point(left, down[side]), point(right, down[side]));
            out.extend(border.map(|border| stripe(border.kind, border.color, own, from, to, DOWNWARD)));
        }
    }
    if let Some(border) = &own.diagonal {
        let across = |from: Point, to: Point| {
            let (x, y) = (to.x - from.x, to.y - from.y);
            let length = x.hypot(y).max(1.0);
            point(-y / length, x / length)
        };
        let mut diagonal = |from: Point, to: Point| out.extend(border_line(border, from, to, across(from, to)));
        // 성진: 대각선의 세 갈래 가운데 귀퉁이를 잇는 것만 그린다. 꺾은 대각선은 한 문서에서만 보았다.
        if own.slash.shape != 0 {
            diagonal(point(area.right, area.top), point(area.left, area.bottom));
        }
        if own.back_slash.shape != 0 {
            diagonal(point(area.left, area.top), point(area.right, area.bottom));
        }
        let middle = point((area.left + area.right) / 2.0, (area.top + area.bottom) / 2.0);
        // 규칙 "중심선": "세로"는 칸을 위아래로 가르는 가로선이다.
        if matches!(own.center_line, CenterLine::Vertical | CenterLine::Cross) {
            diagonal(point(area.left, middle.y), point(area.right, middle.y));
        }
        if matches!(own.center_line, CenterLine::Horizontal | CenterLine::Cross) {
            diagonal(point(middle.x, area.top), point(middle.x, area.bottom));
        }
    }
    out
}

/// 한 변의 줄마다 시작하고 끝나는 자리. `side`는 왼쪽이나 위면 0, 오른쪽이나 아래면 1이고, `met`과 `at`은 양 끝에서 만나는 두 변과 그 자리다.
///
/// 규칙 "모서리": 굵은 쪽의 절반만큼 더 나가 모서리를 채운다. `long`이 아니면 만나는 선의 가운데까지만이다. 두 변이 모두 이중선이면 바깥 줄은 바깥 줄과, 안쪽 줄은 안쪽 줄과 만난다.
fn edge(
    border: &Option<Border>,
    side: usize,
    met: [&Option<Border>; 2],
    at: [f64; 2],
    long: bool,
) -> Vec<((f64, f64), [f64; 2])> {
    let stripes_of = |own: &Option<Border>| own.map_or(vec![], |own| stripes(own.kind, dots(&own)));
    let own = stripes_of(border);
    let count = own.len();
    // 바깥에서 몇 번째 줄인지는 두 변의 방향에 따라 거꾸로 센다.
    let mirrored = |index: usize, side: usize| if side == 0 { index } else { count - 1 - index };
    let reach = |end: usize, width: f64| match end {
        0 => -(width / 2.0).floor() * DOT,
        _ => (width / 2.0).ceil() * DOT,
    };
    let whole = |own: &Option<Border>| own.as_ref().map_or(0.0, dots);
    let ends = |index: usize, width: f64| {
        [0, 1].map(|end| {
            let other = stripes_of(met[end]);
            if count > 1 && other.len() == count {
                let (aside, thick) = other[mirrored(mirrored(index, side), end)];
                return at[end] + aside * DOT + reach(end, width.max(thick));
            }
            let more = if long {
                reach(end, whole(border).max(whole(met[end])))
            } else {
                0.0
            };
            at[end] + more
        })
    };
    own.iter()
        .enumerate()
        .map(|(index, own)| (*own, ends(index, own.1)))
        .collect()
}

/// 투명도 번호(0은 정하지 않은 것)를 불투명한 정도로
pub(crate) fn opacity(alpha: u8) -> f64 {
    1.0 - f64::from(alpha) / 255.0
}

/// `outline`으로 두른 면을 채우는 것들. `area`는 그 면을 두르는 네모다. 바탕색, 번지는 색, 무늬, 그림의 차례다.
pub(crate) fn fills(outline: &[Segment], area: Rect, own: &style::Fill) -> Vec<Mark> {
    let face = |fill: Fill| {
        Mark::Item(Item::Path(Path {
            segments: outline.to_vec(),
            fill: Some(fill),
            ..Path::default()
        }))
    };
    let mut out = vec![];
    let edges = Edges::from(area);
    if let Some(own) = own.gradient.as_ref().and_then(|own| gradient(edges, own)) {
        out.push(face(own));
    } else if let Some(solid) = &own.solid {
        let opacity = opacity(solid.alpha);
        if let Some(color) = solid.color {
            out.push(face(Fill::Solid(Paint { color, opacity })));
        }
        if let Some(hatch) = &solid.hatch {
            out.push(Mark::Item(Item::Group(Group {
                transform: Transform::IDENTITY,
                clip: Some((outline.to_vec(), FillRule::NonZero)),
                items: hatching(edges, hatch, opacity),
            })));
        }
    }
    if let Some(image) = &own.image {
        out.push(Mark::Backdrop(BackdropMark {
            image: image.image,
            opacity: opacity(image.alpha),
            mode: image.mode,
            outline: outline.to_vec(),
            area,
        }));
    }
    out
}

/// 성진: 무늬의 간격과 굵기는 어림한 값이다. 한글의 PDF에서 재면 바꾼다.
const HATCH_GAP: f64 = 450.0;

/// 네모를 덮는 무늬의 선들. 명세의 번호는 가로, 세로, 내리는 빗금, 오르는 빗금, 격자, 엇갈린 빗금의 차례다.
fn hatching(area: Edges, own: &Hatch, opacity: f64) -> Vec<Item> {
    /// 무늬의 간격이 좁은 큰 면에서 선이 셀 수 없이 많아지지 않게
    const MOST: usize = 2000;
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    let stroke = Stroke {
        paint: Paint {
            color: own.color,
            opacity,
        },
        width: DOT,
        cap: Cap::Butt,
        join: Default::default(),
        dash: vec![],
    };
    let mut out = vec![];
    let mut each = |span: f64, ends: &dyn Fn(f64) -> (Point, Point)| {
        let count = ((span / HATCH_GAP).ceil().max(0.0) as usize).min(MOST);
        out.extend((0..=count).map(|index| {
            let (from, to) = ends(index as f64 * HATCH_GAP);
            Item::Path(Path {
                segments: vec![Segment::Move(from), Segment::Line(to)],
                stroke: Some(stroke.clone()),
                ..Path::default()
            })
        }));
    };
    let point = |x, y| Point { x, y };
    if matches!(own.pattern, 1 | 5) {
        each(height, &|at| {
            (point(area.left, area.top + at), point(area.right, area.top + at))
        });
    }
    if matches!(own.pattern, 2 | 5) {
        each(width, &|at| {
            (point(area.left + at, area.top), point(area.left + at, area.bottom))
        });
    }
    let slant = width + height;
    if matches!(own.pattern, 3 | 6) {
        each(slant, &|at| {
            (
                point(area.left + at - height, area.top),
                point(area.left + at, area.bottom),
            )
        });
    }
    if matches!(own.pattern, 4 | 6) {
        each(slant, &|at| {
            (
                point(area.left + at, area.top),
                point(area.left + at - height, area.bottom),
            )
        });
    }
    out
}

fn mixed(one: Color, other: Color) -> Color {
    let half = |one: u8, other: u8| one.midpoint(other);
    Color {
        red: half(one.red, other.red),
        green: half(one.green, other.green),
        blue: half(one.blue, other.blue),
    }
}

/// 규칙 "번지는 색": 선형은 각도 0이 위에서 아래, 90이 왼쪽에서 오른쪽이다. 원형과 사각형은 가운데가 첫 색이고 바깥이 끝 색이다.
fn gradient(area: Edges, own: &style::Gradient) -> Option<Fill> {
    let last = own.stops.len().checked_sub(1)?;
    let opacity = opacity(own.alpha);
    // 성진: 색이 셋 이상일 때 적힌 자리(`stops`의 둘째 값)를 쓰지 않고 고르게 나눈다. 자리의 단위를 확인할 문서가 필요하다.
    let even = own.stops.iter().enumerate();
    let even = even.map(|(index, (color, _))| (index as f64 / last.max(1) as f64, *color));
    let mut stops: Vec<(f64, Paint)> = even.map(|(at, color)| (at, Paint { color, opacity })).collect();
    // 규칙 "번짐의 중심": 두 색의 한가운데 색이 이 자리(%)에 온다. 양쪽은 저마다 고르게 번진다.
    if let ([(from, _), (to, _)], 1..=99) = (&own.stops[..], own.step_center) {
        let color = mixed(*from, *to);
        let at = f64::from(own.step_center) / 100.0;
        stops.insert(1, (at, Paint { color, opacity }));
    }
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    let center = Point {
        x: area.left + width * f64::from(own.center_x) / 100.0,
        y: area.top + height * f64::from(own.center_y) / 100.0,
    };
    // 가운데에서 가장 먼 변까지
    let far_x = (center.x - area.left).max(area.right - center.x);
    let far_y = (center.y - area.top).max(area.bottom - center.y);
    let shape = match own.kind {
        GradientKind::Linear => {
            let angle = f64::from(own.angle).to_radians();
            let (x, y) = (angle.sin(), angle.cos());
            let middle = Point {
                x: (area.left + area.right) / 2.0,
                y: (area.top + area.bottom) / 2.0,
            };
            // 네 귀퉁이가 모두 색의 처음과 끝 사이에 든다.
            let half = (width * x.abs() + height * y.abs()) / 2.0;
            let at = |side: f64| Point {
                x: middle.x + x * half * side,
                y: middle.y + y * half * side,
            };
            GradientShape::Linear {
                from: at(-1.0),
                to: at(1.0),
            }
        }
        GradientKind::Radial => GradientShape::Radial {
            center,
            radius: far_x.hypot(far_y),
        },
        GradientKind::Conical => GradientShape::Conical {
            center,
            angle: f64::from(own.angle),
        },
        GradientKind::Square => GradientShape::Square {
            center,
            half_width: far_x,
            half_height: far_y,
        },
    };
    Some(Fill::Gradient(Gradient { shape, stops }))
}

/// 표 하나의 배경과 선. 모든 칸의 배경을 먼저 칠하고, 칸의 차례대로 선을 겹쳐 긋는다. 이웃한 칸이 같은 경계에 다른 선을 정했으면 나중 칸의 것이 위에 온다.
pub(crate) fn table(object: &PageObject, table: &Table, styles: &Styles, out: &mut Vec<Mark>) {
    let own = object.cells.iter().filter_map(|(index, area)| {
        let id = table.cells.get(*index)?.border_fill?;
        Some((*area, styles.border_fills.get(id.0)?))
    });
    let own: Vec<(Frame, &BorderFill)> = own.collect();
    for (area, own) in &own {
        out.extend(fills(&corners((*area).into()), (*area).into(), &own.fill));
    }
    for (area, own) in &own {
        out.extend(borders((*area).into(), own, false).into_iter().map(Mark::Item));
    }
}
