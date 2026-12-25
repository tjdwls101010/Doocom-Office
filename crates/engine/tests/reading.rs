//! AI가 읽는 꼴: 문단마다 한 줄, 표는 줄마다 한 줄, 모양의 요약

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{Part, Session, View};
use serde_json::{Value, json};
use std::path::Path;

fn read(session: &mut Session, part: Part, view: &View) -> Value {
    session.inspect(part, view, Path::new("")).unwrap()
}

/// 값들이 적힌 차례는 뜻이 없다. 함께 빌드한 것에 따라 달라지기도 한다.
fn in_order(own: &str) -> String {
    own.replace("{\"size\":\"14pt\",\"bold\":true}", "{\"bold\":true,\"size\":\"14pt\"}")
}

fn lines(session: &mut Session, view: &View) -> Vec<String> {
    let own = read(session, Part::Lines, view);
    own["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|own| own.as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn 문단마다_한_줄이고_표는_줄마다_한_줄이다() {
    let mut session = workshop_with_fields();
    let own = lines(&mut session, &View::default());
    assert_eq!(
        own,
        [
            // 첫 문단은 14pt로 진하지만 모두 그러하므로 섞인 것이 아니다.
            "[s1/p1 · 1쪽] 가나다라마",
            "[s1/p2] 바사 아자차",
            "[s1/p3 · 번호 1.] 카타 파하",
            "[s1/p4 · 2쪽 · ⟦t1⟧=표 32×14mm] ⟦t1⟧",
            "[s1/p4/t1] 표 3줄 3칸",
            // 합친 칸은 덮는 줄과 칸의 범위로 부른다.
            "[s1/p4/t1/r1] c1-2: 이름 | r1-2c3: 비고",
            "[s1/p4/t1/r2] c1: 성진 | c2: 서울",
            "[s1/p4/t1/r3] c1: | c2: 부산 | c3: 없음",
            "[s1/p4/t1/caption/p1 · 캡션] 표 이름",
            "[s1/p5 · 3쪽 · ⟦o1⟧=그림 11×5mm · ⟦o2⟧=글상자 11×5mm] 그림⟦o1⟧상자⟦o2⟧",
            "[s1/p5/o2/p1 · 글상자] 상자",
            "[s1/p6 · ⟦n1⟧=주석] 주석⟦n1⟧뒤",
            "[s1/p6/n1/p1 · 주석] 각주",
            "[s1/p7] 끝",
        ]
        .into_iter()
        .chain(own[14..].iter().map(|own| &own[..]))
        .collect::<Vec<_>>()
    );
    // 빈 누름틀은 안내문이 글이 아니라는 것을 말한다.
    let blank = own.iter().find(|own| own.contains("누름틀")).unwrap();
    assert!(blank.contains("⟦f1⟧"), "{blank}");
}

#[test]
fn 섞인_모양은_명령에_줄_수_있는_값으로_말한다() {
    let mut session = Session::from_bytes(
        &hwpx(&[("<hp:t>처음</hp:t>", &[]), ("<hp:t>예산은 백만 원이다</hp:t>", &[])]),
        fonts(),
    )
    .unwrap();
    let set = json!({ "from": "s1/p2@4", "to": "s1/p2@8", "set": { "bold": true, "size": "14pt" } });
    session.run("char.format", set).unwrap();
    let second = |session: &mut Session| in_order(&lines(session, &View::default())[1]);
    assert_eq!(
        second(&mut session),
        "[s1/p2 · ⟦1⟧={\"bold\":true,\"size\":\"14pt\"}] 예산은 ⟦1⟧백만 원⟦/1⟧이다"
    );
    // 줄을 맞추려고 자간만 바꾼 것은 적지 않는다. 고쳐 써도 고치지 않은 글자의 자간은 남는다.
    session.undo();
    session
        .run(
            "char.format",
            json!({ "from": "s1/p2@4", "to": "s1/p2@8", "set": { "spacing": -7 } }),
        )
        .unwrap();
    assert_eq!(second(&mut session), "[s1/p2] 예산은 백만 원이다");
    let spacing = |session: &Session, at: usize| {
        let own = &session.document().sections[0].paragraphs[1];
        session
            .document()
            .styles
            .char_shape(own.shape_at(at))
            .unwrap()
            .spacing
            .0[0]
    };
    let outcome = session
        .run(
            "text.rewrite",
            json!({ "at": "s1/p2", "text": "올해 예산은 백만 원이다" }),
        )
        .unwrap();
    assert!(outcome.said.is_empty(), "{:?}", outcome.said);
    assert_eq!([3, 7, 8, 11, 12].map(|at| spacing(&session, at)), [0, -7, -7, 0, 0]);
}

#[test]
fn 길면_끊고_이어_읽을_곳을_준다() {
    let long = "가나다라마바사아자차 ".repeat(200);
    let own: Vec<String> = (0..20).map(|own| format!("<hp:t>{own} {long}</hp:t>")).collect();
    let own: Vec<(&str, &[(usize, i32)])> = own.iter().map(|own| (&own[..], &[][..])).collect();
    let mut session = Session::from_bytes(&hwpx(&own), fonts()).unwrap();
    let (mut view, mut all, mut calls) = (View::default(), vec![], 0);
    loop {
        let own = read(&mut session, Part::Lines, &view);
        assert_eq!(own["total"], 20);
        all.extend(
            own["lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|own| own.as_str().unwrap().len()),
        );
        calls += 1;
        // 이어 읽은 첫 줄에도 쪽이 있다.
        assert!(own["lines"][0].as_str().unwrap().contains("쪽]"));
        let Some(next) = own["next"].as_str() else { break };
        view.cursor = Some(next.to_owned());
    }
    assert_eq!((all.len(), calls > 1), (20, true));
}

#[test]
fn 고른_곳과_찾는_말로_좁힌다() {
    let mut session = workshop();
    let at = |own: &str| View {
        at: Some(own.parse().unwrap()),
        ..View::default()
    };
    assert_eq!(lines(&mut session, &at("s1/p2")), ["[s1/p2 · 1쪽] 바사 아자차"]);
    let words = View {
        query: Some("서울".into()),
        ..View::default()
    };
    let own = lines(&mut session, &words);
    // 표의 머리와 그 말이 든 줄
    assert_eq!(own.len(), 2);
    assert!(own[1].ends_with("c1: 성진 | c2: 서울"));
}

#[test]
fn 모양의_요약은_많은_것부터고_나머지는_다른_것만_적는다() {
    let mut session = workshop();
    let own = read(&mut session, Part::Looks, &View::default());
    let looks: Vec<&str> = own["looks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|own| own.as_str().unwrap())
        .collect();
    assert_eq!(own["total"], 3);
    // 2번과 5~7번 문단, 글이 있는 칸 여섯, 캡션, 글상자, 각주
    assert!(
        looks[0].starts_with("13문단(s1/p2, s1/p5~p7, s1/p4/t1 안 7문단, s1/p5/o2 안 1문단, s1/p6/n1 안 1문단) {"),
        "{}",
        looks[0]
    );
    assert!(looks[0].contains("\"size\":\"10pt\"") && looks[0].contains("\"alignment\":\"left\""));
    let rest: Vec<String> = looks[1..].iter().map(|own| in_order(own)).collect();
    assert!(
        rest.contains(&"1문단(s1/p1) {\"char\":{\"bold\":true,\"size\":\"14pt\"}}".to_owned()),
        "{rest:?}"
    );
    assert!(
        rest.iter()
            .any(|own| own.starts_with("1문단(s1/p3) {\"para\":{\"list\":")),
        "{rest:?}"
    );
}
