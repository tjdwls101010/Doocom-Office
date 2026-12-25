//! 도형의 선, 화살표, 그림자

use crate::{
    codes::{Bits, Codes, set},
    docinfo,
    record::{i32_at, u32_at},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::object::{Arrow, ArrowKind, ArrowSize, Corner, Line, LineAlignment, LineCap, Shadow, ShadowKind};

/// 선 정보(명세 표 86). 굵기는 명세의 2바이트가 아니라 4바이트다. 마지막 1바이트가 선이 놓이는 쪽이고, 그림과 OLE에는 그것이 없다.
pub const LINE_LENGTH: usize = 13;

// 선의 속성(명세 표 87)
const KIND: Bits = Bits(0, 6);
const CAP: Bits = Bits(6, 4);
const START: End = End {
    kind: Bits(10, 6),
    size: Bits(22, 4),
    filled: Bits::one(30),
};
const END: End = End {
    kind: Bits(16, 6),
    size: Bits(26, 4),
    filled: Bits::one(31),
};
const CAPS: Codes<LineCap> = Codes(&[(0, LineCap::Round), (1, LineCap::Flat)]);
const ALIGNMENTS: Codes<LineAlignment> = Codes(&[
    (0, LineAlignment::Center),
    (1, LineAlignment::Outside),
    (2, LineAlignment::Inside),
]);
/// 명세는 3부터 속이 빈 다이아몬드라 하지만 한글은 2와 3을 HWPX에 `SPEAR`와 `CONCAVE_ARROW`로 적는다. 속을 채우는지는 따로 있는 비트가 말한다.
const ARROWS: Codes<ArrowKind> = Codes(&[
    (1, ArrowKind::Arrow),
    (2, ArrowKind::Spear),
    (3, ArrowKind::ConcaveArrow),
    (4, ArrowKind::Diamond),
    (5, ArrowKind::Circle),
    (6, ArrowKind::Square),
]);
const SIZES: Codes<ArrowSize> = Codes(&[(0, ArrowSize::Small), (1, ArrowSize::Medium), (2, ArrowSize::Large)]);
const SHADOWS: Codes<ShadowKind> = Codes(&[
    (1, ShadowKind::Parallel(Corner::LeftTop)),
    (2, ShadowKind::Parallel(Corner::RightTop)),
    (3, ShadowKind::Parallel(Corner::LeftBottom)),
    (4, ShadowKind::Parallel(Corner::RightBottom)),
    (5, ShadowKind::Shear(Corner::LeftTop)),
    (6, ShadowKind::Shear(Corner::RightTop)),
    (7, ShadowKind::Shear(Corner::LeftBottom)),
    (8, ShadowKind::Shear(Corner::RightBottom)),
    (9, ShadowKind::Perspective(Corner::LeftTop)),
    (10, ShadowKind::Perspective(Corner::RightTop)),
    (11, ShadowKind::Perspective(Corner::LeftBottom)),
    (12, ShadowKind::Perspective(Corner::RightBottom)),
    (13, ShadowKind::Smaller),
    (14, ShadowKind::Larger),
]);
/// 선이 없는 도형에 한글이 가장 흔히 남기는 굵기(0.12mm)
const NO_LINE_WIDTH: i32 = 33;

/// 화살표 하나가 속성에서 차지하는 비트들
struct End {
    kind: Bits,
    size: Bits,
    filled: Bits,
}

impl End {
    fn read(&self, attributes: u32) -> Option<Arrow> {
        let size = self.size.of(attributes);
        // 모르는 크기는 가운데 크기로 본다.
        let sizes = |code| SIZES.read(code).unwrap_or_default();
        let (width, length) = if size > 8 { (1, 1) } else { (size / 3, size % 3) };
        Some(Arrow {
            kind: ARROWS.read(self.kind.of(attributes))?,
            filled: self.filled.is_set(attributes),
            width: sizes(width),
            length: sizes(length),
        })
    }

    /// 화살표가 없어도 한글은 가운데 크기와 채움을 적어 둔다.
    fn put(&self, arrow: Option<Arrow>) -> u32 {
        let (width, length, filled) = arrow.map_or((ArrowSize::Medium, ArrowSize::Medium, true), |arrow| {
            (arrow.width, arrow.length, arrow.filled)
        });
        let kind = arrow.map_or(0, |arrow| ARROWS.code(arrow.kind));
        self.kind.put(kind) | self.size.put(SIZES.code(width) * 3 + SIZES.code(length)) | self.filled.put(filled)
    }
}

/// 원본에 적힌 선(`raw`)에서, 없던 선이나 화살표를 그을 때 덮을 자리를 `written`(없을 때 우리가 적는 것)으로 바꾼 것. 없는 것에 남아 있는 굵기와 크기는 뜻이 없다.
pub fn without_leftovers(raw: &[u8], was: Option<Line>, now: Option<Line>, written: &[u8]) -> Vec<u8> {
    let mut out = raw.to_vec();
    let Some(now) = now else { return out };
    let Some(was) = was else {
        out.iter_mut().zip(written).for_each(|(own, written)| *own = *written);
        return out;
    };
    let (Some(mut attributes), Some(written)) = (u32_at(raw, 8), u32_at(written, 8)) else {
        return out;
    };
    for (end, was, now) in [(START, was.start, now.start), (END, was.end, now.end)] {
        if was.is_none() && now.is_some() {
            let own = end.kind.put(u32::MAX) | end.size.put(u32::MAX) | end.filled.put(true);
            attributes = attributes & !own | written & own;
        }
    }
    set(&mut out, 8, &attributes.to_le_bytes());
    out
}

/// 색, 굵기, 속성, 놓이는 쪽. 투명도는 다른 자리에 있어 0으로 둔다.
pub fn line(data: &[u8]) -> Option<Line> {
    let attributes = u32_at(data, 8)?;
    let alignment = data.get(LINE_LENGTH - 1).copied().unwrap_or(0);
    Some(Line {
        kind: docinfo::line_kind(KIND.of(attributes) as u8)?,
        width: HwpUnit(i32_at(data, 4)?.max(0)),
        color: docinfo::color(u32_at(data, 0)?),
        cap: CAPS.read(CAP.of(attributes)).unwrap_or(LineCap::Flat),
        alignment: ALIGNMENTS.read(alignment.into()).unwrap_or_default(),
        start: START.read(attributes),
        end: END.read(attributes),
        alpha: 0,
    })
}

pub fn line_bytes(line: Option<Line>) -> Vec<u8> {
    let mut out = vec![];
    docinfo::put_color(
        &mut out,
        Some(line.map_or(doocom_geom::color::Color::BLACK, |line| line.color)),
    );
    out.extend(line.map_or(NO_LINE_WIDTH, |line| line.width.0).to_le_bytes());
    let attributes = KIND.put(line.map_or(0, |line| docinfo::line_kind_code(line.kind)))
        | CAP.put(CAPS.code(line.map_or(LineCap::Flat, |line| line.cap)))
        | START.put(line.and_then(|line| line.start))
        | END.put(line.and_then(|line| line.end));
    out.extend(attributes.to_le_bytes());
    out.push(ALIGNMENTS.code(line.map_or_else(Default::default, |line| line.alignment)) as u8);
    out
}

/// 그림과 OLE의 테두리(12바이트). 선이 없으면 한글은 모두 0으로 적는다. 바깥이나 안쪽으로 놓을 수 없다.
pub fn border_bytes(line: Option<Line>) -> Vec<u8> {
    match line {
        Some(_) => line_bytes(line)[..LINE_LENGTH - 1].to_vec(),
        None => vec![0; LINE_LENGTH - 1],
    }
}

/// 그림과 OLE의 테두리. `data`의 뒤에는 다른 값이 이어진다.
pub fn border(data: &[u8]) -> Option<Line> {
    line(data.get(..LINE_LENGTH - 1)?)
}

// 채우기 바로 뒤: 그림자(종류, 색, 가로와 세로로 옮긴 거리), 개체의 고유 번호, 선의 투명도, 그림자의 투명도. 명세에는 없다.
const ID_AT: usize = 16;
const LINE_ALPHA_AT: usize = 20;
const SHADOW_ALPHA_AT: usize = 21;

/// 채우기 뒤에 있는 것들: 그림자, 고유 번호, 선의 투명도
pub type Tail = (Option<Shadow>, u32, u8);

pub fn tail(data: &[u8]) -> Tail {
    let alpha = data.get(LINE_ALPHA_AT).copied().unwrap_or(0);
    (shadow(data), u32_at(data, ID_AT).unwrap_or(0), alpha)
}

pub fn tail_bytes(&(shadow, id, line_alpha): &Tail) -> Vec<u8> {
    let mut out = Vec::from(shadow.map_or(0, |shadow| SHADOWS.code(shadow.kind)).to_le_bytes());
    docinfo::put_color(
        &mut out,
        Some(shadow.map_or(doocom_geom::color::Color::BLACK, |shadow| shadow.color)),
    );
    out.extend(shadow.map_or(0, |shadow| shadow.x.0).to_le_bytes());
    out.extend(shadow.map_or(0, |shadow| shadow.y.0).to_le_bytes());
    out.extend(id.to_le_bytes());
    out.extend([line_alpha, shadow.map_or(0, |shadow| shadow.alpha)]);
    out
}

fn shadow(data: &[u8]) -> Option<Shadow> {
    Some(Shadow {
        kind: SHADOWS.read(u32_at(data, 0)?)?,
        color: docinfo::color(u32_at(data, 4)?),
        x: HwpUnit(i32_at(data, 8)?),
        y: HwpUnit(i32_at(data, 12)?),
        alpha: data.get(SHADOW_ALPHA_AT).copied().unwrap_or(0),
    })
}
