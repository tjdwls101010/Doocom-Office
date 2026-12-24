//! 한글 차트의 색. 문서에 테마가 없으므로 이름으로 적힌 색은 늘 이 값이다.

use doocom_geom::color::Color;

const fn rgb(red: u8, green: u8, blue: u8) -> Color {
    Color { red, green, blue }
}

pub const WHITE: Color = rgb(255, 255, 255);
/// 축·눈금선·바깥 테두리의 기본 색
pub const RULE: Color = rgb(134, 134, 134);
/// 시가보다 종가가 낮은 막대
pub const DOWN: Color = rgb(64, 64, 64);

const ACCENTS: [Color; 6] = [
    rgb(97, 130, 214),
    rgb(255, 132, 58),
    rgb(178, 178, 178),
    rgb(255, 215, 0),
    rgb(40, 155, 110),
    rgb(157, 92, 187),
];

/// 계열이나 조각의 기본 색. 일곱째부터는 확인한 문서가 없어 앞의 색을 어둡게 되풀이한다.
pub fn accent(index: usize) -> Color {
    let color = ACCENTS[index % ACCENTS.len()];
    match index / ACCENTS.len() {
        0 => color,
        1 => shade(color, 0.6),
        _ => shade(color, 0.8),
    }
}

pub const NAMED_COUNT: usize = ACCENTS.len();

pub fn shade(color: Color, factor: f64) -> Color {
    let scale = |v: u8| (f64::from(v) * factor).round().clamp(0.0, 255.0) as u8;
    rgb(scale(color.red), scale(color.green), scale(color.blue))
}

pub fn scheme(name: &str) -> Option<Color> {
    Some(match name {
        "tx1" | "dk1" => Color::BLACK,
        "bg1" | "lt1" => WHITE,
        _ => {
            let index: usize = name.strip_prefix("accent")?.parse().ok()?;
            *ACCENTS.get(index.checked_sub(1)?)?
        }
    })
}

/// 밝기를 HSL에서 `lum · modulate + offset`으로 바꾼다(ECMA-376 20.1.2.3.20의 lumMod와 lumOff).
pub fn luminance(color: Color, modulate: f64, offset: f64) -> Color {
    let [r, g, b] = [color.red, color.green, color.blue].map(|v| f64::from(v) / 255.0);
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let light = (high + low) / 2.0;
    let chroma = high - low;
    let saturation = if chroma == 0.0 {
        0.0
    } else {
        chroma / (1.0 - (2.0 * light - 1.0).abs())
    };
    let hue = if chroma == 0.0 {
        0.0
    } else if high == r {
        ((g - b) / chroma).rem_euclid(6.0)
    } else if high == g {
        (b - r) / chroma + 2.0
    } else {
        (r - g) / chroma + 4.0
    };
    let light = (light * modulate + offset).clamp(0.0, 1.0);
    let chroma = (1.0 - (2.0 * light - 1.0).abs()) * saturation;
    let middle = chroma * (1.0 - (hue % 2.0 - 1.0).abs());
    let (r, g, b) = match hue as u32 {
        0 => (chroma, middle, 0.0),
        1 => (middle, chroma, 0.0),
        2 => (0.0, chroma, middle),
        3 => (0.0, middle, chroma),
        4 => (middle, 0.0, chroma),
        _ => (chroma, 0.0, middle),
    };
    let [red, green, blue] = [r, g, b].map(|v| ((v + light - chroma / 2.0) * 255.0).round().clamp(0.0, 255.0) as u8);
    rgb(red, green, blue)
}
