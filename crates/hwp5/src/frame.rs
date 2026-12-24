use crate::record::{i32_at, u16_at, u32_at};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    frame::{Align, Area, Caption, CaptionSide, Extent, Frame, Position, TextFlow, TextWrap},
    number::NumberKind,
    table::Sides,
};

/// 개체 컨트롤의 머리. 명세(표 69, 70)의 자리와 같지만 배치의 번호가 다르다. `caption`은 캡션의 목록 머리다. 크기까지도 없는 머리면 `None`이고, 뒤쪽이 없으면 기본값이다.
pub fn read(data: &[u8], caption: Option<&[u8]>) -> Option<Frame> {
    let attributes = u32_at(data, 4)?;
    let bit = |at: u32| attributes & 1 << at != 0;
    let bits = |at: u32, count: u32| attributes >> at & ((1 << count) - 1);
    let as_character = bit(0);
    let (width_base, height_base) = (bits(15, 3), bits(18, 2));
    // 너비와 높이의 기준이 둘 다 비어(0, 종이) 있는데 글자처럼 취급하는 개체는 크기를 길이로 적은 것이다. 문서 2개의 개체 8개가 그렇고, 표는 칸 너비의 합, 도형은 자기 크기와 같다. 기준이 종이인 다른 개체는 도형의 크기가 비율대로다.
    let plain = as_character && width_base == 0 && height_base == 0;
    let extent = |value, area: Option<Area>| match area.filter(|_| !plain) {
        Some(area) => Extent::Share { area, share: value },
        None => Extent::Length(HwpUnit(value)),
    };
    let width_area = match width_base {
        0 => Some(Area::Paper),
        1 => Some(Area::Page),
        2 => Some(Area::Column),
        3 => Some(Area::Paragraph),
        _ => None,
    };
    let height_area = match height_base {
        0 => Some(Area::Paper),
        1 => Some(Area::Page),
        _ => None,
    };
    Some(Frame {
        width: extent(i32_at(data, 16)?, width_area),
        height: extent(i32_at(data, 20)?, height_area),
        margin: sides(data, 28),
        as_character,
        affects_line_spacing: bit(2),
        // 명세는 자리 차지가 3, 글 뒤로가 4, 글 앞으로가 5라 하지만 한글은 1, 2, 3으로 적는다. 두 형식으로 저장한 개체 24,730개가 모두 그렇다.
        wrap: match bits(21, 3) {
            1 => TextWrap::TopAndBottom,
            2 => TextWrap::BehindText,
            3 => TextWrap::InFrontOfText,
            4 => TextWrap::Tight,
            5 => TextWrap::Through,
            _ => TextWrap::Square,
        },
        flow: match bits(24, 2) {
            1 => TextFlow::Left,
            2 => TextFlow::Right,
            3 => TextFlow::Larger,
            _ => TextFlow::Both,
        },
        vertical: Position {
            area: match bits(3, 2) {
                0 => Area::Paper,
                1 => Area::Page,
                _ => Area::Paragraph,
            },
            align: align(bits(5, 3)),
            offset: length(data, 8),
        },
        horizontal: Position {
            // 명세는 0도 쪽이라 하지만 한글은 HWPX에 종이로 적는다.
            area: match bits(8, 2) {
                0 => Area::Paper,
                1 => Area::Page,
                2 => Area::Column,
                _ => Area::Paragraph,
            },
            align: align(bits(10, 3)),
            offset: length(data, 12),
        },
        numbering: match bits(26, 3) {
            1 => Some(NumberKind::Figure),
            2 => Some(NumberKind::Table),
            3 => Some(NumberKind::Equation),
            _ => None,
        },
        keep_in_page: bit(13),
        allow_overlap: bit(14),
        // 켠 것은 1이다. 옛 문서에는 다른 값이 남아 있기도 하다.
        keep_with_anchor: i32_at(data, 40) == Some(1),
        z_order: i32_at(data, 24).unwrap_or(0),
        caption: caption.map(read_caption),
    })
}

/// 캡션의 속성은 8바이트짜리 목록 머리 뒤에 있다. 속성의 위쪽 비트에는 뜻 없는 값이 남아 있기도 하다.
fn read_caption(header: &[u8]) -> Caption {
    let attributes = u32_at(header, 8).unwrap_or(0);
    Caption {
        side: match attributes & 3 {
            0 => CaptionSide::Left,
            1 => CaptionSide::Right,
            2 => CaptionSide::Top,
            _ => CaptionSide::Bottom,
        },
        over_margin: attributes & 1 << 2 != 0,
        width: length(header, 12),
        gap: short_length(header, 16),
    }
}

pub fn align(code: u32) -> Align {
    match code {
        1 => Align::Center,
        2 => Align::End,
        3 => Align::Inside,
        4 => Align::Outside,
        _ => Align::Start,
    }
}

fn length(data: &[u8], at: usize) -> HwpUnit {
    HwpUnit(i32_at(data, at).unwrap_or(0))
}

/// 부호 있는 2바이트 길이
pub fn short_length(data: &[u8], at: usize) -> HwpUnit {
    HwpUnit(u16_at(data, at).unwrap_or(0).cast_signed().into())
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
