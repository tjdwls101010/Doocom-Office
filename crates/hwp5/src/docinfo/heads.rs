use super::{
    Fields, LINES, bit, border, flag, line_code, measure, measure_code, put_string,
    shapes::{reference, short},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::style::*;

pub(super) fn read_tabs(data: &[u8]) -> Option<TabStops> {
    let mut data = Fields(data);
    let flags = data.word()?;
    let count = data.word()? as usize;
    let raw = data.take(count.checked_mul(8)?)?;
    let mut stops = Vec::with_capacity(count);
    for &[a, b, c, d, align, leader, _, _] in raw.as_chunks::<8>().0 {
        let alignment = match align {
            1 => TabAlignment::Right,
            2 => TabAlignment::Center,
            3 => TabAlignment::Decimal,
            _ => TabAlignment::Left,
        };
        // 테두리처럼 0이 없음이다.
        let leader = leader.checked_sub(1).and_then(|at| LINES.get(usize::from(at))).copied();
        stops.push(TabStop {
            position: measure(i32::from_le_bytes([a, b, c, d])),
            alignment,
            leader,
        });
    }
    Some(TabStops {
        stops,
        auto_left: bit(flags, 0),
        auto_right: bit(flags, 1),
    })
}

pub(super) fn write_tabs(tabs: &TabStops) -> Vec<u8> {
    let mut out = Vec::from((flag(tabs.auto_left, 0) | flag(tabs.auto_right, 1)).to_le_bytes());
    out.extend((tabs.stops.len() as u32).to_le_bytes());
    for tab in &tabs.stops {
        let align = match tab.alignment {
            TabAlignment::Left => 0,
            TabAlignment::Right => 1,
            TabAlignment::Center => 2,
            TabAlignment::Decimal => 3,
        };
        let leader = tab.leader.map_or(0, |kind| line_code(kind) + 1);
        out.extend(measure_code(tab.position).to_le_bytes());
        out.extend([align, leader, 0, 0]);
    }
    out
}

fn read_head(data: &mut Fields<'_>) -> Option<ParaHead> {
    // 표 39의 합계와 달리 글자 모양 번호까지 머리는 12바이트다.
    let flags = data.word()?;
    let width_adjust = HwpUnit(i32::from(data.short()?.cast_signed()));
    let distance = i32::from(data.short()?.cast_signed());
    let id = data.word()?;
    Some(ParaHead {
        alignment: match flags & 3 {
            1 => HeadAlignment::Center,
            2 => HeadAlignment::Right,
            _ => HeadAlignment::Left,
        },
        number_kind: (flags >> 5 & 31) as u8,
        own_width: bit(flags, 2),
        auto_indent: bit(flags, 3),
        width_adjust,
        text_offset: if bit(flags, 4) {
            TextOffset::Length(HwpUnit(distance))
        } else {
            TextOffset::Percent(distance)
        },
        char_shape: (id != u32::MAX).then_some(CharShapeId(id)),
    })
}

fn write_head(out: &mut Vec<u8>, head: ParaHead) {
    let align = match head.alignment {
        HeadAlignment::Left => 0,
        HeadAlignment::Center => 1,
        HeadAlignment::Right => 2,
    };
    let (absolute, distance) = match head.text_offset {
        TextOffset::Percent(value) => (false, value),
        TextOffset::Length(value) => (true, value.0),
    };
    let flags = align
        | flag(head.own_width, 2)
        | flag(head.auto_indent, 3)
        | flag(absolute, 4)
        | (u32::from(if head.number_kind < 32 { head.number_kind } else { 0 }) << 5);
    out.extend(flags.to_le_bytes());
    out.extend(short(head.width_adjust.0).to_le_bytes());
    out.extend(short(distance).to_le_bytes());
    out.extend(head.char_shape.map_or(u32::MAX, |id| id.0).to_le_bytes());
}

fn read_level(data: &mut Fields<'_>) -> Option<NumberingLevel> {
    Some(NumberingLevel {
        head: read_head(data)?,
        format: data.string()?,
        start: 1,
    })
}

pub(super) fn read_numbering(data: &[u8]) -> Option<Numbering> {
    let mut data = Fields(data);
    let mut levels = Vec::with_capacity(10);
    for _ in 0..7 {
        levels.push(read_level(&mut data)?);
    }
    let start = data.short()?;
    if data.0.is_empty() {
        levels[0].start = u32::from(start.max(1));
    } else {
        for level in &mut levels {
            level.start = data.word().unwrap_or(1);
        }
        // 확장 수준에도 한글은 형식 앞에 문단 머리를 쓴다.
        let deeper: Option<Vec<_>> = (0..3).map(|_| read_level(&mut data)).collect();
        if let Some(deeper) = deeper {
            levels.extend(deeper);
            for level in &mut levels[7..] {
                level.start = data.word().unwrap_or(1);
            }
        }
    }
    Some(Numbering { start, levels })
}

pub(super) fn write_numbering(numbering: &Numbering) -> Vec<u8> {
    let mut out = vec![];
    let blank = NumberingLevel {
        head: ParaHead::default(),
        format: String::new(),
        start: 1,
    };
    let level = |index| numbering.levels.get(index).unwrap_or(&blank);
    let write_level = |out: &mut Vec<u8>, level: &NumberingLevel| {
        write_head(out, level.head);
        put_string(out, &level.format);
    };
    for index in 0..7 {
        write_level(&mut out, level(index));
    }
    out.extend(numbering.start.to_le_bytes());
    for index in 0..7 {
        out.extend(level(index).start.to_le_bytes());
    }
    if numbering.levels.len() > 7 {
        for index in 7..10 {
            write_level(&mut out, level(index));
        }
        for index in 7..10 {
            out.extend(level(index).start.to_le_bytes());
        }
    }
    out
}

pub(super) fn read_bullet(data: &[u8]) -> Option<Bullet> {
    let mut data = Fields(data);
    let head = read_head(&mut data)?;
    let character = char::from_u32(u32::from(data.short()?)).unwrap_or(char::REPLACEMENT_CHARACTER);
    // 그림 정보가 모자란 레코드도 글자만으로 뜻이 있다.
    let image = read_bullet_image(&mut data);
    let checked_character = data
        .short()
        // 한글은 체크 글자가 없는 자리에 0이나 빈칸을 적는다.
        .filter(|&code| code != 0 && code != u16::from(b' '))
        .and_then(|code| char::from_u32(u32::from(code)));
    Some(Bullet {
        head,
        character,
        image,
        checked_character,
    })
}

fn read_bullet_image(data: &mut Fields<'_>) -> Option<Image> {
    let enabled = data.word()? != 0;
    // 명세(표 42)는 그림 정보를 4바이트라 하지만 채우기의 그림 정보(표 32)처럼 5바이트다.
    let contrast = data.byte()?.cast_signed();
    let brightness = data.byte()?.cast_signed();
    let effect = border::image_effect(data.byte()?);
    let resource = ResourceId(u32::from(data.short()?));
    enabled.then_some(Image {
        resource,
        brightness,
        contrast,
        effect,
    })
}

pub(super) fn write_bullet(bullet: &Bullet) -> Vec<u8> {
    let mut out = vec![];
    write_head(&mut out, bullet.head);
    out.extend(wchar(bullet.character).to_le_bytes());
    out.extend(u32::from(bullet.image.is_some()).to_le_bytes());
    if let Some(image) = bullet.image {
        out.extend([
            image.contrast.cast_unsigned(),
            image.brightness.cast_unsigned(),
            border::effect_code(image.effect),
        ]);
        out.extend(u16::try_from(image.resource.0).unwrap_or_default().to_le_bytes());
    } else {
        out.extend([0; 5]);
    }
    out.extend(wchar(bullet.checked_character.unwrap_or('\0')).to_le_bytes());
    out
}

fn wchar(character: char) -> u16 {
    u16::try_from(u32::from(character)).unwrap_or(0xfffd)
}

pub(super) fn read_named(data: &[u8]) -> Option<NamedStyle> {
    let mut data = Fields(data);
    let name = data.string()?;
    let english_name = data.string()?;
    let flags = data.byte()?;
    Some(NamedStyle {
        name,
        english_name,
        kind: if flags & 1 != 0 {
            StyleKind::Character
        } else {
            StyleKind::Paragraph
        },
        next: StyleId(u32::from(data.byte()?)),
        language: data.short()?,
        para_shape: ParaShapeId(u32::from(data.short()?)),
        char_shape: CharShapeId(u32::from(data.short()?)),
        // 명세에는 없는 비트다. 두 형식으로 저장한 문서에서 HWPX의 `lockForm`과 늘 같다.
        locked: flags & 4 != 0,
    })
}

pub(super) fn write_named(style: &NamedStyle) -> Vec<u8> {
    let mut out = vec![];
    put_string(&mut out, &style.name);
    put_string(&mut out, &style.english_name);
    out.extend([
        u8::from(style.kind == StyleKind::Character) | u8::from(style.locked) << 2,
        u8::try_from(style.next.0).unwrap_or(0),
    ]);
    out.extend(style.language.to_le_bytes());
    out.extend(reference(style.para_shape.0).to_le_bytes());
    out.extend(reference(style.char_shape.0).to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}
