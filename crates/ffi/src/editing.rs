use crate::{
    boundary::{error_text, guard, take},
    session::DoocomSession,
};
use doocom_engine::{CellRange, Motion, ObjectAddress};
use doocom_model::position::Position;
use std::{ffi::c_char, time::Duration};

/// 커서를 움직이는 방법
#[repr(C)]
pub enum DoocomMotion {
    Left,
    Right,
    Up,
    Down,
    LineStart,
    LineEnd,
    DocumentStart,
    DocumentEnd,
}

impl From<DoocomMotion> for Motion {
    fn from(motion: DoocomMotion) -> Motion {
        match motion {
            DoocomMotion::Left => Motion::Left,
            DoocomMotion::Right => Motion::Right,
            DoocomMotion::Up => Motion::Up,
            DoocomMotion::Down => Motion::Down,
            DoocomMotion::LineStart => Motion::LineStart,
            DoocomMotion::LineEnd => Motion::LineEnd,
            DoocomMotion::DocumentStart => Motion::DocumentStart,
            DoocomMotion::DocumentEnd => Motion::DocumentEnd,
        }
    }
}

fn internal<T>() -> Result<T, String> {
    Err("내부 오류가 발생했다".into())
}

fn since_launch(seconds: f64) -> Duration {
    Duration::try_from_secs_f64(seconds).unwrap_or_default()
}

/// 확정된 글자를 넣는다. `seconds`는 이벤트의 시각(컴퓨터가 켜진 뒤로 흐른 초)이다. 성공이면 null, 실패면 이유
///
/// # Safety
/// `text`는 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_type_text(
    session: &mut DoocomSession,
    text: *const c_char,
    seconds: f64,
) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let text = unsafe { take(text) };
    error_text(guard(internal(), || {
        let text = text?.unwrap_or_default();
        session
            .session
            .type_text(text, since_launch(seconds))
            .map_err(|error| error.to_string())
    }))
}

/// 커서가 있는 문단의 `start`에서 `end`까지(UTF-16)를 바꿔 친다. 입력기가 방금 넣은 글자를 고쳐 넣을 때 쓴다. `erasing`이면 지우기 글쇠로 자모를 뺀 것이라 이어 지운 것과, 아니면 이어 친 것과 한 번에 되돌려진다. 성공이면 null, 실패면 이유
///
/// # Safety
/// `text`는 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_type_over(
    session: &mut DoocomSession,
    start: usize,
    end: usize,
    text: *const c_char,
    seconds: f64,
    erasing: bool,
) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let text = unsafe { take(text) };
    error_text(guard(internal(), || {
        let text = text?.unwrap_or_default();
        let (session, when) = (&mut session.session, since_launch(seconds));
        let result = match erasing {
            true => session.erase_over(start..end, text, when),
            false => session.type_over(start..end, text, when),
        };
        result.map_err(|error| error.to_string())
    }))
}

/// 조합 중인 글자를 바꾼다. 빈 글이면 조합을 버린다. 성공이면 null, 실패면 이유
///
/// # Safety
/// `text`는 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_set_composing(
    session: &mut DoocomSession,
    text: *const c_char,
    seconds: f64,
) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let text = unsafe { take(text) };
    error_text(guard(internal(), || {
        let text = text?.unwrap_or_default();
        session
            .session
            .set_composing(text, since_launch(seconds))
            .map_err(|error| error.to_string())
    }))
}

/// 조합 중이던 글자를 그대로 확정한다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_commit_composing(session: &mut DoocomSession) {
    guard((), || session.session.commit_composing());
}

/// 조합 중인 글자의 길이(UTF-16 단위). 조합 중이 아니면 0이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_composing_length(session: &mut DoocomSession) -> usize {
    guard(0, || {
        session
            .session
            .composing()
            .map_or(0, |text| text.encode_utf16().count())
    })
}

/// 선택한 글이나 커서 옆의 한 글자를 지운다. `seconds`는 `doocom_type_text`의 것과 같고, 이어서 지운 글자는 한 번에 되돌려진다. 성공이면 null, 실패면 이유
#[unsafe(no_mangle)]
pub extern "C" fn doocom_delete(session: &mut DoocomSession, forward: bool, seconds: f64) -> *mut c_char {
    error_text(guard(internal(), || {
        session
            .session
            .erase(forward, since_launch(seconds))
            .map_err(|error| error.to_string())
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn doocom_undo(session: &mut DoocomSession) -> bool {
    guard(false, || session.session.undo())
}

#[unsafe(no_mangle)]
pub extern "C" fn doocom_redo(session: &mut DoocomSession) -> bool {
    guard(false, || session.session.redo())
}

#[unsafe(no_mangle)]
pub extern "C" fn doocom_move(session: &mut DoocomSession, motion: DoocomMotion, extend: bool) {
    guard((), || session.session.move_caret(motion.into(), extend));
}

/// 쪽 위의 한 점에서 가장 가까운 글자 사이로 커서를 옮긴다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_move_to_point(session: &mut DoocomSession, page: usize, x: f64, y: f64, extend: bool) {
    guard((), || session.session.move_to_point(page, x * 100.0, y * 100.0, extend));
}

#[unsafe(no_mangle)]
pub extern "C" fn doocom_select_all(session: &mut DoocomSession) {
    guard((), || session.session.select_all());
}

/// 커서가 있는 문단 안에서 범위를 고른다. 입력기가 이미 있는 글을 바꿀 때(한자 변환 등) 쓴다. 자리는 UTF-16 단위다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_select_in_paragraph(session: &mut DoocomSession, start: usize, end: usize) {
    guard((), || {
        let path = session.session.caret().path.clone();
        let at = |offset| Position {
            path: path.clone(),
            offset,
        };
        session.session.select(at(start), at(end));
    });
}

/// 커서가 있는 문단 안의 `offset`(UTF-16 단위)으로 커서를 옮긴다. `extend`면 고른 것의 처음을 두고 늘리거나 줄인다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_move_in_paragraph(session: &mut DoocomSession, offset: usize, extend: bool) {
    guard((), || {
        let path = session.session.caret().path.clone();
        session.session.move_to(Position { path, offset }, extend);
    });
}

/// 표의 앞이나 뒤 칸의 처음으로 커서를 옮긴다(Tab). 합친 칸은 한 번만 지난다. 표 안이 아니거나 그쪽에 칸이 없으면 거짓이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_step_cell(session: &mut DoocomSession, forward: bool) -> bool {
    guard(false, || session.session.step_cell(forward))
}

/// 화면에 보이는 쪽을 알린다. 머리말처럼 쪽마다 되풀이하는 글에 들어갈 때 여기서 가장 가까운 쪽에 커서를 보인다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_look_at(session: &mut DoocomSession, page: usize) {
    guard((), || session.session.look_at(page));
}

/// 쪽 위의 한 점을 두 번 눌렀을 때, 거기 머리말·꼬리말·바탕쪽의 글이 있으면 그 안에 커서를 두고 참을 준다. 배포용 문서면 거짓이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_enter_repeated(session: &mut DoocomSession, page: usize, x: f64, y: f64) -> bool {
    guard(false, || session.session.enter_repeated(page, x * 100.0, y * 100.0))
}

/// 머리말·꼬리말·바탕쪽에서 본문의 있던 자리로 나온다. 본문에 있었으면 거짓이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_leave_repeated(session: &mut DoocomSession) -> bool {
    guard(false, || session.session.leave_repeated())
}

/// 낱말이나 줄을 지우는 글쇠가 커서를 옮기며 고른 글을 지운다. 그 사이에 달린 떠 있는 개체는 남긴다. 성공이면 null, 실패면 이유
#[unsafe(no_mangle)]
pub extern "C" fn doocom_delete_passed(session: &mut DoocomSession) -> *mut c_char {
    error_text(guard(internal(), || {
        session.session.delete_passed().map_err(|error| error.to_string())
    }))
}

/// 고른 글 없이 글자 모양을 바꾼다. 커서를 옮기기 전에 이어서 치는 글이 이 모양을 갖는다. `set`은 `char.format`의 `set`과 같은 JSON이다. 성공이면 null, 실패면 이유
///
/// # Safety
/// `set`은 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_set_typing_format(session: &mut DoocomSession, set: *const c_char) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let set = unsafe { take(set) };
    error_text(guard(internal(), || {
        let set = serde_json::from_str(set?.unwrap_or_default()).map_err(|error| error.to_string())?;
        session
            .session
            .set_typing_format(set)
            .map_err(|error| error.to_string())
    }))
}

/// 쪽 위의 한 점을 눌러 그림이나 도형을 고른다. 글상자는 테두리를 눌러야 고른다. 고른 것이 없으면 거짓이고, 그때는 `doocom_move_to_point`로 커서를 옮긴다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_select_object_at(session: &mut DoocomSession, page: usize, x: f64, y: f64) -> bool {
    guard(false, || session.session.select_object_at(page, x * 100.0, y * 100.0))
}

/// F5. 셀 블록이 없으면 커서가 있는 칸을 고르고, 이미 있으면 표 전체로 넓힌다. 표 안이 아니면 거짓이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_select_block(session: &mut DoocomSession) -> bool {
    guard(false, || session.session.select_block())
}

/// 셀 블록을 옆 칸으로 옮긴다. `extend`면 처음 고른 칸을 두고 늘린다. 셀 블록이 없거나 그쪽에 칸이 없으면 거짓이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_move_cells(session: &mut DoocomSession, motion: DoocomMotion, extend: bool) -> bool {
    guard(false, || session.session.move_cells(motion.into(), extend))
}

/// 표의 칸들을 고른다. `cells`는 `r1c1:r2c3` 꼴이고, null이면 표 전체다. 성공이면 null, 실패면 이유
///
/// # Safety
/// `table`은 0으로 끝나는 문자열, `cells`는 0으로 끝나는 문자열이거나 null이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_select_cells(
    session: &mut DoocomSession,
    table: *const c_char,
    cells: *const c_char,
) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let (table, cells) = unsafe { (take(table), take(cells)) };
    error_text(guard(internal(), || {
        let table =
            ObjectAddress::try_from(table?.unwrap_or_default().to_owned()).map_err(|error| error.to_string())?;
        let cells = cells?.map(|own| CellRange::try_from(own.to_owned())).transpose()?;
        session
            .session
            .select_cells(&table, cells)
            .map_err(|error| error.to_string())
    }))
}
