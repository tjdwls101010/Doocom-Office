//! 두컴 AI. 부탁의 흐름은 모두 `assist`에 있고 여기서는 넘기기만 한다.
//!
//! 자리(`DoocomDesk`)는 앱에 하나, 대화(`DoocomRoom`)는 문서 창마다 하나다. 대화의 함수는 어느 것도 AI의 답을 기다리지 않는다. 사건은 다른 스레드에서 온다.

use crate::{
    boundary::{give, guard, take},
    session::DoocomSession,
};
use doocom_assist::{Ask, Attachment, Choice, Desk, Kind, Mode, NotTaken, Room, Setup, Sight, Status};
use doocom_engine::{Address, NotNow, SpotId};
use doocom_fonts::Fonts;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    ffi::{OsString, c_char, c_void},
    path::{Path, PathBuf},
    sync::Arc,
};

pub struct DoocomDesk(Arc<Desk>);
pub struct DoocomRoom(Room);
/// 부탁에 붙인 자료 하나. 같은 것을 여러 부탁에 붙일 수 있다.
pub struct DoocomAttachment(Attachment);

/// 사건을 받는 함수: `doocom_assist::Event`의 JSON과, 부를 때 준 `user`. 다른 스레드에서 불리고, JSON은 부르는 동안만 살아 있다.
pub type DoocomTold = extern "C" fn(*const c_char, *mut c_void);

/// 결과를 넣으려 한 것이 어떻게 됐는가
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoocomTaken {
    Taken,
    /// 글자를 조합하거나 모양을 입혀 보는 중이다. 결과는 그대로 있다. 조금 뒤에 다시 부른다.
    Busy,
    /// 맞춘 뒤에 문서가 또 바뀌었다. `doocom_room_fit`부터 다시 한다.
    Stale,
    /// 넣을 결과가 없다.
    Nothing,
}

fn kind_of(name: &str) -> Option<Kind> {
    Kind::ALL.into_iter().find(|own| own.program() == name)
}

/// 이 Mac에 있는 AI의 도구들: `{"path", "agents": [{"kind", "program", "status", "plan", "login", "model", "effort"}]}`. `kind`는 실행 파일의 이름(`claude`, `codex`, `agy`)이고, 없으면 `program`이 null이다. `status`는 `signed_in`, `signed_out`, `unknown`이다. `model`과 `effort`는 따로 고르지 않았을 때 쓸 것이다. 로그인 셸과 도구에 묻느라 몇 초 걸리기도 하므로 주 스레드에서 부르지 않는다. `programs`는 사람이 직접 고른 실행 파일들 `{"claude": "경로"}`이거나 null이다.
///
/// # Safety
/// `programs`는 0으로 끝나는 문자열이거나 null이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_ai_find(programs: *const c_char) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let programs = unsafe { take(programs) };
    let found = guard(json!({ "agents": [] }), || {
        let chosen: Value = programs
            .ok()
            .flatten()
            .and_then(|own| serde_json::from_str(own).ok())
            .unwrap_or_default();
        let path = doocom_assist::shell_path()
            .or_else(|| std::env::var_os("PATH"))
            .unwrap_or_default();
        let look = |kind: Kind| {
            let own = chosen[kind.program()]
                .as_str()
                .map(PathBuf::from)
                .filter(|own| own.exists());
            let program = own.or_else(|| doocom_assist::find(kind, &path));
            let status = program
                .as_deref()
                .map(|own| doocom_assist::status(kind, own, Some(&path)));
            let (status, plan) = match status {
                Some(Status::SignedIn(plan)) => ("signed_in", plan),
                Some(Status::SignedOut) => ("signed_out", None),
                Some(Status::Unknown) | None => ("unknown", None),
            };
            let (model, effort) = kind.usual();
            json!({
                "kind": kind.program(), "program": program, "status": status, "plan": plan,
                "login": kind.login(), "model": model, "effort": effort,
            })
        };
        // 셋이 저마다 묻는 데 걸리는 시간을 더하지 않는다.
        let agents: Vec<Value> = std::thread::scope(|scope| {
            let own = Kind::ALL.map(|kind| scope.spawn(move || look(kind)));
            own.into_iter().filter_map(|own| own.join().ok()).collect()
        });
        json!({ "path": path.to_string_lossy(), "agents": agents })
    });
    give(found.to_string())
}

/// 두컴 AI의 자리를 연다. `folder`는 앱의 자료 폴더 안에서 쓸 곳, `helper`는 `doocom` 실행 파일이다. 실패하면 null이고 `error`에 이유를 넣는다. `doocom_desk_free`로 돌려준다.
///
/// # Safety
/// `folder`와 `helper`는 0으로 끝나는 문자열, `error`는 null이거나 쓸 수 있는 자리여야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_desk_open(
    folder: *const c_char,
    helper: *const c_char,
    error: *mut *mut c_char,
) -> *mut DoocomDesk {
    // SAFETY: 부르는 쪽의 약속이다.
    let (folder, helper) = unsafe { (take(folder), take(helper)) };
    let opened = guard(Err("내부 오류가 났다".to_owned()), || {
        let (folder, helper) = (folder?.unwrap_or_default(), helper?.unwrap_or_default());
        let desk = Desk::open(Setup::new(folder.into(), helper.into()));
        desk.map_err(|error| error.to_string())
    });
    match opened {
        Ok(own) => Box::into_raw(Box::new(DoocomDesk(own))),
        Err(reason) => {
            // SAFETY: null이 아니면 쓸 수 있는 자리라는 것이 부르는 쪽의 약속이다.
            unsafe {
                if !error.is_null() {
                    *error = give(reason);
                }
            }
            std::ptr::null_mut()
        }
    }
}

/// 이 자리의 대화들보다 먼저 돌려줘도 된다. 마지막 대화까지 닫히면 소켓과 폴더를 지운다.
///
/// # Safety
/// `desk`는 `doocom_desk_open`이 준 것이거나 null이어야 하고, 이 뒤로 쓰면 안 된다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_desk_free(desk: *mut DoocomDesk) {
    if !desk.is_null() {
        // SAFETY: `doocom_desk_open`이 `Box::into_raw`로 내보낸 포인터다.
        drop(unsafe { Box::from_raw(desk) });
    }
}

/// 다른 스레드로 건너가는 `user`. 무엇을 가리키는지는 부른 쪽이 안다.
struct User(*mut c_void);
// SAFETY: 값을 옮기기만 하고 들여다보지 않는다. 어느 스레드에서 불려도 된다는 것이 `doocom_room_new`를 부르는 쪽의 약속이다.
unsafe impl Send for User {}
// SAFETY: 위와 같다.
unsafe impl Sync for User {}

/// 문서 창 하나의 대화. 실패하면 null이다. `doocom_room_free`로 돌려준다.
///
/// # Safety
/// `user`는 대화를 돌려준 뒤에도 늦은 사건이 하나 올 수 있으므로, `tell`이 언제 어느 스레드에서 불려도 되는 것이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_room_new(desk: &DoocomDesk, tell: DoocomTold, user: *mut c_void) -> *mut DoocomRoom {
    let user = User(user);
    guard(std::ptr::null_mut(), || {
        let room = Room::new(&desk.0, move |event| {
            let user = &user;
            if let Ok(own) = std::ffi::CString::new(json!(event).to_string().replace('\0', "")) {
                tell(own.as_ptr(), user.0);
            }
        });
        room.map_or(std::ptr::null_mut(), |own| Box::into_raw(Box::new(DoocomRoom(own))))
    })
}

/// 대화를 닫는다. 하던 부탁은 버린다. `waits`면 AI의 프로세스가 끝날 때까지 기다린다(몇 초를 넘지 않는다). 앱이 꺼질 때 쓴다.
///
/// # Safety
/// `room`은 `doocom_room_new`가 준 것이거나 null이어야 하고, 이 뒤로 쓰면 안 된다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_room_free(room: *mut DoocomRoom, waits: bool) {
    if room.is_null() {
        return;
    }
    // SAFETY: `doocom_room_new`가 `Box::into_raw`로 내보낸 포인터다.
    let own = unsafe { Box::from_raw(room) };
    guard((), || {
        if waits {
            own.0.close();
        }
    });
}

/// 자료로 붙일 파일을 읽는다. 긴 문서는 오래 걸릴 수 있어 주 스레드에서 부르지 않는다. `text`가 있으면 파일 대신 그 글을 `path`의 이름으로 붙인다(PDF에서 뽑은 글). 실패하면 null이고 `error`에 이유를 넣는다. `doocom_attachment_free`로 돌려준다.
///
/// # Safety
/// `path`는 0으로 끝나는 문자열, `text`는 0으로 끝나는 문자열이거나 null, `error`는 null이거나 쓸 수 있는 자리여야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_attachment_open(
    path: *const c_char,
    text: *const c_char,
    error: *mut *mut c_char,
) -> *mut DoocomAttachment {
    // SAFETY: 부르는 쪽의 약속이다.
    let (path, text) = unsafe { (take(path), take(text)) };
    let opened = guard(Err("파일을 읽다 내부 오류가 났다".to_owned()), || {
        let path = Path::new(path?.ok_or("붙일 파일을 말하지 않았다")?);
        if let Some(text) = text? {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            return Ok(Attachment::text(name.into_owned(), text));
        }
        let fonts = Fonts::installed().map_err(|error| error.to_string())?;
        Attachment::open(path, &fonts).map_err(|error| error.to_string())
    });
    match opened {
        Ok(own) => Box::into_raw(Box::new(DoocomAttachment(own))),
        Err(reason) => {
            // SAFETY: null이 아니면 쓸 수 있는 자리라는 것이 부르는 쪽의 약속이다.
            unsafe {
                if !error.is_null() {
                    *error = give(reason);
                }
            }
            std::ptr::null_mut()
        }
    }
}

/// 부탁하는 중이어도 돌려줘도 된다.
///
/// # Safety
/// `attachment`는 `doocom_attachment_open`이 준 것이거나 null이어야 하고, 이 뒤로 쓰면 안 된다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_attachment_free(attachment: *mut DoocomAttachment) {
    if !attachment.is_null() {
        // SAFETY: `doocom_attachment_open`이 `Box::into_raw`로 내보낸 포인터다.
        drop(unsafe { Box::from_raw(attachment) });
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Asked {
    /// `doocom_ai_find`의 `kind`, `program`, 그리고 맨 위의 `path`
    kind: String,
    program: PathBuf,
    path: String,
    model: Option<String>,
    effort: Option<String>,
    /// `ask`, `review`, `auto`
    mode: String,
    text: String,
    name: String,
    /// 문서를 보는가
    sees: bool,
    /// 고칠 수 있는 문단들. 없으면 문서 전체다.
    inside: Option<Vec<Address>>,
    visible: Vec<usize>,
}

/// 부탁을 보내고 바로 돌아온다. `ask`는 `{"kind", "program", "path", "model", "effort", "mode", "text", "name", "sees", "inside", "visible"}`이고, 답은 `{"number"}`나 `{"error"}`다.
///
/// # Safety
/// `ask`는 0으로 끝나는 문자열, `attachments`는 살아 있는 자료 `count`개의 자리여야 한다. 0개면 null이어도 된다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_room_ask(
    room: &DoocomRoom,
    session: &DoocomSession,
    ask: *const c_char,
    attachments: *const *const DoocomAttachment,
    count: usize,
) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let ask = unsafe { take(ask) };
    let attachments = match count {
        0 => vec![],
        // SAFETY: 살아 있는 자료 `count`개의 자리라는 것이 부르는 쪽의 약속이다.
        _ => unsafe {
            std::slice::from_raw_parts(attachments, count)
                .iter()
                .map(|own| (**own).0.clone())
                .collect()
        },
    };
    let sent = guard(Err("내부 오류가 났다".to_owned()), || {
        let own: Asked = serde_json::from_str(ask?.unwrap_or_default()).map_err(|error| error.to_string())?;
        let ask = Ask {
            choice: Choice {
                kind: kind_of(&own.kind).ok_or("모르는 AI다")?,
                program: own.program,
                path: Some(OsString::from(own.path)),
                model: own.model,
                effort: own.effort,
            },
            mode: match &own.mode[..] {
                "ask" => Mode::Ask,
                "auto" => Mode::Auto,
                _ => Mode::Review,
            },
            text: own.text,
            name: own.name,
            sight: match (own.sees, own.inside) {
                (false, _) => Sight::Nothing,
                (true, Some(own)) => Sight::Chosen(own),
                (true, None) => Sight::Document,
            },
            visible: own.visible,
            attachments,
        };
        room.0.ask(ask, &session.session).map_err(|error| error.to_string())
    });
    give(
        sent.map_or_else(|error| json!({ "error": error }), |number| json!({ "number": number }))
            .to_string(),
    )
}

/// 하던 부탁을 멈춘다. 문서에는 아무것도 들어가지 않는다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_room_stop(room: &DoocomRoom) {
    guard((), || room.0.stop());
}

/// 지금 문서에 넣을 결과를 다른 스레드에서 만들게 한다. 되면 `fitted`, 부딪히면 `clashed`가 온다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_room_fit(room: &DoocomRoom, session: &DoocomSession) {
    guard((), || room.0.fit(session.session.twin()));
}

/// 만들어 둔 결과를 문서에 넣는다. 되돌리기 한 번이고, 커서와 고른 것은 그대로다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_room_take(room: &DoocomRoom, session: &mut DoocomSession) -> DoocomTaken {
    guard(DoocomTaken::Nothing, || match room.0.take(&mut session.session) {
        Ok(()) => DoocomTaken::Taken,
        Err(NotTaken::NotNow(NotNow::Busy)) => DoocomTaken::Busy,
        Err(NotTaken::NotNow(NotNow::Stale)) => DoocomTaken::Stale,
        Err(NotTaken::Nothing) => DoocomTaken::Nothing,
    })
}

/// 나눈 말을 잊고 새 대화를 시작한다. `history`는 이어 갈 대화 `[["부탁", "답"], …]`이거나 null이다.
///
/// # Safety
/// `history`는 0으로 끝나는 문자열이거나 null이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_room_start_over(room: &DoocomRoom, history: *const c_char) {
    // SAFETY: 부르는 쪽의 약속이다.
    let history = unsafe { take(history) };
    guard((), || {
        let own = history.ok().flatten().and_then(|own| serde_json::from_str(own).ok());
        room.0.recall(own.unwrap_or_default());
    });
}

/// AI가 고친 곳들을 확인했거나 되돌린다. `ids`는 `review` 물음이 준 것들의 배열이고, null이면 모두다. 확인은 문서를 바꾸지 않고, 되돌리기는 되돌리기 한 번이다. 답은 `{"done", "left"}`나 `{"error"}`다. `left`는 사람이 그 뒤에 고쳐 그대로 둔 수다.
///
/// # Safety
/// `ids`는 0으로 끝나는 문자열이거나 null이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_settle_review(
    session: &mut DoocomSession,
    reverts: bool,
    ids: *const c_char,
) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let ids = unsafe { take(ids) };
    let session = &mut session.session;
    let settled = guard(Err("내부 오류가 났다".to_owned()), || {
        let ids: Option<Vec<SpotId>> = ids?
            .map(serde_json::from_str)
            .transpose()
            .map_err(|error| error.to_string())?;
        let done = match (reverts, ids) {
            (true, Some(ids)) => session.revert(&ids),
            (true, None) => session.revert_all(),
            (false, ids) => {
                match ids {
                    Some(ids) => session.accept(&ids),
                    None => session.accept_all(),
                }
                return Ok(json!({ "done": 0, "left": 0 }));
            }
        };
        done.map(|own| json!(own)).map_err(|error| error.to_string())
    });
    give(settled.unwrap_or_else(|error| json!({ "error": error })).to_string())
}

/// 앞의 답이 말한 곳이 지금 어디인가. `place`는 그 답을 할 때의 주소이고, 답은 지금의 주소와 쪽 `{"at", "page"}`이거나, 없어졌으면 null이다. `room`이 기억하는 것은 마지막 답의 문서다.
///
/// # Safety
/// `place`는 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_room_place(
    room: &DoocomRoom,
    session: &mut DoocomSession,
    number: u64,
    place: *const c_char,
) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let place = unsafe { take(place) };
    let found = guard(None, || {
        let place: Address = place.ok().flatten()?.parse().ok()?;
        let (at, page) = room.0.place(number, &place, &mut session.session)?;
        Some(json!({ "at": at, "page": page }))
    });
    give(json!(found).to_string())
}
