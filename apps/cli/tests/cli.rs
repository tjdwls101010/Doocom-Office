//! 사용자가 보는 결과를 실제 명령으로 확인한다: 열기 → 명령 → 저장 → 다시 보기, 출력의 꼴, 종료 코드.

#![allow(clippy::unwrap_used)]

use doocom_engine::{Password, Session};
use doocom_fonts::Fonts;
use serde_json::{Value, json};
use std::{
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tempfile::TempDir;

struct Folder(TempDir);

impl Folder {
    fn new() -> Self {
        let folder = Folder(tempfile::tempdir().unwrap());
        fs::write(folder.path("a.hwpx"), hwpx(&["첫 문단", "둘째 문단", "셋째 문단"])).unwrap();
        folder
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    /// `a.hwpx`에 암호를 건 사본을 만든다.
    fn lock(&self, name: &str, password: &str) {
        let font = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fonts/test.ttf");
        let fonts = Fonts::from_file(fs::read(font).unwrap().into(), 0).unwrap();
        let mut session = Session::open(&self.path("a.hwpx"), None, fonts).unwrap();
        session.set_password(Some(Password::new(password))).unwrap();
        session.save_as(&self.path(name), false, false).unwrap();
    }

    /// 종료 코드와 표준 출력의 JSON
    fn doocom(&self, args: &[&str], input: &str) -> (i32, Value) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_doocom"))
            .args(args)
            .current_dir(self.0.path())
            .env(
                "DOOCOM_FONT",
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fonts/test.ttf"),
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        (
            out.status.code().unwrap(),
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    fn rev(&self, file: &str) -> String {
        self.doocom(&["inspect", file], "").1["rev"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    fn texts(&self, file: &str) -> Vec<String> {
        let (_, value) = self.doocom(&["inspect", file, "--part", "text"], "");
        value["paragraphs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["text"].as_str().unwrap().to_owned())
            .collect()
    }
}

fn hwpx(paragraphs: &[&str]) -> Vec<u8> {
    let space = r#"xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph""#;
    let body: String = paragraphs
        .iter()
        .map(|text| format!(r#"<hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>{text}</hp:t></hp:run></hp:p>"#))
        .collect();
    let content = r#"<package><manifest><item id="s" href="Contents/section0.xml"/></manifest><spine><itemref idref="s"/></spine></package>"#;
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    for (name, text) in [
        ("mimetype", "application/hwp+zip"),
        ("Contents/header.xml", "<head/>"),
        ("Contents/section0.xml", &format!("<sec {space}>{body}</sec>")),
        ("Contents/content.hpf", content),
        ("META-INF/manifest.xml", "<manifest></manifest>"),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn insert(rev: &str, at: &str, text: &str) -> String {
    json!({ "rev": rev, "ops": [{ "do": "text.insert", "with": { "at": at, "text": text } }] }).to_string()
}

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
    assert_eq!(code, 1, "rev가 낡았다: {stale}");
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
    for command in list["commands"].as_array().unwrap() {
        let id = command["id"].as_str().unwrap();
        assert!(help.contains(id), "run --help에 {id}가 없다");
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
    assert!(f.doocom(&["--version"], "").1.as_str().unwrap().contains("0.1.0"));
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
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/typing.hwpx");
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
    assert_eq!((code, fs::read_dir(f.path("둘째")).unwrap().count()), (2, 0));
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
