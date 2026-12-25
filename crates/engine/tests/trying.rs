//! 바로 보기: 창에서 값을 고르는 동안 문서에 입혀 보고, 받거나 그만둔다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{Motion, Operation, Session};
use serde_json::{Value, json};
use std::time::Duration;

fn ops(own: Value) -> Vec<Operation> {
    serde_json::from_value(own).unwrap()
}

fn size(from: &str, to: &str, size: &str) -> Vec<Operation> {
    ops(json!([{ "do": "char.format", "with": { "from": from, "to": to, "set": { "size": size } } }]))
}

fn select(session: &mut Session, from: &str, to: &str) {
    let at = |session: &Session, own: &str| {
        let address: doocom_engine::Address = own.to_owned().try_into().unwrap();
        doocom_model::position::Position {
            path: address.resolve(session.document()).unwrap(),
            offset: address.offset.unwrap(),
        }
    };
    let (from, to) = (at(session, from), at(session, to));
    session.select(from, to);
}

/// 고른 곳의 글자 크기
fn shown(session: &Session) -> Value {
    json!(session.properties("char.format").unwrap())["params"]["set"]["size"].clone()
}

/// 앞에 되돌릴 일 하나와 다시 실행할 일 하나가 있고, 첫 문단의 두 글자를 고른 문서
fn ready() -> Session {
    let mut session = workshop();
    for text in ["가", "나"] {
        session
            .run("text.insert", json!({ "at": "s1/p2@0", "text": text }))
            .unwrap();
    }
    session.undo();
    select(&mut session, "s1/p1@0", "s1/p1@2");
    session
}

#[test]
fn 여러_번_입혀_보고_받으면_되돌리기_한_번이다() {
    let mut session = ready();
    let before = session.document().clone();
    session.begin_trial("글자 모양");
    for own in ["20pt", "30pt", "40pt"] {
        session.try_out(size("s1/p1@0", "s1/p1@2", own)).unwrap();
    }
    assert_ne!(*session.document(), before);
    // 한 번에 입힌 것과 같다. 앞의 시도가 쌓이지 않는다.
    let mut once = ready();
    once.run_all(size("s1/p1@0", "s1/p1@2", "40pt"), None).unwrap();
    assert_eq!(session.to_bytes().unwrap().0, once.to_bytes().unwrap().0);
    assert!(session.accept_trial());
    assert_eq!(session.undo_name(), Some("글자 모양"));
    assert!(!session.can_redo());
    assert!(session.undo());
    assert!(*session.document() == before);
    assert_eq!(session.undo_name(), Some("글 넣기"));
}

#[test]
fn 그만두면_다시_실행할_것까지_그대로다() {
    let mut session = ready();
    let (before, picked, recorded) = (session.document().clone(), session.selected(), session.recorded());
    session.begin_trial("글자 모양");
    session.try_out(size("s1/p1@0", "s1/p1@2", "40pt")).unwrap();
    session.cancel_trial();
    assert!(*session.document() == before);
    assert_eq!((session.selected(), session.recorded()), (picked, recorded));
    assert_eq!(
        (session.undo_name(), session.redo_name()),
        (Some("글 넣기"), Some("글 넣기"))
    );
    // 바뀐 것이 없으면 받아도 기록이 없고, 다시 실행할 것도 남는다.
    session.begin_trial("글자 모양");
    assert!(!session.accept_trial());
    assert_eq!((session.recorded(), session.can_redo()), (recorded, true));
}

#[test]
fn 받을_수_없는_값이면_앞의_시도가_남는다() {
    let mut session = ready();
    session.begin_trial("글자 모양");
    session.try_out(size("s1/p1@0", "s1/p1@2", "40pt")).unwrap();
    let last = session.document().clone();
    assert!(session.try_out(size("s1/p1@0", "s1/p1@2", "-3pt")).is_err());
    assert!(*session.document() == last);
    // 손댄 것을 모두 물리면 명령이 없다. 처음 모습이 보인다.
    session.try_out(vec![]).unwrap();
    assert!(!session.accept_trial());
}

#[test]
fn 입혀_보는_동안에는_다른_편집을_받지_않는다() {
    let mut session = ready();
    session.begin_trial("글자 모양");
    session.try_out(size("s1/p1@0", "s1/p1@2", "40pt")).unwrap();
    let last = session.document().clone();
    let now = Duration::from_secs(1);
    assert!(session.type_text("가", now).is_err());
    assert!(session.type_over(0..1, "가", now).is_err());
    assert!(session.set_composing("ㄱ", now).is_err());
    assert!(session.delete_backward().is_err() && session.delete_forward().is_err());
    assert!(
        session
            .run("text.insert", json!({ "at": "s1/p1", "text": "!" }))
            .is_err()
    );
    assert!(session.run_all(size("s1/p1", "s1/p1", "9pt"), None).is_err());
    assert!(session.set_password(None).is_err());
    assert!(session.set_typing_format(json!({ "bold": true })).is_err());
    assert!(
        session
            .paste_html("<b>가</b>", doocom_engine::PasteStyle::Keep)
            .is_err()
    );
    assert!(!session.undo() && !session.redo());
    assert!(*session.document() == last && session.composing().is_none());
    session.cancel_trial();
    assert!(session.can_redo() && session.type_text("가", now).is_ok());
}

#[test]
fn 입혀_보는_동안의_저장하지_않음과_복구본은_붙든_문서의_것이다() {
    let mut session = workshop();
    select(&mut session, "s1/p1@0", "s1/p1@2");
    let size_before = shown(&session);
    session.begin_trial("글자 모양");
    session.try_out(size("s1/p1@0", "s1/p1@2", "40pt")).unwrap();
    assert!(!session.is_modified());
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("사본.hwpx");
    let lost = session.snapshot().write(&path).unwrap();
    assert!(lost.is_empty(), "{lost:?}");
    let mut copy = Session::open(&path, None, fonts()).unwrap();
    select(&mut copy, "s1/p1@0", "s1/p1@2");
    assert_eq!(shown(&copy), size_before);
    // 저장은 보이는 대로 한다.
    let (bytes, _) = session.to_bytes().unwrap();
    let mut saved = Session::from_bytes(&bytes, fonts()).unwrap();
    select(&mut saved, "s1/p1@0", "s1/p1@2");
    assert_eq!(shown(&saved), "40pt");
    session.accept_trial();
    assert!(session.is_modified());
}

#[test]
fn 고른_글이_없으면_이어_칠_모양만_시도한다() {
    let mut session = workshop();
    select(&mut session, "s1/p1@2", "s1/p1@2");
    session.set_typing_format(json!({ "size": "15pt" })).unwrap();
    session.begin_trial("글자 모양");
    session.try_typing(json!({ "size": "30pt" })).unwrap();
    session.try_typing(json!({ "bold": true })).unwrap();
    // 앞의 시도(30pt)는 쌓이지 않는다.
    assert_eq!(shown(&session), "15pt");
    session.cancel_trial();
    assert_eq!(shown(&session), "15pt");
    session.begin_trial("글자 모양");
    session.try_typing(json!({ "size": "30pt" })).unwrap();
    assert!(!session.accept_trial(), "문서는 바뀌지 않았다");
    assert!(!session.can_undo());
    session.type_text("가", Duration::from_secs(1)).unwrap();
    select(&mut session, "s1/p1@2", "s1/p1@3");
    assert_eq!(shown(&session), "30pt");
}

#[test]
fn 셀_블록과_개체도_받거나_그만둔_뒤에_골라져_있다() {
    let mut session = workshop();
    let table = "s1/p4/t1".to_owned().try_into().unwrap();
    session
        .select_cells(&table, Some("r2c1:r3c2".to_owned().try_into().unwrap()))
        .unwrap();
    let cells = session.selected();
    let paint = ops(
        json!([{ "do": "cell.format", "with": { "table": "s1/p4/t1", "cells": "r2c1:r3c2", "set": { "fill": "#FF0000" } } }]),
    );
    session.begin_trial("글자 모양");
    session.try_out(paint).unwrap();
    assert_eq!(session.selected(), cells);
    session.accept_trial();
    assert_eq!(session.selected(), cells);
    session
        .select_object(&"s1/p5/o1".to_owned().try_into().unwrap())
        .unwrap();
    let object = session.selected();
    session.begin_trial("글자 모양");
    session.try_out(size("s1/p1", "s1/p1", "40pt")).unwrap();
    session.cancel_trial();
    assert_eq!(session.selected(), object);
}

#[test]
fn 입혀_보다가_커서가_옮겨져도_처음의_자리로_돌아온다() {
    let mut session = ready();
    let picked = session.selected();
    session.begin_trial("글자 모양");
    session.move_caret(Motion::DocumentEnd, false);
    session.try_out(size("s1/p1@0", "s1/p1@2", "40pt")).unwrap();
    assert_eq!(session.selected(), picked);
    session.move_caret(Motion::DocumentEnd, false);
    session.cancel_trial();
    assert_eq!(session.selected(), picked);
}

#[test]
fn 조합하던_글자는_입혀_보기_전에_확정된다() {
    let mut session = workshop();
    select(&mut session, "s1/p1@0", "s1/p1@0");
    session.set_composing("한", Duration::from_secs(1)).unwrap();
    session.begin_trial("글자 모양");
    assert!(session.composing().is_none() && session.is_modified());
    session.cancel_trial();
    assert!(session.is_modified(), "친 글은 그만둬도 남는다");
}

#[test]
fn 시작하지_않았거나_끝난_뒤의_시도는_거절한다() {
    let mut session = ready();
    let before = session.document().clone();
    assert!(session.try_out(size("s1/p1@0", "s1/p1@2", "40pt")).is_err());
    assert!(session.try_typing(json!({ "bold": true })).is_err());
    session.begin_trial("글자 모양");
    session.cancel_trial();
    assert!(session.try_out(size("s1/p1@0", "s1/p1@2", "40pt")).is_err());
    assert!(*session.document() == before && !session.accept_trial());
}

#[test]
fn 시도한_뒤에_커서가_옮겨져도_이어_칠_모양을_받는다() {
    let mut session = workshop();
    select(&mut session, "s1/p1@2", "s1/p1@2");
    session.begin_trial("글자 모양");
    session.try_typing(json!({ "size": "30pt" })).unwrap();
    session.move_caret(Motion::Left, false);
    session.accept_trial();
    assert_eq!((session.caret().offset, shown(&session)), (2, json!("30pt")));
}

#[test]
fn 줄_끝에_선_커서는_그만둬도_줄_끝에_있다() {
    let bytes = hwpx(&[("<hp:t>가나다라마바사아자차카타파하</hp:t>", &[(0, 0), (10, 1600)])]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    session.move_caret(Motion::LineEnd, false);
    let place = |session: &mut Session| session.caret_place().map(|own| (own.top, own.x));
    let before = place(&mut session);
    session.begin_trial("문단 모양");
    session.cancel_trial();
    assert_eq!(place(&mut session), before);
}

#[test]
fn 입혀_보다가_저장하면_받은_것으로_친다() {
    let mut session = ready();
    session.begin_trial("글자 모양");
    session.try_out(size("s1/p1@0", "s1/p1@2", "40pt")).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("저장.hwpx");
    session.save_as(&path, false, true).unwrap();
    assert!(!session.is_trying() && !session.is_modified());
    assert_eq!(session.undo_name(), Some("글자 모양"));
    let mut saved = Session::open(&path, None, fonts()).unwrap();
    select(&mut saved, "s1/p1@0", "s1/p1@2");
    assert_eq!(shown(&saved), "40pt");
}

#[test]
fn 머리말에서_입혀_보고_그만둬도_나갈_자리는_들어온_자리다() {
    let mut session = workshop();
    session
        .run("page.header", json!({ "at": "s1/p1", "text": "머리말" }))
        .unwrap();
    select(&mut session, "s1/p2@1", "s1/p2@1");
    select(&mut session, "s1/p1/h1/p1@0", "s1/p1/h1/p1@1");
    session.begin_trial("글자 모양");
    session.leave_repeated();
    session.move_caret(Motion::DocumentEnd, false);
    session.cancel_trial();
    assert!(session.leave_repeated());
    let at = doocom_engine::Address::at(session.document(), session.caret());
    assert_eq!(at.to_string(), "s1/p2@1");
}
