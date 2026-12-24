//! C에서 온 글은 깨져 있을 수 있다. 깨진 글을 빈 값으로 보면 부른 쪽이 뜻하지 않은 일이 일어난다.

#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, clippy::undocumented_unsafe_blocks)]

use doocom_ffi::*;
use std::ffi::{CStr, CString, c_char};

/// UTF-8이 아닌 바이트
const BROKEN: &CStr = c"/tmp/\xff.hwpx";

struct Opened {
    session: *mut DoocomSession,
    path: std::path::PathBuf,
    _folder: tempfile::TempDir,
}

impl Opened {
    fn session(&mut self) -> &mut DoocomSession {
        unsafe { &mut *self.session }
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        unsafe { doocom_close(self.session) };
    }
}

fn open() -> Opened {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.hwpx");
    std::fs::copy("../../tests/fixtures/typing.hwpx", &path).unwrap();
    let name = CString::new(path.to_str().unwrap()).unwrap();
    let mut reason = std::ptr::null_mut();
    let session = unsafe { doocom_open(name.as_ptr(), std::ptr::null(), &raw mut reason, std::ptr::null_mut()) };
    assert!(!session.is_null());
    Opened {
        session,
        path,
        _folder: folder,
    }
}

fn reason(text: *mut c_char) -> String {
    assert!(!text.is_null(), "이유를 말하지 않았다");
    let out = unsafe { CStr::from_ptr(text) }.to_str().unwrap().to_owned();
    unsafe { doocom_string_free(text) };
    out
}

fn paragraph(session: &mut DoocomSession) -> String {
    reason(doocom_paragraph_text(session))
}

#[test]
fn 깨진_경로로_저장하면_연_파일을_덮어쓰지_않고_거절한다() {
    let mut opened = open();
    let before = std::fs::read(&opened.path).unwrap();
    assert!(unsafe { doocom_type_text(opened.session(), c"!".as_ptr(), 0.0) }.is_null());
    let mut why = std::ptr::null_mut();
    let saved = unsafe { doocom_save(opened.session(), BROKEN.as_ptr(), false, &raw mut why) };
    assert!(saved == DoocomSaved::Failed);
    assert!(reason(why).contains("UTF-8"));
    assert!(std::fs::read(&opened.path).unwrap() == before);
    // null은 연 파일에 저장하라는 뜻이다.
    let saved = unsafe { doocom_save(opened.session(), std::ptr::null(), false, &raw mut why) };
    assert!(saved == DoocomSaved::Saved && std::fs::read(&opened.path).unwrap() != before);
}

#[test]
fn 깨진_글을_받으면_고른_글을_지우지_않고_이유를_말한다() {
    let mut opened = open();
    let session = opened.session();
    let before = paragraph(session);
    doocom_select_all(session);
    assert!(reason(unsafe { doocom_type_text(session, BROKEN.as_ptr(), 0.0) }).contains("UTF-8"));
    assert!(reason(unsafe { doocom_set_composing(session, BROKEN.as_ptr(), 0.0) }).contains("UTF-8"));
    doocom_move(session, DoocomMotion::DocumentStart, false);
    assert_eq!(paragraph(session), before);
}
