//! 오류 문장의 약속: 우리가 쓴 글이 아닌 것(이름, 찾는 말, 경로)은 백틱 안에 그대로 두고, 주소는 문장 앞이나 괄호 안에만 둔다. 화면이 백틱 안은 건드리지 않고 나머지만 화면의 말로 바꾼다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::Session;
use serde_json::{Value, json};

fn said(session: &mut Session, id: &str, params: Value) -> String {
    session.run(id, params).unwrap_err().to_string()
}

#[test]
fn 이름과_찾는_말은_백틱_안에_그대로_있다() {
    let mut session = workshop_with_fields();
    // 안의 백틱보다 하나 긴 울타리를 두르고, 끝이 백틱이면 한 칸 띄운다(CommonMark의 코드 조각과 같다).
    for (name, quoted) in [
        ("한다. 1", "`한다. 1`"),
        ("한다: `b`", "`` 한다: `b` ``"),
        ("a`b", "``a`b``"),
    ] {
        session
            .run("style.create", json!({ "name": name, "base": "바탕글" }))
            .unwrap();
        let taken = said(&mut session, "style.create", json!({ "name": name, "base": "바탕글" }));
        assert!(
            taken.contains(&format!("이름이 {quoted}인 스타일이 이미 있다")),
            "{taken}"
        );
        let lost = said(
            &mut session,
            "text.replace",
            json!({ "find": { "text": name }, "replace": "x" }),
        );
        assert!(lost.starts_with(&format!("{quoted}에 맞는 곳이 없다")), "{lost}");
        // 알려 주는 목록의 이름도 마찬가지다.
        let known = said(&mut session, "style.delete", json!({ "style": "없는 것" }));
        assert!(known.contains(&format!(", {quoted}")), "{known}");
    }
    let marks = said(
        &mut session,
        "field.hyperlink",
        json!({ "from": "s1/p1", "to": "s1/p1", "kind": "bookmark", "target": "없는 것" }),
    );
    assert!(marks.ends_with("있는 책갈피: `첫째`"), "{marks}");
}

#[test]
fn 경로도_백틱_안에_있다() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().canonicalize().unwrap().join("보고한다. 최종.hwpx");
    std::fs::write(&path, "다른 글").unwrap();
    let mut session = workshop_with_fields();
    let taken = session.save_as(&path, false, true).unwrap_err().to_string();
    assert_eq!(taken, format!("`{}`이 이미 있다", path.display()));
}

/// 운영체제의 영어 문장이 아니라 까닭과 할 일을 말한다.
#[test]
fn 열지_못한_까닭은_우리말로_말한다() {
    let folder = tempfile::tempdir().unwrap();
    let missing = folder.path().join("없음.hwpx");
    let error = Session::open(&missing, None, fonts()).err().unwrap().to_string();
    assert_eq!(error, "파일을 읽을 수 없다: 해당 위치에 파일이 없다");
}

#[test]
fn 주소는_문장_가운데에_나오지_않는다() {
    let mut session = workshop_with_fields();
    let error = said(
        &mut session,
        "list.number",
        json!({ "from": "s1/p1", "to": "s1/p1", "restart": false }),
    );
    assert!(error.starts_with("s1/p1: 앞 문단에 번호가 없어"), "{error}");
    let error = said(
        &mut session,
        "char.format",
        json!({ "from": "s1/p3", "to": "s1/p1", "set": { "bold": true } }),
    );
    assert_eq!(error, "범위의 처음이 끝보다 뒤에 있다(처음 s1/p3, 끝 s1/p1)");
}

/// 인자의 꼴이 틀렸을 때도 라이브러리의 영어 문장이 새어 나오지 않는다. 모든 명령의 모든 인자에 틀린 값을 준다.
#[test]
fn 틀린_인자의_까닭도_우리말이다() {
    let junk = [
        json!(null),
        json!(-1),
        json!(1.5),
        json!(true),
        json!("없는 값"),
        json!([1]),
        json!({ "a": 1 }),
        json!({}),
        json!({ "a": 1, "b": 2 }),
    ];
    let english = regex::Regex::new(r"(?i)\b(unknown|invalid|expected|missing|field|variant|duplicate|type|value|length|struct|enum|map|sequence|integer|string|boolean|data|match|any)\b").unwrap();
    let mut session = workshop_with_fields();
    let mut leaked = std::collections::BTreeSet::new();
    for command in doocom_engine::commands() {
        let example: Value = serde_json::from_str(command.example).unwrap();
        let mut try_with = |params: Value| {
            if let Err(error) = session.run(command.id, params) {
                let told = error.to_string();
                let prose = told.split("의 인자 예:").next().unwrap();
                // 백틱 안은 인자의 이름과 값이다.
                let prose: String = prose.split('`').step_by(2).collect();
                if english.is_match(&prose) {
                    leaked.insert(prose);
                }
            }
            while session.undo() {}
        };
        let schema = command.schema();
        for name in schema["properties"].as_object().unwrap().keys() {
            for value in &junk {
                let mut params = example.clone();
                params[name] = value.clone();
                try_with(params);
            }
            for (key, value) in example[name]
                .as_object()
                .into_iter()
                .flatten()
                .flat_map(|(key, _)| junk.iter().map(move |own| (key, own)))
            {
                let mut params = example.clone();
                params[name][key] = value.clone();
                try_with(params);
            }
            let mut params = example.clone();
            params.as_object_mut().unwrap().remove(name);
            try_with(params);
        }
        junk.iter().cloned().for_each(&mut try_with);
    }
    assert!(leaked.is_empty(), "{leaked:#?}");
}
