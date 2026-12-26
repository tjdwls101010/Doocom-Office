//! 등록소의 모든 명령이 함께 지키는 것: 되돌리기와 다시 실행이 문서와 배치를 그대로 되살리고, 문서의 구조 규칙이 깨지지 않으며, 틀린 인자는 까닭을 말하고 아무것도 바꾸지 않는다.

#![allow(clippy::unwrap_used)]

mod common;

use common::{arguments::*, rules::broken, *};
use doocom_engine::{Address, CommandError, CommandInfo, Session, commands};
use doocom_fonts::Fonts;
use doocom_model::position::{ParagraphPath, Position};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

/// 줄마다의 (쪽, 문단, 시작, 자리)와, 개체의 자리들
type Layout = Vec<(usize, ParagraphPath, usize, i32, i32)>;

fn layout(session: &mut Session) -> Layout {
    let pages = session.pages().clone();
    let lines = pages.iter().enumerate().flat_map(|(number, page)| {
        let lines = page.lines().to_vec();
        lines
            .into_iter()
            .map(move |own| (number, own.path, own.line.start, own.line.top.0, own.line.width.0))
    });
    lines.collect()
}

fn command(id: &str) -> &'static CommandInfo {
    commands().iter().find(|own| own.id == id).unwrap()
}

/// 명령을 한 번 부르고 약속을 모두 본다. 받아들였으면 `true`다.
fn call(session: &mut Session, command: &CommandInfo, params: &Value, rules: bool, with_layout: bool) -> bool {
    let told = format!("{} {params}", command.id);
    let before = session.document().clone();
    let place = (session.selection(), session.caret().clone());
    let laid_out = with_layout.then(|| layout(session));
    match session.run(command.id, params.clone()) {
        Err(error) => {
            assert!(!matches!(error, CommandError::Internal(_)), "{told}: {error}");
            assert!(error.to_string().chars().count() > 10, "{told}: 까닭이 없다: {error}");
            assert!(*session.document() == before, "{told}: 거절하고도 문서를 바꿨다");
            false
        }
        Ok(outcome) => {
            let after = session.document().clone();
            for address in outcome.changed.iter().chain([&outcome.caret]) {
                assert!(address.resolve(&after).is_ok(), "{told}: 없는 주소 {address}");
            }
            if rules {
                assert_eq!(broken(&after), Default::default(), "{told}");
            }
            if after == before {
                return true;
            }
            let now = with_layout.then(|| layout(session));
            assert!(session.undo(), "{told}");
            assert!(*session.document() == before, "{told}: 되돌려도 처음과 다르다");
            assert_eq!(
                (session.selection(), session.caret().clone()),
                place,
                "{told}: 고른 곳이 돌아오지 않았다"
            );
            if with_layout {
                assert!(
                    Some(layout(session)) == laid_out,
                    "{told}: 되돌려도 배치가 처음과 다르다"
                );
            }
            assert!(session.redo(), "{told}");
            assert!(*session.document() == after, "{told}: 다시 실행한 것이 다르다");
            if with_layout {
                assert!(Some(layout(session)) == now, "{told}: 다시 실행한 배치가 다르다");
            }
            true
        }
    }
}

#[test]
fn 예시는_모두_그대로_부를_수_있고_되돌리면_처음으로_돌아온다() {
    for command in commands() {
        let example: Value = serde_json::from_str(command.example).unwrap();
        let schema = command.schema();
        for key in example.as_object().unwrap().keys() {
            assert!(
                schema["properties"][key].is_object(),
                "{}의 {key}가 스키마에 없다",
                command.id
            );
        }
        let mut session = workshop_with_fields();
        prepare(&mut session, command.id);
        let before = session.document().clone();
        assert_eq!(broken(&before), Default::default());
        if let Err(error) = session.run(command.id, example.clone()) {
            panic!("{}: {error}", command.id);
        }
        assert!(
            *session.document() != before,
            "{}: 예시가 아무것도 바꾸지 않는다",
            command.id
        );
        session.undo();
        assert!(call(&mut session, command, &example, true, true));
    }
}

/// 명령마다 받아들인 수와 거절한 수
type Tally = BTreeMap<&'static str, (usize, usize)>;

/// 무작위 명령을 잇달아 부른다.
fn wander(session: &mut Session, dice: &mut Dice, steps: usize, rules: bool, tally: &mut Tally) {
    let schemas: Vec<(&CommandInfo, Value)> = commands().iter().map(|own| (own, own.schema())).collect();
    for step in 0..steps {
        // 문서가 끝없이 커지면 뒤의 걸음이 느려지기만 한다.
        if session.document().every_paragraph().count() > 400 {
            while session.undo() {}
        }
        let (command, schema) = dice.pick(&schemas);
        let mut params = arguments(session, &Places::of(session), schema, dice);
        // 무작위 글에는 수가 드물다. 대개는 첫 칸에 수를 넣고 그 칸부터 더한다.
        if let (true, Some(table)) = (command.id == "table.sum" && dice.often(80), params["table"].as_str()) {
            let first = json!({ "at": format!("{table}/r1c1/p1"), "text": " 7" });
            let clear = json!({ "table": table, "cells": "r1c1" });
            let ready = session.run("cell.clear", clear).is_ok() && session.run("text.insert", first).is_ok();
            if ready {
                params["cells"] = json!(dice.pick(&["r1c1", "r1c1:r1c2", "r1c1:r2c1", "r1c1:r2c2"]));
            }
        }
        let accepted = call(session, command, &params, rules, step % 10 == 0);
        let own = tally.entry(command.id).or_default();
        *if accepted { &mut own.0 } else { &mut own.1 } += 1;
    }
}

#[test]
fn 무작위_명령을_이어_불러도_구조가_깨지지_않는다() {
    let tallies: Vec<Tally> = std::thread::scope(|scope| {
        let walks: Vec<_> = (1..=8_u64)
            .map(|seed| {
                scope.spawn(move || {
                    let (mut dice, mut tally) = (Dice(seed * 0x9E37_79B9), Tally::new());
                    wander(&mut workshop_with_fields(), &mut dice, 1000, true, &mut tally);
                    tally
                })
            })
            .collect();
        walks.into_iter().map(|own| own.join().unwrap()).collect()
    });
    let mut whole = Tally::new();
    for (id, (accepted, refused)) in tallies.into_iter().flatten() {
        let own = whole.entry(id).or_default();
        *own = (own.0 + accepted, own.1 + refused);
    }
    // 늘 거절만 당한 명령은 시험된 것이 아니다.
    // 템플릿은 빈 문서에만 깔리므로 여기서는 늘 거절되는 것이 맞다. 깔리는 것은 `templates.rs`가 본다.
    for command in commands().iter().filter(|own| own.id != "document.start") {
        let accepted = whole.get(command.id).map_or(0, |own| own.0);
        assert!(accepted >= 5, "{}은 {accepted}번만 받아들여졌다: {whole:?}", command.id);
    }
}

/// 개발용 문서에서도 돈다. 문서는 저장소에 없으므로 없으면 지나간다.
#[test]
fn 실제_문서에서_무작위_명령을_불러도_구조가_깨지지_않는다() {
    let root = Path::new("../../.tmp/MY/hancom/rhwp");
    let Ok(list) = std::fs::read_to_string("../../corpus/dev.toml") else {
        return;
    };
    let paths = list
        .lines()
        .filter_map(|line| Some(line.strip_prefix("path = \"")?.trim_end_matches('"')));
    let files: Vec<_> = paths
        .map(|path| root.join(path))
        .filter(|path| path.metadata().is_ok_and(|own| own.len() < 400_000))
        .collect();
    if files.is_empty() {
        eprintln!("개발용 문서가 없어 지나간다");
        return;
    }
    let chosen: Vec<_> = files.iter().step_by((files.len() / 48).max(1)).collect();
    std::thread::scope(|scope| {
        for (worker, own) in chosen.chunks(chosen.len().div_ceil(6)).enumerate() {
            scope.spawn(move || {
                for (at, path) in own.iter().enumerate() {
                    let fonts =
                        Fonts::from_file(std::fs::read("../../tests/fonts/test.ttf").unwrap().into(), 0).unwrap();
                    let Ok(mut session) = Session::open(path, None, fonts) else {
                        continue;
                    };
                    let before = broken(session.document());
                    reads_and_writes_the_same(&mut session, path);
                    let mut dice = Dice(((worker * 100 + at) as u64 + 1) * 0x51_7CC1);
                    wander(&mut session, &mut dice, 40, false, &mut Tally::new());
                    // 파일이 처음부터 어긴 것은 우리가 만든 것이 아니다.
                    let after = broken(session.document());
                    assert!(after.is_subset(&before), "{}: {after:?}", path.display());
                }
            });
        }
    });
}

/// 읽은 모양을 그 자리에 그대로 입히면 아무것도 바뀌지 않아야 한다. 바뀌면 읽거나 쓰면서 잃은 것이 있다.
fn reads_and_writes_the_same(session: &mut Session, file: &Path) {
    let document = session.document().clone();
    let mut seen = std::collections::HashSet::new();
    for (path, own) in document.every_paragraph() {
        let fresh = seen.insert((own.para_shape.0, own.shape_at(own.text_start()).0));
        // 한 글자뿐이면 문단 전체를 고른 것이라, 따로 모양이 있는 끝 표시까지 바뀐다.
        if own.len() < own.text_start() + 2 || !fresh || seen.len() > 60 {
            continue;
        }
        let from = Address::at(
            &document,
            &Position {
                path: path.clone(),
                offset: own.text_start(),
            },
        );
        let to = Address::at(
            &document,
            &Position {
                path,
                offset: own.text_start() + 1,
            },
        );
        let formats = session.formats(&from, &to).unwrap();
        for (id, set) in [("char.format", formats.char), ("para.format", formats.para)] {
            match session.run(id, json!({ "from": from, "to": to, "set": set })) {
                Ok(_) => {
                    let now = session.document();
                    let shape = |own: &doocom_model::document::Document| {
                        let paragraph = own.paragraph(&from.resolve(own).unwrap()).unwrap();
                        let char = own.styles.char_shape(paragraph.shape_at(from.offset.unwrap())).cloned();
                        (char, own.styles.para_shape(paragraph.para_shape).cloned())
                    };
                    let (before, after) = (shape(&document), shape(now));
                    assert!(
                        *now == document,
                        "{} {from} {id}: {before:?} → {after:?}",
                        file.display()
                    );
                }
                // 한글의 대화상자가 받지 않는 값이 든 파일도 있다. 그때는 거절하고 그대로 둔다.
                Err(error) => assert!(matches!(error, CommandError::BadParams(_)), "{error}"),
            }
            while session.undo() {}
        }
    }
}

#[test]
fn 아무_값이나_주어도_까닭을_말하고_문서를_바꾸지_않는다() {
    let junk = [
        json!(null),
        json!(-1),
        json!(0),
        json!(1e300),
        json!(99_999_999),
        json!(true),
        json!("s1/p1@99999999"),
        json!("s1/p2@1"),
        json!("s1/p4/t1"),
        json!("s1/p4/t9"),
        json!("r1c1"),
        json!("r99c99:r1c1"),
        json!("s9/p9"),
        json!(""),
        json!("none"),
        json!("-5pt"),
        json!("99999999pt"),
        json!([1]),
        json!([]),
        json!({}),
        json!({ "a": 1 }),
        json!("\u{0}\u{fffc}"),
    ];
    let mut session = workshop_with_fields();
    let mut dice = Dice(77);
    for command in commands() {
        let schema = command.schema();
        let example: Value = serde_json::from_str(command.example).unwrap();
        let names: Vec<String> = schema["properties"].as_object().unwrap().keys().cloned().collect();
        let mut try_with = |params: Value| {
            let start = session.document().clone();
            call(&mut session, command, &params, true, false);
            while session.undo() {}
            assert!(*session.document() == start, "{} {params}", command.id);
        };
        // 하나만 틀린 것
        for name in &names {
            for value in &junk {
                let mut params = example.clone();
                params[name] = value.clone();
                try_with(params);
            }
            // 안쪽 값이 틀린 것
            if let Some(inside) = example[name].as_object() {
                for (key, value) in inside.keys().flat_map(|key| junk.iter().map(move |value| (key, value))) {
                    let mut params = example.clone();
                    params[name][key] = value.clone();
                    try_with(params);
                }
            }
            let mut params = example.clone();
            params.as_object_mut().unwrap().remove(name);
            try_with(params);
        }
        // 모두 아무 값인 것
        for _ in 0..20 {
            let params: serde_json::Map<_, _> = names
                .iter()
                .map(|name| (name.clone(), dice.pick(&junk).clone()))
                .collect();
            try_with(params.into());
        }
        try_with(json!(null));
        try_with(json!([]));
    }
}

#[test]
fn 오류는_있는_값과_될_수_있는_값을_말한다() {
    let cases = [
        (
            "char.format",
            json!({ "from": "s1/p2", "to": "s1/p2", "set": { "bald": true } }),
            "bold",
        ),
        (
            "char.format",
            json!({ "from": "s1/p2", "to": "s1/p2", "set": { "size": 10 } }),
            "size",
        ),
        (
            "char.format",
            json!({ "from": "s1/p2", "to": "s1/p2", "set": { "size": "10" } }),
            "10pt",
        ),
        (
            "char.format",
            json!({ "from": "s1/p2", "to": "s1/p2", "set": { "ratio": 300 } }),
            "50에서 200",
        ),
        (
            "char.format",
            json!({ "from": "s1/p2", "to": "s1/p2", "set": { "outline": "bold" } }),
            "none",
        ),
        (
            "para.format",
            json!({ "from": "s1/p2", "to": "s1/p2", "set": { "alignment": "middle" } }),
            "justify",
        ),
        (
            "para.format",
            json!({ "from": "s1/p2", "to": "s1/p2", "set": { "margin_left": "-1pt" } }),
            "음수",
        ),
        (
            "style.apply",
            json!({ "from": "s1/p2", "to": "s1/p2", "style": "제목1" }),
            "`바탕글`, `제목`",
        ),
        ("table.insert_rows", json!({ "table": "s1/p4/t2", "row": 1 }), "표 1개"),
        ("table.insert_rows", json!({ "table": "s1/p4/t1", "row": 9 }), "3행"),
        (
            "table.insert_rows",
            json!({ "table": "s1/p5/o1", "row": 1 }),
            "표가 아니",
        ),
        (
            "cell.merge",
            json!({ "table": "s1/p4/t1", "cells": "r1c1:r1c9" }),
            "3행 3열",
        ),
        (
            "cell.split",
            json!({ "table": "s1/p4/t1", "cells": "r2c1", "rows": 1, "columns": 50 }),
            "10개까지",
        ),
        (
            "cell.border",
            json!({ "table": "s1/p4/t1", "edges": ["all"], "line": { "width": "9mm" } }),
            "0.12mm",
        ),
    ];
    let mut session = workshop_with_fields();
    for (id, params, expected) in cases {
        let error = session.run(command(id).id, params.clone()).unwrap_err().to_string();
        assert!(error.contains(expected), "{id} {params}: `{expected}`가 없다: {error}");
    }
}
