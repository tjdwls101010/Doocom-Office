//! 개체의 내용: 그리기 개체, 그림, OLE, 묶음, 글상자의 틀

use crate::{
    docinfo,
    frame::sides,
    record::{
        LIST_HEADER, Record, SHAPE_ARC, SHAPE_COMPONENT, SHAPE_CURVE, SHAPE_ELLIPSE, SHAPE_LINE, SHAPE_OLE,
        SHAPE_PICTURE, SHAPE_POLYGON, SHAPE_RECTANGLE, i32_at, u16_at, u32_at,
    },
    table,
};
use doocom_geom::{drawing::Transform, unit::HwpUnit};
use doocom_model::{
    object::{
        ArcKind, ArcRange, Arrow, ArrowKind, ArrowSize, Aspect, ControlPoint, Corner, Crop, Embedded, EmbeddedKind,
        Flip, Joint, Line, LineAlignment, LineCap, Link, Matrix, Picture, Placing, Point, Rotation, Route, Segment,
        Shadow, ShadowKind, Shape, ShapeKind, Size, Step, TextBox,
    },
    paragraph::DEEPEST,
    style::{Fill, Image, ResourceId},
};
use std::ops::Range;

// 개체 요소(명세 표 83)에서, 이름 뒤부터 센 자리
const ORIGINAL_AT: usize = 12;
const CURRENT_AT: usize = 20;
const FLIP_AT: usize = 28;
const ANGLE_AT: usize = 32;
const CENTER_AT: usize = 34;
const MATRICES_AT: usize = 42;
const MATRIX_LENGTH: usize = 48;
/// 선 정보(명세 표 86). 굵기는 명세의 2바이트가 아니라 4바이트다.
const LINE_LENGTH: usize = 13;

/// `records`는 개체 컨트롤의 레코드 전부이고, `lists`는 `Control::lists`의 순서대로 놓은 목록 머리의 자리다. 요소의 앞부분도 없으면 `None`이다.
pub fn read(stream: &[u8], records: &[Record], lists: &[Range<usize>]) -> Option<Shape> {
    let root = below(records).find(|own| own[0].tag == SHAPE_COMPONENT)?;
    Reader { stream, lists }.component(root, 0)
}

/// 바로 아래의 레코드들. 저마다 자기 하위 레코드를 데리고 있다. 처음 것이 위의 레코드다.
pub fn below(records: &[Record]) -> impl Iterator<Item = &[Record]> {
    let level = records.first().map_or(0, |own| own.level + 1);
    let rest = records.get(1..).unwrap_or_default();
    let parts = rest.chunk_by(move |_, next| next.level > level);
    parts.filter(move |part| part[0].level == level)
}

struct Reader<'a> {
    stream: &'a [u8],
    lists: &'a [Range<usize>],
}

impl<'a> Reader<'a> {
    fn data(&self, record: &Record) -> &'a [u8] {
        &self.stream[record.data.clone()]
    }

    /// 요소 하나. `depth`는 이것을 품은 묶음의 수다.
    fn component(&self, records: &[Record], depth: usize) -> Option<Shape> {
        let data = self.data(&records[0]);
        // 맨 바깥 요소만 이름을 두 번 적는다. 두 문서 형식의 짝이 아닌 것까지 7,970개가 모두 그렇다.
        let own = data.get(if depth == 0 { 8 } else { 4 }..)?;
        let mut id = <[u8; 4]>::try_from(data.get(..4)?).ok()?;
        id.reverse();
        let (placing, rest) = placing(own);
        let mut shape = Shape {
            kind: ShapeKind::Unknown,
            id: 0,
            original: size(own, ORIGINAL_AT)?,
            current: size(own, CURRENT_AT)?,
            flip: Flip {
                horizontal: own.get(FLIP_AT)? & 1 != 0,
                vertical: own.get(FLIP_AT)? & 2 != 0,
            },
            rotation: Rotation {
                degrees: u16_at(own, ANGLE_AT)?.cast_signed().into(),
                center: point(own, CENTER_AT)?,
            },
            placing,
            line: None,
            fill: Fill::default(),
            shadow: None,
            text: None,
        };
        let detail = |tag: u16| {
            let own = below(records).find(|own| own[0].tag == tag);
            own.map_or(&[][..], |own| self.data(&own[0]))
        };
        let kind = match &id {
            b"$con" if depth < DEEPEST => {
                let children = below(records).filter(|own| own[0].tag == SHAPE_COMPONENT);
                let children = children.filter_map(|own| self.component(own, depth + 1));
                Some(ShapeKind::Group(children.collect()))
            }
            b"$pic" => {
                let own = detail(SHAPE_PICTURE);
                shape.id = u32_at(own, 74).unwrap_or(0);
                shape.line = line(own, 0).map(|line| Line {
                    alpha: own.get(73).copied().unwrap_or(0),
                    ..line
                });
                picture(own).map(|own| ShapeKind::Picture(Box::new(own)))
            }
            b"$ole" => {
                let own = detail(SHAPE_OLE);
                shape.line = own.get(14..).and_then(|own| line(own, 0));
                embedded(own).map(|own| ShapeKind::Embedded(Box::new(own)))
            }
            b"$lin" => straight(detail(SHAPE_LINE)),
            b"$col" => connector(detail(SHAPE_LINE)),
            b"$rec" => rectangle(detail(SHAPE_RECTANGLE)),
            b"$ell" => ellipse(detail(SHAPE_ELLIPSE)),
            b"$arc" => arc(detail(SHAPE_ARC)),
            b"$pol" => polygon(detail(SHAPE_POLYGON)),
            b"$cur" => curve(detail(SHAPE_CURVE)),
            _ => None,
        };
        shape.kind = kind.unwrap_or_default();
        if matches!(&id, b"$lin" | b"$col" | b"$rec" | b"$ell" | b"$arc" | b"$pol" | b"$cur") {
            shape.line = line(rest, rest.get(LINE_LENGTH - 1).copied().unwrap_or(0));
            let fill = rest.get(LINE_LENGTH..).and_then(docinfo::fill);
            let (fill, after) = fill.unwrap_or_default();
            shape.fill = fill;
            shape.shadow = shadow(after);
            // 그림자 뒤에 개체의 고유 번호(4바이트)와 선의 투명도, 그림자의 투명도가 있다. 명세에는 없다.
            shape.id = u32_at(after, 16).unwrap_or(0);
            if let Some(line) = &mut shape.line {
                line.alpha = after.get(20).copied().unwrap_or(0);
            }
            let header = below(records).find(|own| own[0].tag == LIST_HEADER);
            shape.text = header.map(|header| self.text_box(&header[0]));
        }
        Some(shape)
    }

    /// 글상자의 목록 머리(명세 표 89, 90). 속성의 자리는 표의 칸과 같다.
    fn text_box(&self, header: &Record) -> TextBox {
        let data = self.data(header);
        let attributes = u32_at(data, 2).unwrap_or(0);
        TextBox {
            list: self.lists.iter().position(|own| *own == header.data),
            margin: data.get(8..16).map_or(TextBox::MARGIN, |own| sides(own, 0)),
            width: HwpUnit(i32_at(data, 16).unwrap_or(0)),
            vertical_alignment: table::vertical_alignment(attributes),
            direction: table::direction(attributes),
            wrap: table::wrap(attributes),
        }
    }
}

/// 옮기기 다음에 늘이기와 돌리기의 짝이 바깥 묶음의 것부터 적혀 있다. 그것과 그 뒤의 바이트
fn placing(own: &[u8]) -> (Placing, &[u8]) {
    let pairs = usize::from(u16_at(own, MATRICES_AT).unwrap_or(0));
    let start = MATRICES_AT + 2;
    let end = start + MATRIX_LENGTH * (1 + 2 * pairs);
    let Some((written, rest)) = own.split_at_checked(end) else {
        return (Placing::default(), &[]);
    };
    let written = written[start..].as_chunks::<MATRIX_LENGTH>().0;
    let (first, pairs) = written.split_at(1);
    let steps = pairs.as_chunks::<2>().0.iter().map(|[scale, turn]| {
        Some(Step {
            scale: transform(scale)?,
            turn: transform(turn)?,
        })
    });
    let steps = steps.collect::<Option<Vec<_>>>();
    let read = transform(&first[0]).zip(steps);
    let placing = read.and_then(|(shift, steps)| Placing::new(shift, steps));
    (placing.unwrap_or_default(), rest)
}

/// 윗줄 셋 다음에 아랫줄 셋이다.
fn transform(bytes: &[u8; MATRIX_LENGTH]) -> Option<Matrix> {
    let mut values = [0.0; 6];
    for (value, own) in values.iter_mut().zip(bytes.as_chunks::<8>().0) {
        *value = f64::from_le_bytes(*own);
    }
    let [a, c, tx, b, d, ty] = values;
    Matrix::new(Transform { a, b, c, d, tx, ty })
}

/// 색, 굵기, 속성(명세 표 87)
fn line(data: &[u8], outline: u8) -> Option<Line> {
    let attributes = u32_at(data, 8)?;
    let bits = |at: u32, count: u32| attributes >> at & ((1 << count) - 1);
    Some(Line {
        kind: docinfo::line_kind(bits(0, 6) as u8)?,
        width: HwpUnit(i32_at(data, 4)?.max(0)),
        color: docinfo::color(u32_at(data, 0)?),
        cap: if bits(6, 4) == 0 { LineCap::Round } else { LineCap::Flat },
        alignment: match outline {
            1 => LineAlignment::Outside,
            2 => LineAlignment::Inside,
            _ => LineAlignment::Center,
        },
        start: arrow(bits(10, 6), bits(30, 1), bits(22, 4)),
        end: arrow(bits(16, 6), bits(31, 1), bits(26, 4)),
        alpha: 0,
    })
}

fn arrow(kind: u32, filled: u32, size: u32) -> Option<Arrow> {
    let sizes = |code: u32| match code {
        0 => ArrowSize::Small,
        2 => ArrowSize::Large,
        _ => ArrowSize::Medium,
    };
    // 모르는 크기는 가운데 크기로 본다.
    let size = if size > 8 { 4 } else { size };
    Some(Arrow {
        // 명세는 3부터 속이 빈 다이아몬드라 하지만 한글은 2와 3을 HWPX에 `SPEAR`와 `CONCAVE_ARROW`로 적는다. 속을 채우는지는 따로 있는 비트가 말한다.
        kind: match kind {
            1 => ArrowKind::Arrow,
            2 => ArrowKind::Spear,
            3 => ArrowKind::ConcaveArrow,
            4 => ArrowKind::Diamond,
            5 => ArrowKind::Circle,
            6 => ArrowKind::Square,
            _ => return None,
        },
        filled: filled != 0,
        width: sizes(size / 3),
        length: sizes(size % 3),
    })
}

/// 채우기 바로 뒤의 그림자: 종류, 색, 가로와 세로로 옮긴 거리. 명세에는 없다.
fn shadow(data: &[u8]) -> Option<Shadow> {
    use Corner::*;
    Some(Shadow {
        kind: match u32_at(data, 0)? {
            1 => ShadowKind::Parallel(LeftTop),
            2 => ShadowKind::Parallel(RightTop),
            3 => ShadowKind::Parallel(LeftBottom),
            4 => ShadowKind::Parallel(RightBottom),
            5 => ShadowKind::Shear(LeftTop),
            6 => ShadowKind::Shear(RightTop),
            7 => ShadowKind::Shear(LeftBottom),
            8 => ShadowKind::Shear(RightBottom),
            9 => ShadowKind::Perspective(LeftTop),
            10 => ShadowKind::Perspective(RightTop),
            11 => ShadowKind::Perspective(LeftBottom),
            12 => ShadowKind::Perspective(RightBottom),
            13 => ShadowKind::Smaller,
            14 => ShadowKind::Larger,
            _ => return None,
        },
        color: docinfo::color(u32_at(data, 4)?),
        x: HwpUnit(i32_at(data, 8)?),
        y: HwpUnit(i32_at(data, 12)?),
        alpha: data.get(21).copied().unwrap_or(0),
    })
}

fn straight(data: &[u8]) -> Option<ShapeKind> {
    Some(ShapeKind::Line {
        start: point(data, 0)?,
        end: point(data, 8)?,
        reversed: u16_at(data, 16).unwrap_or(0) & 1 != 0,
    })
}

/// 두 끝 뒤에 종류, 이어진 개체와 그 자리 둘(16바이트), 점의 수, 점마다 좌표와 종류(2바이트)가 있다. 명세에는 없다.
fn connector(data: &[u8]) -> Option<ShapeKind> {
    const POINTS_AT: usize = 40;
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
        start: joint(0, 20)?,
        end: joint(8, 28)?,
        // 셋씩 화살표가 없는 것, 하나인 것, 둘인 것이다. 화살표는 선 정보에도 있다.
        route: match u32_at(data, 16)? {
            3..=5 => Route::Bent,
            6..=8 => Route::Curved,
            _ => Route::Straight,
        },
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
    let arc = attributes & 1 << 1 != 0;
    Some(ShapeKind::Ellipse {
        center: point(data, 4)?,
        axes: [point(data, 12)?, point(data, 20)?],
        // 호가 아니면 이 자리에 뜻 없는 값이 남아 있기도 하다.
        arc: arc
            .then(|| {
                Some(ArcRange {
                    kind: arc_kind(attributes >> 2 & 0xFF),
                    start: point(data, 28)?,
                    end: point(data, 36)?,
                })
            })
            .flatten(),
    })
}

/// 종류는 명세(표 101)의 4바이트가 아니라 1바이트다.
fn arc(data: &[u8]) -> Option<ShapeKind> {
    Some(ShapeKind::Arc {
        kind: arc_kind((*data.first()?).into()),
        center: point(data, 1)?,
        axes: [point(data, 9)?, point(data, 17)?],
    })
}

fn arc_kind(code: u32) -> ArcKind {
    match code {
        1 => ArcKind::Pie,
        2 => ArcKind::Chord,
        _ => ArcKind::Open,
    }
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

/// 명세 표 107
fn picture(data: &[u8]) -> Option<Picture> {
    let length = |index: usize| Some(HwpUnit(i32_at(data, 44 + index * 4)?));
    let resource = u16_at(data, 71)?;
    let tail = after_effects(data).and_then(|at| data.get(at..)).unwrap_or_default();
    Some(Picture {
        image: (resource != 0).then_some(Image {
            resource: ResourceId(resource.into()),
            // 명세와 달리 명암이 밝기보다 먼저다.
            contrast: data[68].cast_signed(),
            brightness: data[69].cast_signed(),
            effect: docinfo::image_effect(data[70]),
        }),
        corners: corners(data, 12)?,
        crop: Crop::new(length(0)?, length(1)?, length(2)?, length(3)?),
        source: size(tail, 0).filter(|size| *size != Size::default()),
        padding: sides(data, 60),
        alpha: tail.get(8).copied().unwrap_or(0),
        has_effects: u32_at(data, EFFECTS_AT).is_some_and(|flags| flags != 0),
    })
}

const EFFECTS_AT: usize = 78;

/// 그림 효과(명세 표 108~115)의 뒤. 색을 RGB가 아닌 방식으로 적은 효과는 길이를 몰라 `None`이다.
fn after_effects(data: &[u8]) -> Option<usize> {
    let flags = u32_at(data, EFFECTS_AT)?;
    let has = |bit: u32| flags & 1 << bit != 0;
    let color = |at: usize| {
        let listed = usize::try_from(u32_at(data, at + 8)?).ok()?;
        let end = at.checked_add(12)?.checked_add(listed.checked_mul(8)?)?;
        (u32_at(data, at)? == 0).then_some(end)
    };
    let mut at = EFFECTS_AT + 4;
    if has(0) {
        at = color(at + 44)?;
    }
    if has(1) {
        at = color(at + 8)?;
    }
    if has(2) {
        at += 4;
    }
    if has(3) {
        at += 56;
    }
    Some(at)
}

/// 명세 표 118, 119. 속성은 명세의 2바이트가 아니라 4바이트다.
fn embedded(data: &[u8]) -> Option<Embedded> {
    let attributes = u32_at(data, 0)?;
    let resource = u16_at(data, 12)?;
    let baseline = (attributes >> 9 & 0x7F) as u8;
    Some(Embedded {
        resource: (resource != 0).then_some(ResourceId(resource.into())),
        chart: None,
        extent: size(data, 4)?,
        kind: match attributes >> 16 & 0x3F {
            1 => EmbeddedKind::Embedded,
            2 => EmbeddedKind::Link,
            3 => EmbeddedKind::Static,
            4 => EmbeddedKind::Equation,
            _ => EmbeddedKind::Unknown,
        },
        aspect: match attributes & 0xFF {
            2 => Aspect::Thumbnail,
            4 => Aspect::Icon,
            8 => Aspect::Print,
            _ => Aspect::Content,
        },
        linked: attributes & 1 << 8 != 0,
        // 0은 정하지 않은 것이고 1부터 101까지가 0%부터 100%다.
        baseline: baseline.checked_sub(1),
    })
}

fn corners(data: &[u8], at: usize) -> Option<[Point; 4]> {
    let corner = |index: usize| point(data, at + index * 8);
    Some([corner(0)?, corner(1)?, corner(2)?, corner(3)?])
}

fn point(data: &[u8], at: usize) -> Option<Point> {
    Some(Point {
        x: HwpUnit(i32_at(data, at)?),
        y: HwpUnit(i32_at(data, at + 4)?),
    })
}

fn size(data: &[u8], at: usize) -> Option<Size> {
    Some(Size {
        width: HwpUnit(i32_at(data, at)?),
        height: HwpUnit(i32_at(data, at + 4)?),
    })
}
