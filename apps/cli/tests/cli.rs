//! 사용자가 보는 결과를 실제 명령으로 확인한다: 열기 → 명령 → 저장 → 다시 보기, 출력의 꼴, 종료 코드.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use serde_json::{Value, json};
use std::fs;

#[test]
fn 요약에서_시작해_고치고_저장한_결과를_다시_본다() {
    let f = Folder::new();
    let (code, summary) = f.doocom(&["inspect", "a.hwpx"], "");
    assert_eq!(
        (code, &summary["format"], &summary["paragraphs"]),
        (0, &json!("hwpx"), &json!(3))
    );
    let (code, found) = f.doocom(&["inspect", "a.hwpx", "--query", "둘째"], "");
    let at = found["paragraphs"][0]["at"].as_str().unwrap();
    assert_eq!((code, at), (0, "s1/p2"));

    let script = insert(summary["rev"].as_str().unwrap(), at, " 끝\n새 문단");
    let (code, result) = f.doocom(&["run", "a.hwpx", "--script", "-", "--out", "b.hwpx"], &script);
    assert_eq!(
        (code, &result["changed"], &result["saved"]),
        (0, &json!(["s1/p2", "s1/p3"]), &json!("b.hwpx"))
    );
    assert_eq!(result["save"]["lost"], json!([]));
    assert_eq!(f.texts("b.hwpx"), ["첫 문단", "둘째 문단 끝", "새 문단", "셋째 문단"]);
    assert_eq!(
        result["rev"].as_str().unwrap(),
        f.rev("b.hwpx"),
        "이어서 고칠 때 쓸 rev를 준다"
    );
    assert_eq!(f.texts("a.hwpx").len(), 3, "원본은 그대로다");
}

#[test]
fn 긴_문서는_잘라서_주고_이어_읽을_곳을_알려_준다() {
    let f = Folder::new();
    let (_, first) = f.doocom(&["inspect", "a.hwpx", "--part", "text", "--limit", "2"], "");
    assert_eq!(
        (first["paragraphs"].as_array().unwrap().len(), &first["next"]),
        (2, &json!("s1/p3"))
    );
    let (_, rest) = f.doocom(&["inspect", "a.hwpx", "--cursor", "s1/p3"], "");
    assert_eq!(
        (&rest["paragraphs"][0]["text"], &rest["next"]),
        (&json!("셋째 문단"), &Value::Null)
    );
    for part in [&[][..], &["--part", "text"]] {
        let (_, one) = f.doocom(&[&["inspect", "a.hwpx", "--at", "s1/p1"], part].concat(), "");
        assert_eq!(
            (one["paragraphs"].as_array().unwrap().len(), &one["next"]),
            (1, &Value::Null)
        );
    }
}

#[test]
fn 누름틀을_찾아_이름과_순번으로_채운다() {
    let f = Folder::new();
    let ops = json!([
        { "do": "field.click_here", "with": { "at": "s1/p1", "guide": "이름을 쓰세요", "name": "성명" } },
        { "do": "field.click_here", "with": { "at": "s1/p3", "guide": "이름을 쓰세요", "name": "성명" } },
    ]);
    let script = json!({ "rev": f.rev("a.hwpx"), "ops": ops }).to_string();
    let (code, made) = f.doocom(&["run", "a.hwpx", "--script", "-", "--out", "form.hwpx"], &script);
    assert_eq!(code, 0, "{made}");
    let (code, own) = f.doocom(&["inspect", "form.hwpx", "--part", "fields"], "");
    let second = &own["fields"][1];
    assert_eq!(
        (
            code,
            &second["name"],
            &second["number"],
            &second["filled"],
            &second["text"]
        ),
        (0, &json!("성명"), &json!(2), &json!(false), &json!(""))
    );
    let field = json!({ "name": second["name"], "number": second["number"] });
    let ops = json!([{ "do": "field.fill", "with": { "field": field, "text": "홍길동" } }]);
    let script = json!({ "rev": own["rev"], "ops": ops }).to_string();
    // hwp로 바꿔 저장해도 누름틀은 남는다.
    let (code, saved) = f.doocom(&["run", "form.hwpx", "--script", "-", "--out", "done.hwp"], &script);
    assert_eq!((code, &saved["save"]["lost"]), (0, &json!([])), "{saved}");
    let (_, own) = f.doocom(&["inspect", "done.hwp", "--part", "fields", "--query", "홍길동"], "");
    assert_eq!(
        (&own["fields"][0]["number"], own["fields"].as_array().unwrap().len()),
        (&json!(2), 1)
    );
    // 다른 부분처럼 범위를 좁히고, 잘린 뒤를 이어 읽는다.
    let look = |more: &[&str]| {
        f.doocom(&[&["inspect", "form.hwpx", "--part", "fields"], more].concat(), "")
            .1
    };
    assert_eq!(look(&["--at", "s1/p1"])["total"], 1);
    let first = look(&["--limit", "1"]);
    let rest = look(&["--cursor", first["next"].as_str().unwrap()]);
    assert_eq!((&rest["fields"][0]["number"], &rest["next"]), (&json!(2), &Value::Null));
}

#[test]
fn 실행만_해_보거나_원본에_저장한다() {
    let f = Folder::new();
    let before = fs::read(f.path("a.hwpx")).unwrap();
    let script = insert(&f.rev("a.hwpx"), "s1/p1@0", "!");
    let (code, dry) = f.doocom(&["run", "a.hwpx", "--script", "-", "--dry-run"], &script);
    assert_eq!(
        (code, &dry["saved"], &dry["changed"]),
        (0, &Value::Null, &json!(["s1/p1"]))
    );
    assert_eq!(fs::read(f.path("a.hwpx")).unwrap(), before);
    fs::write(f.path("s.json"), &script).unwrap();
    assert_eq!(
        f.doocom(&["run", "a.hwpx", "--script", "s.json", "--in-place"], "").0,
        0
    );
    assert_eq!(f.texts("a.hwpx")[0], "!첫 문단");
    let (code, stale) = f.doocom(&["run", "a.hwpx", "--script", "s.json", "--in-place"], "");
    assert_eq!(
        (code, &stale["error"]["kind"]),
        (3, &json!("save-refused")),
        "rev가 낡았다: {stale}"
    );
    assert_eq!(f.texts("a.hwpx")[0], "!첫 문단");
}

#[test]
fn 종료_코드가_실패의_이유를_나눈다() {
    let f = Folder::new();
    let good = insert(&f.rev("a.hwpx"), "s1/p1", "!");
    let bad_address = insert(&f.rev("a.hwpx"), "s1/p9", "!");
    fs::write(f.path("exists.hwpx"), "소중한 것").unwrap();
    f.lock("locked.hwpx", "abc123");
    fs::write(f.path("note.txt"), "글").unwrap();
    let out = ["--out", "exists.hwpx"];
    let run = |file, rest: &[&str]| {
        [&["run", file, "--script", "-"], rest]
            .concat()
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let cases: [(Vec<String>, &str, i32, &str, &str); 12] = [
        (vec!["inspect".into()], "", 2, "usage", "FILE"),
        (
            vec!["inspect".into(), "a.hwpx".into(), "--at".into(), "p1".into()],
            "",
            2,
            "usage",
            "s1/p12",
        ),
        (
            vec!["commands".into(), "text.nope".into()],
            "",
            2,
            "usage",
            "text.insert",
        ),
        (run("a.hwpx", &[]), &good, 2, "usage", "--dry-run"),
        (run("a.hwpx", &["--dry-run"]), "{", 2, "usage", "run --help"),
        (run("none.hwpx", &["--dry-run"]), &good, 1, "failed", "none.hwpx"),
        (vec!["inspect".into(), "note.txt".into()], "", 1, "failed", "hwpx"),
        (
            vec!["inspect".into(), "a.hwpx".into(), "--at".into(), "s1/p9".into()],
            "",
            1,
            "failed",
            "s1/p9",
        ),
        (run("a.hwpx", &["--dry-run"]), &bad_address, 1, "failed", "1번째 명령"),
        (run("a.hwpx", &out), &good, 3, "save-refused", "--overwrite"),
        (
            run("a.hwpx", &["--out", "./a.hwpx"]),
            &good,
            3,
            "save-refused",
            "--in-place",
        ),
        (
            vec!["inspect".into(), "locked.hwpx".into()],
            "",
            4,
            "password",
            "--password-env",
        ),
    ];
    for (args, input, code, kind, message) in cases {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let (actual, value) = f.doocom(&args, input);
        assert_eq!(
            (actual, &value["error"]["kind"]),
            (code, &json!(kind)),
            "{args:?}: {value}"
        );
        let text = value["error"]["message"].as_str().unwrap();
        assert!(text.contains(message), "{args:?}: `{message}`가 없다: {text}");
    }
    assert_eq!(fs::read_to_string(f.path("exists.hwpx")).unwrap(), "소중한 것");
    assert_eq!(
        f.doocom(
            &["run", "a.hwpx", "--script", "-", "--out", "exists.hwpx", "--overwrite"],
            &good
        )
        .0,
        0
    );
}

#[test]
fn 도움말만_읽고_스크립트를_쓸_수_있다() {
    let f = Folder::new();
    let (code, list) = f.doocom(&["commands"], "");
    assert_eq!(code, 0);
    let (_, help) = f.doocom(&["run", "--help"], "");
    let help = help.as_str().unwrap();
    for id in ids(&list) {
        let id = &id[..];
        let (_, detail) = f.doocom(&["commands", id], "");
        assert!(
            detail["params"]["properties"].is_object() && detail["example"]["do"] == id,
            "{detail}"
        );
    }
    for word in ["rev", "ops", "\"do\"", "\"with\""] {
        assert!(help.contains(word), "run --help에 {word}가 없다");
    }
    let (_, found) = f.doocom(&["commands", "--search", "글 지우기"], "");
    assert_eq!(found["commands"].as_array().unwrap().len(), 1);
    let brand = include_str!("../../../brand.toml").lines();
    let version = brand.filter_map(|own| own.strip_prefix("version = ")).next().unwrap();
    let told = f.doocom(&["--version"], "").1;
    assert!(told.as_str().unwrap().contains(version.trim_matches('"')), "{told}");
}

/// 암호는 명령줄에 쓰지 않고, 고쳐 저장한 파일에도 같은 암호가 걸린다.
#[test]
fn 암호_문서를_읽고_고친다() {
    let f = Folder::new();
    f.lock("locked.hwpx", "abc123");
    fs::write(f.path("right.txt"), "abc123\n").unwrap();
    fs::write(f.path("wrong.txt"), "abc124").unwrap();
    let (code, wrong) = f.doocom(&["inspect", "locked.hwpx", "--password-file", "wrong.txt"], "");
    assert_eq!((code, &wrong["error"]["kind"]), (4, &json!("password")));
    let secret = ["--password-file", "right.txt"];
    let (code, summary) = f.doocom(&[&["inspect", "locked.hwpx"], &secret[..]].concat(), "");
    assert_eq!((code, &summary["protection"]), (0, &json!("password")));

    let script = insert(summary["rev"].as_str().unwrap(), "s1/p1", "!");
    let run = ["run", "locked.hwpx", "--script", "-", "--out", "out.hwpx"];
    assert_eq!(f.doocom(&[&run[..], &secret].concat(), &script).0, 0);
    assert_eq!(
        f.doocom(&["inspect", "out.hwpx"], "").0,
        4,
        "저장한 파일에도 암호가 걸려 있다"
    );
    let (_, text) = f.doocom(&[&["inspect", "out.hwpx", "--at", "s1/p1"], &secret[..]].concat(), "");
    assert_eq!(text["paragraphs"][0]["text"], "첫 문단!");
    let (code, missing) = f.doocom(&["inspect", "locked.hwpx", "--password-env", "없는_변수"], "");
    assert_eq!((code, &missing["error"]["kind"]), (2, &json!("usage")));
}

#[cfg(target_os = "macos")]
#[test]
fn 쪽을_그림과_pdf로_만든다() {
    let f = Folder::new();
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/typing.hwpx");
    fs::copy(fixture, f.path("b.hwpx")).unwrap();
    // `a.hwpx`에는 종이의 크기가 없다. 한글처럼 A4로 본다.
    assert_eq!(f.doocom(&["render", "a.hwpx", "--out", "그림"], "").0, 0);
    let (code, made) = f.doocom(
        &["render", "b.hwpx", "--pages", "1", "--out", "그림", "--dpi", "72"],
        "",
    );
    assert_eq!((code, &made["pages"]), (0, &json!(1)));
    let png = fs::read(f.path("그림/b-001.png")).unwrap();
    // PNG의 폭과 높이는 16번째 바이트부터 네 바이트씩이다. 72dpi면 1포인트가 한 점이고, 용지는 A4(595.28 × 841.88)다.
    let side = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    assert_eq!((&png[1..4], side(16), side(20)), (&b"PNG"[..], 596, 842));

    // 있는 파일은 덮어쓰지 않고, 없는 쪽을 달라고 하면 아무것도 만들지 않는다.
    let again = f.doocom(&["render", "b.hwpx", "--out", "그림"], "");
    assert_eq!((again.0, &again.1["error"]["kind"]), (3, &json!("save-refused")));
    let (code, _) = f.doocom(&["render", "b.hwpx", "--pages", "1,9", "--out", "둘째"], "");
    assert_eq!((code, f.path("둘째").exists()), (2, false));
    let (code, zero) = f.doocom(&["render", "b.hwpx", "--dpi", "0", "--out", "둘째"], "");
    assert_eq!(
        (code, &zero["error"]["kind"], f.path("둘째").exists()),
        (2, &json!("usage"), false)
    );
    for wrong in ["0", "3-1", "가", ""] {
        assert_eq!(
            f.doocom(&["render", "b.hwpx", "--pages", wrong, "--out", "그림"], "").0,
            2,
            "{wrong}"
        );
    }

    let (code, made) = f.doocom(&["convert", "b.hwpx", "b.pdf"], "");
    assert_eq!((code, &made["pages"]), (0, &json!(1)));
    assert!(fs::read(f.path("b.pdf")).unwrap().starts_with(b"%PDF-"));
    assert_eq!(f.doocom(&["convert", "b.hwpx", "b.pdf"], "").0, 3);
    assert_eq!(f.doocom(&["convert", "b.hwpx", "b.docx"], "").0, 2);
}

#[test]
fn 다른_형식으로_바꾼다() {
    let f = Folder::new();
    let (code, made) = f.doocom(&["convert", "a.hwpx", "a.hwp"], "");
    assert_eq!((code, &made["lost"]), (0, &json!([])), "{made}");
    assert!(
        fs::read(f.path("a.hwp"))
            .unwrap()
            .starts_with(&[0xD0, 0xCF, 0x11, 0xE0])
    );
    assert_eq!(f.rev("a.hwp"), made["rev"].as_str().unwrap());
    let texts = |file: &str| -> Vec<Value> {
        let (_, own) = f.doocom(&["inspect", file, "--part", "text"], "");
        let own = own["paragraphs"].as_array().unwrap();
        own.iter()
            .map(|own| own["text"].as_str().unwrap().replace('\u{FFFC}', "").into())
            .collect()
    };
    assert_eq!(texts("a.hwp"), texts("a.hwpx"));
    // 있는 파일을 덮지 않고, 원본 위에 쓰지 않는다.
    assert_eq!(f.doocom(&["convert", "a.hwpx", "a.hwp"], "").0, 3);
    assert_eq!(f.doocom(&["convert", "a.hwp", "./a.hwp", "--overwrite"], "").0, 3);

    assert_eq!(f.doocom(&["convert", "a.hwp", "a.txt"], "").0, 0);
    assert_eq!(
        fs::read_to_string(f.path("a.txt")).unwrap(),
        "첫 문단\n둘째 문단\n셋째 문단\n"
    );
    assert_eq!(f.doocom(&["convert", "a.hwp", "a.md"], "").0, 0);
    assert_eq!(
        fs::read_to_string(f.path("a.md")).unwrap(),
        "첫 문단\n\n둘째 문단\n\n셋째 문단\n"
    );

    // 글에는 암호를 걸 수 없으므로 그렇다고 알린다. hwp에는 같은 암호가 남는다.
    f.lock("비밀.hwpx", "secret-1");
    fs::write(f.path("암호"), "secret-1").unwrap();
    let (code, made) = f.doocom(&["convert", "비밀.hwpx", "비밀.txt", "--password-file", "암호"], "");
    assert!(code == 0 && made["note"].is_string(), "{made}");
    assert_eq!(
        f.doocom(&["convert", "비밀.hwpx", "비밀.hwp", "--password-file", "암호"], "")
            .0,
        0
    );
    assert_eq!(f.doocom(&["inspect", "비밀.hwp"], "").0, 4);
}

/// `run --help`에서 줄 처음이 `{"ops"`나 `{"rev"`인 예를 꺼낸다.
fn example(help: &str, start: &str) -> Value {
    let from = help.find(&format!("\n{start}")).unwrap();
    let to = from + help[from..].find("\n]}").unwrap() + 3;
    serde_json::from_str(&help[from..to]).unwrap()
}

#[test]
fn 도움말의_예와_결과의_이름이_실제와_같다() {
    let f = Folder::new();
    fs::write(f.path("로고.png"), PNG).unwrap();
    let (_, help) = f.doocom(&["run", "--help"], "");
    let help = help.as_str().unwrap();
    let script = example(help, "{\"ops\"");
    let (code, made) = f.doocom(
        &["run", "--new", "--script", "-", "--out", "n.hwpx"],
        &script.to_string(),
    );
    assert_eq!(code, 0, "{made}");
    let told = help.lines().find(|line| line.starts_with("결과: ")).unwrap();
    for name in made.as_object().unwrap().keys() {
        assert!(told.contains(&name[..]), "결과의 {name}을 도움말이 말하지 않는다");
    }
    assert!(made.as_object().unwrap().len() == 10, "도움말이 말하는 열 가지: {made}");

    // 있는 문서를 고치는 예의 주소에 맞는 문서
    let ops = json!([
        { "do": "text.insert", "as": "a", "with": { "at": "s1/p1", "text": "머리\n2024년 계획\n\n" } },
        { "do": "table.create", "with": { "at": "$a/p4", "rows": 2, "columns": 2 } },
    ]);
    let (code, _) = f.doocom(
        &["run", "--new", "--script", "-", "--out", "e.hwpx"],
        &json!({ "ops": ops }).to_string(),
    );
    assert_eq!(code, 0);
    let mut script = example(help, "{\"rev\"");
    script["rev"] = json!(f.rev("e.hwpx"));
    let (code, made) = f.doocom(&["run", "e.hwpx", "--script", "-", "--in-place"], &script.to_string());
    assert_eq!(code, 0, "{made}");
    let texts = f.texts("e.hwpx");
    assert!(
        texts.contains(&"2025년 계획".to_owned()) && texts.contains(&"홍길동".to_owned()),
        "{texts:?}"
    );

    // 한 문단은 한 줄이다. 쉼표나 조사에서 끊긴 줄이 없으면 접히지 않은 것이다.
    for command in ["inspect", "run", "render", "convert", "commands"] {
        let (code, help) = f.doocom(&[command, "--help"], "");
        let help = help.as_str().unwrap().to_owned();
        assert_eq!(code, 0);
        assert!(
            !help
                .lines()
                .any(|line| line.ends_with(',') && !line.contains(['"', '{', ']', '}'])),
            "{command}"
        );
    }
    let (_, help) = f.doocom(&["inspect", "--help"], "");
    for part in [
        "text", "outline", "tables", "styles", "objects", "fields", "formats", "layout", "check",
    ] {
        assert!(help.as_str().unwrap().contains(&format!("\n  {part}  ")), "{part}");
        let (code, own) = f.doocom(&["inspect", "e.hwpx", "--part", part], "");
        assert!(
            code == 0 && own["total"].is_u64() && own.get("next").is_some(),
            "{part}: {own}"
        );
    }
}

/// 명령마다의 예를, 그 예가 가리키는 것이 있는 문서에서 돌린다.
#[test]
fn 등록된_모든_명령의_예가_실행된다() {
    let f = Folder::new();
    fs::write(f.path("a.png"), PNG).unwrap();
    let ops = json!([
        { "do": "text.insert", "as": "a", "with": { "at": "s1/p1", "text": "머리글이다\n이름, 나이\n성진, 서른\n\n\n끝\n" } },
        { "do": "table.create", "with": { "at": "$a/p4", "rows": 4, "columns": 4, "text": [[], ["120", "가나다라마바사아자차"]] } },
        { "do": "table.create", "with": { "at": "$a/p7", "rows": 2, "columns": 2 } },
        { "do": "picture.insert", "with": { "at": "$a/p5", "file": "a.png", "width": "30mm" } },
        { "do": "shape.insert", "with": { "at": "$a/p5", "kind": "text_box", "width": "50mm", "height": "10mm" } },
        { "do": "style.create", "with": { "name": "제목" } },
        { "do": "note.insert", "with": { "at": "$a/p2", "kind": "footnote", "text": "주" } },
        { "do": "field.click_here", "with": { "at": "$a/p6", "guide": "이름을 쓰세요", "name": "성명" } },
    ]);
    let (code, made) = f.doocom(
        &["run", "--new", "--script", "-", "--out", "all.hwpx"],
        &json!({ "ops": ops }).to_string(),
    );
    assert_eq!(code, 0, "{made}");
    let rev = f.rev("all.hwpx");
    let (_, list) = f.doocom(&["commands"], "");
    let mut failed = vec![];
    for id in ids(&list) {
        let id = &id[..];
        let (_, detail) = f.doocom(&["commands", id], "");
        // 템플릿은 새 문서에만 깔린다. 만든 것이 문서 전체라 이름을 붙일 곳도 없다.
        if id == "document.start" {
            let script = json!({ "ops": [detail["example"]] }).to_string();
            let (code, value) = f.doocom(&["run", "--new", "--script", "-", "--out", "template.hwpx"], &script);
            assert_eq!(
                (code, &value["unfilled"]["template"]),
                (0, &json!("short-report")),
                "{value}"
            );
            let (_, summary) = f.doocom(&["inspect", "template.hwpx"], "");
            assert_eq!(summary["unfilled"], value["unfilled"], "{summary}");
            continue;
        }
        let script = json!({ "rev": rev, "ops": [detail["example"]] }).to_string();
        let (code, value) = f.doocom(&["run", "all.hwpx", "--script", "-", "--dry-run"], &script);
        if code != 0 {
            failed.push(format!("{id}: {}", value["error"]["message"]));
        }
        // 이름은 만든 것이 분명할 때만 붙고, 아니면 거절한다.
        let target = match id {
            "text.insert" => Some("s1/p3"),
            "text.paste" => Some("s1/p2"),
            "table.to_text" => Some("s1/p4"),
            "page.break" | "column.break" => Some("s1/p3"),
            "section.split" => Some("s2/p1"),
            // 앞에 글이 있으면 그 아래의 새 문단에 놓인다.
            "table.create" => Some("s1/p3/t1"),
            "object.move" => Some("s1/p1/o1"),
            "table.from_text" => Some("s1/p2/t1"),
            "picture.insert" | "shape.insert" => Some("s1/p2/o1"),
            "page.header" | "page.footer" => Some("s1/p1/h1"),
            "note.insert" => Some("s1/p2/n1"),
            // 줄과 칸을 새로 만드는 명령의 이름은 새 틀의 그 표다.
            "table.insert_rows" | "table.insert_columns" | "cell.split" => Some("s1/p4/t1"),
            _ => None,
        };
        let mut named = detail["example"].clone();
        named["as"] = json!("이름");
        let script = json!({ "rev": rev, "ops": [named] }).to_string();
        let (code, value) = f.doocom(&["run", "all.hwpx", "--script", "-", "--dry-run"], &script);
        let actual = value["names"]["이름"].as_str();
        if actual != target || (code == 0) != target.is_some() {
            failed.push(format!("{id}의 이름: {actual:?}, 바란 것 {target:?}"));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn 출력을_다_읽지_않아도_조용히_끝난다() {
    use std::process::{Command, Stdio};
    let mut child = Command::new(env!("CARGO_BIN_EXE_doocom"))
        .arg("commands")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let out = child.wait_with_output().unwrap();
    assert_eq!((out.status.code(), &out.stderr[..]), (Some(0), &b""[..]));
}

#[test]
fn 찾은_명령이_없거나_인자가_틀리면_다음에_할_일을_말한다() {
    let f = Folder::new();
    let (code, none) = f.doocom(&["commands", "--search", "없는말"], "");
    assert!(
        code == 0 && none["note"].as_str().unwrap().contains("doocom commands"),
        "{none}"
    );
    let cases: [(&[&str], &str); 3] = [
        (&["inspect", "a.hwpx", "--limit", "0"], "1부터"),
        (&["inspect", "a.hwpx", "--nope"], "doocom inspect --help"),
        (&["nope"], "doocom --help"),
    ];
    for (args, why) in cases {
        let (code, value) = f.doocom(args, "");
        let told = value["error"]["message"].as_str().unwrap();
        assert!(code == 2 && told.contains(why), "{args:?}: {told}");
    }
    let script = json!({ "ops": [{ "do": "table.create", "with": { "at": "s1/p1" } }] }).to_string();
    let (code, value) = f.doocom(&["run", "--new", "--script", "-", "--dry-run"], &script);
    let told = value["error"]["message"].as_str().unwrap();
    assert!(
        code == 2 && told.contains("rows") && told.contains("doocom commands table.create"),
        "{told}"
    );
}

#[test]
fn 문서에_든_그림을_원본_그대로_꺼낸다() {
    let f = Folder::new();
    fs::write(f.path("로고.png"), PNG).unwrap();
    let script = json!({ "ops": [
        { "do": "text.insert", "as": "글", "with": { "at": "s1/p1", "text": "그림\n둘째" } },
        { "do": "picture.insert", "as": "그림", "with": { "at": "$글/p1", "file": "로고.png" } },
        { "do": "picture.crop", "with": { "object": "$그림", "left": "1mm" } }
    ] });
    let (code, made) = f.doocom(
        &["run", "--new", "--script", "-", "--out", "사진첩.hwp"],
        &script.to_string(),
    );
    assert_eq!(code, 0, "{made}");
    let (code, out) = f.doocom(&["extract", "사진첩.hwp", "--out", "그림들"], "");
    assert_eq!(code, 0, "{out}");
    let own = &out["pictures"][0];
    assert_eq!(
        (&own["at"], &own["page"], &own["format"], &own["file"]),
        (
            &json!("s1/p1/o1"),
            &json!(1),
            &json!("png"),
            &json!("그림들/사진첩-그림 01.png")
        )
    );
    assert_eq!(
        (out["pictures"].as_array().unwrap().len(), &out["skipped"]),
        (1, &json!([]))
    );
    assert_eq!(
        fs::read(f.path("그림들/사진첩-그림 01.png")).unwrap(),
        PNG,
        "자른 그림도 온전하다"
    );

    // 이미 있는 파일은 말없이 덮지 않는다.
    let (code, refused) = f.doocom(&["extract", "사진첩.hwp", "--out", "그림들"], "");
    assert_eq!((code, refused["error"]["kind"].as_str()), (3, Some("save-refused")));
    assert!(refused["error"]["message"].as_str().unwrap().contains("--overwrite"));
    let again = [
        "extract",
        "사진첩.hwp",
        "--out",
        "그림들",
        "--at",
        "s1/p1/o1",
        "--overwrite",
    ];
    assert_eq!(f.doocom(&again, "").0, 0);
    // 없는 개체와 틀린 주소
    assert_eq!(
        f.doocom(&["extract", "사진첩.hwp", "--out", "그림들", "--at", "s1/p1/o2"], "")
            .0,
        1
    );
    assert_eq!(
        f.doocom(&["extract", "사진첩.hwp", "--out", "그림들", "--at", "s1/p1"], "")
            .0,
        2
    );
    // 그림이 없으면 폴더도 만들지 않는다.
    let (code, none) = f.doocom(&["extract", "a.hwpx", "--out", "빈 폴더"], "");
    assert_eq!((code, none), (0, json!({ "pictures": [], "skipped": [] })));
    assert!(!f.path("빈 폴더").exists());
}
