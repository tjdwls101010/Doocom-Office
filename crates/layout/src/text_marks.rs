//! 글자의 꾸밈: 첨자와 위치, 그림자, 양각, 밑줄, 취소선, 음영. 규칙은 `docs/layout-rules.md`의 「글자 꾸밈」에 있다.

use crate::{
    decor::{DOT, DOWNWARD, boxed, filled, line, polyline},
    pages::Glyph,
    scene::Mark,
};
use doocom_geom::{
    color::Color,
    drawing::{Cap, Item, Paint, Path, Point, Rect, Segment, Stroke},
};
use doocom_model::{
    field::FieldKind,
    paragraph::{Control, Paragraph, Setting},
    source_token::SourceToken,
    style::{BorderFill, CharShape, LineKind, Relief, Script, ScriptPosition, Styles, UnderlinePlace},
};

/// 글자 상자의 위와 아래. 기준선에서 잰, 글자 크기에 대한 비율이다.
const ABOVE: f64 = 0.85;
const BELOW: f64 = 0.15;
/// 규칙 "선의 굵기": 글자 크기의 4%를 600dpi의 점으로 반올림한다.
const LINE: f64 = 0.04;
/// 위·아래 첨자의 크기와, 본문 글자의 크기로 잰 기준선의 이동(아래가 양수)
const SCRIPT_SCALE: f64 = 0.64;
const RAISED: f64 = -0.44;
const LOWERED: f64 = 0.12;

/// 글자를 그릴 크기와, 줄의 기준선에서 내려가는 거리
pub(crate) fn placed(shape: &CharShape, script: Script, size: f64) -> (f64, f64) {
    let moved = -f64::from(shape.offset[script]) / 100.0 * size;
    match shape.script_position {
        Some(ScriptPosition::Superscript) => (size * SCRIPT_SCALE, moved + size * RAISED),
        Some(ScriptPosition::Subscript) => (size * SCRIPT_SCALE, moved + size * LOWERED),
        None => (size, moved),
    }
}

/// 글자 아래에 먼저 그리는 사본들: 그림자와, 양각·음각의 두 면
pub(crate) fn copies(glyph: &Glyph, shape: &CharShape) -> Vec<Glyph> {
    let copy = |x: f64, y: f64, color: Color| Glyph {
        x: glyph.x + x,
        y: glyph.y + y,
        color,
        ..*glyph
    };
    let mut out = vec![];
    if let Some(shadow) = shape.shadow {
        let steps = |percent: i8| (f64::from(percent) / 100.0 * glyph.size / DOT).trunc();
        let (x, y) = (steps(shadow.x), steps(shadow.y));
        // 규칙 "이어진 그림자": 한 점마다 겹쳐 그려 글자까지 잇는다.
        let count = if shadow.continuous {
            x.abs().max(y.abs()).max(1.0)
        } else {
            1.0
        };
        for step in (1..=count as u32).rev() {
            let part = f64::from(step) / count;
            out.push(copy((x * part).round() * DOT, (y * part).round() * DOT, shadow.color));
        }
    }
    if let Some(relief) = shape.relief {
        // 성진: 두 면의 거리는 15~20pt에서 잰 0.02em이다. 30pt의 한 문서는 0.04em이었다. 문서가 더 나오면 식을 다시 정한다.
        let far = (glyph.size * 0.02 / DOT).round().max(1.0) * DOT;
        let gray = Color {
            red: 0x99,
            green: 0x99,
            blue: 0x99,
        };
        let white = Color {
            red: 0xff,
            green: 0xff,
            blue: 0xff,
        };
        let (first, second) = match relief {
            Relief::Raised => (gray, white),
            Relief::Sunken => (white, gray),
        };
        out.push(copy(far, far, first));
        out.push(copy(-far, -far, second));
    }
    out
}

/// 줄 하나에서 모양이 같은 글자들이 이어진 구간
pub(crate) struct Stretch<'a> {
    pub left: f64,
    pub right: f64,
    /// 줄의 기준선
    pub base: f64,
    pub size: f64,
    pub shape: &'a CharShape,
    pub highlight: Option<Color>,
}

const RED: Color = Color {
    red: 255,
    green: 0,
    blue: 0,
};
/// 메모를 단 글의 바탕. 한글이 새 문서에 적는 메모 모양의 색이다.
const MEMO: Color = Color {
    red: 0xCC,
    green: 0xFF,
    blue: 0x99,
};

/// 누름틀의 안내문은 빨간 기울임꼴이다.
pub(crate) fn guide_shape(shape: &CharShape) -> CharShape {
    CharShape {
        color: RED,
        italic: true,
        ..shape.clone()
    }
}

/// 변경 추적으로 지운 글의 취소선이나 넣은 글의 밑줄
pub(crate) fn changed(deleted: bool, own: &Stretch<'_>) -> Vec<Item> {
    let down = if deleted { -0.35 } else { BELOW };
    let y = own.base + down * own.size;
    stroke(LineKind::Solid, RED, thickness(own.size), own.left, own.right, y)
}

/// 글자 자리마다의 형광펜 색. 형광펜이 없는 문단이면 비어 있다. 메모를 단 글도 화면에서는 칠한다. 한글은 메모를 인쇄하지 않는다(문서 4개의 메모 28개).
///
/// 성진: 앞 문단에서 이어진 형광펜은 칠하지 않는다. 한 문단만 보고 그리므로 그 색을 모른다. 그런 문서를 보면 배치할 때 문단에 적어 둔다.
pub(crate) fn highlights(paragraph: &Paragraph, printing: bool) -> Vec<Option<Color>> {
    let color = |own: &Control| match &own.setting {
        Some(Setting::Highlight(color)) => Some(*color),
        Some(Setting::Field(field)) if field.kind == FieldKind::Memo && !printing => Some(MEMO),
        _ => None,
    };
    let controls = || paragraph.controls().filter(|(_, own)| own.pair.is_some());
    if !controls().any(|(_, own)| color(own).is_some()) {
        return vec![];
    }
    let mut out = vec![None; paragraph.len()];
    let mut open: Vec<(Option<SourceToken>, Color)> = vec![];
    let mut from = 0;
    for (at, own) in controls() {
        out[from..at].fill(open.last().map(|(_, color)| *color));
        from = at;
        match color(own) {
            Some(color) => open.push((own.pair, color)),
            None => open.retain(|(pair, _)| *pair != own.pair),
        }
    }
    out[from..].fill(open.last().map(|(_, color)| *color));
    out
}

/// 글자 뒤의 음영과 형광펜과 글자 테두리
pub(crate) fn behind(stretches: &[Stretch<'_>], styles: &Styles) -> Vec<Mark> {
    let mut out = vec![];
    for own in stretches {
        let area = [
            own.left,
            own.base - ABOVE * own.size,
            own.right,
            own.base + BELOW * own.size,
        ];
        // 규칙 "형광펜": 글자 음영과 같은 네모를 음영 위에 칠한다.
        let faces = [own.shape.shade, own.highlight].into_iter().flatten();
        out.extend(faces.map(|color| Mark::Item(filled(area, color))));
        let border: Option<&BorderFill> = own.shape.border_fill.and_then(|id| styles.border_fills.get(id.0));
        if let Some(border) = border {
            let [x, y, right, bottom] = area;
            let area = Rect {
                x,
                y,
                width: right - x,
                height: bottom - y,
            };
            out.extend(boxed(area, border));
        }
    }
    out
}

/// 글자 위에 긋는 밑줄과 취소선
pub(crate) fn front(stretches: &[Stretch<'_>]) -> Vec<Item> {
    let mut out = vec![];
    // 규칙 "밑줄은 줄에서 하나": 크기가 다른 글자가 섞여도 이어진 밑줄은 가장 큰 글자에 맞춘 한 높이와 한 굵기로 긋는다.
    let mut at = 0;
    while at < stretches.len() {
        let Some(underline) = stretches[at].shape.underline else {
            at += 1;
            continue;
        };
        let run = stretches[at..]
            .iter()
            .take_while(|own| own.shape.underline == Some(underline))
            .count();
        let run = &stretches[at..at + run];
        at += run.len();
        let size = run.iter().map(|own| own.size).fold(0.0, f64::max);
        let (left, right, base) = (run[0].left, run[run.len() - 1].right, run[0].base);
        let width = thickness(size);
        // 선의 자리는 글자 상자에 닿는 변으로 정한다.
        let y = match underline.place {
            UnderlinePlace::Below => base + BELOW * size + width / 2.0,
            UnderlinePlace::Center => base - 0.35 * size,
            UnderlinePlace::Above => base - ABOVE * size - width / 2.0,
        };
        if is_wave(underline.kind) {
            // 규칙 "물결": 아래 밑줄이면 기준선 아래 0.108em에서 시작한다.
            let top = y - width / 2.0 - (BELOW - WAVE) * size;
            out.push(wave(underline.kind, underline.color, size, left, right, top));
            continue;
        }
        out.extend(stroke(underline.kind, underline.color, width, left, right, y));
    }
    for own in stretches {
        let Some(strike) = own.shape.strike else { continue };
        // 규칙 "그리지 않는 취소선": 가운데 밑줄이 있으면 취소선은 그리지 않고, 입체 취소선은 한글도 그리지 않는다.
        let covered = own
            .shape
            .underline
            .is_some_and(|line| line.place == UnderlinePlace::Center);
        if covered
            || matches!(
                strike.kind,
                LineKind::Thick3d | LineKind::Thick3dReversed | LineKind::Thin3d | LineKind::Thin3dReversed
            )
        {
            continue;
        }
        if is_wave(strike.kind) {
            let top = own.base - 0.35 * own.size - WAVE * own.size;
            out.push(wave(strike.kind, strike.color, own.size, own.left, own.right, top));
            continue;
        }
        out.extend(stroke(
            strike.kind,
            strike.color,
            thickness(own.size),
            own.left,
            own.right,
            own.base - 0.35 * own.size,
        ));
    }
    out
}

/// 탭의 빈자리를 채우는 선. 기준선에서 글자 크기의 0.35배 위이고 굵기는 2.5%다(문서 1개의 두 줄).
pub(crate) fn leader(kind: LineKind, color: Color, size: f64, left: f64, right: f64, base: f64) -> Vec<Item> {
    let width = (0.025 * size / DOT).round().max(1.0) * DOT;
    stroke(kind, color, width, left, right, base - 0.35 * size)
}

/// 규칙 "동그라미로 채운 탭": 지름이 글자 크기의 0.077배인 동그라미를 0.2135배마다, 앞 글자에서 0.2배 떨어진 곳부터 놓는다(문서 1개의 세 줄).
pub(crate) fn dotted_leader(color: Color, size: f64, left: f64, right: f64, base: f64) -> Option<Item> {
    let (width, step) = (0.077 * size, 0.2135 * size);
    let from = left + 0.2 * size + width / 2.0;
    let count = ((right - step - from) / step).floor();
    if count < 0.0 {
        return None;
    }
    let y = base - 0.376 * size;
    // 길이가 0인 선의 둥근 끝이 동그라미다.
    let stroke = Stroke {
        paint: Paint { color, opacity: 1.0 },
        width,
        cap: Cap::Round,
        join: Default::default(),
        dash: vec![0.0, step],
    };
    Some(Item::Path(Path {
        segments: vec![
            Segment::Move(Point { x: from, y }),
            // 마지막 동그라미까지 들게 조금 더 간다.
            Segment::Line(Point {
                x: from + (count + 0.1) * step,
                y,
            }),
        ],
        stroke: Some(stroke),
        ..Path::default()
    }))
}

/// 물결 반쪽의 너비이자 높이. 글자 크기에 대한 비율이다.
const WAVE: f64 = 0.108;

fn is_wave(kind: LineKind) -> bool {
    matches!(kind, LineKind::Wave | LineKind::DoubleWave)
}

/// 톱니처럼 꺾이는 물결선. 이중이면 굵기의 세 배 아래에 하나를 더 긋는다.
fn wave(kind: LineKind, color: Color, size: f64, left: f64, right: f64, top: f64) -> Item {
    let width = (0.024 * size / DOT).round().max(1.0) * DOT;
    let step = (WAVE * size / DOT).round().max(1.0) * DOT;
    let count = if kind == LineKind::DoubleWave { 2 } else { 1 };
    let mut segments = vec![];
    for index in 0..count {
        let top = top + f64::from(index) * 3.0 * width;
        let mut x = left;
        let mut low = true;
        segments.push(Segment::Move(Point { x, y: top + step }));
        while x < right {
            let next = (x + step).min(right);
            let part = (next - x) / step;
            let y = if low {
                top + step * (1.0 - part)
            } else {
                top + step * part
            };
            segments.push(Segment::Line(Point { x: next, y }));
            (x, low) = (next, !low);
        }
    }
    polyline(segments, color, width)
}

fn thickness(size: f64) -> f64 {
    (LINE * size / DOT).round().max(1.0) * DOT
}

fn stroke(kind: LineKind, color: Color, width: f64, left: f64, right: f64, y: f64) -> Vec<Item> {
    // 이중선은 두 줄이 저마다 선 하나의 굵기에 가깝다.
    let whole = match kind {
        LineKind::Double => (width * 0.7 / DOT).round().max(1.0) * 4.0,
        LineKind::ThinThick | LineKind::ThickThin | LineKind::ThinThickThin => width / DOT * 4.0,
        _ => width / DOT,
    };
    let (from, to) = (Point { x: left, y }, Point { x: right, y });
    line(kind, color, whole, from, to, DOWNWARD).collect()
}
