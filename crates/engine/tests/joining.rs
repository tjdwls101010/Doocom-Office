//! 나눈 구역을 다시 잇기. 앞 구역의 설정이 남고 뒤 구역의 글은 모두 남는다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{FileFormat, Session};
use doocom_model::position::Position;
use serde_json::{Value, json};

fn run(session: &mut Session, id: &str, params: Value) {
    session
        .run(id, params.clone())
        .unwrap_or_else(|error| panic!("{id} {params}: {error}"));
}

fn put(session: &mut Session, at: &str) {
    let (path, offset) = at.split_once('@').unwrap();
    let path = address(path).resolve(session.document()).unwrap();
    let offset = offset.parse().unwrap();
    session.move_to(Position { path, offset }, false);
}

fn place(session: &Session) -> String {
    doocom_engine::Address::at(session.document(), session.caret()).to_string()
}

fn every(session: &Session) -> Vec<String> {
    session
        .document()
        .every_paragraph()
        .map(|(_, own)| own.plain_text())
        .collect()
}

/// 5번 문단부터 가로가 넓은 새 구역이고, 거기에만 머리말 "둘째"와 두 단이 있다.
fn two() -> Session {
    let mut session = workshop();
    run(&mut session, "section.split", json!({ "at": "s1/p5" }));
    run(
        &mut session,
        "page.setup",
        json!({ "at": "s2/p1", "set": { "width": "200pt" } }),
    );
    run(
        &mut session,
        "column.format",
        json!({ "at": "s2/p1", "set": { "count": 2 } }),
    );
    run(&mut session, "page.header", json!({ "at": "s2/p1", "text": "둘째" }));
    assert_eq!(session.document().sections.len(), 2);
    session
}

fn joined(session: &Session) {
    assert_eq!(session.document().sections.len(), 1);
    assert_eq!(
        session.document().sections[0].page,
        workshop().document().sections[0].page,
        "앞 구역의 용지다"
    );
    assert_eq!(rules::broken(session.document()), Default::default());
}

#[test]
fn 구역의_처음에서_뒤로_지우면_앞_구역에_이어지고_되돌리면_모두_돌아온다() {
    let mut session = two();
    let (document, texts) = (session.document().clone(), every(&session));
    put(&mut session, "s2/p1@0");
    session.delete_backward().unwrap();
    joined(&session);
    assert_eq!(place(&session), "s1/p5@0", "커서는 그 글의 처음에 남는다");
    assert_eq!(every(&session), texts, "머리말도 글로 남는다");
    assert!(session.undo());
    assert_eq!(*session.document(), document, "용지, 단, 머리말까지 돌아온다");
    assert!(session.redo());
    joined(&session);
    // 한 번 더 지우면 여느 문단처럼 앞 문단에 이어진다.
    session.delete_backward().unwrap();
    assert_eq!(session.document().sections[0].paragraphs.len(), 6);
}

#[test]
fn 앞_구역의_끝에서_앞으로_지우거나_그_사이만_골라_지워도_이어진다() {
    let mut session = two();
    put(&mut session, "s1/p4@1");
    session.delete_forward().unwrap();
    joined(&session);
    assert_eq!(place(&session), "s1/p4@1");
    let mut session = two();
    put(&mut session, "s1/p4@1");
    session.move_caret(doocom_engine::Motion::Right, true);
    session.delete_backward().unwrap();
    joined(&session);
}

#[test]
fn 이은_문서를_두_형식으로_저장하고_다시_열어도_한_구역이다() {
    for format in [FileFormat::Hwpx, FileFormat::Hwp] {
        // 파일에 두 구역으로 적혀 있던 문서에서 잇는다.
        let (bytes, _) = two().to_bytes_as(format).unwrap();
        let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
        assert_eq!(session.document().sections.len(), 2);
        put(&mut session, "s2/p1@0");
        session.delete_backward().unwrap();
        joined(&session);
        let texts = every(&session);
        for again in [FileFormat::Hwpx, FileFormat::Hwp] {
            let (bytes, _) = session.to_bytes_as(again).unwrap();
            let mut opened = Session::from_bytes(&bytes, fonts()).unwrap();
            assert_eq!(opened.document().sections.len(), 1, "{format:?} → {again:?}");
            assert_eq!(every(&opened), texts);
            assert_eq!(opened.pages().iter().len(), session.pages().iter().len());
        }
    }
}

#[test]
fn 스크립트의_뒤_명령은_이어진_자리를_따라간다() {
    let (bytes, _) = two().to_bytes().unwrap();
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    let script = json!([
        { "do": "section.split", "with": { "at": "s2/p1", "remove": true } },
        { "do": "text.insert", "with": { "at": "s2/p2@0", "text": "뒤 " } },
    ]);
    let script = serde_json::from_value(json!({ "rev": session.revision(), "ops": script })).unwrap();
    session.run_script(script).unwrap();
    joined(&session);
    assert!(texts(&session)[5].starts_with("뒤 주석"), "{:?}", texts(&session));
}

#[test]
fn 이을_구역이_없으면_까닭을_말한다() {
    let mut session = two();
    for at in ["s1/p1", "s2/p2"] {
        let error = session
            .run("section.split", json!({ "at": at, "remove": true }))
            .unwrap_err();
        assert!(error.to_string().contains("구역"), "{error}");
    }
}

#[test]
fn 앞_구역에_개요_번호가_없으면_뒤_구역의_것을_물려받고_주석의_모양은_앞_구역의_것이다() {
    let mut session = workshop();
    run(&mut session, "section.split", json!({ "at": "s1/p5" }));
    run(
        &mut session,
        "list.outline",
        json!({ "from": "s2/p2", "to": "s2/p2", "level": 1 }),
    );
    run(
        &mut session,
        "note.format",
        json!({ "at": "s2/p1", "kind": "footnote", "set": { "start": 7, "restart": "each_section" } }),
    );
    let sections = &session.document().sections;
    assert!(sections[0].outline.is_none() && sections[1].outline.is_some());
    let (outline, notes) = (sections[1].outline, sections[0].setup.footnotes);
    assert_eq!(session.outline()[0].label.as_deref(), Some("1."));
    put(&mut session, "s2/p1@0");
    session.delete_backward().unwrap();
    joined(&session);
    let own = &session.document().sections[0];
    assert_eq!((own.outline, own.setup.footnotes), (outline, notes));
    assert_eq!(session.outline()[0].label.as_deref(), Some("1."), "번호가 사라졌다");
    assert!(session.undo() && session.document().sections[0].outline.is_none());

    // 앞 구역에 이미 있으면 앞의 것이다.
    let own = session.document().sections[1].outline;
    run(
        &mut session,
        "list.outline",
        json!({ "from": "s1/p2", "to": "s1/p2", "level": 1 }),
    );
    assert_eq!(session.document().sections[1].outline, own);
    let first = session.document().sections[0].outline;
    put(&mut session, "s2/p1@0");
    session.delete_backward().unwrap();
    assert_eq!(session.document().sections[0].outline, first);
}

#[test]
fn 세_구역을_한_번에_이은_것은_한_번에_되돌린다() {
    let mut session = workshop();
    run(&mut session, "section.split", json!({ "at": "s1/p3" }));
    run(&mut session, "text.delete", json!({ "from": "s2/p1@0", "to": "s2/p1" }));
    run(&mut session, "section.split", json!({ "at": "s2/p2" }));
    assert_eq!(session.document().sections.len(), 3);
    let before = session.document().clone();
    put(&mut session, "s1/p2@6");
    let end = address("s3/p1").resolve(session.document()).unwrap();
    let offset = session.document().paragraph(&end).unwrap().text_start();
    session.move_to(Position { path: end, offset }, true);
    session.delete_backward().unwrap();
    assert_eq!(session.document().sections.len(), 1);
    assert_eq!(place(&session), "s1/p4@0", "커서는 있던 글에 남는다");
    assert!(session.undo());
    assert_eq!(*session.document(), before, "한 번에 돌아온다");
    assert!(session.redo());
    assert_eq!(session.document().sections.len(), 1);
}
