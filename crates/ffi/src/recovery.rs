//! 비정상 종료에 대비한 사본. 떼어 내기는 세션의 스레드가, 쓰기는 다른 스레드가 한다.

use crate::{
    boundary::{give, guard, take},
    session::{DoocomSession, opened},
};
use doocom_engine::{Password, Session, Snapshot};
use doocom_fonts::Fonts;
use serde_json::json;
use std::{ffi::c_char, path::Path};

/// 한 순간의 문서. 세션과 달리 어느 스레드에서 써도 된다.
pub struct DoocomSnapshot(Snapshot);

const _: () = {
    const fn any_thread<T: Send + Sync>() {}
    any_thread::<DoocomSnapshot>();
};

/// 지금 문서를 떼어 낸다. 조합 중인 글자는 빠지고, 조합은 이어진다. 배치하지 못하는 문서면 null이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_snapshot(session: &mut DoocomSession) -> *mut DoocomSnapshot {
    guard(std::ptr::null_mut(), || {
        Box::into_raw(Box::new(DoocomSnapshot(session.session.snapshot())))
    })
}

/// `snapshot`을 떼어 낸 뒤에 `session`이 저장했다. 같은 글이 방금 저장한 파일을 잇는 새 사본을 준다. 앞의 것은 그대로 있다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_snapshot_following(snapshot: &DoocomSnapshot, session: &DoocomSession) -> *mut DoocomSnapshot {
    guard(std::ptr::null_mut(), || {
        Box::into_raw(Box::new(DoocomSnapshot(snapshot.0.following(&session.session))))
    })
}

/// 작업 기록에서 `snapshot`을 뜬 때보다 앞으로 가 있는가. 거기서 새 일을 해 뒤의 것을 버렸으면 거짓이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_is_before(session: &DoocomSession, snapshot: &DoocomSnapshot) -> bool {
    guard(false, || session.session.is_before(&snapshot.0))
}

/// 아무것도 없는 자리에 사본을 쓴다. 결과는 JSON이다: `{"rev": "되살릴 때 줄 원본의 내용", "lost": ["사본에 담지 못한 것"]}`, 실패하면 `{"error": "이유"}`
///
/// # Safety
/// `path`는 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_snapshot_write(snapshot: &DoocomSnapshot, path: *const c_char) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let path = unsafe { take(path) };
    let answer = guard(json!({ "error": "내부 오류가 발생했다" }), || {
        let write = || {
            let path = path?.ok_or("사본을 둘 곳을 말하지 않았다")?;
            snapshot.0.write(Path::new(path)).map_err(|error| error.to_string())
        };
        let done = |lost| json!({ "rev": snapshot.0.revision(), "lost": lost });
        write().map_or_else(|error| json!({ "error": error }), done)
    });
    give(answer.to_string())
}

/// # Safety
/// `snapshot`은 `doocom_snapshot`이 준 것이거나 null이어야 하고, 이 뒤로 쓰면 안 된다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_snapshot_free(snapshot: *mut DoocomSnapshot) {
    if !snapshot.is_null() {
        // SAFETY: `doocom_snapshot`이 `Box::into_raw`로 내보낸 포인터다.
        drop(unsafe { Box::from_raw(snapshot) });
    }
}

/// 사본에서 문서를 되살린다. 고친 상태로 열리고, 저장하면 `original`을 바꾼다. 한 번도 저장하지 않은 문서였으면 `original`은 null이다. `revision`은 사본을 쓸 때 받은 `rev`이고, 원본이 그것과 다르면 저장이 막힌다. 실패하면 `doocom_open`과 같다.
///
/// # Safety
/// `copy`와 `revision`은 0으로 끝나는 문자열, `password`와 `original`은 0으로 끝나는 문자열이거나 null, `error`와 `needs_password`는 null이거나 쓸 수 있는 자리여야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_recover(
    copy: *const c_char,
    password: *const c_char,
    original: *const c_char,
    revision: *const c_char,
    error: *mut *mut c_char,
    needs_password: *mut bool,
) -> *mut DoocomSession {
    // SAFETY: 부르는 쪽의 약속이다.
    let (copy, password, original, revision) = unsafe { (take(copy), take(password), take(original), take(revision)) };
    let open = |password: Option<&Password>, fonts: Fonts| {
        let copy = copy?.ok_or("되살릴 사본을 말하지 않았다")?;
        let (original, revision) = (original?.map(Path::new), revision?.unwrap_or_default());
        let read = std::fs::read(copy).map_err(Into::into);
        Ok(read.and_then(|bytes| Session::recover(&bytes, password, original, revision, fonts)))
    };
    // SAFETY: 부르는 쪽의 약속이다.
    unsafe { opened(password, open, error, needs_password) }
}
