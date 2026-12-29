//! 앱에 하나 있는 자리. AI가 띄운 도구 서버의 말을 소켓으로 듣고, 오래 조용한 대화를 정리한다.

use crate::{
    room::{Choice, RoomInside},
    tools::Answer,
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, BufRead, BufReader, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

/// 소켓 주소의 길이에는 한계(104바이트)가 있다. 넘으면 열리지 않는다.
const LONGEST: usize = 100;

pub struct Setup {
    /// 앱의 자료 폴더 안에서 두컴 AI가 쓸 곳
    pub folder: PathBuf,
    /// `doocom` 실행 파일
    pub helper: PathBuf,
    /// 이만큼 아무 말이 없으면 그 부탁을 끝낸다.
    pub silence: Duration,
    /// 이만큼 부탁이 없으면 AI의 프로세스를 끝낸다.
    pub rest: Duration,
    /// 대화 하나가 쥐는 자료의 바이트. 넘으면 오래된 것부터 놓는다.
    pub shelf: u64,
}

impl Setup {
    pub fn new(folder: PathBuf, helper: PathBuf) -> Setup {
        Setup {
            folder,
            helper,
            silence: Duration::from_secs(90),
            rest: Duration::from_secs(15 * 60),
            shelf: 100 << 20,
        }
    }
}

pub struct Desk {
    pub(crate) setup: Setup,
    /// 이 앱만 쓰는 폴더. 끝나면 지운다.
    pub(crate) own: PathBuf,
    pub(crate) socket: PathBuf,
    /// 열쇠마다의 대화와, 그 열쇠를 준 프로세스가 몇 번째로 띄운 것인가
    rooms: Mutex<HashMap<String, (Weak<RoomInside>, u64)>>,
    /// 추론의 글을 보내 달라는 말을 모르는 실행 파일과 모델들. 앱이 꺼질 때까지 기억해, 부탁마다 한 번씩 헛되이 띄우지 않는다.
    quiet: Mutex<HashSet<(PathBuf, Option<String>)>>,
    /// 때마다 살필 대화들
    watched: Mutex<Vec<Weak<RoomInside>>>,
    is_closed: Arc<AtomicBool>,
}

impl Desk {
    pub fn open(setup: Setup) -> io::Result<Arc<Desk>> {
        let run = setup.folder.join("run");
        fs::create_dir_all(&run)?;
        fs::set_permissions(&setup.folder, fs::Permissions::from_mode(0o700))?;
        clean(&run);
        let own = run.join(std::process::id().to_string());
        let own = own.with_extension(random()?.get(..6).unwrap_or(""));
        fs::create_dir(&own)?;
        let mut socket = own.join("s");
        if socket.as_os_str().len() > LONGEST {
            let short = std::env::temp_dir().join(format!("doocom-{}", random()?));
            fs::create_dir(&short)?;
            fs::set_permissions(&short, fs::Permissions::from_mode(0o700))?;
            socket = short.join("s");
        }
        let listener = UnixListener::bind(&socket)?;
        fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;
        let desk = Arc::new(Desk {
            setup,
            own,
            socket,
            rooms: Mutex::default(),
            quiet: Mutex::default(),
            watched: Mutex::default(),
            is_closed: Arc::default(),
        });
        let (weak, is_closed) = (Arc::downgrade(&desk), desk.is_closed.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if is_closed.load(Ordering::Relaxed) {
                    return;
                }
                let (Ok(stream), weak) = (stream, weak.clone()) else {
                    continue;
                };
                std::thread::spawn(move || listen(&stream, &weak));
            }
        });
        let weak = Arc::downgrade(&desk);
        std::thread::spawn(move || {
            while let Some(desk) = weak.upgrade() {
                let watched = desk.watched.lock().unwrap_or_else(PoisonError::into_inner);
                let rooms: Vec<_> = watched.iter().filter_map(Weak::upgrade).collect();
                drop(watched);
                let every = (desk.setup.silence / 4).clamp(Duration::from_millis(20), Duration::from_secs(1));
                drop(desk);
                rooms.iter().for_each(|own| own.tick());
                drop(rooms);
                std::thread::sleep(every);
            }
        });
        Ok(desk)
    }

    fn rooms(&self) -> std::sync::MutexGuard<'_, HashMap<String, (Weak<RoomInside>, u64)>> {
        self.rooms.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 새로 띄울 프로세스의 열쇠. 앞서 띄운 것의 열쇠는 더 듣지 않는다.
    pub(crate) fn admit(&self, room: &Arc<RoomInside>, launched: u64) -> io::Result<String> {
        let key = random()?;
        let this = Arc::downgrade(room);
        let mut own = self.rooms();
        own.retain(|_, (room, _)| room.strong_count() > 0 && !room.ptr_eq(&this));
        own.insert(key.clone(), (this, launched));
        Ok(key)
    }

    pub(crate) fn shows_thoughts(&self, own: &Choice) -> bool {
        let quiet = self.quiet.lock().unwrap_or_else(PoisonError::into_inner);
        !quiet.contains(&(own.program.clone(), own.model.clone()))
    }

    pub(crate) fn hush(&self, own: &Choice) {
        let mut quiet = self.quiet.lock().unwrap_or_else(PoisonError::into_inner);
        quiet.insert((own.program.clone(), own.model.clone()));
    }

    pub(crate) fn watch(&self, room: &Arc<RoomInside>) {
        let mut own = self.watched.lock().unwrap_or_else(PoisonError::into_inner);
        own.retain(|own| own.strong_count() > 0);
        own.push(Arc::downgrade(room));
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        self.is_closed.store(true, Ordering::Relaxed);
        // 기다리고 있는 스레드를 깨운다.
        let _ = UnixStream::connect(&self.socket);
        let _ = fs::remove_file(&self.socket);
        if let Some(short) = self.socket.parent().filter(|own| **own != self.own) {
            let _ = fs::remove_dir(short);
        }
        let _ = fs::remove_dir_all(&self.own);
    }
}

/// 갑자기 꺼진 앱이 남긴 것을 지운다. 켜져 있는 앱의 것은 둔다.
fn clean(run: &Path) {
    for own in fs::read_dir(run).into_iter().flatten().flatten() {
        let pid = own.path().file_stem().and_then(|own| own.to_str()?.parse::<i32>().ok());
        let pid = pid.and_then(rustix::process::Pid::from_raw);
        let lives = pid.is_some_and(|own| rustix::process::test_kill_process(own) != Err(rustix::io::Errno::SRCH));
        if !lives {
            let _ = fs::remove_dir_all(own.path());
        }
    }
}

/// 도구 부르기 하나. 연결마다 한 줄을 받고 한 줄로 답한다.
fn listen(stream: &UnixStream, desk: &Weak<Desk>) {
    let mut line = String::new();
    if BufReader::new(stream).read_line(&mut line).is_err() {
        return;
    }
    let own: Value = serde_json::from_str(&line).unwrap_or_default();
    let key = own["key"].as_str().unwrap_or("");
    let room = desk.upgrade().and_then(|desk| {
        let (room, launched) = desk.rooms().get(key)?.clone();
        Some((room.upgrade()?, launched))
    });
    let answer = match (room, own["tool"].as_str()) {
        (Some((room, launched)), Some(tool)) => {
            let called = own["at"].as_u64().unwrap_or(0);
            room.call(launched, called, tool, own["with"].clone())
        }
        _ => Answer::error("이 문서와 이어져 있지 않다"),
    };
    let _ = writeln!(&mut { stream }, "{}", json!(answer));
}

/// 짐작할 수 없는 말
pub(crate) fn random() -> io::Result<String> {
    let mut own = [0; 16];
    getrandom::fill(&mut own).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(own.iter().map(|own| format!("{own:02x}")).collect())
}
