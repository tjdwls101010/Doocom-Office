use crate::{
    boundary::{error_text, guard, take},
    session::DoocomSession,
};
use doocom_engine::Motion;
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
    Err("내부 오류가 났다".into())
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

/// 커서가 있는 문단의 `start`에서 `end`까지(UTF-16)를 바꿔 친다. 입력기가 방금 넣은 글자를 고쳐 넣을 때 쓴다. 이어서 친 것으로 보아 한 번에 되돌려진다. 성공이면 null, 실패면 이유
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
) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let text = unsafe { take(text) };
    error_text(guard(internal(), || {
        let text = text?.unwrap_or_default();
        let result = session.session.type_over(start..end, text, since_launch(seconds));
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

/// 선택한 글이나 커서 옆의 한 글자를 지운다. 성공이면 null, 실패면 이유
#[unsafe(no_mangle)]
pub extern "C" fn doocom_delete(session: &mut DoocomSession, forward: bool) -> *mut c_char {
    error_text(guard(internal(), || {
        let session = &mut session.session;
        let result = if forward {
            session.delete_forward()
        } else {
            session.delete_backward()
        };
        result.map_err(|error| error.to_string())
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
        session.session.move_to(
            Position {
                path: path.clone(),
                offset: start,
            },
            false,
        );
        session.session.move_to(Position { path, offset: end }, true);
    });
}
