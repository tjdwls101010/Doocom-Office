//! 문서 창 하나의 대화. AI의 프로세스 하나와, 지금 하는 부탁 하나를 들고 있다.

use crate::{
    attachment::{Attachment, Content},
    desk::{Desk, random},
    folder::{Folder, Opened, Shown},
    prompt::{INSTRUCTIONS, Moment, compose},
    shelf::Shelf,
    tools::{Answer, Work},
};
use doocom_agents::{Agent, Fault, Image, Kind, Launch};
use doocom_engine::{Address, Clash, Fitted, NotNow, Outdated, Reading, ReviewReport, Session};
use doocom_model::{document::Document, protection::Protection};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::VecDeque,
    ffi::OsString,
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use thiserror::Error;

/// 멈추라는 말을 듣고 조용해지기를 기다리는 시간. 넘으면 프로세스를 끝낸다.
const PATIENCE: Duration = Duration::from_secs(5);
/// 답의 주소를 풀 수 있게 문서를 기억하는 답의 수. 문단을 나누어 가지므로 하나가 차지하는 것은 작다.
const TOLD: usize = 20;
/// 되돌리기 메뉴에 보일 이름
const NAME: &str = "두컴 AI의 편집";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// 답만 한다.
    Ask,
    /// 고치고 표시를 남긴다.
    Review,
    /// 고치고 표시를 남기지 않는다.
    Auto,
}

/// 어느 AI에게 시키는가
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub kind: Kind,
    pub program: PathBuf,
    /// 로그인 셸의 `PATH`
    pub path: Option<OsString>,
    pub model: Option<String>,
    pub effort: Option<String>,
}

/// 부탁이 문서의 어디까지 닿는가
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sight {
    /// 문서를 보지 않는다. 붙인 자료와 말만 본다.
    Nothing,
    Document,
    /// 읽기는 문서 전체, 고치기는 이 문단들 안에서만 한다. 앞뒤를 읽어야 맞게 고친다.
    Chosen(Vec<Address>),
}

impl Sight {
    fn inside(&self) -> Option<&[Address]> {
        match self {
            Sight::Chosen(own) => Some(own),
            _ => None,
        }
    }
}

pub struct Ask {
    pub choice: Choice,
    pub mode: Mode,
    pub text: String,
    /// 문서의 이름
    pub name: String,
    pub sight: Sight,
    /// 화면에 보이는 쪽들. 1부터 센다.
    pub visible: Vec<usize>,
    pub attachments: Vec<Attachment>,
    /// 이번에 붙인 폴더들
    pub folders: Vec<Folder>,
}

/// 끝까지 가지 못한 까닭
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Missing,
    SignedOut,
    Limit,
    Model,
    Lost,
    Outside,
    /// 오래 아무 말이 없어 끝냈다.
    Silent,
    Broken,
}

/// 부르는 쪽에 알리는 것. 다른 스레드에서 온다. `number`는 `ask`가 준 부탁의 번호다.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Event {
    /// 무엇을 하고 있는지 사람에게 보일 한 줄
    Step {
        number: u64,
        told: String,
        /// 마친 뒤에 부를 이름: "4쪽 읽기"
        name: String,
    },
    /// 도구의 답을 받고 생각하는 중이다.
    Thinking {
        number: u64,
    },
    /// AI가 보낸 추론의 한 조각. 앞에 `Thinking`이 왔으면 새 문단이다. 보내지 않는 AI도 있다. 대화의 기록에 남지 않고 다음 부탁에도 넣지 않는다.
    Thought {
        number: u64,
        text: String,
    },
    /// 새 말을 시작한다.
    Message {
        number: u64,
    },
    Text {
        number: u64,
        text: String,
    },
    /// 여기까지의 말은 하던 일의 이야기였다. 이어서 도구를 부른다. `Step`은 도구 쪽에서 따로 와 말보다 먼저 닿을 수 있지만, 이것은 말과 같은 차례로 온다.
    Aside {
        number: u64,
    },
    /// 고치는 도구(`edit`)를 불렀다. 말과 같은 차례로 온다. 이 뒤의 말은 결과가 문서에 들어가기 전에는 사실이 아닐 수 있다.
    Editing {
        number: u64,
    },
    /// 지금까지 이 부탁에서 AI가 읽은, 폴더의 파일들. 글이나 그림이 실제로 간 것만이고, 하나씩 늘 때마다 온다.
    Read {
        number: u64,
        files: Vec<String>,
    },
    /// 답을 마쳤다. 고친 것이 있으면 `fit`을 부를 차례다. `has_edited`면 고치는 도구를 부른 적이 있다: 그런데 고친 것이 없으면 거절됐거나 달라진 것이 없다.
    Finished {
        number: u64,
        has_changes: bool,
        has_edited: bool,
    },
    /// 넣을 결과가 됐다. `take`를 부를 차례다. 이 부탁이 고친 곳들, AI가 읽은 뒤에 사람이 고친 곳들, 넣기 앞뒤의 쪽수를 함께 준다.
    Fitted {
        number: u64,
        report: Option<ReviewReport>,
        outdated: Outdated,
        pages: (usize, usize),
    },
    /// 그사이 사람이 같은 곳을 고쳐 넣지 않았다. 부탁은 끝났다.
    Clashed {
        number: u64,
        at: Option<String>,
        told: String,
    },
    /// 멈췄다. 부탁은 끝났고 문서는 그대로다.
    Stopped {
        number: u64,
    },
    /// 끝까지 가지 못했다. 부탁은 끝났고 문서는 그대로다.
    Failed {
        number: u64,
        reason: Reason,
        /// 한도가 풀리는 때. 유닉스 시간이다.
        until: Option<u64>,
        /// AI의 도구가 한 말 그대로
        said: String,
    },
}

/// 보낸 부탁
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Sent {
    /// 부탁의 번호
    pub number: u64,
    /// 붙인 자료가 모두 합쳐 한도를 넘어 놓은, 앞에서 붙인 것들의 이름. 다시 쓰려면 다시 붙인다.
    pub shed: Vec<String>,
}

/// 부탁을 보내지 못했다.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum NotAsked {
    #[error("앞의 요청이 아직 끝나지 않았다")]
    Busy,
    #[error("선택한 곳을 찾을 수 없다: {0}")]
    Place(String),
    #[error("한 번에 붙인 자료가 모두 {0}MB를 넘는다. 나누어 붙인다")]
    Large(u64),
}

/// 결과를 넣지 못했다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum NotTaken {
    #[error("넣을 결과가 없다")]
    Nothing,
    #[error(transparent)]
    NotNow(#[from] NotNow),
}

/// 보관해 둔 문답 하나
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Recalled {
    pub ask: String,
    pub answer: String,
    /// 붙였던 자료의 이름들
    #[serde(default)]
    pub attached: Vec<String>,
}

pub struct Room(Arc<RoomInside>);

pub(crate) struct RoomInside {
    desk: Arc<Desk>,
    mark: String,
    /// 이 대화의 프로세스만 쓰는 폴더
    home: PathBuf,
    tell: Box<dyn Fn(Event) + Send + Sync>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    agent: Option<Running>,
    /// 띄운 수. 끝낸 프로세스가 뒤늦게 하는 말을 가려낸다.
    launched: u64,
    turn: Option<Turn>,
    /// 멈추라고 한 때. 조용해지면 비운다.
    stopping: Option<Instant>,
    /// 멈추는 동안 받은 부탁
    next: Option<Prepared>,
    number: u64,
    /// 마친 부탁과 답들
    history: Vec<(String, String)>,
    /// 답이 말한 주소를 풀 문서들. 부탁의 번호마다 하나이고 오래된 것부터 버린다.
    told: VecDeque<(u64, Document)>,
    since: Vec<&'static str>,
    /// 지금까지 붙인 자료
    shelf: Shelf,
    folders: Vec<Folder>,
    /// 놓거나 뺀 자료에 대해 AI가 아직 듣지 못한 말. 답을 끝까지 들으면 비운다.
    news: Vec<String>,
    /// AI가 마지막으로 안 문서
    seen: Option<Document>,
    /// 마지막 부탁과, 거기까지 AI가 읽은 문단들. 문서가 그대로면 다음 부탁이 이어받는다.
    read: Option<(u64, Reading)>,
    used: Option<Instant>,
}

struct Running {
    choice: Choice,
    agent: Arc<Agent>,
}

struct Turn {
    number: u64,
    mode: Mode,
    ask: String,
    said: String,
    /// 마지막으로 도구를 부른 뒤에 한 말이 있는가
    has_words: bool,
    /// 고치는 도구를 부른 적이 있으면, 마지막으로 부른 때 `said`의 길이
    edited: Option<usize>,
    work: Arc<Mutex<Work>>,
    /// 지금까지 AI에게 간 글. 도구 하나가 끝날 때마다 옮겨 적는다. 멈출 때 도구가 `work`를 쓰고 있어도 앞에서 읽은 것을 안다.
    read: Option<Reading>,
    /// 추론을 보이는 옵션을 주고 띄웠으면, 그때 보낸 것. 도구가 그 옵션을 몰라 시작도 못 했으면 옵션 없이 한 번 다시 보낸다. 옵션 없이 띄운 뒤의 같은 실패는 다시 보내도 풀리지 않는다.
    sent_as: Option<Arc<Prepared>>,
    /// 폴더에서 읽은 파일들
    files: Vec<Opened>,
    /// 보낸 순간의 문서
    start: Document,
    heard: Instant,
    /// AI에게 갔는가. 가기 전이면 멈추라고 할 것이 없다.
    is_sent: bool,
    /// 문서를 보는 부탁인가
    sees: bool,
    /// 보낸 때(유닉스 마이크로초). AI가 이보다 먼저 부른 도구는 앞의 부탁의 것이다.
    sent: u64,
    phase: Phase,
}

impl Turn {
    /// 마지막으로 고치기를 부른 뒤의 말. 부른 적이 없으면 모든 말이다.
    fn last_words(&self) -> &str {
        self.said.get(self.edited.unwrap_or(0)..).unwrap_or("").trim()
    }
}

enum Phase {
    /// AI가 일하는 중
    Working,
    /// 답을 마쳤고 넣기를 기다린다.
    Done,
    Fitted(Box<Fitted>),
}

/// 보낼 채비를 마친 부탁
#[derive(Clone)]
struct Prepared {
    number: u64,
    choice: Choice,
    /// 처음의 대화까지 넣은 글과, 넣지 않은 글
    fresh: String,
    following: String,
    images: Vec<Image>,
}

impl Room {
    pub fn new(desk: &Arc<Desk>, tell: impl Fn(Event) + Send + Sync + 'static) -> std::io::Result<Room> {
        let id = random()?;
        let inside = Arc::new(RoomInside {
            home: desk.own.join(id.get(..8).unwrap_or("")),
            mark: id.get(8..14).unwrap_or("").to_owned(),
            desk: desk.clone(),
            tell: Box::new(tell),
            state: Mutex::default(),
        });
        desk.watch(&inside);
        Ok(Room(inside))
    }

    /// 부탁을 보낸다. `session`에서 사본을 뜨고 바로 돌아온다. 한 부탁에 이름이 같은 자료가 둘이면 뒤의 것만 붙인다.
    pub fn ask(&self, mut ask: Ask, session: &Session) -> Result<Sent, NotAsked> {
        let own = &self.0;
        let mut state = own.state();
        if state.turn.is_some() {
            return Err(NotAsked::Busy);
        }
        let limit = own.desk.setup.shelf;
        let all = std::mem::take(&mut ask.attachments);
        for own in all {
            ask.attachments.retain(|kept| kept.name != own.name);
            ask.attachments.push(own);
        }
        if ask.attachments.iter().map(|own| own.size).sum::<u64>() > limit {
            return Err(NotAsked::Large(limit >> 20));
        }
        let mut errand = session.errand(ask.sight.inside()).map_err(NotAsked::Place)?;
        state.number += 1;
        let number = state.number;
        let distribution = "배포용 문서라 고칠 수 없다. 읽고 답하는 것만 된다";
        let refusal = match ask.mode {
            Mode::Ask => Some(
                "지금은 질문 모드라 고칠 수 없다. 어떻게 고치면 되는지 말로 답하고, 모드를 바꾸면 고쳐 줄 수 있다고 알린다",
            ),
            _ if ask.sight == Sight::Nothing => Some("사람이 이 부탁에서 문서를 뗐다. 고칠 문서가 없다"),
            _ if matches!(errand.start().protection, Protection::Distribution { .. }) => Some(distribution),
            _ => None,
        };
        let images = ask.attachments.iter().filter_map(|own| match &*own.content {
            Content::Picture { kind, base64 } => Some(Image {
                kind: (*kind).to_owned(),
                base64: base64.clone(),
            }),
            _ => None,
        });
        let images: Vec<Image> = images.collect();
        // 문서를 뗀 부탁에는 문서의 일을 적지 않는다. 다음에 말한다.
        let sees = ask.sight != Sight::Nothing;
        let mut since = if sees { std::mem::take(&mut state.since) } else { vec![] };
        if let Some((_, own)) = &state.read {
            errand.recall(own.clone());
        }
        if state.seen.as_ref().is_some_and(|own| !session.is_at(own)) {
            since.push("사람이 문서를 고쳤다. 앞에서 읽은 글과 주소는 낡았으니 다시 읽는다");
        }
        let shed = state.shelf.add(&ask.attachments, limit);
        if !shed.is_empty() {
            let told = format!("붙인 자료가 너무 많아 앞의 것을 놓았다. 이제 없다: {}", shed.join(", "));
            state.news.push(told);
        }
        for new in &ask.folders {
            // 같은 폴더를 다시 붙이면 새 목록으로 갈음한다. 앞의 것이 아직 글을 뽑고 있으면 멈춘다.
            for old in state.folders.extract_if(.., |own| own.place() == new.place()) {
                if !old.is_same(new) {
                    old.close();
                }
            }
            state.folders.push(new.clone());
        }
        let folders: Vec<Shown> = state.folders.iter().map(Folder::shown).collect();
        let (shelf, news) = (state.shelf.clone(), state.news.clone());
        let history = state.history.clone();
        let work = Arc::new(Mutex::new(Work {
            errand,
            refusal,
            sees,
            attachments: shelf.all().to_vec(),
            folders: folders.clone(),
            sent: 0,
            mark: own.mark.clone(),
        }));
        state.turn = Some(Turn {
            number,
            mode: ask.mode,
            is_sent: false,
            sees,
            sent: 0,
            sent_as: None,
            start: session.document().clone(),
            ask: ask.text.clone(),
            said: String::new(),
            has_words: false,
            edited: None,
            work: work.clone(),
            read: None,
            files: vec![],
            heard: Instant::now(),
            phase: Phase::Working,
        });
        drop(state);
        let (room, selected) = (own.clone(), session.selected());
        // 긴 문서를 읽고 프로세스를 띄우는 일로 주 스레드를 붙들지 않는다.
        std::thread::spawn(move || {
            let mut held = work.lock().unwrap_or_else(PoisonError::into_inner);
            let Work { errand, .. } = &mut *held;
            let is_new = |own: &Attachment| ask.attachments.iter().any(|new| new.is_same(own));
            let moment = Moment {
                mode: ask.mode,
                is_fixed: refusal == Some(distribution),
                name: &ask.name,
                selected: &selected,
                sight: &ask.sight,
                visible: &ask.visible,
                kept: shelf.all().iter().filter(|own| !is_new(own)).collect(),
                attachments: &ask.attachments,
                folders: folders
                    .iter()
                    .map(|own| (own, ask.folders.iter().any(|new| own.is_of(new))))
                    .collect(),
                news: &news,
                since,
                mark: &room.mark,
            };
            let fresh = compose(&moment, errand, &history, &ask.text);
            let following = match history.is_empty() {
                true => fresh.clone(),
                false => compose(&moment, errand, &[], &ask.text),
            };
            let reading = errand.reading().clone();
            drop(held);
            if let Some(turn) = room.state().turn.as_mut().filter(|own| own.number == number) {
                turn.read = Some(reading);
            }
            room.send(Prepared {
                number,
                choice: ask.choice,
                fresh,
                following,
                images,
            });
        });
        Ok(Sent { number, shed })
    }

    /// 하던 부탁을 멈춘다. 문서에는 아무것도 넣지 않는다.
    pub fn stop(&self) {
        let own = &self.0;
        let mut state = own.state();
        let Some(turn) = state.turn.take() else { return };
        state.next = None;
        state.used = Some(Instant::now());
        let known = (turn.is_sent && turn.sees).then(|| turn.start.clone());
        // 멈춘 AI도 그때까지 읽은 글을 기억한다. 가지 않은 부탁의 글은 읽은 것이 아니다.
        if let Some(read) = turn.read.filter(|_| turn.is_sent) {
            state.read = Some((turn.number, read));
        }
        state.remember(turn.number, turn.start, known);
        state.since = vec![
            "앞의 부탁은 사람이 멈췄다. 그 일은 더 하지 않는다. 문서에는 아무것도 들어가지 않았으니 그때 고친 뒤의 주소도 버린다",
        ];
        state.history.push((turn.ask, "(사람이 멈췄다)".into()));
        let agent = match turn.phase {
            Phase::Working if turn.is_sent => state.agent.as_ref().map(|own| own.agent.clone()),
            _ => None,
        };
        if agent.is_some() {
            state.stopping = Some(Instant::now());
        }
        drop(state);
        agent.inspect(|own| own.interrupt());
        (own.tell)(Event::Stopped { number: turn.number });
    }

    /// 지금 문서에 넣을 결과를 다른 스레드에서 만든다. `now`는 `Session::twin`이다. 되면 `Fitted`, 부딪히면 `Clashed`가 온다.
    pub fn fit(&self, now: Session) {
        let room = self.0.clone();
        let state = room.state();
        let Some(turn) = state.turn.as_ref().filter(|own| !matches!(own.phase, Phase::Working)) else {
            return;
        };
        let (number, mode, work) = (turn.number, turn.mode, turn.work.clone());
        drop(state);
        std::thread::spawn(move || {
            let mut held = work.lock().unwrap_or_else(PoisonError::into_inner);
            let fitted = catch_unwind(AssertUnwindSafe(|| {
                let own = held.errand.fit(now)?;
                let own = if mode == Mode::Auto { own.confirmed() } else { own };
                let report = own.report();
                Ok((own, report))
            }));
            let reading = held.errand.reading().clone();
            drop(held);
            let fitted = fitted.unwrap_or_else(|_| {
                Err(Clash::Different {
                    reason: "내부 오류가 발생했다".into(),
                })
            });
            let mut state = room.state();
            let Some(turn) = state.turn.as_mut().filter(|own| own.number == number) else {
                return;
            };
            let event = match fitted {
                Ok((own, report)) => {
                    let (pages, outdated) = (own.pages(), own.outdated().clone());
                    turn.phase = Phase::Fitted(Box::new(own));
                    Event::Fitted {
                        number,
                        report,
                        outdated,
                        pages,
                    }
                }
                Err(clash) => {
                    let at = match &clash {
                        Clash::Touched { at } => Some(at.to_string()),
                        _ => None,
                    };
                    state.remember_start();
                    state.read = Some((number, reading));
                    state.finish("(그사이 사람이 같은 곳을 고쳐 문서에 넣지 못했다)");
                    state.since = vec!["앞의 부탁의 결과는 그사이 사람이 같은 곳을 고쳐서 문서에 들어가지 않았다"];
                    let told = clash.to_string();
                    Event::Clashed { number, at, told }
                }
            };
            drop(state);
            (room.tell)(event);
        });
    }

    /// 만들어 둔 결과를 문서에 넣는다. 되돌리기 한 번이다. `NotNow::Stale`이면 `fit`부터 다시 한다.
    pub fn take(&self, session: &mut Session) -> Result<(), NotTaken> {
        let mut state = self.0.state();
        let turn = state.turn.as_mut().ok_or(NotTaken::Nothing)?;
        let number = turn.number;
        let Phase::Fitted(own) = std::mem::replace(&mut turn.phase, Phase::Done) else {
            return Err(NotTaken::Nothing);
        };
        // 조합 중이면 결과는 그대로 쓸 수 있다. 다시 만들게 하지 않는다.
        if session.composing().is_some() || session.is_trying() {
            turn.phase = Phase::Fitted(own);
            return Err(NotNow::Busy.into());
        }
        session.take(*own, NAME)?;
        // 답의 주소는 AI가 고친 사본의 것이다. 그사이 사람이 앞에 문단을 끼웠으면 지금 문서의 것과 다르다.
        let mut held = turn.work.lock().unwrap_or_else(PoisonError::into_inner);
        let (told, known) = (held.errand.session().document().clone(), held.errand.known());
        drop(held);
        // 앞의 고치기가 거절됐는데 한 "고쳤습니다"는 남기지 않는다. 화면에도 마지막 말만 있다.
        let words = state.turn.as_ref().map(Turn::last_words).unwrap_or_default();
        let words = if words.is_empty() {
            "(고쳐서 문서에 넣었다)"
        } else {
            words
        }
        .to_owned();
        state.finish(&words);
        // 그사이 사람이 다른 곳을 고쳤으면 AI가 아는 것은 지금 문서가 아니라 제 사본이다. 다음 부탁에서 다시 읽으라고 말한다.
        state.remember(number, told.clone(), Some(told));
        state.read = Some((number, known));
        Ok(())
    }

    /// 이 부탁의 답이 말한 주소가 지금 문서의 어디이고 몇 쪽인가. 없어졌으면 `None`이다.
    pub fn place(&self, number: u64, at: &Address, session: &mut Session) -> Option<(Address, Option<usize>)> {
        let state = self.0.state();
        // 묻기만 하는 부탁의 답은 오는 대로 보인다. 그때는 아직 끝나지 않아 보낸 순간의 문서로 푼다.
        let told = state.told.iter().find(|(own, _)| *own == number).map(|(_, own)| own);
        let working = state.turn.as_ref().filter(|own| own.number == number);
        let then = told.or(working.map(|own| &own.start))?.clone();
        drop(state);
        let now = session.place_since(&then, at)?;
        let page = session.page_at(&now);
        Some((now, page))
    }

    /// 고친 것 없이 끝난 부탁에서 AI가 읽은 뒤에, 사람이 `session`에서 글을 고친 곳들. 끝나자마자 묻는다. 고친 부탁의 것은 `Event::Fitted`에 있다.
    pub fn outdated(&self, number: u64, session: &mut Session) -> Outdated {
        let state = self.0.state();
        let reading = state.read.as_ref().filter(|(own, _)| *own == number);
        let Some(reading) = reading.map(|(_, own)| own.clone()) else {
            return Outdated::default();
        };
        drop(state);
        reading.outdated(session)
    }

    /// 붙인 자료 하나를 이 대화에서 뺀다. 이미 보낸 것은 거둘 수 없으므로 그것을 본 프로세스를 내보내고, 다음 부탁은 새 프로세스에서 시작한다. 답하는 중이거나 이미 다른 것이 갈음했으면 거짓이다.
    pub fn detach(&self, own: &Attachment) -> bool {
        let mut state = self.0.state();
        if state.turn.is_some() || !state.shelf.remove(own) {
            return false;
        }
        state
            .news
            .push(format!("사람이 이 대화에서 뺀 자료. 더 쓰지 않는다: {}", own.name));
        // 멈추기를 기다리던 프로세스도 이것이다.
        state.stopping = None;
        let agent = state.dismiss();
        drop(state);
        drop(agent);
        true
    }

    /// 붙인 폴더를 이 대화에서 뺀다. `detach`와 같다.
    pub fn detach_folder(&self, own: &Folder) -> bool {
        let mut state = self.0.state();
        let count = state.folders.len();
        if state.turn.is_some() {
            return false;
        }
        state.folders.retain(|kept| !kept.is_same(own));
        if state.folders.len() == count {
            return false;
        }
        own.close();
        let told = format!("사람이 이 대화에서 뺀 폴더. 더 쓰지 않는다: {}", own.name());
        state.news.push(told);
        state.stopping = None;
        let agent = state.dismiss();
        drop(state);
        drop(agent);
        true
    }

    pub fn is_working(&self) -> bool {
        self.0.state().turn.is_some()
    }

    /// 나눈 말을 잊고 새 대화를 시작한다. 하던 부탁이 있으면 멈춘다.
    pub fn forget(&self) {
        self.stop();
        let mut state = self.0.state();
        let agent = state.dismiss();
        state.folders.iter().for_each(Folder::close);
        let number = state.number;
        *state = State {
            number,
            launched: state.launched,
            ..State::default()
        };
        drop(state);
        drop(agent);
    }

    /// 앱이 꺼진다. AI의 프로세스가 끝날 때까지 기다린다. 몇 초를 넘지 않는다.
    pub fn close(self) {
        let mut state = self.0.state();
        state.turn = None;
        let agent = state.dismiss();
        drop(state);
        agent.inspect(|own| own.agent.finish());
    }

    /// 보관해 둔 대화를 이어 간다. 붙였던 자료는 보관하지 않으므로 없다. 이름은 부탁과 함께 있어 AI가 있는 줄 알고 찾을 수 있다.
    pub fn recall(&self, history: Vec<Recalled>) {
        self.forget();
        let told = |own: Recalled| {
            let gone = match own.attached.is_empty() {
                true => String::new(),
                false => format!("\n(붙였던 자료: {}. 지금은 없다)", own.attached.join(", ")),
            };
            (own.ask + &gone, own.answer)
        };
        self.0.state().history = history.into_iter().map(told).collect();
    }
}

impl Drop for Room {
    /// 창이 닫혔다. 채비하던 스레드가 이 대화를 붙들고 있어도 아무것도 보내지 않는다.
    fn drop(&mut self) {
        let mut state = self.0.state();
        (state.turn, state.next) = (None, None);
        let agent = state.dismiss();
        drop(state);
        drop(agent);
    }
}

impl Drop for RoomInside {
    fn drop(&mut self) {
        // 프로세스가 끝난 뒤에 지운다. 먼저 지우면 끝나면서 다시 만든다.
        self.state().agent = None;
        let home = self.home.clone();
        std::thread::spawn(move || {
            std::thread::sleep(PATIENCE);
            let _ = std::fs::remove_dir_all(home);
        });
    }
}

impl State {
    /// 프로세스를 내보낸다. 끝나기까지 몇 초 동안 하는 말과 부르는 도구는 새 부탁의 것이 아니다.
    fn dismiss(&mut self) -> Option<Running> {
        self.launched += 1;
        self.agent.take()
    }

    /// 마친 부탁의 답은 `told`를 보고 한 말이고, AI가 아는 문서는 `seen`이 됐다. AI에게 가지 못했거나 문서를 뗀 부탁이면 없고, 앞의 것이 남는다.
    fn remember(&mut self, number: u64, told: Document, seen: Option<Document>) {
        self.told.push_back((number, told));
        if self.told.len() > TOLD {
            self.told.pop_front();
        }
        if seen.is_some() {
            self.seen = seen;
        }
    }

    /// 넣지 못하고 끝나는 부탁. 다시 할 때 그때 고른 문단이 지금 어디인지 물을 수 있다.
    fn remember_start(&mut self) {
        if let Some((number, start)) = self.turn.as_ref().map(|own| (own.number, own.start.clone())) {
            self.remember(number, start.clone(), Some(start));
        }
    }

    /// 부탁 하나를 마치고 `answer`를 그 답으로 기억한다.
    fn finish(&mut self, answer: &str) {
        self.used = Some(Instant::now());
        if let Some(turn) = self.turn.take() {
            self.history.push((turn.ask, answer.to_owned()));
        }
    }
}

impl RoomInside {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 채비를 마친 부탁을 보낸다. 프로세스가 없으면 띄운다.
    fn send(self: &Arc<Self>, own: Prepared) {
        let mut state = self.state();
        let Some(turn) = state.turn.as_mut().filter(|turn| turn.number == own.number) else {
            return;
        };
        turn.heard = Instant::now();
        if state.stopping.is_some() {
            state.next = Some(own);
            return;
        }
        let known = state.agent.as_ref().filter(|running| running.choice == own.choice);
        if let Some(agent) = known.map(|running| running.agent.clone()) {
            if let Some(turn) = &mut state.turn {
                (turn.is_sent, turn.sent) = (true, now());
            }
            drop(state);
            agent.say(&own.following, &own.images);
            return;
        }
        // 다른 AI나 모델을 골랐다. 새로 띄우고 앞의 대화를 글로 준다.
        let old = state.dismiss();
        let launched = state.launched;
        // 옵션을 모르는 도구는 띄우자마자 끝난다. 그 말이 돌아오기 전에 적어 둔다.
        let own = Arc::new(own);
        let thoughts = self.desk.shows_thoughts(&own.choice);
        if let Some(turn) = &mut state.turn {
            turn.sent_as = thoughts.then(|| own.clone());
        }
        drop(state);
        drop(old);
        let (started, number) = (self.launch(&own.choice, thoughts, launched), own.number);
        match started {
            Err(fault) => self.fail(number, fault),
            Ok(agent) => {
                let agent = Arc::new(agent);
                let mut state = self.state();
                // 띄우는 사이에 멈췄다.
                let is_same = state.launched == launched;
                let Some(turn) = state.turn.as_mut().filter(|turn| is_same && turn.number == number) else {
                    return;
                };
                (turn.is_sent, turn.sent) = (true, now());
                state.agent = Some(Running {
                    choice: own.choice.clone(),
                    agent: agent.clone(),
                });
                drop(state);
                agent.say(&own.fresh, &own.images);
            }
        }
    }

    fn launch(self: &Arc<Self>, choice: &Choice, thoughts: bool, launched: u64) -> Result<Agent, Fault> {
        let helper = self.desk.setup.helper.to_string_lossy().into_owned();
        // Codex의 집은 남긴다. 로그인을 키체인에 둔 사람은 그 집에서 따로 로그인한다.
        let home = match choice.kind {
            Kind::Codex => self.desk.setup.folder.clone(),
            _ => self.home.clone(),
        };
        let key = self.desk.admit(self, launched);
        let key = key.map_err(|error| Fault::Broken(error.to_string()))?;
        let launch = Launch {
            program: choice.program.clone(),
            path: choice.path.clone(),
            home,
            model: choice.model.clone(),
            effort: choice.effort.clone(),
            thoughts,
            instructions: INSTRUCTIONS.to_owned(),
            server: vec![helper.clone(), "mcp".into()],
            environment: vec![
                ("DOOCOM_SOCKET".into(), self.desk.socket.to_string_lossy().into_owned()),
                ("DOOCOM_KEY".into(), key),
            ],
            gate: vec![helper, "mcp".into(), "--gate".into()],
        };
        let room: Weak<RoomInside> = Arc::downgrade(self);
        Agent::start(choice.kind, &launch, move |event| {
            if let Some(room) = room.upgrade() {
                room.hear(event, launched);
            }
        })
    }

    /// AI가 한 말
    fn hear(self: &Arc<Self>, event: doocom_agents::Event, launched: u64) {
        use doocom_agents::Event as Said;
        let mut state = self.state();
        if state.launched != launched {
            return;
        }
        if state.stopping.is_some() {
            match event {
                Said::Ended => state.stopping = None,
                Said::Failed(_) => {
                    state.stopping = None;
                    state.agent = None;
                }
                _ => return,
            }
            let next = state.next.take();
            drop(state);
            next.into_iter().for_each(|own| self.send(own));
            return;
        }
        let Some(turn) = state.turn.as_mut().filter(|own| matches!(own.phase, Phase::Working)) else {
            // 쉬는 동안 프로세스가 끝났다. 다음 부탁 때 새로 띄운다.
            if matches!(event, Said::Failed(_)) {
                state.agent = None;
            }
            return;
        };
        turn.heard = Instant::now();
        let number = turn.number;
        let event = match event {
            Said::Message => {
                if !turn.said.is_empty() {
                    turn.said += "\n\n";
                }
                Event::Message { number }
            }
            Said::Text(text) => {
                turn.said += &text;
                turn.has_words = true;
                Event::Text { number, text }
            }
            Said::Ended => {
                // 답을 마쳤으면 도구를 쓰는 것은 없다. 잠금은 곧 풀린다.
                turn.phase = Phase::Done;
                let work = turn.work.clone();
                drop(state);
                let held = work.lock().unwrap_or_else(PoisonError::into_inner);
                let has_changes = held.errand.has_changes();
                let (start, reading) = (held.errand.start().clone(), held.errand.reading().clone());
                drop(held);
                let mut state = self.state();
                // 그사이 멈췄으면 이미 끝났다고 말했다.
                if state.turn.as_ref().is_none_or(|own| own.number != number) {
                    return;
                }
                state.news.clear();
                let own = state.turn.as_ref();
                let has_edited = own.is_some_and(|own| own.edited.is_some());
                let sees = own.is_some_and(|own| own.sees);
                if !has_changes {
                    // 고치려다 못 했거나 부르지도 않고 한 말("고쳤습니다")이 다음 AI에게 사실로 가지 않게 한다.
                    let could = has_edited || own.is_some_and(|own| own.mode != Mode::Ask);
                    let words = own.map(Turn::last_words).unwrap_or_default();
                    let words = match could {
                        true => format!("(문서는 바뀌지 않았다) {words}"),
                        false => words.to_owned(),
                    };
                    state.finish(words.trim());
                    state.remember(number, start.clone(), sees.then_some(start));
                    if has_edited {
                        state.since = vec!["앞의 부탁에서 문서는 바뀌지 않았다"];
                    }
                    state.read = Some((number, reading));
                }
                drop(state);
                return (self.tell)(Event::Finished {
                    number,
                    has_changes,
                    has_edited,
                });
            }
            Said::Failed(Fault::NoThoughts(_)) if turn.sent_as.is_some() => {
                let own = turn.sent_as.take();
                turn.is_sent = false;
                let agent = state.dismiss();
                drop(state);
                drop(agent);
                if let Some(own) = own {
                    self.desk.hush(&own.choice);
                    self.send(Prepared::clone(&own));
                }
                return;
            }
            Said::Failed(fault) => {
                drop(state);
                return self.fail(number, fault);
            }
            Said::Thinking => Event::Thinking { number },
            Said::Thought(text) => Event::Thought { number, text },
            // 무엇을 하는지는 도구를 부를 때 더 자세히 안다.
            Said::Tool(name) => {
                let had_words = std::mem::take(&mut turn.has_words);
                let is_edit = name == "edit";
                if is_edit {
                    turn.edited = Some(turn.said.len());
                }
                drop(state);
                if had_words {
                    (self.tell)(Event::Aside { number });
                }
                if is_edit {
                    (self.tell)(Event::Editing { number });
                }
                return;
            }
            Said::Alive | Said::Unknown(_) | Said::Ready { .. } => return,
        };
        drop(state);
        (self.tell)(event);
    }

    fn fail(&self, number: u64, fault: Fault) {
        let reason = match &fault {
            Fault::Missing => Reason::Missing,
            Fault::SignedOut(_) => Reason::SignedOut,
            Fault::Limit { .. } => Reason::Limit,
            Fault::Model(_) => Reason::Model,
            Fault::Lost(_) => Reason::Lost,
            Fault::Outside(_) => Reason::Outside,
            Fault::NoThoughts(_) | Fault::Broken(_) => Reason::Broken,
        };
        let until = match &fault {
            Fault::Limit { until, .. } => *until,
            _ => None,
        };
        self.give_up(number, reason, until, fault.said().to_owned());
    }

    fn give_up(&self, number: u64, reason: Reason, until: Option<u64>, said: String) {
        let mut state = self.state();
        if state.turn.as_ref().is_none_or(|own| own.number != number) {
            return;
        }
        let agent = state.dismiss();
        state.remember_start();
        state.finish("(끝까지 답하지 못했다)");
        state.since = vec!["앞의 부탁은 끝까지 가지 못했고 문서에는 아무것도 들어가지 않았다"];
        drop(state);
        drop(agent);
        (self.tell)(Event::Failed {
            number,
            reason,
            until,
            said,
        });
    }

    /// AI가 도구를 불렀다. 지금 일하는 부탁의 것만 듣는다.
    pub(crate) fn call(&self, launched: u64, called: u64, tool: &str, with: Value) -> Answer {
        let over = || Answer::error("이 부탁은 끝났거나 사람이 멈췄다. 더 하지 않는다");
        let find = || {
            let mut state = self.state();
            // 내보낸 프로세스가 끝나기 전에 부른 것은 지금 부탁의 것이 아니다.
            let is_stopping = state.stopping.is_some() || state.launched != launched;
            let turn = state.turn.as_mut().filter(|own| {
                !is_stopping && own.is_sent && own.sent <= called && matches!(own.phase, Phase::Working)
            })?;
            turn.heard = Instant::now();
            Some((turn.number, turn.work.clone()))
        };
        let Some((number, work)) = find() else { return over() };
        let mut held = work.lock().unwrap_or_else(PoisonError::into_inner);
        // 폴더의 파일은 식별자로 부른다. 사람에게는 그 이름을 보인다.
        let mut shown = with.clone();
        if let Some(path) = with["name"]
            .as_str()
            .and_then(|id| held.folders.iter().find_map(|own| own.path_of(id)))
        {
            shown["name"] = path.into();
        }
        if let Some((told, name)) = step(tool, &shown) {
            (self.tell)(Event::Step { number, told, name });
        }
        let answer = catch_unwind(AssertUnwindSafe(|| held.call(tool, with)));
        let reading = held.errand.reading().clone();
        drop(held);
        if let Some(turn) = self.state().turn.as_mut().filter(|own| own.number == number) {
            turn.read = Some(reading);
        }
        match find() {
            Some((now, _)) if now == number => {
                let answer = answer.unwrap_or_else(|_| Answer::error("내부 오류가 발생했다. 다른 방법으로 한다"));
                self.count_files(number, &answer.files);
                (self.tell)(Event::Thinking { number });
                answer
            }
            _ => over(),
        }
    }

    /// AI에게 갈 답에 실린 폴더의 파일들을 센다. 같은 파일은 한 번이다.
    fn count_files(&self, number: u64, files: &[Opened]) {
        let mut state = self.state();
        let Some(turn) = state.turn.as_mut().filter(|own| own.number == number) else {
            return;
        };
        let count = turn.files.len();
        for own in files {
            if !turn.files.contains(own) {
                turn.files.push(own.clone());
            }
        }
        if turn.files.len() > count {
            let files = turn.files.iter().map(|own| own.path.clone()).collect();
            drop(state);
            (self.tell)(Event::Read { number, files });
        }
    }

    /// 때마다 부른다. 오래 말이 없는 부탁과 오래 쉰 프로세스를 끝낸다.
    pub(crate) fn tick(self: &Arc<Self>) {
        let mut state = self.state();
        if state.stopping.is_some_and(|own| own.elapsed() > PATIENCE) {
            // 멈추라는 말을 듣지 않는다. 끝내고, 기다리던 부탁은 새로 띄워 보낸다.
            state.stopping = None;
            let (agent, next) = (state.dismiss(), state.next.take());
            drop(state);
            drop(agent);
            next.into_iter().for_each(|own| self.send(own));
            return;
        }
        let setup = &self.desk.setup;
        match &state.turn {
            Some(turn) if matches!(turn.phase, Phase::Working) && turn.heard.elapsed() > setup.silence => {
                let number = turn.number;
                drop(state);
                self.give_up(number, Reason::Silent, None, String::new());
            }
            None if state.used.is_some_and(|own| own.elapsed() > setup.rest) => {
                state.used = None;
                let agent = state.dismiss();
                drop(state);
                drop(agent);
            }
            _ => {}
        }
    }
}

/// 유닉스 마이크로초. 도구를 부른 때를 다른 프로세스(`doocom mcp`)가 적으므로 두 프로세스가 함께 아는 시계를 쓴다.
pub(crate) fn now() -> u64 {
    let own = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    u64::try_from(own.as_micros()).unwrap_or(u64::MAX)
}

/// 도구를 부른 것을 사람에게 보일 말로. 문서의 주소는 사람이 모르므로 적지 않는다.
fn step(tool: &str, with: &Value) -> Option<(String, String)> {
    let text = |name: &str| with[name].as_str().filter(|own| !own.is_empty());
    let pages: Vec<String> = with["pages"]
        .as_array()
        .into_iter()
        .flatten()
        .map(ToString::to_string)
        .collect();
    let pages = (!pages.is_empty()).then(|| {
        let run = |own: &[String]| match own {
            [only] => format!("{only}쪽"),
            [first, .., last] => format!("{first}~{last}쪽"),
            [] => String::new(),
        };
        run(&pages)
    });
    let both = |told: &str, name: &str| (told.to_owned(), name.to_owned());
    Some(match (tool, text("view")) {
        ("read", Some("picture")) => {
            let pages = pages.unwrap_or("쪽".into());
            (format!("{pages}의 모습을 보는 중"), format!("{pages}의 모습 보기"))
        }
        ("read", Some("attachment")) => {
            let own = text("name").unwrap_or("자료");
            (format!("'{own}' 읽는 중"), format!("'{own}' 읽기"))
        }
        ("read", Some("folder")) => match text("find") {
            Some(find) => (format!("폴더에서 '{find}' 찾는 중"), format!("폴더에서 '{find}' 찾기")),
            None => both("폴더의 목록을 보는 중", "폴더의 목록 보기"),
        },
        ("read", Some("looks" | "formats" | "styles")) => {
            both("글과 문단의 모양을 살피는 중", "글과 문단의 모양 살피기")
        }
        ("read", _) => match (text("find"), pages) {
            (Some(find), _) => (format!("'{find}' 찾는 중"), format!("'{find}' 찾기")),
            (None, Some(pages)) => (format!("{pages}을 읽는 중"), format!("{pages} 읽기")),
            _ => both("문서를 읽는 중", "문서 읽기"),
        },
        ("commands", _) => both("고치는 방법을 찾는 중", "고치는 방법 찾기"),
        ("edit", _) => both("고치는 중", "고치기"),
        _ => return None,
    })
}
