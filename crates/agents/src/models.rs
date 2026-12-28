//! 고를 수 있는 모델의 목록. 대화를 시작하지 않고 도구에 물어, 한도를 쓰지 않는다.

use crate::{
    Kind, antigravity, claude, codex,
    process::{Plan, Process, Said},
};
use std::{
    ffi::OsStr,
    path::Path,
    sync::mpsc::channel,
    time::{Duration, Instant},
};

/// 도구가 이만큼 답하지 않으면 그만둔다. 가장 느린 것(Antigravity)이 4초다.
const PATIENCE: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    /// 도구에 주는 이름. `opus`처럼 그 계열의 가장 새 모델을 가리키는 별칭이기도 하다.
    pub id: String,
    /// 도구가 알려 준 정식 이름
    pub name: String,
    /// 고를 수 있는 노력 수준. 낮은 것부터다. 없으면 그 모델은 받지 않는다.
    pub efforts: Vec<Effort>,
    /// 따로 고르지 않았을 때 답하는 모델
    pub is_usual: bool,
    /// 도구가 옛 모델로 따로 묶어 둔 것
    pub is_older: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effort {
    /// 도구의 말 그대로: `low`, `xhigh`
    pub level: String,
    /// 이 수준의 모델을 부르는 이름. 노력 수준을 따로 받지 않고 모델의 이름에 넣은 도구에만 있다. 이어 붙여 만들면 없는 이름이 생길 수 있어 도구가 준 것을 그대로 쥔다.
    pub model: Option<String>,
}

impl Effort {
    pub(crate) fn plain(level: &str) -> Effort {
        Effort {
            level: level.to_owned(),
            model: None,
        }
    }
}

/// 아는 노력 수준. 낮은 것부터다.
pub(crate) const LEVELS: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];

/// 고를 수 없게 하는 것. 스스로 일을 나누거나 오래 도는 것이라 문서 고치기에 맞지 않는다.
pub(crate) const BARRED: [&str; 2] = ["ultra", "persistent"];

/// 목록을 묻는 법. 도구마다 다르다.
pub(crate) trait Listing: Send {
    /// 띄우자마자 보낼 줄들
    fn opening(&self) -> Vec<String> {
        vec![]
    }
    fn read(&mut self, line: &str) -> Step;
    /// 더 말하지 않고 끝났다.
    fn ended(self: Box<Self>) -> Vec<Model> {
        vec![]
    }
}

pub(crate) enum Step {
    Wait,
    Send(Vec<String>),
    Done(Vec<Model>),
}

/// 이 도구에서 고를 수 있는 모델들. 답이 없거나 모르는 꼴이면 비어 있다. 몇 초 걸리기도 하므로 주 스레드에서 부르지 않는다. 돌아올 때 띄운 프로세스는 끝나 있다.
///
/// `home`은 `Launch::home`과 같은 곳이다. 그 안에 목록을 물을 때만 쓰는 폴더를 따로 둔다. 부탁이 쓰는 곳과 함께 쓰면 두 일이 겹칠 때 서로의 설정을 덮는다.
pub fn models(kind: Kind, program: &Path, path: Option<&OsStr>, home: &Path) -> Vec<Model> {
    let own = home.join("models");
    let work = own.join("empty");
    let listing: std::io::Result<(Plan, Box<dyn Listing>)> = std::fs::create_dir_all(&work).and_then(|()| match kind {
        Kind::Claude => Ok(claude::listing(program)),
        Kind::Codex => codex::listing(program, &own, home),
        Kind::Antigravity => Ok(antigravity::listing(program)),
    });
    let Ok((plan, mut listing)) = listing else {
        return vec![];
    };
    let (put, heard) = channel();
    let path = path.map(OsStr::to_owned);
    let Ok(process) = Process::start(plan, &work, path.as_ref(), move |said, _| _ = put.send(said)) else {
        return vec![];
    };
    listing.opening().into_iter().for_each(|line| process.0.write(line));
    let start = Instant::now();
    let mut found = loop {
        match heard.recv_timeout(PATIENCE.saturating_sub(start.elapsed())) {
            Ok(Said::Line(line)) => match listing.read(&line) {
                Step::Wait => {}
                Step::Send(lines) => lines.into_iter().for_each(|line| process.0.write(line)),
                Step::Done(found) => break found,
            },
            Ok(Said::Ended(_)) => break listing.ended(),
            Err(_) => break vec![],
        }
    };
    process.0.finish();
    for own in &mut found {
        own.efforts.retain(|own| !BARRED.contains(&&own.level[..]));
    }
    found
}
