//! 한글이 저장한 줄을 정답으로 두고, 우리가 저장된 줄 없이 다시 나눈 것과 견준다. 줄마다 시작하는 글자가 모두 같아야 맞은 문단이다.
//!
//! 너비는 저장된 것을 그대로 준다. 표와 단의 너비를 구하는 것은 쪽 배치의 일이다. rhwp가 저장한 문서는 한글의 줄이 아니라서 뺀다.

use crate::corpus::{Entry, Format, List, Protection, Set, in_parallel, read_checked};
use anyhow::{Result, bail};
use clap::Args;
use doocom_fonts::Fonts;
use doocom_geom::unit::HwpUnit;
use doocom_layout::Layouter;
use doocom_model::{
    document::Document,
    paragraph::{ControlKind, Paragraph},
    position::ParagraphPath,
    stored_layout::{Line, StoredLayout},
    style::{Heading, Wrap},
};
use std::{
    collections::{BTreeMap, HashSet, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    path::PathBuf,
};

#[derive(Args)]
pub struct LinesArgs {
    #[arg(long, value_enum, default_value = "dev", conflicts_with = "list")]
    set: Set,
    /// --set 대신 쓸 목록 파일
    #[arg(long)]
    list: Option<PathBuf>,
    /// 틀린 문단을 이만큼까지 보여 준다. 처음 보는 문서에는 쓰지 않는다.
    #[arg(long, default_value_t = 0)]
    show: usize,
    /// 저장된 줄로 글꼴마다 어느 폭으로 쟀는지 알아낸 뒤 나눈다. 문서를 열 때 하는 일과 같고, 채점하는 문단의 줄은 쓰지 않는다.
    #[arg(long)]
    learn: bool,
    /// 경로에 이 글이 든 문서만 본다.
    #[arg(long)]
    only: Option<String>,
}

/// 문단이 들어가는 묶음. 앞의 까닭이 이긴다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    /// 글자의 폭을 모두 아는 문단. 합격 기준은 이 묶음에 건다.
    Known,
    Guessed,
    /// 폭을 아직 재지 않는 것(개체, 각주 번호, 문단 번호)이 든 문단
    Object,
    Numbered,
}

impl Group {
    fn name(self) -> &'static str {
        match self {
            Group::Known => "폭을 아는 문단",
            Group::Guessed => "폭을 짐작한 글자가 든 문단",
            Group::Object => "개체나 번호가 든 문단",
            Group::Numbered => "문단 번호가 붙은 문단",
        }
    }
}

#[derive(Default)]
struct Score {
    /// 묶음과 여러 줄인지마다 문단 수와 맞은 수
    counts: BTreeMap<(Group, bool), [usize; 2]>,
    /// 정답으로 쓸 수 없어 뺀 것
    skipped: BTreeMap<&'static str, usize>,
    /// 줄의 높이·기준선·간격이 같은 줄 수와 본 줄 수
    heights: [usize; 2],
    wrong: Vec<String>,
}

pub fn run(args: LinesArgs) -> Result<()> {
    if args.show > 0 && matches!(args.set, Set::Holdout) && args.list.is_none() {
        bail!("처음 보는 문서의 틀린 곳은 보지 않는다");
    }
    let list = List::read(&args.list.clone().unwrap_or_else(|| args.set.file()))?;
    let wanted = |entry: &&Entry| {
        entry.format != Format::OutOfScope
            && entry.protection == Protection::None
            && !entry.saved_by_rhwp
            && args.only.as_ref().is_none_or(|part| entry.path.contains(part))
    };
    let entries: Vec<&Entry> = list.document.iter().filter(wanted).collect();
    let fonts = Fonts::installed()?;
    let scores = in_parallel(&entries, |entry| -> Result<Score> {
        let bytes = read_checked(&list.root.join(&entry.path), &entry.sha256)?;
        let (document, stored) = match entry.format {
            Format::Hwp => doocom_hwp5::read(&bytes).map(|opened| (opened.document, opened.stored_layout))?,
            _ => doocom_hwpx::read(&bytes).map(|opened| (opened.document, opened.stored_layout))?,
        };
        Ok(score(&entry.path, &document, &stored, &fonts, args.learn))
    });
    let mut all = Score::default();
    for own in scores {
        let own = own?;
        for (key, [total, right]) in own.counts {
            let sum = all.counts.entry(key).or_default();
            sum[0] += total;
            sum[1] += right;
        }
        for (what, count) in own.skipped {
            *all.skipped.entry(what).or_default() += count;
        }
        all.heights[0] += own.heights[0];
        all.heights[1] += own.heights[1];
        all.wrong.extend(own.wrong);
    }
    print(&all, entries.len(), args.show);
    Ok(())
}

fn print(score: &Score, documents: usize, show: usize) {
    println!("문서 {documents}개\n\n| 묶음 | 문단 | 줄 나눔이 같음 | 비율 |\n|---|---|---|---|");
    let percent = |[total, right]: [usize; 2]| 100.0 * right as f64 / total.max(1) as f64;
    let mut whole = [0, 0];
    for ((group, many), count) in &score.counts {
        let kind = if *many { "여러 줄" } else { "한 줄" };
        let (name, own) = (group.name(), percent(*count));
        println!("| {name}, {kind} | {} | {} | {own:.2}% |", count[0], count[1]);
        if *many {
            whole = [whole[0] + count[0], whole[1] + count[1]];
        }
    }
    println!(
        "| 여러 줄 문단 전체 | {} | {} | {:.2}% |",
        whole[0],
        whole[1],
        percent(whole)
    );
    let known = score.counts.get(&(Group::Known, true)).copied().unwrap_or_default();
    println!(
        "\n여러 줄 문단 가운데 폭을 아는 것 {:.1}%",
        percent([whole[0], known[0]])
    );
    println!(
        "줄 나눔이 같은 줄에서 높이·기준선·간격이 같은 것 {:.2}% ({}줄)",
        percent(score.heights),
        score.heights[0]
    );
    for (what, count) in &score.skipped {
        println!("뺀 문단: {what} {count}개");
    }
    for wrong in score.wrong.iter().take(show) {
        println!("\n{wrong}");
    }
}

fn score(path: &str, document: &Document, stored: &StoredLayout, fonts: &Fonts, learning: bool) -> Score {
    let mut out = Score::default();
    let mut seen = HashSet::new();
    // 저장된 줄로 글꼴을 알아낼 때는 채점할 문단의 줄을 쓰지 않는다. 문단을 둘로 나눠 서로 다른 쪽으로 배운다. 글이 같은 문단은 늘 같은 쪽이라, 되풀이되는 문단의 답을 미리 보는 일이 없다.
    let side_of = |paragraph: &Paragraph| {
        let mut hasher = DefaultHasher::new();
        paragraph.units().hash(&mut hasher);
        (hasher.finish() % 2) as usize
    };
    let mut layouters = [0, 1].map(|side| {
        let mut layouter = Layouter::new(StoredLayout::default(), fonts.clone());
        if learning {
            let others = document
                .every_paragraph()
                .filter(|(_, paragraph)| side_of(paragraph) != side);
            let others = others.filter_map(|(_, paragraph)| paragraph.source);
            layouter.learn(&StoredLayout {
                lines: others
                    .filter_map(|source| Some((source, stored.lines.get(&source)?.clone())))
                    .collect(),
                ..stored.clone()
            });
        }
        layouter
    });
    for (at, paragraph) in document.every_paragraph() {
        let layouter = &mut layouters[side_of(paragraph)];
        let lines = paragraph.source.and_then(|source| stored.lines.get(&source));
        let Some(lines) = lines.filter(|lines| !lines.is_empty()) else {
            *out.skipped.entry("저장된 줄이 없음").or_default() += 1;
            continue;
        };
        if let Some(why) = unusable(lines) {
            *out.skipped.entry(why).or_default() += 1;
            continue;
        }
        let starts = |lines: &[Line]| lines.iter().map(|line| line.start).collect::<Vec<_>>();
        let mut hasher = DefaultHasher::new();
        let shapes: Vec<_> = paragraph.shapes().iter().map(|run| (run.start, run.shape)).collect();
        (
            paragraph.units(),
            shapes,
            paragraph.para_shape,
            starts(lines),
            lines[0].width,
        )
            .hash(&mut hasher);
        if !seen.insert(hasher.finish()) {
            *out.skipped.entry("같은 문서의 같은 문단").or_default() += 1;
            continue;
        }
        let shape = document.styles.para_shape(paragraph.para_shape);
        let margins = shape.map_or(HwpUnit::ZERO, |shape| {
            document.styles.length(shape.margin_left) + document.styles.length(shape.margin_right)
        });
        let (own, known) = layouter.break_paragraph(
            paragraph,
            &document.styles,
            lines[0].width + margins,
            cell_wrap(document, &at),
        );
        let group = group(paragraph, shape.is_some_and(|shape| is_numbered(shape.heading)), known);
        let right = starts(&own) == starts(lines);
        let count = out.counts.entry((group, lines.len() > 1)).or_default();
        count[0] += 1;
        count[1] += usize::from(right);
        if right && matches!(group, Group::Known | Group::Numbered) {
            let metrics = |line: &Line| (line.height, line.baseline, line.spacing);
            out.heights[0] += lines.len();
            out.heights[1] += lines.iter().zip(&own).filter(|(a, b)| metrics(a) == metrics(b)).count();
        }
        if !right && group == Group::Known {
            out.wrong
                .push(describe(path, &format!("{at:?}"), paragraph, lines, &own));
        }
    }
    out
}

/// 문단이 든 칸의 설정. 칸이 아니면 보통처럼 나눈다.
fn cell_wrap(document: &Document, path: &ParagraphPath) -> Wrap {
    let cell = path.owner().and_then(|(owner, list)| {
        let control = document
            .paragraph(&owner.path)?
            .controls()
            .find(|(at, _)| *at == owner.offset)?
            .1;
        Some(control.table.as_ref()?.cells.get(list)?.wrap)
    });
    cell.unwrap_or_default()
}

/// 정답으로 쓸 수 없는 줄인가
fn unusable(lines: &[Line]) -> Option<&'static str> {
    if lines.iter().any(|line| line.height <= HwpUnit::ZERO) {
        return Some("높이가 0인 줄");
    }
    if lines
        .iter()
        .any(|line| line.width != lines[0].width || line.left != lines[0].left)
    {
        return Some("줄마다 너비가 다름(그림 옆)");
    }
    if lines[0].start != 0 || lines.windows(2).any(|pair| pair[1].start <= pair[0].start) {
        return Some("줄의 차례가 어긋남");
    }
    None
}

fn is_numbered(heading: Heading) -> bool {
    matches!(heading, Heading::Outline { .. } | Heading::Number { .. })
}

fn group(paragraph: &Paragraph, numbered: bool, known: bool) -> Group {
    let takes_room = |kind: ControlKind| kind.is_object() || matches!(kind, ControlKind::Note | ControlKind::Number);
    if paragraph.controls().any(|(_, control)| takes_room(control.kind)) {
        Group::Object
    } else if numbered {
        Group::Numbered
    } else if known {
        Group::Known
    } else {
        Group::Guessed
    }
}

fn describe(path: &str, at: &str, paragraph: &Paragraph, stored: &[Line], own: &[Line]) -> String {
    let first = stored.iter().zip(own).position(|(a, b)| a.start != b.start);
    let first = first.unwrap_or(stored.len().min(own.len()));
    let start = |lines: &[Line]| lines.get(first).map_or(paragraph.len(), |line| line.start);
    let from = stored.get(first.saturating_sub(1)).map_or(0, |line| line.start);
    let text = |from: usize, to: usize| {
        let units = paragraph.units().get(from..to.max(from)).unwrap_or_default();
        String::from_utf16_lossy(units)
    };
    let (theirs, ours) = (start(stored), start(own));
    format!(
        "{path} {at} 줄 {}\n  한글 {:?}\n  우리 {:?}",
        first,
        text(from, theirs),
        text(from, ours)
    )
}
