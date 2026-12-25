//! 개체 컨트롤의 머리와 캡션의 목록 머리

use crate::{
    codes::{Bits, Codes, set},
    parameters::string,
    record::{i32_at, u16_at, u32_at, units},
    table,
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    frame::{Align, Area, Caption, CaptionSide, Extent, Frame, Position, TextFlow, TextWrap},
    number::NumberKind,
    table::Sides,
};

// 개체 컨트롤의 머리에서, 이름부터 센 자리. 명세(표 69)와 같다.
const ATTRIBUTES_AT: usize = 4;
const VERTICAL_AT: usize = 8;
const HORIZONTAL_AT: usize = 12;
const WIDTH_AT: usize = 16;
const HEIGHT_AT: usize = 20;
const Z_ORDER_AT: usize = 24;
const MARGIN_AT: usize = 28;
const ID_AT: usize = 36;
const KEEP_WITH_ANCHOR_AT: usize = 40;
const DESCRIPTION_AT: usize = 44;
/// 설명문이 없는 머리의 길이
const LENGTH: usize = DESCRIPTION_AT + 2;

// 속성(명세 표 70)
const AS_CHARACTER: Bits = Bits::one(0);
const AFFECTS_LINE_SPACING: Bits = Bits::one(2);
const VERTICAL_AREA: Bits = Bits(3, 2);
const VERTICAL_ALIGN: Bits = Bits(5, 3);
const HORIZONTAL_AREA: Bits = Bits(8, 2);
const HORIZONTAL_ALIGN: Bits = Bits(10, 3);
const KEEP_IN_PAGE: Bits = Bits::one(13);
const ALLOW_OVERLAP: Bits = Bits::one(14);
const WIDTH_AREA: Bits = Bits(15, 3);
const HEIGHT_AREA: Bits = Bits(18, 2);
const PROTECTED: Bits = Bits::one(20);
const WRAP: Bits = Bits(21, 3);
const FLOW: Bits = Bits(24, 2);
const NUMBERED: Bits = Bits(26, 2);
/// 캡션이 있음. 한글이 저장한 문서에서 캡션이 있는 개체 1,815개가 모두 1이고 없는 42,760개가 0이다(예외 1개).
const HAS_CAPTION: Bits = Bits::one(29);
/// 개체 보호. 명세에는 없다. 두 형식에서 크기로 짝지은 개체 2,122개에서 HWPX의 `lock`과 같다. 켜진 것은 `exam_social`의 표 하나다.
const LOCKED: Bits = Bits::one(30);

const VERTICAL_AREAS: Codes<Area> = Codes(&[(2, Area::Paragraph), (0, Area::Paper), (1, Area::Page)]);
/// 명세는 0도 쪽이라 하지만 한글은 HWPX에 종이로 적는다.
const HORIZONTAL_AREAS: Codes<Area> = Codes(&[
    (3, Area::Paragraph),
    (0, Area::Paper),
    (1, Area::Page),
    (2, Area::Column),
]);
const WIDTH_AREAS: Codes<Area> = Codes(&[
    (0, Area::Paper),
    (1, Area::Page),
    (2, Area::Column),
    (3, Area::Paragraph),
]);
const HEIGHT_AREAS: Codes<Area> = Codes(&[(0, Area::Paper), (1, Area::Page)]);
/// 너비와 높이가 비율이 아니라 길이라는 번호
const WIDTH_IS_LENGTH: u32 = 4;
const HEIGHT_IS_LENGTH: u32 = 2;
/// 명세는 자리 차지가 3, 글 뒤로가 4, 글 앞으로가 5라 하지만 한글은 1, 2, 3으로 적는다. 두 형식으로 저장한 개체 24,730개가 모두 그렇다.
const WRAPS: Codes<TextWrap> = Codes(&[
    (0, TextWrap::Square),
    (1, TextWrap::TopAndBottom),
    (2, TextWrap::BehindText),
    (3, TextWrap::InFrontOfText),
    (4, TextWrap::Tight),
    (5, TextWrap::Through),
]);
const FLOWS: Codes<TextFlow> = Codes(&[
    (0, TextFlow::Both),
    (1, TextFlow::Left),
    (2, TextFlow::Right),
    (3, TextFlow::Larger),
]);
pub const ALIGNS: Codes<Align> = Codes(&[
    (0, Align::Start),
    (1, Align::Center),
    (2, Align::End),
    (3, Align::Inside),
    (4, Align::Outside),
]);

// 캡션의 목록 머리. 속성은 8바이트짜리 목록 머리 뒤에 있다.
const CAPTION_AT: usize = 8;
const CAPTION_WIDTH_AT: usize = 12;
const CAPTION_GAP_AT: usize = 16;
const OBJECT_WIDTH_AT: usize = 18;
const CAPTION_LENGTH: usize = 30;
const SIDE: Bits = Bits(0, 2);
const OVER_MARGIN: Bits = Bits::one(2);
const SIDES: Codes<CaptionSide> = Codes(&[
    (3, CaptionSide::Bottom),
    (0, CaptionSide::Left),
    (1, CaptionSide::Right),
    (2, CaptionSide::Top),
]);

/// 번호를 세는 갈래. 비어 있으면 세지 않는다.
const NUMBERINGS: Codes<NumberKind> = Codes(&[
    (1, NumberKind::Figure),
    (2, NumberKind::Table),
    (3, NumberKind::Equation),
]);

/// 크기까지도 없는 머리면 `None`이고, 뒤쪽이 없으면 기본값이다. `caption`은 캡션의 목록 머리다.
pub fn read(data: &[u8], caption: Option<&[u8]>) -> Option<Frame> {
    let attributes = u32_at(data, ATTRIBUTES_AT)?;
    let as_character = AS_CHARACTER.is_set(attributes);
    let (width_area, height_area) = (WIDTH_AREA.of(attributes), HEIGHT_AREA.of(attributes));
    // 너비와 높이의 기준이 둘 다 비어(0, 종이) 있는데 글자처럼 취급하는 개체는 크기를 길이로 적은 것이다. 문서 2개의 개체 8개가 그렇고, 표는 칸 너비의 합, 도형은 자기 크기와 같다. 기준이 종이인 다른 개체는 도형의 크기가 비율대로다.
    let plain = as_character && width_area == 0 && height_area == 0;
    let extent = |value, area: Option<Area>| match area.filter(|_| !plain) {
        Some(area) => Extent::Share { area, share: value },
        None => Extent::Length(HwpUnit(value)),
    };
    let align = |bits: Bits| ALIGNS.read(bits.of(attributes)).unwrap_or_default();
    Some(Frame {
        width: extent(i32_at(data, WIDTH_AT)?, WIDTH_AREAS.read(width_area)),
        height: extent(i32_at(data, HEIGHT_AT)?, HEIGHT_AREAS.read(height_area)),
        margin: sides(data, MARGIN_AT),
        as_character,
        affects_line_spacing: AFFECTS_LINE_SPACING.is_set(attributes),
        wrap: WRAPS.read(WRAP.of(attributes)).unwrap_or_default(),
        flow: FLOWS.read(FLOW.of(attributes)).unwrap_or_default(),
        vertical: Position {
            area: VERTICAL_AREAS.read(VERTICAL_AREA.of(attributes)).unwrap_or_default(),
            align: align(VERTICAL_ALIGN),
            offset: length(data, VERTICAL_AT),
        },
        horizontal: Position {
            area: HORIZONTAL_AREAS
                .read(HORIZONTAL_AREA.of(attributes))
                .unwrap_or_default(),
            align: align(HORIZONTAL_ALIGN),
            offset: length(data, HORIZONTAL_AT),
        },
        numbering: NUMBERINGS.read(NUMBERED.of(attributes)),
        keep_in_page: KEEP_IN_PAGE.is_set(attributes),
        allow_overlap: ALLOW_OVERLAP.is_set(attributes),
        // 켠 것은 1이다. 옛 문서에는 다른 값이 남아 있기도 하다.
        keep_with_anchor: i32_at(data, KEEP_WITH_ANCHOR_AT) == Some(1),
        z_order: i32_at(data, Z_ORDER_AT).unwrap_or(0),
        caption: caption.map(read_caption),
        description: description(data),
        fixed_size: PROTECTED.is_set(attributes),
        locked: LOCKED.is_set(attributes),
    })
}

/// `name`은 파일에 적힌 차례의 컨트롤 이름이고 `id`는 개체의 고유 번호다. 캡션과 설명문은 따로 적는다.
pub fn write(frame: &Frame, name: [u8; 4], id: u32) -> Vec<u8> {
    let extent = |extent: Extent, areas: &Codes<Area>, length: u32| match extent {
        Extent::Length(value) => (value.0, length),
        Extent::Share { area, share } => (share, areas.code(area)),
    };
    let (width, width_area) = extent(frame.width, &WIDTH_AREAS, WIDTH_IS_LENGTH);
    let (height, height_area) = extent(frame.height, &HEIGHT_AREAS, HEIGHT_IS_LENGTH);
    let attributes = AS_CHARACTER.put(frame.as_character)
        | AFFECTS_LINE_SPACING.put(frame.affects_line_spacing)
        | VERTICAL_AREA.put(VERTICAL_AREAS.code(frame.vertical.area))
        | VERTICAL_ALIGN.put(ALIGNS.code(frame.vertical.align))
        | HORIZONTAL_AREA.put(HORIZONTAL_AREAS.code(frame.horizontal.area))
        | HORIZONTAL_ALIGN.put(ALIGNS.code(frame.horizontal.align))
        | KEEP_IN_PAGE.put(frame.keep_in_page)
        | ALLOW_OVERLAP.put(frame.allow_overlap)
        | WIDTH_AREA.put(width_area)
        | HEIGHT_AREA.put(height_area)
        | WRAP.put(WRAPS.code(frame.wrap))
        | FLOW.put(FLOWS.code(frame.flow))
        | NUMBERED.put(frame.numbering.map_or(0, |kind| NUMBERINGS.code(kind)))
        | HAS_CAPTION.put(frame.caption.is_some())
        | PROTECTED.put(frame.fixed_size)
        | LOCKED.put(frame.locked);
    let mut out = vec![0; LENGTH];
    set(&mut out, 0, &name);
    set(&mut out, ATTRIBUTES_AT, &attributes.to_le_bytes());
    for (at, value) in [
        (VERTICAL_AT, frame.vertical.offset.0),
        (HORIZONTAL_AT, frame.horizontal.offset.0),
        (WIDTH_AT, width),
        (HEIGHT_AT, height),
        (Z_ORDER_AT, frame.z_order),
        (KEEP_WITH_ANCHOR_AT, frame.keep_with_anchor.into()),
    ] {
        set(&mut out, at, &value.to_le_bytes());
    }
    set(&mut out, MARGIN_AT, &sides_bytes(frame.margin));
    set(&mut out, ID_AT, &id.to_le_bytes());
    out
}

/// 원본의 머리(`raw`)에서, 글자처럼 취급하던 개체를 떼어 놓을 때 비어 있던 크기의 기준을 길이라고 적은 것. 그대로 두면 같은 수가 종이의 비율이 된다.
pub fn with_lengths(raw: &[u8], now: &Frame) -> Vec<u8> {
    let mut out = raw.to_vec();
    let Some(attributes) = u32_at(raw, ATTRIBUTES_AT) else {
        return out;
    };
    let is_empty = WIDTH_AREA.of(attributes) == 0 && HEIGHT_AREA.of(attributes) == 0;
    if AS_CHARACTER.is_set(attributes) && !now.as_character && is_empty {
        let attributes = attributes | WIDTH_AREA.put(WIDTH_IS_LENGTH) | HEIGHT_AREA.put(HEIGHT_IS_LENGTH);
        set(&mut out, ATTRIBUTES_AT, &attributes.to_le_bytes());
    }
    out
}

fn description(data: &[u8]) -> String {
    let count = usize::from(u16_at(data, DESCRIPTION_AT).unwrap_or(0));
    let text = data.get(LENGTH..LENGTH + count * 2).unwrap_or_default();
    String::from_utf16_lossy(&units(text)).replace("\r\n", "\n")
}

/// 설명문을 바꾼 개체 컨트롤의 머리
pub fn with_description(mut header: Vec<u8>, text: &str) -> Vec<u8> {
    header.resize(DESCRIPTION_AT, 0);
    header.extend(string(&text.replace('\n', "\r\n")));
    header
}

/// 개체의 고유 번호
pub fn id(data: &[u8]) -> Option<u32> {
    u32_at(data, ID_AT)
}

/// 개체 속성에 캡션이 있다고 적혔는가
pub fn has_caption(data: &[u8]) -> bool {
    u32_at(data, ATTRIBUTES_AT).is_some_and(|attributes| HAS_CAPTION.is_set(attributes))
}

/// 속성의 위쪽 비트에는 뜻 없는 값이 남아 있기도 하다.
pub fn read_caption(header: &[u8]) -> Caption {
    let attributes = u32_at(header, CAPTION_AT).unwrap_or(0);
    Caption {
        side: SIDES.read(SIDE.of(attributes)).unwrap_or_default(),
        over_margin: OVER_MARGIN.is_set(attributes),
        width: length(header, CAPTION_WIDTH_AT),
        gap: short_length(header, CAPTION_GAP_AT),
        vertical_alignment: table::placed(header).2,
    }
}

/// 캡션의 목록 머리. 문단의 수는 비워 둔다. `object`는 캡션이 달린 개체의 너비다.
pub fn write_caption(caption: &Caption, object: HwpUnit) -> Vec<u8> {
    let attributes = SIDE.put(SIDES.code(caption.side)) | OVER_MARGIN.put(caption.over_margin);
    let mut out = vec![0; CAPTION_LENGTH];
    let text = (Default::default(), Default::default(), caption.vertical_alignment);
    table::put_placed(&mut out, text);
    set(&mut out, CAPTION_AT, &attributes.to_le_bytes());
    set(&mut out, CAPTION_WIDTH_AT, &caption.width.0.to_le_bytes());
    set(&mut out, CAPTION_GAP_AT, &short(caption.gap));
    set(&mut out, OBJECT_WIDTH_AT, &object.0.to_le_bytes());
    out
}

fn length(data: &[u8], at: usize) -> HwpUnit {
    HwpUnit(i32_at(data, at).unwrap_or(0))
}

/// 부호 있는 2바이트 길이
pub fn short_length(data: &[u8], at: usize) -> HwpUnit {
    HwpUnit(u16_at(data, at).unwrap_or(0).cast_signed().into())
}

/// 2바이트를 넘는 길이는 가장 가까운 값이 된다.
pub fn short(length: HwpUnit) -> [u8; 2] {
    let fitted = length.0.clamp(i16::MIN.into(), i16::MAX.into());
    (fitted as i16).to_le_bytes()
}

/// 왼쪽, 오른쪽, 위, 아래 차례의 2바이트 길이 넷
pub fn sides(data: &[u8], at: usize) -> Sides {
    Sides {
        left: short_length(data, at),
        right: short_length(data, at + 2),
        top: short_length(data, at + 4),
        bottom: short_length(data, at + 6),
    }
}

pub fn sides_bytes(sides: Sides) -> Vec<u8> {
    [sides.left, sides.right, sides.top, sides.bottom].map(short).concat()
}
