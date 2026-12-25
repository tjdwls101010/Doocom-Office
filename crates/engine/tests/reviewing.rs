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
            vec![("120억", Some("12억"))],
        ),
        ("사업비는 1,200만 원이다", "총사업비는 1,200만 원입니다", vec![]),
        ("3월 5일까지 20명", "20명, 3월 5일까지", vec![]),
        ("3월 5일까지 20명", "3월 말까지 20명", vec![("5일", None)]),
        ("목표", "목표 30%", vec![]),
        ("증감 △3.5%p, 12-25", "증감 3.5%p, 12-25", vec![("△3.5%", Some("3.5%"))]),
        ("5개와 5개", "5개", vec![("5개", None)]),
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
    assert_eq!(session.review().unwrap().figures[0].before, "30만");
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
        let plain = |own: &doocom_model::document::Document| -> Vec<String> {
            let own = own.every_paragraph();
            own.map(|(path, own)| format!("{path:?} {}", own.plain_text()))
                .collect()
        };
        let brief: Vec<_> = every
            .iter()
            .map(|own| format!("{:?} {} {:?} → {:?}", own.kind, own.at, own.before, own.after))
            .collect();
        let (now, then) = (plain(session.document()), plain(&before));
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
            "{seed}: {done:#?}\n{brief:#?}\n지금 {:#?}\n처음 {:#?}",
            shown(&now),
            shown(&then)
        );
        let left = session.review().map(|own| told(&own));
        assert!(left.is_none(), "{seed}: {done:#?}\n{brief:#?}\n남은 것 {left:#?}");
        assert_eq!(
            rules::broken(session.document()),
            rules::broken(&before),
            "{seed}: {done:#?}"
        );
    }
    assert!(most > 2);
}
