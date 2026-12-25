//! `run`의 스크립트: 새 문서, 앞 명령이 만든 것의 이름, 그림의 기준 폴더, 결과.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use serde_json::{Value, json};
use std::fs;

impl Folder {
    fn new_document(&self, ops: Value) -> (i32, Value) {
        let script = json!({ "ops": ops }).to_string();
        self.doocom(
            &["run", "--new", "--script", "-", "--out", "new.hwpx", "--overwrite"],
            &script,
        )
    }

    /// 컨트롤을 뺀 문단의 글을 주소와 함께
    fn found(&self, file: &str) -> Vec<(String, String)> {
        let (code, value) = self.doocom(&["inspect", file, "--part", "text"], "");
        assert_eq!(code, 0, "{value}");
        let own = value["paragraphs"].as_array().unwrap().iter();
        own.map(|own| {
            let text = own["text"].as_str().unwrap().replace('\u{FFFC}', "");
            (own["at"].as_str().unwrap().to_owned(), text)
        })
        .collect()
    }
}

fn pairs(own: &[(&str, &str)]) -> Vec<(String, String)> {
    own.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
}

fn op(id: &str, with: Value) -> Value {
    json!({ "do": id, "with": with })
}

fn named(id: &str, name: &str, with: Value) -> Value {
    json!({ "do": id, "as": name, "with": with })
}

#[test]
fn 새_문서를_이름으로_이어_가며_한_번에_만든다() {
    let f = Folder::new();
    fs::create_dir(f.path("자료")).unwrap();
    fs::write(f.path("자료/그림.png"), PNG).unwrap();
    let ops = json!([
        named(
            "text.insert",
            "body",
            json!({ "at": "s1/p1", "text": "분기 보고\n개요다.\n\n끝" })
        ),
        op(
            "style.apply",
            json!({ "from": "$body/p1", "to": "$body", "style": "개요 1" })
        ),
        named(
            "table.create",
            "표1",
            json!({ "at": "$body/p3", "rows": 3, "columns": 4, "text": [["가", "나", "다", "라"]] })
        ),
        op("text.insert", json!({ "at": "$표1/r2c3/p1", "text": "일이삼" })),
        op("text.delete", json!({ "from": "$표1/r1c4/p1", "to": "$표1/r1c4/p1" })),
        named(
            "picture.insert",
            "pic",
            json!({ "at": "$body/p4@0", "file": "그림.png" })
        ),
        op("object.resize", json!({ "object": "$pic", "width": "30mm" })),
    ]);
    fs::write(f.path("자료/s.json"), json!({ "ops": ops }).to_string()).unwrap();
    let (code, made) = f.doocom(&["run", "--new", "--script", "자료/s.json", "--out", "b.hwp"], "");
    assert_eq!(code, 0, "{made}");
    assert_eq!(
        made["names"],
        json!({ "body": "s1/p1", "표1": "s1/p3/t1", "pic": "s1/p4/o1" })
    );
    assert_eq!(made["changed_tables"], json!(["s1/p3/t1"]));
    let found = f.found("b.hwp");
    let text = |at: &str| found.iter().find(|own| own.0 == at).unwrap().1.clone();
    assert_eq!(
        [
            "s1/p1",
            "s1/p2",
            "s1/p3/t1/r1c1/p1",
            "s1/p3/t1/r1c4/p1",
            "s1/p3/t1/r2c3/p1",
            "s1/p4"
        ]
        .map(text),
        ["분기 보고", "개요다.", "가", "", "일이삼", "끝"]
    );
    assert_eq!(found.len(), 4 + 12, "본문 네 문단과 3행 4열의 칸");
    let magic = fs::read(f.path("b.hwp")).unwrap();
    assert!(magic.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]), "확장자대로 hwp로 쓴다");
}

#[test]
fn 이름_안의_주소는_그것을_만든_때의_것이고_원래_주소와_섞어_쓴다() {
    let f = Folder::new();
    let (code, made) = f.new_document(json!([
        named(
            "table.create",
            "t",
            json!({ "at": "s1/p1", "rows": 2, "columns": 1, "text": [["위"], ["아래"]] })
        ),
        op("table.insert_rows", json!({ "table": "$t", "row": 1, "side": "above" })),
        op("text.insert", json!({ "at": "$t/r2c1/p1", "text": "!" })),
    ]));
    assert_eq!(code, 0, "{made}");
    assert_eq!(
        f.found("new.hwpx")[1..],
        pairs(&[
            ("s1/p1/t1/r1c1/p1", ""),
            ("s1/p1/t1/r2c1/p1", "위"),
            ("s1/p1/t1/r3c1/p1", "아래!")
        ])
    );

    // 원래 문서의 둘째 문단은 첫 명령 뒤에 밀려났어도 s1/p2다.
    let ops = json!([
        named("text.insert", "a", json!({ "at": "s1/p1", "text": "\n하나\n둘" })),
        op("text.delete", json!({ "from": "$a/p3", "to": "s1/p2@2" })),
    ]);
    let script = json!({ "rev": f.rev("a.hwpx"), "ops": ops }).to_string();
    let (code, made) = f.doocom(&["run", "a.hwpx", "--script", "-", "--out", "b.hwpx"], &script);
    assert_eq!(code, 0, "{made}");
    assert_eq!(f.texts("b.hwpx"), ["첫 문단", "하나", " 문단", "셋째 문단"]);

    // 글자 자리를 적지 않은 끝은 문단 끝이고, 먼저 붙인 이름과 나중 이름도 섞어 쓴다.
    let ops = json!([
        named("text.insert", "a", json!({ "at": "s1/p1", "text": "\n하나" })),
        named("text.insert", "b", json!({ "at": "s1/p2", "text": "\n둘" })),
        op("text.delete", json!({ "from": "$a/p2", "to": "$b/p1" })),
        op("text.delete", json!({ "from": "$b/p2", "to": "s1/p3" })),
    ]);
    let script = json!({ "rev": f.rev("a.hwpx"), "ops": ops }).to_string();
    let (code, made) = f.doocom(&["run", "a.hwpx", "--script", "-", "--out", "c.hwpx"], &script);
    assert_eq!(code, 0, "{made}");
    assert_eq!(f.texts("c.hwpx"), ["첫 문단", "", ""]);
}

#[test]
fn 이름이_틀리면_아무것도_만들지_않고_어느_명령인지_말한다() {
    let f = Folder::new();
    let text = |at: &str| op("text.insert", json!({ "at": at, "text": "글" }));
    let table = named("table.create", "t", json!({ "at": "s1/p1", "rows": 2, "columns": 2 }));
    let body = named("text.insert", "body", json!({ "at": "s1/p1", "text": "가\n나" }));
    let cases = [
        (json!([text("$t/r1c1/p1")]), "1번째", "`t`"),
        (json!([body, table, text("$tt/r1c1/p1")]), "3번째", "body, t"),
        (json!([table, table]), "2번째", "1번째"),
        (
            json!([
                table,
                op("object.delete", json!({ "object": "$t" })),
                text("$t/r1c1/p1")
            ]),
            "3번째",
            "2번째 명령이 지운",
        ),
        (json!([table, text("$t")]), "2번째", "$t/r1c1/p1"),
        (json!([table, text("$t/r5c1/p1")]), "2번째", "2행 2열"),
        (json!([body, text("$body/p3")]), "2번째", "2개"),
        (
            json!([body, op("object.delete", json!({ "object": "$body" }))]),
            "2번째",
            "문단",
        ),
        (
            json!([named(
                "page.setup",
                "p",
                json!({ "at": "s1/p1", "set": { "paper": "a4" } })
            )]),
            "1번째",
            "만든 것이 없",
        ),
        (
            json!([named("text.insert", "$x y", json!({ "at": "s1/p1", "text": "가" }))]),
            "1번째",
            "빈칸",
        ),
    ];
    for (ops, which, why) in cases {
        let (code, value) = f.new_document(ops.clone());
        let told = value["error"]["message"].as_str().unwrap_or_default();
        // 이름의 글자는 문서를 보지 않아도 아는 틀린 인자다.
        assert_eq!(code, if why == "빈칸" { 2 } else { 1 }, "{ops}: {value}");
        assert!(told.contains(which) && told.contains(why), "{ops}: {told}");
        assert!(!f.path("new.hwpx").exists());
    }
    // 글 속의 $는 이름이 아니다.
    let (code, _) = f.new_document(json!([op("text.insert", json!({ "at": "s1/p1", "text": "$100" }))]));
    assert_eq!((code, &f.found("new.hwpx")[0].1[..]), (0, "$100"));
}

#[test]
fn 있는_파일에는_rev가_있어야_하고_새_문서에는_없다() {
    let f = Folder::new();
    let ops = json!([op("text.insert", json!({ "at": "s1/p1", "text": "!" }))]);
    let bare = json!({ "ops": ops }).to_string();
    let with = json!({ "rev": f.rev("a.hwpx"), "ops": ops }).to_string();
    let run = ["run", "--script", "-"];
    let cases: [(&[&str], &str, &str); 7] = [
        (&["a.hwpx", "--out", "b.hwpx"], &bare, "doocom inspect a.hwpx"),
        (&["none.hwpx", "--dry-run"], &bare, "rev"),
        (&["--new", "--out", "b.hwpx"], &with, "rev"),
        (&["--new", "--in-place"], &bare, "--out"),
        (&["--new", "a.hwpx", "--out", "b.hwpx"], &with, "--new"),
        (&["--new", "--out", "b.pdf"], &bare, ".hwpx"),
        (&["--dry-run"], &bare, "--new"),
    ];
    for (rest, script, why) in cases {
        let (code, value) = f.doocom(&[&run, rest].concat(), script);
        let told = value["error"]["message"].as_str().unwrap_or_default();
        assert_eq!(code, 2, "{rest:?}: {value}");
        assert!(told.contains(why), "{rest:?}: {told}");
    }
    assert!(!f.path("b.hwpx").exists() && !f.path("b.pdf").exists());
    let (code, dry) = f.doocom(&["run", "--new", "--script", "-", "--dry-run"], &bare);
    assert_eq!(
        (code, &dry["saved"], &dry["pages_before"]),
        (0, &Value::Null, &json!(1))
    );
}

#[test]
fn 그림의_경로는_스크립트가_있는_폴더에서_찾는다() {
    let f = Folder::new();
    fs::create_dir(f.path("안")).unwrap();
    fs::write(f.path("안/안.png"), PNG).unwrap();
    fs::write(f.path("밖.png"), PNG).unwrap();
    let script =
        |file: &str| json!({ "ops": [op("picture.insert", json!({ "at": "s1/p1", "file": file }))] }).to_string();
    let run = |from: &str, file: &str| {
        fs::write(f.path("안/s.json"), script(file)).unwrap();
        f.doocom(&["run", "--new", "--script", from, "--dry-run"], &script(file))
    };
    assert_eq!(run("안/s.json", "안.png").0, 0);
    assert_eq!(run("안/s.json", "../밖.png").0, 0);
    assert_eq!(run("-", "밖.png").0, 0, "표준 입력이면 지금 폴더다");
    let (code, value) = run("안/s.json", "밖.png");
    let told = value["error"]["message"].as_str().unwrap();
    assert!(code == 1 && told.contains("안/밖.png"), "찾은 곳을 말한다: {told}");
}

#[test]
fn 결과가_바뀐_곳과_쪽수와_글꼴과_모르는_것을_말한다() {
    let f = Folder::new();
    let many = "줄\n".repeat(200);
    let ops = json!([
        named("table.create", "a", json!({ "at": "s1/p1", "rows": 1, "columns": 1 })),
        named("table.create", "b", json!({ "at": "s1/p1", "rows": 1, "columns": 1 })),
        op("text.insert", json!({ "at": "s1/p1", "text": many })),
    ]);
    let (code, made) = f.new_document(ops.clone());
    assert_eq!(code, 0, "{made}");
    assert_eq!(made["pages_before"], json!(1));
    assert!(made["pages_after"].as_u64().unwrap() > 1);
    let tables = made["changed_tables"].as_array().unwrap();
    assert_eq!(tables.len(), 2);
    // 시험에서는 글꼴 하나로 모든 글자를 그리므로 새 문서의 글꼴은 대신 쓴 것이다.
    let fonts = made["substituted_fonts"].as_array().unwrap();
    assert_eq!(fonts[0]["font"], "함초롬바탕");
    assert!(fonts[0]["drawn_with"].is_string());
    // 새 문서에는 견줄 원본이 없다.
    assert_eq!(made["save"], json!({ "lost": [] }));
    assert!(made["unknown"].to_string().contains("한컴"), "{made}");
    // 칸이 커져 늘어난 쪽도 쪽수에 들어 있다. 용지 하나에 들어가지 않는 글이다.
    let (_, grown) = f.new_document(json!([
        named(
            "table.create",
            "t",
            json!({ "at": "s1/p1", "rows": 3, "columns": 1, "as_character": false })
        ),
        op("text.insert", json!({ "at": "$t/r2c1/p1", "text": "줄\n".repeat(150) })),
    ]));
    assert!(grown["pages_after"].as_u64().unwrap() > 1, "{grown}");
    f.new_document(ops.clone());

    // 둘째 표의 칸만 고치면 그 표만 바뀐 것이다.
    let tables: Vec<&str> = tables.iter().map(|own| own.as_str().unwrap()).collect();
    let script = insert(&f.rev("new.hwpx"), &format!("{}/r1c1/p1", tables[1]), "!");
    let (_, made) = f.doocom(&["run", "new.hwpx", "--script", "-", "--dry-run"], &script);
    assert_eq!(made["changed_tables"], json!([tables[1]]));
    // 표가 놓인 문단에 글을 넣어도 표는 그대로다.
    let holder = tables[0].rsplit_once('/').unwrap().0;
    let script = insert(&f.rev("new.hwpx"), holder, "!");
    let (_, made) = f.doocom(&["run", "new.hwpx", "--script", "-", "--dry-run"], &script);
    assert_eq!(
        (&made["changed"], &made["changed_tables"]),
        (&json!([holder]), &json!([]))
    );
}

/// 나누는 명령의 이름은 새 쪽, 단, 구역이 시작하는 문단이다. 문단 가운데서 나누어도 앞쪽이 아니다.
#[test]
fn 나누는_명령의_이름은_나뉜_뒤를_가리킨다() {
    let f = Folder::new();
    for (command, at, start) in [
        ("section.split", "$a/p2", "s2/p1"),
        ("section.split", "$a/p2@1", "s2/p1"),
        ("page.break", "$a/p2", "s1/p2"),
        ("page.break", "$a/p2@1", "s1/p3"),
        ("column.break", "$a/p2", "s1/p2"),
        ("column.break", "$a/p2@1", "s1/p3"),
    ] {
        let (code, made) = f.new_document(json!([
            named("text.insert", "a", json!({ "at": "s1/p1", "text": "앞\n가나" })),
            named(command, "새", json!({ "at": at })),
            op("text.insert", json!({ "at": "$새", "text": "!" })),
        ]));
        assert_eq!(
            (code, &made["names"]["새"]),
            (0, &json!(start)),
            "{command} {at}: {made}"
        );
        let found = f.found("new.hwpx");
        let own = &found.iter().find(|own| own.0 == start).unwrap().1;
        assert!(own.ends_with('!'), "{command} {at}: {found:?}");
    }
    let (code, told) = f.new_document(json!([
        op("page.break", json!({ "at": "s1/p1" })),
        named("page.break", "x", json!({ "at": "s1/p1", "remove": true })),
    ]));
    assert!(
        code == 1 && told["error"]["message"].as_str().unwrap().contains("이름 `x`"),
        "{told}"
    );
    // 같은 쪽의 머리말을 다시 넣으면 새것이 앞의 것을 대신한다. 이름은 새 머리말이고, 앞의 것은 지워졌다.
    let header = |text: &str, name: &str| named("page.header", name, json!({ "at": "s1/p1", "text": text }));
    let (_, made) = f.new_document(json!([header("가", "h1"), header("나", "h2")]));
    assert_eq!(made["names"], json!({ "h1": null, "h2": "s1/p1/h1" }));
}
