//! 실제 `doocom`을 임시 폴더에서 부른다.

#![allow(clippy::unwrap_used, dead_code, reason = "시험 파일마다 쓰는 도우미가 다르다")]

use doocom_engine::{Password, Session};
use doocom_fonts::Fonts;
use serde_json::{Value, json};
use std::{
    fs,
    io::{Cursor, ErrorKind, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tempfile::TempDir;

/// 400×300 화소의 줄무늬
pub const PNG: &[u8] = include_bytes!("stripes.png");

pub struct Folder(TempDir);

impl Folder {
    pub fn new() -> Self {
        let folder = Folder(tempfile::tempdir().unwrap());
        fs::write(folder.path("a.hwpx"), hwpx(&["첫 문단", "둘째 문단", "셋째 문단"])).unwrap();
        folder
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    /// `a.hwpx`에 암호를 건 사본을 만든다.
    pub fn lock(&self, name: &str, password: &str) {
        let font = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fonts/test.ttf");
        let fonts = Fonts::from_file(fs::read(font).unwrap().into(), 0).unwrap();
        let mut session = Session::open(&self.path("a.hwpx"), None, fonts).unwrap();
        session.set_password(Some(Password::new(password))).unwrap();
        session.save_as(&self.path(name), false, false).unwrap();
    }

    /// 종료 코드와 표준 출력의 JSON
    pub fn doocom(&self, args: &[&str], input: &str) -> (i32, Value) {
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
        // 인자만 보고 거절하면 입력을 읽기 전에 끝난다. 그때 끊긴 관은 실패가 아니고, 답은 종료 코드에 있다.
        let given = child.stdin.take().unwrap().write_all(input.as_bytes());
        assert!(given.is_ok() || given.is_err_and(|error| error.kind() == ErrorKind::BrokenPipe));
        let out = child.wait_with_output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        (
            out.status.code().unwrap(),
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    pub fn rev(&self, file: &str) -> String {
        self.doocom(&["inspect", file], "").1["rev"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    pub fn texts(&self, file: &str) -> Vec<String> {
        let (_, value) = self.doocom(&["inspect", file, "--part", "text"], "");
        value["paragraphs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["text"].as_str().unwrap().to_owned())
            .collect()
    }
}

pub fn hwpx(paragraphs: &[&str]) -> Vec<u8> {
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

/// `doocom commands`가 보인 모든 명령의 이름. 엔진에 등록된 것과 같아야 한다.
pub fn ids(map: &Value) -> Vec<String> {
    let areas = map["areas"].as_array().unwrap().iter();
    let own: Vec<String> = areas
        .flat_map(|own| own["commands"].as_object().unwrap().keys().cloned())
        .collect();
    let every: Vec<&str> = doocom_engine::commands().iter().map(|own| own.id).collect();
    assert_eq!(own.len(), every.len());
    assert!(every.iter().all(|id| own.iter().any(|own| own == id)));
    own
}

pub fn insert(rev: &str, at: &str, text: &str) -> String {
    json!({ "rev": rev, "ops": [{ "do": "text.insert", "with": { "at": at, "text": text } }] }).to_string()
}
