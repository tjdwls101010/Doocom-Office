use super::{Fields, LINES, bit, color, flag, line_code, optional_color, put_color};
use doocom_model::style::*;

pub(super) fn read(data: &[u8]) -> Option<BorderFill> {
    let mut data = Fields(data);
    let flags = u32::from(data.short()?);
    let left = read_line(&mut data)?;
    let right = read_line(&mut data)?;
    let top = read_line(&mut data)?;
    let bottom = read_line(&mut data)?;
    let diagonal = read_line(&mut data)?;
    let mut slash = Diagonal {
        shape: (flags >> 2 & 7) as u8,
        crooked: (flags >> 8 & 3) as u8,
        reversed: bit(flags, 11),
    };
    let mut back_slash = Diagonal {
        shape: (flags >> 5 & 7) as u8,
        crooked: (flags >> 10 & 1) as u8,
        reversed: bit(flags, 12),
    };
    // 역슬래시 대각선이 없는데 꺾은선 비트가 켜져 있으면, 나뉜 표의 경계선을 따로 정한다는 뜻이다(HWPX의 `breakCellSeparateLine`).
    let split_cell_line = back_slash.shape == 0 && back_slash.crooked != 0 && !bit(flags, 13);
    if split_cell_line {
        back_slash.crooked = 0;
    }
    // 중심선이 켜져 있으면 꺾은선 비트가 중심선 방향을 뜻한다.
    let center_line = if bit(flags, 13) {
        slash.crooked = 0;
        back_slash.crooked = 0;
        match (bit(flags, 8), bit(flags, 10)) {
            (true, false) => CenterLine::Vertical,
            (false, true) => CenterLine::Horizontal,
            _ => CenterLine::Cross,
        }
    } else {
        CenterLine::None
    };
    Some(BorderFill {
        left,
        right,
        top,
        bottom,
        diagonal,
        slash,
        back_slash,
        center_line,
        split_cell_line,
        three_d: bit(flags, 0),
        shadow: bit(flags, 1),
        fill: read_fill(&mut data)?,
    })
}

pub(super) fn read_line(data: &mut Fields<'_>) -> Option<Option<Border>> {
    // 명세의 배열과 달리 한글은 선 하나마다 종류·굵기·색을 이어 쓴다. 종류 0은 선 없음이다.
    let code = data.byte()?;
    let width = data.byte()?;
    let color = color(data.word()?);
    Some(
        code.checked_sub(1)
            .and_then(|index| LINES.get(usize::from(index)))
            .map(|&kind| Border { kind, width, color }),
    )
}

pub(super) fn read_fill(data: &mut Fields<'_>) -> Option<Fill> {
    let flags = data.word()?;
    let mut fill = Fill::default();
    let mut solid = None;
    if bit(flags, 0) {
        let color = optional_color(data.word()?);
        let hatch_color = super::color(data.word()?);
        let pattern = data.word()?;
        // 명세(표 29)의 번호는 1부터지만 파일에는 0부터 적힌다. 없으면 -1이다.
        let hatch = (0..6).contains(&pattern).then(|| Hatch {
            pattern: pattern as u8 + 1,
            color: hatch_color,
        });
        solid = Some(SolidFill { color, hatch, alpha: 0 });
    }
    if bit(flags, 2) {
        // 한글 저장본의 그러데이션은 유형 1바이트와 4바이트 정수들을 쓴다.
        let kind = match data.byte()? {
            2 => GradientKind::Radial,
            3 => GradientKind::Conical,
            4 => GradientKind::Square,
            _ => GradientKind::Linear,
        };
        let angle = data.word()?.cast_signed();
        let center_x = data.word()?.cast_signed();
        let center_y = data.word()?.cast_signed();
        let steps = data.word()?.cast_signed();
        let count = data.word()? as usize;
        let mut positions = if count > 2 {
            Fields(data.take(count.checked_mul(4)?)?)
        } else {
            Fields(&[])
        };
        let colors = data.take(count.checked_mul(4)?)?;
        let stops = colors
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&bytes| (color(u32::from_le_bytes(bytes)), positions.word().map(u32::cast_signed)))
            .collect();
        fill.gradient = Some(Gradient {
            kind,
            angle,
            center_x,
            center_y,
            steps,
            step_center: 0,
            stops,
            alpha: 0,
        });
    }
    if bit(flags, 1) {
        let mode = data.byte()?;
        // 명세(표 32)와 달리 명암이 밝기보다 먼저다.
        let contrast = data.byte()?.cast_signed();
        let brightness = data.byte()?.cast_signed();
        let effect = image_effect(data.byte()?);
        let resource = ResourceId(u32::from(data.short()?));
        fill.image = Some(ImageFill {
            image: Image {
                resource,
                brightness,
                contrast,
                effect,
            },
            mode,
            alpha: 0,
        });
    }
    if let Some(size) = data.word() {
        let extra = data.take(size as usize)?;
        if let Some(gradient) = &mut fill.gradient {
            gradient.step_center = extra.first().copied().unwrap_or_default();
        }
    }
    // 명세에 없는 바이트다. 있는 채우기마다 투명도가 하나씩 단색, 그러데이션, 그림의 차례로 붙는다.
    if let Some(solid) = &mut solid {
        solid.alpha = data.byte().unwrap_or_default();
    }
    if let Some(gradient) = &mut fill.gradient {
        gradient.alpha = data.byte().unwrap_or_default();
    }
    if let Some(image) = &mut fill.image {
        image.alpha = data.byte().unwrap_or_default();
    }
    // 색도 무늬도 없으면 채우지 않은 것이다. 한글은 채우지 않은 테두리에도 단색 칸을 남긴다.
    fill.solid = solid.filter(|solid| solid.color.is_some() || solid.hatch.is_some());
    Some(fill)
}

pub(super) fn image_effect(code: u8) -> ImageEffect {
    match code {
        1 => ImageEffect::Grayscale,
        2 => ImageEffect::BlackWhite,
        4 => ImageEffect::Pattern,
        _ => ImageEffect::Original,
    }
}

pub(super) fn effect_code(effect: ImageEffect) -> u8 {
    match effect {
        ImageEffect::Original => 0,
        ImageEffect::Grayscale => 1,
        ImageEffect::BlackWhite => 2,
        ImageEffect::Pattern => 4,
    }
}

pub(super) fn write(value: &BorderFill) -> Vec<u8> {
    let crooked = match value.center_line {
        CenterLine::None => (u16::from(value.slash.crooked & 3) << 8) | (u16::from(value.back_slash.crooked & 1) << 10),
        CenterLine::Vertical => 0x2100,
        CenterLine::Horizontal => 0x2400,
        CenterLine::Cross => 0x2500,
    };
    let flags = crooked
        | (flag(value.three_d, 0)
            | flag(value.shadow, 1)
            | (u32::from(value.slash.shape & 7) << 2)
            | (u32::from(value.back_slash.shape & 7) << 5)
            | flag(value.slash.reversed, 11)
            | flag(value.split_cell_line, 10)
            | flag(value.back_slash.reversed, 12)) as u16;
    let mut out = Vec::from(flags.to_le_bytes());
    for line in [value.left, value.right, value.top, value.bottom, value.diagonal] {
        out.extend(line_bytes(line));
    }
    write_fill(&mut out, &value.fill);
    out
}

pub(super) fn line_bytes(line: Option<Border>) -> Vec<u8> {
    let Some(line) = line else { return vec![0; 6] };
    let mut out = vec![1 + line_code(line.kind), line.width];
    put_color(&mut out, Some(line.color));
    out
}

pub(super) fn write_fill(out: &mut Vec<u8>, fill: &Fill) {
    let flags = flag(fill.solid.is_some(), 0) | flag(fill.image.is_some(), 1) | flag(fill.gradient.is_some(), 2);
    out.extend(flags.to_le_bytes());
    if let Some(solid) = fill.solid {
        put_color(out, solid.color);
        put_color(out, solid.hatch.map(|hatch| hatch.color));
        out.extend(
            solid
                .hatch
                .map_or(-1, |hatch| i32::from(hatch.pattern) - 1)
                .to_le_bytes(),
        );
    }
    if let Some(gradient) = &fill.gradient {
        out.push(match gradient.kind {
            GradientKind::Linear => 1,
            GradientKind::Radial => 2,
            GradientKind::Conical => 3,
            GradientKind::Square => 4,
        });
        for value in [
            gradient.angle,
            gradient.center_x,
            gradient.center_y,
            gradient.steps,
            gradient.stops.len() as i32,
        ] {
            out.extend(value.to_le_bytes());
        }
        if gradient.stops.len() > 2 {
            // HWPX에는 색의 자리가 없다. 모두 0으로 두면 색이 한곳에 몰리므로 고르게 편다.
            let last = gradient.stops.len() as i32 - 1;
            for (at, &(_, position)) in gradient.stops.iter().enumerate() {
                out.extend(position.unwrap_or(at as i32 * 100 / last).to_le_bytes());
            }
        }
        for &(color, _) in &gradient.stops {
            put_color(out, Some(color));
        }
    }
    if let Some(ImageFill { image, mode, .. }) = fill.image {
        out.extend([
            mode,
            image.contrast.cast_unsigned(),
            image.brightness.cast_unsigned(),
            effect_code(image.effect),
        ]);
        out.extend(u16::try_from(image.resource.0).unwrap_or_default().to_le_bytes());
    }
    if let Some(gradient) = &fill.gradient {
        out.extend(1u32.to_le_bytes());
        out.push(gradient.step_center);
    } else {
        out.extend(0u32.to_le_bytes());
    }
    out.extend(fill.solid.map(|fill| fill.alpha));
    out.extend(fill.gradient.as_ref().map(|fill| fill.alpha));
    out.extend(fill.image.map(|fill| fill.alpha));
}
