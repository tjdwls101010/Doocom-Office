//! 표 명령. 격자를 고치는 셈은 `model`의 시험이 보고, 여기서는 명령이 문서와 주소와 테두리에 하는 일을 본다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{Address, Session};
use doocom_geom::unit::HwpUnit;
use doocom_model::{frame::Extent, paragraph::Control, position::*, style::*, table::*};
use serde_json::{Value, json};
use std::sync::Arc;

fn run(session: &mut Session, id: &str, params: Value) -> doocom_engine::Outcome {
    session
        .run(id, params.clone())
        .unwrap_or_else(|error| panic!("{id} {params}: {error}"))
}

/// 본문의 `paragraph`번째 문단에 든 첫 표
fn table(session: &Session, paragraph: usize) -> (Arc<Control>, Table) {
    let own = session
        .document()
        .paragraph(&ParagraphPath::body(0, paragraph))
        .unwrap();
    let (_, control) = own.controls().find(|(_, own)| own.table.is_some()).unwrap();
    (control.clone(), Table::clone(control.table.as_ref().unwrap()))
}

fn cell_texts(session: &Session, paragraph: usize) -> Vec<String> {
    let (control, table) = table(session, paragraph);
    let text = |list: &doocom_model::paragraph::List| {
        let own: Vec<String> = list.paragraphs.iter().map(|own| own.plain_text()).collect();
        own.join("/")
    };
    control.lists[..table.cells.len()].iter().map(text).collect()
}

#[test]
fn 표를_만들면_글이_놓이는_너비에_맞고_커서는_첫_칸에_있다() {
    let mut session = workshop();
    let outcome = run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p7", "rows": 2, "columns": 3, "text": [["가", "나\n다"], ["라"]], "header": true }),
    );
    assert_eq!(outcome.caret, address("s1/p8/t1/r1c1/p1@0"));
    assert_eq!(cell_texts(&session, 7), ["가", "나/다", "", "라", "", ""]);
    let (control, own) = table(&session, 7);
    // 본문은 10,000이고 표의 좌우 바깥 여백이 283씩이다.
    assert_eq!(own.column_widths().iter().map(|own| own.0).sum::<i32>(), 10_000 - 566);
    // 10pt 글 한 줄과 위아래 안 여백 141씩
    assert_eq!(own.row_heights(), [HwpUnit(1282); 2]);
    assert_eq!(
        own.cells.iter().map(|cell| cell.header).collect::<Vec<_>>(),
        [true, true, true, false, false, false]
    );
    assert!(
        !control.frame.as_ref().unwrap().as_character,
        "쪽을 넘으면 나뉘어야 한다"
    );
    assert_eq!(texts(&session)[6], "끝");
    let error = session
        .run(
            "table.create",
            json!({ "at": "s1/p1", "rows": 1, "columns": 1, "text": [["a", "b"]] }),
        )
        .unwrap_err();
    assert!(error.to_string().contains("1줄 2칸"), "{error}");
}

#[test]
fn 칸_안에_만든_표는_그_칸의_너비에_맞는다() {
    let mut session = workshop();
    let outcome = run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p4/t1/r2c1/p1", "rows": 1, "columns": 2 }),
    );
    assert_eq!(outcome.caret, address("s1/p4/t1/r2c1/p1/t1/r1c1/p1@0"));
    let (outer, _) = table(&session, 3);
    let (_, inner) = outer.lists[2].paragraphs[0].controls().next().unwrap();
    // 칸 3000에서 안 여백 100씩과 표의 바깥 여백 283씩을 뺀다.
    assert_eq!(
        inner.frame.as_ref().unwrap().width,
        Extent::Length(HwpUnit(3000 - 200 - 566))
    );
}

#[test]
fn 스크립트에서_줄을_끼운_뒤에도_칸의_주소는_연_시점의_것이다() {
    let mut session = workshop();
    let ops = json!([
        { "do": "table.insert_rows", "with": { "table": "s1/p4/t1", "row": 1 } },
        { "do": "text.insert", "with": { "at": "s1/p4/t1/r2c1/p1", "text": "!" } },
        { "do": "table.delete_rows", "with": { "table": "s1/p4/t1", "from": 3 } },
        { "do": "cell.merge", "with": { "table": "s1/p4/t1", "cells": "r2c1:r2c2" } },
        { "do": "text.insert", "with": { "at": "s1/p4/t1/r2c2/p1", "text": "?" } }
    ]);
    let script = json!({ "rev": session.revision(), "ops": ops });
    session.run_script(serde_json::from_value(script).unwrap()).unwrap();
    // 이름 | 비고 / (새 줄) / 성진! + 서울? 이 한 칸
    assert_eq!(cell_texts(&session, 3), ["이름", "비고", "", "성진!/서울?"]);
    let ops = json!([
        { "do": "table.delete_rows", "with": { "table": "s1/p4/t1", "from": 3 } },
        { "do": "text.insert", "with": { "at": "s1/p4/t1/r3c2/p1", "text": "!" } }
    ]);
    let mut session = workshop();
    let script = json!({ "rev": session.revision(), "ops": ops });
    let error = session.run_script(serde_json::from_value(script).unwrap()).unwrap_err();
    assert!(
        std::error::Error::source(&error)
            .unwrap()
            .to_string()
            .contains("1번째 명령이 지운"),
        "{error}"
    );
}

#[test]
fn 고치지_않은_칸의_문단은_그대로_나누어_갖는다() {
    let mut session = workshop();
    let (before, _) = table(&session, 3);
    run(
        &mut session,
        "table.insert_columns",
        json!({ "table": "s1/p4/t1", "column": 1 }),
    );
    let (after, _) = table(&session, 3);
    let kept = |own: &Arc<doocom_model::paragraph::Paragraph>| {
        let mut all = after.lists.iter().flat_map(|list| &list.paragraphs);
        all.any(|other| Arc::ptr_eq(own, other))
    };
    assert!(before.lists.iter().flat_map(|list| &list.paragraphs).all(kept));
    let last = |session: &Session| session.document().sections[0].paragraphs.last().unwrap().clone();
    let now = last(&session);
    session.undo();
    assert!(Arc::ptr_eq(&now, &last(&session)), "표와 상관없는 문단도 그대로다");
}

#[test]
fn 테두리는_맞닿은_이웃_칸과_함께_바뀐다() {
    let mut session = workshop();
    // 이름(1행 1~2열)의 아래 선은 성진과 서울의 위 선이다.
    run(
        &mut session,
        "cell.border",
        json!({ "table": "s1/p4/t1", "cells": "r1c1", "edges": ["bottom"], "line": "none" }),
    );
    let (_, own) = table(&session, 3);
    let border = |cell: usize| {
        session
            .document()
            .styles
            .border_fills
            .get(own.cells[cell].border_fill.unwrap().0)
            .unwrap()
            .clone()
    };
    assert_eq!((border(0).bottom, border(2).top, border(3).top), (None, None, None));
    assert!(border(0).left.is_some() && border(1).bottom.is_some() && border(2).left.is_some());

    let mut session = workshop();
    run(
        &mut session,
        "cell.border",
        json!({ "table": "s1/p4/t1", "edges": ["inside"], "line": { "width": "1mm" } }),
    );
    let (_, own) = table(&session, 3);
    let border = |cell: usize| {
        session
            .document()
            .styles
            .border_fills
            .get(own.cells[cell].border_fill.unwrap().0)
            .unwrap()
            .clone()
    };
    let width = |own: Option<Border>| own.unwrap().width;
    // 명세의 굵기 번호 10이 1mm다. 바깥 선은 0.12mm(1번) 그대로다.
    assert_eq!(
        (width(border(0).top), width(border(0).bottom), width(border(0).right)),
        (1, 10, 10)
    );
    let formats = session
        .cell_formats(&"s1/p4/t1".to_owned().try_into().unwrap(), None)
        .unwrap();
    assert!(
        formats.mixed.iter().any(|name| name == "top.width"),
        "{:?}",
        formats.mixed
    );
    assert_eq!(formats.cells["header"], json!(false));
}

#[test]
fn 칸_묶음의_글을_한_번에_바꾼다() {
    let mut session = workshop();
    // 2행 1열에서 3행 2열까지: 성진, 서울, 빈 칸, 부산
    run(
        &mut session,
        "para.format",
        json!({ "from": "s1/p4/t1/r2c1/p1", "to": "s1/p4/t1/r3c2/p1", "set": { "alignment": "center" } }),
    );
    let (control, _) = table(&session, 3);
    let styles = &session.document().styles;
    let center: Vec<bool> = control
        .lists
        .iter()
        .map(|list| styles.para_shape(list.paragraphs[0].para_shape).unwrap().alignment == Alignment::Center)
        .collect();
    // 이름, 비고, 성진, 서울, 빈 칸, 부산, 없음, 캡션
    assert_eq!(center, [false, false, true, true, true, true, false, false]);
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p4", "to": "s1/p4", "inside": true, "set": { "italic": true } }),
    );
    let (control, _) = table(&session, 3);
    let styles = &session.document().styles;
    assert!(
        control
            .lists
            .iter()
            .all(|list| styles.char_shape(list.paragraphs[0].shape_at(0)).unwrap().italic)
    );
}

#[test]
fn 셀_간격을_바꾸면_합친_칸과_표도_그만큼_커진다() {
    let mut session = workshop();
    run(
        &mut session,
        "table.format",
        json!({ "table": "s1/p4/t1", "set": { "spacing": "1pt", "page_break": "none" } }),
    );
    let (control, own) = table(&session, 3);
    assert_eq!(
        (own.cells[0].width, own.cells[1].height, own.page_break),
        (HwpUnit(5100), HwpUnit(2500), TableBreak::None)
    );
    assert_eq!(control.frame.as_ref().unwrap().width, Extent::Length(HwpUnit(9200)));
    assert_eq!(own.column_widths(), [HwpUnit(3000), HwpUnit(2000), HwpUnit(4000)]);
}

#[test]
fn 칸_너비를_바꾸며_표의_너비를_지킬_수_있다() {
    let mut session = workshop();
    run(
        &mut session,
        "table.resize_columns",
        json!({ "table": "s1/p4/t1", "from": 1, "width": "40pt", "keep_size": true }),
    );
    let (control, own) = table(&session, 3);
    assert_eq!(own.column_widths(), [HwpUnit(4000), HwpUnit(1000), HwpUnit(4000)]);
    assert_eq!(control.frame.as_ref().unwrap().width, Extent::Length(HwpUnit(9000)));
}

#[test]
fn 표를_글로_바꾸고_글을_표로_바꾼다() {
    let mut session = workshop();
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p4/t1/r2c1/p1", "text": "\n대표" }),
    );
    run(&mut session, "table.to_text", json!({ "table": "s1/p4/t1" }));
    assert_eq!(
        texts(&session)[2..8],
        [
            "카타 파하",
            "이름\t비고",
            "성진\n대표\t서울",
            "\t부산\t없음",
            "표 이름",
            "그림상자"
        ]
    );
    let outcome = run(
        &mut session,
        "table.from_text",
        json!({ "from": "s1/p4", "to": "s1/p6" }),
    );
    assert_eq!(outcome.caret, address("s1/p4/t1/r1c1/p1@0"));
    assert_eq!(
        cell_texts(&session, 3),
        ["이름", "비고", "", "성진\n대표", "서울", "", "", "부산", "없음"]
    );
    assert_eq!(texts(&session)[3..6], ["", "표 이름", "그림상자"]);

    // 첫 문단을 바꿔도 구역 설정은 본문에 남고, 글의 모양은 칸으로 따라간다.
    run(
        &mut session,
        "table.from_text",
        json!({ "from": "s1/p1", "to": "s1/p2", "separator": " " }),
    );
    assert_eq!(cell_texts(&session, 0), ["가나다라마", "", "바사", "아자차"]);
    let first = session.document().paragraph(&ParagraphPath::body(0, 0)).unwrap();
    assert_eq!((first.text_start(), first.len()), (1, 2));
    let (control, _) = table(&session, 0);
    let styles = &session.document().styles;
    assert!(
        styles
            .char_shape(control.lists[0].paragraphs[0].shape_at(0))
            .unwrap()
            .bold
    );
}

#[test]
fn 표와_글의_구분자에_개체나_줄바꿈_글자는_거절하고_각주와_개체는_칸으로_옮긴다() {
    let mut session = doocom_engine::Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    run(&mut session, "text.insert", json!({ "at": "s1/p1", "text": "앞,뒤" }));
    run(
        &mut session,
        "note.insert",
        json!({ "at": "s1/p1@3", "kind": "footnote", "text": "주석" }),
    );
    for bad in ["\u{FFFC}", "\n", "\r", "\u{2028}", "\u{2029}"] {
        let err = session
            .run(
                "table.from_text",
                json!({ "from": "s1/p1", "to": "s1/p1", "separator": bad }),
            )
            .unwrap_err()
            .to_string();
        assert!(err.contains("구분자"), "{bad:?}: {err}");
    }
    run(
        &mut session,
        "table.from_text",
        json!({ "from": "s1/p1", "to": "s1/p1", "separator": "," }),
    );
    assert_eq!(cell_texts(&session, 0), ["앞", "뒤"]);
    let (control, _) = table(&session, 0);
    assert!(
        control.lists[0].paragraphs[0]
            .controls()
            .any(|(_, c)| c.kind == doocom_model::paragraph::ControlKind::Note),
        "각주가 첫 칸으로 옮겨 가야 한다"
    );
    for bad in ["\u{FFFC}", "\n", "\r", "\u{2028}"] {
        let err = session
            .run("table.to_text", json!({ "table": "s1/p1/t1", "separator": bad }))
            .unwrap_err()
            .to_string();
        assert!(err.contains("구분자"), "{bad:?}: {err}");
    }
}

#[test]
fn 묶음에서_열이나_행을_지워도_남은_행과_열은_계속_가리킨다() {
    let mut session = doocom_engine::Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p1", "rows": 2, "columns": 2, "text": [["a", "b"], ["c", "d"]] }),
    );
    let ops = serde_json::from_value(json!([
        { "do": "table.delete_columns", "with": { "table": "s1/p1/t1", "from": 1 } },
        { "do": "table.insert_rows", "with": { "table": "s1/p1/t1", "row": 2, "side": "below" } }
    ]))
    .unwrap();
    session.run_all(ops, None).unwrap();
    assert_eq!(cell_texts(&session, 0), ["b", "d", ""]);

    let mut session = doocom_engine::Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p1", "rows": 2, "columns": 2, "text": [["a", "b"], ["c", "d"]] }),
    );
    let ops = serde_json::from_value(json!([
        { "do": "table.delete_rows", "with": { "table": "s1/p1/t1", "from": 1 } },
        { "do": "table.insert_columns", "with": { "table": "s1/p1/t1", "column": 2, "side": "right" } }
    ]))
    .unwrap();
    session.run_all(ops, None).unwrap();
    assert_eq!(cell_texts(&session, 0), ["c", "d", ""]);

    // 정말 지워진 행은 여전히 지워졌다고 거절한다.
    let mut session = doocom_engine::Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p1", "rows": 2, "columns": 2, "text": [["a", "b"], ["c", "d"]] }),
    );
    let ops = serde_json::from_value(json!([
        { "do": "table.delete_rows", "with": { "table": "s1/p1/t1", "from": 2 } },
        { "do": "table.insert_rows", "with": { "table": "s1/p1/t1", "row": 2, "side": "below" } }
    ]))
    .unwrap();
    let err = session.run_all(ops, None).unwrap_err();
    assert!(err.to_string().contains("1번째 명령이 지운"), "{err}");
}

#[test]
fn 합쳐서_사라진_빈_칸을_가리키면_남은_칸의_글_끝으로_간다() {
    let mut session = doocom_engine::Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p1", "rows": 1, "columns": 2, "text": [["A", ""]] }),
    );
    let ops = serde_json::from_value(json!([
        { "do": "cell.merge", "with": { "table": "s1/p1/t1", "cells": "r1c1:r1c2" } },
        { "do": "text.insert", "with": { "at": "s1/p1/t1/r1c2/p1@0", "text": "B" } }
    ]))
    .unwrap();
    session.run_all(ops, None).unwrap();
    assert_eq!(cell_texts(&session, 0), ["AB"]);
}

#[test]
fn 새_표는_쪽을_넘어도_줄이_모두_종이에_있다() {
    let mut session = workshop();
    let own = json!({ "at": "s1/p2", "rows": 40, "columns": 2, "header": true });
    session.run("table.create", own).unwrap();
    let rows: Vec<_> = (0..session.statistics().pages)
        .flat_map(|page| session.geometry(page).tables)
        .collect();
    let own: Vec<_> = rows.iter().filter(|own| own.table.to_string() == "s1/p3/t1").collect();
    assert!(own.len() > 2);
    // 종이의 높이는 140pt다.
    assert!(own.iter().flat_map(|own| &own.rows).all(|(_, y)| *y <= 140.0));
    // 칸 안에 넣은 표는 글과 함께 흐른다.
    session
        .run(
            "table.create",
            json!({ "at": "s1/p3/t1/r1c1/p1", "rows": 1, "columns": 1 }),
        )
        .unwrap();
    let nested = session.document().every_paragraph().filter(|(path, _)| !path.is_body());
    let mut nested = nested.flat_map(|(_, own)| own.controls().map(|(_, own)| own.clone()).collect::<Vec<_>>());
    let nested = nested.find(|own| own.table.is_some()).unwrap();
    assert!(nested.frame.as_ref().unwrap().as_character);
}

#[test]
fn 글_끝에서_만든_표는_그_글의_아래에_온다() {
    let mut session = workshop();
    let before = texts(&session);
    session
        .run("table.create", json!({ "at": "s1/p2@3", "rows": 1, "columns": 2 }))
        .unwrap();
    let after = texts(&session);
    assert_eq!(after[1], "바사 ");
    assert!(after[2].ends_with("아자차"), "{}", after[2]);
    assert_eq!(after.len(), before.len() + 1);
    let table = session.geometry(0).tables[0].clone();
    assert_eq!(table.table.to_string(), "s1/p3/t1");
    assert!(session.undo());
    assert_eq!(texts(&session), before);
    // 번호가 있는 셋째 문단의 끝이면 표가 다음 번호를 달지 않는다.
    session
        .run("table.create", json!({ "at": "s1/p3", "rows": 1, "columns": 1 }))
        .unwrap();
    let heading = |own: usize| {
        let own = session.document().paragraph(&ParagraphPath::body(0, own)).unwrap();
        session.document().styles.para_shape(own.para_shape).unwrap().heading
    };
    assert!(matches!(heading(2), Heading::Number { .. }) && heading(3) == Heading::None);
    assert!(session.undo());
    // 글자처럼 취급하면 글의 가운데에 있을 수 있어 나누지 않는다.
    session
        .run(
            "table.create",
            json!({ "at": "s1/p2@3", "rows": 1, "columns": 2, "as_character": true }),
        )
        .unwrap();
    assert_eq!(texts(&session).len(), before.len());
}

#[test]
fn 줄이나_칸을_더하고_지운_뒤의_커서는_있던_칸이나_줄을_지킨다() {
    // workshop의 표: 1행은 1~2열을 합쳤고, 3열은 1~2행을 합쳤다.
    let after = |at: &str, id: &str, params: Value| {
        let mut session = workshop();
        let start: Address = at.to_owned().try_into().unwrap();
        let path = start.resolve(session.document()).unwrap();
        session.move_to(doocom_model::position::Position { path, offset: 0 }, false);
        session.run(id, params).unwrap();
        Address::of(session.document(), &session.caret().path).to_string()
    };
    let rows = |row: u16, side: &str| json!({ "table": "s1/p4/t1", "row": row, "side": side });
    let columns = |column: u16, side: &str| json!({ "table": "s1/p4/t1", "column": column, "side": side });
    let lines = |from: u16| json!({ "table": "s1/p4/t1", "from": from });
    let cell = |own: &str| format!("s1/p4/t1/{own}/p1");
    for (at, id, params, expected) in [
        (cell("r3c2"), "table.insert_rows", rows(3, "below"), cell("r4c2")),
        (cell("r3c3"), "table.insert_rows", rows(3, "above"), cell("r3c3")),
        (cell("r3c2"), "table.insert_columns", columns(2, "right"), cell("r3c3")),
        (cell("r3c1"), "table.insert_columns", columns(3, "right"), cell("r3c4")),
        // 새 칸은 기준 칸을 따라 1~2행이 합쳐진다. 그 칸의 처음이 대표다.
        (cell("r2c1"), "table.insert_columns", columns(3, "right"), cell("r1c4")),
        (cell("r3c2"), "table.delete_rows", lines(2), cell("r2c2")),
        (cell("r3c3"), "table.delete_rows", lines(3), cell("r1c3")),
        (cell("r3c1"), "table.delete_columns", lines(1), cell("r3c1")),
        // 2행의 셋째 칸은 1행부터 합친 칸이다. 그 칸의 처음이 대표다.
        (cell("r2c2"), "table.delete_columns", lines(2), cell("r1c2")),
        // 표 밖에서 부르면 새 줄의 첫 칸, 새 칸의 첫 줄이다.
        ("s1/p1".into(), "table.insert_rows", rows(3, "below"), cell("r4c1")),
        (
            "s1/p1".into(),
            "table.insert_columns",
            columns(3, "right"),
            cell("r1c4"),
        ),
    ] {
        assert_eq!(after(&at, id, params.clone()), expected, "{at} {id} {params}");
    }
}
