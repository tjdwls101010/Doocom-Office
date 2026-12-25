//! `Contents/header.xml`의 모양 표. 표마다 읽기와 쓰기를 나란히 둔다.

mod border_fill;
mod char_shape;
mod list;
mod para_shape;
mod rewrite;
mod settings;

pub use border_fill::{
    LINE_KINDS, ResourceNames, alpha, border, fill, image, width_text, write_border, write_fill, write_image,
};
pub use list::NUMBER_KINDS;
pub use rewrite::{Unlisted, rewrite, unlisted};
pub use settings::read as read_settings;

use crate::{
    ReadError,
    xml::{Attributes, ELEMENT_LIMIT, Element, Writer, parse},
};
use doocom_geom::{color::Color, unit::HwpUnit};
use doocom_model::{
    document_setup::DocumentSetup,
    style::{
        BorderFill, Bullet, CharShape, CharShapeId, FontFace, FromOne, Measure, NamedStyle, Numbering, ParaShape,
        ParaShapeId, StyleId, StyleKind, Styles, TabStops,
    },
};
use std::borrow::Cow;

/// 모양 번호의 상한. 깨진 번호 하나가 표를 끝없이 늘리지 못하게 한다. 한글은 이 번호를 HWP에 2바이트로 적으므로 그보다 클 수 없다.
const ID_LIMIT: usize = 1 << 16;

const FONT_LANGUAGES: [&str; 7] = ["HANGUL", "LATIN", "HANJA", "JAPANESE", "OTHER", "SYMBOL", "USER"];

/// 모양 표가 든 `header.xml`의 글을 읽는다. 그림의 목록이 없으므로 `image3`을 3번 그림으로 본다.
pub fn read_styles(text: &str) -> Result<Styles, ReadError> {
    let mut limit = ELEMENT_LIMIT;
    read(text, &ResourceNames::Numbered, &mut limit)
}

pub fn read(text: &str, names: &ResourceNames, limit: &mut usize) -> Result<Styles, ReadError> {
    read_tables(&parse("header.xml", text, limit)?, names)
}

/// 뿌리 `head`에 든 모양 표
pub fn read_tables(head: &Element, names: &ResourceNames) -> Result<Styles, ReadError> {
    let mut styles = Styles::default();
    for table in head.descendants() {
        match table.name.as_str() {
            "fontface" => {
                let language = table.attribute("lang").unwrap_or_default();
                if let Some(slot) = FONT_LANGUAGES.iter().position(|known| *known == language) {
                    styles.fonts.0[slot] = entries(table, "font", char_shape::read_font, FontFace::default)?;
                }
            }
            "charProperties" => {
                styles.char_shapes = entries(table, "charPr", char_shape::read, CharShape::default)?;
            }
            "paraProperties" => {
                styles.para_shapes = entries(table, "paraPr", para_shape::read, ParaShape::default)?;
            }
            "borderFills" => {
                styles.border_fills = from_one(entries(
                    table,
                    "borderFill",
                    |e| border_fill::read(e, names),
                    BorderFill::default,
                )?);
            }
            "tabProperties" => styles.tab_stops = entries(table, "tabPr", list::read_tabs, TabStops::default)?,
            "numberings" => {
                styles.numberings = from_one(entries(table, "numbering", list::read_numbering, Numbering::default)?);
            }
            "bullets" => {
                styles.bullets = from_one(entries(
                    table,
                    "bullet",
                    |e| list::read_bullet(e, names),
                    Bullet::default,
                )?);
            }
            "styles" => styles.named = entries(table, "style", read_named, NamedStyle::default)?,
            _ => {}
        }
    }
    Ok(styles)
}

/// 본문은 차례가 아니라 `id`로 가리키므로 `id` 자리에 놓는다.
fn entries<T>(
    table: &Element,
    name: &str,
    read: impl Fn(&Element) -> T,
    filler: fn() -> T,
) -> Result<Vec<T>, ReadError> {
    let mut out = vec![];
    for element in table.elements().filter(|element| element.name == name) {
        let id = element
            .attribute("id")
            .and_then(|id| id.parse::<usize>().ok())
            .unwrap_or(out.len());
        if id >= ID_LIMIT {
            return Err(ReadError::Damaged(format!("header.xml: 모양 번호 {id}가 너무 크다")));
        }
        while out.len() <= id {
            out.push(filler());
        }
        out[id] = read(element);
    }
    Ok(out)
}

/// `id` 자리에 놓은 표에서 아무도 가리키지 않는 0번을 뺀다.
fn from_one<T>(mut table: Vec<T>) -> FromOne<T> {
    if !table.is_empty() {
        table.remove(0);
    }
    table.into()
}

/// 구역 하나인 문서의 `header.xml`
pub fn write_styles(styles: &Styles) -> String {
    write(styles, &DocumentSetup::default(), 1)
}

/// 한글이 저장한 hwpx에는 0번 테두리가 없다. 테두리가 없는 모양도 보이지 않는 테두리를 가리킨다.
fn with_explicit_borders(styles: &Styles) -> Cow<'_, Styles> {
    let Some(none) = styles.no_border() else {
        return Cow::Borrowed(styles);
    };
    let mut styles = styles.clone();
    for shape in &mut styles.char_shapes {
        shape.border_fill = shape.border_fill.or(Some(none));
    }
    for shape in &mut styles.para_shapes {
        shape.border.fill = shape.border.fill.or(Some(none));
    }
    Cow::Owned(styles)
}

/// 모양 표도 `setup`도 아닌 설정에는 한글이 새 문서에 적는 값을 쓴다.
pub fn write(styles: &Styles, setup: &DocumentSetup, sections: usize) -> String {
    let styles = &*with_explicit_borders(styles);
    let mut writer = Writer {
        out: r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?>"#.into(),
    };
    let head: Attributes<'_> = &[
        ("xmlns:hh", &"http://www.hancom.co.kr/hwpml/2011/head"),
        ("xmlns:hc", &"http://www.hancom.co.kr/hwpml/2011/core"),
        ("xmlns:hp", &"http://www.hancom.co.kr/hwpml/2011/paragraph"),
        ("version", &"1.5"),
        ("secCnt", &sections),
    ];
    writer.element("hh:head", head, |writer| {
        settings::write_first_numbers(writer, setup.first_numbers);
        writer.element("hh:refList", &[], |writer| write_tables(writer, styles));
        settings::write(writer, setup);
        writer.element("hh:docOption", &[], |writer| {
            let link: Attributes<'_> = &[("path", &""), ("pageInherit", &0), ("footnoteInherit", &0)];
            writer.leaf("hh:linkinfo", link);
        });
        writer.leaf("hh:trackchageConfig", &[("flags", &56)]);
    });
    writer.out
}

fn write_tables(writer: &mut Writer, styles: &Styles) {
    let languages = FONT_LANGUAGES.iter().zip(&styles.fonts.0);
    let languages: Vec<_> = languages.filter(|(_, fonts)| !fonts.is_empty()).collect();
    writer.element("hh:fontfaces", &[("itemCnt", &languages.len())], |writer| {
        for (language, fonts) in languages {
            let attributes: Attributes<'_> = &[("lang", language), ("fontCnt", &fonts.len())];
            writer.element("hh:fontface", attributes, |writer| {
                for (id, font) in fonts.iter().enumerate() {
                    char_shape::write_font(writer, id, font);
                }
            });
        }
    });
    let fills = numbered_from_one(&styles.border_fills);
    let names = &ResourceNames::Numbered;
    write_table(writer, "hh:borderFills", fills, |w, id, fill| {
        border_fill::write(w, id, fill, names)
    });
    write_table(writer, "hh:charProperties", all(&styles.char_shapes), char_shape::write);
    write_table(writer, "hh:tabProperties", all(&styles.tab_stops), list::write_tabs);
    let numberings = numbered_from_one(&styles.numberings);
    write_table(writer, "hh:numberings", numberings, list::write_numbering);
    let bullets = numbered_from_one(&styles.bullets);
    write_table(writer, "hh:bullets", bullets, |w, id, own| {
        list::write_bullet(w, id, own, names)
    });
    write_table(writer, "hh:paraProperties", all(&styles.para_shapes), para_shape::write);
    write_table(writer, "hh:styles", all(&styles.named), write_named);
}

fn all<T>(table: &[T]) -> Vec<(usize, &T)> {
    table.iter().enumerate().collect()
}

fn numbered_from_one<T>(table: &FromOne<T>) -> Vec<(usize, &T)> {
    (1..).zip(table.as_slice()).collect()
}

fn write_table<T>(writer: &mut Writer, name: &str, entries: Vec<(usize, &T)>, write: impl Fn(&mut Writer, usize, &T)) {
    if entries.is_empty() {
        return;
    }
    writer.element(name, &[("itemCnt", &entries.len())], |writer| {
        for (id, value) in entries {
            write(writer, id, value);
        }
    });
}

fn read_named(element: &Element) -> NamedStyle {
    NamedStyle {
        name: element.attribute("name").unwrap_or_default().into(),
        english_name: element.attribute("engName").unwrap_or_default().into(),
        kind: match element.attribute("type") {
            Some("CHAR") => StyleKind::Character,
            _ => StyleKind::Paragraph,
        },
        para_shape: ParaShapeId(element.number("paraPrIDRef")),
        char_shape: CharShapeId(element.number("charPrIDRef")),
        next: StyleId(element.number("nextStyleIDRef")),
        language: element.number("langID"),
        locked: element.flag("lockForm"),
    }
}

fn write_named(writer: &mut Writer, id: usize, style: &NamedStyle) {
    let kind = match style.kind {
        StyleKind::Paragraph => "PARA",
        StyleKind::Character => "CHAR",
    };
    writer.leaf(
        "hh:style",
        &[
            ("id", &id),
            ("type", &kind),
            ("name", &style.name),
            ("engName", &style.english_name),
            ("paraPrIDRef", &style.para_shape.0),
            ("charPrIDRef", &style.char_shape.0),
            ("nextStyleIDRef", &style.next.0),
            ("langID", &style.language),
            ("lockForm", &bit(style.locked)),
        ],
    );
}

/// 형식이 쓰는 이름과 그 뜻의 표. 같은 뜻의 이름이 여럿이면 앞의 것으로 쓴다.
pub type Names<T> = [(&'static str, T)];

/// 속성이 없거나 모르는 이름이면 `None`이다.
pub fn value<T: Copy>(names: &Names<T>, element: &Element, attribute: &str) -> Option<T> {
    let text = element.attribute(attribute)?;
    names.iter().find(|(name, _)| *name == text).map(|(_, value)| *value)
}

/// 형식에 이름이 없는 값이면 `None`이다.
pub fn name<T: PartialEq>(names: &Names<T>, value: &T) -> Option<&'static str> {
    names.iter().find(|(_, known)| known == value).map(|(name, _)| *name)
}

/// 형식은 참과 거짓을 1과 0으로 적는다.
pub fn bit(flag: bool) -> u8 {
    u8::from(flag)
}

/// `#RRGGBB`. `none`이면 `None`이다. 여덟 자리면 앞의 두 자리가 0이 아닌 것이 한글의 "색 없음"이다. 같은 문서의 HWP에는 `none`이 `#FFFFFFFF`에 해당하는 값으로 적힌다.
pub fn color(text: &str) -> Option<Color> {
    let digits = text.strip_prefix('#')?;
    let value = u32::from_str_radix(digits, 16).ok()?;
    match value.to_be_bytes() {
        [0, red, green, blue] => Some(Color { red, green, blue }),
        _ => None,
    }
}

/// 색이 꼭 있어야 하는 자리. 없으면 검정이다.
pub fn color_or_black(element: &Element, attribute: &str) -> Color {
    element.attribute(attribute).and_then(color).unwrap_or(Color::BLACK)
}

pub fn color_text(color: Color) -> String {
    format!("#{:02X}{:02X}{:02X}", color.red, color.green, color.blue)
}

fn color_or_none(color: Option<Color>) -> String {
    color.map_or_else(|| "none".into(), color_text)
}

/// 이 이름 공간을 아는 프로그램이 읽는 갈래에는 실제 길이가, 모르는 옛 프로그램이 읽는 갈래에는 두 배가 적힌다.
const REAL_LENGTH_CASE: &str = "http://www.hancom.co.kr/hwpml/2016/HwpUnitChar";

/// 갈래(`switch`)에서 고른 요소와, 거기 적힌 길이가 실제의 몇 배인지
fn choose(switch: &Element) -> Option<(&Element, i32)> {
    let real = |e: &&Element| e.name == "case" && e.attribute("required-namespace") == Some(REAL_LENGTH_CASE);
    match switch.elements().find(real) {
        Some(case) => Some((case, 1)),
        None => Some((switch.child("default")?, 2)),
    }
}

/// 여백·간격·탭 자리. 실제 길이의 갈래는 글자 수인지를 `unit`으로 적고, 두 배로 적은 값은 HWP의 저장값이어서 맨 아래 비트로 적는다.
pub fn measure(value: i32, scale: i32, unit: Option<&str>) -> Measure {
    match scale {
        1 if unit == Some("CHAR") => Measure::Characters(value),
        1 => Measure::Length(HwpUnit(value)),
        _ if value & 1 != 0 => Measure::Characters(value >> 1),
        _ => Measure::Length(HwpUnit(value / 2)),
    }
}

/// `measure`를 거꾸로 한 값과 단위
pub fn measure_text(measure: Measure, scale: i32) -> (i32, &'static str) {
    match measure {
        // 넘쳐도 짝수로 멈춘다. 두 배로 적은 값이 홀수면 글자 수가 된다.
        Measure::Length(length) => (length.0.clamp(i32::MIN / scale, i32::MAX / scale) * scale, "HWPUNIT"),
        Measure::Characters(count) if scale == 1 => (count, "CHAR"),
        Measure::Characters(count) => (count.saturating_mul(2) | 1, "HWPUNIT"),
    }
}

/// 실제 길이의 갈래와 두 배로 적은 갈래를 함께 쓴다. `content`는 배율을 받는다.
fn write_lengths(writer: &mut Writer, content: impl Fn(&mut Writer, i32)) {
    writer.element("hp:switch", &[], |writer| {
        let case: Attributes<'_> = &[("hp:required-namespace", &REAL_LENGTH_CASE)];
        writer.element("hp:case", case, |writer| content(writer, 1));
        writer.element("hp:default", &[], |writer| content(writer, 2));
    });
}
