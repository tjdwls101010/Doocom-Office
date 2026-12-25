//! 그림과 OLE 개체의 레코드

use super::{
    detail::{corners, put_points},
    outline,
};
use crate::{
    codes::{Bits, Codes, set},
    docinfo,
    frame::{sides, sides_bytes},
    patch,
    record::{i32_at, u16_at, u32_at},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    object::{Aspect, Crop, Embedded, EmbeddedKind, Line, Picture, Size},
    style::{Image, ResourceId},
};

// 그림(명세 표 107)
const CORNERS_AT: usize = 12;
const CROP_AT: usize = 44;
const PADDING_AT: usize = 60;
/// 명세와 달리 명암이 밝기보다 먼저다.
const CONTRAST_AT: usize = 68;
const BRIGHTNESS_AT: usize = 69;
const EFFECT_AT: usize = 70;
const RESOURCE_AT: usize = 71;
const LINE_ALPHA_AT: usize = 73;
const ID_AT: usize = 74;
const EFFECTS_AT: usize = 78;

// OLE(명세 표 118). 속성은 명세의 2바이트가 아니라 4바이트다. 명세에 없는 고유 번호가 끝에 있다.
const OLE_EXTENT_AT: usize = 4;
const OLE_RESOURCE_AT: usize = 12;
const OLE_LINE_AT: usize = 14;
const OLE_ID_AT: usize = 26;
// 속성(명세 표 119)
const ASPECT: Bits = Bits(0, 8);
const LINKED: Bits = Bits::one(8);
/// 0은 정하지 않은 것이고 1부터 101까지가 0%부터 100%다.
const BASELINE: Bits = Bits(9, 7);
const KIND: Bits = Bits(16, 6);
const ASPECTS: Codes<Aspect> = Codes(&[
    (1, Aspect::Content),
    (2, Aspect::Thumbnail),
    (4, Aspect::Icon),
    (8, Aspect::Print),
]);
const KINDS: Codes<EmbeddedKind> = Codes(&[
    (0, EmbeddedKind::Unknown),
    (1, EmbeddedKind::Embedded),
    (2, EmbeddedKind::Link),
    (3, EmbeddedKind::Static),
    (4, EmbeddedKind::Equation),
]);

/// 그림과 그 테두리와 고유 번호
pub type Drawn<T> = (T, Option<Line>, u32);

pub fn read(data: &[u8]) -> Drawn<Option<Picture>> {
    let alpha = data.get(LINE_ALPHA_AT).copied().unwrap_or(0);
    let line = outline::border(data).map(|line| Line { alpha, ..line });
    let picture = head(data).map(|picture| {
        let (source, alpha) = tail(after_effects(data).and_then(|at| data.get(at..)).unwrap_or_default());
        Picture {
            source,
            alpha,
            ..picture
        }
    });
    (picture, line, u32_at(data, ID_AT).unwrap_or(0))
}

/// 효과 앞까지의 것
fn head(data: &[u8]) -> Option<Picture> {
    let length = |index: usize| Some(HwpUnit(i32_at(data, CROP_AT + index * 4)?));
    Some(Picture {
        image: resource(data, RESOURCE_AT)?.map(|resource| Image {
            resource,
            contrast: data[CONTRAST_AT].cast_signed(),
            brightness: data[BRIGHTNESS_AT].cast_signed(),
            effect: docinfo::image_effect(data[EFFECT_AT]),
        }),
        corners: corners(data, CORNERS_AT)?,
        crop: Crop::new(length(0)?, length(1)?, length(2)?, length(3)?),
        source: None,
        padding: sides(data, PADDING_AT),
        alpha: 0,
        has_effects: u32_at(data, EFFECTS_AT).is_some_and(|flags| flags != 0),
    })
}

/// 효과 뒤의 것: 원본의 크기와 투명도
fn tail(data: &[u8]) -> (Option<Size>, u8) {
    let source = size(data, 0).filter(|size| *size != Size::default());
    (source, data.get(8).copied().unwrap_or(0))
}

/// 모르는 효과는 원본에 있던 것만 남길 수 있다.
pub fn write(old: Option<(&[u8], &Drawn<Picture>)>, new: &Drawn<Picture>, lost: &mut Vec<String>) -> Vec<u8> {
    let head_bytes = |(picture, line, id): &Drawn<Picture>| {
        let mut out = outline::border_bytes(*line);
        put_points(&mut out, &picture.corners);
        let crop = picture.crop.unwrap_or_default();
        for length in [crop.left, crop.top, crop.right, crop.bottom] {
            out.extend(length.0.to_le_bytes());
        }
        set(&mut out, PADDING_AT, &sides_bytes(picture.padding));
        let image = picture.image;
        let looks = image.map_or([0; 3], |image| {
            [
                image.contrast.cast_unsigned(),
                image.brightness.cast_unsigned(),
                docinfo::effect_code(image.effect),
            ]
        });
        set(&mut out, CONTRAST_AT, &looks);
        set(&mut out, RESOURCE_AT, &resource_code(image.map(|image| image.resource)));
        out.push(line.map_or(0, |line| line.alpha));
        out.extend(id.to_le_bytes());
        out
    };
    // 뒤쪽의 값은 앞쪽을 견줄 때 뺀다.
    let front = |(picture, line, id): &Drawn<Picture>| {
        let picture = Picture {
            source: None,
            alpha: 0,
            has_effects: false,
            ..picture.clone()
        };
        (picture, *line, *id)
    };
    let raw = old.map(|(raw, _)| raw);
    let old_front = old.map(|(_, was)| front(was));
    let raw_front = old.map(|(raw, was)| {
        let front = raw[..raw.len().min(EFFECTS_AT)].to_vec();
        with_line(front, 0, (was.1, new.1))
    });
    let read_front = |data: &[u8]| {
        let (_, line, id) = read(data);
        Some((head(data)?, line, id))
    };
    let mut out = patch::settled(
        raw_front.as_deref().zip(old_front.as_ref()),
        &front(new),
        head_bytes,
        read_front,
        lost,
    );
    let tail_of = |own: &Drawn<Picture>| (own.0.source, own.0.alpha);
    let tail_bytes = |(source, alpha): &(Option<Size>, u8)| {
        let size = source.unwrap_or_default();
        let mut out = [size.width, size.height].map(|length| length.0.to_le_bytes()).concat();
        out.push(*alpha);
        out
    };
    let same_tail = old.is_some_and(|(_, was)| tail_of(was) == tail_of(new) && was.0.has_effects == new.0.has_effects);
    if let Some(raw) = raw.filter(|_| same_tail) {
        out.extend(raw.get(EFFECTS_AT..).unwrap_or_default());
        return out;
    }
    out.resize(EFFECTS_AT, 0);
    let kept = raw
        .filter(|_| new.0.has_effects)
        .and_then(|raw| Some((raw, after_effects(raw)?)));
    if new.0.has_effects && kept.is_none() {
        lost.push("그림의 효과".into());
    }
    match kept {
        Some((raw, end)) => out.extend(&raw[EFFECTS_AT..end.min(raw.len())]),
        None => out.extend([0; 4]),
    }
    let old_tail = old.map(|(_, was)| tail_of(was));
    let raw_tail = raw.and_then(|raw| raw.get(after_effects(raw)?..));
    out.extend(patch::settled(
        raw_tail.zip(old_tail.as_ref()),
        &tail_of(new),
        tail_bytes,
        |data| Some(tail(data)),
        lost,
    ));
    out
}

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

pub fn read_embedded(data: &[u8]) -> Drawn<Option<Embedded>> {
    let embedded = || {
        let attributes = u32_at(data, 0)?;
        Some(Embedded {
            resource: resource(data, OLE_RESOURCE_AT)?,
            chart: None,
            extent: size(data, OLE_EXTENT_AT)?,
            kind: KINDS.read(KIND.of(attributes)).unwrap_or_default(),
            aspect: ASPECTS.read(ASPECT.of(attributes)).unwrap_or_default(),
            linked: LINKED.is_set(attributes),
            baseline: (BASELINE.of(attributes) as u8).checked_sub(1),
        })
    };
    let line = data.get(OLE_LINE_AT..).and_then(outline::border);
    (embedded(), line, u32_at(data, OLE_ID_AT).unwrap_or(0))
}

pub fn write_embedded(
    old: Option<(&[u8], &Drawn<Embedded>)>,
    new: &Drawn<Embedded>,
    lost: &mut Vec<String>,
) -> Vec<u8> {
    let bytes = |(own, line, id): &Drawn<Embedded>| {
        let attributes = ASPECT.put(ASPECTS.code(own.aspect))
            | LINKED.put(own.linked)
            | BASELINE.put(own.baseline.map_or(0, |baseline| baseline.saturating_add(1)))
            | KIND.put(KINDS.code(own.kind));
        let mut out = Vec::from(attributes.to_le_bytes());
        out.extend(own.extent.width.0.to_le_bytes());
        out.extend(own.extent.height.0.to_le_bytes());
        out.extend(resource_code(own.resource));
        out.extend(outline::border_bytes(*line));
        out.extend(id.to_le_bytes());
        out
    };
    let read = |data: &[u8]| {
        let (own, line, id) = read_embedded(data);
        Some((own?, line, id))
    };
    let raw = old.map(|(raw, was)| with_line(raw.to_vec(), OLE_LINE_AT, (was.1, new.1)));
    patch::settled(raw.as_deref().zip(old.map(|(_, was)| was)), new, bytes, read, lost)
}

/// `at`에 있는 테두리에서, 없던 것에 남아 있던 값을 치운 레코드
fn with_line(mut raw: Vec<u8>, at: usize, (was, now): (Option<Line>, Option<Line>)) -> Vec<u8> {
    let written = outline::border_bytes(was);
    if let Some(own) = raw.get(at..at + written.len()) {
        let own = outline::without_leftovers(own, was, now, &written);
        raw[at..at + written.len()].copy_from_slice(&own);
    }
    raw
}

/// 0은 가리키는 것이 없다는 뜻이다. 자리가 없으면 `None`이다.
fn resource(data: &[u8], at: usize) -> Option<Option<ResourceId>> {
    let id = u16_at(data, at)?;
    Some((id != 0).then_some(ResourceId(id.into())))
}

fn resource_code(id: Option<ResourceId>) -> [u8; 2] {
    let id = id.and_then(|id| u16::try_from(id.0).ok());
    id.unwrap_or(0).to_le_bytes()
}

pub fn size(data: &[u8], at: usize) -> Option<Size> {
    Some(Size {
        width: HwpUnit(i32_at(data, at)?),
        height: HwpUnit(i32_at(data, at + 4)?),
    })
}
