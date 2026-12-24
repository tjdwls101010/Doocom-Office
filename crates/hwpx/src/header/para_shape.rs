//! 문단 모양

use super::{Names, bit, char_shape::border_fill_id, choose, measure, measure_text, name, value, write_lengths};
use crate::xml::{Attributes, Element, Writer};
use doocom_geom::unit::HwpUnit;
use doocom_model::style::{
    Alignment, BreakUnit, BulletId, Heading, LatinBreak, LineSpacing, Measure, NumberingId, ParaBorder, ParaShape,
    TabStopsId, VerticalAlignment, Wrap,
};

const ALIGNMENTS: &Names<Alignment> = &[
    ("JUSTIFY", Alignment::Justify),
    ("LEFT", Alignment::Left),
    ("RIGHT", Alignment::Right),
    ("CENTER", Alignment::Center),
    ("DISTRIBUTE", Alignment::Distribute),
    ("DISTRIBUTE_SPACE", Alignment::DistributeWords),
];

const VERTICAL_ALIGNMENTS: &Names<VerticalAlignment> = &[
    ("BASELINE", VerticalAlignment::Baseline),
    ("TOP", VerticalAlignment::Top),
    ("CENTER", VerticalAlignment::Center),
    ("BOTTOM", VerticalAlignment::Bottom),
];

/// 이름과 반대다. 한글은 어절 단위를 `BREAK_WORD`로, 글자 단위를 `KEEP_WORD`로 적는다.
const HANGUL_BREAKS: &Names<BreakUnit> = &[("BREAK_WORD", BreakUnit::Word), ("KEEP_WORD", BreakUnit::Character)];

/// 한글과 달리 이름 그대로다.
const LATIN_BREAKS: &Names<LatinBreak> = &[
    ("KEEP_WORD", LatinBreak::Word),
    ("HYPHENATION", LatinBreak::Hyphen),
    ("BREAK_WORD", LatinBreak::Character),
];

const WRAPS: &Names<Wrap> = &[
    ("BREAK", Wrap::Break),
    ("SQUEEZE", Wrap::Squeeze),
    ("KEEP", Wrap::Overflow),
];

/// 갈래로만 적을 수 있는 개요 수준의 시작. 옛 프로그램은 7수준(`level` 6)까지만 안다.
const FIRST_DEEP_LEVEL: u8 = 7;
const DEEP_LEVEL_CASE: &str = "http://www.hancom.co.kr/hwpml/2016/paragraph";

pub fn read(element: &Element) -> ParaShape {
    let switches = || element.elements().filter(|e| e.name == "switch");
    let lengths = switches()
        .filter_map(choose)
        .find(|(chosen, _)| chosen.child("margin").is_some() || chosen.child("lineSpacing").is_some());
    // 갈래가 없는 옛 문서의 길이도 두 배로 적혀 있다.
    let (holder, scale) = lengths.unwrap_or((element, 2));
    let length = |value: i32| HwpUnit(value / scale);
    let margin = |name: &str| {
        holder
            .child("margin")
            .and_then(|m| m.child(name))
            .map_or(Measure::ZERO, |e| {
                measure(e.number("value"), scale, e.attribute("unit"))
            })
    };
    let line_spacing = holder.child("lineSpacing").map_or(LineSpacing::default(), |spacing| {
        let value: i32 = spacing.number("value");
        match spacing.attribute("type") {
            Some("FIXED") => LineSpacing::Fixed(length(value)),
            Some("BETWEEN_LINES") => LineSpacing::BetweenLines(length(value)),
            Some("AT_LEAST") => LineSpacing::AtLeast(length(value)),
            _ => LineSpacing::Percent(value),
        }
    });
    // 깊은 수준은 새 프로그램의 갈래에만 있고, 옛 프로그램의 갈래에는 머리가 없다고 적혀 있다.
    let deep_heading = switches()
        .flat_map(Element::elements)
        .filter(|e| e.name == "case")
        .find_map(|case| case.child("heading"));
    let setting = element.child("breakSetting");
    let flag = |holder: Option<&Element>, name: &str| holder.is_some_and(|e| e.flag(name));
    let auto_spacing = element.child("autoSpacing");
    let align = element.child("align");
    ParaShape {
        alignment: align
            .and_then(|e| value(ALIGNMENTS, e, "horizontal"))
            .unwrap_or_default(),
        indent: margin("intent"),
        margin_left: margin("left"),
        margin_right: margin("right"),
        space_before: margin("prev"),
        space_after: margin("next"),
        line_spacing,
        hangul_break: setting
            .and_then(|e| value(HANGUL_BREAKS, e, "breakNonLatinWord"))
            .unwrap_or_default(),
        latin_break: setting
            .and_then(|e| value(LATIN_BREAKS, e, "breakLatinWord"))
            .unwrap_or_default(),
        condense: element.number("condense"),
        vertical_alignment: align
            .and_then(|e| value(VERTICAL_ALIGNMENTS, e, "vertical"))
            .unwrap_or_default(),
        font_line_height: element.flag("fontLineHeight"),
        snap_to_grid: element.flag("snapToGrid"),
        wrap: setting.and_then(|e| value(WRAPS, e, "lineWrap")).unwrap_or_default(),
        space_hangul_latin: flag(auto_spacing, "eAsianEng"),
        space_hangul_digit: flag(auto_spacing, "eAsianNum"),
        widow_orphan: flag(setting, "widowOrphan"),
        keep_with_next: flag(setting, "keepWithNext"),
        keep_lines: flag(setting, "keepLines"),
        page_break_before: flag(setting, "pageBreakBefore"),
        heading: deep_heading
            .or_else(|| element.child("heading"))
            .map(heading)
            .unwrap_or_default(),
        tab_stops: TabStopsId(element.number("tabPrIDRef")),
        border: element.child("border").map(border).unwrap_or_default(),
    }
}

fn heading(element: &Element) -> Heading {
    let level = element.number("level");
    match element.attribute("type") {
        Some("OUTLINE") => Heading::Outline { level },
        Some("NUMBER") => Heading::Number {
            numbering: NumberingId(element.number("idRef")),
            level,
        },
        Some("BULLET") => Heading::Bullet {
            bullet: BulletId(element.number("idRef")),
            level,
        },
        _ => Heading::None,
    }
}

/// 테두리까지의 거리는 여백과 달리 갈래 밖에 실제 길이로 적힌다.
fn border(element: &Element) -> ParaBorder {
    let offset = |name: &str| HwpUnit(element.number(name));
    ParaBorder {
        fill: border_fill_id(element),
        left: offset("offsetLeft"),
        right: offset("offsetRight"),
        top: offset("offsetTop"),
        bottom: offset("offsetBottom"),
        connect: element.flag("connect"),
        ignore_margin: element.flag("ignoreMargin"),
    }
}

pub fn write(writer: &mut Writer, id: usize, shape: &ParaShape) {
    let attributes: Attributes<'_> = &[
        ("id", &id),
        ("tabPrIDRef", &shape.tab_stops.0),
        ("condense", &shape.condense),
        ("fontLineHeight", &bit(shape.font_line_height)),
        ("snapToGrid", &bit(shape.snap_to_grid)),
        ("suppressLineNumbers", &0),
        ("checked", &0),
    ];
    writer.element("hh:paraPr", attributes, |writer| {
        let horizontal = name(ALIGNMENTS, &shape.alignment).unwrap_or("JUSTIFY");
        let vertical = name(VERTICAL_ALIGNMENTS, &shape.vertical_alignment).unwrap_or("BASELINE");
        writer.leaf("hh:align", &[("horizontal", &horizontal), ("vertical", &vertical)]);
        write_heading(writer, shape.heading);
        write_break_setting(writer, shape);
        writer.leaf(
            "hh:autoSpacing",
            &[
                ("eAsianEng", &bit(shape.space_hangul_latin)),
                ("eAsianNum", &bit(shape.space_hangul_digit)),
            ],
        );
        write_lengths(writer, |writer, scale| write_margin(writer, shape, scale));
        let border = &shape.border;
        writer.leaf(
            "hh:border",
            &[
                ("borderFillIDRef", &border.fill.map_or(0, |id| id.0)),
                ("offsetLeft", &border.left.0),
                ("offsetRight", &border.right.0),
                ("offsetTop", &border.top.0),
                ("offsetBottom", &border.bottom.0),
                ("connect", &bit(border.connect)),
                ("ignoreMargin", &bit(border.ignore_margin)),
            ],
        );
    });
}

fn write_heading(writer: &mut Writer, heading: Heading) {
    let (kind, id, level) = match heading {
        Heading::None => ("NONE", 0, 0),
        Heading::Outline { level } => ("OUTLINE", 0, level),
        Heading::Number { numbering, level } => ("NUMBER", numbering.0, level),
        Heading::Bullet { bullet, level } => ("BULLET", bullet.0, level),
    };
    let leaf = |writer: &mut Writer, kind: &str, id: u32, level: u8| {
        writer.leaf("hh:heading", &[("type", &kind), ("idRef", &id), ("level", &level)]);
    };
    if level < FIRST_DEEP_LEVEL {
        return leaf(writer, kind, id, level);
    }
    writer.element("hp:switch", &[], |writer| {
        let case: Attributes<'_> = &[("hp:required-namespace", &DEEP_LEVEL_CASE)];
        writer.element("hp:case", case, |writer| leaf(writer, kind, id, level));
        writer.element("hp:default", &[], |writer| leaf(writer, "NONE", 0, 0));
    });
}

fn write_break_setting(writer: &mut Writer, shape: &ParaShape) {
    let latin = name(LATIN_BREAKS, &shape.latin_break).unwrap_or("KEEP_WORD");
    let hangul = name(HANGUL_BREAKS, &shape.hangul_break).unwrap_or("BREAK_WORD");
    let wrap = name(WRAPS, &shape.wrap).unwrap_or("BREAK");
    writer.leaf(
        "hh:breakSetting",
        &[
            ("breakLatinWord", &latin),
            ("breakNonLatinWord", &hangul),
            ("widowOrphan", &bit(shape.widow_orphan)),
            ("keepWithNext", &bit(shape.keep_with_next)),
            ("keepLines", &bit(shape.keep_lines)),
            ("pageBreakBefore", &bit(shape.page_break_before)),
            ("lineWrap", &wrap),
        ],
    );
}

fn write_margin(writer: &mut Writer, shape: &ParaShape, scale: i32) {
    let scaled = |length: HwpUnit| length.0.saturating_mul(scale);
    writer.element("hh:margin", &[], |writer| {
        for (tag, length) in [
            ("hc:intent", shape.indent),
            ("hc:left", shape.margin_left),
            ("hc:right", shape.margin_right),
            ("hc:prev", shape.space_before),
            ("hc:next", shape.space_after),
        ] {
            let (value, unit) = measure_text(length, scale);
            writer.leaf(tag, &[("value", &value), ("unit", &unit)]);
        }
    });
    let (kind, value) = match shape.line_spacing {
        LineSpacing::Percent(percent) => ("PERCENT", percent),
        LineSpacing::Fixed(length) => ("FIXED", scaled(length)),
        LineSpacing::BetweenLines(length) => ("BETWEEN_LINES", scaled(length)),
        LineSpacing::AtLeast(length) => ("AT_LEAST", scaled(length)),
    };
    writer.leaf(
        "hh:lineSpacing",
        &[("type", &kind), ("value", &value), ("unit", &"HWPUNIT")],
    );
}
