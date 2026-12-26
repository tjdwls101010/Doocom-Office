//! 도움말만 아는 이가 실제 일을 하다가 헛디딘 곳. 결과가 말하는 자리와 종료 코드가 실제와 같은가.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use serde_json::{Value, json};
use std::fs;

impl Folder {
    fn make(&self, file: &str, ops: &Value) -> Value {
        let script = json!({ "ops": ops }).to_string();
        let (code, made) = self.doocom(&["run", "--new", "--script", "-", "--out", file], &script);
        assert_eq!(code, 0, "{made}");
        made
    }

    fn change(&self, file: &str, to: &[&str], ops: &Value) -> (i32, Value) {
        let script = json!({ "rev": self.rev(file), "ops": ops }).to_string();
        self.doocom(&[&["run", file, "--script", "-"], to].concat(), &script)
    }

    fn look(&self, file: &str, rest: &[&str]) -> Value {
        let (code, value) = self.doocom(&[&["inspect", file], rest].concat(), "");
        assert_eq!(code, 0, "{rest:?}: {value}");
        value
    }
}

fn strings(list: &Value) -> Vec<&str> {
    list.as_array().unwrap().iter().filter_map(Value::as_str).collect()
}

/// 한 문단에 글상자가 셋이면, 고친 글상자의 주소를 말한다.
#[test]
fn 다시_쓴_것의_주소가_고친_그_글상자다() {
    let f = Folder::new();
    let text_box = json!({ "do": "shape.insert", "with": { "at": "s1/p1", "kind": "text_box", "width": "30mm", "height": "10mm", "text": "상자" } });
    for file in ["box.hwpx", "box.hwp"] {
        f.make(file, &json!([text_box, text_box, text_box]));
        for own in ["s1/p1/o1/p1", "s1/p1/o2/p1", "s1/p1/o3/p1"] {
            let ops = json!([{ "do": "text.insert", "with": { "at": own, "text": "!" } }]);
            let (code, made) = f.change(file, &["--dry-run"], &ops);
            assert_eq!((code, &made["changed"]), (0, &json!([own])), "{made}");
            let rewritten = made["save"]["rewritten"].as_array().unwrap();
            let inside = rewritten.iter().filter_map(|own| own["at"].as_str());
            let inside: Vec<&str> = inside.filter(|at| at.contains("/o")).collect();
            assert_eq!(inside, [own], "{file}: {made}");
        }
    }
}

/// 새 줄, 새 칸, 나눈 칸, 새 캡션은 새로 생긴 문단이다.
#[test]
fn 새로_생긴_칸과_캡션도_바뀐_곳이다() {
    let f = Folder::new();
    let table = json!([{ "do": "table.create", "with": { "at": "s1/p1", "rows": 2, "columns": 2 } }]);
    f.make("t.hwpx", &table);
    let t = "s1/p1/t1";
    let cases = [
        (
            json!({ "do": "table.insert_rows", "with": { "table": t, "row": 1, "count": 2 } }),
            vec!["r2c1", "r2c2", "r3c1", "r3c2"],
        ),
        (
            json!({ "do": "table.insert_columns", "with": { "table": t, "column": 2 } }),
            vec!["r1c3", "r2c3"],
        ),
        (
            json!({ "do": "cell.split", "with": { "table": t, "cells": "r1c1", "rows": 1, "columns": 2 } }),
            vec!["r1c2"],
        ),
    ];
    for (own, cells) in cases {
        let (code, made) = f.change("t.hwpx", &["--dry-run"], &json!([own]));
        assert_eq!(code, 0, "{made}");
        let mut expected = vec!["s1/p1".to_owned()];
        expected.extend(cells.iter().map(|cell| format!("{t}/{cell}/p1")));
        assert_eq!(strings(&made["changed"]), expected, "{own}");
    }
    let caption = json!([{ "do": "object.caption", "with": { "object": t, "caption": {}, "text": "첫 줄\n둘째 줄" } }]);
    let (code, made) = f.change("t.hwpx", &["--dry-run"], &caption);
    assert_eq!(code, 0, "{made}");
    let expected = ["s1/p1", "s1/p1/t1/caption/p1", "s1/p1/t1/caption/p2"];
    assert_eq!(strings(&made["changed"]), expected);
}

/// 도움말: 2는 인자가 틀림, 3은 배포용 문서를 고치거나 바꾸려 함, 1은 그 밖의 실패.
#[test]
fn 스크립트_안의_잘못도_도움말의_종료_코드를_따른다() {
    let f = Folder::new();
    let run = |ops: Value| {
        let (code, value) = f.change("a.hwpx", &["--dry-run"], &ops);
        (code, value["error"]["kind"].as_str().unwrap_or_default().to_owned())
    };
    let one = |id: &str, with: Value| json!([{ "do": id, "with": with }]);
    let usage = (2, "usage".to_owned());
    assert_eq!(run(one("text.nope", json!({}))), usage, "없는 명령");
    assert_eq!(run(one("text.insert", json!({ "at": "s1/p1" }))), usage, "빠진 인자");
    assert_eq!(
        run(one("text.insert", json!({ "at": "p1", "text": "가" }))),
        usage,
        "주소의 꼴"
    );
    let nothing = json!({ "find": { "text": "첫" } });
    assert_eq!(run(one("text.replace", nothing)), usage, "함께 적어야 하는 인자");
    // 문서를 봐야 아는 것은 `inspect --at`에서와 같이 1이다.
    let failed = (1, "failed".to_owned());
    assert_eq!(run(one("text.insert", json!({ "at": "s1/p9", "text": "가" }))), failed);
    let (_, help) = f.doocom(&["--help"], "");
    let line = help
        .as_str()
        .unwrap()
        .lines()
        .find(|line| line.starts_with("0 성공"))
        .unwrap()
        .to_owned();
    assert!(
        line.contains("문서에 없는 주소") && line.contains("없는 명령"),
        "{line}"
    );
}

#[test]
fn 배포용_문서를_고치려_하면_거절이다() {
    let f = Folder::new();
    let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/distributed.hwp");
    fs::copy(sample, f.path("d.hwp")).unwrap();
    assert_eq!(f.look("d.hwp", &[])["protection"], "distribution");
    let ops = json!([{ "do": "text.insert", "with": { "at": "s1/p1", "text": "!" } }]);
    for to in [&["--dry-run"][..], &["--out", "e.hwp"], &["--in-place"]] {
        let (code, made) = f.change("d.hwp", to, &ops);
        assert_eq!((code, &made["error"]["kind"]), (3, &json!("save-refused")), "{made}");
        assert!(made["error"]["message"].as_str().unwrap().contains("배포용"), "{made}");
    }
    assert!(!f.path("e.hwp").exists());
    let (code, made) = f.doocom(&["extract", "d.hwp", "--out", "그림"], "");
    assert_eq!((code, &made["error"]["kind"]), (3, &json!("save-refused")), "{made}");
    assert!(
        made["error"]["message"].as_str().unwrap().contains("배포용") && !f.path("그림").exists(),
        "{made}"
    );
}

/// 있는 문서를 본뜰 때: 문단, 글자, 칸, 용지의 모양을 보고 그대로 명령에 준다. 기대값은 문서를 만들 때 준 값이다.
#[test]
fn 모양을_보고_그대로_명령에_넣는다() {
    let f = Folder::new();
    let char = json!({ "bold": true, "size": "15pt", "color": "#AA0000", "spacing": -5 });
    let border = json!({ "kind": "double", "width": "0.5mm", "color": "#0000FF" });
    f.make(
        "m.hwpx",
        &json!([
            { "do": "text.insert", "as": "a", "with": { "at": "s1/p1", "text": "가나다라마\n둘째\n" } },
            { "do": "char.format", "with": { "from": "$a/p2@0", "to": "$a/p2@1", "set": char } },
            { "do": "para.format", "with": { "from": "$a/p2", "to": "$a/p2", "set": { "alignment": "center", "line_spacing": { "percent": 200 } } } },
            { "do": "table.create", "as": "t", "with": { "at": "$a/p3@0", "rows": 2, "columns": 2 } },
            { "do": "cell.format", "with": { "table": "$t", "cells": "r2c2", "set": { "fill": "#DDEEFF", "vertical_alignment": "bottom" } } },
            { "do": "cell.border", "with": { "table": "$t", "cells": "r2c2", "edges": ["bottom"], "line": border } },
            { "do": "page.setup", "with": { "at": "s1/p1", "set": { "paper": "a5", "left": "50pt" } } },
        ]),
    );
    let own = f.look("m.hwpx", &["--part", "formats", "--at", "s1/p2"]);
    let paragraph = &own["paragraphs"][0];
    assert_eq!(
        (&own["total"], &paragraph["at"], &paragraph["text"]),
        (&json!(1), &json!("s1/p2"), &json!("둘째"))
    );
    assert_eq!(
        (&paragraph["style"], &paragraph["para"]["alignment"]),
        (&json!("바탕글"), &json!("center"))
    );
    assert_eq!(paragraph["para"]["line_spacing"], json!({ "percent": 200 }));
    let runs = paragraph["runs"].as_array().unwrap();
    assert_eq!(runs.len(), 2, "{paragraph}");
    assert_eq!(
        (&runs[0]["from"], &runs[0]["to"], &runs[0]["text"]),
        (&json!("s1/p2@0"), &json!("s1/p2@1"), &json!("둘"))
    );
    for name in ["bold", "size", "color", "spacing"] {
        assert_eq!(runs[0]["char"][name], char[name], "{name}: {}", runs[0]);
        assert!(
            paragraph["char"].get(name).is_none(),
            "섞인 것은 구간에만 있다: {paragraph}"
        );
    }
    assert_eq!(runs[1]["char"]["bold"], json!(false));
    assert_eq!(paragraph["char"]["italic"], json!(false), "같은 것은 한 번만 적는다");
    assert!(runs[0]["char"].get("italic").is_none(), "{paragraph}");

    // 구간의 것을 문단의 것에 얹으면 그 구간의 온전한 모양이다. 다른 문단에 그대로 입힌다.
    let mut whole = paragraph["char"].clone();
    whole
        .as_object_mut()
        .unwrap()
        .extend(runs[0]["char"].as_object().unwrap().clone());
    let cell = f.look("m.hwpx", &["--part", "formats", "--at", "s1/p3/t1/r2c2"])["paragraphs"][0]["cell"].clone();
    assert_eq!((&cell["table"], &cell["cells"]), (&json!("s1/p3/t1"), &json!("r2c2")));
    assert_eq!(
        (&cell["set"]["fill"], &cell["set"]["vertical_alignment"]),
        (&json!("#DDEEFF"), &json!("bottom"))
    );
    assert_eq!(cell["border"]["bottom"], border);
    assert_eq!(cell["border"]["top"]["kind"], "solid");
    let first = f.look("m.hwpx", &["--part", "formats", "--at", "s1/p1"])["paragraphs"][0].clone();
    // A5는 148mm × 210mm다. 1인치는 25.4mm이고 72pt라 419.53pt × 595.28pt다.
    let page = ["width", "height", "left"].map(|name| first["page"][name].as_str().unwrap());
    assert_eq!(page, ["419.53pt", "595.28pt", "50pt"], "{first}");
    assert!(paragraph.get("page").is_none() && paragraph.get("cell").is_none());
    assert!(
        first.get("runs").is_none(),
        "모양이 하나면 구간을 나누지 않는다: {first}"
    );

    let ops = json!([
        { "do": "char.format", "with": { "from": "s1/p1", "to": "s1/p1", "set": whole } },
        { "do": "para.format", "with": { "from": "s1/p1", "to": "s1/p1", "set": paragraph["para"] } },
        { "do": "cell.format", "with": { "table": "s1/p3/t1", "cells": "r1c1", "set": cell["set"] } },
        { "do": "cell.border", "with": { "table": "s1/p3/t1", "cells": "r1c1", "edges": ["top"], "line": cell["border"]["bottom"] } },
        { "do": "page.setup", "with": { "at": "s1/p1", "set": first["page"] } },
    ]);
    let (code, made) = f.change("m.hwpx", &["--out", "n.hwpx"], &ops);
    assert_eq!(code, 0, "{made}");
    let own = f.look("n.hwpx", &["--part", "formats"]);
    let find = |at: &str| {
        own["paragraphs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|own| own["at"] == at)
            .unwrap()
            .clone()
    };
    let copied = find("s1/p1");
    assert_eq!(
        (&copied["char"], &copied["para"], &copied["page"]),
        (&whole, &paragraph["para"], &first["page"])
    );
    let copied = find("s1/p3/t1/r1c1/p1")["cell"].clone();
    assert_eq!((&copied["set"], &copied["border"]["top"]), (&cell["set"], &border));
}

/// 새로 끼운 줄과 칸을 같은 스크립트에서 채운다. 이름은 끼운 뒤의 표라, 그 뒤의 행과 열로 가리킨다.
#[test]
fn 새로_넣은_줄과_칸을_같은_스크립트에서_채운다() {
    let f = Folder::new();
    let ops = json!([{ "do": "table.create", "with": { "at": "s1/p1", "rows": 2, "columns": 2, "text": [["가", "나"], ["다", "라"]] } }]);
    f.make("t.hwpx", &ops);
    let ops = json!([
        { "do": "table.insert_rows", "as": "줄", "with": { "table": "s1/p1/t1", "row": 1 } },
        { "do": "text.insert", "with": { "at": "$줄/r2c1/p1", "text": "새 줄" } },
        { "do": "table.insert_columns", "as": "칸", "with": { "table": "s1/p1/t1", "column": 2 } },
        { "do": "text.insert", "with": { "at": "$칸/r3c3/p1", "text": "새 칸" } },
        { "do": "cell.split", "as": "나눔", "with": { "table": "s1/p1/t1", "cells": "r1c1", "rows": 1, "columns": 2 } },
        { "do": "text.insert", "with": { "at": "$나눔/r1c2/p1", "text": "나눈 칸" } },
        // 원래 주소는 여전히 연 때의 것이다.
        { "do": "text.insert", "with": { "at": "s1/p1/t1/r2c1/p1", "text": "!" } },
    ]);
    let (code, made) = f.change("t.hwpx", &["--out", "u.hwpx"], &ops);
    assert_eq!(code, 0, "{made}");
    let own = f.look("u.hwpx", &["--part", "tables"]);
    let cells = own["tables"][0]["cells"].as_array().unwrap();
    let texts: Vec<_> = cells
        .iter()
        .filter_map(|own| own["text"].as_str())
        .filter(|own| !own.is_empty())
        .collect();
    assert_eq!(texts, ["가", "나눈 칸", "나", "새 줄", "다!", "라", "새 칸"]);
    let (_, help) = f.doocom(&["run", "--help"], "");
    let line = help
        .as_str()
        .unwrap()
        .lines()
        .find(|line| line.contains("table.insert_rows"))
        .unwrap()
        .to_owned();
    assert!(
        line.contains("table.insert_columns") && line.contains("끼운 뒤"),
        "{line}"
    );
}

/// 구역을 없애는 길과, 열 수 없는 옛 형식을 도움말에서 안다.
#[test]
fn 구역을_없애는_법과_열지_못하는_형식을_찾는다() {
    let f = Folder::new();
    for word in ["구역 없애기", "구역 나누기를 없"] {
        let (_, found) = f.doocom(&["commands", "--search", word], "");
        assert!(found.to_string().contains("section.split"), "{word}: {found}");
    }
    let (_, help) = f.doocom(&["--help"], "");
    assert!(help.as_str().unwrap().contains("한글 3.x"), "{help}");
}

/// 한 문단에 두 번 나와도 자리를 세지 않고 둘째 것만 고칠 수 있다.
#[test]
fn 찾은_말마다_자리와_횟수를_준다() {
    let f = Folder::new();
    // 글상자 앞뒤의 글도 이어 찾지 않는다. U+FFFC는 한 글자 자리를 차지한다.
    let ops = json!([
        { "do": "text.insert", "with": { "at": "s1/p1", "text": "예산과 예산\n없음\n새 예산" } },
        { "do": "field.bookmark", "with": { "at": "s1/p1", "name": "표시" } },
    ]);
    f.make("q.hwpx", &ops);
    let own = f.look("q.hwpx", &["--query", "예산"]);
    assert_eq!((&own["total"], &own["matches"]), (&json!(2), &json!(3)), "{own}");
    let first = &own["paragraphs"][0];
    let start = first["text"]
        .as_str()
        .unwrap()
        .find("예산")
        .map(|at| first["text"].as_str().unwrap()[..at].chars().count())
        .unwrap();
    let place = |from: usize| json!({ "from": format!("s1/p1@{from}"), "to": format!("s1/p1@{}", from + 2) });
    // "예산과 예산"에서 둘째 것은 네 글자 뒤다.
    assert_eq!(first["matches"], json!([place(start), place(start + 4)]), "{first}");
    let second = &first["matches"][1];
    let ops = json!([{ "do": "text.replace", "with": { "find": { "text": "예산" }, "replace": "결산", "from": second["from"], "to": second["to"] } }]);
    assert_eq!(f.change("q.hwpx", &["--in-place"], &ops).0, 0);
    let own = f.look("q.hwpx", &["--query", "결산"]);
    assert_eq!(own["matches"], 1);
    assert!(own["paragraphs"][0]["text"].as_str().unwrap().ends_with("예산과 결산"));
    // 잘라서 보여도 횟수는 모두의 것이고, 찾지 않으면 적지 않는다.
    assert_eq!(f.look("q.hwpx", &["--query", "예산", "--limit", "1"])["matches"], 2);
    assert!(f.look("q.hwpx", &["--part", "text"]).get("matches").is_none());
}

#[test]
fn 필드의_앞뒤_글이_함께_나온다() {
    let f = Folder::new();
    // 새 문서의 글은 구역과 단의 설정 뒤에서 시작한다.
    f.make("n.hwpx", &json!([]));
    let start = f.look("n.hwpx", &["--part", "text"])["paragraphs"][0]["text"]
        .as_str()
        .unwrap()
        .chars()
        .count();
    let field =
        |at: String| json!({ "do": "field.click_here", "with": { "at": at, "guide": "목차 입력", "name": "목차" } });
    let ops = json!([
        { "do": "text.insert", "as": "글", "with": { "at": "s1/p1", "text": "02  쪽\n01  쪽" } },
        field(format!("$글/p1@{}", start + 4)),
        field("$글/p2@4".into()),
    ]);
    f.make("f.hwpx", &ops);
    let own = f.look("f.hwpx", &["--part", "fields"]);
    let around: Vec<_> = own["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|own| (own["before"].clone(), own["after"].clone()))
        .collect();
    assert_eq!(
        around,
        [(json!("02  "), json!("쪽")), (json!("01  "), json!("쪽"))],
        "{own}"
    );
}

/// 줄이 늘어 쪽이 밀렸으면 어느 문단부터인지 말하고, 밀리지 않았으면 말하지 않는다.
#[test]
fn 쪽이_밀린_첫_문단을_말한다() {
    let f = Folder::new();
    let ops = json!([
        { "do": "text.insert", "as": "a", "with": { "at": "s1/p1", "text": "머리\n앞\n뒤\n끝" } },
        { "do": "page.break", "with": { "at": "$a/p3" } },
    ]);
    f.make("p.hwpx", &ops);
    let (_, made) = f.change(
        "p.hwpx",
        &["--dry-run"],
        &json!([{ "do": "text.insert", "with": { "at": "s1/p2", "text": "!" } }]),
    );
    assert!(made.get("first_moved").is_none(), "{made}");
    // 1쪽에 새 쪽을 하나 끼우면 2쪽에 있던 `뒤`가 처음으로 밀린다. 끼운 문단은 있던 것이 아니라 밀린 것도 아니다.
    let ops = json!([
        { "do": "text.insert", "as": "새", "with": { "at": "s1/p2", "text": "\n새 글" } },
        { "do": "page.break", "with": { "at": "$새/p2" } },
    ]);
    let (code, made) = f.change("p.hwpx", &["--dry-run"], &ops);
    assert_eq!(
        (code, &made["pages_before"], &made["pages_after"]),
        (0, &json!(2), &json!(3)),
        "{made}"
    );
    assert_eq!(
        made["first_moved"],
        json!({ "at": "s1/p4", "page_before": 2, "page_after": 3 })
    );
}

/// 글자처럼 취급하는 표는 문단의 첫 줄이 앞쪽에 남은 채 혼자 다음 쪽으로 넘어간다. 그때는 그 표를 말한다.
#[test]
fn 문단은_남고_표만_밀리면_표를_말한다() {
    let f = Folder::new();
    let ops = json!([
        { "do": "text.insert", "as": "a", "with": { "at": "s1/p1", "text": "머리\n가" } },
        { "do": "table.create", "with": { "at": "$a/p2", "rows": 1, "columns": 1, "as_character": true } },
    ]);
    f.make("t.hwpx", &ops);
    // 표는 본문만큼 넓어 `가`의 다음 줄에 놓인다. 앞에 빈 줄을 하나씩 늘리면 `가`보다 표가 먼저 쪽의 끝을 넘는다.
    let moved = (1..80).find_map(|count| {
        let ops = json!([{ "do": "text.insert", "with": { "at": "s1/p1", "text": "\n".repeat(count) } }]);
        let (_, made) = f.change("t.hwpx", &["--dry-run"], &ops);
        made.get("first_moved").map(|own| (count, own.clone()))
    });
    let (count, moved) = moved.unwrap();
    assert_eq!(
        moved,
        json!({ "at": format!("s1/p{}/t1", count + 2), "page_before": 1, "page_after": 2 })
    );
}

/// 같은 것을 부르는 여러 이름과, 셀과 열에 함께 쓰는 "칸"을 도움말이 가른다.
#[test]
fn 열쇠의_이름과_칸의_뜻을_말한다() {
    let f = Folder::new();
    let (_, help) = f.doocom(&["inspect", "--help"], "");
    let line = help
        .as_str()
        .unwrap()
        .lines()
        .find(|line| line.starts_with("주소를 적는 열쇠의 이름"))
        .unwrap()
        .to_owned();
    for word in [
        "at은",
        "table은",
        "object는",
        "cells는",
        "columns는 칸(열)",
        "start와 end",
    ] {
        assert!(line.contains(word), "{word}: {line}");
    }
    for (id, name) in [
        ("table.create", "columns"),
        ("table.insert_columns", "count"),
        ("cell.split", "columns"),
    ] {
        let (_, own) = f.doocom(&["commands", id], "");
        assert!(
            own["params"]["properties"][name]["description"]
                .as_str()
                .unwrap()
                .contains("(열)"),
            "{id}"
        );
    }
}

/// 도움말이 문단을 고쳐 쓰는 길로 권하는 명령은 섞인 모양을 지킨다. 글을 지우고 넣는 길은 모양을 잃는다고 말한다.
#[test]
fn 문단을_고쳐_쓰는_길이_모양을_지키고_예가_새_문서에서_돈다() {
    let f = Folder::new();
    let (_, help) = f.doocom(&["run", "--help"], "");
    let help = help.as_str().unwrap().to_owned();
    let line = help.lines().find(|line| line.contains("고쳐 쓰려면")).unwrap();
    assert!(
        line.contains("text.rewrite") && line.contains("para.move") && line.contains("모양을 잃는다"),
        "{line}"
    );
    f.make(
        "m.hwpx",
        &json!([
            { "do": "text.insert", "as": "a", "with": { "at": "s1/p1", "text": "\n예산은 백만 원이다" } },
            { "do": "text.replace", "with": { "find": { "text": "백만 원" }, "set": { "bold": true } } },
        ]),
    );
    let rewrite = json!([{ "do": "text.rewrite", "with": { "at": "s1/p2", "text": "올해 예산은 이백만 원이다" } }]);
    let (code, made) = f.change("m.hwpx", &["--in-place"], &rewrite);
    assert_eq!((code, &made["said"]), (0, &Value::Null), "{made}");
    let (_, formats) = f.doocom(&["inspect", "m.hwpx", "--part", "formats", "--at", "s1/p2"], "");
    let runs = formats["paragraphs"][0]["runs"].as_array().unwrap();
    let bold: Vec<&str> = runs
        .iter()
        .filter(|own| own["char"]["bold"] == true)
        .filter_map(|own| own["text"].as_str())
        .collect();
    assert_eq!(bold, ["이백만 원"], "{formats}");
    let (_, own) = f.doocom(&["commands", "style.apply"], "");
    f.make(
        "n.hwpx",
        &json!([{ "do": "text.insert", "with": { "at": "s1/p1", "text": "가\n나\n다" } }]),
    );
    let (code, made) = f.change("n.hwpx", &["--dry-run"], &json!([own["example"]]));
    assert_eq!(code, 0, "{made}");
}

#[test]
fn 저장할_폴더가_없으면_어느_폴더인지_말한다() {
    let f = Folder::new();
    let ops = json!([{ "do": "text.insert", "with": { "at": "s1/p1", "text": "!" } }]);
    let (code, made) = f.change("a.hwpx", &["--out", "없는 폴더/안/x.hwpx"], &ops);
    let told = made["error"]["message"].as_str().unwrap();
    assert!(
        code == 1 && told.contains("없는 폴더/안") && told.contains("mkdir") && !told.contains("디스크"),
        "{told}"
    );
    let (code, made) = f.doocom(&["convert", "a.hwpx", "없는 폴더/a.txt"], "");
    let told = made["error"]["message"].as_str().unwrap();
    assert!(code == 1 && told.contains("없는 폴더"), "{told}");
    assert!(!f.path("없는 폴더").exists());
}

/// 다시 쓴 문단은 모두 볼 길이 있고, 글은 그대로인데 줄만 다시 놓은 문단은 따로 센다.
#[test]
fn 다시_쓴_것을_모두_보고_줄만_바뀐_것과_나눈다() {
    let f = Folder::new();
    let text = (1..=60).map(|own| format!("{own}째")).collect::<Vec<_>>().join("\n");
    f.make(
        "l.hwpx",
        &json!([{ "do": "text.insert", "with": { "at": "s1/p1", "text": text } }]),
    );
    let ops = json!([{ "do": "text.replace", "with": { "find": { "text": "째" }, "replace": "번" } }]);
    let ats = |made: &Value| {
        let own = made["save"]["rewritten"].as_array().unwrap().iter();
        own.filter_map(|own| own["at"].as_str().map(str::to_owned))
            .collect::<Vec<_>>()
    };
    let (_, cut) = f.change("l.hwpx", &["--dry-run"], &ops);
    assert_eq!(ats(&cut).len(), 20);
    let rest = cut["save"]["rewritten"].as_array().unwrap().last().unwrap().clone();
    assert!(
        rest["at"].is_null() && rest["what"].as_str().unwrap().contains("--full"),
        "{rest}"
    );
    let (_, full) = f.change("l.hwpx", &["--dry-run", "--full"], &ops);
    let every: Vec<String> = (1..=60).map(|own| format!("s1/p{own}")).collect();
    assert!(every.iter().all(|at| ats(&full).contains(at)), "{full}");
    assert_eq!((strings(&full["changed"]).len(), full.get("changed_total")), (60, None));
    assert_eq!(
        (strings(&cut["changed"]).len(), &cut["changed_total"]),
        (50, &json!(60))
    );

    // 앞에 줄을 끼우면 뒤 문단은 자리만 옮겨진다. 고치지 않은 문단이 고친 것처럼 보이면 안 된다.
    let ops = json!([{ "do": "text.insert", "with": { "at": "s1/p1", "text": "\n새 줄" } }]);
    let (_, made) = f.change("l.hwpx", &["--dry-run", "--full"], &ops);
    let changed = strings(&made["changed"]);
    let own = ats(&made);
    assert!(
        own.iter()
            .filter(|at| at.contains("/p"))
            .all(|at| changed.contains(&&at[..])),
        "{made}"
    );
    assert!(made["save"]["relined"].is_array(), "{made}");
}

#[test]
fn 글로_바꾸며_뺀_것마다_주소가_있다() {
    let f = Folder::new();
    fs::write(f.path("a.png"), PNG).unwrap();
    let ops = json!([
        { "do": "text.insert", "as": "a", "with": { "at": "s1/p1", "text": "가\n나\n다" } },
        { "do": "table.create", "as": "t", "with": { "at": "$a/p2@0", "rows": 1, "columns": 1 } },
        { "do": "picture.insert", "with": { "at": "$t/r1c1/p1", "file": "a.png" } },
        { "do": "picture.insert", "with": { "at": "$a/p3", "file": "a.png" } },
        { "do": "page.header", "with": { "at": "$a/p1", "text": "머리" } },
    ]);
    f.make("g.hwpx", &ops);
    let expected = json!([
        { "at": "s1/p1/h1", "what": "머리말·꼬리말" },
        { "at": "s1/p2/t1/r1c1/p1/o1", "what": "그림" },
        { "at": "s1/p3/o1", "what": "그림" },
    ]);
    let (code, refused) = f.doocom(&["convert", "g.hwpx", "g.md"], "");
    assert_eq!((code, &refused["error"]["lost"]), (3, &expected), "{refused}");
    let (code, made) = f.doocom(&["convert", "g.hwpx", "g.md", "--allow-loss"], "");
    assert_eq!((code, &made["lost"]), (0, &expected), "{made}");
}

/// 합친 칸은 덮는 자리 어디로 불러도 되지만, 어느 칸을 고쳤는지 알려 준다.
#[test]
fn 합친_칸을_대표_칸으로_풀었으면_그렇다고_알린다() {
    let f = Folder::new();
    let ops = json!([
        { "do": "table.create", "as": "t", "with": { "at": "s1/p1", "rows": 2, "columns": 3 } },
        { "do": "cell.merge", "with": { "table": "$t", "cells": "r1c1:r1c2" } },
    ]);
    f.make("m.hwpx", &ops);
    let ops = json!([
        { "do": "text.insert", "with": { "at": "s1/p1/t1/r1c1/p1", "text": "가" } },
        { "do": "text.insert", "with": { "at": "s1/p1/t1/r1c2/p1", "text": "나" } },
        { "do": "cell.format", "with": { "table": "s1/p1/t1", "cells": "r1c2", "set": { "fill": "#DDEEFF" } } },
        { "do": "table.insert_rows", "as": "줄", "with": { "table": "s1/p1/t1", "row": 2 } },
        { "do": "text.insert", "with": { "at": "$줄/r1c2/p1", "text": "다" } },
    ]);
    let (code, made) = f.change("m.hwpx", &["--dry-run"], &ops);
    assert_eq!(code, 0, "{made}");
    let expected = json!([
        { "op": 2, "given": "s1/p1/t1/r1c2/p1", "used": "s1/p1/t1/r1c1/p1" },
        { "op": 3, "given": "r1c2", "used": "r1c1:r1c2" },
        { "op": 5, "given": "$줄/r1c2/p1", "used": "$줄/r1c1/p1" },
    ]);
    assert_eq!(made["merged_cells"], expected, "{made}");
    let (_, made) = f.change("m.hwpx", &["--dry-run"], &json!([ops[0]]));
    assert!(made.get("merged_cells").is_none(), "{made}");
}

/// 있는 문서를 고칠 때 대신 쓴 글꼴은 `inspect`가 이미 말했다. 새로 생긴 것만 말한다.
#[test]
fn 대신_쓴_글꼴을_되풀이하지_않는다() {
    let f = Folder::new();
    f.make(
        "n.hwpx",
        &json!([{ "do": "text.insert", "with": { "at": "s1/p1", "text": "가나" } }]),
    );
    let (_, made) = f.change(
        "n.hwpx",
        &["--dry-run"],
        &json!([{ "do": "text.insert", "with": { "at": "s1/p1", "text": "!" } }]),
    );
    assert_eq!(made["substituted_fonts"], json!([]));
    let ops =
        json!([{ "do": "char.format", "with": { "from": "s1/p1", "to": "s1/p1", "set": { "font": "없는글꼴" } } }]);
    let (_, made) = f.change("n.hwpx", &["--dry-run"], &ops);
    assert_eq!(made["substituted_fonts"][0]["font"], "없는글꼴");
    assert_eq!(made["substituted_fonts"].as_array().unwrap().len(), 1);
}

#[test]
fn 명령을_영역으로_묶어_보이고_하나를_보면_실패를_말한다() {
    let f = Folder::new();
    let (_, map) = f.doocom(&["commands"], "");
    let areas = map["areas"].as_array().unwrap();
    assert!((8..=20).contains(&areas.len()), "{}", areas.len());
    for area in areas {
        assert!(area["about"].as_str().unwrap().chars().count() > 3, "{area}");
        let name = area["area"].as_str().unwrap();
        for (id, title) in area["commands"].as_object().unwrap() {
            assert!(
                id.split('.').next() == Some(name) && !title.as_str().unwrap().is_empty(),
                "{id}"
            );
        }
    }
    let size = serde_json::to_string_pretty(&map).unwrap().len();
    assert!(size < 6_200, "한눈에 볼 지도다: {size}바이트");
    // 말하는 실패가 실제로 난다.
    let cases = [
        (
            "text.replace",
            json!({ "find": { "text": "없는 말" }, "replace": "가" }),
            "맞는 곳이 없",
        ),
        (
            "text.delete",
            json!({ "from": "s1/p1", "to": "s1/p2/t1/r1c1/p1" }),
            "넘는 범위",
        ),
        ("text.delete", json!({ "from": "s1/p2", "to": "s1/p2" }), "objects"),
        (
            "table.create",
            json!({ "at": "s1/p1", "rows": 1, "columns": 1, "text": [["가", "나"]] }),
            "들어가지 않는다",
        ),
        (
            "style.apply",
            json!({ "from": "s1/p1", "to": "s1/p1", "style": "없는 것" }),
            "스타일이 없",
        ),
        (
            "page.setup",
            json!({ "at": "s1/p1", "set": { "paper": "a4", "width": "10mm" } }),
            "함께 쓸 수 없",
        ),
        (
            "object.resize",
            json!({ "object": "s1/p2/t1", "width": "10mm" }),
            "table.resize",
        ),
        (
            "section.split",
            json!({ "at": "s1/p1", "remove": true }),
            "구역의 첫 문단",
        ),
        (
            "field.fill",
            json!({ "field": { "name": "없음" }, "text": "가" }),
            "이름",
        ),
        (
            "cell.split",
            json!({ "table": "s1/p2/t1", "cells": "r1c1", "rows": 90, "columns": 1 }),
            "너무 작",
        ),
    ];
    let ops = json!([
        { "do": "text.insert", "as": "a", "with": { "at": "s1/p1", "text": "가\n" } },
        { "do": "table.create", "with": { "at": "$a/p2@0", "rows": 1, "columns": 1 } },
    ]);
    f.make("x.hwpx", &ops);
    for (id, with, word) in cases {
        let (_, own) = f.doocom(&["commands", id], "");
        assert!(own["failures"].to_string().contains(word), "{id}: {}", own["failures"]);
        let (code, _) = f.change("x.hwpx", &["--dry-run"], &json!([{ "do": id, "with": with }]));
        assert_ne!(code, 0, "{id} {with}");
    }
    for area in areas {
        for id in area["commands"].as_object().unwrap().keys() {
            let (_, own) = f.doocom(&["commands", id], "");
            assert!(!own["failures"].as_array().unwrap().is_empty(), "{id}");
        }
    }
}

#[test]
fn 도움말이_한_번에_주는_수와_늘리는_법을_말한다() {
    let f = Folder::new();
    let (_, help) = f.doocom(&["inspect", "--help"], "");
    let line = help
        .as_str()
        .unwrap()
        .lines()
        .find(|line| line.trim_start().starts_with("--limit"))
        .unwrap()
        .to_owned();
    assert!(
        line.contains("text 100") && line.contains("tables 300") && line.contains("layout 20"),
        "{line}"
    );
    assert!(line.contains("가장 큰 수는 없다"), "{line}");
    let ops = json!([{ "do": "text.insert", "with": { "at": "s1/p1", "text": "\n".repeat(100) } }]);
    f.make("n.hwpx", &ops);
    assert_eq!(
        f.look("n.hwpx", &["--part", "text"])["paragraphs"]
            .as_array()
            .unwrap()
            .len(),
        100
    );
}

/// 인자의 이름과 값은 원문 그대로 두고, 까닭은 우리말로 말한다.
/// 다른 도구에 익숙한 사람과 AI가 처음에 치는 말. 여기서는 무엇인지 한 번에 알려 준다.
#[test]
fn 다른_도구의_말로_부르면_여기의_이름을_알려_준다() {
    let f = Folder::new();
    let told = |args: &[&str]| {
        let (code, out) = f.doocom(args, "");
        let own = out["error"]["message"].as_str().unwrap().to_owned();
        assert_eq!((code, &out["error"]["kind"]), (2, &json!("usage")), "{own}");
        own
    };
    for (name, known) in [
        ("read", "`inspect`"),
        ("write", "`run`"),
        ("new", "`run`"),
        ("template", "`run`"),
        ("pdf", "`convert`"),
        ("images", "`extract`"),
        ("png", "`render`"),
    ] {
        let own = told(&[name, "a.hwpx"]);
        assert!(own.contains(&format!("그 일은 {known}이 한다")), "{own}");
        // 앱이 스스로 부르는 것은 권하지 않는다.
        assert!(!own.contains("mcp"), "{own}");
    }
    assert!(!told(&["gibberish"]).contains("그 일은"));
    let (_, found) = f.doocom(&["commands", "--search", "template"], "");
    assert!(
        found["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|own| own["id"] == "document.start"),
        "{found}"
    );
    for command in ["run", "render", "extract", "convert"] {
        let own = told(&[command, "a.hwpx", "-o", "b.hwpx"]);
        assert!(own.contains("`--out`"), "{own}");
    }
}

#[test]
fn 인자_오류에_영어_문장이_없다() {
    let f = Folder::new();
    let run = |ops: Value| f.change("a.hwpx", &["--dry-run"], &ops).1;
    let one = |id: &str, with: Value| json!([{ "do": id, "with": with }]);
    let look = |args: &[&str]| f.doocom(args, "").1;
    let script = |text: &str| f.doocom(&["run", "a.hwpx", "--script", "-", "--dry-run"], text).1;
    let cases = [
        (run(one("text.insert", json!({ "at": "s1/p1", "txt": "가" }))), "`txt`"),
        (run(one("text.insert", json!({ "at": "s1/p1" }))), "`text`"),
        (run(one("text.insert", json!({ "at": 3, "text": "가" }))), "3"),
        (
            run(one("text.insert", json!({ "at": "s1/p1", "text": ["가"] }))),
            "목록",
        ),
        (run(one("text.insert", json!("가"))), "묶음"),
        (
            run(one(
                "para.format",
                json!({ "from": "s1/p1", "to": "s1/p1", "set": { "alignment": "middle" } }),
            )),
            "`justify`",
        ),
        (
            run(one(
                "para.format",
                json!({ "from": "s1/p1", "to": "s1/p1", "set": { "line_spacing": {} } }),
            )),
            "line_spacing",
        ),
        (
            run(one(
                "char.format",
                json!({ "from": "s1/p1", "to": "s1/p1", "set": { "bold": "yes" } }),
            )),
            "true",
        ),
        (
            run(one("table.create", json!({ "at": "s1/p1", "rows": "2", "columns": 2 }))),
            "수",
        ),
        (script("{"), "줄"),
        (script(r#"{"rev": "x", "ops": [{"do": "text.insert"}]}"#), "`with`"),
        (script(r#"{"rev": "x", "op": []}"#), "`ops`"),
        (look(&["run", "a.hwpx"]), "--script"),
        (look(&["inspect"]), "FILE"),
        (look(&["inspect", "a.hwpx", "--nope"]), "--nope"),
        (look(&["inspect", "a.hwpx", "--part"]), "--part"),
        (look(&["inspect", "a.hwpx", "--limit", "0"]), "0"),
        (look(&["nope"]), "nope"),
        (look(&["inspect", "a.hwpx", "b.hwpx"]), "b.hwpx"),
        (look(&["run", "a.hwpx", "--new", "--script", "-", "--dry-run"]), "--new"),
        (
            look(&["run", "a.hwpx", "--script", "-", "--dry-run", "--in-place"]),
            "--in-place",
        ),
        (look(&["render", "a.hwpx", "--out", "x", "--dpi", "0"]), "0"),
    ];
    let english = regex::Regex::new(r"(?i)\b(unknown|invalid|expected|missing|required|arguments?|unexpected|cannot|provided|similar|column|usage|value|EOF|tip)\b").unwrap();
    for (value, word) in cases {
        let told = value["error"]["message"].as_str().unwrap_or_default();
        assert!(told.contains(word), "`{word}`: {value}");
        // 인자의 예와 명령의 이름은 우리말 문장이 아니다.
        let prose = told.split("의 인자 예:").next().unwrap();
        assert!(!english.is_match(prose), "{told}");
    }
}
