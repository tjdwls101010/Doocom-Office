//! 한 줄 당기기. 기대값은 시험용 글꼴에서 손으로 셌다: 한글 한 자가 글자 크기만큼 넓고, 단은 100pt다.
//!
//! 5pt 글자는 한 줄에 20자다. 폭은 `docs/layout-rules.md`의 규칙대로 센다: 한 단위가 4이므로 한 자는 125단위(500)이고, 자간은 그 폭의 비율을 반올림하며, 줄의 마지막 글자에는 세지 않는다. 21자는 자간이 -5%면 -6단위라 20 × 476 + 500 = 10,020으로 넘치고, -6%면 -7.5 → -8단위라 20 × 468 + 500 = 9,860으로 들어간다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::Session;
use serde_json::{Value, json};

/// 둘째 문단부터 이 글들이 든 문서. 글자는 5pt다. 첫 문단에는 용지 설정이 들어 글자 자리가 하나씩 밀리므로 비워 둔다.
fn small(paragraphs: &[&str]) -> Session {
    let texts: Vec<String> = paragraphs.iter().map(|own| format!("<hp:t>{own}</hp:t>")).collect();
    let mut every: Vec<(&str, &[(usize, i32)])> = vec![("", &[])];
    every.extend(texts.iter().map(|own| (&own[..], &[][..])));
    let mut session = Session::from_bytes(&hwpx(&every), fonts()).unwrap();
    let last = format!("s1/p{}", every.len());
    let set = json!({ "from": "s1/p2", "to": last, "set": { "size": "5pt" } });
    run(&mut session, "char.format", set).unwrap();
    session
}

fn run(session: &mut Session, id: &str, params: Value) -> Result<Vec<String>, String> {
    let outcome = session.run(id, params).map_err(|error| error.to_string())?;
    Ok(outcome.said)
}

/// 문단의 줄마다의 글자 수
fn lines(session: &mut Session, paragraph: usize) -> Vec<usize> {
    let pages = session.pages().clone();
    let lines = pages.iter().flat_map(|page| page.lines());
    lines
        .filter(|line| line.path.is_body() && line.path.index() == paragraph)
        .map(|line| line.end - line.line.start)
        .collect()
}

fn spacing(session: &Session, at: &str) -> Value {
    let from = at.to_owned().try_into().unwrap();
    session.formats(&from, &from).unwrap().char["spacing"]["hangul"].clone()
}

#[test]
fn 줄이_하나_줄어드는_가장_작은_자간을_찾는다() {
    let mut session = small(&[&"가".repeat(21)]);
    assert_eq!(lines(&mut session, 1), [20, 1]);
    let whole = json!({ "from": "s1/p2", "to": "s1/p2" });
    // 5%로는 아직 20만큼 넘친다.
    let nearly = json!({ "from": "s1/p2", "to": "s1/p2", "limit": 5 });
    let before = session.document().clone();
    let recorded = session.recorded();
    let why = run(&mut session, "para.tighten", nearly).unwrap_err();
    assert_eq!(why, "자간을 5% 더 줄여도 줄이 줄지 않는다");
    assert!(*session.document() == before && session.recorded() == recorded);
    assert_eq!(
        run(&mut session, "para.tighten", whole).unwrap(),
        ["자간을 6% 줄여 한 줄을 줄였다"]
    );
    assert_eq!(lines(&mut session, 1), [21]);
    assert_eq!(spacing(&session, "s1/p2@3"), -6);
    assert_eq!(session.undo_name(), Some("한 줄 당기기"));
    session.undo();
    assert!(*session.document() == before);
}

#[test]
fn 한_번에_한_줄만_줄인다() {
    // 41자는 세 줄(20, 20, 1)이다. 6%면 한 줄에 21자라 두 줄이 된다.
    let mut session = small(&[&"가".repeat(41)]);
    assert_eq!(lines(&mut session, 1).len(), 3);
    run(
        &mut session,
        "para.tighten",
        json!({ "from": "s1/p2@7", "to": "s1/p2@9" }),
    )
    .unwrap();
    assert_eq!(lines(&mut session, 1).len(), 2);
}

#[test]
fn 글자마다의_자간_차이를_지키고_한도는_지금_값에서_잰다() {
    let mut session = small(&[&"가".repeat(21)]);
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p2@0", "to": "s1/p2@10", "set": { "spacing": -1 } }),
    )
    .unwrap();
    // 10자가 이미 1% 좁다. 5%를 더 줄이면 10 × 468 + 10 × 476 + 500 = 9,940이라 들어가고, 4%면 -6.25와 -5단위라 10 × 476 + 10 × 480 + 500 = 10,060으로 넘친다.
    run(&mut session, "para.tighten", json!({ "from": "s1/p2", "to": "s1/p2" })).unwrap();
    assert_eq!(
        (spacing(&session, "s1/p2@3"), spacing(&session, "s1/p2@15")),
        (json!(-6), json!(-5))
    );
    // 가장 좁은 자간에 닿은 글자가 있으면 더 줄일 수 없다.
    let mut session = small(&[&"가".repeat(80)]);
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p2@0", "to": "s1/p2@1", "set": { "spacing": -50 } }),
    )
    .unwrap();
    assert!(run(&mut session, "para.tighten", json!({ "from": "s1/p2", "to": "s1/p2" })).is_err());
    assert_eq!(spacing(&session, "s1/p2@15"), 0);
}

#[test]
fn 한_줄짜리_문단은_거절한다() {
    let mut session = small(&["가나다", ""]);
    let why = run(&mut session, "para.tighten", json!({ "from": "s1/p2", "to": "s1/p3" })).unwrap_err();
    assert_eq!(why, "한 줄짜리 문단이라 당길 줄이 없다");
}

#[test]
fn 여러_문단은_저마다_하고_되는_것만_당긴다() {
    // 21자(6%면 됨), 한 줄, 30자(안 됨), 41자(6%면 됨)
    let texts = [21, 3, 30, 41].map(|count| "가".repeat(count));
    let mut session = small(&texts.each_ref().map(|own| &own[..]));
    let recorded = session.recorded();
    let said = run(&mut session, "para.tighten", json!({ "from": "s1/p2", "to": "s1/p5" })).unwrap();
    assert_eq!(said, ["3곳 가운데 2곳에서 한 줄씩 줄였다"]);
    assert_eq!([1, 2, 3, 4].map(|own| lines(&mut session, own).len()), [1, 1, 2, 2]);
    let now = ["s1/p2@1", "s1/p3@1", "s1/p4@1", "s1/p5@1"].map(|own| spacing(&session, own));
    assert_eq!(now, [-6, 0, 0, -6].map(|own| json!(own)));
    assert_eq!(session.recorded(), recorded + 1);
}

#[test]
fn 표의_칸과_스크립트에서도_된다() {
    let mut session = small(&[""]);
    let text = "가".repeat(25);
    let table = json!({ "at": "s1/p2", "rows": 1, "columns": 1, "text": [[text]] });
    run(&mut session, "table.create", table).unwrap();
    let small = json!({ "from": "s1/p2/t1/r1c1/p1", "to": "s1/p2/t1/r1c1/p1", "set": { "size": "5pt" } });
    run(&mut session, "char.format", small).unwrap();
    let cell = json!({ "from": "s1/p2/t1/r1c1/p1", "to": "s1/p2/t1/r1c1/p1", "limit": 40 });
    let count = |session: &mut Session| {
        let pages = session.pages().iter();
        pages
            .flat_map(|page| page.lines())
            .filter(|line| !line.path.is_body())
            .count()
    };
    let before = count(&mut session);
    assert!(before > 1);
    let ops = json!([{ "do": "para.tighten", "with": cell }]);
    let outcome = session.run_all(serde_json::from_value(ops).unwrap(), None).unwrap();
    assert!(outcome.said[0].contains("한 줄을 줄였다"), "{outcome:?}");
    assert_eq!(count(&mut session), before - 1);
}
