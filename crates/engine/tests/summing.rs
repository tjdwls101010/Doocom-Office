//! 표의 합계와 평균. 기대값은 모두 손으로 더했다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::Session;
use serde_json::{Value, json};

/// 이 글들이 든 표. 줄은 `/`로, 칸은 `|`로 나눈다.
fn table(text: &str) -> Session {
    let rows: Vec<Vec<&str>> = text
        .split('/')
        .map(|row| row.split('|').map(str::trim).collect())
        .collect();
    let mut session = Session::from_bytes(&hwpx(&[("<hp:t>가</hp:t>", &[]), ("", &[])]), fonts()).unwrap();
    let own = json!({ "at": "s1/p2", "rows": rows.len(), "columns": rows[0].len(), "text": rows });
    session.run("table.create", own).unwrap();
    session
}

fn sum(session: &mut Session, cells: &str, kind: &str) -> Result<Vec<String>, String> {
    let own = json!({ "table": "s1/p2/t1", "cells": cells, "kind": kind });
    let outcome = session.run("table.sum", own).map_err(|error| error.to_string())?;
    Ok(outcome.said)
}

/// 칸마다의 글
fn shown(session: &mut Session) -> String {
    let own: Value = json!(session.text(None, usize::MAX, None).unwrap());
    let cells = own["paragraphs"].as_array().unwrap().iter();
    let cells = cells.filter(|own| own["at"].as_str().unwrap().starts_with("s1/p2/t1/"));
    let texts: Vec<&str> = cells.map(|own| own["text"].as_str().unwrap()).collect();
    texts.join("|")
}

#[test]
fn 고른_칸의_끝에_있는_빈칸에_적는다() {
    let mut session = table("1,200/300/-60/");
    assert_eq!(sum(&mut session, "r1c1:r4c1", "sum").unwrap(), ["3칸을 더했다: 1,440"]);
    assert_eq!(shown(&mut session), "1,200|300|-60|1,440");
    assert_eq!(session.undo_name(), Some("블록 합계"));
    let mut session = table("0.5|1.25|");
    assert_eq!(sum(&mut session, "r1c1:r1c3", "sum").unwrap(), ["2칸을 더했다: 1.75"]);
    assert_eq!(shown(&mut session), "0.5|1.25|1.75");
}

#[test]
fn 줄과_칸의_합계를_함께_적고_모서리는_전체다() {
    let mut session = table("구분|1분기|2분기|계/가|10|20|/나|1|2|/계|||");
    let said = sum(&mut session, "r2c2:r4c4", "sum").unwrap();
    assert_eq!(said, ["4칸을 더했다. 답 5개를 빈칸에 적었다"]);
    assert_eq!(
        shown(&mut session),
        "구분|1분기|2분기|계|가|10|20|30|나|1|2|3|계|11|22|33"
    );
    session.undo();
    // 이름 칸까지 고르면 그 칸은 세지 않았다고 말한다.
    let said = sum(&mut session, "r2c1:r4c4", "sum").unwrap();
    assert_eq!(said, ["글이 든 7칸 가운데 4칸을 더했다. 답 5개를 빈칸에 적었다"]);
    assert_eq!(
        shown(&mut session),
        "구분|1분기|2분기|계|가|10|20|30|나|1|2|3|계|11|22|33"
    );
}

#[test]
fn 빈칸이_없거나_자료의_빈칸이면_문서는_그대로고_답만_말한다() {
    for (text, cells) in [
        ("1|2/3|4", "r1c1:r2c2"),
        ("1|2/3|/4|", "r1c1:r1c2"),
        ("1|2/|7", "r1c1:r2c2"),
    ] {
        let mut session = table(text);
        let (before, recorded) = (session.document().clone(), session.recorded());
        let said = sum(&mut session, cells, "sum").unwrap();
        assert!(said[0].ends_with("표에는 적지 않았다"), "{text}: {said:?}");
        assert!(
            *session.document() == before && session.recorded() == recorded,
            "{text}"
        );
    }
}

#[test]
fn 수의_꼴을_읽고_같은_꼴로_적는다() {
    for (cells, expected) in [
        // 쉼표와 소수 자리
        ("1,234/5", "1,239"),
        ("1000/2000", "3000"),
        ("1.5/2.25", "3.75"),
        ("999/1,001", "2,000"),
        // 단위는 모두 같을 때만
        ("1,000원/500원", "1,500원"),
        ("12.5%/7.5%", "20.0%"),
        ("100원/5%", "105"),
        // 음수
        ("△1,200/200", "△1,000"),
        ("(1,200)/200", "(1,000)"),
        ("−3/1", "-2"),
        ("△5/10", "5"),
        ("0.1/0.2", "0.3"),
    ] {
        let mut session = table(&format!("{cells}/"));
        sum(&mut session, "r1c1:r3c1", "sum").unwrap();
        assert_eq!(shown(&mut session), format!("{}|{expected}", cells.replace('/', "|")));
    }
}

#[test]
fn 수가_아닌_것은_건너뛰고_몇_칸을_셌는지_말한다() {
    let mut session = table("10/3월/미정/1,23/2026.12.26/5명/20/");
    let said = sum(&mut session, "r1c1:r8c1", "sum").unwrap();
    assert_eq!(said, ["글이 든 7칸 가운데 2칸을 더했다: 30"]);
    let mut session = table("가/나/");
    assert_eq!(
        sum(&mut session, "r1c1:r3c1", "sum").unwrap_err(),
        "고른 칸에 수가 없다"
    );
    let mut session = table("(5)/10/");
    let said = sum(&mut session, "r1c1:r3c1", "sum").unwrap();
    assert_eq!(said, ["2칸을 더했다: 5", "괄호 안의 수는 음수로 읽었다"]);
}

#[test]
fn 평균은_나누어떨어지지_않으면_한_자리까지_반올림한다() {
    for (cells, expected) in [
        ("10/20/30", "20"),
        ("1/2/2", "1.7"),
        ("1/1/2", "1.3"),
        ("△1/△2/△2", "△1.7"),
        ("1.25/1.25/1.26", "1.25"),
        ("1,000/2,001/3,000", "2,000.3"),
    ] {
        let mut session = table(&format!("{cells}/"));
        sum(&mut session, "r1c1:r4c1", "average").unwrap();
        assert_eq!(shown(&mut session).rsplit('|').next(), Some(expected), "{cells}");
    }
}

#[test]
fn 합친_칸은_덮는_칸들_안의_수만_센다() {
    // 첫 줄의 두 칸을 합쳤다. 아래의 두 칸 가운데 어느 칸의 것도 아니다.
    let mut session = table("100||/1|2|/|| ");
    session
        .run("cell.merge", json!({ "table": "s1/p2/t1", "cells": "r1c1:r1c2" }))
        .unwrap();
    session
        .run("cell.merge", json!({ "table": "s1/p2/t1", "cells": "r3c1:r3c2" }))
        .unwrap();
    sum(&mut session, "r1c1:r3c2", "sum").unwrap();
    assert_eq!(shown(&mut session), "100||1|2||103|");
}
