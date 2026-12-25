//! 되돌리기의 이름과, 되돌린 뒤에 되살아나는 것과, 바뀐 곳. 기대값은 손으로 만든 문서(`workshop`)의 짜임에서 왔다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{Password, PasteStyle, Selected, Session};
use serde_json::{Value, json};
use std::time::Duration;

fn run(session: &mut Session, id: &str, params: Value) {
    session
        .run(id, params.clone())
        .unwrap_or_else(|error| panic!("{id} {params}: {error}"));
}

fn seconds(own: u64) -> Duration {
    Duration::from_secs(own)
}

/// 방금 되돌리거나 다시 실행해 바뀐 문단들
fn touched(session: &Session) -> Vec<String> {
    session.touched().iter().map(ToString::to_string).collect()
}

fn pick(session: &mut Session, cells: &str) {
    let table = "s1/p4/t1".to_owned().try_into().unwrap();
    session
        .select_cells(&table, Some(cells.to_owned().try_into().unwrap()))
        .unwrap();
}

#[test]
fn 기록마다_한_일의_이름이_있다() {
    let mut session = workshop();
    assert_eq!((session.undo_name(), session.redo_name()), (None, None));
    let last = |session: &Session| session.undo_name().unwrap().to_owned();
    run(
        &mut session,
        "cell.merge",
        json!({ "table": "s1/p4/t1", "cells": "r2c1:r2c2" }),
    );
    assert_eq!(last(&session), "셀 합치기");
    session.type_text("가", seconds(1)).unwrap();
    session.type_text("나", seconds(1)).unwrap();
    assert_eq!(last(&session), "입력");
    session.delete_backward().unwrap();
    assert_eq!(last(&session), "지우기");
    session.set_password(Some(Password::new("abc123"))).unwrap();
    assert_eq!(last(&session), "암호 걸기");
    session.set_password(None).unwrap();
    assert_eq!(last(&session), "암호 풀기");
    session.set_composing("다", seconds(9)).unwrap();
    session.commit_composing();
    assert_eq!(last(&session), "입력");
    // 여러 명령은 첫 명령의 이름이고, 부르는 쪽이 이름을 줄 수 있다.
    let ops = || {
        serde_json::from_value(json!([
            { "do": "text.insert", "with": { "at": "s1/p1", "text": "!" } },
            { "do": "para.format", "with": { "from": "s1/p1", "to": "s1/p1", "set": { "alignment": "center" } } }
        ]))
        .unwrap()
    };
    session.run_all(ops(), None).unwrap();
    assert_eq!(last(&session), "글 넣기");
    session.run_all(ops(), Some("문단 모양")).unwrap();
    assert_eq!(last(&session), "문단 모양");
    // 되돌리면 그 이름이 다시 실행으로 옮겨 간다.
    assert!(session.undo());
    assert_eq!(
        (session.undo_name(), session.redo_name()),
        (Some("글 넣기"), Some("문단 모양"))
    );
    assert!(session.redo());
    assert_eq!((session.undo_name(), session.redo_name()), (Some("문단 모양"), None));
}

#[test]
fn 되돌리면_고른_칸과_개체가_되살아난다() {
    let mut session = workshop();
    pick(&mut session, "r2c1:r3c2");
    let cells = session.selected();
    session.delete_backward().unwrap();
    assert!(session.undo());
    assert_eq!(session.selected(), cells);
    let picture: doocom_engine::ObjectAddress = "s1/p5/o1".to_owned().try_into().unwrap();
    session.select_object(&picture).unwrap();
    session.delete_forward().unwrap();
    assert!(matches!(session.selected(), Selected::Caret { .. }));
    assert!(session.undo());
    assert_eq!(session.selected(), Selected::Object { object: picture });
    assert!(session.redo());
    assert!(
        matches!(session.selected(), Selected::Caret { .. }),
        "지운 것을 고른 채로 두지 않는다"
    );
}

#[test]
fn 되돌리면_바뀐_곳을_그_문서의_주소로_준다() {
    let mut session = workshop();
    assert!(touched(&session).is_empty());
    // 문단을 나눈 것을 되돌리면 이어진 문단, 다시 실행하면 나뉜 두 문단
    run(&mut session, "text.insert", json!({ "at": "s1/p2@3", "text": "\n" }));
    session.undo();
    assert_eq!(touched(&session), ["s1/p2"]);
    session.redo();
    assert_eq!(touched(&session), ["s1/p2", "s1/p3"]);
    session.undo();
    // 문단 둘을 지운 것을 되돌리면 되살아난 문단들, 다시 실행하면 이어진 문단
    run(
        &mut session,
        "text.delete",
        json!({ "from": "s1/p1@6", "to": "s1/p3@0" }),
    );
    session.undo();
    assert_eq!(touched(&session), ["s1/p1", "s1/p2", "s1/p3"]);
    session.redo();
    assert_eq!(touched(&session), ["s1/p1"]);
    session.undo();
    // 표의 칸 하나만 바뀌었으면 표가 놓인 문단이 아니라 그 칸이다.
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p4/t1/r2c2/p1", "text": "!" }),
    );
    session.undo();
    assert_eq!(touched(&session), ["s1/p4/t1/r2c2/p1"]);
    // 떨어진 두 곳을 한꺼번에 바꾼 것은 둘 다 준다. 사이의 문단은 아니다.
    run(
        &mut session,
        "text.replace",
        json!({ "find": { "text": "상자" }, "replace": "함" }),
    );
    session.undo();
    assert_eq!(touched(&session), ["s1/p5"]);
}

#[test]
fn 줄을_더한_것을_되돌리고_다시_실행하면_표를_보인다() {
    let mut session = workshop();
    run(
        &mut session,
        "table.insert_rows",
        json!({ "table": "s1/p4/t1", "row": 2, "side": "below" }),
    );
    session.undo();
    assert_eq!(touched(&session), ["s1/p4"]);
    session.redo();
    assert_eq!(touched(&session), ["s1/p4"]);
}

#[test]
fn 통째로_사라진_문단은_그_자리의_이웃으로_말한다() {
    let bytes = hwpx(&[
        ("<hp:t>가</hp:t>", &[]),
        ("<hp:t>나</hp:t>", &[]),
        ("<hp:t>다</hp:t>", &[]),
    ]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    // 둘째 문단을 새로 끼운 것을 되돌리면 그 문단은 없다. 그 자리에 온 문단이 보여야 한다.
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p2@0", "text": "새 문단\n" }),
    );
    session.undo();
    let own = touched(&session);
    assert!(own == ["s1/p2"] || own == ["s1/p3"], "{own:?}");
}

#[test]
fn 이어_친_글은_친_곳이_모두_바뀐_곳이다() {
    let mut session = workshop();
    session.type_text("가\n", seconds(1)).unwrap();
    session.undo();
    assert_eq!(touched(&session), ["s1/p1"]);
    session.redo();
    assert_eq!(touched(&session), ["s1/p1", "s1/p2"]);
    // 새로 고치면 앞의 답은 낡은 것이다.
    session.type_text("나", seconds(5)).unwrap();
    assert!(touched(&session).is_empty());
}

#[test]
fn 바뀐_곳이_놓인_네모를_준다() {
    let bytes = hwpx(&[
        ("<hp:t>가</hp:t>", &[(0, 0)]),
        ("<hp:t>나</hp:t>", &[(0, 1600)]),
        ("<hp:t>다</hp:t>", &[(0, 3200)]),
    ]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    assert!(session.touched_areas(0..1).is_empty());
    run(&mut session, "text.insert", json!({ "at": "s1/p2@1", "text": "라마" }));
    session.undo();
    // 여백 1000에 본문이 2000에서 시작하고 줄마다 1600이다.
    let own: Vec<_> = session
        .touched_areas(0..1)
        .iter()
        .map(|own| (own.page, own.x, own.top, own.width, own.height))
        .collect();
    assert_eq!(own, [(0, 1000.0, 3600.0, 1000.0, 1000.0)]);
    session.redo();
    assert_eq!(session.touched_areas(0..1)[0].width, 3000.0);
}

#[test]
fn 표를_바꾼_것은_표의_네모까지_준다() {
    let mut session = workshop();
    run(
        &mut session,
        "table.insert_rows",
        json!({ "table": "s1/p4/t1", "row": 2, "side": "below" }),
    );
    session.undo();
    let areas = session.touched_areas(0..1);
    let page = areas.first().unwrap().page;
    let table = session
        .geometry(page)
        .objects
        .into_iter()
        .find(|own| own.object.to_string() == "s1/p4/t1")
        .unwrap();
    assert!(
        areas
            .iter()
            .any(|own| (own.top / 100.0, own.height / 100.0) == (table.y, table.height))
    );
}

#[test]
fn 칸의_크기를_바꾼_뒤에도_되돌리고_다시_실행한_뒤에도_고른_칸이_남는다() {
    let mut session = workshop();
    pick(&mut session, "r2c1:r3c2");
    let cells = session.selected();
    run(
        &mut session,
        "table.resize_rows",
        json!({ "table": "s1/p4/t1", "from": 2, "to": 3, "height": "20mm" }),
    );
    assert_eq!(session.selected(), cells);
    session.undo();
    assert_eq!(session.selected(), cells);
    session.redo();
    assert_eq!(session.selected(), cells);
}

#[test]
fn 칸에_붙인_것을_되돌리고_다시_붙이면_같은_칸에_들어간다() {
    let mut session = workshop();
    pick(&mut session, "r2c1:r2c2");
    let copied = session.copy().unwrap();
    pick(&mut session, "r3c1:r3c2");
    let paste = |session: &mut Session| {
        session.paste(&copied, PasteStyle::Keep).unwrap();
    };
    paste(&mut session);
    let once = session.document().clone();
    session.undo();
    paste(&mut session);
    assert!(*session.document() == once);
}

/// 캡션이 없는 2×2 표 하나. 줄을 끝에 더하면 옛 칸의 순번이 모두 그대로다.
fn plain_table() -> Session {
    let mut session = Session::from_bytes(&hwpx(&[("<hp:t>가</hp:t>", &[])]), fonts()).unwrap();
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p1", "rows": 2, "columns": 2, "as_character": true, "text": [["a", "b"], ["c", "d"]] }),
    );
    session
}

#[test]
fn 표의_끝에_줄을_더하면_커서가_새_줄에_있고_이어_친_글이_옛_칸을_지우지_않는다() {
    let mut session = plain_table();
    let table: doocom_engine::ObjectAddress = "s1/p1/t1".to_owned().try_into().unwrap();
    let texts = |session: &Session| -> Vec<String> {
        let own = session.document().every_paragraph();
        own.map(|(_, own)| own.plain_text())
            .filter(|own| !own.is_empty())
            .collect()
    };
    for picks in [true, false] {
        if picks {
            session
                .select_cells(&table, Some("r2c1".to_owned().try_into().unwrap()))
                .unwrap();
        }
        run(
            &mut session,
            "table.insert_rows",
            json!({ "table": "s1/p1/t1", "row": 2, "side": "below" }),
        );
        for again in [false, true] {
            if again {
                session.undo();
                session.redo();
            }
            assert!(
                matches!(session.selected(), Selected::Caret { ref at } if at.to_string().starts_with("s1/p1/t1/r3c")),
                "{:?}",
                session.selected()
            );
        }
        session.type_text("X", seconds(9)).unwrap();
        assert!(
            ["a", "b", "c", "d", "X"]
                .iter()
                .all(|own| texts(&session).iter().any(|text| text == own)),
            "{:?}",
            texts(&session)
        );
        session.undo();
        session.undo();
    }
}

#[test]
fn 안내문을_고친_뒤에_친_글은_누름틀을_채운다() {
    let mut session = workshop_with_fields();
    run(
        &mut session,
        "field.format",
        json!({ "field": { "at": "s1/p8@3" }, "set": { "guide": "새 안내" } }),
    );
    session.type_text("홍", seconds(1)).unwrap();
    let own = serde_json::to_value(session.fields(None, 100, None).unwrap()).unwrap();
    assert_eq!(
        (&own["fields"][0]["text"], &own["fields"][0]["filled"]),
        (&json!("홍"), &json!(true))
    );
}

#[test]
fn 구역을_나눈_것을_되돌리면_뒤_구역은_바뀐_곳이_아니다() {
    let mut session = workshop();
    for at in ["s1/p5", "s1/p3"] {
        run(&mut session, "section.split", json!({ "at": at }));
    }
    run(&mut session, "section.split", json!({ "at": "s1/p2" }));
    session.undo();
    let own = touched(&session);
    assert!(
        !own.is_empty() && own.iter().all(|own| ["s1/p1", "s1/p2"].contains(&&own[..])),
        "{own:?}"
    );
    session.redo();
    let own = touched(&session);
    assert!(
        own.iter().all(|own| own.starts_with("s1/") || own.starts_with("s2/")),
        "{own:?}"
    );
}

#[test]
fn 오려_두기는_지우기가_아니라_오려_두기다() {
    let mut session = workshop();
    pick(&mut session, "r2c1:r2c2");
    session.cut().unwrap();
    assert_eq!(session.undo_name(), Some("오려 두기"));
    session.delete_backward().unwrap();
    session.undo();
    session
        .select_object(&"s1/p5/o1".to_owned().try_into().unwrap())
        .unwrap();
    session.cut().unwrap();
    assert_eq!(session.undo_name(), Some("오려 두기"));
}

#[test]
fn 바뀐_곳이_많으면_보고_있는_쪽의_것을_준다() {
    let text = "가\n".repeat(400);
    let mut session = Session::from_bytes(&hwpx(&[("<hp:t>가</hp:t>", &[])]), fonts()).unwrap();
    run(&mut session, "text.insert", json!({ "at": "s1/p1", "text": text }));
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p1", "to": "s1/p400", "set": { "bold": true } }),
    );
    session.undo();
    let pages = |own: Vec<doocom_layout::Area>| {
        own.iter()
            .map(|own| own.page)
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(pages(session.touched_areas(40..42)), [40, 41].into());
    // 보는 쪽에 없으면 한 쪽의 것만이다.
    assert_eq!(pages(session.touched_areas(5000..5001)).len(), 1);
}
