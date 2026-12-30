use crate::{
    boundary::{give, guard, take},
    session::DoocomSession,
};
use doocom_engine::{Past, SpotId};
use serde_json::json;
use std::ffi::c_char;

/// 작업 기록이 달라질 때마다 달라지는 수. `doocom_recorded`는 되돌리거나 이어 쳐도 그대로다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_history_version(session: &DoocomSession) -> u64 {
    guard(0, || session.session.history_version())
}

/// 작업 기록의 JSON: `{"steps": [{"id", "name", "at", "kind", "is_undone", "is_now", "saved", "taken"}], "dropped": [{"id", "count", "at", "by_travel"}], "left_behind": {"lost", "in_file"}}`. `left_behind`는 목록에서 지난 때로 가 있는 동안 그 뒤에 있는 줄의 수다. `lost`는 파일에도 없어 닫으면 사라지고, `in_file`은 저장한 파일에는 있다. `kind`는 `opened`, `oldest`, `done` 가운데 하나고 맨 앞은 늘 `done`이 아니다. `at`과 `saved`는 1970년부터의 밀리초다. `taken`은 두컴 AI가 한 일이면 그 부탁이 고친 곳의 수고, 아니면 null이다. 버린 작업은 새것부터다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_history(session: &DoocomSession) -> *mut c_char {
    let own = guard(None, || {
        let session = &session.session;
        Some(
            json!({ "steps": session.history(), "dropped": session.dropped_work(), "left_behind": session.left_behind() }),
        )
    });
    give(
        own.unwrap_or_else(|| json!({ "steps": [], "dropped": [], "left_behind": { "lost": 0, "in_file": 0 } }))
            .to_string(),
    )
}

/// 작업 기록의 한 줄에서 한 일: `{"page", "kind", "text", "was"}`. `kind`는 `text`, `look`, `object`, `setting`이다. `text`는 지금 것이고 `was`는 옛것이다. 개체면 `table`, `picture` 같은 갈래고, 모양만 바꿨으면 `text`는 그 문단의 처음이다. 없는 번호면 null이다. 쪽을 물으므로 배치가 없으면 만든다.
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

/// 지금 문서를 작업 기록의 이 줄과 견주기 시작한다. `saved`면 번호 대신 마지막으로 저장한 때다. 문서는 그대로고 `comparison`과 `comparison_marks` 물음이 달라진 곳을 답한다. 없는 때면 거짓이고 앞서 견주던 것이 남는다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_compare(session: &mut DoocomSession, id: u64, saved: bool) -> bool {
    let past = if saved { Past::Saved } else { Past::Step(id) };
    guard(false, || session.session.compare_with_past(past))
}

/// 지금 문서를 다른 파일의 문서와 견주기 시작한다. 보기만 하고 곳마다 되돌리지 않는다. `other`는 이 함수가 끝나면 없애도 된다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_compare_file(session: &mut DoocomSession, other: &DoocomSession) {
    guard((), || session.session.compare_with_file(&other.session));
}

#[unsafe(no_mangle)]
pub extern "C" fn doocom_end_comparing(session: &mut DoocomSession) {
    guard((), || session.session.end_comparing());
}

/// 견주어 찾은 곳을 그때의 것으로 되돌린다. `ids`는 `comparison` 물음이 준 것들의 배열이다. 되돌리기 한 번이고, 답은 `{"done", "left"}`나 `{"error"}`다.
///
/// # Safety
/// `ids`는 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_revert_compared(session: &mut DoocomSession, ids: *const c_char) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let ids = unsafe { take(ids) };
    let done = guard(Err("내부 오류가 발생했다".to_owned()), || {
        let ids: Vec<SpotId> = serde_json::from_str(ids?.unwrap_or("[]")).map_err(|error| error.to_string())?;
        let done = session.session.revert_compared(&ids);
        done.map(|own| json!(own)).map_err(|error| error.to_string())
    });
    give(done.unwrap_or_else(|error| json!({ "error": error })).to_string())
}
