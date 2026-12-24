use crate::{
    ReadError,
    xml::{Element, parse},
};
use doocom_geom::{color::Color, unit::HwpUnit};
use doocom_model::style::{
    Alignment, BreakUnit, CharShape, FontFace, LineSpacing, ParaShape, PerScript, Script, Styles,
};

/// 모양 번호의 상한. 깨진 번호 하나가 표를 끝없이 늘리지 못하게 한다.
const ID_LIMIT: usize = 1 << 20;

/// `Script::ALL`과 같은 순서의 속성 이름
const SCRIPT_ATTRIBUTES: [&str; 7] = ["hangul", "latin", "hanja", "japanese", "other", "symbol", "user"];
const FONT_LANGUAGES: [&str; 7] = ["HANGUL", "LATIN", "HANJA", "JAPANESE", "OTHER", "SYMBOL", "USER"];

pub fn read(text: &str, limit: &mut usize) -> Result<Styles, ReadError> {
    let head = parse("header.xml", text, limit)?;
    let mut styles = Styles::default();
    for element in head.descendants() {
        match element.name.as_str() {
            "fontface" => {
                let language = element.attribute("lang").unwrap_or_default();
                if let Some(slot) = FONT_LANGUAGES.iter().position(|known| *known == language) {
                    let names = element.elements().filter(|e| e.name == "font");
                    styles.fonts.0[slot] = names
                        .map(|font| FontFace {
                            name: font.attribute("face").unwrap_or_default().into(),
                        })
                        .collect();
                }
            }
            "charPr" => place(
                &mut styles.char_shapes,
                element,
                char_shape(element),
                char_shape_default,
            )?,
            "paraPr" => place(
                &mut styles.para_shapes,
                element,
                para_shape(element),
                para_shape_default,
            )?,
            _ => {}
        }
    }
    Ok(styles)
}

/// 본문은 차례가 아니라 `id`로 가리키므로 `id` 자리에 놓는다.
fn place<T>(table: &mut Vec<T>, element: &Element, value: T, filler: fn() -> T) -> Result<(), ReadError> {
    let id = element
        .attribute("id")
        .and_then(|id| id.parse::<usize>().ok())
        .unwrap_or(table.len());
    if id >= ID_LIMIT {
        return Err(ReadError::Damaged(format!("header.xml: 모양 번호 {id}가 너무 크다")));
    }
    while table.len() <= id {
        table.push(filler());
    }
    table[id] = value;
    Ok(())
}

fn char_shape_default() -> CharShape {
    CharShape {
        font: PerScript::default(),
        size: HwpUnit(1000),
        ratio: PerScript([100; 7]),
        spacing: PerScript::default(),
        relative_size: PerScript([100; 7]),
        offset: PerScript::default(),
        bold: false,
        italic: false,
        color: Color::BLACK,
    }
}

fn char_shape(element: &Element) -> CharShape {
    let default = char_shape_default();
    CharShape {
        font: per_script(element.child("fontRef"), default.font),
        size: element
            .attribute("height")
            .and_then(|v| v.parse().ok())
            .map_or(default.size, HwpUnit),
        ratio: per_script(element.child("ratio"), default.ratio),
        spacing: per_script(element.child("spacing"), default.spacing),
        relative_size: per_script(element.child("relSz"), default.relative_size),
        offset: per_script(element.child("offset"), default.offset),
        bold: element.child("bold").is_some(),
        italic: element.child("italic").is_some(),
        color: element.attribute("textColor").and_then(color).unwrap_or(default.color),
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

/// `#RRGGBB`. `none`이면 `None`이다.
fn color(text: &str) -> Option<Color> {
    let value = u32::from_str_radix(text.strip_prefix('#')?, 16).ok()?;
    let [_, red, green, blue] = value.to_be_bytes();
    Some(Color { red, green, blue })
}

fn para_shape_default() -> ParaShape {
    ParaShape {
        alignment: Alignment::Justify,
        indent: HwpUnit::ZERO,
        margin_left: HwpUnit::ZERO,
        margin_right: HwpUnit::ZERO,
        space_before: HwpUnit::ZERO,
        space_after: HwpUnit::ZERO,
        line_spacing: LineSpacing::Percent(160),
        hangul_break: BreakUnit::Word,
        condense: 0,
    }
}

/// 이 이름 공간을 아는 프로그램이 읽는 갈래에는 실제 길이가, 모르는 옛 프로그램이 읽는 갈래에는 두 배가 적힌다.
const REAL_LENGTH_CASE: &str = "http://www.hancom.co.kr/hwpml/2016/HwpUnitChar";

fn para_shape(element: &Element) -> ParaShape {
    let default = para_shape_default();
    let real = element
        .elements()
        .filter(|e| e.name == "switch")
        .flat_map(Element::elements)
        .find(|e| e.name == "case" && e.attribute("required-namespace") == Some(REAL_LENGTH_CASE));
    // 갈래가 없는 옛 문서의 길이도 두 배로 적혀 있다.
    let (holder, scale) = real.map_or((element, 2), |case| (case, 1));
    let length = |value: i32| HwpUnit(value / scale);
    let margin = |name: &str| {
        holder
            .child("margin")
            .and_then(|m| m.child(name))
            .map_or(HwpUnit::ZERO, |e| length(e.number("value")))
    };
    let line_spacing = holder.child("lineSpacing").map_or(default.line_spacing, |spacing| {
        let value: i32 = spacing.number("value");
        match spacing.attribute("type") {
            Some("FIXED") => LineSpacing::Fixed(length(value)),
            Some("BETWEEN_LINES") => LineSpacing::BetweenLines(length(value)),
            Some("AT_LEAST") => LineSpacing::AtLeast(length(value)),
            _ => LineSpacing::Percent(value),
        }
    });
    ParaShape {
        alignment: match element.child("align").and_then(|a| a.attribute("horizontal")) {
            Some("LEFT") => Alignment::Left,
            Some("RIGHT") => Alignment::Right,
            Some("CENTER") => Alignment::Center,
            Some("DISTRIBUTE") => Alignment::Distribute,
            Some("DISTRIBUTE_SPACE") => Alignment::DistributeWords,
            _ => Alignment::Justify,
        },
        indent: margin("intent"),
        margin_left: margin("left"),
        margin_right: margin("right"),
        space_before: margin("prev"),
        space_after: margin("next"),
        line_spacing,
        hangul_break: match element
            .child("breakSetting")
            .and_then(|b| b.attribute("breakNonLatinWord"))
        {
            // 이름과 반대다. 한글은 어절 단위를 BREAK_WORD로, 글자 단위를 KEEP_WORD로 적는다.
            Some("KEEP_WORD") => BreakUnit::Character,
            _ => BreakUnit::Word,
        },
        condense: element.number("condense"),
    }
}

const _: () = assert!(SCRIPT_ATTRIBUTES.len() == Script::ALL.len());
