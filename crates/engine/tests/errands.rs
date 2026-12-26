//! 다른 스레드에서 사본에 한 일을, 그사이 사람이 고친 문서에 넣는다.

#![allow(clippy::unwrap_used)]

mod common;

use common::{arguments::*, *};
use doocom_engine::{
    Address, Clash, Errand, ErrandError, Motion, NotNow, Operation, Outdated, Part, PasteStyle, Session, View,
};
use doocom_model::position::Position;
use serde_json::{Value, json};
use std::{path::Path, time::Duration};

fn ops(own: Value) -> Vec<Operation> {
    serde_json::from_value(own).unwrap()
}

/// 문단 여섯. 둘째 문단과 다섯째 문단 사이에서 일한다.
fn six() -> Session {
    let own = ["하나", "둘", "셋", "넷", "다섯", "여섯"].map(|own| format!("<hp:t>{own}</hp:t>"));
    let own: Vec<(&str, &[(usize, i32)])> = own.iter().map(|own| (&own[..], &[][..])).collect();
    Session::from_bytes(&hwpx(&own), fonts()).unwrap()
}

fn place(session: &Session, own: &str) -> Position {
    let address = address(own);
    Position {
        path: address.resolve(session.document()).unwrap(),
        offset: address.offset.unwrap_or(0),
    }
}

/// `at`에 커서를 두고 사람처럼 친다.
fn type_at(session: &mut Session, at: &str, text: &str) {
    let at = place(session, at);
    session.move_to(at, false);
    session.type_text(text, Duration::ZERO).unwrap();
}

/// 커서가 든 문단의 글을 커서에서 둘로 가른 것
fn around_caret(session: &Session) -> (String, String) {
    let caret = session.caret();
    let units = session.document().paragraph(&caret.path).unwrap().units().to_vec();
    let text = |own: &[u16]| String::from_utf16_lossy(own);
    (text(&units[..caret.offset]), text(&units[caret.offset..]))
}

fn put(errand: &mut Errand, session: &mut Session) {
    let fitted = errand.fit(session.twin()).unwrap();
    session.take(fitted, "두컴 AI의 편집").unwrap();
}

#[test]
fn 다른_스레드로_건너갈_수_있다() {
    fn is_send<T: Send>() {}
    is_send::<Errand>();
    is_send::<doocom_engine::Fitted>();
}

#[test]
fn 사람이_앞에_끼우고_뒤에서_쳐도_사람의_글과_커서는_그대로다() {
    let mut session = six();
    let mut errand = session.errand(None).unwrap();
    errand
        .run(ops(
            json!([{ "do": "text.insert", "with": { "at": "s1/p3", "text": "째" } }]),
        ))
        .unwrap();
    // 사람: 맨 앞에 문단을 끼우고, 뒤의 문단에서 치다가 멈춘다.
    type_at(&mut session, "s1/p1@0", "머리\n");
    type_at(&mut session, "s1/p6@1", "아");
    assert_eq!(texts(&session), ["머리", "하나", "둘", "셋", "넷", "다아섯", "여섯"]);
    let before = session.document().clone();
    put(&mut errand, &mut session);
    assert_eq!(texts(&session), ["머리", "하나", "둘", "셋째", "넷", "다아섯", "여섯"]);
    assert_eq!(around_caret(&session), ("다아".into(), "섯".into()));
    // 이어서 친 글이 치던 곳에 들어간다.
    session.type_text("하", Duration::from_millis(100)).unwrap();
    assert_eq!(texts(&session)[5], "다아하섯");
    session.undo();
    assert_eq!(session.undo_name(), Some("두컴 AI의 편집"));
    session.undo();
    assert_eq!(*session.document(), before);
    assert_eq!(around_caret(&session), ("다아".into(), "섯".into()));
    session.redo();
    assert_eq!(texts(&session)[3], "셋째");
}

#[test]
fn 둘째_묶음이_첫_묶음의_새_문단을_고쳐도_제자리다() {
    let mut session = six();
    let mut errand = session.errand(None).unwrap();
    errand
        .run(ops(
            json!([{ "do": "text.insert", "with": { "at": "s1/p2", "text": "\n새 하나\n새 둘" } }]),
        ))
        .unwrap();
    // 새 문단은 사본의 p3과 p4다.
    errand
        .run(ops(json!([
            { "do": "text.insert", "with": { "at": "s1/p4", "text": "!" } },
            { "do": "text.insert", "with": { "at": "s1/p5@0", "text": "그리고 " } },
        ])))
        .unwrap();
    type_at(&mut session, "s1/p1@0", "가\n나\n다\n");
    type_at(&mut session, "s1/p9@2", "!");
    put(&mut errand, &mut session);
    let expected = [
        "가",
        "나",
        "다",
        "하나",
        "둘",
        "새 하나",
        "새 둘!",
        "그리고 셋",
        "넷",
        "다섯",
        "여섯!",
    ];
    assert_eq!(texts(&session), expected);
    assert_eq!(around_caret(&session), ("여섯!".into(), String::new()));
}

/// 3행 2열의 표가 둘째 문단 뒤에 있고, 칸마다 자리의 글이 든 문서
fn with_table() -> (Session, String) {
    let mut session = six();
    session
        .run(
            "table.create",
            json!({ "at": "s1/p2", "rows": 3, "columns": 2, "as_character": true }),
        )
        .unwrap();
    let table = (1..=7)
        .map(|own| format!("s1/p{own}/t1"))
        .find(|own| address(&format!("{own}/r1c1/p1")).resolve(session.document()).is_ok())
        .unwrap();
    for row in 1..=3 {
        for column in 1..=2 {
            let at = format!("{table}/r{row}c{column}/p1");
            session
                .run("text.insert", json!({ "at": at, "text": format!("{row}{column}") }))
                .unwrap();
        }
    }
    session.start_here();
    (session, table)
}

fn cell(session: &Session, table: &str, own: &str) -> String {
    let path = address(&format!("{table}/{own}/p1"))
        .resolve(session.document())
        .unwrap();
    session.document().paragraph(&path).unwrap().plain_text()
}

#[test]
fn 같은_표의_옆_칸을_사람이_고쳐도_둘_다_남는다() {
    let (mut session, table) = with_table();
    let mut errand = session.errand(None).unwrap();
    let fill = |own: &str, text: &str| json!({ "do": "text.insert", "with": { "at": format!("{table}/{own}/p1"), "text": text } });
    errand.run(ops(json!([fill("r1c1", "A")]))).unwrap();
    errand
        .run(ops(json!([fill("r3c2", "B"), { "do": "cell.format", "with": { "table": table, "cells": "r3c2", "set": { "fill": "#ffff00" } } }])))
        .unwrap();
    type_at(&mut session, &format!("{table}/r2c1/p1@2"), "사람");
    put(&mut errand, &mut session);
    let shown: Vec<String> = ["r1c1", "r1c2", "r2c1", "r2c2", "r3c1", "r3c2"]
        .iter()
        .map(|own| cell(&session, &table, own))
        .collect();
    assert_eq!(shown, ["11A", "12", "21사람", "22", "31", "32B"]);
    assert_eq!(around_caret(&session), ("21사람".into(), String::new()));
}

#[test]
fn 사람이_고친_곳을_건드리게_되면_아무것도_넣지_않고_어디인지_말한다() {
    let refuse = |errand: Value, human: &dyn Fn(&mut Session)| {
        let mut session = six();
        let mut own = session.errand(None).unwrap();
        own.run(ops(errand)).unwrap();
        human(&mut session);
        let clash = own.fit(session.twin()).err().unwrap();
        (clash, texts(&session))
    };
    // 고치려던 문단을 사람이 고쳤다.
    let one = json!([{ "do": "text.insert", "with": { "at": "s1/p3", "text": "째" } }]);
    let (clash, _) = refuse(one.clone(), &|own| type_at(own, "s1/p3@0", "세"));
    assert_eq!(clash, Clash::Touched { at: address("s1/p3") });
    // 앞에 문단이 끼어 있으면 지금 문서의 주소로 말한다.
    let (clash, _) = refuse(one.clone(), &|own| {
        type_at(own, "s1/p3@0", "세");
        type_at(own, "s1/p1@0", "머리\n");
    });
    assert_eq!(clash, Clash::Touched { at: address("s1/p4") });
    // 그 문단을 지웠다.
    let (clash, _) = refuse(one, &|own| {
        own.run("text.delete", json!({ "from": "s1/p2@1", "to": "s1/p4@0" }))
            .unwrap();
    });
    assert_eq!(clash, Clash::Gone { at: "s1/p3".into() });
    // 주소가 없는 명령이 사람이 새로 친 글까지 바꾸려 한다.
    let every = json!([{ "do": "text.replace", "with": { "find": { "text": "셋" }, "replace": "3" } }]);
    let (clash, texts) = refuse(every, &|own| type_at(own, "s1/p5@2", " 셋"));
    assert_eq!(clash, Clash::Touched { at: address("s1/p5") });
    assert_eq!(texts, ["하나", "둘", "셋", "넷", "다섯 셋", "여섯"]);
    // 글자 자리로 부른 곳의 앞에 사람이 글을 넣었다. 그대로 실행하면 다른 글자가 굵어진다.
    let part =
        json!([{ "do": "char.format", "with": { "from": "s1/p5@0", "to": "s1/p5@1", "set": { "bold": true } } }]);
    let (clash, _) = refuse(part, &|own| type_at(own, "s1/p5@0", "스물"));
    assert_eq!(clash, Clash::Touched { at: address("s1/p5") });
    // 사람도 그 문단의 모양을 고쳤다.
    let range = json!([{ "do": "char.format", "with": { "from": "s1/p2", "to": "s1/p5", "set": { "bold": true } } }]);
    let (clash, _) = refuse(range, &|own| {
        own.run(
            "char.format",
            json!({ "from": "s1/p3", "to": "s1/p3", "set": { "size": "20pt" } }),
        )
        .unwrap();
    });
    assert_eq!(clash, Clash::Touched { at: address("s1/p3") });
}

#[test]
fn 사람이_표에_줄을_더했으면_칸의_번호로_고치지_않는다() {
    let (mut session, table) = with_table();
    let mut errand = session.errand(None).unwrap();
    errand
        .run(ops(
            json!([{ "do": "cell.format", "with": { "table": table, "cells": "r2c1", "set": { "fill": "#ffff00" } } }]),
        ))
        .unwrap();
    session
        .run(
            "table.insert_rows",
            json!({ "table": table, "row": 1, "side": "below", "count": 1 }),
        )
        .unwrap();
    assert_eq!(errand.fit(session.twin()).err(), Some(Clash::Gone { at: table }));
}

#[test]
fn 모양만_바꾸는_일은_사람이_친_글에도_입혀지고_글은_그대로다() {
    let mut session = six();
    let mut errand = session.errand(None).unwrap();
    // 첫 묶음이 모두를 굵게 하고, 둘째 묶음이 그 가운데 한 문단의 글을 고친다.
    errand
        .run(ops(
            json!([{ "do": "char.format", "with": { "from": "s1/p1", "to": "s1/p6", "set": { "bold": true } } }]),
        ))
        .unwrap();
    errand
        .run(ops(
            json!([{ "do": "text.insert", "with": { "at": "s1/p5", "text": "째" } }]),
        ))
        .unwrap();
    type_at(&mut session, "s1/p2@1", "\n낀 글\n");
    type_at(&mut session, "s1/p8@1", "덟, ");
    put(&mut errand, &mut session);
    assert_eq!(
        texts(&session),
        ["하나", "둘", "낀 글", "", "셋", "넷", "다섯째", "여덟, 섯"]
    );
    assert_eq!(around_caret(&session), ("여덟, ".into(), "섯".into()));
    let document = session.document();
    let is_bold = |own: &doocom_model::paragraph::Paragraph| {
        document.styles.char_shape(own.shape_at(own.len() - 1)).unwrap().bold
    };
    assert!(document.paragraphs().all(|(_, own)| own.is_empty() || is_bold(own)));
}

#[test]
fn 스타일을_고치는_일은_사람이_치는_것과_부딪히지_않는다() {
    let mut session = workshop();
    let mut errand = session.errand(None).unwrap();
    errand
        .run(ops(
            json!([{ "do": "style.edit", "with": { "style": "바탕글", "char": { "size": "20pt" } } }]),
        ))
        .unwrap();
    type_at(&mut session, "s1/p2@1", "!");
    put(&mut errand, &mut session);
    assert_eq!(texts(&session)[1], "바!사 아자차");
    let styles = &session.document().styles;
    let own = styles.named.iter().find(|own| own.name == "바탕글").unwrap();
    assert_eq!(
        styles.char_shape(own.char_shape).unwrap().size,
        doocom_geom::unit::HwpUnit(2000)
    );
}

#[test]
fn 고친_것이_없으면_사본을_그대로_넣고_고른_것과_이어_칠_모양이_남는다() {
    let mut session = six();
    let (from, to) = (place(&session, "s1/p5@0"), place(&session, "s1/p5@1"));
    let mut errand = session.errand(None).unwrap();
    errand
        .run(ops(json!([
            { "do": "text.insert", "with": { "at": "s1/p1@0", "text": "머리\n" } },
            { "do": "char.format", "with": { "from": "s1/p2", "to": "s1/p2", "set": { "size": "33pt" } } },
        ])))
        .unwrap();
    session.select(from, to);
    put(&mut errand, &mut session);
    let selection = session.selection().unwrap();
    assert_eq!(Address::at(session.document(), &selection.start), address("s1/p6@0"));
    assert_eq!(Address::at(session.document(), &selection.end), address("s1/p6@1"));
    // 이어 칠 글의 모양
    let mut session = six();
    let mut errand = session.errand(None).unwrap();
    errand
        .run(ops(
            json!([{ "do": "char.format", "with": { "from": "s1/p1", "to": "s1/p1", "set": { "size": "33pt" } } }]),
        ))
        .unwrap();
    let at = place(&session, "s1/p4@1");
    session.move_to(at, false);
    session
        .set_typing_format(json!({ "size": "44pt", "bold": true }))
        .unwrap();
    put(&mut errand, &mut session);
    session.type_text("큰 글", Duration::ZERO).unwrap();
    session.move_caret(Motion::Left, false);
    let own = json!(session.properties("char.format").unwrap())["params"]["set"].clone();
    assert_eq!((&own["size"], &own["bold"]), (&json!("44pt"), &json!(true)));
}

#[test]
fn 만든_뒤에_또_고쳤거나_조합_중이면_넣지_않는다() {
    let mut session = six();
    let mut errand = session.errand(None).unwrap();
    errand
        .run(ops(
            json!([{ "do": "text.insert", "with": { "at": "s1/p3", "text": "째" } }]),
        ))
        .unwrap();
    let fitted = errand.fit(session.twin()).unwrap();
    type_at(&mut session, "s1/p6@2", "!");
    let before = session.document().clone();
    assert_eq!(session.take(fitted, "두컴 AI의 편집"), Err(NotNow::Stale));
    let fitted = errand.fit(session.twin()).unwrap();
    session.set_composing("하", Duration::from_secs(9)).unwrap();
    assert_eq!(session.take(fitted, "두컴 AI의 편집"), Err(NotNow::Busy));
    assert_eq!(*session.document(), before);
    session.commit_composing();
    put(&mut errand, &mut session);
    assert_eq!((&texts(&session)[2][..], &texts(&session)[5][..]), ("셋째", "여섯!하"));
}

#[test]
fn 고른_곳_밖은_고치지_않는다() {
    let session = six();
    let scope = ["s1/p3", "s1/p4"].map(address);
    let insert = |at: &str, text: &str| ops(json!([{ "do": "text.insert", "with": { "at": at, "text": text } }]));
    let mut errand = session.errand(Some(&scope)).unwrap();
    let refused = errand.run(insert("s1/p5", "!"));
    assert!(
        matches!(&refused, Err(ErrandError::Outside { at }) if *at == address("s1/p5")),
        "{refused:?}"
    );
    assert!(errand.run(insert("s1/p2@0", "앞\n")).is_err());
    assert!(!errand.has_changes());
    // 안에서는 문단을 나누고 더하고 지울 수 있다.
    errand.run(insert("s1/p4", "!\n새 문단")).unwrap();
    errand
        .run(ops(
            json!([{ "do": "text.delete", "with": { "from": "s1/p3@0", "to": "s1/p4@0" } }]),
        ))
        .unwrap();
    assert_eq!(
        texts(errand.session()),
        ["하나", "둘", "넷!", "새 문단", "다섯", "여섯"]
    );
    // 문단의 경계를 지워 밖의 글과 잇는 것은 밖을 고치는 일이다.
    assert!(
        errand
            .run(ops(
                json!([{ "do": "text.delete", "with": { "from": "s1/p4@1", "to": "s1/p5@0" } }])
            ))
            .is_err()
    );
    assert_eq!(texts(errand.session())[4], "다섯");
}

#[test]
fn 고른_칸_밖은_고치지_않는다() {
    let (session, table) = with_table();
    let scope = [
        address(&format!("{table}/r2c1/p1")),
        address(&format!("{table}/r2c2/p1")),
    ];
    let mut errand = session.errand(Some(&scope)).unwrap();
    let fill = |own: &str, text: &str| {
        ops(json!([{ "do": "text.insert", "with": { "at": format!("{table}/{own}/p1"), "text": text } }]))
    };
    errand.run(fill("r2c1", "\n둘째 줄")).unwrap();
    errand.run(fill("r2c2", "!")).unwrap();
    assert!(errand.run(fill("r3c1", "!")).is_err());
    assert!(errand.run(fill("r1c2", "\n!")).is_err());
    // 표의 줄을 더하면 고른 칸 밖이 바뀐다.
    assert!(errand.run(ops(json!([{ "do": "table.insert_rows", "with": { "table": table, "row": 2, "side": "below", "count": 1 } }]))).is_err());
    assert_eq!(
        (
            &cell(errand.session(), &table, "r2c2")[..],
            &cell(errand.session(), &table, "r3c1")[..]
        ),
        ("22!", "31")
    );
}

/// 사본에서 `errand`를 하는 동안 사람이 `human`을 했다. 넣은 문서나 넣지 못한 까닭을 준다.
fn meanwhile(mut session: Session, errand: &[Value], human: impl Fn(&mut Session)) -> Result<Session, Clash> {
    let mut own = session.errand(None).unwrap();
    for batch in errand {
        own.run(ops(batch.clone())).unwrap();
    }
    human(&mut session);
    let fitted = own.fit(session.twin())?;
    session.take(fitted, "두컴 AI의 편집").unwrap();
    Ok(session)
}

/// 채우지 않은 "값" 누름틀이 셋째와 넷째 문단의 끝에 있는 여섯 문단
fn with_fields() -> Session {
    let mut session = six();
    for at in ["s1/p3", "s1/p4"] {
        session
            .run("field.click_here", json!({ "at": at, "name": "값", "guide": "여기" }))
            .unwrap();
    }
    session.start_here();
    session
}

#[test]
fn 안쪽에_적은_주소도_옮겨서_그_누름틀을_채운다() {
    let session = with_fields();
    let fields = session.fields(None, usize::MAX, None).unwrap().fields;
    let at = json!(fields[1].at);
    let fill = json!([{ "do": "field.fill", "with": { "field": { "at": at }, "text": "AI" } }]);
    let session = meanwhile(session, &[fill], |own| type_at(own, "s1/p1@0", "머리\n")).unwrap();
    assert_eq!(texts(&session)[3..5], ["셋여기", "넷AI"]);
}

#[test]
fn 이름과_번호로_부른_것이_다른_것이_되면_넣지_않는다() {
    let fill = json!([{ "do": "field.fill", "with": { "field": { "name": "값", "number": 2 }, "text": "AI" } }]);
    let clash = meanwhile(with_fields(), &[fill], |own| {
        own.run(
            "field.click_here",
            json!({ "at": "s1/p1", "name": "값", "guide": "여기" }),
        )
        .unwrap();
    });
    assert!(matches!(clash.err(), Some(Clash::Different { .. })));
}

#[test]
fn 사람이_지운_표에_할_일을_옆_표에_하지_않는다() {
    let mut session = six();
    for at in ["s1/p3", "s1/p2"] {
        session
            .run(
                "table.create",
                json!({ "at": at, "rows": 1, "columns": 2, "as_character": true, "text": [[at, "둘째"]] }),
            )
            .unwrap();
    }
    session.start_here();
    let tables: Vec<Address> = session
        .document()
        .every_paragraph()
        .filter(|(path, _)| !path.is_body())
        .map(|(path, _)| Address::of(session.document(), &path))
        .collect();
    let (first, second) = (tables[0].to_string(), tables[3].to_string());
    let write = json!([{ "do": "text.insert", "with": { "at": second, "text": "AI" } }]);
    let clash = meanwhile(session, &[write], |own| {
        type_at(own, &format!("{first}@0"), "사람");
        let table = second.rsplit_once("/r1").unwrap().0;
        own.run("object.delete", json!({ "object": table })).unwrap();
    });
    assert!(matches!(clash.err(), Some(Clash::Gone { .. })));
}

#[test]
fn 앞을_지우고_뒤에_더해도_커서는_그_글에_있다() {
    let mut session = six();
    let mut errand = session.errand(None).unwrap();
    errand
        .run(ops(json!([
            { "do": "text.delete", "with": { "from": "s1/p2@1", "to": "s1/p3@1" } },
            { "do": "text.insert", "with": { "at": "s1/p4", "text": "\n덧붙임" } },
        ])))
        .unwrap();
    let at = place(&session, "s1/p4@1");
    session.move_to(at, false);
    put(&mut errand, &mut session);
    assert_eq!(texts(&session), ["하나", "둘", "넷", "덧붙임", "다섯", "여섯"]);
    assert_eq!(around_caret(&session), ("넷".into(), String::new()));
}

/// 문단이 아주 많고 모두 바뀌어도 커서는 그 글에 있다.
#[test]
fn 문단이_모두_바뀌어도_커서는_그_글에_있다() {
    let own: Vec<String> = (0..260).map(|own| format!("<hp:t>글 {own}</hp:t>")).collect();
    let own: Vec<(&str, &[(usize, i32)])> = own.iter().map(|own| (&own[..], &[][..])).collect();
    let mut session = Session::from_bytes(&hwpx(&own), fonts()).unwrap();
    let mut errand = session.errand(None).unwrap();
    errand
        .run(ops(json!([
            { "do": "text.insert", "with": { "at": "s1/p1@0", "text": "머리\n" } },
            { "do": "char.format", "with": { "from": "s1/p1", "to": "s1/p260", "set": { "bold": true } } },
        ])))
        .unwrap();
    let at = place(&session, "s1/p200@2");
    session.move_to(at, false);
    put(&mut errand, &mut session);
    assert_eq!(around_caret(&session), ("글 ".into(), "199".into()));
}

#[test]
fn 커서가_있던_표가_없어지면_그_표가_있던_곳에_선다() {
    let (mut session, table) = with_table();
    let mut errand = session.errand(None).unwrap();
    errand
        .run(ops(json!([{ "do": "object.delete", "with": { "object": table } }])))
        .unwrap();
    let at = place(&session, &format!("{table}/r3c2/p1@1"));
    session.move_to(at, false);
    put(&mut errand, &mut session);
    let caret = Address::of(session.document(), &session.caret().path).to_string();
    assert_eq!(caret, table.rsplit_once('/').unwrap().0);
}

/// 첫 묶음이 만든 표의 칸을 둘째 묶음이 고친다.
#[test]
fn 새로_만든_표의_안도_이어진다() {
    let make = json!([{ "do": "table.create", "with": { "at": "s1/p3@0", "rows": 2, "columns": 2 } }]);
    let fill = json!([{ "do": "text.insert", "with": { "at": "s1/p3/t1/r2c1/p1", "text": "칸" } }]);
    let session = meanwhile(six(), &[make, fill], |own| type_at(own, "s1/p1@0", "머리\n")).unwrap();
    assert_eq!(cell(&session, "s1/p4/t1", "r2c1"), "칸");
    // 각주도 같다.
    let make = json!([{ "do": "note.insert", "with": { "at": "s1/p3", "kind": "footnote", "text": "각주" } }]);
    let fill = json!([{ "do": "text.insert", "with": { "at": "s1/p3/n1/p1", "text": "!" } }]);
    let session = meanwhile(six(), &[make, fill], |own| type_at(own, "s1/p6", "!")).unwrap();
    let note = address("s1/p3/n1/p1").resolve(session.document()).unwrap();
    assert!(
        session
            .document()
            .paragraph(&note)
            .unwrap()
            .plain_text()
            .ends_with("각주!")
    );
}

#[test]
fn 사람이_옮긴_문단은_옮긴_곳에서_고친다() {
    let bold = json!([{ "do": "text.insert", "with": { "at": "s1/p5", "text": "째" } }]);
    let session = meanwhile(six(), &[bold], |own| {
        // 둘째 문단을 오려 맨 끝에 붙인다.
        own.select(place(own, "s1/p2@0"), place(own, "s1/p3@0"));
        let clip = own.cut().unwrap().unwrap();
        type_at(own, "s1/p5@2", "\n");
        own.paste(&clip, PasteStyle::default()).unwrap();
    });
    assert_eq!(
        texts(&session.unwrap()),
        ["하나", "셋", "넷", "다섯째", "여섯", "둘", ""]
    );
}

#[test]
fn 사람이_푼_진하게를_다시_입히지_않는다() {
    let mut session = six();
    let set = |at: (&str, &str), bold: bool| json!({ "from": at.0, "to": at.1, "set": { "bold": bold } });
    session.run("char.format", set(("s1/p5@1", "s1/p5@2"), true)).unwrap();
    session.start_here();
    let every = json!([{ "do": "char.format", "with": set(("s1/p4", "s1/p6"), true) }]);
    let clash = meanwhile(session, &[every], |own| {
        own.run("char.format", set(("s1/p5@1", "s1/p5@2"), false)).unwrap();
    });
    assert_eq!(clash.err(), Some(Clash::Touched { at: address("s1/p5") }));
}

#[test]
fn 둘_다_용지를_고쳤으면_사람의_것을_덮지_않는다() {
    let session = six();
    let with = json!({ "at": "s1/p1", "set": { "left": "5pt" } });
    let clash = meanwhile(session, &[json!([{ "do": "page.setup", "with": with }])], |own| {
        own.run("page.setup", json!({ "at": "s1/p1", "set": { "left": "77pt" } }))
            .unwrap();
    });
    assert!(matches!(clash.err(), Some(Clash::Different { reason }) if reason.contains("편집 용지")));
}

#[test]
fn 고른_곳만_고치는_부탁은_문서_전체의_것을_바꾸지_않는다() {
    let mut session = six();
    let scope = [address("s1/p3")];
    let mut errand = session.errand(Some(&scope)).unwrap();
    for (id, with) in [
        ("page.setup", json!({ "at": "s1/p3", "set": { "left": "5pt" } })),
        ("document.information", json!({ "title": "제목" })),
        ("style.edit", json!({ "style": "바탕글", "char": { "size": "20pt" } })),
    ] {
        let refused = errand.run(ops(json!([{ "do": id, "with": with }])));
        assert!(refused.is_err(), "{id}");
        assert!(!errand.has_changes(), "{id}");
    }
    // 고른 곳의 밖을 바꾸지 않는 새 모양은 괜찮다.
    let bold = json!([{ "do": "text.replace", "with": { "find": { "text": "셋" }, "set": { "bold": true } } }]);
    errand.run(ops(bold)).unwrap();
    // 그사이 사람이 밖에 같은 말을 쳤으면 거기까지 굵어진다.
    type_at(&mut session, "s1/p5@2", " 셋");
    assert!(matches!(
        errand.fit(session.twin()).err(),
        Some(Clash::Different { .. })
    ));
}

#[test]
fn 고른_칸의_모양은_바꾸고_표_뒤에_문단을_더하지는_않는다() {
    let (session, table) = with_table();
    let last = address(&format!("{table}/r3c2/p1"));
    let mut errand = session.errand(Some(&[last])).unwrap();
    let fill = |cells: &str| {
        ops(json!([{ "do": "cell.format", "with": { "table": table, "cells": cells, "set": { "fill": "#ffff00" } } }]))
    };
    errand.run(fill("r3c2")).unwrap();
    assert!(errand.run(fill("r3c1")).is_err());
    let host = table.rsplit_once('/').unwrap().0;
    let refused = errand.run(ops(
        json!([{ "do": "text.insert", "with": { "at": host, "text": "\n밖의 글" } }]),
    ));
    assert!(matches!(refused, Err(ErrandError::Outside { .. })), "{refused:?}");
    // 표의 칸을 모두 골랐으면 줄도 더한다.
    let (session, table) = with_table();
    let every: Vec<Address> = (1..=3)
        .flat_map(|row| (1..=2).map(move |column| (row, column)))
        .map(|(row, column)| address(&format!("{table}/r{row}c{column}/p1")))
        .collect();
    let mut errand = session.errand(Some(&every)).unwrap();
    errand
        .run(ops(
            json!([{ "do": "table.insert_rows", "with": { "table": table, "row": 3, "side": "below", "count": 1 } }]),
        ))
        .unwrap();
}

#[test]
fn 문단_처음의_커서와_고른_글은_앞에_끼운_문단으로_가지_않는다() {
    let insert = json!([{ "do": "text.insert", "with": { "at": "s1/p3@0", "text": "머리\n" } }]);
    let mut session = meanwhile(six(), std::slice::from_ref(&insert), |own| {
        let at = place(own, "s1/p3@0");
        own.move_to(at, false);
    })
    .unwrap();
    session.type_text("X", Duration::ZERO).unwrap();
    assert_eq!(texts(&session), ["하나", "둘", "머리", "X셋", "넷", "다섯", "여섯"]);
    let mut session = meanwhile(six(), &[insert], |own| {
        own.select(place(own, "s1/p3@0"), place(own, "s1/p3@1"));
    })
    .unwrap();
    session.type_text("X", Duration::ZERO).unwrap();
    assert_eq!(texts(&session), ["하나", "둘", "머리", "X", "넷", "다섯", "여섯"]);
}

#[test]
fn 이어_칠_글꼴이_다른_글꼴이_되지_않는다() {
    for ai in [
        json!({ "do": "char.format", "with": { "from": "s1/p5", "to": "s1/p5", "set": { "font": "AI글꼴" } } }),
        json!({ "do": "text.insert", "with": { "at": "s1/p5", "text": "!" } }),
    ] {
        let mut session = meanwhile(six(), &[json!([ai])], |own| {
            let at = place(own, "s1/p2@1");
            own.move_to(at, false);
            own.set_typing_format(json!({ "font": "사람글꼴" })).unwrap();
        })
        .unwrap();
        session.type_text("글", Duration::ZERO).unwrap();
        session.move_caret(Motion::Left, false);
        session.move_caret(Motion::Right, false);
        let own = json!(session.properties("char.format").unwrap())["params"]["set"]["font"].to_string();
        assert!(own.contains("사람글꼴") && !own.contains("AI글꼴"), "{own}");
    }
}

#[test]
fn 이어_붙인_문단이나_나눈_문단의_한쪽에만_모양을_입히지_않는다() {
    let long = || {
        let mut session = six();
        session
            .run("text.insert", json!({ "at": "s1/p3", "text": "가나다라마바사" }))
            .unwrap();
        session.start_here();
        session
    };
    let bold = |from: &str, to: &str| json!([{ "do": "char.format", "with": { "from": from, "to": to, "set": { "bold": true } } }]);
    let join = |own: &mut Session| {
        own.run("text.delete", json!({ "from": "s1/p3@8", "to": "s1/p4@0" }))
            .unwrap();
        assert_eq!(texts(own)[2], "셋가나다라마바사넷");
    };
    let clash = meanwhile(long(), &[bold("s1/p3", "s1/p3")], join);
    assert_eq!(clash.err(), Some(Clash::Touched { at: address("s1/p3") }));
    let split = |own: &mut Session| type_at(own, "s1/p3@5", "\n");
    let clash = meanwhile(long(), &[bold("s1/p3", "s1/p3")], split);
    assert_eq!(clash.err(), Some(Clash::Touched { at: address("s1/p3") }));
    // 나눈 두 쪽을 모두 품은 범위면 둘 다 입는다.
    let session = meanwhile(long(), &[bold("s1/p2", "s1/p5")], split).unwrap();
    assert_eq!(texts(&session)[2..4], ["셋가나다라", "마바사"]);
}

#[test]
fn 구역을_나눴어도_둘_다_고친_용지를_덮지_않는다() {
    let left = |at: &str, own: &str| json!({ "do": "page.setup", "with": { "at": at, "set": { "left": own } } });
    let split = |at: &str| json!({ "do": "section.split", "with": { "at": at } });
    // 사람이 나누고 고쳤다.
    let clash = meanwhile(six(), &[json!([left("s1/p1", "5pt")])], |own| {
        own.run("page.setup", json!({ "at": "s1/p1", "set": { "left": "17pt" } }))
            .unwrap();
        own.run("section.split", json!({ "at": "s1/p4@0" })).unwrap();
    });
    assert!(matches!(clash.err(), Some(Clash::Different { .. })));
    // AI가 앞 구역을 나눈 뒤 마지막 구역을 고쳤고, 사람도 마지막 구역을 고쳤다.
    let two = || {
        let mut session = six();
        session.run("section.split", json!({ "at": "s1/p5@0" })).unwrap();
        session.start_here();
        session
    };
    for batches in [
        vec![json!([split("s1/p3@0"), left("s2/p1", "5pt")])],
        vec![json!([split("s1/p3@0")]), json!([left("s3/p1", "5pt")])],
    ] {
        let clash = meanwhile(two(), &batches, |own| {
            own.run("page.setup", json!({ "at": "s2/p1", "set": { "left": "17pt" } }))
                .unwrap();
        });
        assert!(matches!(clash.err(), Some(Clash::Different { .. })), "{batches:?}");
    }
}

/// 사본에서는 아무 명령이나, 그동안 사람은 아무 데서나 친다. 넣을 수 있다고 했으면 사람의 글과 커서는 그대로고, 문서의 틀도 깨지지 않으며, 되돌리면 넣기 전이다.
#[test]
fn 무엇을_시켜도_사람의_글과_커서는_그대로다() {
    let seeds = std::env::var("DOOCOM_ERRAND_SEEDS")
        .ok()
        .and_then(|own| own.parse().ok())
        .unwrap_or(400);
    let (mut taken, mut refused) = (0, 0);
    for seed in 0..seeds {
        let mut dice = Dice(seed * 7919 + 13);
        let mut session = workshop_with_fields();
        let sound = rules::broken(session.document());
        let mut errand = session.errand(None).unwrap();
        for _ in 0..=dice.roll(3) {
            let every = doocom_engine::commands();
            let command = dice.pick(every);
            let places = Places::of(errand.session());
            let with = arguments(errand.session(), &places, &command.schema(), &mut dice);
            let _ = errand.run(ops(json!([{ "do": command.id, "with": with }])));
        }
        // 사람: 글이 있는 아무 문단에서 두 번 친다.
        let mut written = vec![];
        for nth in 0..2 {
            let own: Vec<_> = session
                .document()
                .every_paragraph()
                .map(|(path, own)| (path, own.clone()))
                .collect();
            let (path, own) = dice.pick(&own);
            let offsets: Vec<usize> = (own.text_start()..=own.len())
                .filter(|at| own.is_boundary(*at))
                .collect();
            let offset = *dice.pick(&offsets);
            session.move_to(
                Position {
                    path: path.clone(),
                    offset,
                },
                false,
            );
            let text = if dice.often(30) {
                format!("친{nth}\n글{nth}")
            } else {
                format!("친{nth}")
            };
            if session.type_text(&text, Duration::from_secs(5 * (nth + 1))).is_ok() {
                written.push(format!("친{nth}"));
            }
        }
        let every = |session: &Session| -> Vec<String> {
            let own = session.document().every_paragraph();
            let own = own.map(|(_, own)| String::from_utf16_lossy(own.units()));
            // 명령이 표를 옮기면 문단의 차례는 달라질 수 있다. 글이 그대로인지 본다.
            let mut own: Vec<String> = own.filter(|own| own.contains('친')).collect();
            own.sort();
            own
        };
        let (before, caret, theirs) = (session.document().clone(), around_caret(&session), every(&session));
        let fitted = match errand.fit(session.twin()) {
            Ok(own) => own,
            Err(_) => {
                refused += 1;
                continue;
            }
        };
        session.take(fitted, "두컴 AI의 편집").unwrap();
        taken += 1;
        assert_eq!(every(&session), theirs, "{seed}: 사람이 친 문단이 달라졌다");
        if written
            .last()
            .is_some_and(|own| caret.0.contains(&own[..]) || caret.1.contains(&own[..]))
        {
            assert_eq!(around_caret(&session), caret, "{seed}: 커서가 다른 글로 갔다");
        }
        let new: Vec<_> = rules::broken(session.document()).difference(&sound).cloned().collect();
        assert!(new.is_empty(), "{seed}: {new:?}");
        if *session.document() != before {
            assert!(session.undo());
        }
        assert_eq!(*session.document(), before, "{seed}: 되돌려도 넣기 전이 아니다");
    }
    // 거절만 해서는 지킨 것이 아니다.
    assert!(taken * 2 > refused, "넣음 {taken}, 거절 {refused}");
    println!("넣음 {taken}, 거절 {refused}");
}

/// 표의 줄 하나와 새 문단 하나를 요약하는 부탁: 표를 읽고 마지막 문단 뒤에 적는다.
fn see(errand: &mut Errand, at: Option<&str>, limit: Option<usize>) -> String {
    let view = View {
        at: at.map(|own| own.parse().unwrap()),
        limit,
        ..View::default()
    };
    errand.read(Part::Lines, &view).unwrap().to_string()
}

/// (수, (답이 말하는 주소, 지금의 쪽)들)
fn told(own: &Outdated) -> (usize, Vec<(String, Option<usize>)>) {
    let spots = own.spots.iter().map(|own| (own.at.to_string(), own.page));
    (own.count, spots.collect())
}

#[test]
fn 읽은_칸을_사람이_고쳤으면_넣고_나서_어디인지_말한다() {
    // 앞에 문단을 끼운 뒤에 읽었어도 같은 칸이다.
    for inserts in [false, true] {
        let (mut session, table) = with_table();
        let mut errand = session.errand(None).unwrap();
        let mut read = table.clone();
        if inserts {
            errand
                .run(ops(
                    json!([{ "do": "text.insert", "with": { "at": "s1/p1@0", "text": "머리\n" } }]),
                ))
                .unwrap();
            let number: usize = table[4..table.rfind('/').unwrap()].parse().unwrap();
            read = format!("s1/p{}/t1", number + 1);
        }
        assert!(see(&mut errand, Some(&read), None).contains("c2: 22"));
        errand
            .run(ops(
                json!([{ "do": "text.insert", "with": { "at": if inserts { "s1/p7" } else { "s1/p6" }, "text": ": 합 22" } }]),
            ))
            .unwrap();
        type_at(&mut session, &format!("{table}/r2c2/p1@2"), "9");
        // 읽지 않은 문단을 고친 것은 알리지 않는다.
        type_at(&mut session, "s1/p5@0", "!");
        let fitted = errand.fit(session.twin()).unwrap();
        let at = format!("{read}/r2c2/p1");
        assert_eq!(told(fitted.outdated()), (1, vec![(at.clone(), Some(1))]), "{inserts}");
        session.take(fitted, "두컴 AI의 편집").unwrap();
        assert_eq!(cell(&session, &table_now(&session), "r2c2"), "229");
        // 답의 주소로 지금의 칸을 찾는다.
        let then = errand.session().document().clone();
        let now = session.place_since(&then, &address(&at)).unwrap().to_string();
        assert_eq!(now, format!("{}/r2c2/p1", table_now(&session)));
    }
}

/// 그 칸의 글을 모두 지우고 새로 쓴다.
fn rewrite(session: &mut Session, at: &str, text: &str) {
    session.run("text.rewrite", json!({ "at": at, "text": text })).unwrap();
}

#[test]
fn 닮은_데_없이_새로_쓴_칸도_그_자리로_간다() {
    let (mut session, table) = with_table();
    let mut errand = session.errand(None).unwrap();
    see(&mut errand, None, None);
    let at = format!("{table}/r2c1/p1");
    rewrite(&mut session, &at, "357");
    rewrite(&mut session, "s1/p6", "새로 쓴 말");
    let own = errand.reading().outdated(&mut session);
    // 여섯째 문단이 몇 쪽인지는 `inspect`가 따로 센다.
    let view = View {
        at: Some("s1/p6".parse().unwrap()),
        ..View::default()
    };
    let page = session.inspect(Part::Text, &view, Path::new("")).unwrap()["paragraphs"][0]["page"].clone();
    let page = page.as_u64().map(|own| own as usize);
    assert_eq!(told(&own), (2, vec![(at.clone(), Some(1)), ("s1/p6".into(), page)]));
    for own in &own.spots {
        assert_eq!(session.place_since(errand.start(), &own.at), Some(own.at.clone()));
    }
}

/// 문단 230개. 한곳에서 너무 많이 바뀌어 하나씩 닮은 것을 찾지 못한다.
fn long() -> Session {
    let own: Vec<String> = (1..=230).map(|own| format!("<hp:t>{own}번째 문단</hp:t>")).collect();
    let own: Vec<(&str, &[(usize, i32)])> = own.iter().map(|own| (&own[..], &[][..])).collect();
    Session::from_bytes(&hwpx(&own), fonts()).unwrap()
}

#[test]
fn 많은_문단을_한꺼번에_바꿔도_모양만_바꾼_것과_글을_바꾼_것을_가린다() {
    let mut session = long();
    let mut errand = session.errand(None).unwrap();
    see(&mut errand, None, None);
    session
        .run(
            "char.format",
            json!({ "from": "s1/p1", "to": "s1/p230", "set": { "bold": true } }),
        )
        .unwrap();
    assert_eq!(told(&errand.reading().outdated(&mut session)), (0, vec![]));
    type_at(&mut session, "s1/p100@0", "또 ");
    let own = errand.reading().outdated(&mut session);
    assert_eq!((own.count, own.spots[0].at.to_string()), (1, "s1/p100".into()));
    assert_eq!(
        session.place_since(errand.start(), &own.spots[0].at),
        Some(address("s1/p100"))
    );
    session
        .run(
            "text.replace",
            json!({ "find": { "text": "번째 문단" }, "replace": "호 글" }),
        )
        .unwrap();
    let own = errand.reading().outdated(&mut session);
    assert_eq!((own.count, own.spots.len()), (230, 230));
}

#[test]
fn 여러_쪽에_걸친_표에서는_그_칸이_보이는_쪽을_말한다() {
    let mut session = six();
    let rows: Vec<Vec<String>> = (1..=90).map(|own| vec![format!("{own}줄")]).collect();
    session
        .run(
            "table.create",
            json!({ "at": "s1/p2", "rows": 90, "columns": 1, "text": rows }),
        )
        .unwrap();
    assert!(session.pages().iter().len() >= 2);
    let table = table_now(&session);
    let mut errand = session.errand(None).unwrap();
    let mut view = View::default();
    // 끝까지 이어 읽는다.
    loop {
        let own = errand.read(Part::Lines, &view).unwrap();
        view.cursor = own["next"].as_str().map(str::to_owned);
        if view.cursor.is_none() {
            break;
        }
    }
    for row in [2, 89] {
        rewrite(&mut session, &format!("{table}/r{row}c1/p1"), "고침");
    }
    let last = session.pages().iter().len();
    let own = errand.reading().outdated(&mut session);
    let pages: Vec<_> = own.spots.iter().map(|own| own.page).collect();
    assert_eq!((own.count, pages), (2, vec![Some(1), Some(last)]));
}

#[test]
fn 오려_붙인_문단은_옮긴_것이지_고친_것이_아니다() {
    let mut session = six();
    let mut errand = session.errand(None).unwrap();
    see(&mut errand, None, None);
    session.select(place(&session, "s1/p2@0"), place(&session, "s1/p3@0"));
    let clip = session.cut().unwrap().unwrap();
    type_at(&mut session, "s1/p5@2", "\n");
    session.paste(&clip, PasteStyle::default()).unwrap();
    assert_eq!(told(&errand.reading().outdated(&mut session)), (0, vec![]));
}

#[test]
fn 값이_여러_문단에_걸친_누름틀은_모두_읽은_것이다() {
    let mut session = with_fields();
    session
        .run("field.fill", json!({ "field": { "name": "값" }, "text": "서울\n종로" }))
        .unwrap();
    let mut errand = session.errand(None).unwrap();
    let read = errand.read(Part::Fields, &View::default()).unwrap().to_string();
    assert!(read.contains("종로"), "{read}");
    type_at(&mut session, "s1/p4@0", "또 ");
    let own = errand.reading().outdated(&mut session);
    assert_eq!(told(&own), (1, vec![("s1/p4".into(), Some(1))]));
}

#[test]
fn 개체의_목록으로_읽은_글상자의_글도_읽은_것이다() {
    let mut session = six();
    session
        .run(
            "shape.insert",
            json!({ "at": "s1/p2", "kind": "text_box", "width": "60mm", "height": "20mm", "text": "예산 100만 원" }),
        )
        .unwrap();
    let mut errand = session.errand(None).unwrap();
    let read = errand.read(Part::Objects, &View::default()).unwrap();
    assert!(read.to_string().contains("예산 100만 원"), "{read}");
    let at = format!("{}/p1", read["objects"][0]["object"].as_str().unwrap());
    rewrite(&mut session, &at, "예산 200만 원");
    assert_eq!(told(&errand.reading().outdated(&mut session)), (1, vec![(at, Some(1))]));
}

#[test]
fn 길어서_잘린_글상자의_뒤_문단은_읽은_것이_아니다() {
    let mut session = six();
    let text = format!("{}\n뒤 문단", "가나다라 ".repeat(100));
    session
        .run(
            "shape.insert",
            json!({ "at": "s1/p2", "kind": "text_box", "width": "60mm", "height": "20mm", "text": text }),
        )
        .unwrap();
    let mut errand = session.errand(None).unwrap();
    let read = errand.read(Part::Objects, &View::default()).unwrap();
    assert!(!read.to_string().contains("뒤 문단"), "{read}");
    let at = |paragraph: usize| format!("{}/p{paragraph}", read["objects"][0]["object"].as_str().unwrap());
    rewrite(&mut session, &at(2), "고친 뒤 문단");
    assert_eq!(told(&errand.reading().outdated(&mut session)).0, 0);
    type_at(&mut session, &format!("{}@0", at(1)), "또 ");
    let own = told(&errand.reading().outdated(&mut session));
    assert_eq!((own.0, &own.1[0].0), (1, &at(1)));
}

#[test]
fn 다시_읽지_않은_다음_부탁도_앞에서_읽은_것을_안다() {
    let mut session = six();
    let mut errand = session.errand(None).unwrap();
    see(&mut errand, Some("s1/p5"), None);
    errand
        .run(ops(
            json!([{ "do": "text.insert", "with": { "at": "s1/p1@0", "text": "머리\n" } }]),
        ))
        .unwrap();
    put(&mut errand, &mut session);
    let known = errand.known();
    let mut next = session.errand(None).unwrap();
    next.recall(known.clone());
    type_at(&mut session, "s1/p6@0", "또 ");
    type_at(&mut session, "s1/p1@0", "또 ");
    type_at(&mut session, "s1/p3@0", "또 ");
    // 읽은 다섯째(지금 여섯째)와 스스로 쓴 첫 문단이다. 읽은 적 없는 셋째는 아니다.
    let own = next.reading().outdated(&mut session);
    assert_eq!(
        told(&own),
        (2, vec![("s1/p1".into(), Some(1)), ("s1/p6".into(), Some(1))])
    );
    // 그사이 문서가 바뀌었으면 AI는 다시 읽으라는 말을 듣는다. 옛것을 이어받지 않는다.
    let mut later = session.errand(None).unwrap();
    later.recall(known);
    type_at(&mut session, "s1/p6@0", "또 ");
    assert_eq!(told(&later.reading().outdated(&mut session)), (0, vec![]));
}

/// 지금 문서에서 표가 있는 곳
fn table_now(session: &Session) -> String {
    let mut every = (1..=9).map(|own| format!("s1/p{own}/t1"));
    every
        .find(|own| address(&format!("{own}/r1c1/p1")).resolve(session.document()).is_ok())
        .unwrap()
}

#[test]
fn 잘려서_보내지_않은_뒤쪽은_읽은_것이_아니다() {
    let (mut session, table) = with_table();
    let mut errand = session.errand(None).unwrap();
    // 표의 머리 줄과 첫 줄까지만 보인다.
    let read = see(&mut errand, Some(&table), Some(2));
    assert!(read.contains("c2: 12") && !read.contains("22"), "{read}");
    type_at(&mut session, &format!("{table}/r2c2/p1@2"), "9");
    assert_eq!(told(&errand.reading().outdated(&mut session)), (0, vec![]));
    type_at(&mut session, &format!("{table}/r1c2/p1@2"), "9");
    let own = errand.reading().outdated(&mut session);
    assert_eq!(told(&own), (1, vec![(format!("{table}/r1c2/p1"), Some(1))]));
}

#[test]
fn 다음_줄에_따로_적는_칸은_그_줄을_보냈을_때만_읽은_것이다() {
    let (mut session, table) = with_table();
    session
        .run(
            "text.insert",
            json!({ "at": format!("{table}/r1c2/p1"), "text": "|나눔" }),
        )
        .unwrap();
    let mut errand = session.errand(None).unwrap();
    let read = see(&mut errand, Some(&table), Some(2));
    assert!(read.contains("c2↓") && !read.contains("나눔"), "{read}");
    type_at(&mut session, &format!("{table}/r1c2/p1@2"), "9");
    assert_eq!(told(&errand.reading().outdated(&mut session)), (0, vec![]));
}

#[test]
fn 읽은_글의_모양만_바꾼_것은_알리지_않고_지운_것은_수만_센다() {
    let mut session = six();
    let mut errand = session.errand(None).unwrap();
    see(&mut errand, None, None);
    session
        .run(
            "char.format",
            json!({ "from": "s1/p2", "to": "s1/p2", "set": { "bold": true } }),
        )
        .unwrap();
    assert_eq!(told(&errand.reading().outdated(&mut session)), (0, vec![]));
    type_at(&mut session, "s1/p5@2", "째");
    session
        .run("para.delete", json!({ "from": "s1/p3", "to": "s1/p3" }))
        .unwrap();
    let own = errand.reading().outdated(&mut session);
    assert_eq!(told(&own), (2, vec![("s1/p5".into(), Some(1))]));
}

#[test]
fn 스스로_고친_문단은_읽은_뒤에_바뀐_것으로_세지_않는다() {
    let mut session = six();
    let mut errand = session.errand(None).unwrap();
    see(&mut errand, None, None);
    errand
        .run(ops(json!([
            { "do": "text.insert", "with": { "at": "s1/p3", "text": "째" } },
            { "do": "para.delete", "with": { "from": "s1/p4", "to": "s1/p4" } },
        ])))
        .unwrap();
    // 고친 뒤에 다시 읽은 새 글도 AI의 것이다.
    see(&mut errand, None, None);
    type_at(&mut session, "s1/p1@0", "머리\n");
    let fitted = errand.fit(session.twin()).unwrap();
    assert_eq!(told(fitted.outdated()), (0, vec![]));
}
