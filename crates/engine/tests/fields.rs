//! 필드: 이름과 순번으로 찾고, 채우고, 고치고, 푼다. 무엇을 고쳐도 두 끝이 함께 있다.

#![allow(clippy::unwrap_used)]

mod common;

use common::{rules::broken, *};
use doocom_engine::{CommandError, FieldEntry, Motion, PasteStyle, Session};
use doocom_model::{
    field::{FieldKind, Link, LinkKind},
    paragraph::{Paragraph, Setting},
    position::{ParagraphPath, Position},
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};

fn run(session: &mut Session, id: &str, params: Value) -> doocom_engine::Outcome {
    let own = session.run(id, params.clone());
    let own = own.unwrap_or_else(|error| panic!("{id} {params}: {error}"));
    assert_eq!(broken(session.document()), Default::default(), "{id} {params}");
    own
}

fn refused(session: &mut Session, id: &str, params: Value) -> String {
    let before = session.document().clone();
    let error = session.run(id, params).unwrap_err();
    assert!(!matches!(error, CommandError::Internal(_)), "{error}");
    assert!(*session.document() == before);
    error.to_string()
}

fn fields(session: &Session) -> Vec<FieldEntry> {
    session.fields(None, 100, None).unwrap().fields
}

fn field(session: &Session, name: &str) -> FieldEntry {
    let own = fields(session).into_iter().find(|own| own.name == name);
    own.unwrap_or_else(|| panic!("{name}이 없다"))
}

fn paragraph(session: &Session, index: usize) -> Arc<Paragraph> {
    session
        .document()
        .paragraph(&ParagraphPath::body(0, index))
        .unwrap()
        .clone()
}

fn caret(session: &mut Session, index: usize, offset: usize) {
    let path = ParagraphPath::body(0, index);
    session.move_to(Position { path, offset }, false);
}

/// 8번째 문단에서 글자마다의 자리: `이름 `(0-2) 시작3 안내문4-8 끝9 ` 뒤 `(10-12) 시작13 누리집14-16 끝17 책갈피18 가19 형광펜20 나다21-22 끝23 시작24 서울25-26
const FIRST: usize = 7;

#[test]
fn 필드의_이름과_순번과_지금_값과_자리를_준다() {
    let mut session = workshop_with_fields();
    run(
        &mut session,
        "cell.format",
        json!({ "table": "s1/p4/t1", "cells": "r2c1", "set": { "name": "성명" } }),
    );
    let own = serde_json::to_value(session.fields(None, 100, None).unwrap()).unwrap();
    assert_eq!(
        own["fields"],
        json!([
            { "kind": "cell", "name": "성명", "number": 1, "at": "s1/p4/t1/r2c1/p1", "text": "성진" },
            { "kind": "click_here", "name": "성명", "number": 2, "at": "s1/p8@3", "text": "", "filled": false,
              "guide": "이름 쓰기", "memo": "도움말", "form_editable": true },
            { "kind": "hyperlink", "name": "", "number": 1, "at": "s1/p8@13", "text": "누리집",
              "link": "web", "target": "http://www.korea.kr" },
            { "kind": "bookmark", "name": "첫째", "number": 1, "at": "s1/p8@18", "text": "" },
            { "kind": "click_here", "name": "주소", "number": 1, "at": "s1/p8@24", "text": "서울\n종로", "filled": true,
              "guide": "주소", "memo": "", "form_editable": true },
        ])
    );
    assert_eq!(own["next"], Value::Null);
    // 자리에서 이어 읽고, 말로 거른다.
    let part = session.fields(None, 2, None).unwrap();
    assert_eq!(part.next.unwrap().to_string(), "s1/p8@13");
    let part = session.fields(Some(&address("s1/p8@13")), 1, None).unwrap();
    assert_eq!(part.fields[0].text, "누리집");
    assert_eq!(session.fields(None, 9, Some("korea")).unwrap().fields.len(), 1);
}

#[test]
fn 누름틀을_채워도_누름틀은_남아_다시_채울_수_있다() {
    let mut session = workshop_with_fields();
    let name = json!({ "name": "성명" });
    run(&mut session, "field.fill", json!({ "field": name, "text": "홍길동" }));
    let own = field(&session, "성명");
    assert_eq!((&own.text[..], own.filled), ("홍길동", Some(true)));
    assert_eq!(
        paragraph(&session, FIRST).plain_text(),
        "이름 홍길동 뒤 누리집가나다서울"
    );
    run(
        &mut session,
        "field.fill",
        json!({ "field": { "at": "s1/p8@3" }, "text": "성진" }),
    );
    assert_eq!(field(&session, "성명").text, "성진");
    // 비우면 안내문이 보이는 처음 상태다.
    run(&mut session, "field.fill", json!({ "field": name, "text": "" }));
    same_as_first(&session);
    for text in ["성진", "홍길동"] {
        assert!(session.undo());
        assert_eq!(field(&session, "성명").text, text);
    }
    assert!(session.undo());
    assert_eq!(field(&session, "성명").filled, Some(false));
    // 여러 문단에 걸친 것도 한꺼번에 바뀌고, 뒤의 글이 이어진다.
    run(
        &mut session,
        "field.fill",
        json!({ "field": { "name": "주소" }, "text": "부산\n중구\n1번지" }),
    );
    assert_eq!(field(&session, "주소").text, "부산\n중구\n1번지");
    assert_eq!(texts(&session)[FIRST + 1..], ["중구", "1번지마침"]);
    run(
        &mut session,
        "field.fill",
        json!({ "field": { "name": "주소" }, "text": "대구" }),
    );
    assert_eq!(texts(&session)[FIRST..], ["이름 이름 쓰기 뒤 누리집가나다대구마침"]);
}

/// 글과 모양과 컨트롤의 값이 처음 문서와 같다. 이름표는 읽을 때마다 새로 붙어서 문서를 통째로 견줄 수 없다.
fn same_as_first(session: &Session) {
    let settings = |own: &Paragraph| -> Vec<_> { own.controls().map(|(at, own)| (at, own.setting.clone())).collect() };
    let first = workshop_with_fields();
    let pairs = first
        .document()
        .every_paragraph()
        .zip(session.document().every_paragraph());
    for ((_, a), (_, b)) in pairs {
        assert_eq!((a.units(), a.shapes()), (b.units(), b.shapes()));
        assert_eq!(settings(a), settings(b));
    }
}

#[test]
fn 이름이_있는_칸도_이름으로_채운다() {
    let mut session = workshop_with_fields();
    let table = json!("s1/p4/t1");
    run(
        &mut session,
        "cell.format",
        json!({ "table": table, "cells": "r2c2", "set": { "name": "도시" } }),
    );
    run(
        &mut session,
        "field.fill",
        json!({ "field": { "name": "도시" }, "text": "대전" }),
    );
    assert_eq!(field(&session, "도시").text, "대전");
    assert_eq!(
        session
            .cell_formats(
                &"s1/p4/t1".to_owned().try_into().unwrap(),
                Some("r2c2".to_owned().try_into().unwrap())
            )
            .unwrap()
            .cells["name"],
        "도시"
    );
    run(&mut session, "field.remove", json!({ "field": { "name": "도시" } }));
    assert!(fields(&session).iter().all(|own| own.kind != "cell"));
}

#[test]
fn 안내문에_글을_치면_안내문이_사라지고_다_지우면_다시_빈_누름틀이다() {
    let mut session = workshop_with_fields();
    // 오른쪽 화살표는 누름틀 안에 한 번 서고, 다음에는 안내문을 통째로 지나간다.
    caret(&mut session, FIRST, 3);
    session.move_caret(Motion::Right, false);
    assert_eq!(session.caret().offset, 4);
    session.move_caret(Motion::Right, false);
    assert_eq!(session.caret().offset, 10);
    session.move_caret(Motion::Left, false);
    assert_eq!(session.caret().offset, 4);
    session.type_text("김", Duration::ZERO).unwrap();
    session.type_text("씨", Duration::from_millis(100)).unwrap();
    assert_eq!(field(&session, "성명").text, "김씨");
    assert_eq!(session.caret().offset, 6);
    session.delete_backward().unwrap();
    session.delete_backward().unwrap();
    let own = field(&session, "성명");
    assert_eq!((&own.text[..], own.filled), ("", Some(false)));
    assert_eq!(broken(session.document()), Default::default());
    while session.undo() {}
    // 안내문의 가운데를 누르거나 끌어도 커서는 안내문 앞에 선다. 조합하는 동안에도 안내문은 보이지 않는다.
    let path = ParagraphPath::body(0, FIRST);
    caret(&mut session, FIRST, 6);
    session.move_to(Position { path, offset: 9 }, true);
    assert_eq!((session.caret().offset, session.selection()), (4, None));
    let guides = |session: &mut Session| {
        let glyphs = session.pages().iter().flat_map(|page| page.glyphs());
        glyphs.filter(|own| own.italic).count()
    };
    assert_eq!(guides(&mut session), "이름 쓰기".chars().count());
    session.set_composing("이", Duration::ZERO).unwrap();
    assert_eq!(guides(&mut session), 0);
    session.type_text("이", Duration::ZERO).unwrap();
    assert_eq!(field(&session, "성명").text, "이");
    // 명령으로 넣거나 붙여도 같다.
    let mut session = workshop_with_fields();
    run(&mut session, "text.insert", json!({ "at": "s1/p8@6", "text": "박" }));
    assert_eq!(field(&session, "성명").text, "박");
    let mut session = workshop_with_fields();
    run(
        &mut session,
        "text.paste",
        json!({ "from": "s1/p8@4", "html": "<b>최</b>" }),
    );
    assert_eq!(field(&session, "성명").text, "최");
}

#[test]
fn 안내문은_일부만_지워지지_않는다() {
    let mut session = workshop_with_fields();
    let error = refused(
        &mut session,
        "text.delete",
        json!({ "from": "s1/p8@5", "to": "s1/p8@7" }),
    );
    assert!(error.contains("안내문"), "{error}");
    // 밖에서 안내문 가운데까지 지우면 밖의 글만 지운다.
    run(
        &mut session,
        "text.delete",
        json!({ "from": "s1/p8@0", "to": "s1/p8@6" }),
    );
    assert_eq!(paragraph(&session, FIRST).plain_text(), "이름 쓰기 뒤 누리집가나다서울");
    assert_eq!(field(&session, "성명").filled, Some(false));
    // 양쪽을 다 덮으면 누름틀도 지운다.
    run(
        &mut session,
        "text.delete",
        json!({ "from": "s1/p8@0", "to": "s1/p8@7" }),
    );
    assert!(fields(&session).iter().all(|own| own.name != "성명"));
}

#[test]
fn 한쪽_끝만_지우면_짝이_남고_나뉘거나_이어져도_깨지지_않는다() {
    let mut session = workshop_with_fields();
    // `누리집`의 가운데부터 형광펜의 가운데까지
    run(
        &mut session,
        "text.delete",
        json!({ "from": "s1/p8@15", "to": "s1/p8@22" }),
    );
    assert_eq!(paragraph(&session, FIRST).plain_text(), "이름 이름 쓰기 뒤 누다서울");
    assert_eq!(fields(&session)[1].text, "누");
    // 두 문단에 걸친 누름틀의 끝만 든 범위
    let last = paragraph(&session, FIRST).len();
    run(
        &mut session,
        "text.delete",
        json!({ "from": format!("s1/p8@{last}"), "to": "s1/p9@3" }),
    );
    assert_eq!(texts(&session)[FIRST..], ["이름 이름 쓰기 뒤 누다서울마침"]);
    assert_eq!(field(&session, "주소").text, "서울");
}

#[test]
fn 두_문단에_걸친_필드의_가운데에서_구역을_나누지_않는다() {
    let mut session = workshop_with_fields();
    let error = refused(&mut session, "section.split", json!({ "at": "s1/p9" }));
    assert!(error.contains("필드"), "{error}");
}

#[test]
fn 누름틀을_넣으면_안내문과_이름이_한글이_적는_꼴로_담긴다() {
    let mut session = workshop_with_fields();
    let own = json!({ "at": "s1/p1@2", "guide": "여기에 입력", "name": "부서", "memo": "과까지" });
    let out = run(&mut session, "field.click_here", own);
    assert_eq!(out.caret.to_string(), "s1/p1@3");
    let own = field(&session, "부서");
    assert_eq!(
        (own.at.to_string(), own.filled, own.form_editable),
        ("s1/p1@2".into(), Some(false), Some(true))
    );
    let paragraph = paragraph(&session, 0);
    let command = paragraph
        .controls()
        .find_map(|(_, own)| Some(own.field()?.command.clone()));
    // 한글이 적은 글의 꼴에 값만 바꾼 것. `Direction`부터 끝의 빈칸까지가 53글자다.
    assert_eq!(
        command.unwrap(),
        "Clickhere:set:51:Direction:wstring:6:여기에 입력 HelpState:wstring:3:과까지  "
    );
    let error = refused(
        &mut session,
        "field.click_here",
        json!({ "at": "s1/p1@3", "guide": "안" }),
    );
    assert!(error.contains("누름틀 안"), "{error}");
}

#[test]
fn 책갈피의_이름은_하나뿐이고_하이퍼링크는_있는_책갈피로만_간다() {
    let mut session = workshop_with_fields();
    run(
        &mut session,
        "field.bookmark",
        json!({ "at": "s1/p1@2", "name": "둘째" }),
    );
    assert_eq!(field(&session, "둘째").at.to_string(), "s1/p1@2");
    for params in [
        json!({ "at": "s1/p2", "name": "첫째" }),
        json!({ "at": "s1/p2", "name": " " }),
    ] {
        refused(&mut session, "field.bookmark", params);
    }
    let error = refused(
        &mut session,
        "field.format",
        json!({ "field": { "name": "둘째" }, "set": { "name": "첫째" } }),
    );
    assert!(error.contains("이미 있다"), "{error}");
    run(
        &mut session,
        "field.format",
        json!({ "field": { "name": "둘째" }, "set": { "name": "셋째" } }),
    );
    // 범위를 두르는 책갈피
    run(
        &mut session,
        "field.bookmark",
        json!({ "at": "s1/p2@0", "to": "s1/p2@2", "name": "블록" }),
    );
    assert_eq!(field(&session, "블록").text, "바사");
    let link = |target: &str| json!({ "from": "s1/p3@0", "to": "s1/p3@2", "kind": "bookmark", "target": target });
    let error = refused(&mut session, "field.hyperlink", link("둘째"));
    assert!(error.contains("`셋째`, `블록`, `첫째`"), "{error}");
    run(&mut session, "field.hyperlink", link("셋째"));
    run(&mut session, "field.remove", json!({ "field": { "name": "셋째" } }));
    run(&mut session, "field.remove", json!({ "field": { "name": "블록" } }));
    assert_eq!(texts(&session)[..2], ["가나다라마", "바사 아자차"]);
    assert_eq!(fields(&session).iter().filter(|own| own.kind == "bookmark").count(), 1);
}

#[test]
fn 하이퍼링크를_걸고_고치고_푼다() {
    let mut session = workshop_with_fields();
    let before = paragraph(&session, 1);
    let params = json!({ "from": "s1/p2@0", "to": "s1/p2@2", "kind": "web", "target": "https://www.korea.kr/?a=1" });
    run(&mut session, "field.hyperlink", params.clone());
    let own = &fields(&session)[0];
    assert_eq!(
        (&own.text[..], own.target.as_deref()),
        ("바사", Some("https://www.korea.kr/?a=1"))
    );
    // 두 표시 안의 글만 파랗고 밑줄이 있다.
    let shapes = |session: &Session| {
        let own = paragraph(session, 1);
        let styles = &session.document().styles;
        let look = |at: usize| {
            styles
                .char_shape(own.shape_at(at))
                .map(|own| (own.color.blue, own.underline.is_some()))
        };
        [look(1).unwrap(), look(2).unwrap(), look(4).unwrap()]
    };
    assert_eq!(shapes(&session), [(255, true), (255, true), (0, false)]);
    let error = refused(&mut session, "field.hyperlink", params);
    assert!(error.contains("이미"), "{error}");
    let set = json!({ "field": { "at": "s1/p2@0" }, "set": { "kind": "mail", "target": "mailto:a@b.kr" } });
    run(&mut session, "field.format", set);
    let own = paragraph(&session, 1);
    let link = own.controls().find_map(|(_, own)| own.field()?.as_link()).unwrap();
    let mail = Link {
        kind: LinkKind::Mail,
        target: "a@b.kr".into(),
    };
    assert_eq!(link, mail);
    run(
        &mut session,
        "field.fill",
        json!({ "field": { "at": "s1/p2@0" }, "text": "편지" }),
    );
    assert_eq!(shapes(&session)[0], (255, true));
    run(&mut session, "field.remove", json!({ "field": { "at": "s1/p2@0" } }));
    assert_eq!(paragraph(&session, 1).plain_text(), "편지 아자차");
    assert_eq!(paragraph(&session, 1).shapes(), before.shapes());
    // 고른 글이 없으면 보일 글을 넣는다.
    let params = json!({ "from": "s1/p3@0", "to": "s1/p3@0", "kind": "web", "target": "a.kr", "text": "누르기" });
    run(&mut session, "field.hyperlink", params);
    assert_eq!(texts(&session)[2], "누르기카타 파하");
    for (from, to, kind, target) in [
        ("s1/p1", "s1/p2", "web", "a.kr"),
        ("s1/p1", "s1/p1", "web", " "),
        ("s1/p1", "s1/p1", "mail", "a.kr"),
        ("s1/p8@11", "s1/p8@15", "web", "a.kr"),
    ] {
        refused(
            &mut session,
            "field.hyperlink",
            json!({ "from": from, "to": to, "kind": kind, "target": target }),
        );
    }
}

#[test]
fn 갈래에_없는_값과_없는_필드는_까닭을_말한다() {
    let mut session = workshop_with_fields();
    let error = refused(
        &mut session,
        "field.fill",
        json!({ "field": { "name": "이름" }, "text": "" }),
    );
    assert!(error.contains("`성명`, `첫째`, `주소`"), "{error}");
    let error = refused(
        &mut session,
        "field.fill",
        json!({ "field": { "name": "성명", "number": 2 }, "text": "" }),
    );
    assert!(error.contains("2번"), "{error}");
    let error = refused(
        &mut session,
        "field.format",
        json!({ "field": { "name": "성명" }, "set": { "target": "a" } }),
    );
    assert!(error.contains("`target`이 없다"), "{error}");
    let error = refused(
        &mut session,
        "field.fill",
        json!({ "field": { "name": "첫째" }, "text": "가" }),
    );
    assert!(error.contains("채울 수 있는"), "{error}");
    for field in [
        json!({}),
        json!({ "name": "성명", "at": "s1/p8@3" }),
        json!({ "at": "s1/p1" }),
    ] {
        refused(&mut session, "field.remove", json!({ "field": field }));
    }
}

#[test]
fn 스크립트에서_앞_명령이_만들거나_옮긴_필드도_이름으로_찾는다() {
    let mut session = workshop_with_fields();
    let script = json!({ "rev": session.revision(), "ops": [
        { "do": "field.click_here", "with": { "at": "s1/p1", "guide": "새 칸", "name": "새것" } },
        { "do": "field.format", "with": { "field": { "name": "성명" }, "set": { "name": "이름" } } },
        { "do": "text.insert", "with": { "at": "s1/p8@0", "text": "앞\n" } },
        { "do": "field.fill", "with": { "field": { "name": "성명" }, "text": "성진" } },
        { "do": "field.fill", "with": { "field": { "name": "새것" }, "text": "하나" } },
    ] });
    session.run_script(serde_json::from_value(script).unwrap()).unwrap();
    assert_eq!(
        (field(&session, "이름").text, field(&session, "새것").text),
        ("성진".into(), "하나".into())
    );
    assert_eq!(broken(session.document()), Default::default());
}

#[test]
fn 복사하면_필드가_새_짝으로_옮겨지고_책갈피는_옮겨지지_않는다() {
    let mut session = workshop_with_fields();
    caret(&mut session, FIRST, 0);
    let path = ParagraphPath::body(0, FIRST);
    session.move_to(Position { path, offset: 23 }, true);
    let clip = session.copy().unwrap();
    // 안내문은 다른 프로그램에 줄 글이 아니다.
    assert_eq!(clip.text(), "이름  뒤 누리집가나다");
    assert!(!clip.html().contains("쓰기"));
    caret(&mut session, 0, 5);
    for _ in 0..2 {
        session.paste(&clip, PasteStyle::Keep).unwrap();
        assert_eq!(broken(session.document()), Default::default());
    }
    let names: Vec<_> = fields(&session)
        .into_iter()
        .map(|own| (own.kind, own.name, own.number))
        .collect();
    let count = |kind: &str| names.iter().filter(|own| own.0 == kind).count();
    assert_eq!((count("click_here"), count("hyperlink"), count("bookmark")), (4, 3, 1));
    // 안내문의 일부만 고르면 글로 붙지 않는다.
    let mut session = workshop_with_fields();
    caret(&mut session, FIRST, 0);
    let path = ParagraphPath::body(0, FIRST);
    session.move_to(Position { path, offset: 6 }, true);
    assert_eq!(session.copy().unwrap().text(), "이름 ");
}

#[test]
fn 안내문과_지운_글은_찾거나_내보내지_않는다() {
    let mut session = workshop_with_fields();
    let find = |text: &str| serde_json::from_value(json!({ "text": text })).unwrap();
    assert!(session.find(&find("쓰기"), 9).unwrap().is_empty());
    assert_eq!(session.find(&find("누리집"), 9).unwrap().len(), 1);
    assert!(session.to_text().text.contains("이름  뒤 누리집가나다서울\n종로마침"));
}

#[test]
fn 커서가_있는_필드의_값을_그대로_돌려줄_수_있다() {
    let mut session = workshop_with_fields();
    caret(&mut session, FIRST, 4);
    let own = session.properties("field.format").unwrap().params;
    assert_eq!(
        own["set"],
        json!({ "name": "성명", "guide": "이름 쓰기", "memo": "도움말", "form_editable": true })
    );
    let before = session.document().clone();
    session.run("field.format", own).unwrap();
    assert!(*session.document() == before);
}

#[test]
fn 고친_필드는_두_형식으로_저장해도_그대로다() {
    use doocom_engine::FileFormat;
    let mut session = workshop_with_fields();
    run(
        &mut session,
        "field.fill",
        json!({ "field": { "name": "성명" }, "text": "홍길동" }),
    );
    run(
        &mut session,
        "field.bookmark",
        json!({ "at": "s1/p2@0", "to": "s1/p2@2", "name": "블록" }),
    );
    run(
        &mut session,
        "field.click_here",
        json!({ "at": "s1/p3", "guide": "새 안내문; 둘", "name": "새것", "form_editable": false }),
    );
    run(
        &mut session,
        "field.hyperlink",
        json!({ "from": "s1/p7", "to": "s1/p7", "kind": "bookmark", "target": "블록" }),
    );
    let known = fields(&session);
    for format in [FileFormat::Hwpx, FileFormat::Hwp] {
        let (bytes, report) = session.to_bytes_as(format).unwrap();
        let again = Session::from_bytes(&bytes, fonts()).unwrap();
        assert_eq!(fields(&again), known, "{format:?} {report:?}");
        let is_same =
            |own: &Setting| matches!(own, Setting::Field(own) if own.kind == FieldKind::ClickHere && own.modified);
        let filled = again.document().every_paragraph().flat_map(|(_, own)| own.controls());
        let filled = filled
            .filter(|(_, own)| own.setting.as_ref().is_some_and(is_same))
            .count();
        assert_eq!(filled, 2, "{format:?}");
    }
}

#[test]
fn 스타일을_지우면_글자_스타일과_덧말이_가리키던_번호도_따라간다() {
    let styled = |id: u32, text: &str| format!(r#"<hp:t charStyleIDRef="{id}">{text}</hp:t>"#);
    let ruby = r#"<hp:dutmal posType="TOP" szRatio="0" option="0" styleIDRef="3" align="CENTER"><hp:mainText>본</hp:mainText><hp:subText>덧</hp:subText></hp:dutmal>"#;
    let own = format!("{}{}{ruby}", styled(2, "가나"), styled(3, "다라"));
    let bytes = workshop_bytes(&[&own]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    for name in ["둘째", "셋째"] {
        // 처음 문서에는 2번과 3번 스타일이 아직 없다.
        session.run("style.create", json!({ "name": name })).unwrap();
    }
    let used = |session: &Session| -> Vec<u32> {
        let own = paragraph(session, FIRST);
        let own = own.controls().filter_map(|(_, own)| match &own.setting {
            Some(Setting::CharStyle(id)) => Some(id.0),
            Some(Setting::Ruby(own)) => Some(own.style.0),
            _ => None,
        });
        own.collect()
    };
    assert_eq!(used(&session), [2, 3, 3]);
    // 앞의 스타일이 없어지면 하나씩 당겨진다.
    run(&mut session, "style.delete", json!({ "style": "제목" }));
    assert_eq!(used(&session), [1, 2, 2]);
    // 제 스타일이 없어지면 글자 스타일은 표시가 없어지고, 덧말은 본말의 모양을 따른다(0).
    run(&mut session, "style.delete", json!({ "style": "셋째" }));
    assert_eq!(used(&session), [1, 0]);
    assert_eq!(paragraph(&session, FIRST).plain_text(), "가나다라");
}

/// 둘째 문단에 채우지 않은 누름틀 "칸"을 넣은 문서: 바사0-1 시작2 안내문3- 끝 ` 아자차`
fn with_blank(guide: &str) -> Session {
    let mut session = workshop();
    let own = json!({ "at": "s1/p2@2", "guide": guide, "name": "칸" });
    run(&mut session, "field.click_here", own);
    session
}

fn is_blank(session: &mut Session, guide: &str) {
    let own = field(session, "칸");
    assert_eq!((&own.text[..], own.filled), ("", Some(false)));
    assert_eq!(own.guide.as_deref(), Some(guide));
    assert!(!session.to_text().text.contains(guide));
    let find = serde_json::from_value(json!({ "text": guide })).unwrap();
    assert!(session.find(&find, 9).unwrap().is_empty());
    let shown = session.pages().iter().flat_map(|page| page.glyphs());
    assert_eq!(shown.filter(|own| own.italic).count(), guide.chars().count());
    assert_eq!(broken(session.document()), Default::default());
}

#[test]
fn 채웠다가_비운_누름틀의_안내문을_바꿔도_안내문이다() {
    let mut session = with_blank("안내문");
    caret(&mut session, 1, 3);
    session.type_text("김", Duration::ZERO).unwrap();
    session.delete_backward().unwrap();
    is_blank(&mut session, "안내문");
    let set = json!({ "field": { "name": "칸" }, "set": { "guide": "새안내" } });
    run(&mut session, "field.format", set);
    is_blank(&mut session, "새안내");
}

#[test]
fn 안내문의_가운데에서_나누면_누름틀의_앞에서_나뉜다() {
    for (command, at) in [
        ("page.break", 3),
        ("page.break", 5),
        ("column.break", 5),
        ("column.break", 9),
        ("section.split", 5),
    ] {
        let mut session = with_blank("안내문입니다");
        run(&mut session, command, json!({ "at": format!("s1/p2@{at}") }));
        assert_eq!(texts(&session)[1..3], ["바사", "안내문입니다 아자차"], "{command} {at}");
        is_blank(&mut session, "안내문입니다");
    }
    // 표를 넣거나 문단을 나누는 것은 누름틀을 채우는 일이다.
    for (id, own) in [
        ("table.create", json!({ "at": "s1/p2@5", "rows": 1, "columns": 1 })),
        ("text.insert", json!({ "at": "s1/p2@5", "text": "\n" })),
        ("note.insert", json!({ "at": "s1/p2@5", "kind": "footnote" })),
    ] {
        let mut session = with_blank("안내문입니다");
        run(&mut session, id, own);
        assert!(!session.to_text().text.contains("안내"), "{id}");
        assert!(texts(&session).iter().all(|own| !own.contains("안내")), "{id}");
    }
}

#[test]
fn 안내문의_자리에_놓은_책갈피는_누름틀의_앞에_놓인다() {
    let mut session = with_blank("안내문");
    run(
        &mut session,
        "field.bookmark",
        json!({ "at": "s1/p2@4", "name": "표시" }),
    );
    assert_eq!(field(&session, "표시").at.to_string(), "s1/p2@2");
    is_blank(&mut session, "안내문");
}

#[test]
fn 커서로_붙인_것은_안내문을_대신한다() {
    let mut source = workshop();
    caret(&mut source, 0, 0);
    let path = ParagraphPath::body(0, 0);
    source.move_to(Position { path, offset: 3 }, true);
    let clip = source.copy().unwrap();
    for native in [true, false] {
        let mut session = with_blank("안내문");
        caret(&mut session, 1, 3);
        match native {
            true => session.paste(&clip, PasteStyle::Keep).unwrap(),
            false => session.paste_html("<b>가나</b>", PasteStyle::Keep).unwrap(),
        }
        assert_eq!(field(&session, "칸").text, "가나");
        assert_eq!(texts(&session)[1], "바사가나 아자차");
    }
}

#[test]
fn 책갈피나_형광펜의_한쪽이_든_누름틀도_비우면_안내문이_보인다() {
    let mut session = with_blank("안내문");
    let fill = |text: &str| json!({ "field": { "name": "칸" }, "text": text });
    run(&mut session, "field.fill", fill("홍길동"));
    run(
        &mut session,
        "field.bookmark",
        json!({ "at": "s1/p2@4", "name": "표시" }),
    );
    run(&mut session, "field.fill", fill(""));
    is_blank(&mut session, "안내문");
    assert_eq!(field(&session, "표시").at.to_string(), "s1/p2@2");
    run(&mut session, "field.fill", fill("성진"));
    assert_eq!(field(&session, "칸").text, "성진");
    // 누름틀 안에서 시작해 밖에서 끝나는 형광펜
    let own = FIELDS.0.replace(
        "이름 쓰기</hp:t>",
        r##"홍<hp:markpenBegin color="#FFFF00"/>길동</hp:t>"##,
    );
    let own = own.replace("<hp:t> 뒤 ", "<hp:t> 뒤<hp:markpenEnd/> ");
    let mut session = Session::from_bytes(&workshop_bytes(&[&own, FIELDS.1]), fonts()).unwrap();
    assert_eq!(field(&session, "성명").text, "홍길동");
    let own = json!({ "field": { "name": "성명" }, "text": "" });
    run(&mut session, "field.fill", own);
    assert_eq!(field(&session, "성명").filled, Some(false));
    assert!(!session.to_text().text.contains("쓰기"));
}

#[test]
fn 조합하는_글자가_안내문과_같아도_내용으로_보인다() {
    let mut session = with_blank("가");
    caret(&mut session, 1, 3);
    session.set_composing("가", Duration::ZERO).unwrap();
    let glyphs = session.pages().iter().flat_map(|page| page.glyphs());
    assert_eq!(glyphs.filter(|own| own.italic).count(), 0);
}

#[test]
fn 찾기는_안내문과_지운_글을_보이지_않고_바꾸기는_찾은_글만_바꾼다() {
    let deleted = r#"<hp:t>산<hp:deleteBegin Id="7" TcId="1"/>비밀<hp:deleteEnd Id="7" TcId="1"/>글</hp:t>"#;
    let open = || {
        let mut session = Session::from_bytes(&workshop_bytes(&[deleted]), fonts()).unwrap();
        run(
            &mut session,
            "field.click_here",
            json!({ "at": "s1/p2@1", "guide": "안내문", "name": "칸" }),
        );
        session
    };
    let mut session = open();
    let mut find = |own: Value| session.find(&serde_json::from_value(own).unwrap(), 99).unwrap();
    let every = find(json!({ "char": { "size": "10pt" } }));
    assert!(every.iter().any(|own| own.text == "바사 아자차"), "{every:?}");
    assert!(every.iter().any(|own| own.text == "산글"), "{every:?}");
    let own = &find(json!({ "text": "사" }))[0];
    assert_eq!((&own.before[..], &own.after[..]), ("바", " 아자차"));
    let own = &find(json!({ "text": "바" }))[0];
    assert_eq!(own.after, "사 아자차");
    assert_eq!(find(json!({ "text": "글" }))[0].before, "산");
    // 글로 찾든 모양으로 찾든 누름틀과 지운 글의 기록은 남는다.
    let replace = |find: Value| json!({ "find": find, "replace": "하" });
    run(&mut session, "text.replace", replace(json!({ "text": "바사" })));
    assert_eq!(session.to_text().text.lines().nth(1), Some("하 아자차"));
    is_blank(&mut session, "안내문");
    run(&mut session, "text.replace", replace(json!({ "text": "산글" })));
    assert_eq!(paragraph(&session, FIRST).plain_text(), "하비밀");
    let text = session.to_text().text;
    assert!(text.lines().any(|own| own == "하") && !text.contains("비밀"), "{text}");
    let mut session = open();
    let shape = json!({ "char": { "size": "10pt" }, "style": "바탕글" });
    run(&mut session, "text.replace", replace(shape));
    assert_eq!(field(&session, "칸").filled, Some(false));
    // 채운 누름틀을 가로지르면 누름틀은 비어서 남는다.
    let mut session = with_blank("안내문");
    let own = json!({ "field": { "name": "칸" }, "text": "홍" });
    run(&mut session, "field.fill", own);
    run(&mut session, "text.replace", replace(json!({ "text": "사홍" })));
    assert_eq!(session.to_text().text.lines().nth(1), Some("바하 아자차"));
    assert_eq!(field(&session, "칸").filled, Some(false));
}

/// 화면은 커서를 옮길 때마다 묻는다. 문서를 모두 훑는 `fields`와 같은 것을 골라야 한다.
#[test]
fn 커서가_있는_필드를_빨리_찾아도_모두_훑은_것과_같다() {
    let mut session = workshop_with_fields();
    run(
        &mut session,
        "cell.format",
        json!({ "table": "s1/p4/t1", "cells": "r2c1", "set": { "name": "성명" } }),
    );
    // 칸 안의 누름틀, 여러 문단에 걸친 누름틀, 겹친 책갈피
    run(
        &mut session,
        "field.click_here",
        json!({ "at": "s1/p4/t1/r2c1/p1", "guide": "안", "name": "칸 안" }),
    );
    run(
        &mut session,
        "field.fill",
        json!({ "field": { "name": "주소" }, "text": "부산\n중구\n1번지" }),
    );
    let paths: Vec<_> = session
        .document()
        .every_paragraph()
        .map(|(path, own)| (path, own.len()))
        .collect();
    let mut found = 0;
    for (path, length) in paths {
        for offset in 0..=length {
            session.move_to(
                Position {
                    path: path.clone(),
                    offset,
                },
                false,
            );
            let here = session.query("field", json!({})).unwrap();
            let slow = session.properties("field.format").ok();
            let at = slow.map_or(Value::Null, |own| own.params["field"]["at"].clone());
            assert_eq!(here["at"], at, "{path:?}@{offset}");
            if here.is_null() {
                continue;
            }
            found += 1;
            // 순번은 문서를 모두 세야 알 수 있어 적지 않는다. 나머지는 같다.
            let from = address(at.as_str().unwrap());
            let mut whole = serde_json::to_value(session.fields(Some(&from), 1, None).unwrap()).unwrap();
            let whole = whole["fields"][0].as_object_mut().unwrap();
            assert!(whole.remove("number").is_some());
            assert_eq!(here.as_object().unwrap(), whole);
        }
    }
    assert!(found > 20, "{found}");
}

/// 안내문은 빨갛고 기울인 자기 모양을 갖고 파일에 적힌다. 한글이 채운 글은 누름틀이 시작하는 표시의 모양, 곧 둘레 본문의 모양이다. 참고 hwpx에서 채워진(`dirty="1"`) 누름틀 317개 가운데 299개가 그렇고, 안내문이 보이는 14개는 모두 시작 표시와 다른 모양이다.
#[test]
fn 채운_글은_안내문이_아니라_둘레_본문의_모양이다() {
    const RUN: &str = r#"</hp:run><hp:run charPrIDRef="1">"#;
    let back = RUN.replace('1', "0");
    let begin = "</hp:fieldBegin></hp:ctrl>";
    let end = r#"<hp:ctrl><hp:fieldEnd beginIDRef="11""#;
    let body = FIELDS.0.replacen(begin, &format!("{begin}{RUN}"), 1);
    let body = body.replacen(end, &format!("{back}{end}"), 1);
    // `workshop`의 1번 글자 모양은 14pt에 진하게다.
    for text in ["홍길동", "홍길동\n성춘향"] {
        let mut session = Session::from_bytes(&workshop_bytes(&[&body, FIELDS.1]), fonts()).unwrap();
        let own = paragraph(&session, 7);
        let begin = own.controls().next().unwrap().0;
        let (outside, guide) = (own.shape_at(begin), own.shape_at(begin + 1));
        assert_ne!(outside, guide, "안내문만 다른 모양이다");
        run(
            &mut session,
            "field.fill",
            json!({ "field": { "name": "성명" }, "text": text }),
        );
        let own = paragraph(&session, 7);
        assert!((begin + 1..begin + 4).all(|at| own.shape_at(at) == outside), "{text}");
        // 이미 채운 글을 바꾸면 있던 글의 모양을 따른다.
        let at = format!("s1/p8@{}", begin + 1);
        let to = format!("s1/p8@{}", begin + 4);
        run(
            &mut session,
            "char.format",
            json!({ "from": at, "to": to, "set": { "italic": true } }),
        );
        let shaped = paragraph(&session, 7).shape_at(begin + 1);
        run(
            &mut session,
            "field.fill",
            json!({ "field": { "name": "성명" }, "text": "임꺽정" }),
        );
        assert_eq!(paragraph(&session, 7).shape_at(begin + 1), shaped);
    }
}
