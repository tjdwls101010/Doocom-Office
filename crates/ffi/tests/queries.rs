//! 화면이 묻는 것. 기대값은 `tests/fixtures/make.py`가 만든 문서의 글과 용지에서 온다.

#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, clippy::undocumented_unsafe_blocks)]

use doocom_ffi::*;
use serde_json::{Value, json};
use std::ffi::{CStr, CString, c_char};

struct Opened {
    session: *mut DoocomSession,
    folder: tempfile::TempDir,
}

impl Opened {
    fn new() -> Opened {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.hwpx");
        std::fs::copy("../../tests/fixtures/typing.hwpx", &path).unwrap();
        let name = CString::new(path.to_str().unwrap()).unwrap();
        let session = unsafe {
            doocom_open(
                name.as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        assert!(!session.is_null());
        Opened { session, folder }
    }

    fn session(&mut self) -> &mut DoocomSession {
        unsafe { &mut *self.session }
    }

    fn ask(&mut self, name: &str, params: &Value) -> Value {
        let (name, params) = (CString::new(name).unwrap(), CString::new(params.to_string()).unwrap());
        let answer = unsafe { doocom_query(self.session(), name.as_ptr(), params.as_ptr()) };
        serde_json::from_str(&taken(answer)).unwrap()
    }

    fn select(&mut self, from: &str, to: &str) -> Option<String> {
        let (from, to) = (CString::new(from).unwrap(), CString::new(to).unwrap());
        let error = unsafe { doocom_select(self.session(), from.as_ptr(), to.as_ptr()) };
        (!error.is_null()).then(|| taken(error))
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        unsafe { doocom_close(self.session) };
    }
}

fn taken(text: *mut c_char) -> String {
    let out = unsafe { CStr::from_ptr(text) }.to_str().unwrap().to_owned();
    unsafe { doocom_string_free(text) };
    out
}

#[test]
fn 등록된_명령의_이름과_인자를_모두_준다() {
    let commands: Value = serde_json::from_str(&taken(doocom_commands())).unwrap();
    let insert = commands
        .as_array()
        .unwrap()
        .iter()
        .find(|own| own["id"] == "text.insert")
        .unwrap();
    assert_eq!(insert["title"], "글 넣기");
    assert!(insert["schema"]["properties"]["at"].is_object());
}

#[test]
fn 주소로_고르면_커서의_자리를_같은_주소로_말한다() {
    let mut opened = Opened::new();
    assert_eq!(opened.select("s1/p3@1", "s1/p3@3"), None);
    let place = opened.ask("place", &json!({}));
    assert_eq!(place["from"], "s1/p3@1");
    assert_eq!(place["to"], "s1/p3@3");
    assert_eq!(place["section"], 1);
    // "라마바"의 세 글자 뒤는 넷째 칸이다.
    assert_eq!(place["column"], 4);
    // 거꾸로 골라도 처음과 끝은 문서의 차례다.
    opened.select("s1/p3@3", "s1/p3@1");
    let place = opened.ask("place", &json!({}));
    assert_eq!(
        (&place["from"], &place["to"], &place["column"]),
        (&json!("s1/p3@1"), &json!("s1/p3@3"), &json!(2))
    );
    let why = opened.select("s1/p99", "s1/p99").unwrap();
    assert!(why.contains("문단은 6개"), "{why}");
}

#[test]
fn 줄은_쪽의_위에서부터_센다() {
    let mut opened = Opened::new();
    opened.select("s1/p1@0", "s1/p1@0");
    assert_eq!(opened.ask("place", &json!({}))["line"], 1);
    opened.select("s1/p2@0", "s1/p2@0");
    assert_eq!(opened.ask("place", &json!({}))["line"], 2);
}

#[test]
fn 본문에서_찾은_문단의_주소와_글을_준다() {
    let mut opened = Opened::new();
    let found = opened.ask("text", &json!({ "query": "라마바" }));
    assert_eq!(found["paragraphs"][0]["at"], "s1/p3");
    assert_eq!(found["paragraphs"].as_array().unwrap().len(), 1);
    let first = opened.ask("text", &json!({ "limit": 2 }));
    assert_eq!(first["next"], "s1/p3");
}

#[test]
fn 용지는_포인트로_준다() {
    let mut opened = Opened::new();
    let paper = opened.ask("paper", &json!({ "page": 0 }));
    // make.py의 왼쪽 여백 8504는 85.04pt(30mm)다.
    assert_eq!(paper["left"], 85.04);
    assert_eq!(paper["width"], 595.28);
}

#[test]
fn 범위를_덮는_네모는_고른_네모와_같다() {
    let mut opened = Opened::new();
    opened.select("s1/p3@0", "s1/p3@2");
    let mut place = DoocomPlace::default();
    let count = unsafe { doocom_selection_rects(opened.session(), false, &raw mut place, 1) };
    let areas = opened.ask("areas", &json!({ "from": "s1/p3@0", "to": "s1/p3@2" }));
    assert_eq!((count, areas.as_array().unwrap().len()), (1, 1));
    assert_eq!(areas[0]["x"], place.rect.x);
    assert_eq!(areas[0]["width"], place.rect.width);
}

#[test]
fn 모르는_물음에는_없다고_말한다() {
    let mut opened = Opened::new();
    let answer = opened.ask("no-such-thing", &json!({}));
    assert_eq!(answer["missing"], true);
}

#[test]
fn 암호를_걸면_저장한_문서에_암호가_걸린다() {
    let mut opened = Opened::new();
    assert!(unsafe { doocom_set_password(opened.session(), c"abc123".as_ptr()) }.is_null());
    assert_eq!(opened.ask("summary", &json!({}))["protection"], "password");
    assert!(unsafe { doocom_set_password(opened.session(), std::ptr::null()) }.is_null());
    assert_eq!(opened.ask("summary", &json!({}))["protection"], Value::Null);
}

#[test]
fn pdf로_내보낸다() {
    let mut opened = Opened::new();
    let path = opened.folder.path().join("a.pdf");
    let name = CString::new(path.to_str().unwrap()).unwrap();
    assert!(unsafe { doocom_export_pdf(opened.session(), name.as_ptr()) }.is_null());
    assert!(std::fs::read(path).unwrap().starts_with(b"%PDF"));
}
