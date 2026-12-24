use crate::{
    header::{Names, value},
    xml::Element,
};
use doocom_model::{
    frame::{Align, Area, Caption, CaptionSide, Extent, Frame, Position, TextFlow, TextWrap},
    number::NumberKind,
    table::Sides,
};

/// 없는 이름(`ABSOLUTE`와, 다른 프로그램이 적은 `AT_LEAST`)이면 크기를 길이로 적은 것이다.
const AREAS: &Names<Area> = &[
    ("PAPER", Area::Paper),
    ("PAGE", Area::Page),
    ("COLUMN", Area::Column),
    ("PARA", Area::Paragraph),
];

/// 높이와 세로 자리의 기준에 단은 없다.
const VERTICAL_AREAS: &Names<Area> = &[("PAPER", Area::Paper), ("PAGE", Area::Page), ("PARA", Area::Paragraph)];

const HEIGHT_AREAS: &Names<Area> = &[("PAPER", Area::Paper), ("PAGE", Area::Page)];

/// 가로와 세로가 함께 쓴다.
pub const ALIGNS: &Names<Align> = &[
    ("LEFT", Align::Start),
    ("TOP", Align::Start),
    ("CENTER", Align::Center),
    ("RIGHT", Align::End),
    ("BOTTOM", Align::End),
    ("INSIDE", Align::Inside),
    ("OUTSIDE", Align::Outside),
];

const WRAPS: &Names<TextWrap> = &[
    ("SQUARE", TextWrap::Square),
    ("TOP_AND_BOTTOM", TextWrap::TopAndBottom),
    ("BEHIND_TEXT", TextWrap::BehindText),
    ("IN_FRONT_OF_TEXT", TextWrap::InFrontOfText),
    ("TIGHT", TextWrap::Tight),
    ("THROUGH", TextWrap::Through),
];

const FLOWS: &Names<TextFlow> = &[
    ("BOTH_SIDES", TextFlow::Both),
    ("LEFT_ONLY", TextFlow::Left),
    ("RIGHT_ONLY", TextFlow::Right),
    ("LARGEST_ONLY", TextFlow::Larger),
];

/// 없거나 `NONE`이면 번호를 세지 않는다.
const NUMBERINGS: &Names<NumberKind> = &[
    ("PICTURE", NumberKind::Figure),
    ("TABLE", NumberKind::Table),
    ("EQUATION", NumberKind::Equation),
];

const CAPTION_SIDES: &Names<CaptionSide> = &[
    ("LEFT", CaptionSide::Left),
    ("RIGHT", CaptionSide::Right),
    ("TOP", CaptionSide::Top),
    ("BOTTOM", CaptionSide::Bottom),
];

/// 개체 요소. 크기가 없으면 `None`이다. 묶음 안의 개체가 그렇다.
pub fn read(element: &Element) -> Option<Frame> {
    let size = element.child("sz")?;
    let place = element.child("pos");
    let flag = |name: &str| place.is_some_and(|place| place.flag(name));
    // 너비와 높이의 기준이 모두 종이인, 글자처럼 취급한 개체는 크기를 길이로 적은 것이다. HWP에서 기준을 비운 개체와 같다(`issue8733/original`의 표 13개가 두 형식에서 그렇다).
    let paper = |base: &str| value(AREAS, size, base) == Some(Area::Paper);
    let plain = flag("treatAsChar") && paper("widthRelTo") && paper("heightRelTo");
    let extent = |areas: &Names<Area>, length: &str, base: &str| match value(areas, size, base).filter(|_| !plain) {
        Some(area) => Extent::Share {
            area,
            share: size.length(length).0,
        },
        None => Extent::Length(size.length(length)),
    };
    let position = |areas: &Names<Area>, area: &str, align: &str, offset: &str| {
        place.map_or(Position::default(), |place| Position {
            area: value(areas, place, area).unwrap_or_default(),
            align: value(ALIGNS, place, align).unwrap_or_default(),
            offset: place.length(offset),
        })
    };
    Some(Frame {
        width: extent(AREAS, "width", "widthRelTo"),
        height: extent(HEIGHT_AREAS, "height", "heightRelTo"),
        margin: element.child("outMargin").map(sides).unwrap_or_default(),
        as_character: flag("treatAsChar"),
        affects_line_spacing: flag("affectLSpacing"),
        wrap: value(WRAPS, element, "textWrap").unwrap_or_default(),
        flow: value(FLOWS, element, "textFlow").unwrap_or_default(),
        horizontal: position(AREAS, "horzRelTo", "horzAlign", "horzOffset"),
        vertical: position(VERTICAL_AREAS, "vertRelTo", "vertAlign", "vertOffset"),
        keep_in_page: flag("flowWithText"),
        allow_overlap: flag("allowOverlap"),
        keep_with_anchor: flag("holdAnchorAndSO"),
        z_order: element.number("zOrder"),
        numbering: value(NUMBERINGS, element, "numberingType"),
        caption: element.child("caption").map(caption),
    })
}

fn caption(element: &Element) -> Caption {
    Caption {
        side: value(CAPTION_SIDES, element, "side").unwrap_or_default(),
        width: element.length("width"),
        gap: element.length("gap"),
        over_margin: element.flag("fullSz"),
    }
}

pub fn sides(element: &Element) -> Sides {
    Sides {
        left: element.length("left"),
        right: element.length("right"),
        top: element.length("top"),
        bottom: element.length("bottom"),
    }
}
