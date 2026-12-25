//! 개체의 내용: 그리기 개체, 그림, OLE, 묶음, 글상자의 틀

mod detail;
mod outline;
mod picture;

use crate::{
    codes::{Bits, set},
    docinfo,
    frame::{sides, sides_bytes},
    parameters, patch,
    record::{
        CTRL_DATA, LIST_HEADER, PARA_HEADER, Record, SHAPE_COMPONENT, SHAPE_OLE, SHAPE_PICTURE, i32_at, put, put_moved,
        u16_at, u32_at,
    },
    table,
};
use detail::point;
use doocom_geom::{drawing::Transform, unit::HwpUnit};
use doocom_model::{
    object::{Crop, Flip, Line, Matrix, Placing, Rotation, Shape, ShapeKind, Size, Step, TextBox},
    paragraph::DEEPEST,
    style::Fill,
};
use picture::size;
use std::ops::Range;

// 개체 요소(명세 표 83)에서, 이름 뒤부터 센 자리
const OFFSET_AT: usize = 0;
const DEPTH_AT: usize = 8;
const VERSION_AT: usize = 10;
const ORIGINAL_AT: usize = 12;
const CURRENT_AT: usize = 20;
const FLAGS_AT: usize = 28;
const ANGLE_AT: usize = 32;
const CENTER_AT: usize = 34;
const MATRICES_AT: usize = 42;
const MATRIX_LENGTH: usize = 48;
const NAME_LENGTH: usize = 4;
const FLIP_HORIZONTAL: Bits = Bits::one(0);
const FLIP_VERTICAL: Bits = Bits::one(1);
/// 뜻은 모르지만 한글이 묶음과 그림에 거의 늘 켜 두는 비트들
const OF_GROUP: u32 = 1 << 16;
const OF_PICTURE: u32 = 1 << 29 | 1 << 26;
/// 돌리면 그림도 돈다(HWPX의 `rotateimage`). 네 문서의 짝에서 돌린 개체 29개가 모두 같다. 돌리지 않은 것은 한글이 두 형식에 다르게 적기도 하는데 뜻이 없다.
const ROTATES_IMAGE: Bits = Bits::one(19);
/// 글상자가 있다. 짝의 도형 1,593개에서 모두 맞다.
const HAS_TEXT: Bits = Bits::one(24);
const VERSION: u16 = 1;

// 글상자의 목록 머리(명세 표 89, 90). 속성의 자리는 표의 칸과 같다.
const TEXT_MARGIN_AT: usize = 8;
const TEXT_WIDTH_AT: usize = 16;
const TEXT_LENGTH: usize = 33;

/// `records`는 개체 컨트롤의 레코드 전부이고, `lists`는 `Control::lists`의 순서대로 놓은 목록 머리의 자리다. 요소의 앞부분도 없으면 `None`이다.
pub fn read(stream: &[u8], records: &[Record], lists: &[Range<usize>]) -> Option<Shape> {
    Reader { stream, lists }.component(root(records)?, 0)
}

/// 개체 컨트롤 바로 아래의 개체 요소
pub fn root(records: &[Record]) -> Option<&[Record]> {
    below(records).find(|own| own[0].tag == SHAPE_COMPONENT)
}

/// 바로 아래의 레코드들. 저마다 자기 하위 레코드를 데리고 있다. 처음 것이 위의 레코드다.
pub fn below(records: &[Record]) -> impl Iterator<Item = &[Record]> {
    let level = records.first().map_or(0, |own| own.level + 1);
    let rest = records.get(1..).unwrap_or_default();
    let parts = rest.chunk_by(move |_, next| next.level > level);
    parts.filter(move |part| part[0].level == level)
}

fn is_drawn(name: &[u8; 4]) -> bool {
    detail::tag(name).is_some()
}

/// 도형의 이름과 바로 아래에 있는 자기 레코드의 태그. 묶음에는 자기 레코드가 없다.
fn names(kind: &ShapeKind) -> Option<(&'static [u8; 4], Option<u16>)> {
    let own = match kind {
        ShapeKind::Picture(_) => (b"$pic", Some(SHAPE_PICTURE)),
        ShapeKind::Embedded(_) => (b"$ole", Some(SHAPE_OLE)),
        ShapeKind::Group(_) => (b"$con", None),
        ShapeKind::Unknown => return None,
        kind => {
            let name = detail::name(kind)?;
            (name, detail::tag(name))
        }
    };
    Some(own)
}

/// 요소의 이름과 그 뒤의 바이트. 맨 바깥 요소만 이름을 두 번 적는다. 두 문서 형식의 짝이 아닌 것까지 7,970개가 모두 그렇다.
fn named(data: &[u8], depth: usize) -> Option<([u8; 4], &[u8])> {
    let own = data.get(if depth == 0 { NAME_LENGTH * 2 } else { NAME_LENGTH }..)?;
    let mut name = <[u8; 4]>::try_from(data.get(..NAME_LENGTH)?).ok()?;
    name.reverse();
    Some((name, own))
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
        let (name, own) = named(self.data(&records[0]), depth)?;
        let Head {
            original,
            current,
            flip,
            rotation,
            ..
        } = head(own)?;
        let (placing, rest) = placing(own);
        let mut shape = Shape {
            kind: ShapeKind::Unknown,
            id: 0,
            original,
            current,
            flip,
            rotation,
            placing,
            line: None,
            fill: Fill::default(),
            shadow: None,
            text: None,
            link: parameters::below(self.stream, records).and_then(parameters::link),
        };
        let detail = |tag: u16| {
            let own = below(records).find(|own| own[0].tag == tag);
            own.map_or(&[][..], |own| self.data(&own[0]))
        };
        let kind = match &name {
            b"$con" if depth < DEEPEST => {
                let children = below(records).filter(|own| own[0].tag == SHAPE_COMPONENT);
                let children = children.filter_map(|own| self.component(own, depth + 1));
                shape.id = u32_at(rest, group_id_at(rest)).unwrap_or(0);
                Some(ShapeKind::Group(children.collect()))
            }
            b"$pic" => {
                let (own, line, id) = picture::read(detail(SHAPE_PICTURE));
                (shape.line, shape.id) = (line, id);
                own.map(|own| ShapeKind::Picture(Box::new(own)))
            }
            b"$ole" => {
                let (own, line, id) = picture::read_embedded(detail(SHAPE_OLE));
                (shape.line, shape.id) = (line, id);
                own.map(|own| ShapeKind::Embedded(Box::new(own)))
            }
            name => detail::tag(name).and_then(|tag| detail::read(name, detail(tag))),
        };
        shape.kind = kind.unwrap_or_default();
        if is_drawn(&name) {
            shape.line = outline::line(rest);
            let fill = rest.get(outline::LINE_LENGTH..).and_then(docinfo::fill);
            let (fill, after) = fill.unwrap_or_default();
            shape.fill = fill;
            let (shadow, id, alpha) = outline::tail(after);
            (shape.shadow, shape.id) = (shadow, id);
            if let Some(line) = &mut shape.line {
                line.alpha = alpha;
            }
            let header = below(records).find(|own| own[0].tag == LIST_HEADER);
            shape.text = header.map(|header| TextBox {
                list: self.lists.iter().position(|own| *own == header[0].data),
                ..text_box(self.data(&header[0]))
            });
        }
        Some(shape)
    }
}

/// 묶음의 고유 번호는 안의 개체의 수(2바이트)와 이름들(4바이트씩) 뒤에 있다. 짝의 묶음 122개가 모두 그렇다.
fn group_id_at(rest: &[u8]) -> usize {
    2 + usize::from(u16_at(rest, 0).unwrap_or(0)) * NAME_LENGTH
}

fn text_box(data: &[u8]) -> TextBox {
    let (direction, wrap, vertical_alignment) = table::placed(data);
    TextBox {
        list: None,
        margin: match data.len() < TEXT_WIDTH_AT {
            true => TextBox::MARGIN,
            false => sides(data, TEXT_MARGIN_AT),
        },
        width: HwpUnit(i32_at(data, TEXT_WIDTH_AT).unwrap_or(0)),
        vertical_alignment,
        direction,
        wrap,
    }
}

/// 글상자의 목록 머리. 문단의 수는 비워 둔다.
fn text_box_bytes(text: &TextBox) -> Vec<u8> {
    let mut out = vec![0; TEXT_LENGTH];
    table::put_placed(&mut out, (text.direction, text.wrap, text.vertical_alignment));
    set(&mut out, TEXT_MARGIN_AT, &sides_bytes(text.margin));
    set(&mut out, TEXT_WIDTH_AT, &text.width.0.to_le_bytes());
    out
}

/// 요소의 앞부분
#[derive(Clone, PartialEq)]
struct Head {
    original: Size,
    current: Size,
    flip: Flip,
    rotation: Rotation,
    /// 행렬의 옮기기를 반올림한 것. 개체 5,549개와 묶음 안의 1,812개에서 거의 모두 그렇다.
    offset: [i32; 2],
    has_text: bool,
}

fn head(own: &[u8]) -> Option<Head> {
    let flags = u32_at(own, FLAGS_AT)?;
    Some(Head {
        original: size(own, ORIGINAL_AT)?,
        current: size(own, CURRENT_AT)?,
        flip: Flip {
            horizontal: FLIP_HORIZONTAL.is_set(flags),
            vertical: FLIP_VERTICAL.is_set(flags),
        },
        rotation: Rotation {
            degrees: u16_at(own, ANGLE_AT)?.cast_signed().into(),
            center: point(own, CENTER_AT)?,
            turns_image: ROTATES_IMAGE.is_set(flags),
        },
        offset: [i32_at(own, OFFSET_AT)?, i32_at(own, OFFSET_AT + 4)?],
        has_text: HAS_TEXT.is_set(flags),
    })
}

fn head_bytes(head: &Head, name: &[u8; 4], depth: usize) -> Vec<u8> {
    let common = match name {
        b"$con" => OF_GROUP,
        b"$pic" => OF_PICTURE,
        _ => 0,
    };
    let flags = FLIP_HORIZONTAL.put(head.flip.horizontal)
        | FLIP_VERTICAL.put(head.flip.vertical)
        | ROTATES_IMAGE.put(head.rotation.turns_image)
        | HAS_TEXT.put(head.has_text)
        | common;
    let mut out = vec![0; MATRICES_AT];
    let center = head.rotation.center;
    for (at, value) in [
        (OFFSET_AT, head.offset[0]),
        (OFFSET_AT + 4, head.offset[1]),
        (ORIGINAL_AT, head.original.width.0),
        (ORIGINAL_AT + 4, head.original.height.0),
        (CURRENT_AT, head.current.width.0),
        (CURRENT_AT + 4, head.current.height.0),
        (CENTER_AT, center.x.0),
        (CENTER_AT + 4, center.y.0),
    ] {
        set(&mut out, at, &value.to_le_bytes());
    }
    set(&mut out, DEPTH_AT, &(depth as u16).to_le_bytes());
    set(&mut out, VERSION_AT, &VERSION.to_le_bytes());
    set(&mut out, FLAGS_AT, &flags.to_le_bytes());
    set(&mut out, ANGLE_AT, &(head.rotation.degrees as i16).to_le_bytes());
    out
}

/// 옮기기 다음에 늘이기와 돌리기의 짝이 바깥 묶음의 것부터 적혀 있다. 그것과 그 뒤의 바이트
fn placing(own: &[u8]) -> (Placing, &[u8]) {
    let Some((written, rest)) = own.split_at_checked(matrices_end(own)) else {
        return (Placing::default(), &[]);
    };
    let written = written[MATRICES_AT + 2..].as_chunks::<MATRIX_LENGTH>().0;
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

fn matrices_end(own: &[u8]) -> usize {
    let pairs = usize::from(u16_at(own, MATRICES_AT).unwrap_or(0));
    MATRICES_AT + 2 + MATRIX_LENGTH * (1 + 2 * pairs)
}

fn placing_bytes(placing: &Placing) -> Vec<u8> {
    let steps = placing.steps();
    let mut out = Vec::from((steps.len() as u16).to_le_bytes());
    let pairs = steps.iter().flat_map(|step| [step.scale, step.turn]);
    for matrix in std::iter::once(placing.shift()).chain(pairs) {
        let Transform { a, b, c, d, tx, ty } = matrix.transform();
        out.extend([a, c, tx, b, d, ty].iter().flat_map(|value| value.to_le_bytes()));
    }
    out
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

/// 파일에 적히는 꼴로 바꾼 도형. 뜻은 같다.
///
/// 한글은 늘이기와 돌리기의 짝을 품은 묶음마다 하나와 자기 것 하나 이상 적고, 그림의 보일 부분을 언제나 적는다. 자르지 않은 그림이면 원본 전체다. `depth`는 품은 묶음의 수다.
pub fn as_written(shape: &Shape, depth: usize) -> Shape {
    let mut own = shape.clone();
    let missing = (depth + 1).saturating_sub(own.placing.steps().len());
    let steps = std::iter::repeat_n(Step::default(), missing).chain(own.placing.steps().iter().copied());
    if missing > 0
        && let Some(placing) = Placing::new(own.placing.shift(), steps.collect())
    {
        own.placing = placing;
    }
    match &mut own.kind {
        ShapeKind::Picture(picture) => {
            let whole = picture.source.unwrap_or(own.original);
            let whole = Crop::new(HwpUnit::ZERO, HwpUnit::ZERO, whole.width, whole.height);
            picture.crop = picture.crop.or(whole);
        }
        ShapeKind::Group(children) => children.iter_mut().for_each(|own| *own = as_written(own, depth + 1)),
        _ => {}
    }
    own
}

/// 원본의 도형 하나: 뜻과, 요소의 레코드와 그 하위 레코드
#[derive(Clone, Copy)]
pub struct Original<'a> {
    pub shape: &'a Shape,
    pub stream: &'a [u8],
    pub records: &'a [Record],
}

/// 도형을 적는 동안 바깥에 맡기는 것
pub trait Surroundings {
    /// 문서에서 아직 쓰이지 않은 번호
    fn issue_id(&mut self) -> u32;
    /// `list`가 글상자의 글 목록인가
    fn has_text(&self, list: usize) -> bool;
    /// 글상자의 목록 머리와 문단들을 적는다. `header`에는 문단의 수가 비어 있다.
    fn put_text(&mut self, list: usize, header: Vec<u8>, level: u16, out: &mut Vec<u8>);
    fn lose(&mut self, what: String);
}

/// 요소와 그 하위 레코드. 적지 못했으면 거짓이다. `original`이 있으면 우리가 모르는 값을 거기서 옮긴다. `level`은 요소의 수준이다.
pub fn write(
    shape: &Shape,
    original: Option<Original>,
    level: u16,
    around: &mut dyn Surroundings,
    out: &mut Vec<u8>,
) -> bool {
    component(&as_written(shape, 0), original, (level, 0), around, out)
}

fn component(
    shape: &Shape,
    original: Option<Original>,
    (level, depth): (u16, usize),
    around: &mut dyn Surroundings,
    out: &mut Vec<u8>,
) -> bool {
    let Some((name, tag)) = names(&shape.kind) else {
        let same = original.filter(|original| original.shape == shape);
        let Some(Original { stream, records, .. }) = same else {
            around.lose("읽을 줄 모르는 개체".into());
            return false;
        };
        let end = records[records.len() - 1].data.end;
        let delta = i32::from(level) - i32::from(records[0].level);
        put_moved(out, &stream[records[0].start..end], delta);
        return true;
    };
    // 종류가 달라진 도형의 원본에서는 가져올 것이 없다.
    let data = |record: &Record| original.map(|own| &own.stream[record.data.clone()]);
    let raw = original.and_then(|own| named(data(&own.records[0])?, depth));
    let raw = raw.filter(|(own, _)| own == name);
    let original = original.filter(|_| raw.is_some());
    let raw = raw.map(|(_, own)| own);
    let was = original.map(|own| own.shape);
    let mut lost = vec![];

    let id = match shape.id {
        0 if original.is_none() => around.issue_id(),
        id => id,
    };
    let has_text = is_drawn(name)
        && shape
            .text
            .and_then(|text| text.list)
            .is_some_and(|list| around.has_text(list));
    let mut header: Vec<u8> = name.iter().rev().copied().collect();
    if depth == 0 {
        header.extend_from_within(..);
    }
    header.extend(written_head(shape, has_text, was.zip(raw), name, depth, &mut lost));
    match was
        .zip(raw)
        .filter(|(was, _)| as_written(was, depth).placing == shape.placing)
    {
        Some((_, raw)) => header.extend(&raw[MATRICES_AT..matrices_end(raw).min(raw.len())]),
        None => header.extend(placing_bytes(&shape.placing)),
    }
    let raw_rest = raw.map(|raw| raw.get(matrices_end(raw)..).unwrap_or_default());

    let mut children = vec![];
    if let ShapeKind::Group(own) = &shape.kind {
        let names = put_children(own, original, (level + 1, depth + 1), around, &mut children);
        header.extend((names.len() as u16).to_le_bytes());
        header.extend(names.concat());
        let tail = raw_rest.map(|rest| rest.get(group_id_at(rest)..).unwrap_or_default());
        match (tail, was) {
            (Some(tail), Some(was)) if was.id == shape.id => header.extend(tail),
            _ => header.extend(id.to_le_bytes()),
        }
    } else if is_drawn(name) {
        header.extend(looks(shape, id, was.zip(raw_rest), &mut lost));
    } else {
        header.extend(raw_rest.unwrap_or_default());
    }
    put(out, SHAPE_COMPONENT, level, &header);

    let new_link = was.map_or(shape.link.is_some(), |was| was.link != shape.link);
    let parts = || original.into_iter().flat_map(|own| below(own.records));
    let known = |part: &&[Record]| {
        [LIST_HEADER, PARA_HEADER, SHAPE_COMPONENT].contains(&part[0].tag)
            || Some(part[0].tag) == tag
            || (new_link && part[0].tag == CTRL_DATA)
    };
    if let Some(link) = shape.link.as_deref().filter(|_| new_link) {
        put(out, CTRL_DATA, level + 1, &parameters::link_bytes(link));
    }
    for extra in parts().filter(|part| !known(part)) {
        let bytes = original.map(|own| &own.stream[extra[0].start..extra[extra.len() - 1].data.end]);
        let delta = i32::from(level + 1) - i32::from(extra[0].level);
        put_moved(out, bytes.unwrap_or_default(), delta);
    }
    if let Some(text) = shape.text.filter(|_| is_drawn(name)) {
        let own_header = parts()
            .find(|part| part[0].tag == LIST_HEADER)
            .and_then(|part| data(&part[0]));
        let plain = |text: TextBox| TextBox { list: None, ..text };
        let old = was.and_then(|was| was.text).map(plain);
        let header = patch::settled(
            own_header.zip(old.as_ref()),
            &plain(text),
            text_box_bytes,
            |data| Some(text_box(data)),
            &mut lost,
        );
        match text.list {
            Some(list) => around.put_text(list, header, level + 1, out),
            None => lost.push("글을 읽지 못한 글상자".into()),
        }
    }
    if let Some(tag) = tag {
        let raw = parts().find(|part| part[0].tag == tag).and_then(|part| data(&part[0]));
        let own = match (&shape.kind, was.map(|was| &was.kind)) {
            (ShapeKind::Picture(own), old) => {
                let old = old.and_then(|old| match old {
                    ShapeKind::Picture(old) => Some((Clone::clone(&**old), was?.line, was?.id)),
                    _ => None,
                });
                picture::write(
                    raw.zip(old.as_ref()),
                    &(Clone::clone(&**own), shape.line, id),
                    &mut lost,
                )
            }
            (ShapeKind::Embedded(own), old) => {
                let old = old.and_then(|old| match old {
                    ShapeKind::Embedded(old) => Some((Clone::clone(&**old), was?.line, was?.id)),
                    _ => None,
                });
                picture::write_embedded(
                    raw.zip(old.as_ref()),
                    &(Clone::clone(&**own), shape.line, id),
                    &mut lost,
                )
            }
            _ => detail::write(
                raw.zip(was.map(|was| (&was.kind, was.line))),
                (&shape.kind, shape.line),
                &mut lost,
            ),
        };
        put(out, tag, level + 1, &own);
    }
    out.extend(children);
    lost.into_iter().for_each(|what| around.lose(what));
    true
}

fn written_head(
    shape: &Shape,
    has_text: bool,
    old: Option<(&Shape, &[u8])>,
    name: &[u8; 4],
    depth: usize,
    lost: &mut Vec<String>,
) -> Vec<u8> {
    let of = |shape: &Shape, has_text: bool| {
        let shift = shape.placing.shift().transform();
        Head {
            original: shape.original,
            current: shape.current,
            flip: shape.flip,
            rotation: shape.rotation,
            offset: [shift.tx, shift.ty].map(|value| value.round() as i32),
            has_text,
        }
    };
    let new = of(shape, has_text);
    let was = old.map(|(was, _)| of(was, was.text.is_some()));
    let raw = old.map(|(_, raw)| &raw[..MATRICES_AT.min(raw.len())]);
    // 원본의 옮긴 거리는 행렬과 1쯤 다르기도 하고, 글상자의 표시가 없는 옛 문서도 있다.
    let read = |data: &[u8]| {
        Some(Head {
            offset: new.offset,
            has_text: new.has_text,
            ..head(data)?
        })
    };
    patch::settled(
        raw.zip(was.as_ref()),
        &new,
        |own| head_bytes(own, name, depth),
        read,
        lost,
    )
}

/// 그리기 개체의 선, 채우기, 그림자와 고유 번호
fn looks(shape: &Shape, id: u32, old: Option<(&Shape, &[u8])>, lost: &mut Vec<String>) -> Vec<u8> {
    let opaque = |line: Option<Line>| line.map(|line| Line { alpha: 0, ..line });
    let line = opaque(shape.line);
    let was = old.map(|(was, _)| opaque(was.line));
    let raw_line = old.zip(was).map(|((_, raw), was)| {
        let raw = &raw[..outline::LINE_LENGTH.min(raw.len())];
        outline::without_leftovers(raw, was, line, &outline::line_bytes(was))
    });
    let mut out = patch::settled(
        raw_line.as_deref().zip(was.as_ref()),
        &line,
        |line| outline::line_bytes(*line),
        |data| Some(outline::line(data)),
        lost,
    );
    let raw_fill = old.and_then(|(was, raw)| {
        let rest = raw.get(outline::LINE_LENGTH..)?;
        let (_, after) = docinfo::fill(rest)?;
        Some((&was.fill, rest.split_at(rest.len() - after.len())))
    });
    match raw_fill.filter(|(was, _)| **was == shape.fill) {
        Some((_, (raw, _))) => out.extend(raw),
        None => out.extend(docinfo::fill_bytes(&shape.fill)),
    }
    let tail = |shape: &Shape, id: u32| (shape.shadow, id, shape.line.map_or(0, |line| line.alpha));
    let was = old.map(|(was, _)| tail(was, was.id));
    out.extend(patch::settled(
        raw_fill.map(|(_, (_, after))| after).zip(was.as_ref()),
        &tail(shape, id),
        outline::tail_bytes,
        |data| Some(outline::tail(data)),
        lost,
    ));
    out
}

/// 묶음 안의 개체들을 적고 파일에 적힌 차례의 이름들을 돌려준다.
fn put_children(
    children: &[Shape],
    original: Option<Original>,
    (level, depth): (u16, usize),
    around: &mut dyn Surroundings,
    out: &mut Vec<u8>,
) -> Vec<[u8; 4]> {
    // 읽은 도형과 요소의 레코드를 차례대로 짝짓는다. 앞부분이 깨져 읽지 못한 요소는 도형이 없다.
    let mut olds: Vec<Option<Original>> = vec![];
    if let Some((own, ShapeKind::Group(shapes))) = original.map(|own| (own, &own.shape.kind)) {
        let readable = |part: &&[Record]| {
            let data = named(&own.stream[part[0].data.clone()], depth);
            part[0].tag == SHAPE_COMPONENT && data.is_some_and(|(_, own)| head(own).is_some())
        };
        let parts = below(own.records).filter(readable);
        olds.extend(shapes.iter().zip(parts).map(|(shape, records)| {
            Some(Original {
                shape,
                stream: own.stream,
                records,
            })
        }));
    }
    let same_count = olds.len() == children.len();
    let mut names = vec![];
    for (at, child) in children.iter().enumerate() {
        let alike = |old: &Option<Original>| {
            old.is_some_and(|old| {
                std::mem::discriminant(&old.shape.kind) == std::mem::discriminant(&child.kind)
                    && (same_count || (child.id != 0 && old.shape.id == child.id) || *old.shape == *child)
            })
        };
        let found = if same_count {
            Some(at)
        } else {
            olds.iter().position(alike)
        };
        let old = found.filter(|at| alike(&olds[*at])).and_then(|at| olds[at].take());
        let mut own = vec![];
        if component(child, old, (level, depth), around, &mut own) {
            // 레코드의 머리는 길이가 길면 8바이트다.
            let at = if u32_at(&own, 0).is_some_and(|word| word >> 20 == 0xFFF) {
                8
            } else {
                4
            };
            names.extend(
                own.get(at..at + NAME_LENGTH)
                    .and_then(|name| <[u8; 4]>::try_from(name).ok()),
            );
            out.extend(own);
        }
    }
    names
}
