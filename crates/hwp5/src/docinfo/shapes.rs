use super::{LINES, bit, color, flag, line_code, measure, measure_code, optional_color, put_color};
use crate::record::{i32_at, u16_at, u32_at};
use doocom_geom::unit::HwpUnit;
use doocom_model::style::*;

pub(super) fn read_char(data: &[u8]) -> Option<CharShape> {
    let bytes = |at: usize| -> Option<[u8; 7]> { data.get(at..at + 7)?.try_into().ok() };
    let mut font = [0; 7];
    for (slot, id) in font.iter_mut().enumerate() {
        *id = u16_at(data, slot * 2)?;
    }
    let flags = u32_at(data, 46)?;
    let text_color = color(u32_at(data, 52)?);
    let strike_code = (flags >> 26 & 15) as usize;
    // 취소선 모양의 예약값은 취소선 비트가 켜져 있어도 선을 그리지 않는다. 옛 레코드에는 별도 색이 없다.
    let strike = (flags >> 18 & 7 != 0 && strike_code <= 12).then(|| Strike {
        kind: LINES[strike_code],
        color: u32_at(data, 70).map_or(text_color, color),
    });
    let place = match flags >> 2 & 3 {
        1 => Some(UnderlinePlace::Below),
        2 => Some(UnderlinePlace::Center),
        3 => Some(UnderlinePlace::Above),
        _ => None,
    };
    let line_color = color(u32_at(data, 56)?);
    let underline = place.map(|place| Underline {
        place,
        kind: LINES[(flags >> 4 & 15) as usize],
        color: line_color,
    });
    // 한글은 취소선만 있을 때 그 모양과 색을 가운데 밑줄(명세에 없는 값 2)에도 적는다. 긋지 않은 취소선은 모양이 13 이상이다. 둘 다 밑줄이 아니다.
    let underline = underline.filter(|line| {
        let copied = strike.is_some_and(|strike| (strike.kind, strike.color) == (line.kind, line.color));
        line.place != UnderlinePlace::Center || (flags >> 4 & 15 <= 12 && !copied)
    });
    let shadow = match flags >> 11 & 3 {
        kind @ (1 | 2) => Some(Shadow {
            continuous: kind == 2,
            x: data[50].cast_signed(),
            y: data[51].cast_signed(),
            color: color(u32_at(data, 64)?),
        }),
        _ => None,
    };
    Some(CharShape {
        font: PerScript(font),
        ratio: PerScript(bytes(14)?),
        spacing: PerScript(bytes(21)?.map(u8::cast_signed)),
        relative_size: PerScript(bytes(28)?),
        offset: PerScript(bytes(35)?.map(u8::cast_signed)),
        size: CharShape::size_from_file(i32_at(data, 42)?),
        italic: bit(flags, 0),
        bold: bit(flags, 1),
        color: text_color,
        shade: optional_color(u32_at(data, 60)?),
        underline,
        strike,
        outline: match flags >> 8 & 7 {
            1 => Some(Outline::Solid),
            2 => Some(Outline::Dot),
            3 => Some(Outline::Thick),
            4 => Some(Outline::Dash),
            5 => Some(Outline::DashDot),
            6 => Some(Outline::DashDotDot),
            _ => None,
        },
        shadow,
        relief: match (bit(flags, 13), bit(flags, 14)) {
            (true, _) => Some(Relief::Raised),
            (_, true) => Some(Relief::Sunken),
            _ => None,
        },
        script_position: match (bit(flags, 15), bit(flags, 16)) {
            (true, _) => Some(ScriptPosition::Superscript),
            (_, true) => Some(ScriptPosition::Subscript),
            _ => None,
        },
        emphasis: (flags >> 21 & 15) as u8,
        font_space: bit(flags, 25),
        kerning: bit(flags, 30),
        border_fill: border_id(u16_at(data, 68).unwrap_or_default()),
    })
}

/// 속성의 세 비트에는 7수준(6)까지만 적는다. 더 깊은 수준은 레코드의 끝에 온전히 적는다.
const DEEPEST_FLAG: u8 = 6;

/// 2바이트 칸에 담을 수 있는 가장 가까운 값
pub(super) fn short(value: i32) -> i16 {
    value.clamp(i16::MIN.into(), i16::MAX.into()) as i16
}

/// 이 형식의 칸에 담지 못하는 번호. 자르면 엉뚱한 항목을 가리키므로 0번으로 돌린다. 저장하는 쪽은 다시 읽어 잃은 것을 센다.
pub(super) fn reference(id: u32) -> u16 {
    u16::try_from(id).unwrap_or(0)
}

fn border_id(id: u16) -> Option<BorderFillId> {
    (id != 0).then_some(BorderFillId(u32::from(id)))
}

pub(super) fn write_char(shape: &CharShape) -> Vec<u8> {
    let mut out = Vec::with_capacity(74);
    for id in shape.font.0 {
        out.extend(id.to_le_bytes());
    }
    out.extend(shape.ratio.0);
    out.extend(shape.spacing.0.map(i8::cast_unsigned));
    out.extend(shape.relative_size.0);
    out.extend(shape.offset.0.map(i8::cast_unsigned));
    out.extend(shape.size.0.to_le_bytes());

    let mut flags = flag(shape.italic, 0)
        | flag(shape.bold, 1)
        | flag(shape.font_space, 25)
        | flag(shape.kerning, 30)
        | (u32::from(shape.emphasis & 15) << 21);
    // 취소선만 있으면 한글처럼 가운데 밑줄에도 적는다.
    let underline = shape.underline.or(shape.strike.map(|strike| Underline {
        place: UnderlinePlace::Center,
        kind: strike.kind,
        color: strike.color,
    }));
    if let Some(underline) = underline {
        let place = match underline.place {
            UnderlinePlace::Below => 1,
            UnderlinePlace::Center => 2,
            UnderlinePlace::Above => 3,
        };
        flags |= place << 2;
        flags |= u32::from(line_code(underline.kind).min(15)) << 4;
    }
    let outline = match shape.outline {
        None => 0,
        Some(Outline::Solid) => 1,
        Some(Outline::Dot) => 2,
        Some(Outline::Thick) => 3,
        Some(Outline::Dash) => 4,
        Some(Outline::DashDot) => 5,
        Some(Outline::DashDotDot) => 6,
    };
    flags |= outline << 8;
    if let Some(shadow) = shape.shadow {
        flags |= (if shadow.continuous { 2 } else { 1 }) << 11;
    }
    flags |= flag(shape.relief == Some(Relief::Raised), 13) | flag(shape.relief == Some(Relief::Sunken), 14);
    flags |= flag(shape.script_position == Some(ScriptPosition::Superscript), 15)
        | flag(shape.script_position == Some(ScriptPosition::Subscript), 16);
    if let Some(strike) = shape.strike {
        flags |= 1 << 18 | u32::from(line_code(strike.kind).min(12)) << 26;
    }
    out.extend(flags.to_le_bytes());
    out.extend(
        shape
            .shadow
            .map_or([0; 2], |shadow| [shadow.x.cast_unsigned(), shadow.y.cast_unsigned()]),
    );
    put_color(&mut out, Some(shape.color));
    put_color(&mut out, underline.map(|line| line.color));
    put_color(&mut out, shape.shade);
    put_color(&mut out, shape.shadow.map(|shadow| shadow.color));
    out.extend(reference(shape.border_fill.map_or(0, |id| id.0)).to_le_bytes());
    put_color(&mut out, shape.strike.map(|line| line.color));
    out
}

pub(super) fn read_para(data: &[u8]) -> Option<ParaShape> {
    let mut flags = u32_at(data, 0)?;
    let flags2 = u32_at(data, 42).unwrap_or_default();
    // 옛 한글은 세 문단 보호 비트를 두 번째 속성에 두기도 한다.
    flags |= (flags2 & 0x1c0) << 11;
    let length = |at: usize| i32_at(data, at).map(|value| HwpUnit(value / 2));
    let measure = |at: usize| i32_at(data, at).map(measure);
    let padding = |at: usize| u16_at(data, at).map(|value| HwpUnit(i32::from(value.cast_signed())));
    let (kind, value_at) = if data.len() >= 54 {
        (u32_at(data, 46)? & 31, 50)
    } else {
        (flags & 3, 24)
    };
    let level = ((flags >> 25 & 7).max(u32_at(data, 54).unwrap_or_default().min(9))) as u8;
    let id = u32::from(u16_at(data, 30)?);
    Some(ParaShape {
        alignment: match flags >> 2 & 7 {
            1 => Alignment::Left,
            2 => Alignment::Right,
            3 => Alignment::Center,
            4 => Alignment::Distribute,
            5 => Alignment::DistributeWords,
            _ => Alignment::Justify,
        },
        margin_left: measure(4)?,
        margin_right: measure(8)?,
        indent: measure(12)?,
        space_before: measure(16)?,
        space_after: measure(20)?,
        line_spacing: match kind {
            1 => LineSpacing::Fixed(length(value_at)?),
            2 => LineSpacing::BetweenLines(length(value_at)?),
            3 => LineSpacing::AtLeast(length(value_at)?),
            _ => LineSpacing::Percent(i32_at(data, value_at)?),
        },
        hangul_break: if bit(flags, 7) {
            BreakUnit::Character
        } else {
            BreakUnit::Word
        },
        latin_break: match flags >> 5 & 3 {
            1 => LatinBreak::Hyphen,
            2 => LatinBreak::Character,
            _ => LatinBreak::Word,
        },
        condense: (flags >> 9 & 127) as u8,
        vertical_alignment: match flags >> 20 & 3 {
            1 => VerticalAlignment::Top,
            2 => VerticalAlignment::Center,
            3 => VerticalAlignment::Bottom,
            _ => VerticalAlignment::Baseline,
        },
        font_line_height: bit(flags, 22),
        snap_to_grid: bit(flags, 8),
        // 명세는 "한 줄로 입력 여부"라고만 한다. HWPX의 `lineWrap`이 가진 세 값의 차례로 읽는다.
        wrap: match flags2 & 3 {
            1 => Wrap::Squeeze,
            2 => Wrap::Overflow,
            _ => Wrap::Break,
        },
        space_hangul_latin: bit(flags2, 4),
        space_hangul_digit: bit(flags2, 5),
        widow_orphan: bit(flags, 16),
        keep_with_next: bit(flags, 17),
        keep_lines: bit(flags, 18),
        page_break_before: bit(flags, 19),
        heading: match flags >> 23 & 3 {
            1 => Heading::Outline { level },
            2 => Heading::Number {
                numbering: NumberingId(id),
                level,
            },
            3 => Heading::Bullet {
                bullet: BulletId(id),
                level,
            },
            _ => Heading::None,
        },
        tab_stops: TabStopsId(u32::from(u16_at(data, 28)?)),
        border: ParaBorder {
            fill: border_id(u16_at(data, 32)?),
            left: padding(34)?,
            right: padding(36)?,
            top: padding(38)?,
            bottom: padding(40)?,
            connect: bit(flags, 28),
            ignore_margin: bit(flags, 29),
        },
    })
}

pub(super) fn write_para(shape: &ParaShape) -> Vec<u8> {
    let align = match shape.alignment {
        Alignment::Justify => 0,
        Alignment::Left => 1,
        Alignment::Right => 2,
        Alignment::Center => 3,
        Alignment::Distribute => 4,
        Alignment::DistributeWords => 5,
    };
    let latin = match shape.latin_break {
        LatinBreak::Word => 0,
        LatinBreak::Hyphen => 1,
        LatinBreak::Character => 2,
    };
    let vertical = match shape.vertical_alignment {
        VerticalAlignment::Baseline => 0,
        VerticalAlignment::Top => 1,
        VerticalAlignment::Center => 2,
        VerticalAlignment::Bottom => 3,
    };
    let (heading, id, level) = match shape.heading {
        Heading::None => (0, 0, 0),
        Heading::Outline { level } => (1, 0, level),
        Heading::Number { numbering, level } => (2, numbering.0, level),
        Heading::Bullet { bullet, level } => (3, bullet.0, level),
    };
    let (spacing_kind, spacing) = match shape.line_spacing {
        LineSpacing::Percent(value) => (0u32, value),
        LineSpacing::Fixed(value) => (1, value.0.saturating_mul(2)),
        LineSpacing::BetweenLines(value) => (2, value.0.saturating_mul(2)),
        LineSpacing::AtLeast(value) => (3, value.0.saturating_mul(2)),
    };
    // 최소 간격은 새 필드에서만 쓰고 옛 판에는 비율 100%를 준다.
    let (legacy_kind, legacy_spacing) = if spacing_kind == 3 {
        (0, 100)
    } else {
        (spacing_kind, spacing)
    };
    let flags = legacy_kind
        | (align << 2)
        | (latin << 5)
        | flag(shape.hangul_break == BreakUnit::Character, 7)
        | flag(shape.snap_to_grid, 8)
        | (u32::from(shape.condense & 127) << 9)
        | flag(shape.widow_orphan, 16)
        | flag(shape.keep_with_next, 17)
        | flag(shape.keep_lines, 18)
        | flag(shape.page_break_before, 19)
        | (vertical << 20)
        | flag(shape.font_line_height, 22)
        | (heading << 23)
        | (u32::from(level.min(DEEPEST_FLAG)) << 25)
        | flag(shape.border.connect, 28)
        | flag(shape.border.ignore_margin, 29);
    let mut out = Vec::from(flags.to_le_bytes());
    for length in [
        shape.margin_left,
        shape.margin_right,
        shape.indent,
        shape.space_before,
        shape.space_after,
    ] {
        out.extend(measure_code(length).to_le_bytes());
    }
    out.extend(legacy_spacing.to_le_bytes());
    for id in [shape.tab_stops.0, id, shape.border.fill.map_or(0, |id| id.0)] {
        out.extend(reference(id).to_le_bytes());
    }
    for length in [
        shape.border.left,
        shape.border.right,
        shape.border.top,
        shape.border.bottom,
    ] {
        out.extend(short(length.0).to_le_bytes());
    }
    let wrap = match shape.wrap {
        Wrap::Break => 0,
        Wrap::Squeeze => 1,
        Wrap::Overflow => 2,
    };
    let flags2 = wrap | flag(shape.space_hangul_latin, 4) | flag(shape.space_hangul_digit, 5);
    out.extend(flags2.to_le_bytes());
    out.extend(spacing_kind.to_le_bytes());
    out.extend(spacing.to_le_bytes());
    out.extend(u32::from(level.min(9)).to_le_bytes());
    out
}
