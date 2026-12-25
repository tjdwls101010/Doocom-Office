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
    assert_eq!(error, "파일을 읽지 못했다: 파일이 그 자리에 없다");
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
