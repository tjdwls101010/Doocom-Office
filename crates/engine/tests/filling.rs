//! 두컴 AI가 템플릿을 채우거나 새 문서를 만든 것은 확인할 곳 하나로 묶이고, 사람의 글을 고친 것은 따로 남는다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{Errand, FileFormat, Operation, ReviewReport, Session, SpotKind};
use serde_json::{Value, json};
use std::time::Duration;

fn ops(own: Value) -> Vec<Operation> {
    serde_json::from_value(own).unwrap()
}

fn plan() -> Session {
    Session::from_template("plan", FileFormat::Hwpx, fonts()).unwrap()
}

/// 부탁 하나를 처음부터 넣기까지
fn ask(session: &mut Session, work: impl FnOnce(&mut Errand)) -> ReviewReport {
    let mut errand = session.errand(None).unwrap();
    work(&mut errand);
    let fitted = errand.fit(session.twin()).unwrap();
    let report = fitted.report().unwrap();
    session.take(fitted, "두컴 AI의 편집").unwrap();
    report
}

/// 안내 문장과 누름틀을 모두 채운다.
fn fill_all(errand: &mut Errand) {
    let left = errand.session().unfilled().unwrap().places;
    let all = left.iter().enumerate().map(|(at, own)| match own.offset {
        Some(_) => json!({ "do": "field.fill", "with": { "field": { "at": own }, "text": format!("값 {at}") } }),
        None => json!({ "do": "text.rewrite", "with": { "at": own, "text": format!("쓴 글 {at}") } }),
    });
    errand.run(ops(all.collect())).unwrap();
}

fn kinds(own: &ReviewReport) -> Vec<SpotKind> {
    own.spots.iter().map(|own| own.kind).collect()
}

fn edit(errand: &mut Errand, command: &str, with: Value) {
    errand.run(ops(json!([{ "do": command, "with": with }]))).unwrap();
}

#[test]
fn 빈_문서에서_만든_것은_한_곳이고_되돌리면_빈_문서다() {
    let mut session = Session::new(FileFormat::Hwpx, fonts());
    let blank = session.document().clone();
    let report = ask(&mut session, |own| {
        edit(own, "document.start", json!({ "template": "plan" }));
        fill_all(own);
    });
    assert_eq!(kinds(&report), [SpotKind::Begun]);
    assert!(report.figures.is_empty() && report.spots[0].can_revert);
    // 일정과 예산의 보기가 남았다.
    let left = report.unfilled.unwrap();
    assert_eq!((left.count, left.samples.len()), (0, 2));
    let made = session.document().clone();
    let review = session.review().unwrap();
    assert_eq!(kinds(&review), [SpotKind::Begun]);
    let done = session.revert(&review.spots[0].ids).unwrap();
    assert_eq!((done.done, done.left), (1, 0));
    assert!(*session.document() == blank && session.review().is_none());
    assert!(session.undo() && *session.document() == made);
    assert_eq!(kinds(&session.review().unwrap()), [SpotKind::Begun]);
    // 사람이 이어 쓴 뒤에는 그 글까지 사라지므로 이것만 되돌리지 않는다.
    session.type_text("가", Duration::ZERO).unwrap();
    let review = session.review().unwrap();
    assert!(kinds(&review) == [SpotKind::Begun] && !review.spots[0].can_revert);
    let done = session.revert(&review.spots[0].ids).unwrap();
    assert_eq!((done.done, done.left), (0, 1));
    session.accept(&review.spots[0].ids);
    assert!(session.review().is_none());
    // 템플릿 없이 쓴 것도, 가로로 만든 빈 문서에서 쓴 것도 그렇다.
    let mut session = Session::new(FileFormat::Hwpx, fonts());
    session
        .run("page.setup", json!({ "at": "s1/p1", "set": { "landscape": true } }))
        .unwrap();
    let report = ask(&mut session, |own| {
        edit(
            own,
            "text.insert",
            json!({ "at": "s1/p1", "text": "제목\n본문 100원\n끝" }),
        );
    });
    assert_eq!((kinds(&report), report.unfilled), (vec![SpotKind::Begun], None));
}

#[test]
fn 템플릿을_채운_것은_한_곳이고_함께_되돌아간다() {
    let mut session = plan();
    let before = texts(&session);
    let tables = session.unfilled().unwrap().samples;
    let report = ask(&mut session, |own| {
        fill_all(own);
        // 표의 보기 값, 일정표의 막대, 지운 줄과 절, 이어서 더한 문단까지다.
        edit(
            own,
            "text.rewrite",
            json!({ "at": format!("{}/r2c2/p1", tables[1]), "text": "48" }),
        );
        edit(
            own,
            "table.delete_rows",
            json!({ "table": tables[1], "from": 4, "to": 4 }),
        );
        edit(
            own,
            "cell.format",
            json!({ "table": tables[0], "cells": "r2c1:r2c3", "set": { "fill": "#FFFFFF" } }),
        );
        edit(own, "para.delete", json!({ "from": "s1/p5", "to": "s1/p5" }));
        edit(own, "text.insert", json!({ "at": "s1/p4", "text": "\n더한 줄 30명" }));
    });
    assert_eq!(kinds(&report), [SpotKind::Filled], "{:#?}", report.spots);
    assert!(report.figures.is_empty() && report.looks_kept, "{:?}", report.figures);
    let spot = &report.spots[0];
    assert_eq!(spot.parts.len(), spot.count);
    assert!(spot.parts.iter().any(|own| own.text.as_deref() == Some("더한 줄 30명")));
    assert!(spot.parts.iter().any(|own| own.text.is_none()), "지운 문단");
    let ids = session.review().unwrap().spots[0].ids.clone();
    session.revert(&ids).unwrap();
    assert!(session.review().is_none());
    assert_eq!(texts(&session), before);
    assert_eq!(session.unfilled().unwrap().count, 20);
}

#[test]
fn 사람이_쓴_글을_고친_것은_따로_남는다() {
    let mut session = plan();
    let tables = session.unfilled().unwrap().samples;
    session
        .run(
            "text.rewrite",
            json!({ "at": "s1/p4", "text": "□ 예산은 100억 원이다" }),
        )
        .unwrap();
    let cell = |row: usize| format!("{}/r{row}c2/p1", tables[1]);
    session
        .run("text.rewrite", json!({ "at": cell(2), "text": "250" }))
        .unwrap();
    let report = ask(&mut session, |own| {
        edit(
            own,
            "text.rewrite",
            json!({ "at": "s1/p4", "text": "□ 예산은 120억 원이다" }),
        );
        edit(own, "text.rewrite", json!({ "at": "s1/p5", "text": "ㅇ 채운 글" }));
        edit(own, "text.rewrite", json!({ "at": cell(3), "text": "90" }));
        // 사람이 고친 표에서도 안내를 둔 칸과 누름틀은 채운 것이다.
        edit(
            own,
            "field.fill",
            json!({ "field": { "name": "작성 부서" }, "text": "기획과" }),
        );
    });
    assert_eq!(
        kinds(&report),
        [SpotKind::Filled, SpotKind::Text, SpotKind::Text],
        "{:#?}",
        report.spots
    );
    assert_eq!(report.spots[0].count, 2);
    let figures: Vec<_> = report
        .figures
        .iter()
        .map(|own| (own.before.as_str(), own.after.as_deref()))
        .collect();
    assert_eq!(figures, [("100억원", Some("120억원")), ("70", Some("90"))]);
}

#[test]
fn 사람이_본문에_친_수는_보기_표에_같은_수가_있어도_사람의_것이다() {
    let mut session = plan();
    session
        .run("text.rewrite", json!({ "at": "s1/p5", "text": "70" }))
        .unwrap();
    let report = ask(&mut session, |own| {
        edit(own, "text.rewrite", json!({ "at": "s1/p5", "text": "90" }))
    });
    assert_eq!(kinds(&report), [SpotKind::Text]);
    assert_eq!(
        (&report.figures[0].before[..], report.figures[0].after.as_deref()),
        ("70", Some("90"))
    );
    // 통째로 지운 것도 같다.
    let mut session = plan();
    session
        .run("text.rewrite", json!({ "at": "s1/p5", "text": "70" }))
        .unwrap();
    let report = ask(&mut session, |own| {
        edit(own, "para.delete", json!({ "from": "s1/p5", "to": "s1/p5" }));
    });
    assert_ne!(kinds(&report), [SpotKind::Filled]);
    assert_eq!(report.figures[0].before, "70");
}

#[test]
fn 채운_것을_다시_고치게_해도_한_곳이고_제목의_모양을_바꾼_것은_따로다() {
    let mut session = plan();
    ask(&mut session, |own| {
        edit(
            own,
            "text.rewrite",
            json!({ "at": "s1/p4", "text": "□ 처음 쓴 글 10명" }),
        )
    });
    ask(&mut session, |own| {
        edit(
            own,
            "text.rewrite",
            json!({ "at": "s1/p4", "text": "□ 다시 쓴 글 20명" }),
        );
        edit(own, "text.rewrite", json!({ "at": "s1/p5", "text": "ㅇ 둘째 글" }));
        edit(
            own,
            "char.format",
            json!({ "from": "s1/p3", "to": "s1/p3", "set": { "color": "#FF0000" } }),
        );
    });
    let review = session.review().unwrap();
    assert_eq!(
        kinds(&review),
        [SpotKind::Look, SpotKind::Filled],
        "{:#?}",
        review.spots
    );
    assert!(review.figures.is_empty() && review.spots[1].count == 2);
    // 새 문서를 만든 뒤의 부탁은 무엇을 고쳤는지 따로 보인다.
    let mut session = Session::new(FileFormat::Hwpx, fonts());
    ask(&mut session, |own| {
        edit(own, "text.insert", json!({ "at": "s1/p1", "text": "제목\n본문 100원" }))
    });
    ask(&mut session, |own| {
        edit(own, "text.rewrite", json!({ "at": "s1/p2", "text": "본문 200원" }))
    });
    let review = session.review().unwrap();
    assert_eq!(kinds(&review), [SpotKind::Begun, SpotKind::Text]);
    assert!(!review.spots[0].can_revert && review.figures.len() == 1 && review.spots[1].number == 2);
    session.revert_all().unwrap();
    assert!(session.review().is_none() && texts(&session) == [""]);
}

/// 앞의 부탁을 확인하지 않은 채 이어 부탁해도, 그사이 사람이 쓴 것을 지우거나 고친 것은 보인다.
#[test]
fn 앞에서_채운_곳의_옆과_안에_사람이_쓴_것도_따로_남는다() {
    // 채운 문단 앞에 사람이 끼운 문단을 지웠다.
    let mut session = plan();
    ask(&mut session, |own| {
        edit(own, "text.rewrite", json!({ "at": "s1/p5", "text": "ㅇ 채운 글" }))
    });
    session
        .run("text.insert", json!({ "at": "s1/p5@0", "text": "예산은 777억 원\n" }))
        .unwrap();
    ask(&mut session, |own| {
        edit(own, "para.delete", json!({ "from": "s1/p5", "to": "s1/p5" }))
    });
    let review = session.review().unwrap();
    assert!(kinds(&review).contains(&SpotKind::Removed), "{:#?}", review.spots);
    assert_eq!(review.figures[0].before, "777억원");

    // 바탕색만 바꾼 표에 사람이 적은 숫자를 줄째 지웠다.
    let mut session = plan();
    let table = session.unfilled().unwrap().samples[1].to_string();
    ask(&mut session, |own| {
        edit(
            own,
            "cell.format",
            json!({ "table": table, "cells": "r3c1", "set": { "fill": "#FFFFFF" } }),
        )
    });
    session
        .run(
            "text.rewrite",
            json!({ "at": format!("{table}/r3c2/p1"), "text": "777" }),
        )
        .unwrap();
    ask(&mut session, |own| {
        edit(own, "table.delete_rows", json!({ "table": table, "from": 3, "to": 3 }))
    });
    let review = session.review().unwrap();
    assert!(!kinds(&review).contains(&SpotKind::Filled), "{:#?}", review.spots);
    assert!(
        review.figures.iter().any(|own| own.before == "777"),
        "{:?}",
        review.figures
    );
}

#[test]
fn 사람이_넣은_개체를_지운_것은_채운_것이_아니다() {
    let inside = |table: &str, command: &str, params: Value| {
        let mut session = plan();
        let table = match table {
            "" => String::new(),
            _ => session.unfilled().unwrap().samples[1].to_string(),
        };
        let at = if table.is_empty() {
            "s1/p5".to_owned()
        } else {
            format!("{table}/r3c3/p1")
        };
        let mut params = params;
        params["at"] = json!(at);
        session.run(command, params).unwrap();
        let report = ask(&mut session, |own| match table.is_empty() {
            true => edit(
                own,
                "para.delete",
                json!({ "from": "s1/p5", "to": "s1/p5", "objects": true }),
            ),
            false => edit(own, "table.delete_rows", json!({ "table": table, "from": 3, "to": 3 })),
        });
        assert!(
            !kinds(&report).contains(&SpotKind::Filled),
            "{command}: {:#?}",
            report.spots
        );
    };
    let shape = json!({ "kind": "rectangle", "width": "20mm", "height": "5mm" });
    inside("", "shape.insert", shape.clone());
    inside("표", "shape.insert", shape);
    inside(
        "표",
        "note.insert",
        json!({ "kind": "footnote", "text": "근거는 777억 원" }),
    );
    inside(
        "표",
        "table.create",
        json!({ "rows": 1, "columns": 2, "text": [["안의 표", "777"]] }),
    );
}

#[test]
fn 사람의_문단을_나눈_뒤쪽은_옆의_채운_것에_들지_않는다() {
    let mut session = plan();
    let whole = "예산은 100억 원이다. 인력은 30명이다";
    session
        .run("text.rewrite", json!({ "at": "s1/p4", "text": whole }))
        .unwrap();
    ask(&mut session, |own| {
        edit(
            own,
            "text.replace",
            json!({ "find": { "text": "이다. 인력" }, "replace": "이다.\n인력" }),
        );
        edit(own, "text.rewrite", json!({ "at": "s1/p6", "text": "ㅇ 채운 글" }));
    });
    let review = session.review().unwrap();
    assert!(review.figures.is_empty(), "{:?}", review.figures);
    let mine: Vec<_> = review.spots.iter().filter(|own| own.kind != SpotKind::Filled).collect();
    let ids: Vec<_> = mine.iter().flat_map(|own| own.ids.clone()).collect();
    session.revert(&ids).unwrap();
    let count = texts(&session).iter().filter(|own| own.contains("인력은 30명")).count();
    assert_eq!((count, &texts(&session)[3][..]), (1, whole));
}

#[test]
fn 새_문서를_고친_뒤에도_나머지는_되돌리고_다시_비우면_다시_새_문서다() {
    let mut session = Session::new(FileFormat::Hwpx, fonts());
    ask(&mut session, |own| {
        edit(own, "text.insert", json!({ "at": "s1/p1", "text": "제목\n본문 100억" }))
    });
    session
        .run("text.insert", json!({ "at": "s1/p1@0", "text": "사람 " }))
        .unwrap();
    ask(&mut session, |own| {
        edit(own, "text.rewrite", json!({ "at": "s1/p2", "text": "본문 200억" }))
    });
    let done = session.revert_all().unwrap();
    assert_eq!((done.done, done.left), (1, 1));
    assert_eq!(texts(&session), ["사람 제목", "본문 100억"]);
    // 사람이 모두 지우고 다시 쓰게 했다.
    session
        .run("text.delete", json!({ "from": "s1/p1", "to": "s1/p2" }))
        .unwrap();
    assert_eq!(texts(&session), [""]);
    ask(&mut session, |own| {
        edit(own, "text.insert", json!({ "at": "s1/p1", "text": "새 제목\n새 본문" }))
    });
    let review = session.review().unwrap();
    assert!(
        kinds(&review) == [SpotKind::Begun] && review.spots[0].can_revert,
        "{:#?}",
        review.spots
    );
}
