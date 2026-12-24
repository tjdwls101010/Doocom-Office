//! 문단 하나를 줄로 나누고 줄마다 높이를 정한다.
//!
//! 성진: 한글의 규칙 가운데 큰 것만 있다. 금칙 문자의 전체 목록, 최소 공백의 정확한 계산, 어절이 줄보다 길 때의 처리는 M3에서 한글이 저장한 줄과 맞춰 고친다.

use crate::measure::{Cell, script_of};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    paragraph::Paragraph,
    stored_layout::Line,
    style::{BreakUnit, LineSpacing, ParaShape, Script, Styles},
};

/// 줄의 첫 조각이자 마지막 조각이라는 표시(명세 표 62의 17번과 18번 비트)
const WHOLE_LINE: u32 = 0b11 << 17;

/// 기준선은 줄 높이의 85% 자리다. 한글이 저장한 글자만 있는 줄이 모두 이 비율이다.
const BASELINE_PERCENT: i32 = 85;

const NOT_AT_START: &str = ")]}>.,!?:;%'\"’”〉》」』】〕、。·…°′″℃，．！？：；）］｝";
const NOT_AT_END: &str = "([{<‘“〈《「『【〔（［｛$￦";

/// 줄마다의 배치. 위치(`top`)는 정하지 않는다.
pub fn break_lines(paragraph: &Paragraph, cells: &[Cell], styles: &Styles, column: HwpUnit) -> Vec<Line> {
    let shape = styles.para_shape(paragraph.para_shape);
    let left = shape.map_or(HwpUnit::ZERO, |s| styles.length(s.margin_left));
    let width = column - left - shape.map_or(HwpUnit::ZERO, |s| styles.length(s.margin_right));
    let mut starts = vec![0];
    while let Some(next) = next_line(cells, starts[starts.len() - 1], starts.len() == 1, width, shape, styles) {
        starts.push(next);
    }
    let end_of = |index: usize| starts.get(index + 1).copied().unwrap_or(cells.len());
    let line = |(index, start): (usize, &usize)| {
        let height = tallest(paragraph, styles, *start, end_of(index));
        Line {
            start: *start,
            top: HwpUnit::ZERO,
            height,
            text_height: height,
            baseline: HwpUnit(height.0.saturating_mul(BASELINE_PERCENT) / 100),
            spacing: spacing(shape.map_or(LineSpacing::Percent(160), |s| s.line_spacing), height),
            left,
            width,
            flags: WHOLE_LINE,
        }
    };
    starts.iter().enumerate().map(line).collect()
}

/// 규칙 "들여쓰기의 한도": 들여 쓰고 남는 폭이 이보다 좁으면 한글은 들여 쓰지 않는다. 0.2인치다.
const LEAST_ROOM: i32 = 1440;

/// 너비가 `width`인 줄에서 들여 쓰는 만큼. 들여쓰기는 첫 줄을, 내어쓰기는 나머지 줄을 좁힌다.
pub fn indent_of(shape: Option<&ParaShape>, styles: &Styles, width: HwpUnit, first: bool) -> HwpUnit {
    let indent = shape.map_or(0, |s| styles.length(s.indent).0);
    let own = if first {
        indent.max(0)
    } else {
        indent.saturating_neg().max(0)
    };
    if width.0.saturating_sub(own) < LEAST_ROOM {
        return HwpUnit::ZERO;
    }
    HwpUnit(own)
}

fn next_line(
    cells: &[Cell],
    start: usize,
    first: bool,
    width: HwpUnit,
    shape: Option<&ParaShape>,
    styles: &Styles,
) -> Option<usize> {
    let room = f64::from((width - indent_of(shape, styles, width, first)).0);
    let unit = shape.map_or(BreakUnit::Word, |s| s.hangul_break);
    let shrink = 1.0 - f64::from(shape.map_or(0, |s| s.condense).min(100)) / 100.0;
    let mut used = 0.0;
    let mut candidate = None;
    for (at, cell) in cells.iter().enumerate().skip(start) {
        let c = cell.character;
        if c == Some('\n') {
            return Some(at + 1);
        }
        let space = c == Some(' ');
        used += f64::from(cell.width) * if space { shrink } else { 1.0 };
        // 줄 끝의 빈칸은 넘쳐도 그 줄에 매달린다.
        if used > room && !space && c.is_some() && at > start {
            return Some(candidate.unwrap_or(at));
        }
        if can_break_after(cells, at, unit) {
            candidate = Some(at + 1);
        }
    }
    None
}

/// `at`과 그다음 글자 사이에서 줄을 나눌 수 있는가
fn can_break_after(cells: &[Cell], at: usize, unit: BreakUnit) -> bool {
    // 보충 문자의 둘째 단위는 글자가 없는 칸이다. 그 앞에서는 나누지 않고, 그 뒤에서는 앞 단위의 글자로 본다.
    let is_second = |at: usize| {
        cells.get(at).is_some_and(|cell| cell.character.is_none())
            && at.checked_sub(1).is_some_and(|before| is_supplementary(&cells[before]))
    };
    if is_second(at + 1) {
        return false;
    }
    let current = cells[if is_second(at) { at - 1 } else { at }].character;
    let (Some(current), Some(next)) = (current, following(cells, at)) else {
        return false;
    };
    if next == ' ' {
        return false;
    }
    if current == ' ' || current == '\t' {
        return true;
    }
    if NOT_AT_START.contains(next) || NOT_AT_END.contains(current) {
        return false;
    }
    let ideographic = |c| matches!(script_of(c), Script::Hangul | Script::Hanja | Script::Japanese);
    unit == BreakUnit::Character && (ideographic(current) || ideographic(next))
}

fn is_supplementary(cell: &Cell) -> bool {
    cell.character.is_some_and(|c| c.len_utf16() == 2)
}

fn following(cells: &[Cell], at: usize) -> Option<char> {
    cells.get(at + 1..)?.iter().find_map(|cell| cell.character)
}

fn tallest(paragraph: &Paragraph, styles: &Styles, start: usize, end: usize) -> HwpUnit {
    let runs = paragraph.shapes();
    let covering = |index: usize| runs.get(index + 1).is_none_or(|next| next.start > start);
    let in_line = runs
        .iter()
        .enumerate()
        .filter(|(index, run)| covering(*index) && (run.start < end || run.start <= start));
    let sizes = in_line.filter_map(|(_, run)| Some(styles.char_shape(run.shape)?.size));
    sizes.max().unwrap_or(HwpUnit(1000))
}

fn spacing(setting: LineSpacing, height: HwpUnit) -> HwpUnit {
    match setting {
        LineSpacing::Percent(percent) => {
            let extra = i64::from(height.0) * (i64::from(percent) - 100) / 100;
            HwpUnit(extra.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
        }
        LineSpacing::Fixed(total) => total - height,
        LineSpacing::BetweenLines(gap) => gap,
        LineSpacing::AtLeast(total) => (total - height).max(HwpUnit::ZERO),
    }
}
