//! `inspect --part`: 부분마다의 내용, 범위 좁히기, 잘린 결과 이어 읽기.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use serde_json::{Value, json};
use std::fs;

/// 제목 둘, 합친 칸이 든 3행 3열 표, 글상자와 그림이 든 두 쪽짜리 문서를 `doc.hwpx`로 만든다.
fn document(f: &Folder) {
    fs::write(f.path("a.png"), PNG).unwrap();
    let ops = json!([
        { "do": "text.insert", "as": "b", "with": { "at": "s1/p1", "text": "머리\n앞 예산\n표 자리\n둘째\n뒤 예산\n그림 자리" } },
        { "do": "style.apply", "with": { "from": "$b/p1", "to": "$b/p1", "style": "개요 1" } },
        { "do": "style.apply", "with": { "from": "$b/p4", "to": "$b/p4", "style": "개요 2" } },
        { "do": "page.break", "with": { "at": "$b/p4" } },
        { "do": "table.create", "as": "t", "with": { "at": "$b/p3@0", "rows": 3, "columns": 3, "text": [["이름", "", "비고"], ["성진", "예산 담당"], ["합계"]] } },
        { "do": "cell.merge", "with": { "table": "$t", "cells": "r1c1:r1c2" } },
        { "do": "text.insert", "with": { "at": "$t/r3c3/p1", "text": "끝\n칸" } },
        { "do": "picture.insert", "with": { "at": "$b/p6", "file": "a.png", "width": "30mm", "height": "20mm", "caption": "점" } },
        { "do": "shape.insert", "with": { "at": "$b/p6", "kind": "text_box", "width": "50mm", "height": "10mm", "text": "상자" } },
    ]);
    let script = json!({ "ops": ops }).to_string();
    let (code, made) = f.doocom(&["run", "--new", "--script", "-", "--out", "doc.hwpx"], &script);
    assert_eq!(code, 0, "{made}");
}

fn part(f: &Folder, rest: &[&str]) -> Value {
    let (code, value) = f.doocom(&[&["inspect", "doc.hwpx"], rest].concat(), "");
    assert_eq!(code, 0, "{rest:?}: {value}");
    assert_eq!(value["rev"].as_str().unwrap().len(), 64);
    value
}

fn column(list: &Value, name: &str) -> Vec<Value> {
    list.as_array().unwrap().iter().map(|own| own[name].clone()).collect()
}

#[test]
fn 요약이_크기와_쓰인_스타일과_다음에_볼_것을_말한다() {
    let f = Folder::new();
    document(&f);
    let own = part(&f, &[]);
    assert_eq!(
        (&own["pages"], &own["sections"], &own["paragraphs"]),
        (&json!(2), &json!(1), &json!(6))
    );
    assert_eq!(
        (&own["objects"], &own["paragraphs_inside"]),
        // 표 칸 여덟의 문단 아홉, 글상자의 문단 하나, 캡션의 문단 하나
        (&json!({ "picture": 1, "table": 1, "text_box": 1 }), &json!(11))
    );
    let styles = own["styles"].as_array().unwrap();
    assert_eq!(styles[0]["name"], "바탕글", "많이 쓴 것부터다");
    assert!(styles.contains(&json!({ "name": "개요 2", "paragraphs": 1 })), "{own}");
    let next = own["next"].to_string();
    for word in [
        "--part outline",
        "--part tables",
        "--part objects",
        "--part text",
        "doc.hwpx",
    ] {
        assert!(next.contains(word), "{word}: {next}");
    }
    assert!(own["warnings"].to_string().contains("글꼴"), "{own}");
}

#[test]
fn 제목과_스타일과_개체와_쪽을_본다() {
    let f = Folder::new();
    document(&f);
    let own = part(&f, &["--part", "outline"]);
    assert_eq!(
        (column(&own["headings"], "at"), column(&own["headings"], "text")),
        (vec![json!("s1/p1"), json!("s1/p4")], vec![json!("머리"), json!("둘째")])
    );
    assert_eq!(
        (column(&own["headings"], "level"), column(&own["headings"], "page")),
        (vec![json!(1), json!(2)], vec![json!(1), json!(2)])
    );

    let own = part(&f, &["--part", "styles"]);
    let named = |name: &str| {
        let styles = own["styles"].as_array().unwrap();
        styles.iter().find(|own| own["name"] == name).unwrap().clone()
    };
    assert_eq!(
        (&named("개요 1")["paragraphs"], &named("개요 3")["paragraphs"]),
        (&json!(1), &json!(0))
    );

    let own = part(&f, &["--part", "objects"]);
    assert_eq!(column(&own["objects"], "object"), ["s1/p6/o1", "s1/p6/o2"]);
    assert_eq!(column(&own["objects"], "kind"), ["picture", "text_box"]);
    // 30mm는 85.04pt, 20mm는 56.69pt다(1인치 = 25.4mm = 72pt).
    assert_eq!(
        (&own["objects"][0]["width"], &own["objects"][0]["height"]),
        (&json!("85.04pt"), &json!("56.69pt"))
    );
    assert_eq!(
        (&own["objects"][1]["text"], &own["objects"][0]["page"]),
        (&json!("상자"), &json!(2))
    );

    let own = part(&f, &["--part", "layout"]);
    assert_eq!(column(&own["pages"], "page"), [1, 2]);
    assert_eq!(
        column(&own["pages"][0]["paragraphs"], "at"),
        ["s1/p1", "s1/p2", "s1/p3"]
    );
    assert_eq!(
        column(&own["pages"][1]["paragraphs"], "at"),
        ["s1/p4", "s1/p5", "s1/p6"]
    );
    assert_eq!(own["pages"][0]["overflow"], json!([]));
}

#[test]
fn 표마다_칸의_글과_합친_칸을_본다() {
    let f = Folder::new();
    document(&f);
    let own = part(&f, &["--part", "tables"]);
    let table = &own["tables"][0];
    assert_eq!(
        (&table["table"], &table["rows"], &table["columns"], &table["page"]),
        (&json!("s1/p3/t1"), &json!(3), &json!(3), &json!(1))
    );
    assert_eq!(own["total"], 8, "아홉 자리에서 둘을 합쳤다");
    let cells = &table["cells"];
    assert_eq!(
        cells[0],
        json!({ "at": "s1/p3/t1/r1c1/p1", "text": "이름", "columns": 2 })
    );
    assert_eq!(
        (&cells[1]["at"], &cells[1]["text"], &cells[1]["columns"]),
        (&json!("s1/p3/t1/r1c3/p1"), &json!("비고"), &Value::Null)
    );
    assert_eq!(
        cells[7],
        json!({ "at": "s1/p3/t1/r3c3/p1", "text": "끝\n칸", "paragraphs": 2 })
    );
    // 빈칸도 주소와 함께 나와야 채울 수 있다.
    assert_eq!(cells[4], json!({ "at": "s1/p3/t1/r2c3/p1", "text": "" }));
    let own = part(&f, &["--part", "tables", "--query", "예산"]);
    assert_eq!(column(&own["tables"][0]["cells"], "at"), ["s1/p3/t1/r2c2/p1"]);
}

#[test]
fn 잘린_결과를_next로_끝까지_이어_읽는다() {
    let f = Folder::new();
    document(&f);
    let lists = [
        ("text", "paragraphs"),
        ("outline", "headings"),
        ("tables", "tables"),
        ("styles", "styles"),
        ("objects", "objects"),
        ("layout", "pages"),
    ];
    for (name, list) in lists {
        let items = |value: &Value| {
            let own = value[list].as_array().unwrap().clone();
            match name {
                "tables" => own
                    .iter()
                    .flat_map(|own| own["cells"].as_array().unwrap().clone())
                    .collect(),
                _ => own,
            }
        };
        let whole = part(&f, &["--part", name]);
        assert_eq!(whole["next"], Value::Null, "{name}");
        assert_eq!(whole["total"], json!(items(&whole).len()), "{name}");
        let (mut seen, mut cursor) = (vec![], None);
        for _ in 0..100 {
            let mut args = vec!["--part".to_owned(), name.into(), "--limit".into(), "1".into()];
            args.extend(cursor.iter().flat_map(|own: &String| ["--cursor".into(), own.clone()]));
            let own = part(&f, &args.iter().map(String::as_str).collect::<Vec<_>>());
            assert_eq!(items(&own).len(), 1, "{name}");
            seen.extend(items(&own));
            cursor = own["next"].as_str().map(str::to_owned);
            if cursor.is_none() {
                break;
            }
        }
        assert_eq!(seen, items(&whole), "{name}");
    }
    let (code, wrong) = f.doocom(&["inspect", "doc.hwpx", "--part", "tables", "--cursor", "s1/p1"], "");
    assert!(
        code == 2 && wrong["error"]["message"].as_str().unwrap().contains("next"),
        "{wrong}"
    );
}

#[test]
fn 볼_범위를_주소와_쪽과_말로_좁힌다() {
    let f = Folder::new();
    document(&f);
    let at = |rest: &[&str]| column(&part(&f, &[&["--part", "text"], rest].concat())["paragraphs"], "at");
    assert_eq!(at(&["--at", "s1/p2"]), ["s1/p2"]);
    assert_eq!(at(&["--at", "s1/p3/t1/r3c3"]), ["s1/p3/t1/r3c3/p1", "s1/p3/t1/r3c3/p2"]);
    assert_eq!(at(&["--at", "s1/p3/t1"]).len(), 9, "칸 여덟에 문단 아홉");
    assert_eq!(at(&["--at", "s1/p3"]).len(), 10, "문단과 거기 든 것");
    assert_eq!(at(&["--at", "s1"]), at(&[]));
    assert_eq!(at(&["--at", "s1/p3/t1", "--query", "예산"]), ["s1/p3/t1/r2c2/p1"]);
    assert_eq!(at(&["--query", "예산"]), ["s1/p2", "s1/p3/t1/r2c2/p1", "s1/p5"]);
    assert_eq!(at(&["--query", "예산", "--pages", "2"]), ["s1/p5"]);
    assert_eq!(
        column(&part(&f, &["--part", "layout", "--pages", "2"])["pages"], "page"),
        [2]
    );
    assert_eq!(
        column(&part(&f, &["--part", "outline", "--pages", "2"])["headings"], "at"),
        ["s1/p4"]
    );
    let empty = part(&f, &["--part", "tables", "--pages", "2"]);
    assert_eq!((&empty["total"], &empty["tables"]), (&json!(0), &json!([])));

    let cases: [(&[&str], i32, &str); 5] = [
        (&["--part", "text", "--pages", "9"], 2, "2쪽까지"),
        (&["--part", "text", "--at", "s1/p3/t2"], 1, "표 1개"),
        (&["--part", "text", "--at", "표1"], 2, "s1/p12/t1/r2c3"),
        (&["--part", "styles", "--at", "s1/p1"], 2, "--at"),
        (&["--part", "nope"], 2, "outline"),
    ];
    for (rest, code, why) in cases {
        let (actual, value) = f.doocom(&[&["inspect", "doc.hwpx"], rest].concat(), "");
        let told = value["error"]["message"].as_str().unwrap_or_default();
        assert!(actual == code && told.contains(why), "{rest:?}: {actual} {value}");
    }
}

/// 용지(A4, 높이 297mm)보다 큰 그림은 넘치고, 그 쪽을 요약이 알린다. 용지 안의 것은 넘친 것이 아니다.
#[test]
fn 종이를_넘친_곳을_알린다() {
    let f = Folder::new();
    fs::write(f.path("a.png"), PNG).unwrap();
    let made = |width: &str, height: &str| {
        let with = json!({ "at": "s1/p1", "file": "a.png", "width": width, "height": height });
        let script = json!({ "ops": [{ "do": "picture.insert", "with": with }] }).to_string();
        let run = ["run", "--new", "--script", "-", "--out", "doc.hwpx", "--overwrite"];
        assert_eq!(f.doocom(&run, &script).0, 0);
        (
            part(&f, &[])["warnings"].to_string(),
            part(&f, &["--part", "layout"])["pages"][0]["overflow"].clone(),
        )
    };
    let (warnings, over) = made("100mm", "300mm");
    assert!(warnings.contains("쪽: 1"), "{warnings}");
    assert_eq!(
        (&over[0]["at"], &over[0]["beyond"], &over[0]["side"]),
        (&json!("s1/p1/o1"), &json!("paper"), &json!("bottom"))
    );
    let (warnings, over) = made("100mm", "100mm");
    assert!(!warnings.contains("넘친") && over == json!([]), "{warnings} {over}");
}

#[test]
fn 구조를_검사하고_대신_쓴_글꼴을_말한다() {
    let f = Folder::new();
    document(&f);
    let own = part(&f, &["--part", "check"]);
    assert_eq!((&own["total"], &own["findings"]), (&json!(0), &json!([])), "{own}");
    assert_eq!(own["substituted_fonts"][0]["font"], "함초롬바탕");
    // 머리에 모양 표가 없는 손으로 만든 파일이다. docs/validate.md의 규칙이 이것을 잡는다.
    let (code, bad) = f.doocom(&["inspect", "a.hwpx", "--part", "check", "--limit", "1"], "");
    assert_eq!(code, 0);
    let first = &bad["findings"][0];
    assert!(
        ["place", "rule", "detail"].iter().all(|name| first[name].is_string()),
        "{bad}"
    );
    assert!(bad["total"].as_u64().unwrap() > 1 && bad["next"].is_string());
    f.lock("locked.hwpx", "abc123");
    fs::write(f.path("pw"), "abc123").unwrap();
    let (code, own) = f.doocom(
        &["inspect", "locked.hwpx", "--part", "check", "--password-file", "pw"],
        "",
    );
    assert_eq!(code, 0, "암호 문서는 풀어서 본다: {own}");
}
