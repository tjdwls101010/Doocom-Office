use crate::{
    ReadError,
    record::{self, Record, i32_at, u16_at, u32_at, units, words},
};
use doocom_geom::{color::Color, unit::HwpUnit};
use doocom_model::style::{Alignment, BreakUnit, CharShape, FontFace, LineSpacing, ParaShape, PerScript, Styles};

/// 아이디 매핑에서 언어별 글꼴 수가 시작하는 자리. 0번은 바이너리 데이터의 수다.
const FONT_COUNTS_AT: usize = 1;

pub struct DocInfo {
    pub styles: Styles,
    pub sections: usize,
}

pub fn read(name: &str, bytes: &[u8], limit: &mut usize) -> Result<DocInfo, ReadError> {
    let mut styles = Styles::default();
    let mut sections = 0;
    let mut fonts = vec![];
    let mut font_counts = vec![];
    for Record { tag, data, .. } in record::parse(name, bytes, limit)? {
        let data = &bytes[data];
        let short = || ReadError::Damaged(format!("{name}: 레코드 {tag}의 내용이 모자란다"));
        match tag {
            record::DOCUMENT_PROPERTIES => sections = u16_at(data, 0).ok_or_else(short)?.into(),
            record::ID_MAPPINGS => font_counts = words(data).into_iter().skip(FONT_COUNTS_AT).take(7).collect(),
            record::FACE_NAME => fonts.push(font_face(data).ok_or_else(short)?),
            record::CHAR_SHAPE => styles.char_shapes.push(char_shape(data).ok_or_else(short)?),
            record::PARA_SHAPE => styles.para_shapes.push(para_shape(data).ok_or_else(short)?),
            _ => {}
        }
    }
    // 글꼴은 한 줄로 이어 적혀 있고, 언어마다 몇 개씩인지는 아이디 매핑에 있다.
    let mut fonts = fonts.into_iter();
    for (slot, count) in styles.fonts.0.iter_mut().zip(font_counts) {
        *slot = fonts.by_ref().take(count as usize).collect();
    }
    Ok(DocInfo { styles, sections })
}

fn font_face(data: &[u8]) -> Option<FontFace> {
    let length = usize::from(u16_at(data, 1)?);
    let name = units(data.get(3..3 + length * 2)?);
    Some(FontFace {
        name: String::from_utf16_lossy(&name),
        ..FontFace::default()
    })
}

fn char_shape(data: &[u8]) -> Option<CharShape> {
    let bytes = |at: usize| -> Option<[u8; 7]> { data.get(at..at + 7)?.try_into().ok() };
    let mut font = [0; 7];
    for (slot, id) in font.iter_mut().enumerate() {
        *id = u16_at(data, slot * 2)?;
    }
    let attributes = u32_at(data, 46)?;
    Some(CharShape {
        font: PerScript(font),
        ratio: PerScript(bytes(14)?),
        spacing: PerScript(bytes(21)?.map(u8::cast_signed)),
        relative_size: PerScript(bytes(28)?),
        offset: PerScript(bytes(35)?.map(u8::cast_signed)),
        size: HwpUnit(i32_at(data, 42)?),
        italic: attributes & 1 != 0,
        bold: attributes & 1 << 1 != 0,
        color: color(u32_at(data, 52)?),
        ..CharShape::default()
    })
}

/// 0x00BBGGRR. 맨 위 바이트가 차 있으면 색을 정하지 않은 것이다.
fn color(value: u32) -> Color {
    let [red, green, blue, unset] = value.to_le_bytes();
    if unset == 0 {
        Color { red, green, blue }
    } else {
        Color::BLACK
    }
}

fn para_shape(data: &[u8]) -> Option<ParaShape> {
    let attributes = u32_at(data, 0)?;
    // 문단의 길이는 모두 두 배로 적혀 있다.
    let length = |at: usize| i32_at(data, at).map(|value| HwpUnit(value / 2));
    // 5.0.2.5부터는 줄 간격이 새 자리에 있다. 옛 자리도 채워져 있지만 "최소"를 나타내지 못한다.
    let (kind, value_at) = match u32_at(data, 46) {
        Some(kind) if data.len() >= 54 => (kind & 0x1F, 50),
        _ => (attributes & 0x3, 24),
    };
    Some(ParaShape {
        alignment: match attributes >> 2 & 0x7 {
            1 => Alignment::Left,
            2 => Alignment::Right,
            3 => Alignment::Center,
            4 => Alignment::Distribute,
            5 => Alignment::DistributeWords,
            _ => Alignment::Justify,
        },
        margin_left: length(4)?,
        margin_right: length(8)?,
        indent: length(12)?,
        space_before: length(16)?,
        space_after: length(20)?,
        line_spacing: match kind {
            1 => LineSpacing::Fixed(length(value_at)?),
            2 => LineSpacing::BetweenLines(length(value_at)?),
            3 => LineSpacing::AtLeast(length(value_at)?),
            _ => LineSpacing::Percent(i32_at(data, value_at)?),
        },
        hangul_break: if attributes & 1 << 7 == 0 {
            BreakUnit::Word
        } else {
            BreakUnit::Character
        },
        condense: (attributes >> 9 & 0x7F) as u8,
        ..ParaShape::default()
    })
}
