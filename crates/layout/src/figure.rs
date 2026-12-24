//! 도형과 그림을 쪽에 그릴 것으로 바꾼다. 도형의 좌표는 `Shape::placing`이 개체 네모 안의 좌표로 옮긴다.

use crate::{
    decor::{DOT, dash, fills, opacity, polyline, stripes},
    pages::Frame,
    scene::{EmbeddedMark, Mark, PictureMark},
};
use doocom_geom::{
    drawing::{Cap, Fill, FillRule, Group, Item, Join, Paint, Path, Point, Rect, Segment, Stroke, Transform},
    unit::HwpUnit,
};
use doocom_model::{
    object::{
        self, ArcKind, ArcRange, Arrow, ArrowKind, ArrowSize, Corner, Line, LineAlignment, LineCap, Shadow, ShadowKind,
        Shape, ShapeKind,
    },
    style::LineKind,
};

/// 쪽의 `area`에 놓인 맨 바깥 도형
pub(crate) fn draw(shape: &Shape, area: Frame, out: &mut Vec<Mark>) {
    let place = Transform {
        tx: f64::from(area.left.0),
        ty: f64::from(area.top.0),
        ..Transform::IDENTITY
    };
    let own = shape.matrix_in(area.width, area.height).transform();
    let own = place.after(&own);
    let shift = make_room(shape, &own);
    figure(shape, shift.after(&place), shift.after(&own), out);
}

/// `page`는 개체의 네모를, `place`는 이 도형의 좌표를 쪽의 좌표로 바꾼다.
fn figure(shape: &Shape, page: Transform, place: Transform, out: &mut Vec<Mark>) {
    match &shape.kind {
        ShapeKind::Group(children) => {
            for child in children {
                figure(child, page, page.after(&child.placing.whole().transform()), out);
            }
        }
        ShapeKind::Picture(own) => {
            let corners = corners_or_size(own.corners, shape);
            out.push(Mark::Picture(PictureMark {
                image: own.image,
                opacity: opacity(own.alpha),
                crop: own.crop.map(|crop| (crop, own.source)),
                place: place.after(&unit_to(corners)),
            }));
            stroke(shape, &moved(&polygon(&corners, true), &place), [None; 2], out);
        }
        ShapeKind::Embedded(own) => {
            let [width, height] = [shape.original.width, shape.original.height].map(|own| f64::from(own.0));
            // 차트는 만들 때의 크기가 아니라 놓이는 크기로 짜야 글자의 크기가 맞는다.
            let (across, down) = (place.a.hypot(place.b), place.c.hypot(place.d));
            if width > 0.0 && height > 0.0 && across > 0.0 && down > 0.0 {
                let shrink = Transform {
                    a: 1.0 / across,
                    d: 1.0 / down,
                    ..Transform::IDENTITY
                };
                out.push(Mark::Embedded(EmbeddedMark {
                    resource: own.resource,
                    chart: own.chart,
                    place: place.after(&shrink),
                    width: width * across,
                    height: height * down,
                }));
                let corners = [(0.0, 0.0), (width, 0.0), (width, height), (0.0, height)];
                let corners = corners.map(|(x, y)| Point { x, y });
                stroke(shape, &moved(&polygon(&corners, true), &place), [None; 2], out);
            }
        }
        _ => outlined(shape, place, out),
    }
}

/// 윤곽이 있는 도형
fn outlined(shape: &Shape, place: Transform, out: &mut Vec<Mark>) {
    let Some(own) = outline(&shape.kind) else { return };
    // 규칙 "둥근 모서리": 반지름은 늘인 뒤의 짧은 변에서 셈하고 가로와 세로가 같다. 도형의 좌표에서 둥글리면 늘인 만큼 찌그러진다.
    let segments = match &shape.kind {
        ShapeKind::Rectangle { corners, roundness } => {
            rectangle(corners.map(|own| place.apply(point(own))), *roundness)
        }
        _ => moved(&own, &place),
    };
    let closed = is_closed(&own);
    // 규칙 "닫지 않은 다각형": 첫 점으로 돌아오지 않아도 안은 채운다. 선은 적힌 점까지만 긋는다.
    let has_inside = !matches!(shape.kind, ShapeKind::Line { .. } | ShapeKind::Connector { .. });
    // 채우기가 없으면 선의 그림자다.
    let has_fill = shape.fill != Default::default();
    if let Some(shadow) = &shape.shadow {
        cast(shape, shadow, &segments, has_fill && has_inside, out);
    }
    if has_inside && has_fill {
        let upright = place.b == 0.0 && place.c == 0.0 && place.a > 0.0 && place.d > 0.0;
        let plain = shape.fill.gradient.is_none() && shape.fill.image.is_none();
        if upright || plain && shape.fill.solid.is_none_or(|own| own.hatch.is_none()) {
            out.extend(fills(&segments, bounds(&segments), &shape.fill));
        } else {
            // 돌리거나 뒤집은 도형은 번지는 색과 그림도 함께 돈다.
            let own = fills(&own, bounds(&own), &shape.fill);
            out.extend(own.into_iter().map(|mark| turned(mark, &place)));
        }
    }
    let line = shape.line.as_ref();
    let arrows = if closed {
        [None; 2]
    } else {
        [line.and_then(|own| own.start), line.and_then(|own| own.end)]
    };
    stroke(shape, &segments, arrows, out);
}

/// 도형의 좌표로 그린 것을 쪽으로 옮긴다.
fn turned(mark: Mark, place: &Transform) -> Mark {
    match mark {
        Mark::Item(item) => Mark::Item(Item::Group(Group {
            transform: *place,
            clip: None,
            items: vec![item],
        })),
        // 성진: 그림으로 채운 도형을 돌리면 그림은 돌지 않는다. 그런 문서를 보면 `BackdropMark`에 행렬을 더한다.
        Mark::Backdrop(mut own) => {
            own.outline = moved(&own.outline, place);
            own.area = bounds(&own.outline);
            Mark::Backdrop(own)
        }
        other => other,
    }
}

fn stroke(shape: &Shape, segments: &[Segment], arrows: [Option<Arrow>; 2], out: &mut Vec<Mark>) {
    let Some(line) = &shape.line else { return };
    out.extend(lines(line, segments, arrows).into_iter().map(Mark::Item));
}

/// 윤곽을 따라 긋는 선과 화살표
fn lines(line: &Line, segments: &[Segment], arrows: [Option<Arrow>; 2]) -> Vec<Item> {
    let dots = (f64::from(line.width.0) / DOT).round().max(1.0);
    let paint = Paint {
        color: line.color,
        opacity: opacity(line.alpha),
    };
    let (dash, dash_cap) = dash(line.kind, dots);
    let cap = match line.cap {
        LineCap::Round => Cap::Round,
        LineCap::Flat => dash_cap,
    };
    let width = dots * DOT;
    let mut out = vec![];
    let mut segments = segments.to_vec();
    let heads: Vec<Item> = [true, false]
        .into_iter()
        .zip(arrows)
        .filter_map(|(at_start, arrow)| head(arrow?, &mut segments, at_start, width, paint))
        .collect();
    let bands = bands(line.kind, dots);
    if bands.len() > 1 {
        let points = flattened(&segments);
        let closed = is_closed(&segments);
        out.extend(bands.into_iter().map(|(aside, width)| {
            polyline(
                polygon(&beside(&points, closed, aside * DOT), closed),
                line.color,
                width * DOT,
            )
        }));
        out.extend(heads);
        return out;
    }
    let path = |width: f64| {
        Item::Path(Path {
            segments: segments.clone(),
            stroke: Some(Stroke {
                paint,
                width,
                cap,
                join: Join::Miter,
                dash: dash.clone(),
            }),
            ..Path::default()
        })
    };
    // 윤곽의 한쪽에만 놓이는 선은 두 배로 긋고 다른 쪽을 가린다.
    let one_side = |clip: Vec<Segment>| {
        Item::Group(Group {
            transform: Transform::IDENTITY,
            clip: Some((clip, FillRule::EvenOdd)),
            items: vec![path(width * 2.0)],
        })
    };
    out.push(match line.alignment {
        LineAlignment::Inside => one_side(segments.clone()),
        LineAlignment::Outside => {
            let area = bounds(&segments);
            let far = width * 2.0 + DOT;
            let (left, top) = (area.x - far, area.y - far);
            let (right, bottom) = (area.x + area.width + far, area.y + area.height + far);
            let outer = [(left, top), (right, top), (right, bottom), (left, bottom)].map(|(x, y)| Point { x, y });
            let mut clip = polygon(&outer, true);
            clip.extend(&segments);
            one_side(clip)
        }
        LineAlignment::Center => path(width),
    });
    out.extend(heads);
    out
}

/// 도형을 두르는 선 하나를 이루는 줄들: 윤곽에서 벗어난 거리(바깥이 음수)와 굵기(점)
///
/// 규칙 "이중선으로 두른 도형": 굵은 줄과 틈과 가는 줄이 5:3:2이고, 전체의 한가운데가 윤곽에 온다. 표의 선과 비율이 다르다.
fn bands(kind: LineKind, whole: f64) -> Vec<(f64, f64)> {
    let (thick, thin) = ((whole * 0.5).round().max(1.0), (whole * 0.2).round().max(1.0));
    let (thick_at, thin_at) = ((whole - thick) / 2.0, (whole - thin) / 2.0);
    match kind {
        LineKind::ThickThin => vec![(-thick_at, thick), (thin_at, thin)],
        LineKind::ThinThick => vec![(-thin_at, thin), (thick_at, thick)],
        _ => stripes(kind, whole),
    }
}

/// 곡선을 짧은 직선들로 바꾼 점들. 길이 하나인 윤곽만 받는다.
fn flattened(segments: &[Segment]) -> Vec<Point> {
    const PIECES: i32 = 16;
    let mut out: Vec<Point> = vec![];
    for segment in segments {
        match *segment {
            Segment::Move(at) | Segment::Line(at) => out.push(at),
            Segment::Curve(one, two, to) => {
                let Some(from) = out.last().copied() else { continue };
                out.extend((1..=PIECES).map(|index| {
                    let t = f64::from(index) / f64::from(PIECES);
                    let u = 1.0 - t;
                    let mix = |a: f64, b: f64, c: f64, d: f64| {
                        u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
                    };
                    Point {
                        x: mix(from.x, one.x, two.x, to.x),
                        y: mix(from.y, one.y, two.y, to.y),
                    }
                }));
            }
            Segment::Close => {}
        }
    }
    out.dedup();
    if is_closed(segments) && out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    out
}

/// 꺾은선을 옆으로 `aside`만큼 옮긴 것. 닫힌 것은 안쪽이, 열린 것은 나아가는 쪽의 오른쪽이 양수다.
fn beside(points: &[Point], closed: bool, aside: f64) -> Vec<Point> {
    let count = points.len();
    let area: f64 = (0..count)
        .map(|at| (points[at], points[(at + 1) % count]))
        .map(|(one, next)| one.x * next.y - next.x * one.y)
        .sum();
    let aside = if closed && area < 0.0 { -aside } else { aside };
    let normal = |from: Point, to: Point| {
        let length = side(from, to).max(1e-9);
        (-(to.y - from.y) / length, (to.x - from.x) / length)
    };
    let own = (0..count).map(|at| {
        let before = (at > 0 || closed).then(|| normal(points[(at + count - 1) % count], points[at]));
        let after = (at + 1 < count || closed).then(|| normal(points[at], points[(at + 1) % count]));
        let (one, two) = (
            before.or(after).unwrap_or_default(),
            after.or(before).unwrap_or_default(),
        );
        // 두 변을 나란히 옮긴 선이 만나는 점. 아주 뾰족한 귀퉁이가 멀리 튀지 않게 막는다.
        let reach = aside / (1.0 + one.0 * two.0 + one.1 * two.1).max(0.1);
        Point {
            x: points[at].x + (one.0 + two.0) * reach,
            y: points[at].y + (one.1 + two.1) * reach,
        }
    });
    own.collect()
}

/// 규칙 "화살표의 크기": 가는 선에서는 선의 굵기와 상관없이 작은 것이 0.08인치, 보통이 0.16인치다.
///
/// 성진: 큰 것은 0.24인치로 어림했고, 1.44pt보다 굵은 선에서 머리가 커지는지는 모른다. 그런 문서를 보면 잰다.
fn head_size(own: ArrowSize) -> f64 {
    match own {
        ArrowSize::Small => 576.0,
        ArrowSize::Medium => 1152.0,
        ArrowSize::Large => 1728.0,
    }
}

/// 규칙 "화살표가 달린 선": 선은 끝점에서 이만큼 물러난 곳까지 긋는다. 머리의 크기와 상관없다.
const SHAFT_BACK: f64 = 288.0;

/// 화살표의 머리. 선은 머리의 안쪽까지만 긋도록 줄인다.
fn head(arrow: Arrow, segments: &mut [Segment], at_start: bool, width: f64, paint: Paint) -> Option<Item> {
    let (tip, from) = end_of(segments, at_start)?;
    let length = (tip.x - from.x).hypot(tip.y - from.y);
    if length < 1.0 {
        return None;
    }
    // 선이 나아가는 쪽과 그 옆
    let (x, y) = ((tip.x - from.x) / length, (tip.y - from.y) / length);
    let (long, half) = (head_size(arrow.length), head_size(arrow.width) / 2.0);
    let at = |back: f64, aside: f64| Point {
        x: tip.x - x * back - y * aside,
        y: tip.y - y * back + x * aside,
    };
    let (outline, inner) = match arrow.kind {
        ArrowKind::Arrow => {
            let points = [at(0.0, 0.0), at(long, half), at(long, -half)];
            (polygon(&points, true), SHAFT_BACK)
        }
        ArrowKind::Spear => {
            // 성진: 홈의 깊이는 어림이다. 이 머리가 그려진 문서를 보지 못했다.
            let points = [at(0.0, 0.0), at(long, half), at(long * 0.7, 0.0), at(long, -half)];
            (polygon(&points, true), SHAFT_BACK)
        }
        ArrowKind::ConcaveArrow => {
            let points = [at(0.0, 0.0), at(long, half), at(long * 2.0 / 3.0, 0.0), at(long, -half)];
            (polygon(&points, true), SHAFT_BACK)
        }
        // 나머지는 끝점이 가운데다.
        ArrowKind::Diamond => {
            let points = [at(-half, 0.0), at(0.0, half), at(half, 0.0), at(0.0, -half)];
            (polygon(&points, true), half)
        }
        ArrowKind::Square => {
            let points = [at(-half, half), at(half, half), at(half, -half), at(-half, -half)];
            (polygon(&points, true), half)
        }
        ArrowKind::Circle => {
            let axes = [at(-half, 0.0), at(0.0, half)];
            (ellipse(tip, axes, 0.0, std::f64::consts::TAU), half)
        }
    };
    let hollow = !arrow.filled && matches!(arrow.kind, ArrowKind::Diamond | ArrowKind::Square | ArrowKind::Circle);
    if length > inner {
        shorten(segments, at_start, at(inner, 0.0));
    }
    Some(Item::Path(Path {
        segments: outline,
        fill: (!hollow).then_some(Fill::Solid(paint)),
        stroke: hollow.then(|| Stroke {
            paint,
            width,
            cap: Cap::Butt,
            join: Join::Miter,
            dash: vec![],
        }),
        ..Path::default()
    }))
}

/// 길의 한쪽 끝과, 거기로 들어오는 방향을 알려 주는 점
fn end_of(segments: &[Segment], at_start: bool) -> Option<(Point, Point)> {
    let end = |segment: &Segment| match *segment {
        Segment::Move(at) | Segment::Line(at) | Segment::Curve(_, _, at) => Some(at),
        Segment::Close => None,
    };
    if at_start {
        let next = match *segments.get(1)? {
            Segment::Curve(near, ..) => near,
            ref other => end(other)?,
        };
        return Some((end(segments.first()?)?, next));
    }
    let last = segments.last()?;
    let before = match *last {
        Segment::Curve(_, near, _) => near,
        _ => end(segments.get(segments.len().checked_sub(2)?)?)?,
    };
    Some((end(last)?, before))
}

fn shorten(segments: &mut [Segment], at_start: bool, to: Point) {
    let own = if at_start {
        segments.first_mut()
    } else {
        segments.last_mut()
    };
    if let Some(Segment::Move(at) | Segment::Line(at) | Segment::Curve(_, _, at)) = own {
        *at = to;
    }
}

/// 그림자의 기본 거리(6pt). 적힌 거리가 0이어도 이만큼 떨어진다.
const SHADOW_AWAY: f64 = 600.0;

/// 네모 `area`를 차지하는 도형을 그림자의 자리로 옮기는 행렬
///
/// 규칙 "도형의 그림자": 옮긴 것은 가로세로 6pt, 기울인 것은 높이가 반이고 높이의 0.567배만큼 기울며, 줄이고 늘인 것은 0.75배와 1.25배다.
fn shadow_place(shadow: &Shadow, area: Rect) -> Transform {
    const SLANT: f64 = 0.567;
    let (x, y) = (f64::from(shadow.x.0), f64::from(shadow.y.0));
    let toward = |corner: Corner| match corner {
        Corner::LeftTop => (-1.0, -1.0),
        Corner::RightTop => (1.0, -1.0),
        Corner::LeftBottom => (-1.0, 1.0),
        Corner::RightBottom => (1.0, 1.0),
    };
    let (right, bottom) = (area.x + area.width, area.y + area.height);
    // (`at`)을 붙박아 두고 늘인 뒤 옮긴다.
    let scaled = |scale: f64, at: (f64, f64)| Transform {
        a: scale,
        d: scale,
        tx: at.0 * (1.0 - scale) - SHADOW_AWAY + x,
        ty: at.1 * (1.0 - scale) - SHADOW_AWAY + y,
        ..Transform::IDENTITY
    };
    match shadow.kind {
        // 성진: 적힌 거리는 기본 거리에 더해지는 것으로 보았다. 원근감을 준 그림자는 옮긴 것으로 어림한다. 0이 아닌 거리와 원근감은 표본이 없거나 하나뿐이다.
        ShadowKind::Parallel(corner) | ShadowKind::Perspective(corner) => {
            let (across, down) = toward(corner);
            Transform {
                tx: across * SHADOW_AWAY + x,
                ty: down * SHADOW_AWAY + y,
                ..Transform::IDENTITY
            }
        }
        ShadowKind::Shear(corner) => {
            // 도형의 아래 변이 그대로 그림자의 한 변이고, 위 변이 기울어 간다.
            let (across, down) = toward(corner);
            Transform {
                a: 1.0,
                b: 0.0,
                c: -across * SLANT,
                d: -down * 0.5,
                tx: across * SLANT * bottom + x,
                ty: bottom * (1.0 + down * 0.5) + y,
            }
        }
        ShadowKind::Smaller => scaled(0.75, (area.x, area.y)),
        ShadowKind::Larger => scaled(1.25, (right, bottom)),
    }
}

/// 규칙 "그림자까지의 네모": 개체의 자리는 도형과 그림자를 함께 두르는 네모의 왼쪽 위다. 그림자가 왼쪽이나 위로 나오면 도형이 그만큼 밀린다.
///
/// 성진: 글상자의 글은 밀지 않는다. 그런 그림자가 있는 글상자를 보면 `TextRoom`에도 더한다.
fn make_room(shape: &Shape, place: &Transform) -> Transform {
    let area = shape
        .shadow
        .as_ref()
        .zip(outline(&shape.kind))
        .map(|(shadow, own)| (shadow, bounds(&moved(&own, place))));
    let Some((shadow, area)) = area else {
        return Transform::IDENTITY;
    };
    let matrix = shadow_place(shadow, area);
    let corners = polygon(&around(area), true);
    let cast = bounds(&moved(&corners, &matrix));
    Transform {
        tx: (area.x - cast.x).max(0.0),
        ty: (area.y - cast.y).max(0.0),
        ..Transform::IDENTITY
    }
}

fn around(area: Rect) -> [Point; 4] {
    let (right, bottom) = (area.x + area.width, area.y + area.height);
    [(area.x, area.y), (right, area.y), (right, bottom), (area.x, bottom)].map(|(x, y)| Point { x, y })
}

fn cast(shape: &Shape, shadow: &Shadow, segments: &[Segment], filled: bool, out: &mut Vec<Mark>) {
    let segments = moved(segments, &shadow_place(shadow, bounds(segments)));
    let paint = Paint {
        color: shadow.color,
        opacity: opacity(shadow.alpha),
    };
    if filled {
        out.push(Mark::Item(Item::Path(Path {
            segments,
            fill: Some(Fill::Solid(paint)),
            ..Path::default()
        })));
    } else if let Some(line) = &shape.line {
        let line = Line {
            color: shadow.color,
            alpha: shadow.alpha,
            ..*line
        };
        out.extend(lines(&line, &segments, [None; 2]).into_iter().map(Mark::Item));
    }
}

/// 도형의 좌표로 적은 윤곽
fn outline(kind: &ShapeKind) -> Option<Vec<Segment>> {
    match kind {
        ShapeKind::Line { start, end, .. } => Some(polygon(&[point(*start), point(*end)], false)),
        ShapeKind::Rectangle { corners, roundness } => Some(rectangle(corners.map(point), *roundness)),
        ShapeKind::Ellipse { center, axes, arc } => {
            let (center, axes) = (point(*center), axes.map(point));
            match arc {
                None => Some(ellipse(center, axes, 0.0, std::f64::consts::TAU)),
                Some(range) => partial(center, axes, range),
            }
        }
        ShapeKind::Arc { kind, center, axes } => {
            let (center, axes) = (point(*center), axes.map(point));
            Some(ended(
                ellipse(center, axes, 0.0, std::f64::consts::FRAC_PI_2),
                center,
                *kind,
            ))
        }
        ShapeKind::Polygon(points) => {
            let points: Vec<Point> = points.iter().map(|own| point(*own)).collect();
            Some(polygon(&points, points.first() == points.last()))
        }
        ShapeKind::Curve { start, segments } => Some(curve(point(*start), segments)),
        ShapeKind::Connector {
            start,
            end,
            points,
            route,
            ..
        } => {
            // 곧은 연결선의 점은 도형이 옮겨 가기 전의 것일 수 있다.
            let middle: &[_] = match route {
                object::Route::Straight => &[],
                _ => points.get(1..points.len().saturating_sub(1)).unwrap_or_default(),
            };
            let middle = middle.iter().map(|own| point(own.at));
            let points: Vec<Point> = [point(start.at)]
                .into_iter()
                .chain(middle)
                .chain([point(end.at)])
                .collect();
            match (route, &points[..]) {
                (object::Route::Curved, [from, one, two, to]) => {
                    Some(vec![Segment::Move(*from), Segment::Curve(*one, *two, *to)])
                }
                _ => Some(polygon(&points, false)),
            }
        }
        _ => None,
    }
}

fn is_closed(outline: &[Segment]) -> bool {
    outline.last() == Some(&Segment::Close)
}

fn polygon(points: &[Point], closed: bool) -> Vec<Segment> {
    let mut points = points.iter();
    let mut out: Vec<Segment> = points.next().map(|first| Segment::Move(*first)).into_iter().collect();
    out.extend(points.map(|own| Segment::Line(*own)));
    if closed {
        out.push(Segment::Close);
    }
    out
}

/// 4분의 1 타원을 3차 곡선 하나로 그릴 때, 끝점에서 조절점까지의 거리(반지름에 대한 비율)
const KAPPA: f64 = 0.552_284_749_830_793_4;

/// 규칙 "둥근 모서리": 반지름은 짧은 변의 `roundness`%다. 50이면 반원이다.
fn rectangle(corners: [Point; 4], roundness: u8) -> Vec<Segment> {
    let short = side(corners[0], corners[1]).min(side(corners[1], corners[2]));
    rounded(corners, short * f64::from(roundness.min(50)) / 100.0)
}

fn side(from: Point, to: Point) -> f64 {
    (to.x - from.x).hypot(to.y - from.y)
}

/// 모서리마다 반지름이 `radius`인 네모
pub(crate) fn rounded(corners: [Point; 4], radius: f64) -> Vec<Segment> {
    if radius <= 0.0 {
        return polygon(&corners, true);
    }
    let toward = |from: Point, to: Point, distance: f64| {
        let part = distance / side(from, to).max(1.0);
        Point {
            x: from.x + (to.x - from.x) * part,
            y: from.y + (to.y - from.y) * part,
        }
    };
    let mut out = vec![Segment::Move(toward(corners[0], corners[1], radius))];
    for index in 1..=4 {
        let (before, corner, after) = (corners[index - 1], corners[index % 4], corners[(index + 1) % 4]);
        out.push(Segment::Line(toward(corner, before, radius)));
        let near = radius * (1.0 - KAPPA);
        out.push(Segment::Curve(
            toward(corner, before, near),
            toward(corner, after, near),
            toward(corner, after, radius),
        ));
    }
    out.push(Segment::Close);
    out
}

/// 중심과 두 축의 끝으로 정한 타원의 `from`에서 `to`(라디안)까지. 첫 축에서 둘째 축 쪽으로 돈다. 온 바퀴면 닫는다.
fn ellipse(center: Point, axes: [Point; 2], from: f64, to: f64) -> Vec<Segment> {
    let [one, two] = axes.map(|end| (end.x - center.x, end.y - center.y));
    let at = |cos: f64, sin: f64| Point {
        x: center.x + one.0 * cos + two.0 * sin,
        y: center.y + one.1 * cos + two.1 * sin,
    };
    let count = ((to - from).abs() / std::f64::consts::FRAC_PI_2).ceil().max(1.0);
    let step = (to - from) / count;
    let reach = 4.0 / 3.0 * (step / 4.0).tan();
    let mut out = vec![Segment::Move(at(from.cos(), from.sin()))];
    for index in 0..count as usize {
        let (start, end) = (from + step * index as f64, from + step * (index + 1) as f64);
        out.push(Segment::Curve(
            at(start.cos() - reach * start.sin(), start.sin() + reach * start.cos()),
            at(end.cos() + reach * end.sin(), end.sin() - reach * end.cos()),
            at(end.cos(), end.sin()),
        ));
    }
    if (to - from).abs() >= std::f64::consts::TAU {
        out.push(Segment::Close);
    }
    out
}

/// 타원에서 두 점 사이만 남긴 호
fn partial(center: Point, axes: [Point; 2], range: &ArcRange) -> Option<Vec<Segment>> {
    let [one, two] = axes.map(|end| (end.x - center.x, end.y - center.y));
    let area = one.0 * two.1 - one.1 * two.0;
    if area == 0.0 {
        return None;
    }
    let angle = |at: object::Point| {
        let at = point(at);
        let (x, y) = (at.x - center.x, at.y - center.y);
        let (cos, sin) = ((x * two.1 - y * two.0) / area, (one.0 * y - one.1 * x) / area);
        sin.atan2(cos)
    };
    let (from, mut to) = (angle(range.start), angle(range.end));
    if to <= from {
        to += std::f64::consts::TAU;
    }
    Some(ended(ellipse(center, axes, from, to), center, range.kind))
}

/// 호의 두 끝을 잇는다.
fn ended(mut arc: Vec<Segment>, center: Point, kind: ArcKind) -> Vec<Segment> {
    match kind {
        ArcKind::Open => {}
        ArcKind::Pie => arc.extend([Segment::Line(center), Segment::Close]),
        ArcKind::Chord => arc.push(Segment::Close),
    }
    arc
}

/// 규칙 "곡선": 이어진 굽은 조각은 점들을 모두 지나는 자연 3차 스플라인이다. 점마다의 접선은 양 끝의 굽은 정도가 0이라는 조건으로 정해진다.
///
/// 성진: 닫힌 곡선과, 곧은 조각을 만나는 자리도 열린 끝처럼 셈한다. 점이 셋을 넘는 문서가 없어 재지 못했다.
fn curve(start: Point, segments: &[object::Segment]) -> Vec<Segment> {
    let ends = segments.iter().map(|own| point(own.to));
    let points: Vec<Point> = [start].into_iter().chain(ends).collect();
    let mut out = vec![Segment::Move(start)];
    let mut at = 0;
    while at < segments.len() {
        let count = segments[at..].iter().take_while(|own| own.curved).count();
        if count == 0 {
            out.push(Segment::Line(points[at + 1]));
            at += 1;
            continue;
        }
        let run = &points[at..=at + count];
        let tangents = tangents(run);
        out.extend((0..count).map(|index| {
            let along = |at: usize, side: f64| Point {
                x: run[at].x + side * tangents[at].x / 3.0,
                y: run[at].y + side * tangents[at].y / 3.0,
            };
            Segment::Curve(along(index, 1.0), along(index + 1, -1.0), run[index + 1])
        }));
        at += count;
    }
    if points.len() > 2 && points.first() == points.last() {
        out.push(Segment::Close);
    }
    out
}

/// 점들을 지나는 자연 3차 스플라인의 접선. `2T₀ + T₁ = 3(P₁ − P₀)`, `Tᵢ₋₁ + 4Tᵢ + Tᵢ₊₁ = 3(Pᵢ₊₁ − Pᵢ₋₁)`, `Tₙ₋₁ + 2Tₙ = 3(Pₙ − Pₙ₋₁)`을 앞에서부터 지우며 푼다. 점은 둘 이상이다.
fn tangents(points: &[Point]) -> Vec<Point> {
    let last = points.len() - 1;
    let mut kept: Vec<(f64, Point)> = Vec::with_capacity(points.len());
    for index in 0..=last {
        let (before, after) = (points[index.saturating_sub(1)], points[(index + 1).min(last)]);
        let own = if index == 0 || index == last { 2.0 } else { 4.0 };
        let (share, known) = kept.last().copied().unwrap_or_default();
        let divisor = own - share;
        let solve = |after: f64, before: f64, known: f64| (3.0 * (after - before) - known) / divisor;
        let known = Point {
            x: solve(after.x, before.x, known.x),
            y: solve(after.y, before.y, known.y),
        };
        kept.push((1.0 / divisor, known));
    }
    let mut out = vec![Point::default(); points.len()];
    let mut next = Point::default();
    for (index, (share, known)) in kept.into_iter().enumerate().rev() {
        let share = if index == last { 0.0 } else { share };
        next = Point {
            x: known.x - share * next.x,
            y: known.y - share * next.y,
        };
        out[index] = next;
    }
    out
}

fn point(own: object::Point) -> Point {
    Point {
        x: f64::from(own.x.0),
        y: f64::from(own.y.0),
    }
}

/// 그림이 놓이는 네모. 적혀 있지 않으면 만들 때의 크기다.
fn corners_or_size(corners: [object::Point; 4], shape: &Shape) -> [Point; 4] {
    if corners != [object::Point::default(); 4] {
        return corners.map(point);
    }
    let (zero, size) = (HwpUnit::ZERO, shape.original);
    [
        (zero, zero),
        (size.width, zero),
        (size.width, size.height),
        (zero, size.height),
    ]
    .map(|(x, y)| point(object::Point { x, y }))
}

/// 너비와 높이가 1인 네모를 이 네모로 옮긴다.
fn unit_to(corners: [Point; 4]) -> Transform {
    let [origin, right, _, down] = corners;
    Transform {
        a: right.x - origin.x,
        b: right.y - origin.y,
        c: down.x - origin.x,
        d: down.y - origin.y,
        tx: origin.x,
        ty: origin.y,
    }
}

fn moved(segments: &[Segment], by: &Transform) -> Vec<Segment> {
    let own = segments.iter().map(|segment| match *segment {
        Segment::Move(at) => Segment::Move(by.apply(at)),
        Segment::Line(at) => Segment::Line(by.apply(at)),
        Segment::Curve(one, two, at) => Segment::Curve(by.apply(one), by.apply(two), by.apply(at)),
        Segment::Close => Segment::Close,
    });
    own.collect()
}

/// 길을 두르는 네모. 곡선은 조절점까지 넣는다.
fn bounds(segments: &[Segment]) -> Rect {
    let points = segments.iter().flat_map(|segment| match *segment {
        Segment::Move(at) | Segment::Line(at) => vec![at],
        Segment::Curve(one, two, at) => vec![one, two, at],
        Segment::Close => vec![],
    });
    let mut edges: Option<[f64; 4]> = None;
    for Point { x, y } in points {
        let [left, top, right, bottom] = edges.unwrap_or([x, y, x, y]);
        edges = Some([left.min(x), top.min(y), right.max(x), bottom.max(y)]);
    }
    let [left, top, right, bottom] = edges.unwrap_or_default();
    Rect {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    }
}
