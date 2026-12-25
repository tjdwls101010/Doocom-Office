//! 개체의 크기와 자리, 바깥 여백, 캡션

use crate::{
    header::{Names, bit, value},
    shape,
    shell::{Pairs, Shell, named},
    sub_list::{self, TextFrame},
    xml::{Attributes, Element, with_attribute, wrapped},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    frame::{Align, Area, Caption, CaptionSide, Extent, Frame, Position, TextFlow, TextWrap},
    number::NumberKind,
    paragraph::{Control, ListRole},
    table::Sides,
};
use std::ops::Range;

/// 크기를 길이로 적었다는 이름
const LENGTH: &str = "ABSOLUTE";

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

const HORIZONTAL_ALIGNS: &Names<Align> = &[
    ("LEFT", Align::Start),
    ("CENTER", Align::Center),
    ("RIGHT", Align::End),
    ("INSIDE", Align::Inside),
    ("OUTSIDE", Align::Outside),
];

const VERTICAL_ALIGNS: &Names<Align> = &[
    ("TOP", Align::Start),
    ("CENTER", Align::Center),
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

/// 너비와 높이의 기준이 모두 종이인가. 이런 개체를 글자처럼 취급하면 크기를 길이로 적은 것이다. HWP에서 기준을 비운 개체와 같다(`issue8733/original`의 표 13개가 두 형식에서 그렇다).
fn is_on_paper(size: &Element) -> bool {
    let paper = |base: &str| value(AREAS, size, base) == Some(Area::Paper);
    paper("widthRelTo") && paper("heightRelTo")
}

/// 글자처럼 취급하던 개체를 떼어 놓으면, 길이로 읽은 크기가 종이의 비율이 되지 않게 고쳐 적을 자리와 새 태그. `xml`은 `raw`를 읽은 글이다.
pub fn length_edit(raw: &Element, xml: &str, now: &Control) -> Option<(Range<usize>, String)> {
    let size = raw.child("sz")?;
    let was_character = raw.child("pos").is_some_and(|place| place.flag("treatAsChar"));
    let is_character = now.frame.as_deref()?.as_character;
    (was_character && !is_character && is_on_paper(size)).then(|| {
        let tag = with_attribute(&xml[size.open.clone()], "widthRelTo", LENGTH);
        (size.open.clone(), with_attribute(&tag, "heightRelTo", LENGTH))
    })
}

/// 개체 요소. 크기가 없으면 `None`이다. 묶음 안의 개체가 그렇다.
pub fn read(element: &Element) -> Option<Frame> {
    let size = element.child("sz")?;
    let place = element.child("pos");
    let flag = |name: &str| place.is_some_and(|place| place.flag(name));
    let plain = flag("treatAsChar") && is_on_paper(size);
    let extent = |areas: &Names<Area>, length: &str, base: &str| match value(areas, size, base).filter(|_| !plain) {
        Some(area) => Extent::Share {
            area,
            share: size.length(length).0,
        },
        None => Extent::Length(size.length(length)),
    };
    let position = |areas: &Names<Area>, area: &str, aligns: &Names<Align>, align: &str, offset: &str| {
        place.map_or(Position::default(), |place| Position {
            area: value(areas, place, area).unwrap_or_default(),
            align: value(aligns, place, align).unwrap_or_default(),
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
        horizontal: position(AREAS, "horzRelTo", HORIZONTAL_ALIGNS, "horzAlign", "horzOffset"),
        vertical: position(VERTICAL_AREAS, "vertRelTo", VERTICAL_ALIGNS, "vertAlign", "vertOffset"),
        keep_in_page: flag("flowWithText"),
        allow_overlap: flag("allowOverlap"),
        keep_with_anchor: flag("holdAnchorAndSO"),
        z_order: element.number("zOrder"),
        numbering: value(NUMBERINGS, element, "numberingType"),
        caption: element.child("caption").map(caption),
        description: element.child("shapeComment").map(description).unwrap_or_default(),
        fixed_size: size.flag("protect"),
        locked: element.flag("lock"),
    })
}

fn description(element: &Element) -> String {
    element.own_text().replace("\r\n", "\n").replace('\r', "\n")
}

fn caption(element: &Element) -> Caption {
    Caption {
        side: value(CAPTION_SIDES, element, "side").unwrap_or_default(),
        width: element.length("width"),
        gap: element.length("gap"),
        over_margin: element.flag("fullSz"),
        vertical_alignment: sub_list::read(element.child("subList")).alignment,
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

/// 모든 개체 요소가 맨 앞에 갖는 속성. 묶음 안의 개체에는 틀이 없고 한글은 정해진 값을 적는다. 그때의 번호 갈래가 `usual`이다.
pub fn attributes(frame: Option<&Frame>, id: u32, usual: &'static str) -> Pairs {
    let counted = frame.map_or(usual, |own| {
        own.numbering.map_or("NONE", |kind| named(NUMBERINGS, &kind, "NONE"))
    });
    let wrap = frame.map_or(TextWrap::TopAndBottom, |own| own.wrap);
    let flow = frame.map_or(TextFlow::Both, |own| own.flow);
    vec![
        ("id", id.to_string()),
        ("zOrder", frame.map_or(0, |own| own.z_order).to_string()),
        ("numberingType", counted.into()),
        ("textWrap", named(WRAPS, &wrap, "SQUARE").into()),
        ("textFlow", named(FLOWS, &flow, "BOTH_SIDES").into()),
        ("lock", bit(frame.is_some_and(|own| own.locked)).to_string()),
        ("dropcapstyle", "None".into()),
    ]
}

/// 크기, 자리, 바깥 여백, 설명문의 요소
pub fn write_place(shell: &mut Shell, frame: &Frame) {
    let extent = |extent: Extent, areas: &Names<Area>| match extent {
        Extent::Length(length) => (wrapped(length), LENGTH),
        Extent::Share { area, share } => (wrapped(HwpUnit(share)), named(areas, &area, LENGTH)),
    };
    let (width, width_base) = extent(frame.width, AREAS);
    let (height, height_base) = extent(frame.height, HEIGHT_AREAS);
    let size: Attributes<'_> = &[
        ("width", &width),
        ("widthRelTo", &width_base),
        ("height", &height),
        ("heightRelTo", &height_base),
        ("protect", &bit(frame.fixed_size)),
    ];
    shell.leaf("hp:sz", size);
    let (vertical, horizontal) = (frame.vertical, frame.horizontal);
    let place: Attributes<'_> = &[
        ("treatAsChar", &bit(frame.as_character)),
        ("affectLSpacing", &bit(frame.affects_line_spacing)),
        ("flowWithText", &bit(frame.keep_in_page)),
        ("allowOverlap", &bit(frame.allow_overlap)),
        ("holdAnchorAndSO", &bit(frame.keep_with_anchor)),
        ("vertRelTo", &named(VERTICAL_AREAS, &vertical.area, "PARA")),
        ("horzRelTo", &named(AREAS, &horizontal.area, "PARA")),
        ("vertAlign", &named(VERTICAL_ALIGNS, &vertical.align, "TOP")),
        ("horzAlign", &named(HORIZONTAL_ALIGNS, &horizontal.align, "LEFT")),
        ("vertOffset", &wrapped(vertical.offset)),
        ("horzOffset", &wrapped(horizontal.offset)),
    ];
    shell.leaf("hp:pos", place);
    write_sides(shell, "hp:outMargin", frame.margin);
    if !frame.description.is_empty() {
        shell.element("hp:shapeComment", &[], |shell| {
            shell.writer.text(&frame.description);
        });
    }
}

/// 캡션은 있을 때만 적는다. `nth`번째 캡션 글을 쓴다.
pub fn write_caption(shell: &mut Shell, frame: &Frame, nth: usize) {
    let Some(caption) = frame.caption else { return };
    let along = matches!(caption.side, CaptionSide::Top | CaptionSide::Bottom);
    let last_width = match frame.width {
        Extent::Length(width) if along => width,
        _ => caption.width,
    };
    let attributes: Attributes<'_> = &[
        ("side", &named(CAPTION_SIDES, &caption.side, "LEFT")),
        ("fullSz", &bit(caption.over_margin)),
        ("width", &wrapped(caption.width)),
        ("gap", &caption.gap.0),
        ("lastWidth", &wrapped(last_width)),
    ];
    let captions = shell.lists.iter().filter(|list| list.role == ListRole::Caption).count();
    // 차트는 두 갈래에 같은 캡션을 적는데, 글이 하나뿐이면 함께 쓴다.
    let list = shell.list_of(ListRole::Caption, nth.min(captions.saturating_sub(1)));
    let text = TextFrame {
        alignment: caption.vertical_alignment,
        ..TextFrame::default()
    };
    shell.element("hp:caption", attributes, |shell| shell.list(text, list));
}

pub fn write_sides(shell: &mut Shell, tag: &str, sides: Sides) {
    let attributes: Attributes<'_> = &[
        ("left", &wrapped(sides.left)),
        ("right", &wrapped(sides.right)),
        ("top", &wrapped(sides.top)),
        ("bottom", &wrapped(sides.bottom)),
    ];
    shell.leaf(tag, attributes);
}

/// 개체 요소에 적혔지만 모델에 담지 않는 것. 원본에는 남지만 다른 형식으로는 옮기지 못한다.
pub fn unmodeled(element: &Element) -> Vec<&'static str> {
    let tag = element.child("metaTag").map(Element::own_text);
    // 한글은 이름이 없는 메타태그를 이렇게 적는다.
    let is_tagged = tag.is_some_and(|own| !own.is_empty() && own != r#"{"name":""}"#);
    let unknown = element.child("parameterset").is_some() && shape::link(element).is_none();
    let found = (is_tagged || unknown).then_some("개체의 매개변수와 메타태그");
    let caption = element.child("caption").and_then(sub_list::unmodeled);
    found.into_iter().chain(caption).collect()
}

/// 묶음 안의 개체에 적힌 설명문. 틀이 없어 모델에 자리가 없다. "사각형입니다."처럼 한글이 저절로 적는 것은 사용자의 글이 아니다.
pub fn inner_description(element: &Element) -> Option<&'static str> {
    let own = element.child("shapeComment").map(description)?;
    (!own.is_empty() && !own.contains("입니다.")).then_some("묶음 안 개체의 설명문")
}
