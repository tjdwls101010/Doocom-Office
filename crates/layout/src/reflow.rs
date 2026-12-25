//! 어울림으로 놓인 개체의 옆에서 줄을 나눈다. 줄이 놓일 높이에 따라 쓸 수 있는 구간이 달라, 놓으면서 한 줄씩 나눈다.

use crate::{line_break::Shaper, measure::Measure, object::Span};
use doocom_geom::unit::HwpUnit;
use doocom_model::stored_layout::Line;

/// 성진: 줄 하나마다 문단의 나머지를 끝까지 다시 나눈다. 그림 옆에 한 문단이 2만 자쯤 이어지면 한 글자를 칠 때 1초 가까이 걸린다. 그런 문서를 만나면 옆에 놓이는 줄만 하나씩 나누고 나머지는 한 번만 나눈다.
///
/// `lines`의 `at`번째 줄을 `y`에 놓으려 할 때 쓸 수 있는 구간에 맞게 다시 나누고, 나머지는 온 너비로 이어 나눈다. `open`은 줄의 높이를 받아 실제로 놓일 높이와 거기의 구간들을 낸다.
pub(crate) fn around(
    shaper: &Shaper<'_>,
    measure: &mut Measure,
    lines: &mut Vec<Line>,
    at: usize,
    own: Span,
    column: HwpUnit,
    open: impl Fn(HwpUnit) -> Vec<Span>,
) {
    let start = lines[at].start;
    let mut height = lines[at].height;
    // 줄에 들어온 글자에 따라 높이가 달라지고, 높이에 따라 구간이 달라진다.
    for _ in 0..3 {
        let spans = open(height);
        if spans == [own] || spans.is_empty() {
            lines.truncate(at);
            lines.extend(shaper.lines(measure, start, column));
            return;
        }
        let mut group = vec![];
        let mut next = Some(start);
        for span in &spans {
            let Some(from) = next else { break };
            let (line, after) = shaper.line(measure, from, span.left, span.right - span.left);
            group.push(line);
            next = after;
        }
        let tallest = group.iter().map(|line| line.height).fold(HwpUnit::ZERO, HwpUnit::max);
        if tallest <= height || group.len() == 1 && open(tallest) == spans {
            lines.truncate(at);
            lines.append(&mut group);
            if let Some(next) = next {
                lines.extend(shaper.lines(measure, next, column));
            }
            return;
        }
        height = tallest;
    }
}
