use crate::boundary::{give, guard, take};
use doocom_engine::{FileFormat, OpenError, Operation, Password, SaveError, Session};
use doocom_fonts::Fonts;
use doocom_model::{
    paragraph::{Inline, OBJECT, Paragraph},
    protection::Protection,
};
use doocom_paint::Painter;
use serde_json::{Value, json};
use std::{
    ffi::{CString, c_char},
    io::ErrorKind,
    path::Path,
    sync::Arc,
};

/// 연 문서 하나
pub struct DoocomSession {
    pub(crate) session: Session,
    pub(crate) painter: Painter,
}

/// 이 헤더와 라이브러리가 맞는지 확인하는 번호. 함수의 꼴이 바뀌면 올린다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_abi_version() -> u32 {
    15
}

/// # Safety
/// `text`는 이 라이브러리가 준 문자열이거나 null이어야 하고, 한 번만 돌려줘야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_string_free(text: *mut c_char) {
    if !text.is_null() {
        // SAFETY: `give`가 `into_raw`로 내보낸 포인터다.
        drop(unsafe { CString::from_raw(text) });
    }
}

/// 문서를 연다. 실패하면 null을 주고, `error`가 null이 아니면 이유를 거기에 넣는다. `needs_password`에는 암호를 받아 다시 부르면 열릴 수 있는지를 넣는다.
///
/// # Safety
/// `path`는 0으로 끝나는 문자열, `password`는 0으로 끝나는 문자열이거나 null, `error`와 `needs_password`는 null이거나 쓸 수 있는 자리여야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_open(
    path: *const c_char,
    password: *const c_char,
    error: *mut *mut c_char,
    needs_password: *mut bool,
) -> *mut DoocomSession {
    // SAFETY: 부르는 쪽의 약속이다.
    let (path, password) = unsafe { (take(path), take(password)) };
    let open = |password: Option<&Password>, fonts: Fonts| {
        let path = path?.ok_or("열 파일을 말하지 않았다")?;
        Ok(Session::open(Path::new(path), password, fonts))
    };
    // SAFETY: 부르는 쪽의 약속이다.
    unsafe { opened(password, open, error, needs_password) }
}

/// `open`으로 연 세션을 내보낸다. 실패하면 null을 주고 이유를 남긴다. `open`의 바깥 오류는 잘못 부른 것이고, 안쪽 오류는 열지 못한 것이다.
///
/// # Safety
/// `error`와 `needs_password`는 null이거나 쓸 수 있는 자리여야 한다.
pub(crate) unsafe fn opened(
    password: Result<Option<&str>, String>,
    open: impl FnOnce(Option<&Password>, Fonts) -> Result<Result<Session, OpenError>, String>,
    error: *mut *mut c_char,
    needs_password: *mut bool,
) -> *mut DoocomSession {
    let internal = (false, "문서를 여는 중 내부 오류가 발생했다".to_owned());
    let opened = guard(Err(internal), || {
        let other = |reason: String| (false, reason);
        let password = password.map_err(other)?.map(Password::new);
        let fonts = Fonts::installed().map_err(|error| other(error.to_string()))?;
        let painter = Painter::new(&fonts);
        let session = open(password.as_ref(), fonts).map_err(other)?.map_err(|error| {
            let needs_password = matches!(error, OpenError::Encrypted | OpenError::WrongPassword);
            (needs_password, error.to_string())
        })?;
        Ok(DoocomSession { session, painter })
    });
    match opened {
        Ok(opened) => Box::into_raw(Box::new(opened)),
        Err((locked, reason)) => {
            // SAFETY: null이 아니면 쓸 수 있는 자리라는 것이 부르는 쪽의 약속이다.
            unsafe {
                if !error.is_null() {
                    *error = give(reason);
                }
                if !needs_password.is_null() {
                    *needs_password = locked;
                }
            }
            std::ptr::null_mut()
        }
    }
}

/// 새 문서를 만든다. `template`은 `doocom_templates`의 `key`이고, null이면 빈 문서다. `format`은 처음 저장할 때의 형식으로 `hwpx`나 `hwp`다. 어느 스레드에서 만들어도 되고, 만든 뒤에는 한 스레드에서만 쓴다. 실패하면 null을 주고, `error`가 null이 아니면 이유를 거기에 넣는다.
///
/// # Safety
/// `format`은 0으로 끝나는 문자열, `template`은 그런 문자열이거나 null, `error`는 null이거나 쓸 수 있는 자리여야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_new(
    format: *const c_char,
    template: *const c_char,
    error: *mut *mut c_char,
) -> *mut DoocomSession {
    // 그리는 이(`Painter`)는 글꼴(CTFont)을 들고 있어 `Send`가 아니라고 나오지만, 애플은 글꼴을 여러 스레드에서 써도 된다고 한다. 인쇄할 쪽도 그렇게 건넌다.
    const fn any_thread<T: Send>() {}
    any_thread::<Session>();
    // SAFETY: 부르는 쪽의 약속이다.
    let (format, template) = unsafe { (take(format), take(template)) };
    let made = guard(
        Err("새 문서를 만드는 중 내부 오류가 발생했다".to_owned()),
        || {
            let name = format?.unwrap_or_default();
            let format = FileFormat::of_name(&Path::new("새 문서").with_extension(name));
            let format = format.ok_or_else(|| format!("`{name}`이라는 형식은 없다. hwpx나 hwp다"))?;
            let fonts = Fonts::installed().map_err(|error| error.to_string())?;
            let painter = Painter::new(&fonts);
            let session = match template? {
                Some(key) => Session::from_template(key, format, fonts)?,
                None => Session::new(format, fonts),
            };
            Ok(DoocomSession { session, painter })
        },
    );
    match made {
        Ok(made) => Box::into_raw(Box::new(made)),
        Err(reason) => {
            if !error.is_null() {
                // SAFETY: null이 아니면 쓸 수 있는 자리라는 것이 부르는 쪽의 약속이다.
                unsafe { *error = give(reason) };
            }
            std::ptr::null_mut()
        }
    }
}

/// 앱에 든 템플릿들. 갤러리에 놓이는 차례다: `[{"key", "name", "about", "parts", "group"}]`
#[unsafe(no_mangle)]
pub extern "C" fn doocom_templates() -> *mut c_char {
    guard(std::ptr::null_mut(), || {
        give(serde_json::to_string(doocom_engine::templates()).unwrap_or_default())
    })
}

/// 템플릿에서 온 문서의 첫 채울 자리로 커서를 옮긴다(`Session::go_to_first_unfilled`). `selecting`이면 안내하는 글을 고른다. 채울 곳이 없으면 거짓이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_go_to_first_unfilled(session: &mut DoocomSession, selecting: bool) -> bool {
    guard(false, || session.session.go_to_first_unfilled(selecting))
}

/// 새 문서를 내놓기 전에 한 준비까지를 처음 모습으로 삼는다. 되돌리기의 기록이 비고, 고치지 않은 문서가 된다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_start_here(session: &mut DoocomSession) {
    guard((), || session.session.start_here());
}

/// # Safety
/// `session`은 `doocom_open`이나 `doocom_new`가 준 것이거나 null이어야 하고, 이 뒤로 쓰면 안 된다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_close(session: *mut DoocomSession) {
    if !session.is_null() {
        // SAFETY: `doocom_open`이 `Box::into_raw`로 내보낸 포인터다.
        drop(unsafe { Box::from_raw(session) });
    }
}

/// 지금 내용과 같은, 저장한 적 없는 새 문서. 이 문서는 그대로다. 만들지 못하면 null이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_duplicate(session: &DoocomSession) -> *mut DoocomSession {
    guard(std::ptr::null_mut(), || {
        let own = session.session.duplicate();
        let painter = Painter::new(own.fonts());
        Box::into_raw(Box::new(DoocomSession { session: own, painter }))
    })
}

/// 명령들을 되돌리기 한 번으로 실행한다. `ops`는 `[{"do": 이름, "with": 인자}]`이고 주소는 모두 부르기 전의 것이다. 하나라도 실패하면 아무것도 바뀌지 않는다. `name`은 되돌리기가 말할 이름이고, null이면 첫 명령의 이름이다. 결과도 JSON이고, 실패하면 `{"error": "이유"}`다.
///
/// # Safety
/// `ops`는 0으로 끝나는 문자열, `name`은 null이거나 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_run(
    session: &mut DoocomSession,
    ops: *const c_char,
    name: *const c_char,
) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let (ops, name) = unsafe { (take(ops), take(name)) };
    let answer = guard(json!({ "error": "내부 오류가 발생했다" }), || {
        let run = || {
            let ops: Vec<Operation> =
                serde_json::from_str(ops?.unwrap_or_default()).map_err(|error| error.to_string())?;
            let name = name.ok().flatten();
            match <[Operation; 1]>::try_from(ops) {
                // 하나뿐이면 몇 번째 명령인지 말하지 않는다.
                Ok([own]) => session
                    .session
                    .run_named(&own.command, own.with, name)
                    .map_err(|error| error.to_string()),
                Err(ops) => session.session.run_all(ops, name).map_err(|error| error.to_string()),
            }
        };
        run().map_or_else(|error| json!({ "error": error }), |outcome| json!(outcome))
    });
    give(answer.to_string())
}

/// 표, 글상자, 주석의 글까지 센 글자 수. 화면이 칠 때마다 물어, 주소를 만들며 도는 `every_paragraph`를 쓰지 않는다.
fn characters(paragraphs: &[Arc<Paragraph>]) -> usize {
    let own = |paragraph: &Arc<Paragraph>| {
        let inside = paragraph.inlines().iter().map(|inline| match inline {
            Inline::Control(control) => control.lists.iter().map(|list| characters(&list.paragraphs)).sum(),
            Inline::Tab(_) => 0,
        });
        // 글의 글자 수는 `plain_text`와 같다. 글을 만들지 않고 센다.
        let units = paragraph.units().iter().copied().filter(|unit| *unit != OBJECT);
        char::decode_utf16(units).count() + inside.sum::<usize>()
    };
    paragraphs.iter().map(own).sum()
}

/// 저장하지 않은 것이 있는가. `doocom_state`와 달리 쪽을 만들지 않아, 배치가 실패하는 문서에서도 답한다. 모르면 참이다: 고친 문서를 깨끗하다고 하면 묻지 않고 닫히고 복구본도 지워진다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_is_modified(session: &DoocomSession) -> bool {
    guard(true, || session.session.is_modified())
}

/// 되돌릴 일이 생길 때마다 달라지는 수
#[unsafe(no_mangle)]
pub extern "C" fn doocom_recorded(session: &DoocomSession) -> u64 {
    guard(0, || session.session.recorded())
}

/// 연 파일이 `path`로 옮겨졌다. 이후 `doocom_save`에 null을 주면 거기에 저장한다.
///
/// # Safety
/// `path`는 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_follow(session: &mut DoocomSession, path: *const c_char) {
    // SAFETY: 부르는 쪽의 약속이다.
    let path = unsafe { take(path) };
    guard((), || {
        if let Ok(Some(path)) = path {
            session.session.follow(Path::new(path));
        }
    });
}

/// 창이 보여 줄 상태: `{"modified", "can_undo", "can_redo", "page", "pages", "characters", "editable", "undo_name", "redo_name", "lock"}`. `lock`은 파일의 암호와, 저장하면 그것이 어떻게 되는지다(`none`, `locked`, `will_lock`, `will_unlock`, `will_change`). 이름은 되돌리거나 다시 실행할 일의 이름이고, 없으면 null이다. 글자 수는 문서 정보처럼 표, 글상자, 주석의 글까지 세고, 배포용 문서면 `editable`이 거짓이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_state(session: &mut DoocomSession) -> *mut c_char {
    let state = guard(Value::Null, || {
        let session = &mut session.session;
        let page = session.caret_place().map_or(0, |caret| caret.page);
        let count = session.pages().iter().len();
        json!({
            "modified": session.is_modified(),
            "can_undo": session.can_undo(),
            "can_redo": session.can_redo(),
            "undo_name": session.undo_name(),
            "redo_name": session.redo_name(),
            "page": page + 1,
            "pages": count,
            "characters": session.document().sections.iter().map(|own| characters(&own.paragraphs)).sum::<usize>(),
            "editable": !matches!(session.document().protection, Protection::Distribution { .. }),
            "lock": session.lock(),
        })
    });
    give(state.to_string())
}

/// 저장이 어떻게 끝났는가
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DoocomSaved {
    Saved,
    /// 저장됐지만 그 순간 다른 프로그램도 저장했다. 그 내용이 남은 곳은 `reason`에 있다.
    SavedWithConflict,
    /// 잃는 것이 있어 저장하지 않았다. `reason`은 잃는 것의 목록으로, 한 줄에 하나다. 사용자가 허락하면 `allow_loss`로 다시 부른다.
    WouldLose,
    /// 연 뒤에 다른 프로그램이 그 파일을 바꿔 저장하지 않았다. 다른 이름으로는 저장할 수 있다.
    ChangedOutside,
    /// 그 자리에 쓸 수 없다(읽기 전용 파일, 권한, 읽기 전용 디스크). 다른 곳에는 저장할 수 있다.
    NotWritable,
    Failed,
}

/// 저장한다. `path`가 null이면 연 파일에, 아니면 그 자리에 저장하고 이후로는 그 파일을 편집한다. 이름의 확장자(hwpx, hwp)가 형식을 정한다. 덮어쓸지는 저장 창이 이미 물었다. 문제가 있으면 `reason`에 사용자에게 보여 줄 이유를 넣는다.
///
/// # Safety
/// `path`는 null이거나 0으로 끝나는 문자열, `reason`은 null이거나 쓸 수 있는 자리여야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_save(
    session: &mut DoocomSession,
    path: *const c_char,
    allow_loss: bool,
    reason: *mut *mut c_char,
) -> DoocomSaved {
    // SAFETY: 부르는 쪽의 약속이다.
    let path = unsafe { take(path) };
    let internal = (
        DoocomSaved::Failed,
        "저장하는 중 내부 오류가 발생했다. 원본은 변경되지 않았다".to_owned(),
    );
    let result = guard(Err(internal), || {
        let session = &mut session.session;
        let path = path.map_err(|reason| (DoocomSaved::Failed, reason))?;
        let result = match path {
            Some(path) => session.save_as(Path::new(path), true, allow_loss),
            None => session.save(allow_loss),
        };
        saved(session, result)
    });
    // SAFETY: 부르는 쪽의 약속이다.
    unsafe { report(result, reason) }
}

/// 엔진의 저장 결과를 C의 것으로
pub(crate) fn saved<T>(session: &mut Session, result: Result<T, SaveError>) -> Result<(), (DoocomSaved, String)> {
    let blocked = |error: &std::io::Error| {
        matches!(
            error.kind(),
            ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
        )
    };
    result.map(drop).map_err(|error| {
        let kind = match &error {
            SaveError::WouldLose(lost) => return (DoocomSaved::WouldLose, session.losses_told(lost).join("\n")),
            SaveError::ChangedDuringSave { .. } | SaveError::LostOutside { .. } => DoocomSaved::SavedWithConflict,
            SaveError::ChangedOutside(_) => DoocomSaved::ChangedOutside,
            SaveError::ReadOnly(_) => DoocomSaved::NotWritable,
            SaveError::Io(error) if blocked(error) => DoocomSaved::NotWritable,
            _ => DoocomSaved::Failed,
        };
        (kind, error.to_string())
    })
}

/// 저장하지 못했으면 이유를 `reason`에 넣는다.
///
/// # Safety
/// `reason`은 null이거나 쓸 수 있는 자리여야 한다.
pub(crate) unsafe fn report(result: Result<(), (DoocomSaved, String)>, reason: *mut *mut c_char) -> DoocomSaved {
    let Err((kind, message)) = result else {
        return DoocomSaved::Saved;
    };
    if !reason.is_null() {
        // SAFETY: null이 아니면 쓸 수 있는 자리라는 것이 부르는 쪽의 약속이다.
        unsafe { *reason = give(message) };
    }
    kind
}

/// brand.toml의 내용을 JSON으로. 이름과 고지문은 이 파일에만 적는다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_brand() -> *mut c_char {
    let brand = include_str!("../../../brand.toml")
        .parse::<toml::Table>()
        .unwrap_or_default();
    give(serde_json::to_string(&brand).unwrap_or_default())
}
