//! 탭, 문단 번호, 글머리표

use super::{
    Names, bit,
    border_fill::{LINE_KINDS, ResourceNames, image, write_image},
    choose, measure, measure_text, name, value, write_lengths,
};
use crate::xml::{Attributes, Element, Writer};
use doocom_geom::unit::HwpUnit;
use doocom_model::style::{
    Bullet, CharShapeId, HeadAlignment, Numbering, NumberingLevel, ParaHead, TabAlignment, TabStop, TabStops,
    TextOffset,
};
use std::fmt::Display;

const TAB_ALIGNMENTS: &Names<TabAlignment> = &[
    ("LEFT", TabAlignment::Left),
    ("RIGHT", TabAlignment::Right),
    ("CENTER", TabAlignment::Center),
    ("DECIMAL", TabAlignment::Decimal),
];

const HEAD_ALIGNMENTS: &Names<HeadAlignment> = &[
    ("LEFT", HeadAlignment::Left),
    ("CENTER", HeadAlignment::Center),
    ("RIGHT", HeadAlignment::Right),
];

/// 값은 명세의 번호 꼴이다.
pub const NUMBER_KINDS: &Names<u8> = &[
    ("DIGIT", 0),
    ("CIRCLED_DIGIT", 1),
    ("ROMAN_CAPITAL", 2),
    ("ROMAN_SMALL", 3),
    ("LATIN_CAPITAL", 4),
    ("LATIN_SMALL", 5),
    ("CIRCLED_LATIN_CAPITAL", 6),
    ("CIRCLED_LATIN_SMALL", 7),
    ("HANGUL_SYLLABLE", 8),
    ("CIRCLED_HANGUL_SYLLABLE", 9),
    ("HANGUL_JAMO", 10),
    ("CIRCLED_HANGUL_JAMO", 11),
    ("HANGUL_PHONETIC", 12),
    ("IDEOGRAPH", 13),
    ("CIRCLED_IDEOGRAPH", 14),
    ("DECAGON_CIRCLE", 15),
    ("DECAGON_CIRCLE_HANJA", 16),
    ("SYMBOL", 0x80),
    ("USER_CHAR", 0x81),
    ("SYMBOL2", 0x82),
    ("IMAGE", 0x83),
    ("2DIGIT", 0x84),
];

/// 형식이 정한 번호 수준의 수
const LEVELS: usize = 10;

/// 글자 모양을 따로 정하지 않은 번호와 글머리표가 적는 번호
const NO_CHAR_SHAPE: u32 = u32::MAX;

/// 한글은 탭마다 갈래를 하나씩 만든다. 갈래가 없는 옛 문서의 자리는 두 배로 적혀 있다.
pub fn read_tabs(element: &Element) -> TabStops {
    let mut stops = vec![];
    for child in element.elements() {
        match child.name.as_str() {
            "tabItem" => stops.push(tab_stop(child, 2)),
            "switch" => {
                if let Some((chosen, scale)) = choose(child) {
                    let items = chosen.elements().filter(|e| e.name == "tabItem");
                    stops.extend(items.map(|item| tab_stop(item, scale)));
                }
            }
            _ => {}
        }
    }
    TabStops {
        stops,
        auto_left: element.flag("autoTabLeft"),
        auto_right: element.flag("autoTabRight"),
    }
}

fn tab_stop(element: &Element, scale: i32) -> TabStop {
    TabStop {
        position: measure(element.number("pos"), scale, element.attribute("unit")),
        alignment: value(TAB_ALIGNMENTS, element, "type").unwrap_or_default(),
        leader: value(LINE_KINDS, element, "leader"),
    }
}

pub fn write_tabs(writer: &mut Writer, id: usize, tabs: &TabStops) {
    let attributes: Attributes<'_> = &[
        ("id", &id),
        ("autoTabLeft", &bit(tabs.auto_left)),
        ("autoTabRight", &bit(tabs.auto_right)),
    ];
    if tabs.stops.is_empty() {
        return writer.leaf("hh:tabPr", attributes);
    }
    writer.element("hh:tabPr", attributes, |writer| {
        for stop in &tabs.stops {
            let kind = name(TAB_ALIGNMENTS, &stop.alignment).unwrap_or("LEFT");
            let leader = stop
                .leader
                .map_or("NONE", |leader| name(LINE_KINDS, &leader).unwrap_or("SOLID"));
            write_lengths(writer, |writer, scale| {
                let (position, unit) = measure_text(stop.position, scale);
                writer.leaf(
                    "hh:tabItem",
                    &[
                        ("pos", &position),
                        ("type", &kind),
                        ("leader", &leader),
                        ("unit", &unit),
                    ],
                );
            });
        }
    });
}

/// `level`은 1부터 센다. 없거나 틀리면 앞의 수준에 이어 놓는다.
pub fn read_numbering(element: &Element) -> Numbering {
    let mut levels: Vec<NumberingLevel> = vec![];
    for head in element.elements().filter(|e| e.name == "paraHead") {
        let at = match head.number::<usize>("level") {
            level @ 1..=LEVELS => level - 1,
            _ => levels.len(),
        };
        if at >= LEVELS {
            continue;
        }
        while levels.len() <= at {
            levels.push(NumberingLevel {
                head: ParaHead::default(),
                format: String::new(),
                start: 1,
            });
        }
        levels[at] = NumberingLevel {
            head: read_head(head),
            format: head.own_text(),
            start: head.attribute("start").and_then(|v| v.parse().ok()).unwrap_or(1),
        };
    }
    Numbering {
        start: element.number("start"),
        levels,
    }
}

pub fn write_numbering(writer: &mut Writer, id: usize, numbering: &Numbering) {
    writer.element("hh:numbering", &[("id", &id), ("start", &numbering.start)], |writer| {
        for (index, level) in numbering.levels.iter().take(LEVELS).enumerate() {
            // 꼴 번호의 맨 아래 비트가 HWP에서 체크할 수 있는지와 겹친다. 한글은 꼴 번호가 홀수면 1로 적는다.
            let checkable = level.head.number_kind & 1 != 0;
            write_head(
                writer,
                Some(level.start),
                index + 1,
                &level.head,
                checkable,
                &level.format,
            );
        }
    });
}

pub fn read_bullet(element: &Element, names: &ResourceNames) -> Bullet {
    let first = |name: &str| element.attribute(name).and_then(|text| text.chars().next());
    let picture = element.child("img").filter(|_| element.flag("useImage"));
    Bullet {
        head: element.child("paraHead").map(read_head).unwrap_or_default(),
        character: first("char").unwrap_or('\0'),
        image: picture.and_then(|picture| image(picture, names)),
        checked_character: first("checkedChar"),
    }
}

pub fn write_bullet(writer: &mut Writer, id: usize, bullet: &Bullet, names: &ResourceNames) {
    let mut attributes: Vec<(&str, &dyn Display)> = vec![("id", &id), ("char", &bullet.character)];
    if let Some(checked) = &bullet.checked_character {
        attributes.push(("checkedChar", checked));
    }
    let use_image = bit(bullet.image.is_some());
    attributes.push(("useImage", &use_image));
    writer.element("hh:bullet", &attributes, |writer| {
        if let Some(image) = bullet.image {
            write_image(writer, &names.name(image.resource), image, 0);
        }
        // 글머리표에는 수준이 없어서 한글은 0으로 적는다.
        write_head(writer, None, 0, &bullet.head, bullet.checked_character.is_some(), "");
    });
}

fn read_head(element: &Element) -> ParaHead {
    let default = ParaHead::default();
    let offset = element.attribute("textOffset").and_then(|v| v.parse().ok());
    ParaHead {
        alignment: value(HEAD_ALIGNMENTS, element, "align").unwrap_or_default(),
        number_kind: value(NUMBER_KINDS, element, "numFormat").unwrap_or_default(),
        own_width: element.flag("useInstWidth"),
        auto_indent: element.flag("autoIndent"),
        width_adjust: HwpUnit(element.number("widthAdjust")),
        text_offset: match (element.attribute("textOffsetType"), offset) {
            (_, None) => default.text_offset,
            (Some("HWPUNIT"), Some(length)) => TextOffset::Length(HwpUnit(length)),
            (_, Some(percent)) => TextOffset::Percent(percent),
        },
        char_shape: element
            .attribute("charPrIDRef")
            .and_then(|id| id.parse().ok())
            .filter(|id| *id != NO_CHAR_SHAPE)
            .map(CharShapeId),
    }
}

/// 글머리표에는 시작 번호가 없다.
fn write_head(writer: &mut Writer, start: Option<u32>, level: usize, head: &ParaHead, checkable: bool, format: &str) {
    let (offset_kind, offset) = match head.text_offset {
        TextOffset::Percent(percent) => ("PERCENT", percent),
        TextOffset::Length(length) => ("HWPUNIT", length.0),
    };
    let align = name(HEAD_ALIGNMENTS, &head.alignment).unwrap_or("LEFT");
    let number_kind = name(NUMBER_KINDS, &head.number_kind).unwrap_or("DIGIT");
    let char_shape = head.char_shape.map_or(NO_CHAR_SHAPE, |id| id.0);
    let (own_width, auto_indent, checkable) = (bit(head.own_width), bit(head.auto_indent), bit(checkable));
    let mut attributes: Vec<(&str, &dyn Display)> = vec![];
    if let Some(start) = &start {
        attributes.push(("start", start));
    }
    let rest: [(&str, &dyn Display); 10] = [
        ("level", &level),
        ("align", &align),
        ("useInstWidth", &own_width),
        ("autoIndent", &auto_indent),
        ("widthAdjust", &head.width_adjust.0),
        ("textOffsetType", &offset_kind),
        ("textOffset", &offset),
        ("numFormat", &number_kind),
        ("charPrIDRef", &char_shape),
        ("checkable", &checkable),
    ];
    attributes.extend(rest);
    if format.is_empty() {
        writer.leaf("hh:paraHead", &attributes);
    } else {
        writer.element("hh:paraHead", &attributes, |writer| writer.text(format));
    }
}
