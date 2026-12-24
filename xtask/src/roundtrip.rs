//! 한글이 저장한 실제 문서를 읽고 다시 써 본다. 손으로 만든 예에 없는 꼴을 찾는 것이 목적이다.
//!
//! 두 가지를 본다. 고치지 않고 저장하면 파일이 원본과 같은가. 모든 문단을 새로 써도 다시 읽은 뜻과 줄 배치가 같은가.

use crate::corpus::{Entry, Format, List, Protection, Set, read_checked};
use anyhow::{Result, bail};
use clap::Args;
use doocom_model::{
    document::Document,
    paragraph::{Inline, Paragraph, ShapeRun},
    save::{Inventory, SaveReport},
    stored_layout::{SettledLayout, StoredLayout},
};
use std::{
    collections::BTreeMap,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    path::PathBuf,
    sync::Arc,
};

#[derive(Args)]
pub struct RoundtripArgs {
    #[arg(long, value_enum, default_value = "dev", conflicts_with = "list")]
    set: Set,
    /// --set 대신 쓸 목록 파일
    #[arg(long)]
    list: Option<PathBuf>,
}

pub fn run(args: RoundtripArgs) -> Result<()> {
    let list = List::read(&args.list.unwrap_or_else(|| args.set.file()))?;
    let supported = |entry: &&Entry| entry.format == Format::Hwpx && entry.protection == Protection::None;
    let entries: Vec<&Entry> = list.document.iter().filter(supported).collect();
    let mut problems = vec![];
    let mut lost: BTreeMap<String, usize> = BTreeMap::new();
    let outcomes = in_parallel(&entries, |entry| -> Result<_> {
        let bytes = read_checked(&list.root.join(&entry.path), &entry.sha256)?;
        Ok(catch_unwind(AssertUnwindSafe(|| check(&bytes))).unwrap_or_else(|_| Err("패닉".into())))
    });
    for (entry, outcome) in entries.iter().zip(outcomes) {
        match outcome? {
            Err(problem) => problems.push(format!("{}: {problem}", entry.path)),
            Ok(report) if !report.lost.is_empty() => {
                // "구역 1 문단 2: 무엇"에서 무엇만 모은다. 값은 문서마다 다르므로 뗀다.
                for item in &report.lost {
                    let what = item.split_once(": ").map_or(item.as_str(), |(_, what)| what);
                    *lost
                        .entry(what.split('=').next().unwrap_or(what).to_owned())
                        .or_default() += 1;
                }
            }
            Ok(_) => {}
        }
    }
    println!("문서 {}개, 문제 {}개", entries.len(), problems.len());
    for (what, count) in lost {
        println!("새로 쓸 때 잃었다고 보고한 것: {what} {count}개");
    }
    if !problems.is_empty() {
        bail!("{}", problems.join("\n"));
    }
    Ok(())
}

/// 결과는 들어온 순서대로다.
fn in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        let work = &work;
        // 큰 문서가 한곳에 몰리지 않게 번갈아 나눈다.
        let share =
            |start| scope.spawn(move || items.iter().skip(start).step_by(threads).map(work).collect::<Vec<R>>());
        let running: Vec<_> = (0..threads).map(share).collect();
        let finished = running
            .into_iter()
            .map(|handle| handle.join().unwrap_or_else(|panic| resume_unwind(panic)));
        let mut shares: Vec<_> = finished.map(Vec::into_iter).collect();
        (0..items.len())
            .filter_map(|index| shares[index % threads].next())
            .collect()
    })
}

fn check(bytes: &[u8]) -> Result<SaveReport, String> {
    let read = |bytes: &[u8]| doocom_hwpx::read(bytes).map_err(|error| format!("읽기 실패: {error}"));
    let opened = read(bytes)?;
    let write = |document: &Document, settled: &SettledLayout| -> Result<(Vec<u8>, SaveReport), String> {
        let inventory: &Inventory = &opened.inventory;
        doocom_hwpx::write(document, settled, &opened.source, inventory).map_err(|error| format!("쓰기 실패: {error}"))
    };
    let settled = stored_as_settled(&opened.document, &opened.stored_layout);
    let (same, report) = write(&opened.document, &settled)?;
    if same != bytes {
        return Err("고치지 않고 저장했는데 파일이 다르다".into());
    }
    if !report.lost.is_empty() {
        return Err(format!("고치지 않고 저장했는데 잃었다고 한다: {:?}", report.lost));
    }

    let mut touched = opened.document.clone();
    for section in &mut touched.sections {
        for paragraph in &mut Arc::make_mut(section).paragraphs {
            let paragraph = Arc::make_mut(paragraph);
            paragraph.insert_text(paragraph.len(), "가", None);
        }
    }
    let (rewritten, report) = write(&touched, &settled)?;
    let again = read(&rewritten)?;
    if meanings(&touched) != meanings(&again.document) {
        return Err("모든 문단을 새로 쓰니 뜻이 달라졌다".into());
    }
    if stored_as_settled(&again.document, &again.stored_layout) != settled {
        return Err("모든 문단을 새로 쓰니 줄 배치가 달라졌다".into());
    }
    Ok(report)
}

/// 파일에 있던 줄 배치를 그대로 다시 적게 한다.
fn stored_as_settled(document: &Document, stored: &StoredLayout) -> SettledLayout {
    let lines = |paragraph: &Paragraph| stored.lines.get(&paragraph.source?).cloned();
    SettledLayout {
        lines: document
            .paragraphs()
            .filter_map(|(path, p)| Some((path, lines(p)?)))
            .collect(),
    }
}

type Meaning = (Vec<u16>, Vec<ShapeRun>, Vec<String>, String);

/// 원본 이름표를 뺀 문단의 뜻. 이름표는 읽을 때마다 새로 붙는다.
fn meanings(document: &Document) -> Vec<Meaning> {
    let inline = |inline: &Inline| match inline {
        Inline::Tab(tab) => format!("{tab:?}"),
        Inline::Control(control) => format!("{:?}", control.kind),
    };
    let meaning = |p: &Paragraph| {
        let rest = format!("{:?} {:?} {:?}", p.para_shape, p.style, p.breaks);
        (
            p.units().to_vec(),
            p.shapes().to_vec(),
            p.inlines().iter().map(inline).collect(),
            rest,
        )
    };
    document.paragraphs().map(|(_, paragraph)| meaning(paragraph)).collect()
}
