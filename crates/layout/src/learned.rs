//! 규칙 "저장한 컴퓨터의 글꼴": 문서를 저장한 컴퓨터에 어떤 글꼴이 있었는지는 파일에 정확히 적혀 있지 않다. 적힌 대체 글꼴을 쓴 문서도 있고 원래 글꼴을 쓴 문서도 있다. 저장된 줄은 그때 잰 폭으로 나뉘었으므로, 줄 몇 개를 다시 나눠 보면 어느 폭이었는지 안다. 고친 문단을 같은 폭으로 나누어야 둘레의 줄과 어울리고 쪽이 흔들리지 않는다.

use crate::{line_break::break_lines, measure::Measure};
use doocom_fonts::Widths;
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    paragraph::{ControlKind, Paragraph},
    stored_layout::{Line, StoredLayout},
    style::{FontFace, Heading, Styles, Wrap},
};
use std::{collections::HashMap, sync::Arc};

/// 글꼴마다 다시 나눠 볼 문단의 수. 문서를 여는 시간이 문서의 길이에 따라 늘지 않게 한다.
const SAMPLES: usize = 40;
/// 많이 쓰인 글꼴부터 이만큼만 본다.
const FONTS: usize = 8;
/// 이보다 적으면 우연히 맞은 것과 가리지 못한다.
const FEWEST: usize = 4;
/// 규칙대로 고른 글꼴보다 이만큼은 더 맞아야 바꾼다.
const BETTER_BY: usize = 3;

struct Sample {
    paragraph: Arc<Paragraph>,
    lines: Arc<[Line]>,
}

/// 저장된 줄에 가장 잘 맞는 폭을 글꼴마다 골라 `measure`에 둔다.
pub fn learn(measure: &mut Measure, stored: &StoredLayout) {
    let styles = &stored.opened.styles;
    let mut open: HashMap<FontFace, Vec<Sample>> = HashMap::new();
    for face in styles.fonts.0.iter().flatten() {
        if measure.readings(face).len() > 1 {
            open.entry(face.clone()).or_default();
        }
    }
    let mut hungry = open.len();
    for (_, paragraph) in stored.opened.every_paragraph() {
        if hungry == 0 {
            break;
        }
        let lines = paragraph.source.and_then(|source| stored.lines.get(&source));
        let Some(lines) = lines.filter(|lines| tells_widths(paragraph, lines, styles)) else {
            continue;
        };
        for face in Measure::faces_in(paragraph, styles) {
            let Some(samples) = open.get_mut(face).filter(|samples| samples.len() < SAMPLES) else {
                continue;
            };
            samples.push(Sample {
                paragraph: paragraph.clone(),
                lines: lines.clone(),
            });
            hungry -= usize::from(samples.len() == SAMPLES);
        }
    }
    let mut open: Vec<_> = open
        .into_iter()
        .filter(|(_, samples)| samples.len() >= FEWEST)
        .collect();
    // 많이 쓰인 글꼴부터 정해야 그 글꼴이 섞인 문단으로 다음 글꼴을 가릴 수 있다. 수가 같으면 이름 차례다.
    open.sort_by(|(a, one), (b, two)| two.len().cmp(&one.len()).then_with(|| a.name.cmp(&b.name)));
    for (face, samples) in open.iter().take(FONTS) {
        let right = |measure: &mut Measure| samples.iter().filter(|sample| agrees(measure, sample, styles)).count();
        let by_rule = right(measure);
        if by_rule * 100 >= samples.len() * 97 {
            continue;
        }
        let mut best = (by_rule + BETTER_BY - 1, Widths::ByRule);
        for reading in measure.readings(face) {
            measure.read_as(face, reading);
            let own = right(measure);
            if own > best.0 {
                best = (own, reading);
            }
        }
        measure.read_as(face, best.1);
    }
}

/// 줄이 나뉜 자리로 글자의 폭을 가릴 수 있는 문단인가
fn tells_widths(paragraph: &Paragraph, lines: &[Line], styles: &Styles) -> bool {
    let even = |line: &Line| line.height > HwpUnit::ZERO && line.width == lines[0].width;
    let takes_room = |kind: ControlKind| kind.is_object() || matches!(kind, ControlKind::Note | ControlKind::Number);
    let heading = styles.para_shape(paragraph.para_shape).map(|shape| shape.heading);
    lines.len() > 1
        && lines.iter().all(even)
        && !paragraph.controls().any(|(_, control)| takes_room(control.kind))
        && matches!(heading, Some(Heading::None | Heading::Bullet { .. }))
}

fn agrees(measure: &mut Measure, sample: &Sample, styles: &Styles) -> bool {
    let shape = styles.para_shape(sample.paragraph.para_shape);
    let margins = shape.map_or(HwpUnit::ZERO, |shape| {
        styles.length(shape.margin_left) + styles.length(shape.margin_right)
    });
    let column = sample.lines[0].width + margins;
    let own = break_lines(measure, &sample.paragraph, styles, column, Wrap::Break);
    own.iter()
        .map(|line| line.start)
        .eq(sample.lines.iter().map(|line| line.start))
}
