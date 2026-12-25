//! 글꼴과 글자 모양

use super::{Names, bit, border_fill::LINE_KINDS, color, color_or_black, color_or_none, color_text, name, value};
use crate::xml::{Attributes, Element, Writer};
use doocom_geom::color::Color;
use doocom_model::style::{
    BorderFillId, CharShape, FontFace, FontKind, LineKind, Outline, PerScript, Relief, Script, ScriptPosition, Shadow,
    Strike, Underline, UnderlinePlace,
};
use std::fmt::Display;

const FONT_KINDS: &Names<FontKind> = &[
    ("REP", FontKind::Unknown),
    ("TTF", FontKind::TrueType),
    ("HFT", FontKind::Hancom),
];

pub fn read_font(element: &Element) -> FontFace {
    let face = |e: &Element| -> (String, FontKind) {
        let name = e.attribute("face").unwrap_or_default();
        (name.into(), value(FONT_KINDS, e, "type").unwrap_or_default())
    };
    let (name, kind) = face(element);
    FontFace {
        name,
        kind,
        substitute: element.child("substFont").map(face),
    }
}

pub fn write_font(writer: &mut Writer, id: usize, font: &FontFace) {
    let kind = name(FONT_KINDS, &font.kind).unwrap_or("REP");
    let attributes: Attributes<'_> = &[("id", &id), ("face", &font.name), ("type", &kind), ("isEmbedded", &0)];
    let Some((face, kind)) = &font.substitute else {
        return writer.leaf("hh:font", attributes);
    };
    writer.element("hh:font", attributes, |writer| {
        let kind = name(FONT_KINDS, kind).unwrap_or("REP");
        writer.leaf(
            "hh:substFont",
            &[
                ("face", face),
                ("type", &kind),
                ("isEmbedded", &0),
                ("binaryItemIDRef", &""),
            ],
        );
    });
}

/// `Script::ALL`과 같은 순서의 속성 이름
const SCRIPT_ATTRIBUTES: [&str; 7] = ["hangul", "latin", "hanja", "japanese", "other", "symbol", "user"];

const _: () = assert!(SCRIPT_ATTRIBUTES.len() == Script::ALL.len());

const OUTLINES: &Names<Outline> = &[
    ("SOLID", Outline::Solid),
    ("DOT", Outline::Dot),
    ("THICK", Outline::Thick),
    ("DASH", Outline::Dash),
    ("DASH_DOT", Outline::DashDot),
    ("DASH_DOT_DOT", Outline::DashDotDot),
];

/// 차례가 명세의 강조점 번호다.
const EMPHASES: [&str; 13] = [
    "NONE",
    "DOT_ABOVE",
    "RING_ABOVE",
    "TILDE",
    "CARON",
    "SIDE",
    "COLON",
    "GRAVE_ACCENT",
    "ACUTE_ACCENT",
    "CIRCUMFLEX",
    "MACRON",
    "HOOK_ABOVE",
    "DOT_BELOW",
];

pub fn read(element: &Element) -> CharShape {
    let default = CharShape::default();
    let has = |name: &str| element.child(name).is_some();
    CharShape {
        font: per_script(element.child("fontRef"), default.font),
        size: element
            .attribute("height")
            .and_then(|v| v.parse().ok())
            .map_or(default.size, CharShape::size_from_file),
        ratio: per_script(element.child("ratio"), default.ratio),
        spacing: per_script(element.child("spacing"), default.spacing),
        relative_size: per_script(element.child("relSz"), default.relative_size),
        offset: per_script(element.child("offset"), default.offset),
        bold: has("bold"),
        italic: has("italic"),
        color: color_or_black(element, "textColor"),
        shade: element.attribute("shadeColor").and_then(color),
        underline: element.child("underline").and_then(underline),
        strike: element.child("strikeout").and_then(strike),
        outline: element.child("outline").and_then(|e| value(OUTLINES, e, "type")),
        shadow: element.child("shadow").and_then(shadow),
        relief: if has("emboss") {
            Some(Relief::Raised)
        } else {
            has("engrave").then_some(Relief::Sunken)
        },
        script_position: if has("supscript") {
            Some(ScriptPosition::Superscript)
        } else {
            has("subscript").then_some(ScriptPosition::Subscript)
        },
        emphasis: element
            .attribute("symMark")
            .and_then(|mark| EMPHASES.iter().position(|known| *known == mark))
            .map_or(0, |number| number as u8),
        font_space: element.flag("useFontSpace"),
        kerning: element.flag("useKerning"),
        border_fill: border_fill_id(element),
    }
}

/// 문서는 테두리를 1부터 세고 0으로 없음을 적는다.
pub fn border_fill_id(element: &Element) -> Option<BorderFillId> {
    match element.number("borderFillIDRef") {
        0 => None,
        id => Some(BorderFillId(id)),
    }
}

fn per_script<T: Copy + std::str::FromStr>(element: Option<&Element>, default: PerScript<T>) -> PerScript<T> {
    let mut out = default;
    for (slot, name) in SCRIPT_ATTRIBUTES.iter().enumerate() {
        if let Some(value) = element.and_then(|e| e.attribute(name)).and_then(|v| v.parse().ok()) {
            out.0[slot] = value;
        }
    }
    out
}

const UNDERLINE_PLACES: &Names<UnderlinePlace> = &[
    ("BOTTOM", UnderlinePlace::Below),
    ("CENTER", UnderlinePlace::Center),
    ("TOP", UnderlinePlace::Above),
];

/// 자리가 `NONE`이면 긋지 않은 것이다.
fn underline(element: &Element) -> Option<Underline> {
    Some(Underline {
        place: value(UNDERLINE_PLACES, element, "type")?,
        kind: value(LINE_KINDS, element, "shape").unwrap_or_default(),
        color: color_or_black(element, "color"),
    })
}

/// 한글은 긋지 않은 취소선을 `NONE`으로도 `3D`로도 적는다. 같은 문서의 HWP에서는 3D 계열의 네 모양이 모두 긋지 않은 것이다. 보통 문서의 글자 모양 넷 가운데 하나가 `3D`이고 화면에는 선이 없다.
fn strike(element: &Element) -> Option<Strike> {
    let kind = value(LINE_KINDS, element, "shape")?;
    let off = matches!(
        kind,
        LineKind::Thick3d | LineKind::Thick3dReversed | LineKind::Thin3d | LineKind::Thin3dReversed
    );
    (!off).then(|| Strike {
        kind,
        color: color_or_black(element, "color"),
    })
}

fn shadow(element: &Element) -> Option<Shadow> {
    Some(Shadow {
        continuous: match element.attribute("type") {
            Some("CONTINUOUS") => true,
            Some("DROP") => false,
            _ => return None,
        },
        x: element.number("offsetX"),
        y: element.number("offsetY"),
        color: color_or_black(element, "color"),
    })
}

pub fn write(writer: &mut Writer, id: usize, shape: &CharShape) {
    let emphasis = EMPHASES.get(usize::from(shape.emphasis)).unwrap_or(&EMPHASES[0]);
    let attributes: Attributes<'_> = &[
        ("id", &id),
        ("height", &shape.size.0),
        ("textColor", &color_text(shape.color)),
        ("shadeColor", &color_or_none(shape.shade)),
        ("useFontSpace", &bit(shape.font_space)),
        ("useKerning", &bit(shape.kerning)),
        ("symMark", emphasis),
        ("borderFillIDRef", &shape.border_fill.map_or(0, |id| id.0)),
    ];
    writer.element("hh:charPr", attributes, |writer| {
        write_per_script(writer, "hh:fontRef", &shape.font);
        write_per_script(writer, "hh:ratio", &shape.ratio);
        write_per_script(writer, "hh:spacing", &shape.spacing);
        write_per_script(writer, "hh:relSz", &shape.relative_size);
        write_per_script(writer, "hh:offset", &shape.offset);
        if shape.italic {
            writer.leaf("hh:italic", &[]);
        }
        if shape.bold {
            writer.leaf("hh:bold", &[]);
        }
        write_lines(writer, shape);
        match shape.relief {
            Some(Relief::Raised) => writer.leaf("hh:emboss", &[]),
            Some(Relief::Sunken) => writer.leaf("hh:engrave", &[]),
            None => {}
        }
        match shape.script_position {
            Some(ScriptPosition::Superscript) => writer.leaf("hh:supscript", &[]),
            Some(ScriptPosition::Subscript) => writer.leaf("hh:subscript", &[]),
            None => {}
        }
    });
}

fn write_per_script<T: Display>(writer: &mut Writer, name: &str, values: &PerScript<T>) {
    let attributes: [(&str, &dyn Display); 7] =
        std::array::from_fn(|slot| (SCRIPT_ATTRIBUTES[slot], &values.0[slot] as &dyn Display));
    writer.leaf(name, &attributes);
}

/// 밑줄·취소선·외곽선·그림자. 한글처럼 꺼진 것도 `NONE`으로 적는다.
fn write_lines(writer: &mut Writer, shape: &CharShape) {
    let line = |kind: LineKind| name(LINE_KINDS, &kind).unwrap_or("SOLID");
    let (place, kind, color) = shape.underline.map_or(("NONE", "SOLID", Color::BLACK), |underline| {
        let place = name(UNDERLINE_PLACES, &underline.place).unwrap_or("BOTTOM");
        (place, line(underline.kind), underline.color)
    });
    writer.leaf(
        "hh:underline",
        &[("type", &place), ("shape", &kind), ("color", &color_text(color))],
    );
    let (kind, color) = shape
        .strike
        .map_or(("NONE", Color::BLACK), |strike| (line(strike.kind), strike.color));
    writer.leaf("hh:strikeout", &[("shape", &kind), ("color", &color_text(color))]);
    let outline = shape
        .outline
        .map_or("NONE", |kind| name(OUTLINES, &kind).unwrap_or("SOLID"));
    writer.leaf("hh:outline", &[("type", &outline)]);
    // 꺼진 그림자에는 한글이 새 글자 모양에 적는 색과 거리를 둔다.
    let off = Shadow {
        continuous: false,
        x: 10,
        y: 10,
        color: Color {
            red: 0xC0,
            green: 0xC0,
            blue: 0xC0,
        },
    };
    let kind = match shape.shadow {
        None => "NONE",
        Some(shadow) if shadow.continuous => "CONTINUOUS",
        Some(_) => "DROP",
    };
    let shadow = shape.shadow.unwrap_or(off);
    writer.leaf(
        "hh:shadow",
        &[
            ("type", &kind),
            ("color", &color_text(shadow.color)),
            ("offsetX", &shadow.x),
            ("offsetY", &shadow.y),
        ],
    );
}
