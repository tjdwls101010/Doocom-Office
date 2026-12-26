//! AI가 고친 곳들을 세고, 곳마다 확인하거나 되돌린다.

#![allow(clippy::unwrap_used)]

mod common;

use common::{arguments::*, *};
use doocom_engine::{Operation, ReviewReport, Session, Spot, SpotKind};
use doocom_model::position::Position;
use serde_json::{Value, json};
use std::time::Duration;

fn ops(own: Value) -> Vec<Operation> {
    serde_json::from_value(own).unwrap()
}

fn with(own: &[&str]) -> Session {
    let own: Vec<String> = own.iter().map(|own| format!("<hp:t>{own}</hp:t>")).collect();
    let own: Vec<(&str, &[(usize, i32)])> = own.iter().map(|own| (&own[..], &[][..])).collect();
    Session::from_bytes(&hwpx(&own), fonts()).unwrap()
}

fn six() -> Session {
    with(&["하나", "둘", "셋", "넷", "다섯", "여섯"])
}

/// AI가 이 명령들을 한 묶음으로 한다.
fn ask(session: &mut Session, own: Value) {
    let mut errand = session.errand(None).unwrap();
    errand.run(ops(own)).unwrap();
    let fitted = errand.fit(session.twin()).unwrap();
    session.take(fitted, "두컴 AI의 편집").unwrap();
}

fn type_at(session: &mut Session, at: &str, text: &str) {
    let address = address(at);
    let at = Position {
        path: address.resolve(session.document()).unwrap(),
        offset: address.offset.unwrap(),
    };
    session.move_to(at, false);
    session.type_text(text, Duration::ZERO).unwrap();
}

/// (갈래, 주소, 앞의 글, 지금 글)
fn told(own: &ReviewReport) -> Vec<(SpotKind, String, String, String)> {
    let text = |own: &Option<String>| own.clone().unwrap_or_default();
    let own = own
        .spots
        .iter()
        .map(|own| (own.kind, own.at.to_string(), text(&own.before), text(&own.after)));
    own.collect()
}

fn row(kind: SpotKind, at: &str, before: &str, after: &str) -> (SpotKind, String, String, String) {
    (kind, at.into(), before.into(), after.into())
}

fn spots(session: &mut Session) -> Vec<Spot> {
    session.review().map_or(vec![], |own| own.spots)
}

#[test]
fn 고친_곳마다_앞의_글과_지금_글을_번호로_말한다() {
    let mut session = six();
    ask(
        &mut session,
        json!([
            { "do": "text.replace", "with": { "find": { "text": "둘" }, "replace": "두울" } },
            { "do": "para.delete", "with": { "from": "s1/p3", "to": "s1/p4" } },
            { "do": "text.insert", "with": { "at": "s1/p5", "text": "\n새 줄 하나\n새 줄 둘" } },
        ]),
    );
    assert_eq!(
        texts(&session),
        ["하나", "두울", "다섯", "새 줄 하나", "새 줄 둘", "여섯"]
    );
    let own = session.review().unwrap();
    assert_eq!(
        told(&own),
        [
            row(SpotKind::Text, "s1/p2", "둘", "두울"),
            row(SpotKind::Removed, "s1/p3", "셋\n넷", ""),
            row(SpotKind::Added, "s1/p4", "", "새 줄 하나\n새 줄 둘"),
        ]
    );
    assert_eq!(own.spots.iter().map(|own| own.number).collect::<Vec<_>>(), [1, 2, 3]);
    assert!(own.looks_kept && own.figures.is_empty());
}

#[test]
fn 앞에_끼운_줄은_있던_문단이_바뀐_것이_아니다() {
    let mut session = six();
    ask(
        &mut session,
        json!([{ "do": "text.insert", "with": { "at": "s1/p3@0", "text": "새 줄\n" } }]),
    );
    assert_eq!(
        told(&session.review().unwrap()),
        [row(SpotKind::Added, "s1/p3", "", "새 줄")]
    );
    // 빈 문단을 지우려고 앞 문단에 이은 것은 빈 문단이 없어진 것이다.
    let mut session = with(&["하나", "", "셋"]);
    ask(
        &mut session,
        json!([{ "do": "text.delete", "with": { "from": "s1/p2@0", "to": "s1/p3@0" } }]),
    );
    assert_eq!(texts(&session), ["하나", "셋"]);
    assert_eq!(
        told(&session.review().unwrap()),
        [row(SpotKind::Removed, "s1/p2", "", "")]
    );
}

#[test]
fn 나누거나_이은_것은_한_곳이고_함께_되돌아간다() {
    let mut session = with(&["하나", "앞의 말과 뒤의 말", "셋", "넷"]);
    let before = session.document().clone();
    ask(
        &mut session,
        json!([
            { "do": "text.insert", "with": { "at": "s1/p2@5", "text": "\n" } },
            { "do": "text.delete", "with": { "from": "s1/p3@1", "to": "s1/p4@0" } },
        ]),
    );
    assert_eq!(texts(&session), ["하나", "앞의 말과", " 뒤의 말", "셋넷"]);
    let own = session.review().unwrap();
    assert_eq!(
        told(&own),
        [
            row(SpotKind::Rebuilt, "s1/p2", "앞의 말과 뒤의 말", "앞의 말과\n뒤의 말"),
            row(SpotKind::Rebuilt, "s1/p4", "셋\n넷", "셋넷"),
        ]
    );
    let ids: Vec<_> = own.spots.iter().map(|own| own.ids.clone()).collect();
    session.revert(&ids[0]).unwrap();
    assert_eq!(texts(&session), ["하나", "앞의 말과 뒤의 말", "셋넷"]);
    session.revert(&ids[1]).unwrap();
    assert_eq!(texts(&session), ["하나", "앞의 말과 뒤의 말", "셋", "넷"]);
    assert!(session.review().is_none());
    assert_eq!(session.document().sections, before.sections);
}

#[test]
fn 같은_모양으로_바뀐_문단은_한_곳이고_예외를_센다() {
    let mut session = workshop();
    ask(
        &mut session,
        json!([{ "do": "char.format", "with": { "from": "s1/p2", "to": "s1/p7", "set": { "size": "20pt" } } }]),
    );
    let own = spots(&mut session);
    assert_eq!(own.len(), 1);
    let look = own[0].look.as_ref().unwrap();
    assert_eq!(
        (own[0].kind, &look.char, &look.para),
        (SpotKind::Look, &json!({ "size": "20pt" }), &json!({}))
    );
    // 2, 3번과 5~7번 문단, 그리고 글 없이 표만 든 4번. 첫 문단과 표의 칸들, 캡션, 글상자, 각주는 그대로다.
    assert_eq!((look.body, look.inside), (6, 0));
    assert_eq!((look.others_body, look.others_inside), (1, 9));
    assert!(!session.review().unwrap().looks_kept);
}

#[test]
fn 곳을_되돌리면_그곳만_돌아가고_다시_살릴_수_있다() {
    let mut session = workshop();
    let before = session.document().clone();
    ask(
        &mut session,
        json!([
            { "do": "text.rewrite", "with": { "at": "s1/p1", "text": "가나다 바꾼 글" } },
            { "do": "char.format", "with": { "from": "s1/p2", "to": "s1/p3", "set": { "bold": true } } },
            { "do": "text.insert", "with": { "at": "s1/p4/t1/r2c1/p1", "text": "!" } },
            { "do": "para.format", "with": { "from": "s1/p4", "to": "s1/p4", "set": { "alignment": "right" } } },
        ]),
    );
    let made = session.document().clone();
    let own = spots(&mut session);
    let kinds: Vec<_> = own.iter().map(|own| (own.kind, own.at.to_string())).collect();
    assert_eq!(
        kinds,
        [
            (SpotKind::Text, "s1/p1".to_owned()),
            (SpotKind::Look, "s1/p2".into()),
            (SpotKind::Look, "s1/p4".into()),
            (SpotKind::Text, "s1/p4/t1/r2c1/p1".into()),
        ]
    );
    // 칸의 이름은 맨 위 칸의 글이다. 왼쪽에는 칸이 없다.
    assert_eq!(own[3].label.as_deref(), Some("이름"));
    // 사람이 표의 다른 칸을 고친 뒤 표 문단의 정렬을 되돌려도 칸의 글은 남는다.
    type_at(&mut session, "s1/p4/t1/r3c2/p1@0", "사람");
    session.revert(&own[2].ids).unwrap();
    let inside = |session: &Session, at: &str| {
        let own = address(at).resolve(session.document()).unwrap();
        session.document().paragraph(&own).unwrap().plain_text()
    };
    assert_eq!(inside(&session, "s1/p4/t1/r3c2/p1"), "사람부산");
    assert_eq!(inside(&session, "s1/p4/t1/r2c1/p1"), "성진!");
    let align = |document: &doocom_model::document::Document| document.sections[0].paragraphs[3].para_shape;
    assert_eq!(align(session.document()), align(&before));
    assert_eq!(spots(&mut session).len(), 3);
    // 다시 살린다.
    session.undo();
    assert_eq!(align(session.document()), align(&made));
    assert_eq!(spots(&mut session).len(), 4);
    for own in own {
        session.revert(&own.ids).unwrap();
    }
    assert!(session.review().is_none());
    session.revert(&[]).unwrap();
    type_nothing_left(&session, &before);
}

/// 사람이 친 글을 빼면 처음과 같다.
fn type_nothing_left(session: &Session, before: &doocom_model::document::Document) {
    let every = |own: &doocom_model::document::Document| -> Vec<_> {
        own.every_paragraph()
            .map(|(_, own)| (own.plain_text().replace("사람", ""), own.para_shape))
            .collect()
    };
    assert_eq!(every(session.document()), every(before));
}

#[test]
fn 되돌리기_기록과_함께_사라지고_돌아온다() {
    let mut session = six();
    ask(
        &mut session,
        json!([{ "do": "text.insert", "with": { "at": "s1/p2", "text": "!" } }]),
    );
    ask(
        &mut session,
        json!([{ "do": "text.insert", "with": { "at": "s1/p4", "text": "?" } }]),
    );
    assert_eq!(
        told(&session.review().unwrap()),
        [
            row(SpotKind::Text, "s1/p2", "둘", "둘!"),
            row(SpotKind::Text, "s1/p4", "넷", "넷?")
        ]
    );
    session.undo();
    assert_eq!(
        told(&session.review().unwrap()),
        [row(SpotKind::Text, "s1/p2", "둘", "둘!")]
    );
    session.undo();
    assert!(session.review().is_none());
    session.redo();
    session.redo();
    assert_eq!(spots(&mut session).len(), 2);
    // 확인한 것은 되돌렸다가 다시 실행해도 확인한 것이다.
    let first = spots(&mut session)[0].ids.clone();
    session.accept(&first);
    assert_eq!(
        told(&session.review().unwrap()),
        [row(SpotKind::Text, "s1/p4", "넷", "넷?")]
    );
    session.undo();
    assert!(session.review().is_none());
    session.redo();
    assert_eq!(spots(&mut session).len(), 1);
}

#[test]
fn 직접_고친_곳의_표시는_걷히고_되돌리면_돌아온다() {
    let mut session = six();
    ask(
        &mut session,
        json!([
            { "do": "text.insert", "with": { "at": "s1/p2", "text": "!" } },
            { "do": "text.insert", "with": { "at": "s1/p4", "text": "?" } },
        ]),
    );
    type_at(&mut session, "s1/p1@0", "머리\n");
    assert_eq!(
        told(&session.review().unwrap()),
        [
            row(SpotKind::Text, "s1/p3", "둘", "둘!"),
            row(SpotKind::Text, "s1/p5", "넷", "넷?")
        ]
    );
    type_at(&mut session, "s1/p5@2", "내 글");
    assert_eq!(
        told(&session.review().unwrap()),
        [row(SpotKind::Text, "s1/p3", "둘", "둘!")]
    );
    session.undo();
    assert_eq!(spots(&mut session).len(), 2);
}

#[test]
fn 같은_문단을_또_고쳤으면_앞의_글은_가장_앞의_것이다() {
    let mut session = six();
    ask(
        &mut session,
        json!([{ "do": "text.rewrite", "with": { "at": "s1/p2", "text": "둘째 줄" } }]),
    );
    type_at(&mut session, "s1/p6@2", "!");
    ask(
        &mut session,
        json!([{ "do": "text.rewrite", "with": { "at": "s1/p2", "text": "둘째 줄의 글" } }]),
    );
    let own = session.review().unwrap();
    assert_eq!(told(&own), [row(SpotKind::Text, "s1/p2", "둘", "둘째 줄의 글")]);
    session.revert(&own.spots[0].ids).unwrap();
    assert_eq!(texts(&session), ["하나", "둘", "셋", "넷", "다섯", "여섯!"]);
    // 확인한 뒤에 또 고쳤으면 확인한 글이 앞의 글이다.
    let mut session = six();
    ask(
        &mut session,
        json!([{ "do": "text.rewrite", "with": { "at": "s1/p2", "text": "둘째 줄" } }]),
    );
    session.accept_all();
    assert!(session.review().is_none());
    ask(
        &mut session,
        json!([{ "do": "text.rewrite", "with": { "at": "s1/p2", "text": "둘째 줄의 글" } }]),
    );
    assert_eq!(
        told(&session.review().unwrap()),
        [row(SpotKind::Text, "s1/p2", "둘째 줄", "둘째 줄의 글")]
    );
}

#[test]
fn 모두_되돌리기는_뒤에_고친_것이_없으면_되돌리기와_같다() {
    let mut session = six();
    let before = session.document().clone();
    ask(
        &mut session,
        json!([{ "do": "text.insert", "with": { "at": "s1/p2", "text": "!" } }]),
    );
    ask(
        &mut session,
        json!([{ "do": "para.delete", "with": { "from": "s1/p4", "to": "s1/p5" } }]),
    );
    session.revert_all().unwrap();
    assert_eq!(*session.document(), before);
    assert!(!session.can_undo() && session.can_redo() && session.review().is_none());
    // 뒤에 친 글이 있으면 그 글은 남고, 그것이 고친 곳은 그대로 둔다.
    let mut session = six();
    ask(
        &mut session,
        json!([
            { "do": "text.insert", "with": { "at": "s1/p2", "text": "!" } },
            { "do": "para.delete", "with": { "from": "s1/p4", "to": "s1/p5" } },
            { "do": "text.insert", "with": { "at": "s1/p3", "text": "?" } },
        ]),
    );
    type_at(&mut session, "s1/p3@2", "내 글");
    type_at(&mut session, "s1/p1@0", "맨 앞\n");
    let own = session.revert_all().unwrap();
    assert_eq!((own.done, own.left), (2, 1));
    assert_eq!(
        texts(&session),
        ["맨 앞", "하나", "둘", "셋?내 글", "넷", "다섯", "여섯"]
    );
    assert_eq!(session.undo_name(), Some("두컴 AI의 편집 되돌리기"));
}

#[test]
fn 옮긴_문단은_옮겼다고_말하고_제자리로_돌아간다() {
    for (from, to, side, near) in [(4, 5, "before", 1), (1, 2, "after", 6), (2, 2, "after", 3)] {
        let mut session = six();
        let before = session.document().clone();
        let mut own = json!({ "from": format!("s1/p{from}"), "to": format!("s1/p{to}") });
        own[side] = json!(format!("s1/p{near}"));
        ask(&mut session, json!([{ "do": "para.move", "with": own }]));
        let own = spots(&mut session);
        assert_eq!(own.len(), 1, "{from}~{to}: {own:?}");
        assert_eq!((own[0].kind, own[0].paragraphs.len()), (SpotKind::Moved, to - from + 1));
        type_at(&mut session, "s1/p6@0", "!");
        session.undo();
        session.revert(&own[0].ids).unwrap();
        assert_eq!(
            texts(&session),
            ["하나", "둘", "셋", "넷", "다섯", "여섯"],
            "{from}~{to}"
        );
        assert_eq!(session.document().sections, before.sections);
    }
}

#[test]
fn 표의_틀을_바꾼_것은_통째로_한_곳이다() {
    let mut session = workshop();
    let before = session.document().clone();
    ask(
        &mut session,
        json!([
            { "do": "table.insert_rows", "with": { "table": "s1/p4/t1", "row": 3, "side": "below", "count": 2 } },
            { "do": "text.insert", "with": { "at": "s1/p4/t1/r2c1/p1", "text": "!" } },
        ]),
    );
    let own = spots(&mut session);
    assert_eq!(
        own.iter().map(|own| (own.kind, own.at.to_string())).collect::<Vec<_>>(),
        [(SpotKind::Rebuilt, "s1/p4".into())]
    );
    session.revert(&own[0].ids).unwrap();
    assert_eq!(session.document().sections, before.sections);
    // 사람이 그 표의 칸을 고쳤으면 통째로 되돌리지 않는다. 사람의 글이 사라진다.
    session.undo();
    type_at(&mut session, "s1/p4/t1/r5c1/p1@0", "사람");
    assert!(session.review().is_none());
}

#[test]
fn 문단_밖의_것도_말하고_되돌린다() {
    let mut session = workshop();
    let before = session.document().clone();
    ask(
        &mut session,
        json!([
            { "do": "page.setup", "with": { "at": "s1/p1", "set": { "left": "5pt" } } },
            { "do": "style.edit", "with": { "style": "제목", "char": { "size": "33pt" } } },
        ]),
    );
    let own = spots(&mut session);
    let names: Vec<_> = own.iter().map(|own| (own.setting, own.label.clone())).collect();
    assert_eq!(
        names,
        [(Some("편집 용지"), None), (Some("스타일"), Some("제목".into()))]
    );
    for own in own {
        session.revert(&own.ids).unwrap();
    }
    assert!(session.review().is_none());
    assert_eq!(session.document().sections[0].page, before.sections[0].page);
    let size =
        |own: &doocom_model::document::Document| own.styles.char_shape(own.styles.named[1].char_shape).unwrap().size;
    assert_eq!(size(session.document()), size(&before));
}

#[test]
fn 원래_있던_숫자가_바뀌거나_없어진_것을_센다() {
    for (before, after, expected) in [
        (
            "사업비는 120억 원이다",
            "사업비는 12억 원이다",
            vec![("120억원", Some("12억원"))],
        ),
        ("사업비는 1,200만 원이다", "총사업비는 1,200만 원입니다", vec![]),
        ("3월 5일까지 20명", "20명, 3월 5일까지", vec![]),
        ("3월 5일까지 20명", "3월 말까지 20명", vec![("5일", None)]),
        ("목표", "목표 30%", vec![]),
        (
            "증감 △3.5%p, 12-25",
            "증감 3.5%p, 12-25",
            vec![("△3.5%p", Some("3.5%p"))],
        ),
        ("5개와 5개", "5개", vec![("5개", None)]),
        // 두 값을 서로 바꾸면 모두의 수는 그대로다.
        (
            "A사 10억, B사 20억",
            "A사 20억, B사 10억",
            vec![("10억", Some("20억")), ("20억", Some("10억"))],
        ),
        ("120 억 원", "120 만 원", vec![("120억원", Some("120만원"))]),
        ("3시간 걸림", "3시에 걸림", vec![("3시간", Some("3시"))]),
        ("5백만원", "5백만명", vec![("5백만원", Some("5백만명"))]),
        (
            "10km와 5kg",
            "10m와 5g",
            vec![("10km", Some("10m")), ("5kg", Some("5g"))],
        ),
        ("$100", "€100", vec![("$100", Some("€100"))]),
        ("５０명", "６０명", vec![("50명", Some("60명"))]),
        (
            "전년비△3.5%, 증감-12억",
            "전년비3.5%, 증감12억",
            vec![("△3.5%", Some("3.5%")), ("-12억", Some("12억"))],
        ),
        // 조사가 바뀐 것은 숫자가 바뀐 것이 아니다.
        ("20명이 3월에 시작", "3 시작 전에 20명은 3월에", vec![]),
    ] {
        let mut session = with(&["하나", before]);
        ask(
            &mut session,
            json!([{ "do": "text.rewrite", "with": { "at": "s1/p2", "text": after } }]),
        );
        let own = session.review().unwrap().figures;
        let own: Vec<_> = own.iter().map(|own| (&own.before[..], own.after.as_deref())).collect();
        assert_eq!(own, expected, "{before} → {after}");
    }
    // 지운 문단에 있던 숫자도 없어진 것이다.
    let mut session = with(&["하나", "예산 30만 원", "끝"]);
    ask(
        &mut session,
        json!([{ "do": "para.delete", "with": { "from": "s1/p2", "to": "s1/p2" } }]),
    );
    assert_eq!(session.review().unwrap().figures[0].before, "30만원");
}

#[test]
fn 이어서_지운_글은_이웃까지_지워도_모두_되살아난다() {
    let delete = |at: &str| json!([{ "do": "para.delete", "with": { "from": at, "to": at } }]);
    let mut session = six();
    ask(&mut session, delete("s1/p3"));
    ask(&mut session, delete("s1/p3"));
    assert_eq!(
        told(&session.review().unwrap()),
        [row(SpotKind::Removed, "s1/p3", "셋\n넷", "")]
    );
    type_at(&mut session, "s1/p2@1", "!");
    assert_eq!(session.revert_all().unwrap().left, 0);
    assert_eq!(texts(&session), ["하나", "둘!", "셋", "넷", "다섯", "여섯"]);
    // 더한 문단에 매달려 있었고, 그 문단만 되돌린다.
    let mut session = six();
    ask(
        &mut session,
        json!([{ "do": "text.insert", "with": { "at": "s1/p2", "text": "\n새 줄" } }]),
    );
    ask(&mut session, delete("s1/p2"));
    let own = session.review().unwrap();
    assert_eq!(
        told(&own),
        [
            row(SpotKind::Removed, "s1/p2", "둘", ""),
            row(SpotKind::Added, "s1/p2", "", "새 줄")
        ]
    );
    session.revert(&own.spots[1].ids).unwrap();
    assert_eq!(texts(&session), ["하나", "셋", "넷", "다섯", "여섯"]);
    let own = session.review().unwrap();
    assert_eq!(told(&own), [row(SpotKind::Removed, "s1/p2", "둘", "")]);
    session.revert(&own.spots[0].ids).unwrap();
    assert_eq!(texts(&session), ["하나", "둘", "셋", "넷", "다섯", "여섯"]);
    // 사람이 이웃을 지워도 자리는 남는다.
    let mut session = six();
    ask(&mut session, delete("s1/p3"));
    session
        .run("para.delete", json!({ "from": "s1/p3", "to": "s1/p3" }))
        .unwrap();
    let own = session.review().unwrap();
    session.revert(&own.spots[0].ids).unwrap();
    assert_eq!(texts(&session), ["하나", "둘", "셋", "다섯", "여섯"]);
}

#[test]
fn 남은_옛_문단이_없어도_지운_글을_말하고_되살린다() {
    let mut session = with(&["예산 120억 원"]);
    ask(
        &mut session,
        json!([
            { "do": "text.insert", "with": { "at": "s1/p1", "text": "\n새 문단" } },
            { "do": "para.delete", "with": { "from": "s1/p1", "to": "s1/p1" } },
        ]),
    );
    let own = session.review().unwrap();
    assert_eq!(
        told(&own),
        [
            row(SpotKind::Removed, "s1/p1", "예산 120억 원", ""),
            row(SpotKind::Added, "s1/p1", "", "새 문단")
        ]
    );
    assert_eq!(own.figures[0].before, "120억원");
    let ids: Vec<_> = own.spots.iter().flat_map(|own| own.ids.clone()).collect();
    session.revert(&ids).unwrap();
    assert_eq!(texts(&session), ["예산 120억 원"]);
    // 바로 위에 똑같은 글이 있어도 지운 것은 지운 것이다.
    let mut session = with(&["하나", "예산 120억", "예산 120억", "넷"]);
    ask(
        &mut session,
        json!([{ "do": "para.delete", "with": { "from": "s1/p3", "to": "s1/p3" } }]),
    );
    let own = session.review().unwrap();
    assert_eq!((own.spots.len(), own.figures.len()), (1, 1));
}

#[test]
fn 모두_되돌려도_앞에서_수락한_것은_남는다() {
    let mut session = six();
    ask(
        &mut session,
        json!([
            { "do": "text.insert", "with": { "at": "s1/p2", "text": "!" } },
            { "do": "text.insert", "with": { "at": "s1/p4", "text": "?" } },
        ]),
    );
    let first = spots(&mut session)[0].ids.clone();
    session.accept(&first);
    ask(
        &mut session,
        json!([{ "do": "text.insert", "with": { "at": "s1/p6", "text": "#" } }]),
    );
    session.revert_all().unwrap();
    assert_eq!(texts(&session), ["하나", "둘!", "셋", "넷", "다섯", "여섯"]);
    assert!(session.review().is_none());
}

#[test]
fn 구역의_번호가_밀려도_그_구역의_용지를_되돌린다() {
    let left =
        |session: &Session| -> Vec<i32> { session.document().sections.iter().map(|own| own.page.left.0).collect() };
    let mut session = six();
    session.run("section.split", json!({ "at": "s1/p4@0" })).unwrap();
    session
        .run("page.setup", json!({ "at": "s2/p1", "set": { "left": "40pt" } }))
        .unwrap();
    session.start_here();
    let before = left(&session);
    ask(
        &mut session,
        json!([{ "do": "page.setup", "with": { "at": "s2/p1", "set": { "left": "5pt" } } }]),
    );
    ask(
        &mut session,
        json!([{ "do": "section.split", "with": { "at": "s1/p2@0" } }]),
    );
    let page = spots(&mut session)
        .into_iter()
        .find(|own| own.setting == Some("편집 용지"))
        .unwrap();
    assert_eq!(page.at, address("s3/p1"));
    session.revert(&page.ids).unwrap();
    assert_eq!(left(&session), [before[0], before[0], 4000]);
    // 한 부탁이 구역을 나누고 여백도 바꿨으면 둘 다 말한다. 나뉜 구역의 첫 문단이 고친 문단으로 보이지는 않는다.
    let mut session = six();
    ask(
        &mut session,
        json!([
            { "do": "section.split", "with": { "at": "s1/p4@0" } },
            { "do": "page.setup", "with": { "at": "s1/p1", "set": { "left": "5pt" } } },
        ]),
    );
    let own = spots(&mut session);
    let names: Vec<_> = own.iter().map(|own| (own.kind, own.setting, own.can_revert)).collect();
    assert_eq!(
        names,
        [
            (SpotKind::Setting, Some("구역"), false),
            (SpotKind::Setting, Some("편집 용지"), true)
        ]
    );
    // 되돌리지 못한 곳은 표시도 남는다.
    type_at(&mut session, "s1/p1@0", "글");
    let done = session.revert_all().unwrap();
    assert_eq!((done.done, done.left), (1, 1));
    assert_eq!(spots(&mut session).len(), 1);
}

#[test]
fn 따로_옮겨_와_나란히_놓인_문단은_저마다의_자리로_돌아간다() {
    let mut session = six();
    ask(
        &mut session,
        json!([
            { "do": "para.move", "with": { "from": "s1/p5", "to": "s1/p5", "before": "s1/p1" } },
            { "do": "para.move", "with": { "from": "s1/p4", "to": "s1/p4", "before": "s1/p1" } },
        ]),
    );
    assert_eq!(texts(&session), ["다섯", "넷", "하나", "둘", "셋", "여섯"]);
    // 다음 부탁이 앞에 문단을 끼워도 자리는 따라간다.
    ask(
        &mut session,
        json!([{ "do": "text.insert", "with": { "at": "s1/p3@0", "text": "새 줄\n" } }]),
    );
    let own = spots(&mut session);
    let moved: Vec<_> = own
        .iter()
        .filter(|own| own.kind == SpotKind::Moved)
        .flat_map(|own| own.ids.clone())
        .collect();
    assert_eq!(own.len(), 3);
    session.revert(&moved).unwrap();
    assert_eq!(texts(&session), ["새 줄", "하나", "둘", "셋", "넷", "다섯", "여섯"]);
}

#[test]
fn 넘어온_머리말을_사람이_고쳤어도_표와_머리말이_망가지지_않는다() {
    let mut session = workshop();
    session
        .run("page.header", json!({ "at": "s1/p5", "text": "머리말" }))
        .unwrap();
    session.start_here();
    let inside = |session: &Session, own: &str| {
        let own = address(own).resolve(session.document()).unwrap();
        session.document().paragraph(&own).unwrap().plain_text()
    };
    let place = |session: &Session| -> (String, String) {
        let every = session.document().every_paragraph();
        let every: Vec<_> = every
            .map(|(path, own)| {
                (
                    doocom_engine::Address::of(session.document(), &path).to_string(),
                    own.plain_text(),
                )
            })
            .collect();
        every.into_iter().find(|(at, _)| at.contains("/h1/")).unwrap()
    };
    ask(
        &mut session,
        json!([
            { "do": "para.delete", "with": { "from": "s1/p5", "to": "s1/p7", "objects": true } },
            { "do": "text.insert", "with": { "at": "s1/p4", "text": "표의 뒤" } },
        ]),
    );
    let (at, text) = place(&session);
    assert_eq!(text, "머리말");
    // 사람이 머리말의 글을 고친 뒤, 표가 놓인 문단만 되돌린다.
    session
        .run("text.insert", json!({ "at": at, "text": " 고침" }))
        .unwrap();
    let text_spot = spots(&mut session)
        .into_iter()
        .find(|own| own.kind == SpotKind::Text)
        .unwrap();
    session.revert(&text_spot.ids).unwrap();
    assert_eq!(inside(&session, "s1/p4/t1/r2c1/p1"), "성진");
    assert_eq!(place(&session).1, "머리말 고침");
    assert_eq!(session.document().sections[0].paragraphs[3].plain_text(), "");
}

#[test]
fn 바깥_글을_되돌려도_안의_표시는_남고_사람이_고친_숫자는_세지_않는다() {
    let mut session = workshop();
    session
        .run("text.insert", json!({ "at": "s1/p4@0", "text": "앞쪽 글" }))
        .unwrap();
    session
        .run("text.insert", json!({ "at": "s1/p4", "text": "뒤쪽 글" }))
        .unwrap();
    session
        .run("text.rewrite", json!({ "at": "s1/p4/t1/r3c2/p1", "text": "120억" }))
        .unwrap();
    session.start_here();
    let outside = session.marked_text(&address("s1/p4")).unwrap();
    assert_eq!(outside, "앞쪽 글⟦t1⟧뒤쪽 글");
    ask(
        &mut session,
        json!([
            { "do": "text.rewrite", "with": { "at": "s1/p4", "text": "아주 다른 말⟦t1⟧끝맺음" } },
            { "do": "text.insert", "with": { "at": "s1/p4/t1/r2c1/p1", "text": "!" } },
        ]),
    );
    session
        .run("text.rewrite", json!({ "at": "s1/p4/t1/r3c2/p1", "text": "150억" }))
        .unwrap();
    let own = session.review().unwrap();
    assert!(own.figures.is_empty(), "{:?}", own.figures);
    assert_eq!(own.spots.len(), 2);
    session.revert(&own.spots[0].ids).unwrap();
    assert_eq!(session.marked_text(&address("s1/p4")).unwrap(), outside);
    assert_eq!(
        told(&session.review().unwrap()),
        [row(SpotKind::Text, "s1/p4/t1/r2c1/p1", "성진", "성진!")]
    );
}

#[test]
fn 구역_설정을_넘겨받은_문단도_모양의_묶음에_든다() {
    let mut session = six();
    ask(
        &mut session,
        json!([
            { "do": "para.delete", "with": { "from": "s1/p1", "to": "s1/p1" } },
            { "do": "char.format", "with": { "from": "s1/p2", "to": "s1/p3", "set": { "bold": true } } },
        ]),
    );
    let own = spots(&mut session);
    let kinds: Vec<_> = own.iter().map(|own| (own.kind, own.count)).collect();
    assert_eq!(kinds, [(SpotKind::Removed, 1), (SpotKind::Look, 2)]);
}

#[test]
fn 서식이_그대로라는_말은_자리마다_견준_것이다() {
    // 굵은 말의 자리만 옮겼다.
    let mut session = with(&["하나", "굵은 보통 글"]);
    session
        .run(
            "char.format",
            json!({ "from": "s1/p2@0", "to": "s1/p2@2", "set": { "bold": true } }),
        )
        .unwrap();
    ask(
        &mut session,
        json!([{ "do": "text.rewrite", "with": { "at": "s1/p2", "text": "굵은 ⟦1⟧보통⟦/1⟧ 글." } }]),
    );
    assert!(!session.review().unwrap().looks_kept);
    let mut session = with(&["하나", "굵은 보통 글"]);
    session
        .run(
            "char.format",
            json!({ "from": "s1/p2@0", "to": "s1/p2@2", "set": { "bold": true } }),
        )
        .unwrap();
    ask(
        &mut session,
        json!([{ "do": "text.rewrite", "with": { "at": "s1/p2", "text": "굵은 보통의 글." } }]),
    );
    assert!(session.review().unwrap().looks_kept);
    // 줄을 더한 표에서 있던 칸의 글자를 키웠다.
    let rows =
        json!({ "do": "table.insert_rows", "with": { "table": "s1/p4/t1", "row": 3, "side": "below", "count": 1 } });
    let mut session = workshop();
    ask(&mut session, json!([rows]));
    assert!(session.review().unwrap().looks_kept);
    let mut session = workshop();
    let big = json!({ "do": "char.format", "with": { "from": "s1/p4/t1/r2c1/p1", "to": "s1/p4/t1/r2c1/p1", "set": { "size": "30pt" } } });
    ask(&mut session, json!([rows, big]));
    assert!(!session.review().unwrap().looks_kept);
}

#[test]
fn 표를_통째로_고친_곳은_달라진_글을_보인다() {
    let mut session = workshop();
    ask(
        &mut session,
        json!([
            { "do": "table.insert_rows", "with": { "table": "s1/p4/t1", "row": 3, "side": "below", "count": 1 } },
            { "do": "text.rewrite", "with": { "at": "s1/p4/t1/r2c1/p1", "text": "딴사람" } },
        ]),
    );
    assert_eq!(
        told(&session.review().unwrap()),
        [row(SpotKind::Rebuilt, "s1/p4", "성진", "딴사람")]
    );
    let mut session = workshop();
    ask(
        &mut session,
        json!([{ "do": "para.delete", "with": { "from": "s1/p4", "to": "s1/p4", "objects": true } }]),
    );
    assert!(spots(&mut session)[0].before.as_ref().unwrap().contains("성진"));
    // 글을 표로 바꾼 것은 숫자를 없앤 것이 아니다.
    let mut session = with(&["하나", "가, 10억", "나, 20억", "끝"]);
    ask(
        &mut session,
        json!([{ "do": "table.from_text", "with": { "from": "s1/p2", "to": "s1/p3", "separator": "," } }]),
    );
    assert_eq!(session.review().unwrap().figures.len(), 0);
}

#[test]
fn 숫자가_아주_많아도_표시를_곧_센다() {
    let cells = |row: usize| {
        (0..10)
            .map(|column| (row * 10 + column).to_string())
            .collect::<Vec<_>>()
    };
    let mut session = six();
    let text: Vec<Vec<String>> = (0..1000).map(cells).collect();
    session
        .run(
            "table.create",
            json!({ "at": "s1/p3", "rows": 1000, "columns": 10, "text": text }),
        )
        .unwrap();
    let table = spots_of_table(&session);
    session.start_here();
    ask(
        &mut session,
        json!([{ "do": "table.insert_rows", "with": { "table": table, "row": 500, "side": "below", "count": 1 } }]),
    );
    let start = std::time::Instant::now();
    assert_eq!(session.review().unwrap().figures.len(), 0);
    assert!(start.elapsed() < Duration::from_secs(3), "{:?}", start.elapsed());
}

fn spots_of_table(session: &Session) -> String {
    let (path, _) = session
        .document()
        .every_paragraph()
        .find(|(path, _)| !path.is_body())
        .unwrap();
    let own = doocom_engine::Address::of(session.document(), &path).to_string();
    own.rsplit_once("/r").unwrap().0.to_owned()
}

/// 부탁을 여러 번 이어 하고 모든 곳을 되돌려도 처음의 문서다. 앞의 부탁이 고친 문단을 다음 부탁이 또 고치고, 지우고, 옮긴다.
#[test]
fn 부탁을_이어_해도_모두_되돌리면_처음이다() {
    let number = |name: &str, usual: u64| {
        std::env::var(name)
            .ok()
            .and_then(|own| own.parse().ok())
            .unwrap_or(usual)
    };
    let (first, seeds) = (number("DOOCOM_REVIEW_FIRST", 0), number("DOOCOM_REVIEW_SEEDS", 300));
    let mut refused = 0;
    for seed in first..first + seeds {
        let mut dice = Dice(seed * 15_485_863 + 11);
        let mut session = workshop_with_fields();
        let before = session.document().clone();
        let mut done = vec![];
        for _ in 0..2 + dice.roll(2) {
            let mut errand = session.errand(None).unwrap();
            for _ in 0..=dice.roll(2) {
                let command = dice.pick(doocom_engine::commands());
                let places = Places::of(errand.session());
                let with = arguments(errand.session(), &places, &command.schema(), &mut dice);
                if errand.run(ops(json!([{ "do": command.id, "with": with }]))).is_ok() {
                    done.push(format!("{} {with}", command.id));
                }
            }
            done.push("다음 부탁".into());
            let fitted = errand.fit(session.twin()).unwrap();
            session.take(fitted, "두컴 AI의 편집").unwrap();
        }
        let every = spots(&mut session);
        if every.iter().any(|own| !own.can_revert) {
            continue;
        }
        let ids: Vec<_> = every.iter().flat_map(|own| own.ids.clone()).collect();
        let made = session.document().clone();
        // 짝이 깨질 만큼 얽혔으면 거절하고 그대로 둔다. 아주 드물어야 한다.
        if session.revert(&ids).is_err() {
            assert_eq!(*session.document(), made);
            refused += 1;
            continue;
        }
        same_as_before(&mut session, &before, &every, &format!("{seed}: {done:#?}"));
    }
    assert!(refused * 1000 <= seeds, "{refused}번 거절");
}

fn same_as_before(session: &mut Session, before: &doocom_model::document::Document, every: &[Spot], told_as: &str) {
    let plain = |own: &doocom_model::document::Document| -> Vec<String> {
        let own = own.every_paragraph();
        own.map(|(path, own)| format!("{path:?} {}", own.plain_text()))
            .collect()
    };
    let brief: Vec<_> = every
        .iter()
        .map(|own| format!("{:?} {} {:?} → {:?}", own.kind, own.at, own.before, own.after))
        .collect();
    let (now, then) = (plain(session.document()), plain(before));
    let different: Vec<_> = (0..now.len().max(then.len()))
        .filter(|at| now.get(*at) != then.get(*at))
        .collect();
    let shown = |own: &[String]| {
        different
            .iter()
            .take(4)
            .map(|at| own.get(*at).cloned())
            .collect::<Vec<_>>()
    };
    assert!(
        different.is_empty(),
        "{told_as}\n{brief:#?}\n지금 {:#?}\n처음 {:#?}",
        shown(&now),
        shown(&then)
    );
    let left = session.review().map(|own| told(&own));
    assert!(left.is_none(), "{told_as}\n{brief:#?}\n남은 것 {left:#?}");
    assert_eq!(rules::broken(session.document()), rules::broken(before), "{told_as}");
}

/// 아무 명령이나 시키고 모든 곳을 되돌리면 처음의 문서다. 나누고 옮기고 표를 고친 것까지다.
#[test]
fn 무엇을_시켜도_모두_되돌리면_처음이다() {
    let seeds = std::env::var("DOOCOM_REVIEW_SEEDS")
        .ok()
        .and_then(|own| own.parse().ok())
        .unwrap_or(400);
    let first = std::env::var("DOOCOM_REVIEW_FIRST")
        .ok()
        .and_then(|own| own.parse().ok())
        .unwrap_or(0);
    let mut most = 0;
    for seed in first..first + seeds {
        let mut dice = Dice(seed * 104_729 + 3);
        let mut session = workshop_with_fields();
        let before = session.document().clone();
        let mut errand = session.errand(None).unwrap();
        let mut done = vec![];
        for _ in 0..=dice.roll(3) {
            let command = dice.pick(doocom_engine::commands());
            let places = Places::of(errand.session());
            let with = arguments(errand.session(), &places, &command.schema(), &mut dice);
            if errand.run(ops(json!([{ "do": command.id, "with": with }]))).is_ok() {
                done.push(format!("{} {with}", command.id));
            }
        }
        let fitted = errand.fit(session.twin()).unwrap();
        session.take(fitted, "두컴 AI의 편집").unwrap();
        let every: Vec<_> = spots(&mut session);
        most = most.max(every.len());
        let ids: Vec<_> = every.iter().flat_map(|own| own.ids.clone()).collect();
        // 구역을 나누거나 이은 것은 곳마다 되돌리지 못한다고 말한다.
        if every.iter().any(|own| !own.can_revert) {
            continue;
        }
        session.revert(&ids).unwrap();
        same_as_before(&mut session, &before, &every, &format!("{seed}: {done:#?}"));
    }
    assert!(most > 2);
}

/// 문단 끝의 모양은 이어 칠 때만 쓰인다. 글자는 이미 그 모양이었으면 사람에게 보일 변화가 없다.
#[test]
fn 보이는_것이_같으면_표시하지_않는다() {
    let end = |own: String| {
        let text = "<hp:t>바사 아자차</hp:t></hp:run>";
        own.replace(text, &format!(r#"{text}<hp:run charPrIDRef="1"/>"#))
    };
    let mut session = Session::from_bytes(&patched(&workshop_bytes(&[]), end, &[]), fonts()).unwrap();
    let last = |session: &Session| {
        let own = &session.document().sections[0].paragraphs[1];
        own.shape_at(own.len())
    };
    let was = last(&session);
    let set = json!({ "bold": false, "size": "10pt" });
    ask(
        &mut session,
        json!([{ "do": "char.format", "with": { "from": "s1/p2", "to": "s1/p2", "set": set } }]),
    );
    assert_ne!(last(&session), was, "끝의 모양이 달라져야 시험이 된다");
    assert!(session.review().is_none());
}

#[test]
fn 글자마다_다르게_바뀐_것은_그렇다고_말한다() {
    let mut session = workshop();
    let set = |from: usize, to: usize, set: Value| json!({ "do": "char.format", "with": { "from": format!("s1/p2@{from}"), "to": format!("s1/p2@{to}"), "set": set } });
    ask(
        &mut session,
        json!([set(0, 1, json!({ "bold": true })), set(1, 2, json!({ "size": "20pt" }))]),
    );
    let look = session.review().unwrap().spots.remove(0).look.unwrap();
    assert!(look.mixed && look.char == json!({}), "{look:?}");
    // 일부만 바뀐 것은 하나로 말할 수 있다.
    let mut session = workshop();
    ask(&mut session, json!([set(0, 1, json!({ "bold": true }))]));
    let look = session.review().unwrap().spots.remove(0).look.unwrap();
    assert!(!look.mixed && look.char == json!({ "bold": true }), "{look:?}");
}

/// 종이 위의 표시는 보이는 쪽의 것만이고, 문서가 바뀌면 새로 센다.
#[test]
fn 보이는_쪽에_있는_고친_곳의_자리를_준다() {
    let mut session = workshop();
    ask(
        &mut session,
        json!([
            { "do": "text.rewrite", "with": { "at": "s1/p2", "text": "바사 새말 아자차" } },
            { "do": "text.replace", "with": { "find": { "text": "카타 " }, "replace": "" } },
            { "do": "char.format", "with": { "from": "s1/p7", "to": "s1/p7", "set": { "bold": true } } }
        ]),
    );
    let count = session.pages().iter().len();
    let all = session.review_marks(0..count);
    let told: Vec<_> = all
        .iter()
        .map(|own| (own.number, own.written.len(), own.cut.len(), own.lines.len()))
        .collect();
    // 새로 쓴 말 하나, 빠진 자리 하나, 모양이 바뀐 줄 하나
    assert_eq!(told, [(1, 1, 0, 0), (2, 0, 1, 0), (3, 0, 0, 1)], "{all:?}");
    assert!(all[0].written[0].width > 0.0 && all[1].cut[0].height > 0.0);
    // 줄의 가운데를 고쳤어도 그 줄이 어디서 시작하는지 안다. 번호를 글 위가 아니라 여백에 둘 수 있다.
    let place = |own: &doocom_engine::ReviewMark| {
        let line = own.line.unwrap();
        let at = own.written.first().or(own.cut.first()).unwrap();
        (
            line.x < at.x,
            line.page == at.page && line.top <= at.top + 1.0 && at.top < line.top + line.height,
        )
    };
    assert_eq!([place(&all[0]), place(&all[1])], [(true, true); 2], "{all:?}");
    // 첫 쪽만 보면 마지막 문단의 것은 없다.
    let first = session.review_marks(0..1);
    assert_eq!(first.iter().map(|own| own.number).collect::<Vec<_>>(), [1, 2]);
    // 확인하거나 되돌리면 걷힌다.
    session.accept(&[all[0].id]);
    assert_eq!(session.review_marks(0..count).len(), 2);
    session.undo();
    assert!(session.review_marks(0..count).is_empty());
}

#[test]
fn 표의_칸은_줄과_칸의_이름으로_말한다() {
    let mut session = with(&["앞", "뒤"]);
    session.run_all(ops(
        json!([{ "do": "table.create", "with": { "at": "s1/p2", "rows": 3, "columns": 3, "header": true, "text": [["구분", "1분기", "2분기"], ["설계", "완료", ""], ["개발", "", ""]] } }]),
    ), None).unwrap();
    ask(
        &mut session,
        json!([
            { "do": "text.insert", "with": { "at": "s1/p3/t1/r2c3/p1", "text": "진행" } },
            { "do": "text.insert", "with": { "at": "s1/p3/t1/r3c2/p1", "text": "예정" } },
        ]),
    );
    let names: Vec<_> = spots(&mut session).into_iter().map(|own| own.label).collect();
    assert_eq!(names, [Some("설계 · 2분기".into()), Some("개발 · 1분기".into())]);
}

/// 이름과 값의 칸이 번갈아 나오는 양식. 맨 위 줄의 값은 아래 칸의 이름이 아니다.
#[test]
fn 양식의_칸은_바로_앞의_이름으로_말한다() {
    let mut session = with(&["앞", "뒤"]);
    let table = json!([{ "do": "table.create", "with": { "at": "s1/p2", "rows": 2, "columns": 4, "text": [["성명", "홍길동", "생년월일", "1990"], ["주소", "", "전화", ""]] } }]);
    session.run_all(ops(table), None).unwrap();
    let fills = json!([
        { "do": "cell.format", "with": { "table": "s1/p3/t1", "cells": "r1c1:r2c1", "set": { "fill": "#EEEEEE" } } },
        { "do": "cell.format", "with": { "table": "s1/p3/t1", "cells": "r1c3:r2c3", "set": { "fill": "#EEEEEE" } } },
    ]);
    session.run_all(ops(fills), None).unwrap();
    ask(
        &mut session,
        json!([
            { "do": "text.insert", "with": { "at": "s1/p3/t1/r2c2/p1", "text": "대전" } },
            { "do": "text.insert", "with": { "at": "s1/p3/t1/r2c4/p1", "text": "010" } },
        ]),
    );
    let names: Vec<_> = spots(&mut session).into_iter().map(|own| own.label).collect();
    assert_eq!(names, [Some("주소".into()), Some("전화".into())]);
}

#[test]
fn 긴_글은_바뀐_곳부터_보인다() {
    let long = "가나다라마바사아자차 ".repeat(60);
    let mut session = with(&[&format!("{long}끝에 120억 원을 쓴다.")]);
    ask(
        &mut session,
        json!([{ "do": "text.rewrite", "with": { "at": "s1/p1", "text": format!("{long}끝에 12억 원을 쓴다.") } }]),
    );
    let own = spots(&mut session).remove(0);
    let (before, after) = (own.before.unwrap(), own.after.unwrap());
    assert!(
        before.starts_with('…') && before.ends_with("끝에 120억 원을 쓴다."),
        "{before}"
    );
    assert!(
        after.starts_with('…') && after.ends_with("끝에 12억 원을 쓴다."),
        "{after}"
    );
    assert!(before.chars().count() < 100);
}

/// AI가 이 명령들을 하고, 그 부탁만의 사실을 준다. `quietly`면 표시를 남기지 않는다.
fn ask_and_tell(session: &mut Session, own: Value, quietly: bool) -> Option<ReviewReport> {
    let mut errand = session.errand(None).unwrap();
    errand.run(ops(own)).unwrap();
    let fitted = errand.fit(session.twin()).unwrap();
    let fitted = if quietly { fitted.confirmed() } else { fitted };
    let report = fitted.report();
    session.take(fitted, "두컴 AI의 편집").unwrap();
    report
}

#[test]
fn 자동으로_또_고쳐도_확인하지_않은_곳은_남는다() {
    let mut session = with(&["예산은 120억 원이다", "비고"]);
    ask(
        &mut session,
        json!([{ "do": "text.rewrite", "with": { "at": "s1/p1", "text": "예산은 130억 원이다" } }]),
    );
    ask_and_tell(
        &mut session,
        json!([
            { "do": "text.rewrite", "with": { "at": "s1/p1", "text": "예산은 130억 원입니다" } },
            { "do": "text.rewrite", "with": { "at": "s1/p2", "text": "비고란" } },
        ]),
        true,
    );
    // 앞의 글은 아직 확인하지 않은 가장 앞의 것이다. 자동으로만 고친 둘째 문단은 표시가 없다.
    let own = session.review().unwrap();
    assert_eq!(
        told(&own),
        [row(
            SpotKind::Text,
            "s1/p1",
            "예산은 120억 원이다",
            "예산은 130억 원입니다"
        )]
    );
}

#[test]
fn 결과의_사실은_이번_부탁의_것만_말한다() {
    let mut session = with(&["예산은 120억 원이다", "비고"]);
    ask(
        &mut session,
        json!([{ "do": "text.rewrite", "with": { "at": "s1/p1", "text": "예산은 130억 원이다" } }]),
    );
    let second = json!([{ "do": "text.rewrite", "with": { "at": "s1/p2", "text": "비고란" } }]);
    let report = ask_and_tell(&mut session, second, false).unwrap();
    assert!(report.figures.is_empty(), "{:?}", report.figures);
    assert_eq!(report.spots.len(), 1);
    // 확인할 곳은 앞의 것까지 둘이다.
    assert_eq!(spots(&mut session).len(), 2);
}

#[test]
fn 이름_칸이_비었거나_길면_다음_것으로_부른다() {
    let mut session = with(&["앞", "뒤"]);
    let long = "스무 글자가 넘어서 이름으로 부르기에는 너무 긴 칸의 글";
    let table = json!([{ "do": "table.create", "with": { "at": "s1/p2", "rows": 2, "columns": 3, "header": true, "text": [["구분", "", "금액"], [long, "", ""]] } }]);
    session.run_all(ops(table), None).unwrap();
    let fill = json!([{ "do": "cell.format", "with": { "table": "s1/p3/t1", "cells": "r2c2", "set": { "fill": "#EEEEEE" } } }]);
    session.run_all(ops(fill), None).unwrap();
    ask(
        &mut session,
        json!([{ "do": "text.insert", "with": { "at": "s1/p3/t1/r2c3/p1", "text": "10" } }]),
    );
    assert_eq!(spots(&mut session)[0].label.as_deref(), Some("금액"));
}

#[test]
fn 틀이_바뀐_표도_종이_위에_표시가_있다() {
    let mut session = with(&["앞", "뒤"]);
    let table = json!([{ "do": "table.create", "with": { "at": "s1/p2", "rows": 2, "columns": 2, "text": [["가", "나"], ["다", "라"]] } }]);
    session.run_all(ops(table), None).unwrap();
    ask(
        &mut session,
        json!([{ "do": "table.insert_rows", "with": { "table": "s1/p3/t1", "row": 2, "side": "below", "count": 1 } }]),
    );
    assert_eq!(spots(&mut session).len(), 1);
    let marks = session.review_marks(0..1);
    assert_eq!(marks.len(), 1, "카드에는 번호가 있는데 종이에는 없다");
}

/// 숫자에 붙은 조사가 달라진 것은 숫자가 바뀐 것이 아니다.
#[test]
fn 숫자_뒤의_조사는_숫자가_아니다() {
    let mut session = with(&["2026년 7월부터 받았고 3일만에 5명도 왔다. 모두 120만원과 3억원이다."]);
    let new = "2026년 7월에 받았고 3일 뒤 5명이 왔다. 모두 120만원, 3억원이다.";
    ask(
        &mut session,
        json!([{ "do": "text.rewrite", "with": { "at": "s1/p1", "text": new } }]),
    );
    let own = session.review().unwrap().figures;
    assert!(own.is_empty(), "{own:?}");
    // 진짜로 바뀐 것은 여전히 말한다.
    let new = "2026년 8월에 받았고 3일 뒤 5명이 왔다. 모두 120만원, 3억원이다.";
    ask(
        &mut session,
        json!([{ "do": "text.rewrite", "with": { "at": "s1/p1", "text": new } }]),
    );
    let own = session.review().unwrap().figures;
    assert_eq!(
        (&own[0].before[..], own[0].after.as_deref(), own.len()),
        ("7월", Some("8월"), 1)
    );
}

/// 앞의 글을 뒤의 글로 고쳤을 때 말하는 숫자들
fn figures(before: &str, after: &str) -> Vec<(String, Option<String>)> {
    let mut session = with(&[before]);
    ask(
        &mut session,
        json!([{ "do": "text.rewrite", "with": { "at": "s1/p1", "text": after } }]),
    );
    let own = session.review().map(|own| own.figures).unwrap_or_default();
    own.into_iter().map(|own| (own.before, own.after)).collect()
}

#[test]
fn 값이나_단위가_바뀐_숫자를_놓치지_않는다() {
    for (before, after, was, now) in [
        ("모두 1,240건이다", "모두 1,24건이다", "1,240건", "1"),
        (
            "1,234,567원과 12.5%",
            "1,234,568원과 12.5%",
            "1,234,567원",
            "1,234,568원",
        ),
        ("모두 3만 명이 왔다", "모두 3만 5천 명이 왔다", "3만명", "3만5천명"),
        ("10여만 명이 왔다", "10여억 명이 왔다", "10여만명", "10여억명"),
        ("신청은 100만 명이다", "신청은 100만 건이다", "100만명", "100만건"),
        ("거리는 5 km이다", "거리는 5 m이다", "5km", "5m"),
        (
            "예산은 3억 2천만 원이다",
            "예산은 3억 3천만 원이다",
            "3억2천만원",
            "3억3천만원",
        ),
        ("3억 4.5억을 견준다", "3억 4.6억을 견준다", "4.5억", "4.6억"),
    ] {
        let own = figures(before, after);
        assert_eq!(own, [(was.to_owned(), Some(now.to_owned()))], "{before} → {after}");
    }
}

/// 값의 수는 그대로라 하나씩 세서는 모른다.
#[test]
fn 조사가_달라져도_서로_바뀐_값을_말한다() {
    let own = figures("서울 30건, 부산 20건", "서울은 20건이고 부산은 30건입니다.");
    assert_eq!(own.len(), 2, "{own:?}");
    assert!(own.contains(&("30건".into(), Some("20건".into()))));
    // 값의 차례는 그대로인데 이름이 자리를 바꿨다.
    let own = figures("서울 30건, 부산 40건", "부산은 30건, 서울은 40건입니다.");
    assert_eq!(own.len(), 2, "{own:?}");
    assert!(figures("서울 30건, 부산 20건", "서울은 30건이고 부산은 20건입니다.").is_empty());
}

#[test]
fn 띄어쓰기와_조사만_달라진_숫자는_바뀐_것이_아니다() {
    for (before, after) in [
        ("모두 20 명이 왔다", "모두 20명이 왔다"),
        ("3천 명과 5 개월", "3천명과 5개월"),
        ("3 시간 동안 5 km를 갔다", "3시간 동안 5km를 갔다"),
        ("예산 100만도 충분하다", "예산 100만이면 충분하다"),
        ("1부터 10까지 센다", "1에서 10까지 센다"),
        ("3 시작과 3 조직과 2 개발", "3 처음과 3 단체와 2 연구"),
        ("120 억 원을 썼다", "120억원을 썼다"),
        ("3억 4억을 비교한다", "3억, 4억을 견준다"),
        // 쉼표로 늘어놓은 것은 숫자 하나가 아니다.
        ("수는 1,3,5 양수로 한다", "수는 1, 3, 5 양수로 한다"),
        ("2010,2011년", "2010, 2011년"),
        // 사이에 하나를 더해도 있던 것은 그대로다.
        ("수는 1,3,5", "수는 1,3,4,5"),
        ("수는 1, 3, 5", "수는 1, 3, 4, 5"),
    ] {
        let own = figures(before, after);
        assert!(own.is_empty(), "{before} → {after}: {own:?}");
    }
}

/// 넣으면서 미리 센 것은 넣은 뒤에 새로 센 것과 같다.
#[test]
fn 미리_센_곳과_새로_센_곳이_같다() {
    let mut session = six();
    let edits = [
        json!([{ "do": "text.rewrite", "with": { "at": "s1/p2", "text": "둘 새말" } }]),
        json!([{ "do": "para.delete", "with": { "from": "s1/p4", "to": "s1/p4" } }]),
    ];
    for (own, quietly) in edits.into_iter().zip([false, true]) {
        // 사람이 그사이 앞에 글을 넣어도, 말없이 넣어도 같다.
        let mut errand = session.errand(None).unwrap();
        errand.run(ops(own)).unwrap();
        type_at(&mut session, "s1/p1@0", "앞");
        let fitted = errand.fit(session.twin()).unwrap();
        session
            .take(if quietly { fitted.confirmed() } else { fitted }, "두컴 AI의 편집")
            .unwrap();
        let fresh = session.twin().review();
        assert_eq!(format!("{:?}", session.review()), format!("{fresh:?}"));
        assert_eq!(fresh.unwrap().spots.len(), 1);
    }
    // 처음부터 말없이 넣었으면 남은 곳이 없다.
    let mut session = six();
    ask_and_tell(
        &mut session,
        json!([{ "do": "text.rewrite", "with": { "at": "s1/p2", "text": "새말" } }]),
        true,
    );
    assert!(session.review().is_none() && session.twin().review().is_none());
}

/// 맞춘 뒤에 앞의 고침을 확인했으면 다시 맞춘다. 그대로 넣으면 되돌릴 때 확인한 것까지 사라진다.
#[test]
fn 맞춘_뒤에_확인했으면_다시_맞춘다() {
    let mut session = with(&["가", "나"]);
    ask(
        &mut session,
        json!([{ "do": "text.rewrite", "with": { "at": "s1/p1", "text": "첫 고침" } }]),
    );
    let mut errand = session.errand(None).unwrap();
    errand
        .run(ops(
            json!([{ "do": "text.rewrite", "with": { "at": "s1/p1", "text": "둘째 고침" } }]),
        ))
        .unwrap();
    let fitted = errand.fit(session.twin()).unwrap();
    session.accept_all();
    assert!(session.take(fitted, "두컴 AI의 편집").is_err());
    let fitted = errand.fit(session.twin()).unwrap();
    session.take(fitted, "두컴 AI의 편집").unwrap();
    session.revert_all().unwrap();
    assert!(texts(&session)[0].ends_with("첫 고침"), "{:?}", texts(&session));
}
