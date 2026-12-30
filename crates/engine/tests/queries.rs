//! 화면이 묻는 것과, 화면이 바라는 나머지 명령

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{FileFormat, ObjectAddress, Session};
use doocom_geom::unit::HwpUnit;
use doocom_model::{number::*, object::*, paragraph::*, position::*, section_setup::*, style::*};
use serde_json::{Value, json};
use std::time::Instant;

fn run(session: &mut Session, id: &str, params: Value) -> doocom_engine::Outcome {
    session
        .run(id, params.clone())
        .unwrap_or_else(|error| panic!("{id} {params}: {error}"))
}

fn at(paragraph: usize, offset: usize) -> Position {
    Position {
        path: ParagraphPath::body(0, paragraph),
        offset,
    }
}

fn ask(session: &mut Session, name: &str, params: Value) -> Value {
    session
        .query(name, params.clone())
        .unwrap_or_else(|error| panic!("{name} {params}: {error}"))
}

fn select_object(session: &mut Session, object: &str) {
    session.select_object(&object.to_owned().try_into().unwrap()).unwrap();
}

fn control(session: &Session, object: &str) -> Control {
    let place = ObjectAddress::try_from(object.to_owned())
        .unwrap()
        .resolve(session.document())
        .unwrap();
    let own = session.document().paragraph(&place.path).unwrap();
    Control::clone(own.controls().find(|(offset, _)| *offset == place.offset).unwrap().1)
}

/// 물은 인자를 그대로 명령에 주면 아무것도 바뀌지 않아야 한다. 그래야 대화상자가 손댄 값만 바꿔 보낼 수 있다.
#[test]
fn 지금_값을_물어_그대로_부르면_문서가_그대로다() {
    let mut session = workshop();
    run(&mut session, "page.number", json!({ "at": "s1/p1" }));
    run(
        &mut session,
        "column.format",
        json!({ "at": "s1/p1", "set": { "count": 2 } }),
    );
    run(
        &mut session,
        "object.caption",
        json!({ "object": "s1/p5/o1", "caption": {}, "text": "그림" }),
    );
    session.move_to(at(1, 2), false);
    for id in [
        "char.format",
        "para.format",
        "style.apply",
        "page.setup",
        "section.format",
        "column.format",
        "page.number",
        "page.hide",
        "number.restart",
        "note.format",
        "document.information",
    ] {
        same_after(&mut session, id);
    }
    session.move_to(at(2, 0), false);
    session.move_to(at(2, 2), true);
    same_after(&mut session, "char.format");
    session
        .select_cells(
            &"s1/p4/t1".to_owned().try_into().unwrap(),
            Some("r2c1:r2c1".to_owned().try_into().unwrap()),
        )
        .unwrap();
    for id in [
        "table.format",
        "table.resize",
        "cell.format",
        "table.resize_columns",
        "table.resize_rows",
    ] {
        same_after(&mut session, id);
    }
    select_object(&mut session, "s1/p5/o1");
    for id in [
        "object.format",
        "object.resize",
        "object.turn",
        "object.caption",
        "picture.format",
        "picture.crop",
    ] {
        same_after(&mut session, id);
    }
    select_object(&mut session, "s1/p5/o2");
    same_after(&mut session, "shape.format");
}

fn same_after(session: &mut Session, id: &str) {
    let before = session.document().clone();
    let own = session.properties(id).unwrap_or_else(|error| panic!("{id}: {error}"));
    assert!(own.mixed.is_empty(), "{id}: {:?}", own.mixed);
    let picked = session.selected();
    run(session, id, own.params.clone());
    assert!(*session.document() == before, "{id}: {}", own.params);
    assert_eq!(session.selected(), picked, "{id}: 고른 것이 풀렸다");
}

#[test]
fn 섞인_값과_테두리와_번호의_지금_값을_준다() {
    let mut session = workshop();
    // 굵은 14pt 첫 문단과 10pt 둘째 문단
    session.move_to(at(0, 1), false);
    session.move_to(at(1, 2), true);
    let own = session.properties("char.format").unwrap();
    assert_eq!(own.mixed, ["bold", "size"]);
    assert_eq!(
        (own.params["from"].clone(), own.params["to"].clone()),
        (json!("s1/p1@1"), json!("s1/p2@2"))
    );
    session.move_to(at(2, 1), false);
    let own = session.properties("list.number").unwrap().params;
    assert_eq!((own["level"].clone(), own["start"].clone()), (json!(1), json!(1)));
    assert_eq!(
        own["levels"][1],
        json!({ "format": "^2.", "number": "hangul_syllable" })
    );
    run(
        &mut session,
        "cell.border",
        json!({ "table": "s1/p4/t1", "cells": "r2c1", "edges": ["right", "diagonal_up"], "line": { "color": "#FF0000" } }),
    );
    session
        .select_cells(
            &"s1/p4/t1".to_owned().try_into().unwrap(),
            Some("r2c1:r3c2".to_owned().try_into().unwrap()),
        )
        .unwrap();
    let own = session.properties("cell.border").unwrap();
    // 안쪽 세로 선은 위 줄만 빨갛고, 대각선은 한 칸에만 있다.
    assert_eq!(own.mixed, ["diagonal_up", "inside_vertical"]);
    let lines = &own.details.as_ref().unwrap()["lines"];
    assert_eq!(lines["diagonal_down"], json!("none"));
    assert_eq!(
        lines["top"],
        json!({ "kind": "solid", "width": "0.12mm", "color": "#000000" })
    );
    // params 자체는 cell.border에 그대로 부를 수 있다.
    let before = session.document().clone();
    run(&mut session, "cell.border", own.params.clone());
    assert!(*session.document() == before);
    let error = session.properties("text.insert").unwrap_err().to_string();
    assert!(error.contains("char.format"), "{error}");
}

#[test]
fn 커서와_고른_것이_무엇인지_말한다() {
    let mut session = workshop();
    let own = ask(&mut session, "context", json!({}));
    assert_eq!(
        (
            own["table"].clone(),
            own["object"].clone(),
            own["selected"]["kind"].clone()
        ),
        (json!(null), json!(null), json!("caret"))
    );
    session
        .select_cells(
            &"s1/p4/t1".to_owned().try_into().unwrap(),
            Some("r2c1:r3c2".to_owned().try_into().unwrap()),
        )
        .unwrap();
    let own = ask(&mut session, "context", json!({}));
    assert_eq!(
        (own["table"].clone(), own["cells"].clone(), own["cell"].clone()),
        (json!("s1/p4/t1"), json!([2, 2]), json!("r3c2"))
    );
    select_object(&mut session, "s1/p5/o1");
    assert_eq!(
        ask(&mut session, "context", json!({}))["object"],
        json!({ "object": "s1/p5/o1", "kind": "picture" })
    );
    // 글상자 안에 커서가 있으면 그 글상자다.
    let inside = ParagraphPath::inside(&at(4, 5), 0, 0);
    session.move_to(
        Position {
            path: inside,
            offset: 1,
        },
        false,
    );
    assert_eq!(
        ask(&mut session, "context", json!({}))["object"],
        json!({ "object": "s1/p5/o2", "kind": "text_box" })
    );
}

#[test]
fn f5는_칸을_고르고_다시_누르면_표_전체다() {
    let mut session = workshop();
    assert!(!session.select_block());
    let cell = ParagraphPath::inside(&at(3, 0), 2, 0);
    session.move_to(Position { path: cell, offset: 0 }, false);
    for expected in ["r2c1", "r1c1:r3c3"] {
        assert!(session.select_block());
        let own = serde_json::to_value(session.selected()).unwrap();
        assert_eq!(own["cells"], json!(expected));
    }
}

#[test]
fn 개요와_스타일과_글꼴과_통계를_준다() {
    let mut session = Session::new(FileFormat::Hwpx, fonts());
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p1", "text": "사업\n본문 글\n배경\n둘째" }),
    );
    for (paragraph, style) in [("s1/p1", "개요 1"), ("s1/p3", "개요 2"), ("s1/p4", "개요 2")] {
        run(
            &mut session,
            "style.apply",
            json!({ "from": paragraph, "to": paragraph, "style": style }),
        );
    }
    run(&mut session, "page.break", json!({ "at": "s1/p4" }));
    assert_eq!(
        ask(&mut session, "outline", json!({})),
        json!([
            { "at": "s1/p1", "level": 1, "label": "1.", "text": "사업", "page": 1 },
            { "at": "s1/p3", "level": 2, "label": "가.", "text": "배경", "page": 1 },
            { "at": "s1/p4", "level": 2, "label": "나.", "text": "둘째", "page": 2 }
        ])
    );
    let styles = ask(&mut session, "styles", json!({}));
    assert_eq!(
        styles[17],
        json!({ "name": "차례 제목", "english_name": "TOC Heading", "kind": "paragraph", "font": "함초롬돋움", "size": "16pt", "bold": false, "italic": false, "color": "#2E74B5", "next": "차례 제목" })
    );
    assert_eq!(
        ask(&mut session, "fonts", json!({})),
        json!(["함초롬돋움", "함초롬바탕"])
    );
    let own = ask(&mut session, "statistics", json!({}));
    // 사업, 본문 글, 배경, 둘째
    assert_eq!(
        [
            &own["characters"],
            &own["characters_without_spaces"],
            &own["words"],
            &own["pages"]
        ],
        [10, 9, 5, 2]
    );
}

#[test]
fn 찾은_곳의_쪽과_앞뒤의_글을_준다() {
    let mut session = workshop();
    run(&mut session, "page.break", json!({ "at": "s1/p4" }));
    let own = ask(&mut session, "find", json!({ "find": { "text": "아자" } }));
    assert_eq!(
        own,
        json!([{ "from": "s1/p2@3", "to": "s1/p2@5", "text": "아자", "page": 1, "before": "바사 ", "after": "차" }])
    );
    let own = ask(&mut session, "find", json!({ "find": { "text": "서울" } }));
    assert_eq!(
        (own[0]["from"].clone(), own[0]["page"].clone()),
        (json!("s1/p4/t1/r2c2/p1@0"), json!(2))
    );
}

#[test]
fn 표의_선이_놓인_자리를_주고_그_선을_끌어_옮긴다() {
    let mut session = workshop();
    let pages = session.pages().iter().len();
    let all: Vec<_> = (0..pages).map(|page| session.geometry(page)).collect();
    let table = all.iter().find_map(|own| own.tables.first()).unwrap();
    // 칸의 너비가 3000, 2000, 4000이므로 경계는 30, 50, 90pt 떨어져 있다.
    let left = table.columns[0].1;
    let lines: Vec<(u16, f64)> = table.columns.iter().map(|(border, x)| (*border, x - left)).collect();
    assert_eq!(lines, [(0, 0.0), (1, 30.0), (2, 50.0), (3, 90.0)]);
    assert_eq!(table.rows.len(), 4);
    // "이름"은 두 칸을 합친 첫 칸의 글이라 안 여백 1pt 뒤에서 시작하고, 첫 줄과 둘째 줄의 경계를 넘지 않는다.
    let page = all.iter().find(|own| !own.tables.is_empty()).unwrap();
    let name = *page
        .text
        .iter()
        .find(|own| own.x > left && own.y >= table.rows[0].1)
        .unwrap();
    assert_eq!(name.x - left, 1.0);
    assert!(name.width > 10.0 && name.width < 50.0, "{name:?}");
    assert!(
        name.y >= table.rows[0].1 && name.y + name.height <= table.rows[1].1,
        "{name:?} {:?}",
        table.rows
    );
    // 빈 칸에도 줄은 있다. 칸의 줄 일곱에 캡션, 그 쪽에 놓인 글상자와 각주의 줄이 더해진다.
    assert!(page.text.iter().any(|own| own.width == 0.0) && page.text.len() >= 8);
    // 표 바로 아래 문단의 글도 든다. 표에 붙어 있어 경계와 헷갈린다.
    let bottom = table.rows[3].1;
    assert!(
        page.text.iter().any(|own| own.y >= bottom && own.y < bottom + 16.0),
        "{bottom} {:?}",
        page.text
    );
    let picture = all
        .iter()
        .flat_map(|own| &own.objects)
        .find(|own| own.kind == "picture")
        .unwrap();
    assert_eq!((picture.width, picture.height), (30.0, 15.0));
    let widths = |session: &Session| -> Vec<i32> {
        control(session, "s1/p4/t1")
            .table
            .unwrap()
            .column_widths()
            .iter()
            .map(|own| own.0)
            .collect()
    };
    run(
        &mut session,
        "table.move_border",
        json!({ "table": "s1/p4/t1", "axis": "column", "border": 1, "by": "5pt" }),
    );
    assert_eq!(widths(&session), [3500, 1500, 4000], "안쪽 경계는 양옆이 주고받는다");
    run(
        &mut session,
        "table.move_border",
        json!({ "table": "s1/p4/t1", "axis": "column", "border": 3, "by": "-10pt" }),
    );
    assert_eq!(widths(&session), [3500, 1500, 3000], "바깥 경계는 표를 줄인다");
    run(
        &mut session,
        "table.move_border",
        json!({ "table": "s1/p4/t1", "axis": "row", "border": 1, "by": "8pt" }),
    );
    let heights: Vec<i32> = control(&session, "s1/p4/t1")
        .table
        .unwrap()
        .row_heights()
        .iter()
        .map(|own| own.0)
        .collect();
    assert_eq!(heights, [2000, 1200, 1500]);
    let error = session
        .run(
            "table.move_border",
            json!({ "table": "s1/p4/t1", "axis": "column", "border": 1, "by": "50pt" }),
        )
        .unwrap_err();
    assert!(error.to_string().contains("1mm"), "{error}");
    // 여러 칸을 함께 키우면 저마다 그만큼이고, 다음 칸이 모두 내준다. [3500, 1500, 3000]
    run(
        &mut session,
        "table.move_border",
        json!({ "table": "s1/p4/t1", "axis": "column", "from": 1, "border": 2, "by": "2pt" }),
    );
    assert_eq!(widths(&session), [3700, 1700, 2600]);
    run(
        &mut session,
        "table.move_border",
        json!({ "table": "s1/p4/t1", "axis": "column", "from": 1, "border": 3, "by": "1pt" }),
    );
    assert_eq!(widths(&session), [3800, 1800, 2700]);
    for (params, word) in [
        (
            json!({ "table": "s1/p4/t1", "axis": "column", "from": 3, "border": 2, "by": "1pt" }),
            "from",
        ),
        (
            json!({ "table": "s1/p4/t1", "axis": "column", "border": 3, "by": "500pt" }),
            "용지보다",
        ),
        (
            json!({ "table": "s1/p4/t1", "axis": "row", "border": 3, "by": "500pt" }),
            "본문보다",
        ),
    ] {
        let error = session.run("table.move_border", params).unwrap_err();
        assert!(error.to_string().contains(word), "{error}");
    }
}

#[test]
fn 점을_눌러_그림과_글상자를_고른다() {
    let mut session = workshop();
    let pages = session.pages().iter().len();
    let places: Vec<_> = (0..pages)
        .flat_map(|page| session.geometry(page).objects.into_iter().map(move |own| (page, own)))
        .collect();
    let place = |kind: &str| places.iter().find(|(_, own)| own.kind == kind).unwrap().clone();
    // 물음은 포인트로 답하고, 점은 HWPUNIT으로 받는다.
    let (page, picture) = place("picture");
    assert!(session.select_object_at(page, (picture.x + 10.0) * 100.0, (picture.y + 7.0) * 100.0));
    assert_eq!(
        serde_json::to_value(session.selected()).unwrap(),
        json!({ "kind": "object", "object": "s1/p5/o1" })
    );
    let (page, text_box) = place("text_box");
    let middle = ((text_box.x + 15.0) * 100.0, (text_box.y + 7.5) * 100.0);
    assert!(!session.select_object_at(page, middle.0, middle.1), "안쪽은 글이다");
    assert!(
        session.select_object_at(page, (text_box.x + 1.0) * 100.0, middle.1),
        "테두리는 상자다"
    );
    assert_eq!(
        serde_json::to_value(session.selected()).unwrap()["object"],
        json!("s1/p5/o2")
    );
    let (page, table) = place("table");
    assert!(!session.select_object_at(page, (table.x + 20.0) * 100.0, (table.y + 5.0) * 100.0));
}

#[test]
fn 누르기_전에_무엇이_골라질지_묻는다() {
    let mut session = workshop();
    let pages = session.pages().iter().len();
    let places: Vec<_> = (0..pages)
        .flat_map(|page| session.geometry(page).objects.into_iter().map(move |own| (page, own)))
        .collect();
    let place = |kind: &str| places.iter().find(|(_, own)| own.kind == kind).unwrap().clone();
    let ((on, picture), (page, text_box), (over, table)) = (place("picture"), place("text_box"), place("table"));
    let before = serde_json::to_value(session.selected()).unwrap();
    let mut at = |page: usize, x: f64, y: f64| {
        let own = session.pickable_at(page, x * 100.0, y * 100.0);
        own.map(|own| own.to_string())
    };
    assert_eq!(at(on, picture.x + 10.0, picture.y + 7.0).as_deref(), Some("s1/p5/o1"));
    assert_eq!(at(page, text_box.x + 15.0, text_box.y + 7.5), None, "안쪽은 글이다");
    assert_eq!(
        at(page, text_box.x + 1.0, text_box.y + 7.5).as_deref(),
        Some("s1/p5/o2")
    );
    assert_eq!(at(over, table.x + 20.0, table.y + 5.0), None, "표는 고르지 않는다");
    assert_eq!(
        serde_json::to_value(session.selected()).unwrap(),
        before,
        "묻기만 하면 고른 것이 그대로다"
    );
}

#[test]
fn 새_개체는_한글처럼_세어질_번호의_갈래를_갖는다() {
    let mut session = workshop();
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p2@0", "rows": 1, "columns": 1 }),
    );
    run(
        &mut session,
        "picture.insert",
        json!({ "at": "s1/p3", "data": PNG_TEXT }),
    );
    run(
        &mut session,
        "shape.insert",
        json!({ "at": "s1/p7", "kind": "ellipse", "width": "20pt", "height": "20pt" }),
    );
    let own = |object: &str| control(&session, object).frame.unwrap().numbering;
    assert_eq!(
        [own("s1/p2/t1"), own("s1/p3/o1"), own("s1/p7/o1")],
        [NumberKind::Table, NumberKind::Figure, NumberKind::Figure].map(Some)
    );
}

#[test]
fn 스타일을_지우면_그_문단은_모양을_지키고_저장된_줄도_남는다() {
    let mut session = workshop();
    run(&mut session, "style.create", json!({ "name": "셋째", "next": "제목" }));
    run(
        &mut session,
        "style.apply",
        json!({ "from": "s1/p2", "to": "s1/p2", "style": "제목" }),
    );
    run(
        &mut session,
        "style.apply",
        json!({ "from": "s1/p7", "to": "s1/p7", "style": "셋째" }),
    );
    let shapes = |session: &Session| session.document().sections[0].paragraphs[1].shapes().to_vec();
    let before = shapes(&session);
    run(&mut session, "style.delete", json!({ "style": "제목" }));
    let named = &session.document().styles.named;
    let names: Vec<&str> = named.iter().map(|own| &own.name[..]).collect();
    // 셋째의 다음 스타일이던 제목은 바탕글이 된다.
    assert_eq!((names, named[1].next), (vec!["바탕글", "셋째"], StyleId(0)));
    let style = |paragraph: usize| session.document().sections[0].paragraphs[paragraph].style;
    assert_eq!(
        (style(1), style(6), shapes(&session) == before),
        (StyleId(0), StyleId(1), true)
    );
    let error = session
        .run("style.delete", json!({ "style": "바탕글" }))
        .unwrap_err()
        .to_string();
    assert!(error.contains("style.edit"), "{error}");
}

#[test]
fn 지금_모양으로_스타일을_고친다() {
    let mut session = workshop();
    // 첫 문단은 굵은 14pt다.
    run(
        &mut session,
        "style.edit",
        json!({ "style": "바탕글", "like": "s1/p1" }),
    );
    let own = &session.styles()[0];
    assert!(own.bold && serde_json::to_value(own.size).unwrap() == json!("14pt"));
}

#[test]
fn 개체의_앞뒤를_바꾼다() {
    let mut session = workshop();
    let order = |session: &Session| -> Vec<i32> {
        ["s1/p4/t1", "s1/p5/o1", "s1/p5/o2"]
            .iter()
            .map(|own| control(session, own).frame.unwrap().z_order)
            .collect()
    };
    let rank = |session: &Session| {
        let own = order(session);
        let mut places: Vec<usize> = (0..own.len()).collect();
        places.sort_by_key(|at| (own[*at], *at));
        places
    };
    // 처음에는 모두 0이라 문서에 나온 차례다.
    assert_eq!((order(&session), rank(&session)), (vec![0, 0, 0], vec![0, 1, 2]));
    for (object, to, expected) in [
        ("s1/p4/t1", "front", [1, 2, 0]),
        ("s1/p4/t1", "backward", [1, 0, 2]),
        ("s1/p5/o2", "back", [2, 1, 0]),
        ("s1/p5/o2", "forward", [1, 2, 0]),
        ("s1/p4/t1", "front", [1, 2, 0]),
    ] {
        run(&mut session, "object.order", json!({ "object": object, "to": to }));
        assert_eq!(rank(&session), expected, "{object} {to}: {:?}", order(&session));
    }
}

#[test]
fn 돌린_그림의_네모는_돌린_모양을_두르고_다시_돌리면_돌아온다() {
    let mut session = workshop();
    let start = control(&session, "s1/p5/o1");
    run(
        &mut session,
        "object.turn",
        json!({ "object": "s1/p5/o1", "degrees": 90 }),
    );
    let own = control(&session, "s1/p5/o1");
    let Some(Object::Shape(shape)) = own.object.as_deref() else {
        panic!("도형이 아니다")
    };
    let frame = own.frame.as_ref().unwrap();
    let length = |own: i32| doocom_model::frame::Extent::Length(HwpUnit(own));
    assert_eq!((frame.width, frame.height), (length(1500), length(3000)));
    // 시계 방향으로 90도면 왼쪽 위 (0, 0)은 오른쪽 위 (1500, 0)으로, 오른쪽 위 (3000, 0)은 오른쪽 아래 (1500, 3000)으로 간다.
    let place = shape.placing.whole().transform();
    let moved = |x: f64, y: f64| {
        (
            (place.a * x + place.c * y + place.tx).round(),
            (place.b * x + place.d * y + place.ty).round(),
        )
    };
    assert_eq!((moved(0.0, 0.0), moved(3000.0, 0.0)), ((1500.0, 0.0), (1500.0, 3000.0)));
    session.pages();
    run(
        &mut session,
        "object.turn",
        json!({ "object": "s1/p5/o1", "degrees": 0, "flip_horizontal": true }),
    );
    let own = control(&session, "s1/p5/o1");
    assert_eq!(own.frame.as_ref().unwrap().width, start.frame.as_ref().unwrap().width);
    let Some(Object::Shape(shape)) = own.object.as_deref() else {
        panic!("도형이 아니다")
    };
    let place = shape.placing.whole().transform();
    assert_eq!((place.a, place.tx, place.d, place.ty), (-1.0, 3000.0, 1.0, 0.0));
}

#[test]
fn 그림의_모습과_넣을_때의_배치를_정한다() {
    let mut session = workshop();
    run(
        &mut session,
        "picture.format",
        json!({ "object": "s1/p5/o1", "set": { "brightness": -20, "opacity": 40, "effect": "grayscale" } }),
    );
    select_object(&mut session, "s1/p5/o1");
    let own = session.properties("picture.format").unwrap().params;
    assert_eq!(
        own["set"],
        json!({ "brightness": -20, "contrast": 0, "opacity": 40, "effect": "grayscale" })
    );
    run(
        &mut session,
        "picture.insert",
        json!({ "at": "s1/p7", "data": PNG_TEXT, "as_character": false, "caption": "사진.png" }),
    );
    let own = control(&session, "s1/p7/o1");
    assert!(!own.frame.as_ref().unwrap().as_character);
    assert_eq!(own.lists[0].paragraphs[0].plain_text(), "그림  사진.png");
}

#[test]
fn 구역과_주석의_설정을_바꾼다() {
    let mut session = workshop();
    run(
        &mut session,
        "section.format",
        json!({ "at": "s1/p1", "set": { "starts_on": "odd", "hide_header": true, "border": "except_first", "default_tab": "20pt" } }),
    );
    let own = session.document().sections[0].setup;
    assert_eq!(
        (own.starts_on, own.start_numbers.page, own.first_page.hide_header),
        (Pages::Odd, None, true)
    );
    // 홀수 쪽에서 시작하는 것과 번호를 직접 정하는 것은 하나만 고른다.
    let both = json!({ "at": "s1/p1", "set": { "starts_on": "odd", "page_start": 3 } });
    assert!(session.run("section.format", both).is_err());
    let numbered = json!({ "at": "s1/p1", "set": { "page_start": 3 } });
    run(&mut session, "section.format", numbered);
    let own = session.document().sections[0].setup;
    assert_eq!((own.starts_on, own.start_numbers.page), (Pages::Every, Some(3)));
    assert_eq!(
        (own.first_page.border, own.default_tab),
        (Shown::ExceptFirst, HwpUnit(2000).into())
    );
    run(
        &mut session,
        "note.insert",
        json!({ "at": "s1/p2", "kind": "footnote", "text": "새 주석" }),
    );
    run(
        &mut session,
        "note.format",
        json!({ "at": "s1/p1", "kind": "footnote", "set": { "number": "circled_digit", "suffix": "none", "line": { "width": "0.4mm" }, "line_length": "column", "restart": "each_page" } }),
    );
    let own = session.document().sections[0].setup;
    assert_eq!(
        (
            own.footnotes.format.number_kind,
            own.footnotes.format.suffix,
            own.footnotes.numbering
        ),
        (1, None, NoteNumbering::EachPage)
    );
    assert_eq!(own.endnotes.format.number_kind, 0, "미주는 그대로다");
    // 이미 단 주석의 번호도 같은 꼴이 된다.
    let note = control(&session, "s1/p2/n1");
    let number = note.lists[0].paragraphs[0].controls().next().unwrap().1.setting.clone();
    assert!(
        matches!(number, Some(Setting::AutoNumber(own)) if own.format.number_kind == 1 && own.format.suffix.is_none())
    );
    let error = session
        .run(
            "note.format",
            json!({ "at": "s1/p1", "kind": "endnote", "set": { "place": "each_column" } }),
        )
        .unwrap_err();
    assert!(error.to_string().contains("document_end"), "{error}");
    let both = ask(&mut session, "notes", json!({}));
    assert_eq!(
        (
            both["footnote"]["set"]["number"].clone(),
            both["endnote"]["set"]["place"].clone()
        ),
        (json!("circled_digit"), json!("document_end"))
    );
}

#[test]
fn 머리말에_쪽_번호와_전체_쪽수를_넣는다() {
    let mut session = workshop();
    run(
        &mut session,
        "page.footer",
        json!({ "at": "s1/p1", "text": "{page} / {pages}", "alignment": "right" }),
    );
    let own = control(&session, "s1/p1/h1");
    let paragraph = &own.lists[0].paragraphs[0];
    let kinds: Vec<NumberKind> = paragraph
        .controls()
        .filter_map(|(_, own)| match &own.setting {
            Some(Setting::AutoNumber(own)) => Some(own.kind),
            _ => None,
        })
        .collect();
    assert_eq!(
        (kinds, paragraph.plain_text().as_str()),
        (vec![NumberKind::Page, NumberKind::TotalPages], " / ")
    );
    assert_eq!(
        session
            .document()
            .styles
            .para_shape(paragraph.para_shape)
            .unwrap()
            .alignment,
        Alignment::Right
    );
}

#[test]
fn 문서_정보를_바꾸고_저장해도_남는다() {
    for format in [FileFormat::Hwpx, FileFormat::Hwp] {
        let mut session = Session::new(format, fonts());
        run(
            &mut session,
            "document.information",
            json!({ "set": { "title": "보고서", "author": "성진" } }),
        );
        let (bytes, report) = session.to_bytes().unwrap();
        assert_eq!(report.lost, Vec::<String>::new());
        let again = Session::from_bytes(&bytes, fonts()).unwrap();
        let own = &again.document().information;
        assert_eq!((&own.title[..], &own.author[..]), ("보고서", "성진"));
        session.undo();
        assert!(!session.is_modified());
    }
}

#[test]
fn 여러_명령을_한_번에_되돌린다() {
    let mut session = workshop();
    run(&mut session, "text.insert", json!({ "at": "s1/p1", "text": "!" }));
    let before = session.document().clone();
    let ops = |last: &str| {
        serde_json::from_value(json!([
            { "do": "table.resize", "with": { "table": "s1/p4/t1", "width": "80pt" } },
            { "do": "section.split", "with": { "at": "s1/p3" } },
            { "do": "table.format", "with": { "table": last, "set": { "repeat_header": false } } }
        ]))
        .unwrap()
    };
    // 저장하지 않은 문서에서도 되고, 주소는 모두 부르기 전의 것이다.
    let outcome = session.run_all(ops("s1/p4/t1"), None).unwrap();
    assert_eq!(
        (session.document().sections.len(), outcome.caret.to_string()),
        (2, "s2/p2/t1/r1c1/p1@0".to_owned())
    );
    assert!(session.undo() && *session.document() == before);
    assert!(session.run_all(ops("s1/p4/t9"), None).is_err());
    assert!(*session.document() == before, "하나라도 실패하면 그대로다");
}

#[test]
fn 이름표로_복사한_것을_붙인다() {
    let mut session = workshop();
    assert_eq!(ask(&mut session, "copy", json!({})), json!(null));
    session.move_to(at(0, 1), false);
    session.move_to(at(0, 3), true);
    let copied = ask(&mut session, "copy", json!({}));
    assert_eq!(copied["text"], json!("가나"));
    assert!(copied["html"].as_str().unwrap().contains("font-weight:bold"));
    let mut other = Session::new(FileFormat::Hwpx, fonts());
    run(
        &mut other,
        "text.paste",
        json!({ "from": "s1/p1", "native": copied["native"] }),
    );
    assert_eq!(texts(&other), ["가나"]);
    run(
        &mut other,
        "text.paste",
        json!({ "from": "s1/p1@2", "to": "s1/p1@3", "text": "하" }),
    );
    assert_eq!(texts(&other), ["하나"]);
    // 이름표가 낡았으면 함께 준 것을 붙인다.
    run(
        &mut other,
        "text.paste",
        json!({ "from": "s1/p1@2", "native": "doocom-clip-0-0", "html": "<b>굵게</b>" }),
    );
    assert_eq!(texts(&other), ["굵게하나"]);
    let error = other
        .run("text.paste", json!({ "from": "s1/p1", "native": "doocom-clip-0-0" }))
        .unwrap_err()
        .to_string();
    assert!(error.contains("낡았다"), "{error}");
}

#[test]
fn 커서의_모양을_묻는_것은_1밀리초_안이다() {
    let mut session = workshop();
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p7", "text": "\n가나다라마바사".repeat(3000) }),
    );
    session.move_to(at(2000, 3), false);
    let mut times: Vec<_> = (0..50)
        .map(|_| {
            let start = Instant::now();
            session.properties("char.format").unwrap();
            start.elapsed()
        })
        .collect();
    times.sort();
    // 다른 일로 바쁜 기계에서도 흔들리지 않게 가장 빠른 것들로 본다.
    assert!(times[5].as_secs_f64() < 0.001, "{:?}", times[5]);
}

#[test]
fn 모든_고른_곳에서_properties가_준_인자를_그대로_부르면_문서가_바뀌지_않는다() {
    const ALL: [&str; 27] = [
        "char.format",
        "para.format",
        "style.apply",
        "list.bullet",
        "list.number",
        "list.outline",
        "table.format",
        "table.resize",
        "table.resize_columns",
        "table.resize_rows",
        "cell.format",
        "cell.border",
        "object.format",
        "object.resize",
        "object.turn",
        "object.caption",
        "shape.format",
        "picture.format",
        "picture.crop",
        "page.setup",
        "section.format",
        "column.format",
        "page.number",
        "page.hide",
        "number.restart",
        "note.format",
        "document.information",
    ];
    let check_all = |label: &str, session: &mut Session| {
        for id in ALL {
            let before = session.document().clone();
            match session.properties(id) {
                Ok(own) => {
                    let result = session.run(id, own.params.clone());
                    assert!(
                        result.is_ok(),
                        "[{label}] {id} 거절됨: {result:?}, params={}",
                        own.params
                    );
                    assert!(
                        *session.document() == before,
                        "[{label}] {id} 호출 후 문서가 바뀜, params={}",
                        own.params
                    );
                }
                Err(error) => {
                    assert!(
                        !matches!(error, doocom_engine::CommandError::Internal(_)),
                        "[{label}] {id} 내부 오류: {error}"
                    );
                    assert!(
                        error.to_string().chars().count() > 5,
                        "[{label}] {id} 오류 까닭 없음: {error}"
                    );
                }
            }
        }
    };

    // 1) 쪽 번호가 없는 새 문서(글)
    let mut fresh = Session::new(FileFormat::Hwpx, fonts());
    run(
        &mut fresh,
        "text.insert",
        json!({ "at": "s1/p1", "text": "안녕하세요" }),
    );
    fresh.move_to(at(0, 3), false);
    check_all("쪽 번호 없는 새 문서", &mut fresh);

    // 2) 여러 문단(서로 다른 스타일과 모양)
    let mut multi = workshop();
    run(
        &mut multi,
        "style.apply",
        json!({ "from": "s1/p7", "to": "s1/p7", "style": "제목" }),
    );
    multi.move_to(at(0, 1), false);
    multi.move_to(at(6, 1), true);
    check_all("여러 문단", &mut multi);

    // 3) 번호 목록의 가운데
    let mut numbered = Session::new(FileFormat::Hwpx, fonts());
    run(
        &mut numbered,
        "text.insert",
        json!({ "at": "s1/p1", "text": "하나\n둘\n셋" }),
    );
    run(&mut numbered, "list.number", json!({ "from": "s1/p1", "to": "s1/p3" }));
    numbered.move_to(at(1, 0), false);
    check_all("번호 목록의 가운데", &mut numbered);

    // 4) 합친 칸(가로 합침, 세로 합침)과 칸 여럿(너비·높이·테두리가 섞임)
    let mut tbl = workshop();
    tbl.select_cells(
        &"s1/p4/t1".to_owned().try_into().unwrap(),
        Some("r1c1".to_owned().try_into().unwrap()),
    )
    .unwrap();
    check_all("가로 합친 칸", &mut tbl);
    tbl.select_cells(
        &"s1/p4/t1".to_owned().try_into().unwrap(),
        Some("r1c3".to_owned().try_into().unwrap()),
    )
    .unwrap();
    check_all("세로 합친 칸", &mut tbl);
    tbl.select_cells(
        &"s1/p4/t1".to_owned().try_into().unwrap(),
        Some("r2c1:r3c2".to_owned().try_into().unwrap()),
    )
    .unwrap();
    check_all("칸 여럿", &mut tbl);

    // 4b) 너비·높이가 같은 열·행을 합친 칸에서는 table.resize_columns / table.resize_rows가 Ok로 답하고 크기가 그대로다.
    let mut even = Session::new(FileFormat::Hwpx, fonts());
    run(
        &mut even,
        "table.create",
        json!({ "at": "s1/p1", "rows": 2, "columns": 2 }),
    );
    run(
        &mut even,
        "cell.merge",
        json!({ "table": "s1/p1/t1", "cells": "r1c1:r1c2" }),
    );
    even.select_cells(
        &"s1/p1/t1".to_owned().try_into().unwrap(),
        Some("r1c1".to_owned().try_into().unwrap()),
    )
    .unwrap();
    assert!(even.properties("table.resize_columns").is_ok());
    check_all("같은 너비로 합친 칸", &mut even);

    let mut even_rows = Session::new(FileFormat::Hwpx, fonts());
    run(
        &mut even_rows,
        "table.create",
        json!({ "at": "s1/p1", "rows": 2, "columns": 2 }),
    );
    run(
        &mut even_rows,
        "cell.merge",
        json!({ "table": "s1/p1/t1", "cells": "r1c1:r2c1" }),
    );
    even_rows
        .select_cells(
            &"s1/p1/t1".to_owned().try_into().unwrap(),
            Some("r1c1".to_owned().try_into().unwrap()),
        )
        .unwrap();
    assert!(even_rows.properties("table.resize_rows").is_ok());
    check_all("같은 높이로 합친 칸", &mut even_rows);

    // 5) 그림, 글상자, 직선, 맨 뒤로 보낸 개체
    let mut objs = workshop();
    select_object(&mut objs, "s1/p5/o1");
    check_all("그림", &mut objs);
    select_object(&mut objs, "s1/p5/o2");
    check_all("글상자", &mut objs);
    run(
        &mut objs,
        "shape.insert",
        json!({ "at": "s1/p7", "kind": "line", "width": "0pt", "height": "30pt" }),
    );
    select_object(&mut objs, "s1/p7/o1");
    check_all("직선", &mut objs);
    run(&mut objs, "object.order", json!({ "object": "s1/p7/o1", "to": "back" }));
    select_object(&mut objs, "s1/p7/o1");
    check_all("맨 뒤로 보낸 개체", &mut objs);
}

#[test]
fn 지금_쪽에서_감춘_것을_page_hide_인자_모양으로_답한다() {
    let mut session = workshop();
    assert!(
        session
            .properties("text.insert")
            .unwrap_err()
            .to_string()
            .contains("page.hide")
    );
    assert_eq!(
        session.properties("page.hide").unwrap().params,
        json!({
            "at": "s1/p1",
            "header": false,
            "footer": false,
            "master_page": false,
            "border": false,
            "background": false,
            "page_number": false,
        })
    );
    same_after(&mut session, "page.hide");

    // 첫 쪽에 감추기를 넣으면 같은 쪽의 다른 문단에서도 그 감추기를 답하고, 그대로 다시 불러도 문서가 바뀌지 않는다.
    run(
        &mut session,
        "page.hide",
        json!({ "at": "s1/p1", "header": true, "page_number": true }),
    );
    let expected = json!({
        "at": "s1/p1",
        "header": true,
        "footer": false,
        "master_page": false,
        "border": false,
        "background": false,
        "page_number": true,
    });
    assert_eq!(session.properties("page.hide").unwrap().params, expected);
    session.move_to(at(1, 0), false);
    assert_eq!(session.properties("page.hide").unwrap().params, expected);
    same_after(&mut session, "page.hide");

    // 저장했다가 다시 연 문서에서도 그대로 부르면 문서가 바뀌지 않는다.
    let (bytes, _) = session.to_bytes().unwrap();
    let mut reopened = Session::from_bytes(&bytes, fonts()).unwrap();
    assert_eq!(reopened.properties("page.hide").unwrap().params, expected);
    same_after(&mut reopened, "page.hide");

    // 쪽 나누기 뒤의 둘째 쪽에는 첫 쪽의 감추기가 번지지 않는다.
    run(&mut session, "page.break", json!({ "at": "s1/p3" }));
    session.move_to(at(2, 0), false);
    assert_eq!(
        session.properties("page.hide").unwrap().params,
        json!({
            "at": "s1/p3",
            "header": false,
            "footer": false,
            "master_page": false,
            "border": false,
            "background": false,
            "page_number": false,
        })
    );

    // 쪽 나누기 없이 글이 넘쳐 다음 쪽으로 간 경우에도 query("properties", ...)와 배치 뒤 properties가 그 쪽만 본다.
    let mut long = Session::from_bytes(
        &hwpx(&[
            ("<hp:t>첫줄</hp:t>", &[]),
            ("<hp:t>둘째</hp:t>", &[]),
            ("<hp:t>셋째</hp:t>", &[]),
            ("<hp:t>넷째</hp:t>", &[]),
            ("<hp:t>다섯</hp:t>", &[]),
            ("<hp:t>여섯</hp:t>", &[]),
            ("<hp:t>일곱</hp:t>", &[]),
            ("<hp:t>여덟</hp:t>", &[]),
        ]),
        fonts(),
    )
    .unwrap();
    run(&mut long, "page.hide", json!({ "at": "s1/p1", "footer": true }));
    long.move_to(at(7, 0), false);
    let via_query = ask(&mut long, "properties", json!({ "command": "page.hide" }));
    assert_eq!(via_query["params"]["footer"], json!(false));
    assert_eq!(via_query["params"]["at"], json!("s1/p8"));
    long.move_to(at(1, 0), false);
    let first_page = long.properties("page.hide").unwrap().params;
    assert_eq!(
        (first_page["at"].clone(), first_page["footer"].clone()),
        (json!("s1/p1"), json!(true))
    );
}

#[test]
fn 이미_감춘_것을_답하고_수준만_섞인_목록은_나머지를_답한다() {
    let mut session = workshop();
    session.move_to(at(0, 1), false);
    let own = session.properties("page.hide").unwrap().params;
    assert_eq!((&own["header"], &own["page_number"]), (&json!(false), &json!(false)));
    run(
        &mut session,
        "page.hide",
        json!({ "at": "s1/p1", "header": true, "border": true }),
    );
    session.move_to(at(0, 1), false);
    let own = session.properties("page.hide").unwrap().params;
    assert_eq!(
        own,
        json!({ "at": "s1/p1", "header": true, "footer": false, "master_page": false, "border": true, "background": false, "page_number": false })
    );

    let mut list = Session::new(FileFormat::Hwpx, fonts());
    run(
        &mut list,
        "text.insert",
        json!({ "at": "s1/p1", "text": "하나\n둘\n셋" }),
    );
    let all = json!({ "from": "s1/p1", "to": "s1/p3" });
    for (command, given, look) in [
        ("list.bullet", json!({ "character": "■" }), "character"),
        (
            "list.number",
            json!({ "start": 3, "levels": [{ "format": "제^1장" }] }),
            "levels",
        ),
    ] {
        let mut params = all.clone();
        params
            .as_object_mut()
            .unwrap()
            .extend(given.as_object().unwrap().clone());
        run(&mut list, command, params);
        run(
            &mut list,
            "list.level",
            json!({ "from": "s1/p2", "to": "s1/p2", "by": 1 }),
        );
        list.move_to(at(0, 0), false);
        list.move_to(at(2, 1), true);
        let own = list.properties(command).unwrap();
        assert_eq!(own.mixed, ["level"], "{command}");
        assert!(own.params.get("level").is_none());
        match look {
            "character" => assert_eq!(own.params[look], json!("■")),
            _ => assert_eq!(own.params[look][0]["format"], json!("제^1장")),
        }
        let before = list.document().clone();
        list.run(command, own.params).unwrap();
        assert!(
            *list.document() == before,
            "{command}: 답한 인자를 그대로 부르면 그대로다"
        );
        run(
            &mut list,
            "list.level",
            json!({ "from": "s1/p2", "to": "s1/p2", "by": -1 }),
        );
    }
    // 글머리표가 서로 다르면 하나로 답할 수 없다.
    run(
        &mut list,
        "list.bullet",
        json!({ "from": "s1/p1", "to": "s1/p1", "character": "●" }),
    );
    run(
        &mut list,
        "list.bullet",
        json!({ "from": "s1/p2", "to": "s1/p3", "character": "■" }),
    );
    list.move_to(at(0, 0), false);
    list.move_to(at(2, 1), true);
    assert!(list.properties("list.bullet").is_err());
}

/// 글자가 한 줄에 10자인 문서의 둘째 문단에 글 뒤로 깐 도형. 첫 문단의 줄 위에 놓인다.
fn behind(width: &str) -> (Session, doocom_engine::ObjectPlace) {
    let bytes = hwpx(&[("<hp:t>가나다라마</hp:t>", &[]), ("<hp:t>바사</hp:t>", &[]), ("", &[])]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    run(
        &mut session,
        "shape.insert",
        json!({ "at": "s1/p3", "kind": "rectangle", "width": width, "height": "60pt", "as_character": false }),
    );
    let set = json!({ "wrap": "behind_text", "vertical": { "from": "page", "align": "start", "offset": "0pt" }, "horizontal": { "from": "page", "align": "start", "offset": "0pt" } });
    run(
        &mut session,
        "object.format",
        json!({ "object": "s1/p3/o1", "set": set }),
    );
    let own = session.geometry(0).objects.into_iter().find(|own| own.behind).unwrap();
    (session, own)
}

#[test]
fn 글_뒤에_깔린_것은_그_위의_글을_누르면_고르지_않는다() {
    // 여백 10pt, 본문은 20pt에서 시작하고 한 자가 10pt다. 첫 줄의 글은 가로 10~60, 세로 20~30이다.
    let (mut session, own) = behind("80pt");
    assert_eq!((own.x, own.y), (10.0, 20.0));
    let mut at = |x: f64, y: f64| session.select_object_at(0, x * 100.0, y * 100.0);
    assert!(!at(25.0, 25.0), "글 위");
    assert!(at(75.0, 25.0), "줄에 글이 없는 곳");
    assert!(at(25.0, 57.0), "아래의 빈 곳");
    let object = own.object.clone();
    assert!(session.is_text_over(&object, 0, 2500.0, 2500.0) && !session.is_text_over(&object, 0, 7500.0, 2500.0));
    // 단을 채운 바탕이면 줄의 빈 곳도 글이다. 커서를 줄 끝에 둘 수 있어야 한다.
    let (mut session, _) = behind("100pt");
    assert!(!session.select_object_at(0, 7500.0, 2500.0));
    assert!(session.select_object_at(0, 7500.0, 7500.0), "줄이 없는 아래");
}

#[test]
fn 글_뒤에_깔린_것_위의_표에서는_빈칸도_표다() {
    let (mut session, _) = behind("80pt");
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p1@0", "rows": 1, "columns": 2 }),
    );
    let table = session.geometry(0).tables[0].clone();
    let (x, y) = (
        (table.columns[0].1 + table.columns[1].1) / 2.0,
        (table.rows[0].1 + table.rows[1].1) / 2.0,
    );
    assert!(!session.select_object_at(0, x * 100.0, y * 100.0));
}

#[test]
fn 합친_칸_하나의_크기는_덮는_줄과_칸을_합친_것이다() {
    // workshop의 표는 [3000, 2000, 4000]이고 1행의 1~2열과 3열의 1~2행을 합쳤다.
    let mut session = workshop();
    let path = "s1/p4/t1/r1c1/p1".to_owned();
    let path = doocom_engine::Address::try_from(path)
        .unwrap()
        .resolve(session.document())
        .unwrap();
    session.move_to(Position { path, offset: 0 }, false);
    let own = session.properties("table.resize_columns").unwrap().params;
    assert_eq!(
        own,
        json!({ "table": "s1/p4/t1", "from": 1, "to": 2, "width": "50pt", "whole": true })
    );
    let before = session.document().clone();
    run(&mut session, "table.resize_columns", own);
    assert!(*session.document() == before);
    run(
        &mut session,
        "table.resize_columns",
        json!({ "table": "s1/p4/t1", "from": 1, "to": 2, "width": "100pt", "whole": true, "keep_size": false }),
    );
    let table = control(&session, "s1/p4/t1").table.unwrap();
    // 지금의 비율 3 대 2로 나눈다.
    assert_eq!(
        table.column_widths().iter().map(|own| own.0).collect::<Vec<_>>(),
        [6000, 4000, 4000]
    );
}

#[test]
fn 점_아래의_글자와_링크를_커서를_옮기지_않고_안다() {
    let mut session = workshop_with_fields();
    let path = |text: &str| {
        doocom_engine::Address::try_from(text.to_owned())
            .unwrap()
            .resolve(session.document())
            .unwrap()
    };
    let path = path("s1/p8");
    let caret = session.caret().clone();
    // "누리집"에 링크가 걸려 있다. 글자마다 그 가운데를 묻는다.
    let own = session.document().paragraph(&path).unwrap().clone();
    let first = String::from_utf16_lossy(own.units()).find("누리집").unwrap();
    let first = String::from_utf16_lossy(own.units())[..first].encode_utf16().count();
    for (offset, is_link) in [(first, true), (first + 2, true), (0, false)] {
        let at = |offset| Position {
            path: path.clone(),
            offset,
        };
        let area = session.pages().areas(&(at(offset)..at(offset + 1)))[0];
        let (x, y) = (area.x + area.width * 0.7, area.top + area.height / 2.0);
        let under = session.under(area.page, x, y).unwrap();
        assert_eq!(under.at.unwrap().offset, Some(offset));
        assert_eq!(
            under.link.map(|own| own.target.unwrap()),
            is_link.then(|| "http://www.korea.kr".to_owned())
        );
    }
    assert!(session.under(0, 9900.0, 9900.0).is_none_or(|own| own.link.is_none()));
    assert_eq!(*session.caret(), caret);
}

#[test]
fn 조판_부호와_투명_선의_자리를_안다() {
    // 왼쪽 여백 10pt, 한 글자 10pt, 빈칸은 5pt다. 첫 줄은 20pt에서 시작한다.
    let mut session =
        Session::from_bytes(&hwpx(&[("<hp:t>가 나</hp:t>", &[]), ("<hp:t>다</hp:t>", &[])]), fonts()).unwrap();
    run(
        &mut session,
        "field.bookmark",
        json!({ "at": "s1/p1@2", "name": "표시" }),
    );
    run(&mut session, "page.break", json!({ "at": "s1/p2" }));
    let own = json!(session.marks(0));
    let signs = own["signs"].as_array().unwrap();
    assert_eq!(signs[0]["sign"], "space");
    assert_eq!(
        (signs[0]["x"].as_f64(), signs[0]["y"].as_f64()),
        (Some(20.0), Some(20.0))
    );
    assert_eq!(signs.last().unwrap()["sign"], "paragraph_end");
    let tags = |own: &Value| -> Vec<String> {
        let own = own["tags"].as_array().unwrap().iter();
        own.map(|own| own["text"].as_str().unwrap().to_owned()).collect()
    };
    assert!(
        tags(&own).contains(&"구역 설정".to_owned()) && tags(&own).contains(&"책갈피: 표시".to_owned()),
        "{own}"
    );
    assert_eq!(tags(&json!(session.marks(1))), ["쪽 나눔"]);
    assert_eq!(json!(session.marks(9)), json!({ "signs": [], "tags": [], "lines": [] }));

    // 표의 모든 변에 선이 있으면 투명 선이 없다. 한 칸의 선을 모두 지우면 이웃이 그은 변은 남는다.
    let mut session = workshop();
    let every = |session: &mut Session| -> Vec<_> {
        let pages = 0..session.statistics().pages;
        pages.flat_map(|page| session.marks(page).lines).collect()
    };
    assert_eq!(every(&mut session), []);
    run(
        &mut session,
        "cell.border",
        json!({ "table": "s1/p4/t1", "edges": ["all"], "line": "none" }),
    );
    let lines = every(&mut session);
    // 칸 일곱의 변: 1행 2칸, 2행 2칸, 3행 3칸이고 3열은 1~2행을 합쳤다. 맞닿은 변은 한 번만 센다.
    let upright = lines.iter().filter(|own| own.x1 == own.x2).count();
    assert!(lines.len() > 12 && upright > 5, "{lines:?}");
    let mut seen: Vec<String> = lines.iter().map(|own| format!("{own:?}")).collect();
    seen.sort();
    let count = seen.len();
    seen.dedup();
    assert_eq!(seen.len(), count, "같은 변을 두 번 긋는다");
}

/// 여러 쪽에 걸친 문단에서 쪽의 첫 줄 옆을 지나도, 문단의 앞 글자를 모두 보지 않는다.
#[test]
fn 긴_문단의_여백에서도_바로_답한다() {
    let mut session = Session::new(FileFormat::Hwpx, fonts());
    let text = "가나다라 마바사아 ".repeat(8_000);
    run(&mut session, "text.insert", json!({ "at": "s1/p1", "text": text }));
    let last = session.pages().iter().count() - 1;
    let fastest = |session: &mut Session, page: usize| {
        let tries = (0..5).map(|_| {
            let start = Instant::now();
            // 본문의 왼쪽 끝에서 조금 밖이고, 첫 줄이 놓인 높이다.
            assert!(
                session
                    .under(page, 7000.0, 10500.0)
                    .is_none_or(|own| own.link.is_none())
            );
            start.elapsed()
        });
        tries.min().unwrap()
    };
    // 첫 쪽에서는 앞에 볼 글자가 없다. 기계마다 다른 빠르기 대신 그것과 견준다.
    let (first, late) = (fastest(&mut session, 0), fastest(&mut session, last - 1));
    assert!(late < first * 3, "첫 쪽 {first:?}, {last}쪽 {late:?}");
}
