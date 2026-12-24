use crate::boundary::{give, guard, take};
use doocom_engine::{OpenError, Password, SaveError, Session};
use doocom_fonts::Fonts;
use doocom_paint::Painter;
use serde_json::{Value, json};
use std::{
    ffi::{CString, c_char},
    path::Path,
};

/// 연 문서 하나
pub struct DoocomSession {
    pub(crate) session: Session,
    pub(crate) painter: Painter,
}

/// 이 헤더와 라이브러리가 맞는지 확인하는 번호. 함수의 꼴이 바뀌면 올린다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_abi_version() -> u32 {
    2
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
    let internal = (false, "문서를 여는 중 내부 오류가 났다".to_owned());
    let opened = guard(Err(internal), || {
        let other = |reason: String| (false, reason);
        // SAFETY: 부르는 쪽의 약속이다.
        let (path, password) = unsafe { (take(path), take(password)) };
        let path = path.map_err(other)?;
        let path = path.ok_or_else(|| other("열 파일을 말하지 않았다".into()))?;
        let password = password.map_err(other)?.map(Password::new);
        let fonts = Fonts::installed().map_err(|error| other(error.to_string()))?;
        let painter = Painter::new(&fonts);
        let session = Session::open(Path::new(path), password.as_ref(), fonts).map_err(|error| {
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

/// # Safety
/// `session`은 `doocom_open`이 준 것이거나 null이어야 하고, 이 뒤로 쓰면 안 된다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_close(session: *mut DoocomSession) {
    if !session.is_null() {
        // SAFETY: `doocom_open`이 `Box::into_raw`로 내보낸 포인터다.
        drop(unsafe { Box::from_raw(session) });
    }
}

/// 등록된 명령을 실행한다. `params`는 JSON이다. 결과도 JSON이고, 실패하면 `{"error": "이유"}`다.
///
/// # Safety
/// `session`은 열린 세션, `id`와 `params`는 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_command(
    session: &mut DoocomSession,
    id: *const c_char,
    params: *const c_char,
) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let (id, params) = unsafe { (take(id), take(params)) };
    let answer = guard(json!({ "error": "내부 오류가 났다" }), || {
        let run = || {
            let params = params?.map_or(Ok(Value::Null), serde_json::from_str);
            let params = params.map_err(|error| error.to_string())?;
            let outcome = session.session.run(id?.unwrap_or_default(), params);
            outcome.map_err(|error| error.to_string())
        };
        run().map_or_else(|error| json!({ "error": error }), |outcome| json!(outcome))
    });
    give(answer.to_string())
}

/// 창이 보여 줄 상태: `{"modified", "can_undo", "can_redo", "page", "pages", "characters"}`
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
            "page": page + 1,
            "pages": count,
            "characters": session.document().paragraphs().map(|(_, p)| p.plain_text().chars().count()).sum::<usize>()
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
    /// 잃는 것이 있어 저장하지 않았다. 사용자가 허락하면 `allow_loss`로 다시 부른다.
    WouldLose,
    Failed,
}

/// 저장한다. `path`가 null이면 연 파일에, 아니면 그 자리에 저장하고 이후로는 그 파일을 편집한다. 덮어쓸지는 저장 창이 이미 물었다. 문제가 있으면 `reason`에 사용자에게 보여 줄 이유를 넣는다.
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
        "저장하는 중 내부 오류가 났다. 원본은 그대로다".to_owned(),
    );
    let result = guard(Err(internal), || {
        let session = &mut session.session;
        let path = path.map_err(|reason| (DoocomSaved::Failed, reason))?;
        let saved = match path {
            Some(path) => session.save_as(Path::new(path), true, allow_loss),
            None => session.save(allow_loss),
        };
        saved.map(drop).map_err(|error| {
            let kind = match error {
                SaveError::WouldLose(_) => DoocomSaved::WouldLose,
                SaveError::ChangedDuringSave { .. } => DoocomSaved::SavedWithConflict,
                _ => DoocomSaved::Failed,
            };
            (kind, error.to_string())
        })
    });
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
