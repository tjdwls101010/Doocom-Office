//! 한 표의 모양을 다른 표에 입힌다. 기대값은 본받을 표에 손으로 칠한 색이다.

#![allow(clippy::unwrap_used)]

mod common;

use common::{rules::broken, *};
use doocom_engine::Session;
use doocom_model::table::Table;
use serde_json::{Value, json};

fn table(session: &Session, at: &str) -> Table {
    let path = address(at).resolve(session.document()).unwrap();
    let own = session.document().paragraph(&path).unwrap();
    let found = own.controls().find_map(|(_, own)| own.table.as_deref().cloned());
    found.unwrap()
}

/// 칸마다의 배경색
fn colors(session: &Session, at: &str) -> Vec<Vec<String>> {
    let own = table(session, at);
    let formats = |row: u16, column: u16| {
        let own = session.cell_formats(
            &format!("{at}/t1").try_into().unwrap(),
            Some(serde_json::from_value(json!(format!("r{}c{}", row + 1, column + 1))).unwrap()),
        );
        let own = json!(own.unwrap())["cells"].clone();
        own["fill"].as_str().unwrap_or("none").to_owned()
    };
    (0..own.rows)
        .map(|row| (0..own.columns).map(|column| formats(row, column)).collect())
        .collect()
}

/// 둘째 문단에 5줄 3칸인 본받을 표, 셋째 문단에 `rows`줄 `columns`칸인 표가 있는 문서. 본받을 표는 첫 줄이 빨강, 둘째와 넷째 줄이 초록, 마지막 줄이 파랑이고, 첫 줄은 진하게 가운데다.
fn two(rows: usize, columns: usize) -> Session {
    let mut session = Session::from_bytes(
        &hwpx(&[
            ("<hp:t>처음</hp:t>", &[]),
            ("<hp:t></hp:t>", &[]),
            ("<hp:t></hp:t>", &[]),
            ("<hp:t>끝</hp:t>", &[]),
        ]),
        fonts(),
    )
    .unwrap();
    let text: Vec<Vec<String>> = (1..=rows)
        .map(|row| (1..=columns).map(|column| format!("{row}줄{column}")).collect())
        .collect();
    let mut run = |id: &str, own: Value| session.run(id, own).unwrap();
    run(
        "table.create",
        json!({ "at": "s1/p3", "rows": rows, "columns": columns, "text": text }),
    );
    run("table.create", json!({ "at": "s1/p2", "rows": 5, "columns": 3 }));
    for (cells, color) in [
        ("r1c1:r1c3", "#FF0000"),
        ("r2c1:r2c3", "#00FF00"),
        ("r4c1:r4c3", "#00FF00"),
        ("r5c1:r5c3", "#0000FF"),
    ] {
        run(
            "cell.format",
            json!({ "table": "s1/p2/t1", "cells": cells, "set": { "fill": color, "vertical_alignment": "bottom" } }),
        );
    }
    let head = json!({ "from": "s1/p2/t1/r1c1/p1", "to": "s1/p2/t1/r1c3/p1", "set": { "bold": true } });
    run("char.format", head);
    let head = json!({ "from": "s1/p2/t1/r1c1/p1", "to": "s1/p2/t1/r1c3/p1", "set": { "alignment": "center" } });
    run("para.format", head);
    session
}

const COPY: &str = "table.copy_look";

#[test]
fn 크기가_다르면_가장자리끼리_맞추고_가운데는_되풀이한다() {
    let (red, green, blue, none) = ("#FF0000", "#00FF00", "#0000FF", "none");
    for (rows, columns, expected) in [
        (5, 3, vec![red, green, none, green, blue]),
        (8, 2, vec![red, green, none, green, green, none, green, blue]),
        (3, 4, vec![red, green, blue]),
        (2, 1, vec![red, blue]),
        (1, 1, vec![red]),
    ] {
        let mut session = two(rows, columns);
        let before = table(&session, "s1/p3");
        let outcome = session
            .run(COPY, json!({ "like": "s1/p2/t1", "table": "s1/p3/t1" }))
            .unwrap();
        let expected: Vec<Vec<String>> = expected.iter().map(|own| vec![(*own).to_owned(); columns]).collect();
        assert_eq!(colors(&session, "s1/p3"), expected);
        assert_eq!(outcome.said.is_empty(), (rows, columns) == (5, 3));
        // 크기와 글은 그대로다.
        let after = table(&session, "s1/p3");
        let sizes = |own: &Table| {
            own.cells
                .iter()
                .map(|own| (own.width, own.height, own.row_span))
                .collect::<Vec<_>>()
        };
        assert_eq!(sizes(&after), sizes(&before));
        let own = |at: &str| {
            let path = address(at).resolve(session.document()).unwrap();
            let own = session.document().paragraph(&path).unwrap();
            let styles = &session.document().styles;
            let align = format!("{:?}", styles.para_shape(own.para_shape).unwrap().alignment);
            (
                own.plain_text(),
                styles.char_shape(own.shape_at(0)).unwrap().bold,
                align == "Center",
            )
        };
        assert_eq!(own("s1/p3/t1/r1c1/p1"), ("1줄1".into(), true, true));
        if rows > 1 {
            assert_eq!(own("s1/p3/t1/r2c1/p1"), ("2줄1".into(), false, false));
        }
        assert!(broken(session.document()).is_empty());
    }
}

/// 칸에서 일부 글자만 다르게 해 둔 것은 본받을 표의 모양 위에 남는다.
#[test]
fn 칸_안에서_따로_해_둔_글자_모양은_남는다() {
    let mut session = two(2, 2);
    let part = json!({ "from": "s1/p3/t1/r1c1/p1@0", "to": "s1/p3/t1/r1c1/p1@1", "set": { "color": "#0000FF" } });
    session.run("char.format", part).unwrap();
    session
        .run(
            "list.number",
            json!({ "from": "s1/p3/t1/r2c1/p1", "to": "s1/p3/t1/r2c1/p1" }),
        )
        .unwrap();
    session
        .run(COPY, json!({ "like": "s1/p2/t1", "table": "s1/p3/t1" }))
        .unwrap();
    let styles = &session.document().styles;
    let own = |at: &str| {
        let path = address(at).resolve(session.document()).unwrap();
        session.document().paragraph(&path).unwrap().clone()
    };
    let first = own("s1/p3/t1/r1c1/p1");
    let look = |at: usize| {
        let own = styles.char_shape(first.shape_at(at)).unwrap();
        (own.bold, (own.color.red, own.color.blue))
    };
    assert_eq!((look(0), look(1)), ((true, (0, 255)), (true, (0, 0))));
    let heading = styles.para_shape(own("s1/p3/t1/r2c1/p1").para_shape).unwrap().heading;
    assert!(format!("{heading:?}").contains("Number"), "{heading:?}");
}

#[test]
fn 같은_표를_가리키면_거절한다() {
    let mut session = two(2, 2);
    let error = session
        .run(COPY, json!({ "like": "s1/p2/t1", "table": "s1/p2/t1" }))
        .unwrap_err();
    assert!(error.to_string().contains("같은 표"), "{error}");
}
