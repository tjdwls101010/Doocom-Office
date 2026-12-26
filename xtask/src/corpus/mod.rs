//! 조판 채점기. 문서와 정답 PDF의 목록을 받아 엔진을 돌리고 비교한다.
//!
//! 엔진은 정해진 JSON을 내는 외부 프로그램이다(규약은 corpus/README.md). rhwp와 우리 엔진을 같은 자로 재기 위해서다.

mod document;
mod engine;
mod fetch;
pub mod list;
mod pairing;
mod parallel;
mod pdf;
mod score;
mod summary;

use anyhow::{Context, Result, bail};
use clap::{Args, ValueEnum};
pub use document::{Format, Protection};
pub use fetch::fetch;
pub use list::{Entry, List, read_checked};
pub use parallel::in_parallel;

use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

#[derive(Clone, Copy, ValueEnum)]
pub enum Set {
    /// 규칙을 찾고 맞추는 데 쓰는 문서
    Dev,
    /// 합격 판정에만 쓰는 처음 보는 문서
    Holdout,
}

impl Set {
    pub fn file(self) -> PathBuf {
        match self {
            Set::Dev => "corpus/dev.toml".into(),
            Set::Holdout => "corpus/holdout.toml".into(),
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum Engine {
    /// 이 저장소의 엔진
    Doocom,
    /// 비교 상대. 준비 방법은 corpus/README.md에 있다.
    Rhwp,
}

#[derive(Args)]
pub struct RunArgs {
    #[arg(long, value_enum, default_value = "dev", conflicts_with = "list")]
    set: Set,
    /// --set 대신 쓸 목록 파일
    #[arg(long)]
    list: Option<PathBuf>,
    #[arg(long, value_enum, default_value = "doocom", conflicts_with = "engine_command")]
    engine: Engine,
    /// --engine 대신 쓸 프로그램
    #[arg(long)]
    engine_command: Option<PathBuf>,
    /// 목록에서 N개만 뽑는다. 해시 순서로 고르므로 늘 같은 문서다. 합격 판정에는 쓰지 않는다.
    #[arg(long)]
    sample: Option<usize>,
    /// 경로에 이 글자가 든 문서만
    #[arg(long)]
    filter: Option<String>,
    /// 편집·저장 시험을 빼고 조판만 잰다.
    #[arg(long)]
    layout_only: bool,
    /// 엔진 호출 하나의 제한 시간(초)
    #[arg(long, default_value_t = 60)]
    timeout: u64,
    #[arg(long, default_value_t = 6)]
    jobs: usize,
    /// 문서별 결과 JSON. 기본은 target/corpus/ 아래
    #[arg(long)]
    out: Option<PathBuf>,
}

#[derive(Args)]
pub struct ListArgs {
    /// `samples/`와 `pdf/`가 있는 폴더
    #[arg(long)]
    from: PathBuf,
    #[arg(long)]
    out: PathBuf,
}

/// 한 문서의 채점 결과
#[derive(Serialize)]
struct Scored {
    path: String,
    group: String,
    pdf_pages: usize,
    /// 글자를 비교할 쪽수
    pdf_text_pages: usize,
    pdf_lines: usize,
    /// 정답 PDF의 글자를 읽지 못한 이유. 글자와 줄은 틀린 것으로 센다.
    #[serde(skip_serializing_if = "Option::is_none")]
    pdf_unreadable: Option<String>,
    /// 파일 그대로 연 조판
    layout: engine::Answer<score::Score>,
    /// 한글이 저장한 줄 정보를 지운 사본의 조판. 암호·배포용처럼 지울 수 없으면 없다.
    stripped: Option<engine::Answer<score::Score>>,
    edit: Option<engine::Answer<engine::Edit>>,
}

pub fn list(args: ListArgs) -> Result<()> {
    let found = pairing::pair(&args.from)?;
    found.list.write(&args.out)?;
    eprintln!("짝을 찾은 문서 {}개", found.list.document.len());
    for (reason, count) in &found.excluded {
        eprintln!("뺀 문서: {reason}: {count}");
    }
    Ok(())
}

pub fn strip_file(input: &Path, output: &Path) -> Result<()> {
    fs::write(output, document::strip_stored_lines(&fs::read(input)?)?)?;
    Ok(())
}

pub fn run(args: RunArgs) -> Result<()> {
    let list_file = args.list.clone().unwrap_or_else(|| args.set.file());
    let (engine_name, engine_command) = match (&args.engine_command, args.engine) {
        (Some(command), _) => (
            command.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            vec![command.clone()],
        ),
        // 우리 엔진도 따로 띄운다. 한 문서의 패닉이나 끝없는 계산이 채점 전체를 멈추지 않게 한다.
        (None, Engine::Doocom) => ("doocom".into(), vec![std::env::current_exe()?, "probe".into()]),
        (None, Engine::Rhwp) => ("rhwp".into(), vec![".tmp/rhwp-probe/target/release/rhwp-probe".into()]),
    };
    if !engine_command[0].is_file() {
        bail!(
            "엔진 {}이 없다. 만드는 법은 corpus/README.md에 있다",
            engine_command[0].display()
        );
    }
    let list = List::read(&list_file)?;
    let mut entries = list.document.clone();
    if let Some(filter) = &args.filter {
        let filter = pairing::composed(filter);
        entries.retain(|entry| pairing::composed(&entry.path).contains(&filter));
    }
    if let Some(sample) = args.sample {
        entries.sort_by(|a, b| a.sha256.cmp(&b.sha256));
        entries.truncate(sample);
    }

    let scratch = tempfile::tempdir()?;
    let engine = engine::Engine::new(engine_command, Duration::from_secs(args.timeout));
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::with_capacity(entries.len()));
    std::thread::scope(|scope| {
        for _ in 0..args.jobs.max(1) {
            scope.spawn(|| {
                while let Some(entry) = entries.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let scored = score_one(&list.root, entry, &engine, scratch.path(), args.layout_only)
                        .with_context(|| format!("{}를 채점하지 못했다", entry.path));
                    done.lock().unwrap_or_else(|e| e.into_inner()).push(scored);
                }
            });
        }
    });
    let mut scored = done
        .into_inner()
        .unwrap_or_else(|e| e.into_inner())
        .into_iter()
        .collect::<Result<Vec<Scored>>>()?;
    scored.sort_by(|a, b| a.path.cmp(&b.path));

    let summary = summary::summarize(&scored);
    let unreadable = scored.iter().filter(|s| s.pdf_unreadable.is_some()).count();
    let out = args.out.unwrap_or_else(|| {
        let set = list_file.file_stem().unwrap_or_default().to_string_lossy();
        format!("target/corpus/{set}-{engine_name}.json").into()
    });
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(
        &out,
        serde_json::to_string_pretty(&serde_json::json!({ "summary": summary, "documents": scored }))?,
    )?;
    print!("{}", summary::table(&summary));
    eprintln!("글자를 읽지 못한 정답 PDF: {unreadable}개 (그 글자와 줄은 틀린 것으로 셌다)");
    eprintln!("문서별 결과: {}", out.display());
    Ok(())
}

fn score_one(root: &Path, entry: &Entry, engine: &engine::Engine, scratch: &Path, layout_only: bool) -> Result<Scored> {
    let document = root.join(&entry.path);
    let bytes = list::read_checked(&document, &entry.sha256)?;
    if document::identify(&bytes) != (entry.format, entry.protection) {
        bail!("목록에 적힌 형식이나 보호 상태가 실제와 다르다");
    }
    let truth = list::read_checked(&root.join(&entry.pdf), &entry.pdf_sha256)?;
    let truth = pdf::remembered(&truth, &entry.pdf_sha256)?;
    let stripped = match document::strip_stored_lines(&bytes) {
        _ if entry.protection != Protection::None || entry.format == Format::OutOfScope => None,
        // 지울 수 있어야 하는 문서다. 조용히 분모에서 빼지 않는다.
        Err(error) => Some(engine::Answer::Failed {
            error: format!("줄 정보를 지우지 못함: {error:#}"),
        }),
        Ok(bytes) => {
            let extension = Path::new(&entry.path).extension().unwrap_or_default().to_string_lossy();
            let copy = scratch.join(format!("{}.{extension}", entry.sha256));
            fs::write(&copy, bytes)?;
            let answer = engine.layout(&copy)?.map(|layout| score::score(&truth, &layout));
            fs::remove_file(&copy)?;
            Some(answer)
        }
    };
    Ok(Scored {
        path: entry.path.clone(),
        group: entry.group(),
        pdf_pages: truth.pages.len(),
        pdf_text_pages: truth.text_page_count(),
        pdf_lines: truth.line_count(),
        pdf_unreadable: truth.unreadable.clone(),
        layout: engine.layout(&document)?.map(|layout| score::score(&truth, &layout)),
        stripped,
        edit: if layout_only {
            None
        } else {
            Some(engine.edit(&document)?)
        },
    })
}
