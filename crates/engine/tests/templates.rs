//! 템플릿에서 시작하는 두 길(파일처럼 열기, 빈 문서에 깔기)이 템플릿 파일 그대로를 내놓고, 무엇을 아직 채우지 않았는지 안다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{Address, Clash, FileFormat, Operation, Part, Session, View, templates};
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path, time::Duration};

fn ops(own: Value) -> Vec<Operation> {
    serde_json::from_value(own).unwrap()
}

fn started(key: &str) -> Session {
    let mut own = Session::new(FileFormat::Hwpx, fonts());
    own.run("document.start", json!({ "template": key })).unwrap();
    own
}

fn opened(key: &str) -> Session {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("templates/{key}.hwpx"));
    Session::open(&file, None, fonts()).unwrap()
}

/// 쪽마다의 그림. 그리는 코드가 없는 곳에서는 줄과 개체의 자리로 견준다.
fn look(session: &mut Session) -> Vec<Vec<u8>> {
    let count = session.pages().iter().len();
    #[cfg(target_os = "macos")]
    return (1..=count)
        .map(|own| session.page_picture(own, 60.0).unwrap())
        .collect();
    #[cfg(not(target_os = "macos"))]
    return (0..count)
        .map(|own| {
            let pages = session.pages();
            let page = pages.iter().nth(own).unwrap();
            let lines: Vec<_> = page.lines().iter().map(|own| (own.path.clone(), own.line)).collect();
            let objects: Vec<_> = page.objects().iter().map(|own| (own.owner.clone(), own.area)).collect();
            format!("{lines:?} {objects:?}").into_bytes()
        })
        .collect();
}

fn places(session: &Session) -> Vec<String> {
    let own = session.unfilled().map(|own| own.places).unwrap_or_default();
    own.iter().map(ToString::to_string).collect()
}

#[test]
fn 갤러리와_명령과_파일을_바로_연_것이_쪽마다_같다() {
    for own in templates() {
        let direct = look(&mut opened(own.key));
        for format in [FileFormat::Hwpx, FileFormat::Hwp] {
            let mut gallery = Session::from_template(own.key, format, fonts()).unwrap();
            assert!(look(&mut gallery) == direct, "{} {format:?} 갤러리", own.key);
            // 파일을 연 것이 아니라 새 문서다. 닫을 때 묻지 않고, 처음 저장할 때 자리를 묻는다.
            assert!(!gallery.is_modified() && gallery.revision().is_empty());
            let (bytes, report) = gallery.to_bytes().unwrap();
            assert!(report.lost.is_empty(), "{} {format:?}: {:?}", own.key, report.lost);
            assert_eq!(bytes.starts_with(b"PK"), format == FileFormat::Hwpx);
            assert!(
                look(&mut Session::from_bytes(&bytes, fonts()).unwrap()) == direct,
                "{} {format:?} 갤러리에서 저장",
                own.key
            );
        }
        let mut made = started(own.key);
        assert!(look(&mut made) == direct, "{} 명령", own.key);
        for format in [FileFormat::Hwpx, FileFormat::Hwp] {
            let (bytes, report) = made.to_bytes_as(format).unwrap();
            assert!(report.lost.is_empty(), "{} {format:?}: {:?}", own.key, report.lost);
            assert!(
                look(&mut Session::from_bytes(&bytes, fonts()).unwrap()) == direct,
                "{} {format:?} 명령에서 저장",
                own.key
            );
        }
    }
}

#[test]
fn 템플릿_파일은_규칙에_맞고_쓰지_않는_자료가_없다() {
    for own in templates() {
        let mut session = opened(own.key);
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("templates/{}.hwpx", own.key));
        let check = session.inspect(Part::Check, &View::default(), &file).unwrap();
        assert_eq!(check["total"], 0, "{}: {check}", own.key);
        assert_eq!(session.document().information.title, own.name);
        let used = session.document().resources.as_slice().len();
        assert_eq!(used, if own.key == "work-report" { 6 } else { 0 }, "{}", own.key);
        assert_eq!(
            session.pages().iter().len(),
            match own.key {
                "work-report" => 16,
                "plan" => 2,
                _ => 1,
            }
        );
        // 누름틀에는 저마다 이름이 있어야 받은 양식의 빈 누름틀과 가린다.
        let fields = session.inspect(Part::Fields, &View::default(), Path::new("")).unwrap();
        let names: Vec<&str> = fields["fields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|own| own["name"].as_str().unwrap())
            .collect();
        let unique: BTreeSet<&&str> = names.iter().collect();
        assert!(
            !names.contains(&"") && unique.len() == names.len(),
            "{}: {names:?}",
            own.key
        );
    }
    let report = started("work-report");
    let breaks = report
        .document()
        .paragraphs()
        .filter(|(_, own)| own.breaks.page)
        .count();
    assert_eq!(breaks, 15);
}

#[test]
fn 깐_것은_되돌리기_한_번이고_다시_실행하면_돌아온다() {
    let mut session = Session::new(FileFormat::Hwpx, fonts());
    let blank = session.document().clone();
    session.run("document.start", json!({ "template": "plan" })).unwrap();
    let made = session.document().clone();
    assert_eq!(session.undo_name(), Some("템플릿에서 시작하기"));
    assert!(session.undo() && *session.document() == blank && !session.is_modified());
    assert!(session.unfilled().is_none());
    assert!(session.redo() && *session.document() == made);
    // 되돌린 빈 문서에는 다른 것을 깔 수 있다.
    session.undo();
    session.run("document.start", json!({ "template": "minutes" })).unwrap();
    assert_eq!(session.unfilled().unwrap().template, "minutes");
}

#[test]
fn 방금_만든_빈_문서가_아니면_거절하고_아무것도_바꾸지_않는다() {
    let new = || Session::new(FileFormat::Hwpx, fonts());
    let with = |command: &str, params: Value| {
        let mut own = new();
        own.run(command, params).unwrap();
        own
    };
    let mut again = started("minutes");
    again.undo();
    again.redo();
    let bytes = new().to_bytes().unwrap().0;
    let cases = [
        ("글", with("text.insert", json!({ "at": "s1/p1", "text": "가" }))),
        (
            "표",
            with("table.create", json!({ "at": "s1/p1", "rows": 1, "columns": 1 })),
        ),
        (
            "누름틀",
            with("field.click_here", json!({ "at": "s1/p1", "guide": "이름" })),
        ),
        (
            "머리말",
            with("page.header", json!({ "at": "s1/p1", "text": "대외비" })),
        ),
        (
            "용지",
            with("page.setup", json!({ "at": "s1/p1", "set": { "landscape": true } })),
        ),
        ("이미 깐 문서", again),
        (
            "저장하고 다시 연 빈 문서",
            Session::from_bytes(&bytes, fonts()).unwrap(),
        ),
    ];
    for (what, mut session) in cases {
        let before = session.document().clone();
        let error = session
            .run("document.start", json!({ "template": "plan" }))
            .unwrap_err();
        assert!(error.to_string().contains("새 문서를 만들어"), "{what}: {error}");
        assert!(*session.document() == before, "{what}");
    }
    // 다른 명령의 주소는 깔기 전 문서의 것이다.
    let mut session = new();
    let both = json!([
        { "do": "document.start", "with": { "template": "plan" } },
        { "do": "text.insert", "with": { "at": "s1/p1", "text": "가" } },
    ]);
    let error = session.run_all(ops(both), None).unwrap_err().to_string();
    assert!(error.contains("홀로") && !session.is_modified(), "{error}");
}

/// 안내 문장이면 새 글로, 누름틀이면 채운다. `but`번째는 남긴다.
fn fill(session: &mut Session, but: Option<usize>) {
    let left = session.unfilled().unwrap().places;
    let mut all = vec![];
    for (at, own) in left.iter().enumerate().filter(|(at, _)| Some(*at) != but) {
        let is_field = own.offset.is_some();
        all.push(match is_field {
            true => json!({ "do": "field.fill", "with": { "field": { "at": own }, "text": format!("값 {at}") } }),
            false => json!({ "do": "text.rewrite", "with": { "at": own, "text": format!("쓴 글 {at}") } }),
        });
    }
    session.run_all(ops(json!(all)), None).unwrap();
}

#[test]
fn 하나만_남기고_채워_저장하고_다시_열어도_그_하나를_안다() {
    for own in ["short-report", "official-letter", "minutes", "plan"] {
        let count = places(&started(own)).len();
        assert!(count >= 8, "{own}: {count}");
        // 같은 안내가 여러 템플릿에 있어, 어느 것이 남아도 제 이름을 말해야 한다.
        for but in 0..count {
            let mut session = started(own);
            fill(&mut session, Some(but));
            let left = session.unfilled().unwrap();
            assert_eq!((left.template, left.count), (own, 1), "{own} {but}: {left:?}");
        }
        for but in [0, count / 2, count - 1] {
            let mut session = started(own);
            fill(&mut session, Some(but));
            assert_eq!(places(&session).len(), 1, "{own} {but}: {:?}", places(&session));
            for format in [FileFormat::Hwpx, FileFormat::Hwp] {
                let bytes = session.to_bytes_as(format).unwrap().0;
                let again = Session::from_bytes(&bytes, fonts()).unwrap();
                assert_eq!(places(&again), places(&session), "{own} {but} {format:?}");
                assert_eq!(again.unfilled().unwrap().template, own);
            }
            // 채운 것을 되돌리면 다시 센다.
            session.undo();
            assert_eq!(places(&session).len(), count);
        }
        let mut session = started(own);
        fill(&mut session, None);
        match own {
            // 일정과 예산의 보기가 남아 있다.
            "plan" => assert_eq!(
                session.unfilled().map(|own| (own.count, own.samples.len())),
                Some((0, 2))
            ),
            _ => assert_eq!(session.unfilled(), None, "{own}"),
        }
    }
}

#[test]
fn 보기로_넣은_줄이_하나라도_남은_표를_따로_센다() {
    let mut session = started("plan");
    let tables = session.unfilled().unwrap().samples;
    assert_eq!(tables.len(), 2, "월별 일정과 예산: {tables:?}");
    fill(&mut session, None);
    for cell in ["r2c2", "r3c2", "r3c3", "r4c2", "r4c3"] {
        assert_eq!(session.unfilled().unwrap().samples, tables, "{cell}을 고치기 전");
        let cell = format!("{}/{cell}/p1", tables[1]);
        session
            .run("text.rewrite", json!({ "at": cell, "text": "48" }))
            .unwrap();
    }
    assert_eq!(session.unfilled().unwrap().samples, tables[..1]);
    session
        .run("table.delete_rows", json!({ "table": tables[0], "from": 2, "to": 6 }))
        .unwrap();
    assert_eq!(session.unfilled().unwrap().samples, tables[..1]);
    session
        .run(
            "text.rewrite",
            json!({ "at": format!("{}/r2c1/p1", tables[0]), "text": "직원 채용" }),
        )
        .unwrap();
    assert_eq!(session.unfilled(), None);
    for own in ["short-report", "official-letter", "minutes"] {
        assert_eq!(started(own).unfilled().unwrap().samples, [], "{own}");
    }
    assert!(started("work-report").unfilled().unwrap().samples.len() >= 8);
}

#[test]
fn 보기_표는_자리를_비운_칸과_더하거나_지운_칸도_안다() {
    let samples = |own: &Session| own.unfilled().map_or(0, |own| own.samples.len());
    let start = || {
        let mut own = started("plan");
        fill(&mut own, None);
        let table = own.unfilled().unwrap().samples[1].to_string();
        own.run("object.delete", json!({ "object": own.unfilled().unwrap().samples[0] }))
            .unwrap();
        (own, table)
    };
    // 금액만 알아 산출 근거를 비워 둔 것
    let (mut own, _) = start();
    let table = own.unfilled().unwrap().samples[0].to_string();
    for row in 2..=4 {
        own.run(
            "text.rewrite",
            json!({ "at": format!("{table}/r{row}c2/p1"), "text": "48" }),
        )
        .unwrap();
    }
    assert_eq!(samples(&own), 1, "○○회 × ○○만 원");
    for (command, params) in [
        (
            "table.insert_columns",
            json!({ "table": table, "column": 3, "side": "right" }),
        ),
        ("table.delete_columns", json!({ "table": table, "from": 3, "to": 3 })),
    ] {
        let (mut own, _) = start();
        own.run(command, params).unwrap();
        assert_eq!(samples(&own), 1, "{command}");
    }
}

/// 글이 `text`인 문단의 주소
fn at(own: &Session, text: &str) -> String {
    let mut all = own.document().every_paragraph();
    let found = all.find(|(_, own)| own.plain_text().trim() == text);
    Address::of(own.document(), &found.unwrap_or_else(|| panic!("{text}")).0).to_string()
}

fn rewrite(own: &mut Session, at: &str, text: &str) {
    own.run("text.rewrite", json!({ "at": at, "text": text })).unwrap();
}

#[test]
fn 비워_둔_누름틀은_다른_것을_모두_지워도_남은_곳이다() {
    let mut own = started("short-report");
    let left = own.unfilled().unwrap().places;
    let fields: Vec<String> = left
        .iter()
        .map(ToString::to_string)
        .filter(|own| own.contains('@'))
        .collect();
    assert_eq!(fields.len(), 3);
    // 제목만 채우고, 부서와 날짜는 몰라서 두고, 할 일 표와 그 제목은 지웠다.
    own.run(
        "field.fill",
        json!({ "field": { "at": fields[0] }, "text": "야간 개관 결과" }),
    )
    .unwrap();
    for text in places(&own)
        .into_iter()
        .filter(|own| !own.contains('@') && !own.contains("/t1/r2c"))
    {
        rewrite(&mut own, &text, "쓴 글");
    }
    let heading = at(&own, "할 일과 담당");
    rewrite(&mut own, &heading, "덧붙임");
    let task = at(&own, "할 일");
    let table = task.rsplit_once('/').unwrap().0.rsplit_once('/').unwrap().0.to_owned();
    own.run("object.delete", json!({ "object": table })).unwrap();
    let left = own.unfilled().unwrap();
    assert_eq!((left.template, left.count), ("short-report", 2), "{left:?}");
}

#[test]
fn 보기_표의_한_세로줄만_고치면_나머지_수는_보기로_남은_것이다() {
    let mut own = started("plan");
    fill(&mut own, None);
    let budget = own.unfilled().unwrap().samples[1].to_string();
    for (row, name) in [(3, "강사료"), (4, "교재비"), (5, "활동비")] {
        for (column, text) in [(1, name), (3, "24곳 × 80만 원")] {
            let at = format!("{budget}/r{row}c{column}/p1");
            if own
                .document()
                .every_paragraph()
                .any(|(path, _)| Address::of(own.document(), &path).to_string() == at)
            {
                rewrite(&mut own, &at, text);
            }
        }
    }
    assert!(
        own.unfilled()
            .unwrap()
            .samples
            .iter()
            .any(|own| own.to_string() == budget)
    );
    // 업무보고의 예산표에서 올해 예산만 채운 것
    let mut own = started("work-report");
    let cell = at(&own, "올해 예산(A)");
    let table = cell.split("/r1c2").next().unwrap().to_owned();
    for row in 2..=8 {
        rewrite(&mut own, &format!("{table}/r{row}c2/p1"), &format!("{}", 9000 + row));
        rewrite(&mut own, &format!("{table}/r{row}c1/p1"), &format!("사업 이름 {row}번"));
    }
    assert!(
        own.unfilled()
            .unwrap()
            .samples
            .iter()
            .any(|own| own.to_string() == table)
    );
}

#[test]
fn 사람의_표에_보기와_같은_수가_있어도_머리가_다르면_보기가_아니다() {
    let mut own = started("plan");
    fill(&mut own, None);
    let samples: Vec<String> = own
        .unfilled()
        .unwrap()
        .samples
        .iter()
        .map(ToString::to_string)
        .collect();
    for table in samples.iter().rev() {
        own.run("object.delete", json!({ "object": table })).unwrap();
    }
    assert_eq!(own.unfilled(), None);
    own.run("table.create", json!({ "at": "s1/p5", "rows": 3, "columns": 2, "text": [["구분", "참여자(명)"], ["오전", "70"], ["오후", "30"]] })).unwrap();
    assert_eq!(own.unfilled(), None);
}

#[test]
fn 일정표의_과제_이름만_바꾸면_막대가_보기로_남은_것이다() {
    let mut own = started("plan");
    let table = own.unfilled().unwrap().samples[0].to_string();
    for row in 2..=7 {
        rewrite(
            &mut own,
            &format!("{table}/r{row}c1/p1"),
            &format!("새로 할 일 {row}번"),
        );
    }
    let is_left = |own: &Session| {
        own.unfilled()
            .unwrap()
            .samples
            .iter()
            .any(|own| own.to_string() == table)
    };
    assert!(is_left(&own));
    // 막대를 옮기면 채운 것이다. 한 줄이 우연히 같아도 그렇다.
    for (row, column, fill) in [(2, 2, "none"), (3, 13, "#2E5C9A"), (4, 13, "#2E5C9A")] {
        own.run(
            "cell.format",
            json!({ "table": table, "cells": format!("r{row}c{column}"), "set": { "fill": fill } }),
        )
        .unwrap();
    }
    assert!(!is_left(&own));
}

#[test]
fn 업무보고의_이름_자리와_본문에_없는_순서도_남은_것이다() {
    let mut own = started("work-report");
    let known = |own: &Session| places(own);
    for text in ["유형 가", "목표 지표 다"] {
        assert!(known(&own).contains(&at(&own, text)), "{text}");
    }
    // 본문에서 절을 지우면 순서의 그 줄이 남은 곳이 된다.
    let (entry, title) = (at(&own, "3. 짧은 문서 머리\t7"), at(&own, "3. 짧은 문서 머리"));
    assert!(!known(&own).contains(&entry));
    rewrite(&mut own, &title, "3. 다른 절");
    assert!(known(&own).contains(&entry));
}

#[test]
fn 업무보고의_짧은_자리표시와_차트도_남은_것이다() {
    let mut own = started("work-report");
    let left = own.unfilled().unwrap();
    let at = |text: &str| {
        let all = own.document().every_paragraph();
        let mut all = all.filter(|(_, own)| own.plain_text().trim().trim_start_matches("❶ ") == text);
        Address::of(own.document(), &all.next().unwrap().0)
    };
    for text in ["과제 이름", "○○부 업무보고"] {
        assert!(left.places.contains(&at(text)), "{text}");
    }
    let charts = |own: &mut Session| {
        let objects = own.inspect(Part::Objects, &View::default(), Path::new("")).unwrap();
        let all: Vec<Value> = objects["objects"].as_array().unwrap().clone();
        let all = all.into_iter().filter(|own| own["kind"] == "embedded");
        all.map(|own| own["object"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let known: Vec<String> = left.samples.iter().map(ToString::to_string).collect();
    let charts = charts(&mut own);
    assert!(
        charts.len() == 3 && charts.iter().all(|own| known.contains(own)),
        "{charts:?} {known:?}"
    );
}

#[test]
fn 안내_문장의_일부만_고쳤으면_아직_채우지_않은_곳이다() {
    let count = places(&started("short-report")).len();
    let still = |command: &str, params: Value| {
        let mut session = started("short-report");
        session.run(command, params).unwrap();
        places(&session).len()
    };
    // 원문자 뒤의 괄호 말과 끝의 괄호 말
    let mut own = started("plan");
    let count_plan = places(&own).len();
    for (find, replace) in [("(첫째 과제)", "(돌봄 확대)"), ("(00% → 00%)", "(42% → 60%)")] {
        own.run("text.replace", json!({ "find": { "text": find }, "replace": replace }))
            .unwrap();
    }
    assert_eq!(places(&own).len(), count_plan);
    // 괄호 말만 바꾸기, 앞뒤에 이어 쓰기, 두 문장 가운데 하나만 바꾸기
    let find = |own: &str| json!({ "text": own });
    for (command, params) in [
        ("text.replace", json!({ "find": find("핵심어)"), "replace": "예산)" })),
        ("text.insert", json!({ "at": "s1/p5@0", "text": "예산이 줄었다. " })),
        (
            "text.rewrite",
            json!({ "at": "s1/p7", "text": "ㅇ (핵심어) 이용자가 231명으로 늘었다" }),
        ),
        (
            "text.replace",
            json!({ "find": find("가장 중요한 내용을 먼저 적는다."), "replace": "예산이 줄었다." }),
        ),
    ] {
        assert_eq!(still(command, params.clone()), count, "{params}");
    }
    assert_eq!(
        still(
            "text.rewrite",
            json!({ "at": "s1/p5", "text": "ㅇ (경과) 예산이 줄었다" })
        ),
        count - 1
    );
}

#[test]
fn 이름_자리를_비운_글은_모두_채울_곳이거나_보기_표에_있다() {
    for own in templates() {
        let session = opened(own.key);
        let left = session.unfilled().unwrap();
        let known: Vec<String> = left.places.iter().map(|own| own.to_string()).collect();
        let tables: Vec<String> = left.samples.iter().map(|own| format!("{own}/")).collect();
        for (path, paragraph) in session.document().every_paragraph() {
            let at = Address::of(session.document(), &path).to_string();
            let is_known = known.iter().any(|own| own.split('@').next() == Some(&at))
                || tables.iter().any(|own| at.starts_with(own));
            assert!(!paragraph.plain_text().contains('○') || is_known, "{} {at}", own.key);
        }
    }
}

#[test]
fn 첫_채울_자리로_가서_치면_그곳이_채워진다() {
    for own in templates() {
        for selecting in [true, false] {
            let mut session = Session::from_template(own.key, FileFormat::Hwpx, fonts()).unwrap();
            let before = session.unfilled().unwrap();
            assert!(session.go_to_first_unfilled(selecting));
            // 안내 문장은 골라야 친 글이 그것을 대신한다.
            let is_field = before.places[0].offset.is_some();
            assert_eq!(session.selection().is_some(), selecting && !is_field, "{}", own.key);
            session.type_text("새 글", Duration::ZERO).unwrap();
            if selecting || is_field {
                assert_eq!(session.unfilled().unwrap().count, before.count - 1, "{}", own.key);
            }
            assert!(session.undo() && session.unfilled().unwrap() == before && !session.is_modified());
        }
    }
    assert!(!Session::new(FileFormat::Hwpx, fonts()).go_to_first_unfilled(true));
}

#[test]
fn 템플릿에서_오지_않은_문서에는_채울_곳이_없다() {
    assert_eq!(workshop_with_fields().unfilled(), None);
    assert_eq!(sample().unfilled(), None);
    assert_eq!(Session::new(FileFormat::Hwpx, fonts()).unfilled(), None);
    // 보기로 적은 말은 사람도 쓴다.
    let mut session = Session::new(FileFormat::Hwpx, fonts());
    session
        .run("text.insert", json!({ "at": "s1/p1", "text": "2026년 돌봄 사업 추진 결과 보고\n바로 시행할 수 있음\n○○과\n20○○. ○○. ○○." }))
        .unwrap();
    assert_eq!(session.unfilled(), None);
    // 이름과 안내문이 흔한 누름틀 몇으로는 어디서 왔는지 모른다.
    let mut session = Session::new(FileFormat::Hwpx, fonts());
    for name in ["전화번호", "팩스번호"] {
        session
            .run(
                "field.click_here",
                json!({ "at": "s1/p1", "guide": name, "name": name }),
            )
            .unwrap();
    }
    assert_eq!(session.unfilled(), None);
    // 받은 양식의 빈 누름틀은 이름이 같아도 안내문이 다르면 세지 않는다.
    let mut session = Session::new(FileFormat::Hwpx, fonts());
    session
        .run(
            "field.click_here",
            json!({ "at": "s1/p1", "guide": "여기에 적으세요", "name": "제목" }),
        )
        .unwrap();
    assert_eq!(session.unfilled(), None);
}

#[test]
fn 사본에서_깔고_채운_것을_넣으면_되돌리기_한_번이고_그사이_쓴_글이_있으면_넣지_않는다() {
    let work = |session: &Session| {
        let mut errand = session.errand(None).unwrap();
        errand
            .run(ops(
                json!([{ "do": "document.start", "with": { "template": "work-report" } }]),
            ))
            .unwrap();
        let first: Address = errand.session().unfilled().unwrap().places[0].clone();
        errand
            .run(ops(
                json!([{ "do": "text.rewrite", "with": { "at": first, "text": "2027년 계획" } }]),
            ))
            .unwrap();
        errand
    };
    let mut session = Session::new(FileFormat::Hwpx, fonts());
    let blank = session.document().clone();
    let mut errand = work(&session);
    let fitted = errand.fit(session.twin()).unwrap();
    session.take(fitted, "두컴 AI의 편집").unwrap();
    assert!(look(&mut session) == look(errand.session()));
    let bytes = session.to_bytes().unwrap().0;
    assert!(look(&mut Session::from_bytes(&bytes, fonts()).unwrap()) == look(&mut session));
    let after = session.document().clone();
    assert!(session.undo() && *session.document() == blank);
    assert!(session.redo() && *session.document() == after);

    let mut session = Session::new(FileFormat::Hwpx, fonts());
    let mut errand = work(&session);
    session.type_text("가", Duration::ZERO).unwrap();
    let clash = errand.fit(session.twin()).err();
    assert!(matches!(clash, Some(Clash::Different { .. })), "{clash:?}");
    assert_eq!(texts(&session), ["가"]);
}
