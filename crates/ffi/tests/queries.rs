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

    fn run(&mut self, ops: &Value) -> Value {
        let ops = CString::new(ops.to_string()).unwrap();
        serde_json::from_str(&taken(unsafe {
            doocom_run(self.session(), ops.as_ptr(), std::ptr::null())
        }))
        .unwrap()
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

/// 여백의 번호와 상태줄은 한 셈이다. 표의 칸과 각주의 줄은 본문의 번호를 밀지 않는다.
#[test]
fn 줄_번호는_본문의_줄만_세고_상태줄과_같다() {
    let mut opened = Opened::new();
    let line = |opened: &mut Opened, at: &str| {
        assert_eq!(opened.select(at, at), None, "{at}");
        opened.ask("place", &json!({}))["line"].as_u64().unwrap()
    };
    let numbers = |opened: &mut Opened| -> Vec<u64> {
        let own = opened.ask("line_numbers", &json!({ "page": 0 }));
        own.as_array()
            .unwrap()
            .iter()
            .map(|own| own["number"].as_u64().unwrap())
            .collect()
    };
    let before = numbers(&mut opened);
    assert_eq!(before, (1..=before.len() as u64).collect::<Vec<_>>());
    let after = line(&mut opened, "s1/p4@0");
    let made = opened.run(&json!([
        { "do": "table.create", "with": { "at": "s1/p3", "rows": 2, "columns": 2, "text": [["가\n나\n다", ""], ["", ""]] } },
        { "do": "note.insert", "with": { "at": "s1/p1", "kind": "footnote", "text": "각주" } }
    ]));
    assert!(made["error"].is_null(), "{made}");
    // 표는 새로 생긴 4번 문단에 놓인다. 칸에 몇 줄이 들었든 본문에서는 한 줄이다.
    assert_eq!(line(&mut opened, "s1/p5@0"), after + 1);
    assert_eq!(numbers(&mut opened).len(), before.len() + 1);
    assert_eq!(line(&mut opened, "s1/p4/t1/r1c1/p3@0"), 3);
    assert_eq!(line(&mut opened, "s1/p4/t1/r2c1/p1@0"), 1);
    assert_eq!(line(&mut opened, "s1/p1/n1/p1@0"), 1);
}

#[test]
fn 단이_둘이면_번호를_이어_세고_단마다_왼쪽에_둔다() {
    let mut opened = Opened::new();
    let text = vec!["줄"; 60].join("\n");
    let made = opened.run(&json!([
        { "do": "column.format", "with": { "at": "s1/p1", "set": { "count": 2 } } },
        { "do": "text.insert", "with": { "at": "s1/p6", "text": text } }
    ]));
    assert!(made["error"].is_null(), "{made}");
    let own = opened.ask("line_numbers", &json!({ "page": 0 }));
    let own = own.as_array().unwrap();
    assert!(own.iter().enumerate().all(|(index, own)| own["number"] == index + 1));
    let left = |own: &Value| own["left"].as_f64().unwrap();
    let turn = own.iter().position(|line| left(line) > left(&own[0])).unwrap();
    // 둘째 단의 첫 줄은 첫 단의 마지막 줄에 이어지고, 그 앞의 빈 폭은 단 사이다.
    assert!(own[turn]["baseline"].as_f64().unwrap() < own[turn - 1]["baseline"].as_f64().unwrap());
    assert!(own[turn]["room"].as_f64().unwrap() < own[0]["room"].as_f64().unwrap());
    assert!(
        (left(&own[0]) - own[0]["room"].as_f64().unwrap()).abs() < 0.01,
        "첫 단의 앞은 종이의 끝까지 비었다"
    );
    // 상태줄도 단을 넘어 이어 말한다. 넣은 문단은 저마다 한 줄이다.
    let mut told = vec![];
    for at in 7..=60 {
        let address = format!("s1/p{at}@0");
        assert_eq!(opened.select(&address, &address), None);
        told.push(opened.ask("place", &json!({}))["line"].as_u64().unwrap() as usize);
    }
    let same_page = told
        .windows(2)
        .position(|own| own[1] < own[0])
        .map_or(told.len(), |at| at + 1);
    let told = &told[..same_page];
    assert!(told.windows(2).all(|own| own[1] == own[0] + 1), "{told:?}");
    assert!(told.contains(&turn) && told.contains(&(turn + 1)), "{turn} {told:?}");
}

/// 쪽을 넘긴 칸의 줄은 칸의 처음부터 센다.
#[test]
fn 이어진_칸의_줄은_앞쪽에서_이어_센다() {
    let mut opened = Opened::new();
    let text = vec!["줄"; 100].join("\n");
    let made = opened.run(&json!([
        { "do": "table.create", "with": { "at": "s1/p6", "rows": 1, "columns": 1, "text": [[text]] } }
    ]));
    let table = made["changed_tables"][0]
        .as_str()
        .map_or("s1/p7/t1".to_owned(), str::to_owned);
    for paragraph in [1, 50, 99, 100] {
        let at = format!("{table}/r1c1/p{paragraph}@0");
        assert_eq!(opened.select(&at, &at), None, "{made}");
        assert_eq!(opened.ask("place", &json!({}))["line"], paragraph);
    }
}

/// 위는 넓은 단 사이, 아래는 좁은 단 사이다. 빈 폭은 나란히 놓인 단에서만 잰다.
#[test]
fn 한_쪽에서_단이_바뀌면_나란한_단에서_빈_폭을_잰다() {
    let mut opened = Opened::new();
    let text = vec!["줄"; 24].join("\n");
    // 뒤에서부터 넣어 앞의 주소가 밀리지 않게 한다. 단마다 글이 있게 나눈다.
    for own in [
        json!({ "do": "text.insert", "with": { "at": "s1/p6", "text": text } }),
        json!({ "do": "column.break", "with": { "at": "s1/p20" } }),
        json!({ "do": "column.format", "with": { "at": "s1/p12", "set": { "count": 2, "gap": "30mm" } } }),
        json!({ "do": "column.break", "with": { "at": "s1/p9" } }),
        json!({ "do": "column.format", "with": { "at": "s1/p1", "set": { "count": 2, "gap": "5mm" } } }),
    ] {
        let made = opened.run(&json!([own]));
        assert!(made["error"].is_null(), "{own} {made}");
    }
    let own = opened.ask("line_numbers", &json!({ "page": 0 }));
    let rooms: Vec<f64> = own
        .as_array()
        .unwrap()
        .iter()
        .map(|own| own["room"].as_f64().unwrap())
        .collect();
    let near = |millimeters: f64| rooms.iter().any(|own| (own - millimeters * 72.0 / 25.4).abs() < 1.0);
    assert!(near(5.0) && near(30.0), "{rooms:?}");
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
    let count = unsafe { doocom_selection_rects(opened.session(), false, 0, usize::MAX, &raw mut place, 1) };
    let areas = opened.ask("areas", &json!({ "from": "s1/p3@0", "to": "s1/p3@2" }));
    assert_eq!((count, areas.as_array().unwrap().len()), (1, 1));
    assert_eq!(areas[0]["x"], place.rect.x);
    assert_eq!(areas[0]["width"], place.rect.width);
}

#[test]
fn 칸_안의_글도_덮는_네모를_준다() {
    let mut opened = Opened::new();
    let made = opened.run(&json!([{ "do": "table.create", "as": "t", "with": { "at": "s1/p3", "rows": 2, "columns": 2, "text": [["구분", "비고"], ["", ""]] } }]));
    assert!(made.get("error").is_none(), "{made}");
    let table = opened.ask("context", &json!({}))["table"].as_str().unwrap().to_owned();
    let between = json!({ "from": format!("{table}/r1c2/p1@0"), "to": format!("{table}/r1c2/p1@2") });
    let areas = opened.ask("areas", &between);
    // 10pt 한글 두 자
    assert_eq!(areas.as_array().map(Vec::len), Some(1), "{areas}");
    assert!((areas[0]["width"].as_f64().unwrap() - 20.0).abs() < 1.0, "{areas}");
}

#[test]
fn 모르는_물음에는_있는_물음을_말한다() {
    let mut opened = Opened::new();
    let answer = opened.ask("no-such-thing", &json!({}));
    assert!(answer["error"].as_str().unwrap().contains("geometry"));
}

#[test]
fn 묶어_부른_명령은_한_번에_되돌려지고_하나라도_틀리면_그대로다() {
    let mut opened = Opened::new();
    let bold = json!({ "do": "char.format", "with": { "from": "s1/p3@0", "to": "s1/p3@3", "set": { "bold": true } } });
    let center =
        json!({ "do": "para.format", "with": { "from": "s1/p3", "to": "s1/p3", "set": { "alignment": "center" } } });
    assert!(opened.run(&json!([bold, center])).get("error").is_none());
    opened.select("s1/p3@0", "s1/p3@3");
    let set = |opened: &mut Opened, name: &str| {
        opened.ask("properties", &json!({ "command": name }))["params"]["set"].clone()
    };
    assert_eq!(set(&mut opened, "char.format")["bold"], true);
    assert_eq!(set(&mut opened, "para.format")["alignment"], "center");
    assert!(doocom_undo(opened.session()));
    // 되돌리면 고른 곳도 명령 전으로 돌아간다.
    opened.select("s1/p3@0", "s1/p3@3");
    assert_eq!(set(&mut opened, "char.format")["bold"], false);
    assert_eq!(set(&mut opened, "para.format")["alignment"], "justify");
    let wrong = json!({ "do": "cell.merge", "with": { "table": "s1/p3/t1", "cells": "r1c1:r1c2" } });
    let why = opened.run(&json!([bold, wrong]));
    assert!(why["error"].as_str().unwrap().contains("2번째"), "{why}");
    assert_eq!(set(&mut opened, "char.format")["bold"], false);
}

#[test]
fn 고른_글이_없으면_이어_치는_글이_새_모양을_갖는다() {
    let mut opened = Opened::new();
    opened.select("s1/p3@3", "s1/p3@3");
    assert!(unsafe { doocom_set_typing_format(opened.session(), c"{\"bold\": true}".as_ptr()) }.is_null());
    assert!(unsafe { doocom_type_text(opened.session(), c"새".as_ptr(), 0.0) }.is_null());
    opened.select("s1/p3@3", "s1/p3@4");
    assert_eq!(
        opened.ask("properties", &json!({ "command": "char.format" }))["params"]["set"]["bold"],
        true
    );
    opened.select("s1/p3@0", "s1/p3@3");
    assert_eq!(
        opened.ask("properties", &json!({ "command": "char.format" }))["params"]["set"]["bold"],
        false
    );
    assert!(taken(unsafe { doocom_set_typing_format(opened.session(), c"{\"size\": 3}".as_ptr()) }).len() > 5);
}

#[test]
fn 칸을_고르면_칸의_네모를_준다() {
    let mut opened = Opened::new();
    let made = opened
        .run(&json!([{ "do": "table.create", "as": "t", "with": { "at": "s1/p3", "rows": 2, "columns": 3, "width": "90mm" } }]));
    assert!(made.get("error").is_none(), "{made}");
    assert!(doocom_select_block(opened.session()), "새 표의 첫 칸에 커서가 있다");
    let around = opened.ask("context", &json!({}));
    assert_eq!(around["cells"], json!([1, 1]));
    assert!(doocom_move_cells(opened.session(), DoocomMotion::Right, true));
    let table = CString::new(around["table"].as_str().unwrap()).unwrap();
    let mut places = [DoocomPlace::default(); 8];
    let mut areas = |opened: &mut Opened| unsafe {
        doocom_selection_rects(opened.session(), false, 0, usize::MAX, places.as_mut_ptr(), 8)
    };
    assert_eq!(areas(&mut opened), 2);
    assert!(unsafe { doocom_select_cells(opened.session(), table.as_ptr(), c"r1c1:r2c2".as_ptr()) }.is_null());
    assert_eq!(areas(&mut opened), 4);
    assert!(doocom_has_selection(opened.session()));
    let elsewhere = unsafe { doocom_selection_rects(opened.session(), false, 1, usize::MAX, std::ptr::null_mut(), 0) };
    assert_eq!(elsewhere, 0, "표는 첫 쪽에만 있다");
    // 90mm를 셋으로 나눈 30mm는 85.04pt다.
    assert!((places[0].rect.width - 85.04).abs() < 0.02, "{}", places[0].rect.width);
    assert!(taken(unsafe { doocom_select_cells(opened.session(), table.as_ptr(), c"r9c9".as_ptr()) }).len() > 5);
}

#[test]
fn 누른_그림을_고르고_글을_누르면_고르지_않는다() {
    let mut opened = Opened::new();
    let shape = json!({ "at": "s1/p4", "kind": "rectangle", "width": "100pt", "height": "50pt", "as_character": true });
    assert!(
        opened
            .run(&json!([{ "do": "shape.insert", "with": shape }]))
            .get("error")
            .is_none()
    );
    let place = opened.ask("geometry", &json!({ "page": 0 }))["objects"][0].clone();
    let (x, y) = (place["x"].as_f64().unwrap(), place["y"].as_f64().unwrap());
    assert!(doocom_select_object_at(opened.session(), 0, x + 20.0, y + 20.0));
    assert_eq!(opened.ask("context", &json!({}))["object"]["kind"], "rectangle");
    assert!(!doocom_select_object_at(opened.session(), 0, x + 20.0, 1.0));
}

#[test]
fn 새_문서를_만들어_형식을_골라_저장한다() {
    let folder = tempfile::tempdir().unwrap();
    for (format, name) in [(c"hwpx", "a.hwpx"), (c"hwp", "b.hwp"), (c"hwpx", "c.hwp")] {
        let session = unsafe { doocom_new(format.as_ptr(), std::ptr::null(), std::ptr::null_mut()) };
        assert!(!session.is_null());
        let own = unsafe { &mut *session };
        assert!(unsafe { doocom_type_text(own, c"새 글".as_ptr(), 0.0) }.is_null());
        let path = CString::new(folder.path().join(name).to_str().unwrap()).unwrap();
        assert!(unsafe { doocom_save(own, path.as_ptr(), false, std::ptr::null_mut()) } == DoocomSaved::Saved);
        unsafe { doocom_close(session) };
        let opened = unsafe {
            doocom_open(
                path.as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        assert_eq!(
            taken(doocom_paragraph_text(unsafe { &mut *opened })).trim_matches('\u{FFFC}'),
            "새 글",
            "{name}"
        );
        unsafe { doocom_close(opened) };
    }
    let mut why = std::ptr::null_mut();
    assert!(unsafe { doocom_new(c"doc".as_ptr(), std::ptr::null(), &raw mut why) }.is_null());
    assert!(taken(why).contains("hwpx"));
}

#[test]
fn 템플릿으로_시작한_문서는_고치지_않은_것이고_채울_곳을_답한다() {
    let list: Value = serde_json::from_str(&taken(doocom_templates())).unwrap();
    let list = list.as_array().unwrap();
    assert_eq!(list.len(), 5);
    for own in list {
        let key = own["key"].as_str().unwrap();
        for word in ["name", "about", "parts", "group"] {
            assert!(!own[word].as_str().unwrap().is_empty(), "{key} {word}");
        }
        let given = CString::new(key).unwrap();
        let session = unsafe { doocom_new(c"hwpx".as_ptr(), given.as_ptr(), std::ptr::null_mut()) };
        let mut own = Opened {
            session,
            folder: tempfile::tempdir().unwrap(),
        };
        let state: Value = serde_json::from_str(&taken(doocom_state(own.session()))).unwrap();
        assert!(state["modified"] == false && state["can_undo"] == false, "{state}");
        let left = own.ask("unfilled", &json!({}));
        assert_eq!(left["template"], key);
        assert!(!left["places"].as_array().unwrap().is_empty());
    }
    assert_eq!(Opened::new().ask("unfilled", &json!({})), Value::Null);
    let mut why = std::ptr::null_mut();
    assert!(unsafe { doocom_new(c"hwpx".as_ptr(), c"없는 것".as_ptr(), &raw mut why) }.is_null());
    assert!(taken(why).contains("없는 것"));
}

#[test]
fn 글만_내보낼_때_빠지는_것이_있으면_먼저_말한다() {
    let mut opened = Opened::new();
    let shape = json!({ "at": "s1/p4", "kind": "rectangle", "width": "100pt", "height": "50pt" });
    opened.run(&json!([{ "do": "shape.insert", "with": shape }]));
    let path = opened.folder.path().join("a.md");
    let name = CString::new(path.to_str().unwrap()).unwrap();
    let mut why = std::ptr::null_mut();
    assert!(
        unsafe { doocom_export_text(opened.session(), name.as_ptr(), true, false, &raw mut why) }
            == DoocomSaved::WouldLose
    );
    assert!(!taken(why).is_empty() && !path.exists());
    assert!(
        unsafe { doocom_export_text(opened.session(), name.as_ptr(), true, true, &raw mut why) } == DoocomSaved::Saved
    );
    assert!(std::fs::read_to_string(path).unwrap().contains("라마바"));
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

#[test]
fn 다음_찾기는_끝에서_처음으로_돌아간다() {
    let mut opened = Opened::new();
    opened.select("s1/p1@0", "s1/p1@0");
    let mut found = false;
    let mut from = vec![];
    for backward in [false, false, false, true] {
        let why =
            unsafe { doocom_find_next(opened.session(), c"{\"text\": \"문단\"}".as_ptr(), backward, &mut found) };
        assert!(why.is_null() && found);
        from.push(opened.ask("place", &json!({}))["from"].as_str().unwrap().to_owned());
    }
    // make.py의 긴 문단 둘에 한 번씩 있다.
    assert_eq!(from, ["s1/p2@34", "s1/p6@34", "s1/p2@34", "s1/p6@34"]);
    let wrong = unsafe {
        doocom_find_next(
            opened.session(),
            c"{\"text\": \"(\", \"regex\": true}".as_ptr(),
            false,
            &mut found,
        )
    };
    assert!(!taken(wrong).is_empty());
}

#[test]
fn 글자_수는_표와_주석의_글까지_센다() {
    let mut own = Opened::new();
    let count = |own: &mut Opened| {
        let state: Value = serde_json::from_str(&taken(doocom_state(own.session()))).unwrap();
        state["characters"].as_u64().unwrap()
    };
    let before = count(&mut own);
    let made = own.run(&json!([
        { "do": "table.create", "as": "t", "with": { "at": "s1/p4", "rows": 1, "columns": 2 } },
        { "do": "text.insert", "with": { "at": "$t/r1c2/p1", "text": "라마바사" } }
    ]));
    assert_eq!(made["error"], Value::Null);
    // 상태줄과 문서 정보가 같은 문서를 다르게 세면 안 된다.
    assert_eq!(count(&mut own), before + 4);
    assert_eq!(own.ask("statistics", &json!({}))["characters"], before + 4);
}

#[test]
fn 고칠_수_있는_문서인지_말한다() {
    let mut own = Opened::new();
    let state: Value = serde_json::from_str(&taken(doocom_state(own.session()))).unwrap();
    assert_eq!(state["editable"], true);
}

#[test]
fn 글자를_그릴_글꼴의_이름을_말한다() {
    let mut own = Opened::new();
    let mut name =
        |font: &str, text: &str| own.ask("drawn_font", &json!({ "name": font, "text": text }))["name"].clone();
    // 두 글꼴은 macOS에 늘 있고, 없는 명조와 고딕은 저마다 이것으로 그린다(`doocom-fonts`의 시험).
    assert_eq!(name("없는 명조", "가"), "AppleMyungjo");
    assert!(
        name("없는 고딕", "가")
            .as_str()
            .unwrap()
            .starts_with("AppleSDGothicNeo")
    );
    assert_eq!(name("Helvetica", "A"), "Helvetica");
}

#[test]
fn 머리말_안의_자리와_보이는_쪽의_글을_준다() {
    let mut opened = Opened::new();
    opened.run(&json!([{ "do": "page.header", "with": { "at": "s1/p1", "text": "머리말의 글" } }, { "do": "page.break", "with": { "at": "s1/p3" } }]));
    let every = opened.ask("text", &json!({}));
    let every = every["paragraphs"].as_array().unwrap().clone();
    let header = every.iter().find(|own| own["text"] == "머리말의 글").unwrap()["at"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(opened.select(&format!("{header}@0"), &format!("{header}@0")), None);
    let areas = opened.ask(
        "areas",
        &json!({ "from": format!("{header}@0"), "to": format!("{header}@3") }),
    );
    assert_eq!(
        areas.as_array().map(Vec::len),
        Some(1),
        "머리말의 줄을 보지 않는다: {areas}"
    );
    // 머리말을 고치는 동안에도 본문의 자리는 그대로 답한다.
    let body = opened.ask("areas", &json!({ "from": "s1/p3@0", "to": "s1/p3@2" }));
    assert_eq!((body.as_array().map(Vec::len), &body[0]["page"]), (Some(1), &json!(1)));

    // 그 쪽에 줄이 놓인 문단만, 문서에 나오는 차례로. 고치는 중인 머리말도 든다.
    let texts = |own: &Value| -> Vec<String> {
        let own = own.as_array().unwrap().iter();
        own.map(|own| own["at"].as_str().unwrap().to_owned()).collect()
    };
    let first = opened.ask("text_on", &json!({ "pages": [0, 0] }));
    assert_eq!(texts(&first), ["s1/p1", &header, "s1/p2"]);
    assert_eq!(
        (&first[1]["text"], &first[1]["page"]),
        (&json!("머리말의 글"), &json!(1))
    );
    assert_eq!(opened.select("s1/p3@0", "s1/p3@0"), None);
    let second = opened.ask("text_on", &json!({ "pages": [1, 1] }));
    assert_eq!(texts(&second)[0], "s1/p3");
    let bodies: Vec<_> = every
        .iter()
        .filter(|own| !own["at"].as_str().unwrap().contains("/h"))
        .cloned()
        .collect();
    let both = opened.ask("text_on", &json!({ "pages": [0, 99] }));
    assert_eq!(both, json!(bodies), "모든 쪽을 물으면 `text`와 같은 글이다");
}

#[test]
fn 되돌릴_일의_이름과_바뀐_곳을_묻는다() {
    let mut opened = Opened::new();
    let names = |opened: &mut Opened| {
        let state: Value = serde_json::from_str(&taken(doocom_state(opened.session()))).unwrap();
        (state["undo_name"].clone(), state["redo_name"].clone())
    };
    assert_eq!(names(&mut opened), (Value::Null, Value::Null));
    let ops = json!([{ "do": "char.format", "with": { "from": "s1/p3", "to": "s1/p3", "set": { "bold": true } } }]);
    let (ops, name) = (CString::new(ops.to_string()).unwrap(), CString::new("진하게").unwrap());
    let answer = taken(unsafe { doocom_run(opened.session(), ops.as_ptr(), name.as_ptr()) });
    assert!(!answer.contains("error"), "{answer}");
    assert_eq!(names(&mut opened), (json!("진하게"), Value::Null));
    assert_eq!(opened.ask("touched", &json!({ "pages": [0, 0] })), json!([]));
    assert!(doocom_undo(opened.session()));
    assert_eq!(names(&mut opened), (Value::Null, json!("진하게")));
    // 셋째 문단의 줄이 놓인 네모가 첫 쪽에 있다.
    let touched = opened.ask("touched", &json!({ "pages": [0, 0] }));
    assert!(
        touched[0]["page"] == 0 && touched[0]["width"].as_f64().unwrap() > 0.0,
        "{touched}"
    );
}

#[test]
fn 입혀_보고_받거나_그만둔다() {
    let mut opened = Opened::new();
    opened.select("s1/p3@0", "s1/p3@3");
    let bold =
        json!([{ "do": "char.format", "with": { "from": "s1/p3@0", "to": "s1/p3@3", "set": { "bold": true } } }]);
    let ops = CString::new(bold.to_string()).unwrap();
    let is_bold = |opened: &mut Opened| {
        opened.ask("properties", &json!({ "command": "char.format" }))["params"]["set"]["bold"].clone()
    };
    let name = CString::new("글자 모양").unwrap();
    for stays in [false, true] {
        assert!(unsafe { doocom_trial_begin(opened.session(), name.as_ptr()) });
        let answer = taken(unsafe { doocom_trial_run(opened.session(), ops.as_ptr()) });
        assert!(!answer.contains("error"), "{answer}");
        assert_eq!(is_bold(&mut opened), true);
        assert!(
            opened.run(&bold)["error"].is_string(),
            "끝낼 때까지 다른 편집은 받지 않는다"
        );
        assert_eq!(doocom_trial_end(opened.session(), stays), stays);
        assert_eq!(is_bold(&mut opened), stays);
    }
    assert!(doocom_undo(opened.session()));
    assert_eq!(is_bold(&mut opened), false);
}

/// 보고서는 앞의 토막 50개만 적지만, 종이의 줄이 가리키는 토막은 모두 표시에 있다.
#[test]
fn 바뀐_줄과_토막의_꼴은_보고서와_표시가_같다() {
    let mut opened = Opened::new();
    let words = |last: &str| {
        (0..70)
            .map(|own| format!("가{own} 나{last}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    opened.run(&json!([{ "do": "text.rewrite", "with": { "at": "s1/p3", "text": words("다") } }]));
    let state: Value = serde_json::from_str(&taken(doocom_state(opened.session()))).unwrap();
    let now = state["history"]
        .as_array()
        .map_or(1, |own| own.last().unwrap()["id"].as_u64().unwrap());
    assert!(doocom_compare(opened.session(), now, false), "{state}");
    opened.run(&json!([{ "do": "text.rewrite", "with": { "at": "s1/p3", "text": words("라") } }]));
    let spot = opened.ask("comparison", &json!({}))["spots"][0].clone();
    assert_eq!(
        (spot["changes"].as_array().unwrap().len(), &spot["change_count"]),
        (50, &json!(70))
    );
    let first = &spot["changes"][0];
    assert_eq!(
        (&first["before"], &first["after"], &first["is_cut"]),
        (&json!("나다"), &json!("나라"), &json!(false))
    );
    assert!(first["at"].as_str().unwrap().starts_with("s1/p3@"), "{first}");
    let marks = opened.ask("comparison_marks", &json!({ "pages": [0, 9] }));
    let rows = marks[0]["rows"].as_array().unwrap();
    let mut told: Vec<u64> = rows
        .iter()
        .flat_map(|own| own["changes"].as_array().unwrap())
        .map(|own| own.as_u64().unwrap())
        .collect();
    told.dedup();
    assert_eq!(told, (0..70).collect::<Vec<_>>());
    assert!(
        rows.iter()
            .all(|own| own["written"] == true && own["at"].as_array().unwrap().len() == 5),
        "{marks}"
    );
    let last = marks[0]["changes"].as_array().unwrap().last().unwrap().clone();
    assert_eq!((&last["index"], &last["change"]["after"]), (&json!(69), &json!("나라")));
    assert_eq!(marks[0]["gone"], json!([]));
}
