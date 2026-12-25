//! 앱이 복구본을 쓰고 되살리는 차례 그대로 부른다.

#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, clippy::undocumented_unsafe_blocks)]

use doocom_ffi::*;
use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString, c_char},
    path::Path,
    ptr::{null, null_mut},
};

fn taken(text: *mut c_char) -> String {
    let out = unsafe { CStr::from_ptr(text) }.to_str().unwrap().to_owned();
    unsafe { doocom_string_free(text) };
    out
}

fn c(path: &Path) -> CString {
    CString::new(path.to_str().unwrap()).unwrap()
}

fn json(text: *mut c_char) -> Value {
    serde_json::from_str(&taken(text)).unwrap()
}

/// 세션에서 떼어 낸 것을 다른 스레드로 옮긴다.
struct Moved(*mut DoocomSnapshot);
unsafe impl Send for Moved {}

#[test]
fn 다른_스레드에서_쓴_사본을_암호와_함께_되살려_원본에_저장한다() {
    let folder = tempfile::tempdir().unwrap();
    let (original, copy) = (c(&folder.path().join("a.hwpx")), c(&folder.path().join("사본")));
    std::fs::copy("../../tests/fixtures/locked.hwpx", original.to_str().unwrap()).unwrap();
    let password = c"abc123";
    unsafe {
        let session = &mut *doocom_open(original.as_ptr(), password.as_ptr(), null_mut(), null_mut());
        assert!(doocom_type_text(session, c"!".as_ptr(), 0.0).is_null());
        let edited = taken(doocom_paragraph_text(session));
        let summary = json(doocom_query(session, c"summary".as_ptr(), null()));

        let snapshot = Moved(doocom_snapshot(session));
        assert!(!snapshot.0.is_null());
        // 쓰기 전에 문서를 닫아도 된다.
        doocom_close(session);
        let answer = std::thread::spawn({
            let copy = copy.clone();
            move || {
                let own = snapshot;
                let answer = taken(doocom_snapshot_write(&*own.0, copy.as_ptr()));
                doocom_snapshot_free(own.0);
                answer
            }
        });
        let answer: Value = serde_json::from_str(&answer.join().unwrap()).unwrap();
        assert_eq!(answer, json!({ "rev": summary["rev"], "lost": [] }));
        let revision = CString::new(answer["rev"].as_str().unwrap()).unwrap();

        let mut locked = false;
        let recover = |password: *const c_char, locked: *mut bool| {
            doocom_recover(
                copy.as_ptr(),
                password,
                original.as_ptr(),
                revision.as_ptr(),
                null_mut(),
                locked,
            )
        };
        assert!(recover(null(), &raw mut locked).is_null() && locked);
        let again = &mut *recover(password.as_ptr(), null_mut());
        assert_eq!(json(doocom_state(again))["modified"], true);
        assert!(doocom_save(again, null(), false, null_mut()) == DoocomSaved::Saved);
        assert_eq!(json(doocom_state(again))["modified"], false);
        doocom_close(again);
        let saved = &mut *doocom_open(original.as_ptr(), password.as_ptr(), null_mut(), null_mut());
        assert_eq!(taken(doocom_paragraph_text(saved)), edited);
        doocom_close(saved);
    }
}

#[test]
fn 쪽_하나를_정한_해상도의_png로_내보낸다() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.png");
    unsafe {
        let session = &mut *doocom_open(
            c"../../tests/fixtures/typing.hwpx".as_ptr(),
            null(),
            null_mut(),
            null_mut(),
        );
        let printed = &mut *doocom_printed(session);
        // 떼어 낸 쪽들은 문서를 닫은 뒤에도 쓴다.
        doocom_close(session);
        assert!(doocom_printed_png(printed, 0, 144.0, c(&file).as_ptr()).is_null());
        let bytes = std::fs::read(&file).unwrap();
        // PNG의 너비와 높이는 16번째 바이트부터 네 바이트씩이다. make.py의 용지 595.28×841.86pt의 두 배다.
        let size = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!((size(16), size(20)), (1191, 1684));
        let missing = taken(doocom_printed_png(printed, 1, 144.0, c(&file).as_ptr()));
        assert!(missing.contains("1쪽까지"), "{missing}");
        doocom_printed_free(printed);
    }
}
