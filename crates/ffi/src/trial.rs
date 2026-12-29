//! 바로 보기: 모양 창에서 고르는 값을 문서에 입혀 보고, 받거나 그만둔다.

use crate::{
    boundary::{error_text, give, guard, take},
    session::DoocomSession,
};
use doocom_engine::{Operation, ScriptError};
use serde_json::json;
use std::ffi::c_char;

/// 바로 보기를 시작한다. 끝낼 때까지 다른 편집과 되돌리기는 거절된다. `name`은 받았을 때 되돌리기가 말할 이름이다. 시작하지 못했으면 거짓이고, 그때의 시도는 모두 거절된다.
///
/// # Safety
/// `name`은 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_trial_begin(session: &mut DoocomSession, name: *const c_char) -> bool {
    // SAFETY: 부르는 쪽의 약속이다.
    let name = unsafe { take(name) }.ok().flatten().unwrap_or_default();
    guard(false, || {
        session.session.begin_trial(name);
        session.session.is_trying()
    })
}

/// 시작할 때의 문서에 명령들을 입힌 모습으로 바꾼다. 앞의 시도는 버린다. 인자와 답은 `doocom_run`과 같고, 실패하면 앞의 시도가 남는다.
///
/// # Safety
/// `ops`는 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_trial_run(session: &mut DoocomSession, ops: *const c_char) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let ops = unsafe { take(ops) };
    let answer = guard(json!({ "error": "내부 오류가 발생했다" }), || {
        let run = || {
            let ops: Vec<Operation> =
                serde_json::from_str(ops?.unwrap_or_default()).map_err(|error| error.to_string())?;
            let is_single = ops.len() == 1;
            session.session.try_out(ops).map_err(|error| match error {
                // 하나뿐이면 몇 번째 명령인지 말하지 않는다.
                ScriptError::Command { source, .. } if is_single => source.to_string(),
                error => error.to_string(),
            })
        };
        run().map_or_else(|error: String| json!({ "error": error }), |outcome| json!(outcome))
    });
    give(answer.to_string())
}

/// 고른 글이 없을 때 이어 칠 글의 모양을 시도한다. 문서는 그대로다. 성공이면 null, 실패면 이유
///
/// # Safety
/// `set`은 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_trial_typing(session: &mut DoocomSession, set: *const c_char) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let set = unsafe { take(set) };
    error_text(guard(Err("내부 오류가 발생했다".into()), || {
        let set = serde_json::from_str(set?.unwrap_or_default()).map_err(|error| error.to_string())?;
        session.session.try_typing(set).map_err(|error| error.to_string())
    }))
}

/// 바로 보기를 끝낸다. `accepts`면 보이는 것을 되돌리기 한 번으로 남기고, 아니면 시작하기 전으로 돌아간다. 문서가 바뀌었으면 참이다. 저장은 시도하던 것을 스스로 받으므로 그 뒤에 불러도 된다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_trial_end(session: &mut DoocomSession, accepts: bool) -> bool {
    guard(false, || {
        if accepts {
            return session.session.accept_trial();
        }
        session.session.cancel_trial();
        false
    })
}
