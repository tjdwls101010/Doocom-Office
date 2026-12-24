mod border;
mod heads;
mod rewrite;
mod shapes;

pub use rewrite::rewrite;

use crate::{
    ReadError,
    record::{self, Record, u16_at, words},
};
use doocom_geom::{color::Color, unit::HwpUnit};
use doocom_model::style::{FontFace, FontKind, LineKind, Measure, Styles};

const PIECE_LIMIT: usize = 1 << 22;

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
            // 아이디 매핑의 첫 칸은 바이너리 데이터의 수다.
            record::ID_MAPPINGS => font_counts = words(data).into_iter().skip(1).take(7).collect(),
            record::FACE_NAME => fonts.push(font_face(data).ok_or_else(short)?),
            // 글과 문단의 모양이 아닌 표는 항목 하나가 깨졌다고 문서를 못 열게 하지 않는다. 번호가 밀리지 않게 빈 값을 두고, 원본 레코드는 저장할 때 그대로 남는다.
            record::BORDER_FILL => {
                styles.border_fills.push(border::read(data).unwrap_or_default());
            }
            record::CHAR_SHAPE => styles.char_shapes.push(shapes::read_char(data).ok_or_else(short)?),
            record::TAB_DEF => styles.tab_stops.push(heads::read_tabs(data).unwrap_or_default()),
            record::NUMBERING => {
                styles.numberings.push(heads::read_numbering(data).unwrap_or_default());
            }
            record::BULLET => {
                styles.bullets.push(heads::read_bullet(data).unwrap_or_default());
            }
            record::PARA_SHAPE => styles.para_shapes.push(shapes::read_para(data).ok_or_else(short)?),
            record::STYLE => styles.named.push(heads::read_named(data).unwrap_or_default()),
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

/// 압축을 푼 DocInfo 스트림에서 모양 표를 읽는다.
pub fn read_styles(bytes: &[u8]) -> Result<Styles, ReadError> {
    let mut limit = PIECE_LIMIT;
    Ok(read("DocInfo", bytes, &mut limit)?.styles)
}

/// 구역 수와 바이너리 데이터 개수를 받아 모양 표를 압축하지 않은 DocInfo 레코드로 쓴다. 바이너리 데이터 레코드는 호출자가 마련한다.
///
/// 이 형식이 담지 못하는 값은 기본값이 된다. 저장하는 쪽은 다시 읽어 잃은 것을 센다.
pub fn write(styles: &Styles, sections: u16, binary_data_count: u32) -> Vec<u8> {
    let mut out = vec![];
    let mut properties = Vec::from(sections.to_le_bytes());
    for _ in 0..6 {
        properties.extend(1u16.to_le_bytes());
    }
    properties.extend([0; 12]);
    record::put(&mut out, record::DOCUMENT_PROPERTIES, 0, &properties);

    let mut counts = Vec::from(binary_data_count.to_le_bytes());
    for fonts in &styles.fonts.0 {
        counts.extend((fonts.len() as u32).to_le_bytes());
    }
    for count in [
        styles.border_fills.as_slice().len(),
        styles.char_shapes.len(),
        styles.tab_stops.len(),
        styles.numberings.as_slice().len(),
        styles.bullets.as_slice().len(),
        styles.para_shapes.len(),
        styles.named.len(),
        0,
        0,
        0,
    ] {
        counts.extend((count as u32).to_le_bytes());
    }
    record::put(&mut out, record::ID_MAPPINGS, 0, &counts);

    fn table<T>(out: &mut Vec<u8>, tag: u16, values: impl IntoIterator<Item = T>, encode: impl Fn(T) -> Vec<u8>) {
        for value in values {
            record::put(out, tag, 1, &encode(value));
        }
    }
    table(&mut out, record::FACE_NAME, styles.fonts.0.iter().flatten(), write_font);
    table(
        &mut out,
        record::BORDER_FILL,
        styles.border_fills.as_slice(),
        border::write,
    );
    table(&mut out, record::CHAR_SHAPE, &styles.char_shapes, shapes::write_char);
    table(&mut out, record::TAB_DEF, &styles.tab_stops, heads::write_tabs);
    table(
        &mut out,
        record::NUMBERING,
        styles.numberings.as_slice(),
        heads::write_numbering,
    );
    table(&mut out, record::BULLET, styles.bullets.as_slice(), heads::write_bullet);
    table(&mut out, record::PARA_SHAPE, &styles.para_shapes, shapes::write_para);
    table(&mut out, record::STYLE, &styles.named, heads::write_named);
    out
}

fn font_face(data: &[u8]) -> Option<FontFace> {
    let mut data = Fields(data);
    let flags = data.byte()?;
    let name = data.string()?;
    let substitute = if flags & 0x80 != 0 {
        let kind = font_kind(data.byte()?);
        Some((data.string()?, kind))
    } else {
        None
    };
    Some(FontFace {
        name,
        kind: font_kind(flags & 3),
        substitute,
    })
}

fn font_kind(code: u8) -> FontKind {
    match code {
        1 => FontKind::TrueType,
        2 => FontKind::Hancom,
        _ => FontKind::Unknown,
    }
}

fn font_code(kind: FontKind) -> u8 {
    match kind {
        FontKind::Unknown => 0,
        FontKind::TrueType => 1,
        FontKind::Hancom => 2,
    }
}

fn write_font(font: &FontFace) -> Vec<u8> {
    let mut out = vec![font_code(font.kind) | if font.substitute.is_some() { 0x80 } else { 0 }];
    put_string(&mut out, &font.name);
    if let Some((name, kind)) = &font.substitute {
        out.push(font_code(*kind));
        put_string(&mut out, name);
    }
    out
}

struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let (value, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(value)
    }

    fn byte(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn short(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }

    fn word(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn string(&mut self) -> Option<String> {
        let len = usize::from(self.short()?);
        let units = record::units(self.take(len * 2)?);
        Some(String::from_utf16_lossy(&units))
    }
}

fn put_string(out: &mut Vec<u8>, value: &str) {
    let length = value.encode_utf16().count().min(usize::from(u16::MAX));
    out.extend((length as u16).to_le_bytes());
    for unit in value.encode_utf16().take(length) {
        out.extend(unit.to_le_bytes());
    }
}

/// 명세(표 25)는 1을 "긴 점선", 2를 "점선"이라 하지만, 한글은 같은 문서를 HWPX로 저장할 때 1을 `DOT`, 2를 `DASH`로 적는다. 두 형식에서 같은 선이 되게 한글을 따른다.
const LINES: [LineKind; 17] = [
    LineKind::Solid,
    LineKind::Dot,
    LineKind::Dash,
    LineKind::DashDot,
    LineKind::DashDotDot,
    LineKind::LongDash,
    LineKind::Circle,
    LineKind::Double,
    LineKind::ThinThick,
    LineKind::ThickThin,
    LineKind::ThinThickThin,
    LineKind::Wave,
    LineKind::DoubleWave,
    LineKind::Thick3d,
    LineKind::Thick3dReversed,
    LineKind::Thin3d,
    LineKind::Thin3dReversed,
];

fn line_code(kind: LineKind) -> u8 {
    LINES.iter().position(|&line| line == kind).unwrap_or_default() as u8
}

/// 여백·간격·탭 자리는 두 배로 적혀 있고, 맨 아래 비트가 켜져 있으면 길이가 아니라 글자 수다. 한글은 같은 값을 HWPX에 `unit="CHAR"`로 적는다.
fn measure(value: i32) -> Measure {
    if value & 1 != 0 {
        Measure::Characters(value >> 1)
    } else {
        Measure::Length(HwpUnit(value / 2))
    }
}

fn measure_code(measure: Measure) -> i32 {
    match measure {
        // 넘쳐도 짝수로 멈춘다. 홀수면 글자 수가 된다.
        Measure::Length(length) => length.0.clamp(i32::MIN / 2, i32::MAX / 2) * 2,
        Measure::Characters(count) => count.saturating_mul(2) | 1,
    }
}

fn bit(flags: u32, at: u8) -> bool {
    flags & (1 << at) != 0
}

fn flag(value: bool, at: u8) -> u32 {
    u32::from(value) << at
}

/// 0x00BBGGRR. 맨 위 바이트가 차 있으면 색을 정하지 않은 것이다.
fn optional_color(value: u32) -> Option<Color> {
    let [red, green, blue, unset] = value.to_le_bytes();
    (unset == 0).then_some(Color { red, green, blue })
}

fn color(value: u32) -> Color {
    optional_color(value).unwrap_or(Color::BLACK)
}

fn put_color(out: &mut Vec<u8>, value: Option<Color>) {
    out.extend(value.map_or([0xff; 4], |c| [c.red, c.green, c.blue, 0]));
}
