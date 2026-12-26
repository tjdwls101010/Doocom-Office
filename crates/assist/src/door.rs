//! 터미널의 `doocom … --open`이 앱에 열린 문서에 닿는 문. 사람이 설정에서 켰을 때만 있다.
//!
//! 읽는 일은 지금 문서를 파일의 바이트로 넘겨 부른 쪽이 스스로 하게 한다. 그래서 파일을 줄 때와 똑같은 것을 볼 수 있다. 고치는 일은 `Session::errand`를 지나 열린 문서에 넣고, 저장하지 않는다.
//!
//! 어느 창인지, 읽어도 되는 문서인지는 앱이 안다. 여기서는 부르는 말을 넘기고(`Knock`), 앱이 고른 문서로 일해 답한다.

use crate::desk::random;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use doocom_engine::{CommandInfo, Errand, Operation, ScriptError, Session, commands, revision};
use doocom_model::protection::Protection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    fs,
    io::{self, BufRead, BufReader, Write},
    os::unix::{
        fs::{OpenOptionsExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::Duration,
};

/// 문의 자리와 열쇠를 적어 두는 파일. 이 사용자만 읽는다.
const CARD: &str = "terminal.json";
/// 내준 문서를 이만큼 기억한다. 그 문서를 보고 만든 스크립트가 오면, 그사이 사람이 고친 것에 맞춰 넣는다.
const KEPT: usize = 8;
/// 부르는 말 한 줄의 길이. 그림을 넣는 스크립트까지 들어온다.
const LONGEST: u64 = 64 << 20;
/// 한 번에 듣는 수
const MOST: usize = 16;
/// 부르는 말을 다 하고, 답을 다 받기까지
const PATIENCE: Duration = Duration::from_secs(30);

#[derive(Serialize, Deserialize)]
struct Card {
    pid: u32,
    socket: PathBuf,
    key: String,
}

/// 터미널이 부른 것 하나
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Knock {
    pub id: u64,
    pub wants: Wants,
    /// 문서의 이름이나 경로. 없으면 하나뿐인 창이다.
    pub name: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wants {
    List,
    Read,
    Edit,
    /// 부른 것이 아니라, 받은 고침이 넣을 채비를 마쳤다. 사람이 쉬는 때에 `put`을 부른다.
    Put,
    /// 부른 것이 아니라, 넣기를 기다리던 것이 끝났다. 더 기다리지 않는다.
    Over,
}

/// 부른 쪽이 거절의 까닭에 맞는 종료 코드를 고를 수 있게 나눈다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    /// 부른 말이 틀렸다: 없는 이름, 여럿 가운데 고르지 않음, 틀린 명령
    Wrong,
    /// 할 수 없는 때나 문서다: 허락하지 않은 암호 문서, 배포용, 부탁이 도는 중
    Refused,
    Failed,
}

#[derive(Deserialize)]
struct Call {
    key: String,
    wants: Wants,
    name: Option<String>,
    rev: Option<String>,
    #[serde(default)]
    ops: Vec<Value>,
}

/// 답을 기다리는 것
struct Waiting {
    stream: UnixStream,
    rev: Option<String>,
    ops: Vec<Value>,
    errand: Option<Errand>,
    outcome: Value,
}

/// 내준 문서: 창, 그때의 `rev`, 그때의 문서
type Given = (String, String, Session);

struct Inside {
    tell: Box<dyn Fn(Knock) + Send + Sync>,
    waiting: Mutex<HashMap<u64, Waiting>>,
    given: Mutex<VecDeque<Given>>,
    next: AtomicU64,
    /// 지금 듣고 있는 수
    hearing: AtomicUsize,
    is_closed: AtomicBool,
    key: String,
}

pub struct Door {
    inside: Arc<Inside>,
    card: PathBuf,
    socket: PathBuf,
}

/// 문서에 넣으려 한 것이 어떻게 됐는가
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Put {
    /// 넣었거나, 넣지 못한 까닭을 부른 쪽에 말했다.
    Done,
    /// 글자를 조합하거나 모양을 입혀 보는 중이다. 조금 뒤에 다시 부른다.
    Busy,
}

impl Door {
    pub fn open(folder: &Path, tell: impl Fn(Knock) + Send + Sync + 'static) -> io::Result<Door> {
        fs::create_dir_all(folder)?;
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
        let place = std::env::temp_dir().join(format!("doocom-{}", random()?));
        fs::create_dir(&place)?;
        fs::set_permissions(&place, fs::Permissions::from_mode(0o700))?;
        let socket = place.join("s");
        let listener = UnixListener::bind(&socket)?;
        fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;
        let inside = Arc::new(Inside {
            tell: Box::new(tell),
            waiting: Mutex::default(),
            given: Mutex::default(),
            next: AtomicU64::new(1),
            hearing: AtomicUsize::new(0),
            is_closed: AtomicBool::new(false),
            key: random()?,
        });
        let card = folder.join(CARD);
        let told = Card {
            pid: std::process::id(),
            socket: socket.clone(),
            key: inside.key.clone(),
        };
        // 새로 만들어 한 번에 바꿔 놓는다. 있던 파일의 권한을 물려받지 않고, 쓰다 만 것을 읽히지 않는다.
        let fresh = folder.join(format!("{CARD}.{}", random()?));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&fresh)?;
        file.write_all(json!(told).to_string().as_bytes())?;
        fs::rename(&fresh, &card)?;
        let weak = Arc::downgrade(&inside);
        std::thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let Some(inside) = weak.upgrade().filter(|own| !own.is_closed.load(Ordering::Relaxed)) else {
                    return;
                };
                // 답을 기다리는 것까지 이만큼만 받는다. 넘치면 끊어 부른 쪽이 안다.
                if inside.hearing.fetch_add(1, Ordering::Relaxed) >= MOST || inside.waiting().len() >= MOST {
                    inside.hearing.fetch_sub(1, Ordering::Relaxed);
                    continue;
                }
                std::thread::spawn(move || {
                    inside.hear(stream);
                    inside.hearing.fetch_sub(1, Ordering::Relaxed);
                });
            }
        });
        Ok(Door { inside, card, socket })
    }

    /// 열린 문서의 목록으로 답한다.
    pub fn list(&self, id: u64, documents: &Value) {
        self.inside.answer(id, &json!({ "open": documents }));
    }

    pub fn refuse(&self, id: u64, why: Refusal, told: &str) {
        self.inside.refuse(id, why, told);
    }

    /// 지금 문서를 내준다. `window`는 창마다 다른 말이고, 같은 창의 것인지 나중에 알아보는 데 쓴다. 암호는 풀어서 준다. 읽어도 된다고 사람이 허락한 뒤에만 부른다.
    pub fn give(&self, id: u64, window: &str, name: &str, session: &Session) {
        let (inside, window, mut own) = (self.inside.clone(), window.to_owned(), session.duplicate());
        let name = name.to_owned();
        std::thread::spawn(move || {
            let start = own.duplicate();
            // 배포용 문서는 암호가 아니라 고칠 수 없게 한 것이다. 그대로 준다.
            let opened = match own.document().protection.password() {
                Some(_) => own.set_password(None).map_err(|error| error.to_string()),
                None => Ok(()),
            };
            let made = opened.and_then(|()| own.to_bytes().map_err(|error| error.to_string()));
            match made {
                Ok((bytes, _)) => {
                    let rev = revision(&bytes);
                    let mut given = inside.given.lock().unwrap_or_else(PoisonError::into_inner);
                    given.push_back((window, rev.clone(), start));
                    if given.len() > KEPT {
                        given.pop_front();
                    }
                    drop(given);
                    inside.answer(
                        id,
                        &json!({ "rev": rev, "name": name, "document": STANDARD.encode(bytes) }),
                    );
                }
                Err(reason) => inside.refuse(id, Refusal::Failed, &reason),
            }
        });
    }

    /// 부른 쪽이 보고 있던 문서에서 명령들을 해 본다. 되면 `Wants::Put`이 온다. 틀렸으면 여기서 답한다.
    pub fn edit(&self, id: u64, window: &str) {
        let inside = self.inside.clone();
        let asked = inside.with(id, |own| (own.rev.clone(), std::mem::take(&mut own.ops)));
        let Some((rev, ops)) = asked else { return };
        let given = inside.given.lock().unwrap_or_else(PoisonError::into_inner);
        let seen = given
            .iter()
            .rev()
            .find(|(own, known, _)| own == window && Some(known) == rev.as_ref());
        let start = seen.map(|(_, _, own)| own.duplicate());
        drop(given);
        if start
            .as_ref()
            .is_some_and(|own| matches!(own.document().protection, Protection::Distribution { .. }))
        {
            return inside.refuse(id, Refusal::Refused, "배포용 문서라 읽기만 할 수 있다");
        }
        let Some(start) = start else {
            let told = "이 rev의 문서를 내준 적이 없거나 오래됐다. `doocom inspect --open`으로 지금 문서와 새 rev를 받아 주소를 확인한다";
            return inside.refuse(id, Refusal::Refused, told);
        };
        std::thread::spawn(move || {
            let ops = ops
                .into_iter()
                .map(serde_json::from_value::<Operation>)
                .collect::<Result<Vec<_>, _>>();
            let ops = match ops {
                Ok(ops) => ops,
                Err(error) => return inside.refuse(id, Refusal::Wrong, &error.to_string()),
            };
            // 앱에게 디스크의 파일을 열게 하면, 부른 프로그램이 못 읽는 파일도 앱의 권한으로 읽힌다. `doocom`은 스스로 읽어 보낸다.
            if ops.iter().any(names_file) {
                return inside.refuse(
                    id,
                    Refusal::Wrong,
                    "파일의 경로는 받지 않는다. 그림의 내용을 data로 보낸다",
                );
            }
            let mut errand = match start.errand(None) {
                Ok(own) => own,
                Err(reason) => return inside.refuse(id, Refusal::Failed, &reason),
            };
            match errand.run(ops) {
                Ok(outcome) => {
                    inside.with(id, |own| {
                        (own.errand, own.outcome) = (Some(errand), json!(outcome));
                    });
                    (inside.tell)(Knock {
                        id,
                        wants: Wants::Put,
                        name: None,
                    });
                }
                Err(error) => {
                    let why = if is_wrong(&error) {
                        Refusal::Wrong
                    } else {
                        Refusal::Failed
                    };
                    inside.refuse(id, why, &error.to_string());
                }
            }
        });
    }

    /// 해 본 것을 열린 문서에 넣는다. 되돌리기 한 번이고, 확인할 곳으로 표시된다. 저장하지 않는다.
    ///
    /// 성진: 그사이 사람이 고쳤으면 명령을 주 스레드에서 다시 실행한다. 긴 문서 전체의 글꼴을 바꾸는 명령이면 몇 초 멈출 수 있다. 그런 일이 잦으면 `Room::fit`처럼 다른 스레드에서 맞춘다.
    pub fn put(&self, id: u64, session: &mut Session) -> Put {
        if session.composing().is_some() || session.is_trying() {
            return Put::Busy;
        }
        let inside = &self.inside;
        let taken = inside.with(id, |own| (own.errand.take(), own.outcome.take(), is_gone(&own.stream)));
        let Some((Some(mut errand), mut outcome, has_left)) = taken else {
            return Put::Done;
        };
        if has_left {
            // 부른 쪽이 그만뒀다. 답을 받을 이가 없는 고침은 넣지 않는다.
            inside.take(id);
            return Put::Done;
        }
        let fitted = match errand.fit(session.twin()) {
            Ok(own) => own,
            Err(clash) => {
                let told = format!(
                    "그사이 사람이 고친 것과 부딪혀 넣지 않았다: {clash}. `doocom inspect --open`으로 지금 문서를 다시 읽는다"
                );
                inside.refuse(id, Refusal::Refused, &told);
                return Put::Done;
            }
        };
        // 맞추는 동안 그만뒀을 수도 있다.
        if inside.with(id, |own| is_gone(&own.stream)).unwrap_or(true) {
            inside.take(id);
            return Put::Done;
        }
        let pages = fitted.pages();
        if let Err(reason) = session.take(fitted, "터미널의 편집") {
            inside.refuse(id, Refusal::Failed, &reason.to_string());
            return Put::Done;
        }
        if let Some(own) = outcome.as_object_mut() {
            own.shift_remove("caret");
            // 해 본 문서의 주소다. 그사이 사람이 앞에 줄을 끼웠으면 열린 문서의 것과 다르다.
            let tried = errand.session().document().clone();
            let changed = own["changed"].as_array().into_iter().flatten();
            let changed = changed.filter_map(|own| session.place_since(&tried, &own.as_str()?.parse().ok()?));
            let changed: Vec<_> = changed.collect();
            own.insert("changed".into(), json!(changed));
            own.extend([
                ("pages_before".to_owned(), json!(pages.0)),
                ("pages_after".to_owned(), json!(pages.1)),
            ]);
        }
        inside.answer(id, &json!({ "outcome": outcome }));
        Put::Done
    }
}

fn is_wrong(error: &doocom_engine::ErrandError) -> bool {
    use doocom_engine::{CommandError, ErrandError};
    matches!(
        error,
        ErrandError::Script(ScriptError::Command {
            source: CommandError::BadParams(_) | CommandError::Unknown { .. },
            ..
        })
    )
}

fn names_file(own: &Operation) -> bool {
    let info = commands().iter().find(|known| known.id == own.command);
    let files = info.map(CommandInfo::files).unwrap_or_default();
    files.iter().any(|name| own.with.get(name).is_some())
}

/// 부른 쪽이 연결을 닫았는가
fn is_gone(stream: &UnixStream) -> bool {
    let mut byte = [0];
    if stream.set_nonblocking(true).is_err() {
        return true;
    }
    let read = io::Read::read(&mut { stream }, &mut byte);
    let _ = stream.set_nonblocking(false);
    matches!(read, Ok(0))
}

impl Inside {
    fn waiting(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Waiting>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with<T>(&self, id: u64, act: impl FnOnce(&mut Waiting) -> T) -> Option<T> {
        self.waiting().get_mut(&id).map(act)
    }

    /// 기다리던 것을 뺀다. 앱도 더 기다리지 않게 알린다.
    fn take(&self, id: u64) -> Option<Waiting> {
        let own = self.waiting().remove(&id)?;
        (self.tell)(Knock {
            id,
            wants: Wants::Over,
            name: None,
        });
        Some(own)
    }

    /// 답은 다른 스레드에서 보낸다. 부른 쪽이 읽다 말면 보내는 일이 막히는데, 그동안 앱이 멈추면 안 된다.
    fn answer(&self, id: u64, own: &Value) {
        let Some(waiting) = self.take(id) else { return };
        let told = format!("{own}\n");
        std::thread::spawn(move || {
            let _ = waiting.stream.set_write_timeout(Some(PATIENCE));
            let _ = (&mut { &waiting.stream }).write_all(told.as_bytes());
        });
    }

    fn refuse(&self, id: u64, why: Refusal, told: &str) {
        self.answer(id, &json!({ "refused": why, "message": told }));
    }

    fn hear(&self, stream: UnixStream) {
        let _ = stream.set_read_timeout(Some(PATIENCE));
        let mut line = String::new();
        let read = BufReader::new(io::Read::take(&stream, LONGEST)).read_line(&mut line);
        let _ = stream.set_read_timeout(None);
        if read.is_err() || !line.ends_with('\n') {
            return;
        }
        let call = serde_json::from_str::<Call>(&line)
            .ok()
            .filter(|own| own.key == self.key);
        let Some(call) = call.filter(|own| !matches!(own.wants, Wants::Put | Wants::Over)) else {
            let _ = writeln!(
                &mut { &stream },
                "{}",
                json!({ "refused": Refusal::Refused, "message": "열쇠가 맞지 않다" })
            );
            return;
        };
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.waiting().insert(
            id,
            Waiting {
                stream,
                rev: call.rev,
                ops: call.ops,
                errand: None,
                outcome: Value::Null,
            },
        );
        (self.tell)(Knock {
            id,
            wants: call.wants,
            name: call.name,
        });
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.inside.is_closed.store(true, Ordering::Relaxed);
        // 앱이 둘이면 나중에 연 것의 자리가 적혀 있을 수 있다. 제 것만 지운다.
        let card = fs::read(&self.card)
            .ok()
            .and_then(|own| serde_json::from_slice::<Card>(&own).ok());
        if card.is_some_and(|own| own.key == self.inside.key) {
            let _ = fs::remove_file(&self.card);
        }
        // 기다리던 것들은 연결이 끊긴 것으로 안다.
        self.inside.waiting().clear();
        let _ = UnixStream::connect(&self.socket);
        let _ = fs::remove_file(&self.socket);
        let _ = self.socket.parent().map(fs::remove_dir);
    }
}

/// 터미널에서 문을 두드린다.
pub struct Visitor {
    card: Card,
}

/// 문이 없는 까닭
#[derive(Debug, thiserror::Error)]
pub enum NoDoor {
    #[error(
        "두컴오피스가 꺼져 있거나, 터미널에서 열린 문서를 쓰는 것이 꺼져 있다. 두컴오피스의 설정 > 두컴 AI에서 ‘터미널에서 열린 문서 사용’을 사람이 켜야 한다"
    )]
    Closed,
    #[error("두컴오피스와 끊겼다: {0}")]
    Lost(io::Error),
}

/// 받은 문서
pub struct Copy {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// 거절의 까닭과 말
pub type Refused = (Refusal, String);

impl Visitor {
    /// `folder`는 앱의 자료 폴더 안에서 두컴 AI가 쓰는 곳이다.
    pub fn find(folder: &Path) -> Result<Visitor, NoDoor> {
        let text = fs::read(folder.join(CARD)).map_err(|_| NoDoor::Closed)?;
        let card: Card = serde_json::from_slice(&text).map_err(|_| NoDoor::Closed)?;
        // 앱이 갑자기 꺼졌으면 파일만 남아 있다.
        UnixStream::connect(&card.socket).map_err(|_| NoDoor::Closed)?;
        Ok(Visitor { card })
    }

    pub fn list(&self) -> Result<Result<Value, Refused>, NoDoor> {
        Ok(self
            .call(&json!({ "wants": Wants::List }))?
            .map(|own| own["open"].clone()))
    }

    pub fn read(&self, name: Option<&str>) -> Result<Result<Copy, Refused>, NoDoor> {
        let own = self.call(&json!({ "wants": Wants::Read, "name": name }))?;
        Ok(own.and_then(|own| {
            let bytes = STANDARD.decode(own["document"].as_str().unwrap_or("")).ok();
            let name = own["name"].as_str().map(str::to_owned);
            let copy = bytes.zip(name).map(|(bytes, name)| Copy { name, bytes });
            copy.ok_or_else(|| {
                (
                    Refusal::Failed,
                    "두컴오피스의 답을 읽지 못했다. 앱과 명령의 판이 다를 수 있다".into(),
                )
            })
        }))
    }

    /// 넣을 때까지 기다린다. 사람이 글을 치고 있으면 손을 뗄 때까지다.
    pub fn edit(&self, name: Option<&str>, rev: &str, ops: &Value) -> Result<Result<Value, Refused>, NoDoor> {
        let own = self.call(&json!({ "wants": Wants::Edit, "name": name, "rev": rev, "ops": ops }))?;
        Ok(own.map(|own| own["outcome"].clone()))
    }

    fn call(&self, own: &Value) -> Result<Result<Value, Refused>, NoDoor> {
        let mut own = own.clone();
        own["key"] = json!(self.card.key);
        let mut stream = UnixStream::connect(&self.card.socket).map_err(|_| NoDoor::Closed)?;
        writeln!(stream, "{own}").map_err(NoDoor::Lost)?;
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).map_err(NoDoor::Lost)?;
        let answer: Value = serde_json::from_str(&line).map_err(|error| NoDoor::Lost(error.into()))?;
        let Ok(why) = serde_json::from_value::<Refusal>(answer["refused"].clone()) else {
            return Ok(Ok(answer));
        };
        Ok(Err((why, answer["message"].as_str().unwrap_or("").to_owned())))
    }
}
