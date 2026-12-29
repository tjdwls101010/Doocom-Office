use crate::{
    boundary::{give, guard},
    session::DoocomSession,
};
use serde_json::json;
use std::ffi::c_char;

/// 작업 기록이 달라질 때마다 달라지는 수. `doocom_recorded`는 되돌리거나 이어 쳐도 그대로다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_history_version(session: &DoocomSession) -> u64 {
    guard(0, || session.session.history_version())
}

/// 작업 기록의 JSON: `{"steps": [{"id", "name", "at", "kind", "is_undone", "is_now", "saved"}], "dropped": [{"id", "count", "at", "by_travel"}]}`. `kind`는 `opened`, `oldest`, `done` 가운데 하나고 맨 앞은 늘 `done`이 아니다. `at`과 `saved`는 1970년부터의 밀리초다. 버린 작업은 새것부터다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_history(session: &DoocomSession) -> *mut c_char {
    let own = guard(None, || {
        let session = &session.session;
        Some(json!({ "steps": session.history(), "dropped": session.dropped_work() }))
    });
    give(own.unwrap_or_else(|| json!({ "steps": [], "dropped": [] })).to_string())
}

/// 작업 기록의 한 줄에서 한 일: `{"page", "text", "is_cut"}`. 없는 번호면 null이다. 쪽을 물으므로 배치가 없으면 만든다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_history_detail(session: &mut DoocomSession, id: u64) -> *mut c_char {
    let own = guard(None, || session.session.history_detail(id));
    give(json!(own).to_string())
}

/// 작업 기록의 이 줄까지 한 문서로 간다. 되돌리거나 다시 실행하기를 그만큼 되풀이한 것과 같다. 이미 거기거나 없는 번호면 거짓이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_travel(session: &mut DoocomSession, id: u64) -> bool {
    guard(false, || session.session.travel(id))
}

/// 버린 작업을 되살린다. 새 기록이 되어 다시 되돌릴 수 있다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_restore_dropped(session: &mut DoocomSession, id: u64) -> bool {
    guard(false, || session.session.restore_dropped(id))
}
