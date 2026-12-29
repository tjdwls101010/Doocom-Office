//! 두컴 AI. 부탁의 흐름은 모두 `assist`에 있고 여기서는 넘기기만 한다.
//!
//! 자리(`DoocomDesk`)는 앱에 하나, 대화(`DoocomRoom`)는 문서 창마다 하나다. 대화의 함수는 어느 것도 AI의 답을 기다리지 않는다. 사건은 다른 스레드에서 온다.

use crate::{
    boundary::{give, guard, take},
    session::DoocomSession,
};
use doocom_assist::{
    Ask, Attachment, Choice, Desk, Door, Folder, Kind, Mode, NotTaken, Put, Readers, Refusal, Room, Setup, Sight,
    Status,
};
use doocom_engine::{Address, NotNow, Outdated, SpotId};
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
/// 터미널의 `doocom … --open`이 두드리는 문. 사람이 설정에서 켰을 때만 연다.
pub struct DoocomDoor(Door);
/// 부탁에 붙인 자료 하나. 같은 것을 여러 부탁에 붙일 수 있다.
pub struct DoocomAttachment(Attachment);

/// 부탁에 붙인 폴더 하나
pub struct DoocomFolder(Folder);

/// PDF의 바이트에서 글을 뽑는 함수. `malloc`한 UTF-8 문자열이나 null을 돌려준다. 다른 스레드에서 불린다.
pub type DoocomPdfText = extern "C" fn(bytes: *const u8, count: usize) -> *mut c_char;
/// 그림의 바이트를 PNG나 JPEG로 바꾸는 함수. `malloc`한 바이트와 그 수, 또는 null을 돌려준다. 다른 스레드에서 불린다.
pub type DoocomPicture = extern "C" fn(bytes: *const u8, count: usize, made: *mut usize) -> *mut u8;

unsafe extern "C" {
    fn free(own: *mut c_void);
}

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

/// 이 도구에서 고를 수 있는 모델들: `[{"id", "name", "efforts": [{"level", "model"}], "is_usual", "is_older"}]`. `efforts`는 낮은 것부터고, `model`이 있으면 노력 수준을 따로 주지 않고 그 이름의 모델을 부른다. 묻지 못했으면 빈 목록이다. `kind`는 실행 파일의 이름, `program`은 찾은 실행 파일, `path`는 로그인 셸의 `PATH`, `folder`는 `doocom_desk_open`에 준 것이다. 대화를 시작하지 않아 한도를 쓰지 않지만 몇 초 걸리기도 하므로 주 스레드에서 부르지 않는다. `doocom_ai_find`와 따로인 것은, 느린 도구 하나가 셋을 찾는 일까지 늦추지 않게 하려는 것이다.
///
/// # Safety
/// 넷 다 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_ai_models(
    kind: *const c_char,
    program: *const c_char,
    path: *const c_char,
    folder: *const c_char,
) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let given = unsafe { [take(kind), take(program), take(path), take(folder)] };
    let found = guard(json!([]), || {
        let [Ok(Some(kind)), Ok(Some(program)), Ok(Some(path)), Ok(Some(folder))] = given else {
            return json!([]);
        };
        let Some(kind) = kind_of(kind) else {
            return json!([]);
        };
        let found = doocom_assist::models(kind, Path::new(program), Some(path.as_ref()), Path::new(folder));
        let each = found.into_iter().map(|own| {
            let efforts = own.efforts.into_iter();
            let efforts: Vec<Value> = efforts
                .map(|own| json!({ "level": own.level, "model": own.model }))
                .collect();
            json!({
                "id": own.id, "name": own.name, "efforts": efforts,
                "is_usual": own.is_usual, "is_older": own.is_older,
            })
        });
        each.collect()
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
    let opened = guard(Err("내부 오류가 발생했다".to_owned()), || {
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
    let opened = guard(Err("파일을 읽다 내부 오류가 발생했다".to_owned()), || {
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

/// 붙인 자료의 `{"name", "size"}`. AI는 이 이름으로 부른다. 파일의 이름과 다를 수 있다(줄바꿈이 든 이름).
#[unsafe(no_mangle)]
pub extern "C" fn doocom_attachment_told(attachment: &DoocomAttachment) -> *mut c_char {
    let own = &attachment.0;
    give(json!({ "name": own.name, "size": own.size }).to_string())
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

/// 폴더의 파일 목록을 만든다. 내용은 `doocom_folder_prepare`가 읽는다. 파일이 많으면 오래 걸릴 수 있어 주 스레드에서 부르지 않는다. 실패하면 null이고 `error`에 이유를 넣는다. `doocom_folder_free`로 돌려준다.
///
/// # Safety
/// `path`는 0으로 끝나는 문자열, `error`는 null이거나 쓸 수 있는 자리여야 한다. 두 함수는 폴더를 돌려줄 때까지 어느 스레드에서 불려도 되어야 하고, 돌려준 자리는 `malloc`한 것이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_folder_open(
    path: *const c_char,
    pdf: DoocomPdfText,
    picture: DoocomPicture,
    error: *mut *mut c_char,
) -> *mut DoocomFolder {
    // SAFETY: 부르는 쪽의 약속이다.
    let path = unsafe { take(path) };
    let readers = Readers {
        pdf: Box::new(move |bytes| {
            let own = pdf(bytes.as_ptr(), bytes.len());
            // SAFETY: null이거나 `malloc`한 0으로 끝나는 문자열이라는 것이 부르는 쪽의 약속이다.
            let text = unsafe { take(own) }.ok().flatten().map(str::to_owned);
            // SAFETY: 위와 같다. 이 뒤로 쓰지 않는다.
            unsafe { free(own.cast()) };
            text
        }),
        picture: Box::new(move |bytes| {
            let mut count = 0;
            let own = picture(bytes.as_ptr(), bytes.len(), &raw mut count);
            if own.is_null() {
                return None;
            }
            // SAFETY: `malloc`한 `count`바이트라는 것이 부르는 쪽의 약속이다.
            let made = unsafe { std::slice::from_raw_parts(own, count) }.to_vec();
            // SAFETY: 위와 같다. 이 뒤로 쓰지 않는다.
            unsafe { free(own.cast()) };
            Some(made)
        }),
    };
    let opened = guard(Err("폴더를 읽다 내부 오류가 발생했다".to_owned()), || {
        let path = Path::new(path?.ok_or("붙일 폴더를 말하지 않았다")?);
        let fonts = Fonts::installed().map_err(|error| error.to_string())?;
        Folder::open(path, &fonts, readers).map_err(|error| error.to_string())
    });
    match opened {
        Ok(own) => Box::into_raw(Box::new(DoocomFolder(own))),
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

/// 파일들의 글을 차례로 뽑아 메모리에 둔다. 다 하거나 `doocom_folder_close`할 때까지 돌아오지 않으므로 뒤의 스레드에서 부른다. 그동안 목록을 묻거나 부탁을 보내도 된다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_folder_prepare(folder: &DoocomFolder) {
    guard((), || folder.0.prepare());
}

/// 폴더의 목록: `{"name", "files": [{"id", "path", "kind", "size", "is_on", "trouble"}], "left_out": [["까닭", 수]], "is_cut", "waiting"}`. `kind`는 `document`, `pdf`, `picture`, `text`, 까닭은 `unknown`, `large`, `link`, `package`, `not_here`, `unreadable`, `deep`이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_folder_listed(folder: &DoocomFolder) -> *mut c_char {
    let own = guard(None, || Some(json!(folder.0.listed())));
    give(own.unwrap_or_default().to_string())
}

/// 몇 번째 파일(0부터)을 끄거나 켠다. 다음에 보내는 부탁부터다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_folder_turn(folder: &DoocomFolder, file: usize, is_on: bool) {
    guard((), || folder.0.turn(file, is_on));
}

/// 뽑던 일을 멈춘다. 이 뒤로는 새로 읽지 않는다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_folder_close(folder: &DoocomFolder) {
    guard((), || folder.0.close());
}

/// 부탁하는 중이어도 돌려줘도 된다. `doocom_folder_prepare`가 도는 동안에는 안 된다.
///
/// # Safety
/// `folder`는 `doocom_folder_open`이 준 것이거나 null이어야 하고, 이 뒤로 쓰면 안 된다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_folder_free(folder: *mut DoocomFolder) {
    if !folder.is_null() {
        // SAFETY: `doocom_folder_open`이 `Box::into_raw`로 내보낸 포인터다.
        drop(unsafe { Box::from_raw(folder) });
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

/// 부탁을 보내고 바로 돌아온다. `ask`는 `{"kind", "program", "path", "model", "effort", "mode", "text", "name", "sees", "inside", "visible"}`이고, 답은 `{"number", "shed"}`나 `{"error"}`다. `shed`는 붙인 자료가 모두 합쳐 한도를 넘어 놓은, 앞에서 붙인 것들의 이름이다.
///
/// # Safety
/// `ask`는 0으로 끝나는 문자열, `attachments`는 살아 있는 자료 `count`개의 자리, `folders`는 살아 있는 폴더 `folder_count`개의 자리여야 한다. 0개면 null이어도 된다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_room_ask(
    room: &DoocomRoom,
    session: &DoocomSession,
    ask: *const c_char,
    attachments: *const *const DoocomAttachment,
    count: usize,
    folders: *const *const DoocomFolder,
    folder_count: usize,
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
    let folders = match folder_count {
        0 => vec![],
        // SAFETY: 살아 있는 폴더 `folder_count`개의 자리라는 것이 부르는 쪽의 약속이다.
        _ => unsafe {
            std::slice::from_raw_parts(folders, folder_count)
                .iter()
                .map(|own| (**own).0.clone())
                .collect()
        },
    };
    let sent = guard(Err("내부 오류가 발생했다".to_owned()), || {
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
            folders,
        };
        room.0.ask(ask, &session.session).map_err(|error| error.to_string())
    });
    give(
        sent.map_or_else(|error| json!({ "error": error }), |sent| json!(sent))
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

/// 붙인 자료 하나를 이 대화에서 뺀다. 다음 부탁은 그것을 보지 않은 새 프로세스에서 시작한다. 이미 보낸 것은 거둘 수 없다. 답하는 중이거나 이름이 같은 다른 자료가 갈음했으면 거짓이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_room_detach(room: &DoocomRoom, attachment: &DoocomAttachment) -> bool {
    guard(false, || room.0.detach(&attachment.0))
}

/// 붙인 폴더 하나를 이 대화에서 뺀다. `doocom_room_detach`와 같다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_room_detach_folder(room: &DoocomRoom, folder: &DoocomFolder) -> bool {
    guard(false, || room.0.detach_folder(&folder.0))
}

/// 나눈 말을 잊고 새 대화를 시작한다. 붙인 자료도 버린다. `history`는 이어 갈 대화 `[{"ask", "answer", "attached": ["이름"]}, …]`이거나 null이다.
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
    let settled = guard(Err("내부 오류가 발생했다".to_owned()), || {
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

/// 고친 것 없이 끝난 부탁에서 AI가 읽은 뒤에 사람이 글을 고친 곳들: `{"count", "spots": [{"at", "page"}]}`. `at`은 `doocom_room_place`로 푼다. 부탁이 끝나자마자 묻는다. 고친 부탁의 것은 `fitted`의 `outdated`에 있다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_room_outdated(room: &DoocomRoom, session: &mut DoocomSession, number: u64) -> *mut c_char {
    let own = guard(Outdated::default(), || room.0.outdated(number, &mut session.session));
    give(json!(own).to_string())
}

/// 터미널에 문을 연다. `folder`는 `doocom_desk_open`에 준 것과 같다. `tell`에는 `{"id", "wants", "name"}`이 온다. `wants`는 `list`(열린 문서의 목록을 `doocom_door_list`로), `read`(`doocom_door_give`), `edit`(`doocom_door_edit`), `put`(해 본 고침을 넣을 차례다. 사람이 쉬는 때에 `doocom_door_put`)이고, 들어주지 않으려면 `doocom_door_refuse`로 답한다. 실패하면 null이다. `doocom_door_free`로 닫는다.
///
/// # Safety
/// `folder`는 0으로 끝나는 문자열이어야 한다. `user`는 닫은 뒤에도 늦은 말이 하나 올 수 있으므로, `tell`이 언제 어느 스레드에서 불려도 되는 것이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_door_open(
    folder: *const c_char,
    tell: DoocomTold,
    user: *mut c_void,
) -> *mut DoocomDoor {
    // SAFETY: 부르는 쪽의 약속이다.
    let folder = unsafe { take(folder) };
    let user = User(user);
    guard(std::ptr::null_mut(), || {
        let Ok(Some(folder)) = folder else {
            return std::ptr::null_mut();
        };
        let door = Door::open(Path::new(&folder), move |knock| {
            let user = &user;
            if let Ok(own) = std::ffi::CString::new(json!(knock).to_string().replace('\0', "")) {
                tell(own.as_ptr(), user.0);
            }
        });
        door.map_or(std::ptr::null_mut(), |own| Box::into_raw(Box::new(DoocomDoor(own))))
    })
}

/// 문을 닫는다. 기다리던 것들은 연결이 끊긴다.
///
/// # Safety
/// `door`는 `doocom_door_open`이 준 것이거나 null이어야 하고, 이 뒤로 쓰면 안 된다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_door_free(door: *mut DoocomDoor) {
    if !door.is_null() {
        // SAFETY: `doocom_door_open`이 `Box::into_raw`로 내보낸 포인터다.
        drop(unsafe { Box::from_raw(door) });
    }
}

/// 열린 문서들의 JSON 배열로 답한다.
///
/// # Safety
/// `documents`는 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_door_list(door: &DoocomDoor, id: u64, documents: *const c_char) {
    // SAFETY: 부르는 쪽의 약속이다.
    let documents = unsafe { take(documents) };
    guard((), || {
        let own = documents.ok().flatten().and_then(|own| serde_json::from_str(own).ok());
        door.0.list(id, &own.unwrap_or_else(|| json!([])));
    });
}

/// 거절한다. `is_wrong`이면 부른 말이 틀린 것이고, 아니면 지금 할 수 없는 일이다.
///
/// # Safety
/// `told`는 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_door_refuse(door: &DoocomDoor, id: u64, is_wrong: bool, told: *const c_char) {
    // SAFETY: 부르는 쪽의 약속이다.
    let told = unsafe { take(told) };
    guard((), || {
        let why = if is_wrong { Refusal::Wrong } else { Refusal::Refused };
        door.0.refuse(id, why, told.ok().flatten().unwrap_or_default());
    });
}

/// 지금 문서를 암호를 풀어 내준다. `window`는 창마다 다른 말이고 `name`은 부른 쪽에 보일 이름이다. 읽어도 되는 문서에만 부른다.
///
/// # Safety
/// `window`와 `name`은 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_door_give(
    door: &DoocomDoor,
    id: u64,
    window: *const c_char,
    name: *const c_char,
    session: &DoocomSession,
) {
    // SAFETY: 부르는 쪽의 약속이다.
    let (window, name) = unsafe { (take(window), take(name)) };
    guard((), || {
        let (window, name) = (window.ok().flatten(), name.ok().flatten());
        door.0.give(
            id,
            window.unwrap_or_default(),
            name.unwrap_or_default(),
            &session.session,
        );
    });
}

/// 부른 쪽이 보고 있던 문서에서 명령들을 해 본다. 되면 `put`이 온다. 안 되면 이 안에서 답한다.
///
/// # Safety
/// `window`는 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_door_edit(door: &DoocomDoor, id: u64, window: *const c_char) {
    // SAFETY: 부르는 쪽의 약속이다.
    let window = unsafe { take(window) };
    guard((), || door.0.edit(id, window.ok().flatten().unwrap_or_default()));
}

/// 해 본 고침을 문서에 넣고 부른 쪽에 답한다. 거짓이면 지금은 넣을 수 없는 때이니 조금 뒤에 다시 부른다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_door_put(door: &DoocomDoor, id: u64, session: &mut DoocomSession) -> bool {
    guard(true, || door.0.put(id, &mut session.session) == Put::Done)
}
