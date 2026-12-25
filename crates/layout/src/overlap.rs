//! 글자 겹침과 덧말. 크기와 자리는 한컴이 만든 세 벌(hwp·hwpx·pdf)의 `char_overlap/hancom-mac-shapes`와 `dutmal/hancom-mac-dutmal`에서 쟀다.

use crate::measure::Measure;
use doocom_geom::{color::Color, unit::HwpUnit};
use doocom_model::{
    mark::{Overlap, OverlapOutline, Ruby, RubyPlace},
    paragraph::{Control, Setting},
    style::{CharShape, CharShapeId, StyleId, Styles},
};

/// 글자들이 차지할 수 있는 너비. 도형이나 글자 자리에 대한 비율이다.
const ROOM: f64 = 0.8;
/// 작게 쓴 글자의 가운데를 도형의 가운데에 맞춘다. 기준선에서 글자의 가운데까지의 높이(글자 크기에 대한 비율)다.
const MIDDLE: f64 = 0.36;
const WHITE: Color = Color {
    red: 255,
    green: 255,
    blue: 255,
};

/// 덧말의 크기를 정하지 않았을 때 본말에 대한 비율
const RUBY_SCALE: f64 = 0.5;
/// 덧말이 본말보다 길면 이만큼까지 좁힌다.
const RUBY_SQUEEZE: f64 = 0.5;
/// 본말의 기준선에서 덧말의 기준선까지(본말의 크기에 대한 비율). 아래가 양수다.
const RUBY_ABOVE: f64 = -0.95;
const RUBY_BELOW: f64 = 0.55;
/// 덧말이 줄을 높이는 만큼(본말의 크기에 대한 비율)
const RISES: f64 = 0.5;
const SINKS: f64 = 0.408;

/// 이어서 쓸 글 한 토막
pub(crate) struct Run {
    pub text: String,
    pub shape: CharShape,
    /// 자리의 왼쪽 끝에서
    pub x: f64,
    /// 줄의 기준선에서 내려가는 거리
    pub down: f64,
    /// 제 폭에 대한 비율
    pub stretch: f64,
}

/// 겹친 글자나 덧말이 차지하는 너비와 그 안에 쓸 것
pub(crate) struct Composed {
    pub width: i32,
    pub runs: Vec<Run>,
}

fn outline(own: OverlapOutline) -> Option<(char, bool)> {
    use OverlapOutline::*;
    Some(match own {
        None => return Option::None,
        Circle => ('◯', false),
        FilledCircle => ('●', true),
        Rectangle => ('□', false),
        FilledRectangle => ('■', true),
        Triangle => ('△', false),
        FilledTriangle => ('▲', true),
        Light => ('☼', false),
        Diamond => ('◇', false),
        FilledDiamond => ('◆', true),
        RoundedRectangle => ('▢', false),
        Recycle => ('♲', false),
        ThinRecycle => ('♺', false),
        ThickRecycle => ('♻', false),
    })
}

/// 한컴의 글꼴에만 있는, 도형의 왼쪽 반과 오른쪽 반에 숫자가 든 두 글자를 겹쳐 두 자리 수를 만든 것이면 그 도형과 수. `U+F0289`~가 동그라미, `U+F02BA`~가 네모이고, 십의 자리 아홉 다음에 일의 자리 열이 있다. 차례는 ⑨ 다음에 오는 문서에서 확인했다.
fn halves(text: &str) -> Option<(OverlapOutline, String)> {
    let mut characters = text.chars();
    let (Some(tens), Some(ones), None) = (characters.next(), characters.next(), characters.next()) else {
        return None;
    };
    let kinds = [(0xF0289, OverlapOutline::Circle), (0xF02BA, OverlapOutline::Rectangle)];
    kinds.into_iter().find_map(|(first, outline)| {
        let tens = (tens as u32).checked_sub(first).filter(|own| *own < 9)? + 1;
        let ones = (ones as u32).checked_sub(first + 9).filter(|own| *own < 10)?;
        Some((outline, format!("{tens}{ones}")))
    })
}

fn sized(shape: &CharShape, scale: f64) -> CharShape {
    CharShape {
        size: HwpUnit((f64::from(shape.size.0) * scale).round() as i32),
        ..shape.clone()
    }
}

/// 겹친 글자나 덧말인 컨트롤이면 그 모습. `shape`는 그 자리의 글자 모양이다.
pub(crate) fn composed(
    measure: &mut Measure,
    control: &Control,
    shape: &CharShape,
    styles: &Styles,
) -> Option<Composed> {
    match &control.setting {
        Some(Setting::Overlap(own)) => Some(overlap(measure, own, shape, styles)),
        Some(Setting::Ruby(own)) => Some(ruby(measure, own, shape, styles)),
        _ => None,
    }
}

fn overlap(measure: &mut Measure, own: &Overlap, shape: &CharShape, styles: &Styles) -> Composed {
    let known = |at: usize| {
        let id: Option<CharShapeId> = own.shapes.get(at).copied().flatten();
        id.and_then(|id| styles.char_shape(id))
    };
    let first = known(0).unwrap_or(shape);
    let halves = halves(&own.text);
    let (frame, text, spread) = match &halves {
        Some((frame, number)) => (*frame, number.as_str(), true),
        None => (own.outline, own.text.as_str(), own.spread),
    };
    let frame = outline(frame);
    let body = if own.outline == OverlapOutline::None {
        first
    } else {
        shape
    };
    // 도형이 없어도 도형 하나만큼의 자리를 갖는다.
    let whole = measure.character(frame.map_or('◯', |(own, _)| own), Some(body), styles);
    let mut width = f64::from(whole.advance());
    // 도형 안의 글자만 크기를 바꾼다.
    let scale = match (frame, &halves) {
        (Some(_), None) => (1.0 + f64::from(own.size) / 10.0).max(0.1),
        (Some(_), Some(_)) => 0.6,
        (None, _) => 1.0,
    };
    let mut letters: Vec<(String, CharShape, f64)> = vec![];
    for (at, letter) in text.chars().enumerate() {
        let mut look = sized(known(at).unwrap_or(first), scale);
        if frame.is_some_and(|(_, filled)| filled) {
            look.color = WHITE;
        }
        let advance = f64::from(measure.character(letter, Some(&look), styles).advance());
        letters.push((letter.to_string(), look, advance));
    }
    if frame.is_none() {
        width = letters.iter().map(|(.., own)| *own).fold(width, f64::max);
    }
    let down = MIDDLE * (scale - 1.0) * f64::from(body.size.0);
    let mut runs = vec![];
    if let Some((character, _)) = frame {
        runs.push(Run {
            text: character.to_string(),
            shape: body.clone(),
            x: 0.0,
            down: 0.0,
            stretch: 1.0,
        });
    }
    let total: f64 = letters.iter().map(|(.., own)| own).sum();
    let stretch = if spread {
        (ROOM * width / total.max(1.0)).min(1.0)
    } else {
        1.0
    };
    let mut x = (width - total * stretch) / 2.0;
    for (text, shape, advance) in letters {
        let own = Run {
            text,
            shape,
            // 겹치는 글자들은 저마다 가운데에 놓인다.
            x: if spread { x } else { (width - advance) / 2.0 },
            down,
            stretch,
        };
        x += advance * stretch;
        runs.push(own);
    }
    Composed {
        width: width as i32,
        runs,
    }
}

fn ruby(measure: &mut Measure, own: &Ruby, shape: &CharShape, styles: &Styles) -> Composed {
    let mut widths = |text: &str, shape: &CharShape| -> f64 {
        let own = text
            .chars()
            .map(|c| measure.character(c, Some(shape), styles).advance());
        own.map(f64::from).sum()
    };
    let scale = match own.size {
        0 => RUBY_SCALE,
        own => f64::from(own) / 100.0,
    };
    // 스타일을 정하지 않았으면(0) 본말의 모양을 따른다. 크기는 언제나 본말에 맞춘다.
    let look = Some(own.style)
        .filter(|id| *id != StyleId(0))
        .and_then(|id| styles.char_shape(styles.named.get(id.0 as usize)?.char_shape));
    let small = CharShape {
        size: sized(shape, scale).size,
        ..look.unwrap_or(shape).clone()
    };
    let (width, above) = (widths(&own.text, shape), widths(&own.above, &small));
    let stretch = (width / above.max(1.0)).clamp(RUBY_SQUEEZE, 1.0);
    let size = f64::from(shape.size.0);
    let down = match own.place {
        RubyPlace::Top => RUBY_ABOVE,
        RubyPlace::Bottom => RUBY_BELOW,
        // 성진: 가운데에 놓은 덧말이 든 문서가 없어 위에 놓는다. 문서가 나오면 잰다.
        RubyPlace::Center => RUBY_ABOVE,
    };
    let runs = vec![
        Run {
            text: own.text.clone(),
            shape: shape.clone(),
            x: 0.0,
            down: 0.0,
            stretch: 1.0,
        },
        Run {
            text: own.above.clone(),
            shape: small,
            // 좁혀도 본말보다 길면 본말의 왼쪽 끝에서 시작해 오른쪽으로 넘친다.
            x: ((width - above * stretch) / 2.0).max(0.0),
            down: down * size,
            stretch,
        },
    ];
    Composed {
        width: width as i32,
        runs,
    }
}

/// 덧말 때문에 줄이 높아지는 만큼. 기준선 위와 아래다. `height`는 줄의 글자 크기다.
pub(crate) fn ruby_room<'a>(controls: impl Iterator<Item = &'a Control>, height: HwpUnit) -> (HwpUnit, HwpUnit) {
    let (mut above, mut below) = (0.0f64, 0.0f64);
    for own in controls {
        match &own.setting {
            Some(Setting::Ruby(own)) if own.place == RubyPlace::Bottom => below = SINKS,
            Some(Setting::Ruby(_)) => above = RISES,
            _ => {}
        }
    }
    // 위아래에 모두 있으면 한글은 위의 것만큼만 높인다.
    if above > 0.0 {
        below = 0.0;
    }
    let of = |own: f64| HwpUnit((f64::from(height.0) * own).round() as i32);
    (of(above), of(below))
}
