//! 도형마다의 좌표: 선, 연결선, 네모, 타원, 호, 다각형, 곡선

use crate::{
    codes::{Bits, Codes, set},
    patch,
    record::{
        SHAPE_ARC, SHAPE_CURVE, SHAPE_ELLIPSE, SHAPE_LINE, SHAPE_POLYGON, SHAPE_RECTANGLE, i32_at, u16_at, u32_at,
    },
};
use doocom_geom::unit::HwpUnit;
use doocom_model::object::{ArcKind, ArcRange, ControlPoint, Joint, Line, Link, Point, Route, Segment, ShapeKind};

const ARC_KINDS: Codes<ArcKind> = Codes(&[(0, ArcKind::Open), (1, ArcKind::Pie), (2, ArcKind::Chord)]);
// 타원의 속성(명세 표 97)
const IS_ARC: Bits = Bits::one(1);
const ARC_KIND: Bits = Bits(2, 8);
const ROUTES: Codes<Route> = Codes(&[(0, Route::Straight), (1, Route::Bent), (2, Route::Curved)]);
// 연결선. 두 끝 뒤에 종류, 이어진 개체와 그 자리 둘(16바이트), 점의 수, 점마다 좌표와 종류(2바이트)가 있다. 명세에는 없다.
const ROUTE_AT: usize = 16;
const START_LINK_AT: usize = 20;
const END_LINK_AT: usize = 28;
const POINTS_AT: usize = 40;
const LINE_LENGTH: usize = 20;
const ELLIPSE_LENGTH: usize = 60;
/// 다각형과 곡선, 연결선의 끝에 있는 뜻 모르는 바이트. 대개 0이다.
const TAIL: usize = 4;

/// 개체 요소의 이름과 그 아래의 레코드. 그림과 OLE와 묶음은 여기에 없다.
pub fn tag(name: &[u8; 4]) -> Option<u16> {
    Some(match name {
        b"$lin" | b"$col" => SHAPE_LINE,
        b"$rec" => SHAPE_RECTANGLE,
        b"$ell" => SHAPE_ELLIPSE,
        b"$arc" => SHAPE_ARC,
        b"$pol" => SHAPE_POLYGON,
        b"$cur" => SHAPE_CURVE,
        _ => return None,
    })
}

/// 이름이 `tag`에 있는 도형
pub fn name(kind: &ShapeKind) -> Option<&'static [u8; 4]> {
    Some(match kind {
        ShapeKind::Line { .. } => b"$lin",
        ShapeKind::Connector { .. } => b"$col",
        ShapeKind::Rectangle { .. } => b"$rec",
        ShapeKind::Ellipse { .. } => b"$ell",
        ShapeKind::Arc { .. } => b"$arc",
        ShapeKind::Polygon(_) => b"$pol",
        ShapeKind::Curve { .. } => b"$cur",
        _ => return None,
    })
}

pub fn read(name: &[u8; 4], data: &[u8]) -> Option<ShapeKind> {
    match name {
        b"$lin" => straight(data),
        b"$col" => connector(data),
        b"$rec" => rectangle(data),
        b"$ell" => ellipse(data),
        b"$arc" => arc(data),
        b"$pol" => polygon(data),
        b"$cur" => curve(data),
        _ => None,
    }
}

/// 도형과 그 선. 연결선이 화살표의 수를 종류에 함께 적는다.
pub type Drawn<'a> = (&'a ShapeKind, Option<Line>);

/// 도형의 레코드
pub fn write(old: Option<(&[u8], Drawn)>, new: Drawn, lost: &mut Vec<String>) -> Vec<u8> {
    let Some(name) = name(new.0) else { return vec![] };
    let arrows = |line: Option<Line>| {
        line.map_or(0, |line| {
            u32::from(line.start.is_some()) + u32::from(line.end.is_some())
        })
    };
    let value = |(kind, line): Drawn| match kind {
        ShapeKind::Connector { .. } => (kind.clone(), arrows(line)),
        _ => (kind.clone(), 0),
    };
    let bytes = |(kind, arrows): &(ShapeKind, u32)| record(kind, *arrows);
    let Some((raw, was)) = old else {
        return bytes(&value(new));
    };
    let (was, new) = (value(was), value(new));
    let mut after = bytes(&new);
    // 점의 수가 달라지면 앞에서부터 새로 적고 끝의 모르는 바이트만 옮긴다.
    let before = bytes(&was);
    if before.len() != after.len() && raw.len() == before.len() && raw.len() >= TAIL {
        let end = after.len() - TAIL;
        after[end..].copy_from_slice(&raw[raw.len() - TAIL..]);
        if raw[..raw.len() - TAIL] != before[..raw.len() - TAIL] {
            lost.push(patch::UNKNOWN.into());
        }
        return after;
    }
    let read = |data: &[u8]| {
        let kind = read(name, data)?;
        let is_connector = matches!(kind, ShapeKind::Connector { .. });
        Some((kind, if is_connector { u32_at(data, ROUTE_AT)? % 3 } else { 0 }))
    };
    patch::settled(Some((raw, &was)), &new, bytes, read, lost)
}

fn record(kind: &ShapeKind, arrows: u32) -> Vec<u8> {
    let mut out = vec![];
    match kind {
        ShapeKind::Line { start, end, reversed } => {
            put_points(&mut out, &[*start, *end]);
            out.push((*reversed).into());
            out.resize(LINE_LENGTH, 0);
        }
        ShapeKind::Rectangle { corners, roundness } => {
            out.push(*roundness);
            put_points(&mut out, corners);
        }
        ShapeKind::Ellipse { center, axes, arc } => {
            let kind = arc.map_or(0, |arc| ARC_KIND.put(ARC_KINDS.code(arc.kind)));
            out.extend((IS_ARC.put(arc.is_some()) | kind).to_le_bytes());
            put_points(&mut out, &[*center, axes[0], axes[1]]);
            if let Some(arc) = arc {
                // 둘째 시작과 끝은 뜻이 드러나지 않아 HWPX처럼 첫째와 같게 적는다.
                put_points(&mut out, &[arc.start, arc.end, arc.start, arc.end]);
            }
            out.resize(ELLIPSE_LENGTH, 0);
        }
        ShapeKind::Arc { kind, center, axes } => {
            out.push(ARC_KINDS.code(*kind) as u8);
            put_points(&mut out, &[*center, axes[0], axes[1]]);
        }
        ShapeKind::Polygon(points) => {
            out.extend((points.len() as u32).to_le_bytes());
            put_points(&mut out, points);
            out.extend([0; TAIL]);
        }
        ShapeKind::Curve { start, segments } => {
            out.extend((segments.len() as u32 + 1).to_le_bytes());
            put_points(&mut out, &[*start]);
            segments.iter().for_each(|own| put_points(&mut out, &[own.to]));
            out.extend(segments.iter().map(|own| u8::from(own.curved)));
            out.extend([0; TAIL]);
        }
        ShapeKind::Connector {
            start,
            end,
            route,
            points,
        } => {
            put_points(&mut out, &[start.at, end.at]);
            // 셋씩 화살표가 없는 것, 하나인 것, 둘인 것이다. 화살표는 선 정보에도 있다.
            out.extend((ROUTES.code(*route) * 3 + arrows).to_le_bytes());
            for (at, joint) in [(START_LINK_AT, start), (END_LINK_AT, end)] {
                let link = joint.to.unwrap_or_default();
                set(&mut out, at, &link.shape.to_le_bytes());
                set(&mut out, at + 4, &link.site.to_le_bytes());
            }
            out.extend((points.len() as u32).to_le_bytes());
            for own in points {
                put_points(&mut out, &[own.at]);
                out.extend(own.kind.to_le_bytes());
            }
            out.extend([0; TAIL]);
        }
        _ => {}
    }
    out
}

fn straight(data: &[u8]) -> Option<ShapeKind> {
    Some(ShapeKind::Line {
        start: point(data, 0)?,
        end: point(data, 8)?,
        reversed: u16_at(data, 16).unwrap_or(0) & 1 != 0,
    })
}

fn connector(data: &[u8]) -> Option<ShapeKind> {
    let joint = |point_at: usize, link_at: usize| {
        let link = Link {
            shape: u32_at(data, link_at).unwrap_or(0),
            site: u32_at(data, link_at + 4).unwrap_or(0),
        };
        Some(Joint {
            at: point(data, point_at)?,
            to: (link.shape != 0).then_some(link),
        })
    };
    let control = |own: &[u8; 10]| {
        Some(ControlPoint {
            at: point(own, 0)?,
            kind: u16_at(own, 8)?,
        })
    };
    let count = usize::try_from(i32_at(data, POINTS_AT - 4).unwrap_or(0)).unwrap_or(0);
    let listed = data.get(POINTS_AT..).unwrap_or_default().as_chunks::<10>().0;
    Some(ShapeKind::Connector {
        start: joint(0, START_LINK_AT)?,
        end: joint(8, END_LINK_AT)?,
        route: ROUTES.read(u32_at(data, ROUTE_AT)? / 3).unwrap_or_default(),
        points: listed.iter().take(count).filter_map(control).collect(),
    })
}

fn rectangle(data: &[u8]) -> Option<ShapeKind> {
    Some(ShapeKind::Rectangle {
        roundness: *data.first()?,
        corners: corners(data, 1)?,
    })
}

fn ellipse(data: &[u8]) -> Option<ShapeKind> {
    let attributes = u32_at(data, 0)?;
    let arc = || {
        Some(ArcRange {
            kind: ARC_KINDS.read(ARC_KIND.of(attributes)).unwrap_or_default(),
            start: point(data, 28)?,
            end: point(data, 36)?,
        })
    };
    Some(ShapeKind::Ellipse {
        center: point(data, 4)?,
        axes: [point(data, 12)?, point(data, 20)?],
        // 호가 아니면 이 자리에 뜻 없는 값이 남아 있기도 하다.
        arc: IS_ARC.is_set(attributes).then(arc).flatten(),
    })
}

/// 종류는 명세(표 101)의 4바이트가 아니라 1바이트다.
fn arc(data: &[u8]) -> Option<ShapeKind> {
    Some(ShapeKind::Arc {
        kind: ARC_KINDS.read((*data.first()?).into()).unwrap_or_default(),
        center: point(data, 1)?,
        axes: [point(data, 9)?, point(data, 17)?],
    })
}

fn polygon(data: &[u8]) -> Option<ShapeKind> {
    Some(ShapeKind::Polygon(points(data)?.0))
}

/// 점들 뒤에 조각마다 곧은지(0) 굽었는지(1)를 1바이트로 적는다.
fn curve(data: &[u8]) -> Option<ShapeKind> {
    let (points, kinds) = points(data)?;
    let mut points = points.into_iter();
    let start = points.next()?;
    let kinds = kinds.iter().chain(std::iter::repeat(&0));
    let segments = points.zip(kinds).map(|(to, kind)| Segment { to, curved: *kind == 1 });
    Some(ShapeKind::Curve {
        start,
        segments: segments.collect(),
    })
}

/// 점의 수(명세의 2바이트가 아니라 4바이트)와 점들, 그 뒤의 바이트. 명세와 달리 점마다 x와 y가 이어져 있다. 수를 믿지 않고 있는 점까지만 읽는다.
fn points(data: &[u8]) -> Option<(Vec<Point>, &[u8])> {
    let count = usize::try_from(i32_at(data, 0)?).unwrap_or(0);
    let listed = data[4..].as_chunks::<8>().0;
    let count = count.min(listed.len());
    let points = listed[..count].iter().filter_map(|own| point(own, 0)).collect();
    Some((points, &data[4 + count * 8..]))
}

pub fn corners(data: &[u8], at: usize) -> Option<[Point; 4]> {
    let corner = |index: usize| point(data, at + index * 8);
    Some([corner(0)?, corner(1)?, corner(2)?, corner(3)?])
}

pub fn point(data: &[u8], at: usize) -> Option<Point> {
    Some(Point {
        x: HwpUnit(i32_at(data, at)?),
        y: HwpUnit(i32_at(data, at + 4)?),
    })
}

pub fn put_points(out: &mut Vec<u8>, points: &[Point]) {
    for point in points {
        out.extend(point.x.0.to_le_bytes());
        out.extend(point.y.0.to_le_bytes());
    }
}
