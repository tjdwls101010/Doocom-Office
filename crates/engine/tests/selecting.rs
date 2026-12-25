//! 고르기와 고른 것 바꾸기. 사용자가 고르지 않은 것이 함께 지워지지 않아야 한다. 기대값은 손으로 만든 문서(`workshop`)의 짜임에서 왔다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{Motion, Selected, Session};
use doocom_model::position::Position;
use serde_json::{Value, json};
use std::time::Duration;

fn run(session: &mut Session, id: &str, params: Value) {
    session
        .run(id, params.clone())
        .unwrap_or_else(|error| panic!("{id} {params}: {error}"));
}

fn at(session: &Session, own: &str) -> Position {
    let (path, offset) = own.split_once('@').unwrap();
    let path = address(path).resolve(session.document()).unwrap();
    let offset = offset.parse().unwrap();
    Position { path, offset }
}

fn every(session: &Session) -> Vec<String> {
    session
        .document()
        .every_paragraph()
        .map(|(_, own)| own.plain_text())
        .collect()
}

/// `workshop`의 표의 첫 칸에 한 줄 두 칸짜리 안쪽 표 "가"·"나"를 넣은 것
fn nested() -> Session {
    let mut session = workshop();
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p4/t1/r2c1/p1", "rows": 1, "columns": 2, "text": [["가", "나"]] }),
    );
    session
}

const INNER: &str = "s1/p4/t1/r2c1/p1/t1/r1c1/p1";

#[test]
fn 안쪽_표에서_바깥_표의_다른_칸까지_고르면_그_칸들이지_표_전체가_아니다() {
    let table = "s1/p4/t1";
    for (from, to) in [(INNER, "s1/p4/t1/r2c2/p1"), ("s1/p4/t1/r2c2/p1", INNER)] {
        // 끌기와 ⇧화살표가 지나는 길과, 주소 둘로 고르는 길
        let extend: [fn(&mut Session, Position, Position); 2] = [
            |session, from, to| {
                session.move_to(from, false);
                session.move_to(to, true);
            },
            |session, from, to| session.select(from, to),
        ];
        for extend in extend {
            let mut session = nested();
            let (from, to) = (at(&session, &format!("{from}@0")), at(&session, &format!("{to}@1")));
            extend(&mut session, from, to);
            let Selected::Cells { table: own, cells, .. } = session.selected() else {
                panic!("{:?}", session.selected())
            };
            assert_eq!(
                (String::from(own), String::from(cells)),
                (table.into(), "r2c1:r2c2".into())
            );
            session.delete_backward().unwrap();
            assert!(every(&session).contains(&"부산".into()), "다른 칸은 그대로다");
            assert!(session.undo());
        }
    }
}

#[test]
fn 표의_캡션에서_칸까지_고르려_해도_표가_통째로_골라지지_않는다() {
    for (from, to) in [
        ("s1/p4/t1/caption/p1@1", "s1/p4/t1/r1c1/p1@1"),
        ("s1/p4/t1/r1c1/p1@1", "s1/p4/t1/caption/p1@1"),
    ] {
        let mut session = workshop();
        let before = every(&session);
        let (from, to) = (at(&session, from), at(&session, to));
        session.select(from.clone(), to);
        // 고르기 시작한 글 안에서만 늘어난다.
        let range = session.selection().unwrap();
        assert!(
            range.start.path == from.path && range.end.path == from.path,
            "{range:?}"
        );
        session.delete_backward().unwrap();
        assert_eq!(every(&session).len(), before.len(), "표도 칸도 그대로다");
    }
}

#[test]
fn 칸을_넘어_끌었다가_돌아오면_처음의_글이_골라진다() {
    let mut session = workshop();
    let (start, end) = (at(&session, "s1/p4/t1/r2c1/p1@0"), at(&session, "s1/p4/t1/r2c1/p1@1"));
    let other = at(&session, "s1/p4/t1/r2c2/p1@1");
    session.move_to(start.clone(), false);
    session.move_to(other, true);
    assert!(matches!(session.selected(), Selected::Cells { .. }));
    session.move_to(end.clone(), true);
    assert_eq!(session.selection(), Some(start..end));
}

#[test]
fn 머리말에서_본문까지는_고를_수_없다() {
    let mut session = workshop();
    run(&mut session, "page.header", json!({ "at": "s1/p1", "text": "머리" }));
    let header = session.caret().clone();
    let before = every(&session);
    let body = at(&session, "s1/p2@2");
    session.select(header, body);
    session.delete_backward().unwrap();
    assert!(
        every(&session).contains(&"머리".into()),
        "보이지 않는 머리말이 지워지지 않는다"
    );
    assert_eq!(every(&session).len(), before.len());
}

/// 두 낱말을 함께 고를 때 앞뒤는 문서의 차례로 정한다.
#[test]
fn 두_범위를_함께_고르면_앞의_처음부터_뒤의_끝까지다() {
    let mut session = workshop();
    let cell = at(&session, "s1/p4/t1/r1c1/p1@0")..at(&session, "s1/p4/t1/r1c1/p1@2");
    let after = at(&session, "s1/p5@0")..at(&session, "s1/p5@2");
    let before = at(&session, "s1/p2@0")..at(&session, "s1/p2@2");
    for (first, now, start, end) in [
        (&cell, &after, "s1/p4@0", "s1/p5@2"),
        (&after, &cell, "s1/p4@0", "s1/p5@2"),
        (&before, &cell, "s1/p2@0", "s1/p4@1"),
        (&cell, &before, "s1/p2@0", "s1/p4@1"),
        (&before, &after, "s1/p2@0", "s1/p5@2"),
    ] {
        session.select_both(first.clone(), now.clone());
        assert_eq!(session.selection(), Some(at(&session, start)..at(&session, end)));
    }
}

/// 첫 구역이 비어 있고 둘째 구역에 글이 있다.
fn blank_first_section() -> Session {
    let mut session = workshop();
    run(&mut session, "section.split", json!({ "at": "s1/p7@0" }));
    run(
        &mut session,
        "text.delete",
        json!({ "from": "s1/p1@0", "to": "s1/p6", "objects": true }),
    );
    assert_eq!(texts(&session), ["", "끝"]);
    session
}

#[test]
fn 첫_구역이_비어도_모두_고르고_치면_처음에_들어간다() {
    let mut session = blank_first_section();
    session.select_all();
    session.type_text("새", Duration::ZERO).unwrap();
    assert_eq!(texts(&session), ["새", ""]);
    assert!(session.undo());
    assert_eq!(texts(&session), ["", "끝"], "되돌리기 한 번이다");
}

#[test]
fn 구역이_여럿이어도_모두_고르고_붙인다() {
    for make in [blank_first_section as fn() -> Session, || {
        let mut session = workshop();
        run(&mut session, "section.split", json!({ "at": "s1/p6@0" }));
        session
    }] {
        let mut session = make();
        session.select_all();
        let Selected::Text { from, to } = session.selected() else {
            panic!()
        };
        run(
            &mut session,
            "text.paste",
            json!({ "from": from, "to": to, "text": "새 글" }),
        );
        assert_eq!(texts(&session), ["새 글", ""]);
    }
}

#[test]
fn 여러_구역을_개요로_만들면_구역마다_번호가_있다() {
    let mut session = workshop();
    run(&mut session, "section.split", json!({ "at": "s1/p6@0" }));
    run(&mut session, "list.outline", json!({ "from": "s1/p2", "to": "s2/p2" }));
    let sections = &session.document().sections;
    assert!(sections.iter().all(|own| own.outline.is_some()));
}

/// 왼쪽 칸은 한 줄이고 오른쪽 칸은 두 쪽을 넘게 길어, 표의 둘째 줄이 셋째 쪽에 있다.
#[test]
fn 표의_줄이_여러_쪽에_걸쳐도_다음_줄을_찾아간다() {
    let mut session = workshop();
    let long = vec!["긴 글"; 14].join("\n");
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p7", "rows": 2, "columns": 2, "text": [["짧다", ""], ["아래", "끝"]] }),
    );
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p7/t1/r1c2/p1@0", "text": long }),
    );
    run(
        &mut session,
        "object.format",
        json!({ "object": "s1/p7/t1", "set": { "as_character": false } }),
    );
    let page = |session: &mut Session, own: &str| {
        let own = at(session, own);
        session.move_to(own, false);
        session.caret_place().unwrap().page
    };
    let (first, last) = (
        page(&mut session, "s1/p7/t1/r1c1/p1@0"),
        page(&mut session, "s1/p7/t1/r2c1/p1@0"),
    );
    assert!(last >= first + 2, "{first} {last}");
    session.move_caret(Motion::Up, false);
    assert_eq!(session.caret().clone(), at(&session, "s1/p7/t1/r1c1/p1@0"));
    session.move_caret(Motion::Down, false);
    assert_eq!(session.caret().clone(), at(&session, "s1/p7/t1/r2c1/p1@0"));
}

#[test]
fn 고른_글과_같은_글을_붙여도_이어_친_글이_그것을_지우지_않는다() {
    let mut session = workshop();
    let (from, to) = (at(&session, "s1/p2@0"), at(&session, "s1/p2@2"));
    session.select(from, to);
    let text = texts(&session)[1].clone();
    run(
        &mut session,
        "text.paste",
        json!({ "from": "s1/p2@0", "to": "s1/p2@2", "text": "바사" }),
    );
    session.type_text("!", Duration::ZERO).unwrap();
    assert_eq!(texts(&session)[1], text.replacen("바사", "바사!", 1));
}

#[test]
fn 셀_블록에서_이어_고르면_처음_고른_칸부터다() {
    let mut session = workshop();
    let table = || "s1/p4/t1".to_owned().try_into().unwrap();
    session
        .select_cells(&table(), Some("r2c1:r2c2".to_owned().try_into().unwrap()))
        .unwrap();
    let last = address("s1/p4/t1/r3c2/p1").resolve(session.document()).unwrap();
    session.move_to(Position { path: last, offset: 0 }, true);
    let doocom_engine::Selected::Cells { cells, .. } = session.selected() else {
        panic!("{:?}", session.selected())
    };
    assert_eq!(String::from(cells), "r2c1:r3c2");
}
