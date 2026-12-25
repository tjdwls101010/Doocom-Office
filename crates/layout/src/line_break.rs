//! 문단 하나를 줄로 나누고 줄마다 높이를 정한다. 규칙마다의 근거와 확인한 수는 `docs/layout-rules.md`에 있다.

use crate::{
    measure::{Cell, Measure, OBJECT_CHARACTER},
    overlap::ruby_room,
    tabs::TabRuler,
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    paragraph::{ControlKind, Paragraph},
    stored_layout::Line,
    style::{BreakUnit, LatinBreak, LineSpacing, ParaShape, Styles, VerticalAlignment, Wrap},
};

/// 줄의 첫 조각이자 마지막 조각이라는 표시(명세 표 62의 17번과 18번 비트)
const WHOLE_LINE: u32 = 0b11 << 17;

/// 규칙 "기준선": 줄에서 글자를 맞추는 선의 높이(줄 높이에 대한 비율). 글자마다 같은 비율의 자리가 이 선에 온다. 보통은 85%이고, 문단의 세로 정렬이 위·가운데·아래면 0·50·100%다.
pub fn baseline_of(shape: Option<&ParaShape>) -> f64 {
    match shape.map_or(VerticalAlignment::Baseline, |shape| shape.vertical_alignment) {
        VerticalAlignment::Baseline => BASELINE,
        VerticalAlignment::Top => 0.0,
        VerticalAlignment::Center => 0.5,
        VerticalAlignment::Bottom => 1.0,
    }
}

/// 글자의 기준선은 글자 크기의 85% 자리다.
pub const BASELINE: f64 = 0.85;

/// 폭과 높이를 맞추는 격자. 1/1800인치다.
const GRID: i32 = 4;

/// 규칙 "금칙": 줄 머리에 오지 않는 글자. 한글이 저장한 문서에 들어 있는 목록이다. `"` `'` `/` `-` `ㆍ` `‧`는 여기 없고, 저장된 줄에서도 그 앞에서 나뉜다.
const NOT_AT_START: &str = "!%),.:;>?]^`}~°·’”․‥…‰‱′″‴‵‶‷℃℉、。〃々〉》」』】〕〗〙〛ぁぃぅぇぉっゃゅょゎ゛゜ゝゞァィゥェォッャュョヮヵヶ・ーヽヾ！％），．：；＞？］＾｀｝～｣･";
/// 줄 끝에 오지 않는 글자
const NOT_AT_END: &str = "$(<[\\{¢£¤¥§৲৳฿‘“₠₡₢₣₤₥₦₧₨₩₪₫€〈《「『【〔〖〘〚＄（＜［＼｛｢￠￡￥￦";

/// 줄마다의 배치. 위치(`top`)는 정하지 않는다.
/// `wrap`은 문단이 든 칸의 설정이다. "한 줄로 입력"인 칸에서는 줄 나눔 글자에서만 나눈다.
pub fn break_lines(
    measure: &mut Measure,
    paragraph: &Paragraph,
    styles: &Styles,
    column: HwpUnit,
    wrap: Wrap,
) -> Vec<Line> {
    Shaper::new(measure, paragraph, styles, &[], wrap).lines(measure, 0, column)
}

/// 글자처럼 취급한 개체의 자리와 높이(바깥 여백까지)
pub type Inlines<'a> = &'a [(usize, HwpUnit)];

/// 폭을 재 둔 문단. 줄을 하나씩, 줄마다 다른 너비로도 나눌 수 있다.
pub struct Shaper<'a> {
    paragraph: &'a Paragraph,
    styles: &'a Styles,
    inlines: Inlines<'a>,
    wrap: Wrap,
    cells: Vec<Cell>,
    /// 문단 머리의 번호나 글머리표의 글자 크기
    head: HwpUnit,
}

impl<'a> Shaper<'a> {
    pub fn new(
        measure: &mut Measure,
        paragraph: &'a Paragraph,
        styles: &'a Styles,
        inlines: Inlines<'a>,
        wrap: Wrap,
    ) -> Self {
        let head = measure.head(paragraph, styles);
        let head = head.and_then(|head| Some(styles.char_shape(head.shape)?.size));
        Shaper {
            paragraph,
            styles,
            inlines,
            wrap,
            cells: measure.cells(paragraph, styles),
            head: head.unwrap_or_default(),
        }
    }

    /// `start`부터 문단 끝까지, 너비가 `column`인 단에서 나눈 줄들
    pub fn lines(&self, measure: &mut Measure, start: usize, column: HwpUnit) -> Vec<Line> {
        let shape = self.styles.para_shape(self.paragraph.para_shape);
        let left = shape.map_or(HwpUnit::ZERO, |s| self.styles.length(s.margin_left));
        let right = shape.map_or(HwpUnit::ZERO, |s| self.styles.length(s.margin_right));
        self.lines_in(measure, start, left, line_width(column, left, right), usize::MAX)
            .0
    }

    /// 단의 왼쪽 끝에서 `left`만큼 떨어진 `width`에 줄 하나. 그 줄로 문단이 끝나지 않으면 다음 줄이 시작하는 자리도 낸다.
    pub fn line(&self, measure: &mut Measure, start: usize, left: HwpUnit, width: HwpUnit) -> (Line, Option<usize>) {
        let width = HwpUnit(width.0.div_euclid(GRID) * GRID);
        let (lines, next) = self.lines_in(measure, start, left, width, 1);
        (lines[0], next)
    }

    fn lines_in(
        &self,
        measure: &mut Measure,
        start: usize,
        left: HwpUnit,
        width: HwpUnit,
        most: usize,
    ) -> (Vec<Line>, Option<usize>) {
        let shape = self.styles.para_shape(self.paragraph.para_shape);
        let indents = measure.indents(self.paragraph, self.styles, width);
        let mut breaker = Breaker::new(&self.cells, shape, self.styles, left, width, indents);
        breaker.one_line |= self.wrap != Wrap::Break;
        let mut out = vec![];
        let mut at = start;
        loop {
            let next = breaker.next_line(at, at == 0).map(|next| self.before_marks(at, next));
            out.push(self.line_at(at, next, left, width));
            match next {
                Some(next) if out.len() < most => at = next,
                next => return (out, next),
            }
        }
    }

    /// `next` 바로 앞의 폭 없는 표시(형광펜, 변경 추적)는 뒤의 글자와 함께 다음 줄로 간다. 파일의 줄 위치는 표시를 세지 않아 읽을 때 늘 그렇게 읽힌다.
    fn before_marks(&self, start: usize, next: usize) -> usize {
        if self.cells[next - 1].character.is_some() {
            return next;
        }
        let marks = self.paragraph.controls();
        let marks = marks
            .filter(|(at, own)| (start + 1..next).contains(at) && own.kind == ControlKind::Mark && own.pair.is_some());
        let marks: Vec<usize> = marks.map(|(at, _)| at).collect();
        let joined = marks.iter().rev().zip(1..).take_while(|(at, back)| **at + back == next);
        next - joined.count()
    }

    fn line_at(&self, start: usize, end: Option<usize>, left: HwpUnit, width: HwpUnit) -> Line {
        let shape = self.styles.para_shape(self.paragraph.para_shape);
        let text = tallest(self.paragraph, self.styles, start, end);
        // 규칙 "번호의 높이": 문단 머리의 번호가 글보다 크면 첫 줄이 번호의 크기를 따른다.
        let text = if start == 0 { text.max(self.head) } else { text };
        let own = self
            .inlines
            .iter()
            .filter(|(at, _)| *at >= start && end.is_none_or(|end| *at < end));
        let height = own.map(|(_, height)| *height).fold(text, HwpUnit::max);
        // 규칙 "덧말의 줄": 위에 붙인 덧말은 줄을 글자 크기의 절반만큼, 아래에 붙인 것은 0.408배만큼 높이고, 비율로 정한 줄 간격도 늘어난 높이에서 구한다.
        let controls = self.paragraph.controls();
        let controls = controls.filter(|(at, _)| *at >= start && end.is_none_or(|end| *at < end));
        let (above, below) = ruby_room(controls.map(|(_, own)| &**own), text);
        let room = above + below;
        Line {
            start,
            top: HwpUnit::ZERO,
            height,
            text_height: height + room,
            baseline: HwpUnit((f64::from(height.0) * baseline_of(shape)).round() as i32) + above,
            spacing: spacing(shape.map_or(LineSpacing::Percent(160), |s| s.line_spacing), text + room),
            left,
            width,
            flags: WHOLE_LINE,
        }
    }
}

/// 규칙 "들여쓰기의 한도": 들여 쓰고 남는 폭이 이보다 좁으면 한글은 들여 쓰지 않는다. 0.2인치다.
const LEAST_ROOM: i32 = 1440;

/// 규칙 "줄 너비": 단이나 칸의 안쪽 너비를 격자로 내린 뒤 여백을 뺀다. 0.2인치보다 좁아지지 않는다.
fn line_width(column: HwpUnit, left: HwpUnit, right: HwpUnit) -> HwpUnit {
    let whole = HwpUnit(column.0.div_euclid(GRID) * GRID);
    (whole - left - right).max(HwpUnit(LEAST_ROOM))
}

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

/// 앞에 놓인 것. 줄 머리의 폭 없는 컨트롤은 놓인 것으로 치지 않는다.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Placed(char);

struct Breaker<'a> {
    cells: &'a [Cell],
    /// 첫 줄과 나머지 줄에서 쓸 수 있는 폭
    rooms: [i64; 2],
    tabs: [TabRuler; 2],
    hangul: BreakUnit,
    latin: LatinBreak,
    condense: i64,
    /// 줄 나눔 글자에서만 나눈다.
    one_line: bool,
}

impl<'a> Breaker<'a> {
    fn new(
        cells: &'a [Cell],
        shape: Option<&ParaShape>,
        styles: &Styles,
        left: HwpUnit,
        width: HwpUnit,
        indents: [HwpUnit; 2],
    ) -> Breaker<'a> {
        Breaker {
            cells,
            rooms: indents.map(|indent| i64::from((width - indent).0)),
            tabs: indents.map(|indent| TabRuler::new(shape, styles, left, left + indent, width - indent)),
            hangul: shape.map_or(BreakUnit::Word, |s| s.hangul_break),
            latin: shape.map_or(LatinBreak::Word, |s| s.latin_break),
            condense: shape.map_or(0, |s| i64::from(s.condense.min(100))),
            one_line: shape.is_some_and(|s| s.wrap != Wrap::Break),
        }
    }

    /// `start`에서 시작하는 줄의 다음 줄이 시작하는 자리
    fn next_line(&self, start: usize, first: bool) -> Option<usize> {
        let line = usize::from(!first);
        let room = if self.one_line {
            i64::MAX / 200
        } else {
            self.rooms[line]
        };
        let mut x = 0i64;
        // 규칙 "최소 공백": 빈칸을 원래 폭의 `condense`%까지 줄여 낱말을 더 넣는다. 줄인 양의 100배다.
        let mut squeeze = 0i64;
        let mut before: Option<Placed> = None;
        let mut candidate = None;
        // 줄에 빈칸이 아닌 글자가 놓였다. 줄머리 빈칸은 줄이지 않는다.
        let mut inked = false;
        // 이어진 빈칸이 시작한 자리와 개수, 앞줄에 매달 수 있는 나머지
        let (mut gap_at, mut gap, mut hanging) = (0i64, 0usize, None::<usize>);
        for (at, cell) in self.cells.iter().enumerate().skip(start) {
            let Some(c) = cell.character else {
                continue;
            };
            if c == '\n' {
                return Some(at + 1);
            }
            if let Some(Placed(previous)) = before
                && self.can_break(previous, c, at)
            {
                candidate = Some(at);
            }
            if c == ' ' {
                if before != Some(Placed(' ')) {
                    (gap_at, gap) = (x, 0);
                }
                gap += 1;
                x += i64::from(cell.advance());
                if inked {
                    squeeze += i64::from(cell.width) * self.condense;
                }
                // 규칙 "줄 끝 빈칸": 글자 바로 뒤의 첫 빈칸에서 넘치면 둘째까지, 그 뒤에서 넘치면 그 빈칸까지 앞줄에 매달고, 더 있으면 다음 줄로 넘긴다.
                if inked && x > room {
                    let left = hanging.unwrap_or(if gap == 1 { 2 } else { 1 }) - 1;
                    if left == 0 && self.following(at).is_some_and(|(_, next)| next == ' ') {
                        return self.following(at).map(|(next, _)| next);
                    }
                    hanging = Some(left.max(1));
                }
                before = Some(Placed(c));
                continue;
            }
            if c == '\t' {
                let ruler = &self.tabs[line];
                if before.is_some() && ruler.overflows(x) {
                    return Some(at);
                }
                x = ruler.stop_after(x, &self.cells[at + 1..]);
                before = Some(Placed(c));
                continue;
            }
            // 규칙 "새 낱말은 자연 폭 안에서만": 이미 빈칸을 줄여서 채운 줄에는 다음 낱말을 넣지 않는다.
            let full = before == Some(Placed(' ')) && inked && gap_at >= room;
            // 줄의 마지막 글자는 자간을 세지 않는다.
            // 규칙 "수식 앞의 빈칸": 수식은 자연 폭으로 들어갈 때만 놓는다. 빈칸을 줄여 넣지 않는다.
            let squeeze = if cell.equation { 0 } else { squeeze };
            let overflows = (x + i64::from(cell.width)) * 100 > room * 100 + squeeze;
            if before.is_some() && (full || overflows) {
                return Some(candidate.unwrap_or(at));
            }
            x += i64::from(cell.advance());
            before = Some(Placed(c));
            inked = true;
        }
        None
    }

    /// `at` 다음의 글자와 그 자리
    fn following(&self, at: usize) -> Option<(usize, char)> {
        let rest = self.cells.iter().enumerate().skip(at + 1);
        rest.filter_map(|(at, cell)| Some((at, cell.character?))).next()
    }

    /// `at`에 있는 `next`와 그 앞의 글자 사이에서 줄을 나눌 수 있는가
    fn can_break(&self, previous: char, next: char, at: usize) -> bool {
        if next == ' ' {
            return false;
        }
        // 글자처럼 취급한 개체의 앞뒤에서는 언제나 나뉜다.
        if previous == OBJECT_CHARACTER || next == OBJECT_CHARACTER {
            return true;
        }
        if matches!(previous, ' ' | '\t') || next == '\t' {
            return true;
        }
        // 하이픈 자리 표시의 뒤에서만 나뉜다.
        if next == '\u{ad}' {
            return false;
        }
        // 고정폭 빈칸과 전각 빈칸 뒤에서는 어절 단위에서도 나뉜다.
        if matches!(previous, '\u{ad}' | '\u{2007}' | '\u{3000}') {
            return true;
        }
        if NOT_AT_START.contains(next) || NOT_AT_END.contains(previous) {
            return false;
        }
        if is_latin(previous) && is_latin(self.after_opening(at, next)) {
            return match self.latin {
                LatinBreak::Word => false,
                LatinBreak::Hyphen => previous == '-',
                LatinBreak::Character => true,
            };
        }
        // 어절 단위에서도 영문이 글자 단위면 영문 글자 하나하나가 낱말이라 그 뒤에서 나뉜다.
        self.hangul == BreakUnit::Character || self.latin == LatinBreak::Character && is_latin(previous)
    }

    /// 여는 부호는 그다음 글자의 종류로 본다: `30|(피보험자`는 나뉘고 `Rec(2006)`은 나뉘지 않는다.
    fn after_opening(&self, at: usize, c: char) -> char {
        let (mut at, mut c) = (at, c);
        while NOT_AT_END.contains(c)
            && let Some((next, following)) = self.following(at)
        {
            (at, c) = (next, following);
        }
        c
    }
}

/// 규칙 "라틴 낱말": 아스키 글자(문장부호 포함), 라틴·그리스·키릴 글자, 굽은 따옴표가 이어진 것은 한 낱말이다.
fn is_latin(c: char) -> bool {
    matches!(c, '!'..='~' | '\u{c0}'..='\u{24f}' | '\u{370}'..='\u{52f}' | '\u{1e00}'..='\u{1fff}' | '‘' | '’' | '“' | '”')
}

/// 규칙 "줄 높이": 줄에 있는 글자 모양의 기준 크기 가운데 가장 큰 것이다. 빈칸과 폭 없는 컨트롤도 세고, 마지막 줄(`end`가 없다)은 문단 끝 표시도 센다. 상대 크기와 첨자는 높이를 바꾸지 않는다.
fn tallest(paragraph: &Paragraph, styles: &Styles, start: usize, end: Option<usize>) -> HwpUnit {
    let runs = paragraph.shapes();
    let covering = |index: usize| runs.get(index + 1).is_none_or(|next| next.start > start);
    let in_line = runs
        .iter()
        .enumerate()
        .filter(|(index, run)| covering(*index) && end.is_none_or(|end| run.start < end || run.start <= start));
    let sizes = in_line.filter_map(|(_, run)| Some(styles.char_shape(run.shape)?.size));
    sizes.max().unwrap_or(HwpUnit(1000))
}

/// 규칙 "줄 간격": 비율이면 격자로 내린 높이에서 구한다. 고정 간격은 높이보다 작으면 음수다.
fn spacing(setting: LineSpacing, height: HwpUnit) -> HwpUnit {
    match setting {
        LineSpacing::Percent(percent) => {
            let units = f64::from(height.0.div_euclid(GRID));
            let extra = units * (f64::from(percent) - 100.0) / 100.0;
            HwpUnit((extra.round() * f64::from(GRID)) as i32)
        }
        LineSpacing::Fixed(total) => total - height,
        LineSpacing::BetweenLines(gap) => gap,
        LineSpacing::AtLeast(total) => (total - height).max(HwpUnit::ZERO),
    }
}
