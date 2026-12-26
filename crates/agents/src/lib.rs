//! 사용자가 깔아 둔 AI 명령줄 도구(Claude Code, Codex, Antigravity)를 띄우고, 저마다 다른 말을 하나의 사건 흐름으로 바꾼다. 문서를 모른다.
//!
//! 도구는 고치지 않은 원본을 그대로 띄우고 로그인도 그 도구의 것을 쓴다. 우리가 붙인 도구 말고는 아무것도 못 하게 한다. 문서의 글에 숨은 지시가 디스크나 인터넷으로 나가는 길을 막는 것은 부탁의 말이 아니라 이것이다.

mod antigravity;
mod claude;
mod codex;
mod faults;
mod find;
mod process;

use process::{Handle, Process};
use serde_json::Value;
use std::{
    ffi::OsString,
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

pub use faults::Fault;
pub use find::{Status, find, shell_path, status};

/// 우리 도구 서버의 이름. 세 연결이 모두 이 이름으로 우리 도구를 알아본다.
pub const SERVER: &str = "doocom";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Claude,
    Codex,
    Antigravity,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Claude, Kind::Codex, Kind::Antigravity];

    /// 실행 파일의 이름
    pub fn program(self) -> &'static str {
        match self {
            Kind::Claude => "claude",
            Kind::Codex => "codex",
            Kind::Antigravity => "agy",
        }
    }

    /// 터미널에서 로그인하는 명령. 로그인은 그 도구가 하고 우리는 끼지 않는다.
    pub fn login(self) -> &'static str {
        match self {
            Kind::Claude => "claude auth login",
            Kind::Codex => "codex login",
            Kind::Antigravity => "agy login",
        }
    }

    /// 따로 고르지 않았을 때의 모델과 노력 수준. 글을 고치고 칸을 채우는 일은 빠른 모델이 낫다. Antigravity는 이것만으로 첫 답이 55초에서 12초가 되었다.
    pub fn usual(self) -> (Option<&'static str>, Option<&'static str>) {
        match self {
            Kind::Claude => (Some("sonnet"), Some("low")),
            Kind::Codex => (None, Some("low")),
            Kind::Antigravity => (Some("gemini-4-hydrogen-low"), None),
        }
    }
}

/// 어떻게 띄우는가
#[derive(Clone, Debug)]
pub struct Launch {
    pub program: PathBuf,
    /// 로그인 셸의 `PATH`. Finder에서 켠 앱에는 없다.
    pub path: Option<OsString>,
    /// 앱의 자료 폴더 안에서 이 연결이 쓸 곳. 그 안에 빈 작업 폴더와, 사용자의 것과 섞이지 않을 설정을 둔다.
    pub home: PathBuf,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// 추론의 글을 보내 달라고 하는가. 도구가 그 옵션을 모르면 `Fault::NoThoughts`로 끝난다.
    pub thoughts: bool,
    /// 처음에 한 번 주는 지시
    pub instructions: String,
    /// 우리 도구 서버(stdio MCP)를 띄우는 명령과 환경 변수
    pub server: Vec<String>,
    pub environment: Vec<(String, String)>,
    /// 우리 도구인지 묻는 명령. 표준 입력으로 도구 부르기를 받아 허락을 답한다. Antigravity는 웹 찾기와 하위 에이전트를 묻지 않고 실행하므로 이것으로 막는다.
    pub gate: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// 말을 주고받을 준비가 됐다. 고를 수 있는 모델을 아는 연결이면 (이름, 보일 이름)을 준다.
    Ready {
        model: Option<String>,
        models: Vec<(String, String)>,
    },
    /// 추론을 시작했다. 뒤의 `Thought`는 앞의 추론과 다른 문단이다.
    Thinking,
    /// AI가 보낸 추론의 한 조각. 보내지 않는 도구와 모델이 있고, 그때는 `Thinking`만 온다.
    Thought(String),
    /// 뜻이 있는 말은 아니지만 일하고 있다. 긴 고침을 적는 동안에는 이것만 온다.
    Alive,
    /// 도구를 부르기 시작했다. 우리 도구의 이름만 온다.
    Tool(String),
    /// 새 말을 시작한다. 뒤의 `Text`는 앞의 말과 다른 문단이다.
    Message,
    /// 말의 한 조각
    Text(String),
    /// 부탁 하나에 답을 마쳤다. 다음 부탁을 받을 수 있다.
    Ended,
    /// 더 이어 갈 수 없다. 프로세스는 끝났거나 곧 끝난다.
    Failed(Fault),
    /// 모르는 말이 왔다. 도구가 바뀌었을 수 있다. 멈추지는 않는다.
    Unknown(String),
}

/// 붙인 그림
#[derive(Clone, Debug)]
pub struct Image {
    /// `image/png`
    pub kind: String,
    pub base64: String,
}

/// 한 연결의 말하는 법. 프로세스를 모르고 줄만 주고받는다.
///
/// 부탁마다 `Ended`나 `Failed`가 꼭 한 번 나온다. 부른 쪽은 그것이 올 때까지 기다린다.
trait Talk: Send {
    /// 띄우자마자 보낼 줄들
    fn opening(&mut self) -> Vec<String> {
        vec![]
    }
    fn say(&mut self, text: &str, images: &[Image]) -> Vec<String>;
    fn read(&mut self, line: &Value) -> Vec<Reply>;
    /// 하던 답을 멈춘다. 아직 보내지 않은 부탁이면 여기서 끝난다.
    fn interrupt(&mut self) -> Vec<Reply>;
}

enum Reply {
    Tell(Event),
    Send(String),
}

/// 띄워 둔 AI 하나. 놓으면 끝난다. 어느 부름도 부른 스레드를 붙들지 않는다.
pub struct Agent {
    talk: Arc<Mutex<Box<dyn Talk>>>,
    process: Process,
    teller: Arc<Teller>,
}

/// 사건을 알리는 입. 끝까지 가지 못했다고 말한 뒤에는 닫힌다.
struct Teller {
    tell: Box<dyn Fn(Event) + Send + Sync>,
    has_failed: AtomicBool,
}

impl Teller {
    fn answer(&self, replies: Vec<Reply>, handle: &Handle) {
        for reply in replies {
            if self.has_failed.load(Ordering::Acquire) {
                return;
            }
            match reply {
                Reply::Send(line) => handle.write(line),
                Reply::Tell(event) => {
                    if let Event::Failed(fault) = &event {
                        if self.has_failed.swap(true, Ordering::AcqRel) {
                            return;
                        }
                        // 문서 밖의 도구를 쓰고 있으면 한 순간도 더 두지 않는다. 알리는 것보다 끝내는 것이 먼저다.
                        match fault {
                            Fault::Outside(_) => handle.kill(),
                            _ => drop(Process(handle.clone())),
                        }
                    }
                    (self.tell)(event);
                }
            }
        }
    }
}

impl Agent {
    /// 띄운다. 사건은 다른 스레드에서 `tell`로 온다. 끝난 뒤에는 아무것도 오지 않는다.
    pub fn start(kind: Kind, launch: &Launch, tell: impl Fn(Event) + Send + Sync + 'static) -> Result<Agent, Fault> {
        let work = launch.home.join("empty");
        std::fs::create_dir_all(&work).map_err(|error| Fault::Broken(error.to_string()))?;
        let (command, talk): (_, Box<dyn Talk>) = match kind {
            Kind::Claude => claude::start(launch)?,
            Kind::Codex => codex::start(launch)?,
            Kind::Antigravity => antigravity::start(launch)?,
        };
        let talk = Arc::new(Mutex::new(talk));
        let teller = Arc::new(Teller {
            tell: Box::new(tell),
            has_failed: AtomicBool::new(false),
        });
        let (reader, speaker) = (talk.clone(), teller.clone());
        let process = Process::start(command, &work, launch.path.as_ref(), move |line, handle| {
            let replies = match line {
                process::Said::Line(text) => match serde_json::from_str::<Value>(&text) {
                    Ok(own) => {
                        let replies = reader.lock().unwrap_or_else(PoisonError::into_inner).read(&own);
                        if replies.is_empty() {
                            vec![Reply::Tell(Event::Alive)]
                        } else {
                            replies
                        }
                    }
                    // 도구가 줄 사이에 사람에게 하는 말을 섞기도 한다.
                    Err(_) => vec![],
                },
                process::Said::Ended(last) => vec![Reply::Tell(Event::Failed(faults::ended(&last)))],
            };
            speaker.answer(replies, handle);
        })?;
        let agent = Agent { talk, process, teller };
        let opening = agent.talk().opening();
        agent.write(opening);
        Ok(agent)
    }

    fn talk(&self) -> std::sync::MutexGuard<'_, Box<dyn Talk>> {
        self.talk.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self, lines: Vec<String>) {
        lines.into_iter().for_each(|line| self.process.0.write(line));
    }

    /// 부탁 하나. 앞의 부탁에 답하는 중이면 부르지 않는다.
    pub fn say(&self, text: &str, images: &[Image]) {
        let lines = self.talk().say(text, images);
        self.write(lines);
    }

    /// 하던 답을 멈추라고 한다. 멈추면 `Ended`가 온다. 듣지 않는 도구도 있으므로 부른 쪽이 기다리다 놓는다.
    pub fn interrupt(&self) {
        let replies = self.talk().interrupt();
        self.teller.answer(replies, &self.process.0);
    }

    /// 끝날 때까지 기다린다. 앱이 꺼질 때 쓴다. 놓기만 하면 정리하던 스레드가 앱과 함께 사라져 도구가 남을 수 있다.
    pub fn finish(&self) {
        self.process.0.finish();
    }
}

/// 우리 도구의 이름이면 그 이름만. `mcp__doocom__read`는 `read`다.
fn our_tool(name: &str) -> Option<&str> {
    name.strip_prefix("mcp__")?.strip_prefix(SERVER)?.strip_prefix("__")
}
