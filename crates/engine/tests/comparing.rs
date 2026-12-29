//! 지금 문서를 지난 때와 견주고, 한 곳씩 되돌린다. 기대값은 손으로 적은 것과, 고치기 전의 문서다.

#![allow(clippy::unwrap_used)]

mod common;

use common::{arguments::*, *};
use doocom_engine::{FileFormat, Operation, Past, Session, Spot, SpotKind};
use doocom_model::{document::Document, position::Position};
use serde_json::{Value, json};
use std::{collections::HashSet, time::Duration};

fn with(own: &[&str]) -> Session {
    let own: Vec<String> = own.iter().map(|own| format!("<hp:t>{own}</hp:t>")).collect();
    let own: Vec<(&str, &[(usize, i32)])> = own.iter().map(|own| (&own[..], &[][..])).collect();
    Session::from_bytes(&hwpx(&own), fonts()).unwrap()
}

/// 처음의 문서와 견준다.
fn six() -> Session {
    let mut session = with(&["하나", "둘", "셋", "넷", "다섯", "여섯"]);
    assert!(session.compare_with_past(Past::Step(0)));
    session
}

fn run(session: &mut Session, id: &str, params: Value) {
    session
        .run(id, params.clone())
        .unwrap_or_else(|error| panic!("{id} {params}: {error}"));
}

/// 이 문단의 끝에 이어 쓴다.
fn write(session: &mut Session, at: &str, text: &str) {
    let path = address(at).resolve(session.document()).unwrap();
    let offset = session.document().paragraph(&path).unwrap().len();
    session.move_to(Position { path, offset }, false);
    session.type_text(text, Duration::ZERO).unwrap();
}

fn ask(session: &mut Session, own: Value) {
    let ops: Vec<Operation> = serde_json::from_value(own).unwrap();
    let mut errand = session.errand(None).unwrap();
    errand.run(ops).unwrap();
    let fitted = errand.fit(session.twin()).unwrap();
    session.take(fitted, "두컴 AI의 편집").unwrap();
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let letters = |three: &[u8]| -> String {
        let all = three.iter().fold(0u32, |all, byte| all << 8 | u32::from(*byte)) << (8 * (3 - three.len()));
        (0..4)
            .map(|at| {
                if at <= three.len() {
                    LETTERS[(all >> (18 - 6 * at) & 63) as usize] as char
                } else {
                    '='
                }
            })
            .collect()
    };
    bytes.chunks(3).map(letters).collect()
}

fn spots(session: &mut Session) -> Vec<Spot> {
    session.comparison().unwrap().spots
}

/// (갈래, 주소, 앞의 글, 지금 글)
fn told(session: &mut Session) -> Vec<(SpotKind, String, String, String)> {
    let text = |own: Option<String>| own.unwrap_or_default();
    let own = spots(session).into_iter();
    own.map(|own| (own.kind, own.at.to_string(), text(own.before), text(own.after)))
        .collect()
}

fn row(kind: SpotKind, at: &str, before: &str, after: &str) -> (SpotKind, String, String, String) {
    (kind, at.into(), before.into(), after.into())
}

/// 한 곳씩 되돌린다. `back`이면 뒤에서부터다. 되돌릴 때마다 다시 센다. 얽혀서 거절했으면 문서가 그대로인지 보고 거짓을 준다.
fn undo_each(session: &mut Session, back: bool, told_as: &str) -> bool {
    let mut left = spots(session);
    let mut turns = 0;
    while !left.is_empty() {
        let own = if back { left.last() } else { left.first() }.unwrap();
        let shown = format!("{:?} {} {:?} → {:?}", own.kind, own.at, own.before, own.after);
        let now = session.document().clone();
        let Ok(done) = session.revert_compared(&own.ids) else {
            assert_eq!(*session.document(), now, "{told_as}\n{shown}");
            return false;
        };
        assert_eq!(done.left, 0, "{told_as}\n{shown}");
        left = spots(session);
        turns += 1;
        assert!(turns < 200, "{told_as}\n{shown}: 끝나지 않는다. {left:#?}");
    }
    true
}

/// 문단마다의 글과, 거기 놓인 것들의 자리
fn plain(own: &Document) -> Vec<String> {
    own.every_paragraph()
        .map(|(path, own)| {
            // 한 단은 적지 않은 것과 같다. 그것 때문에 밀린 자리도 세지 않는다.
            let is_nothing = |own: &doocom_model::paragraph::Control| matches!(&own.setting, Some(doocom_model::paragraph::Setting::Columns(own)) if own.count == 1);
            let all = own.controls().filter(|(_, own)| !is_nothing(own)).enumerate();
            let letters = |at: usize| own.units()[..at].iter().filter(|own| **own != doocom_model::paragraph::OBJECT).count();
            let things: Vec<_> = all.map(|(nth, (at, own))| (nth, letters(at), own.kind)).collect();
            format!("{path:?} {} {things:?}", own.plain_text())
        })
        .collect()
}

#[test]
fn 바꾸고_더하고_없애고_모양을_바꾼_곳을_모두_찾고_나머지는_세지_않는다() {
    let mut session = six();
    assert!(spots(&mut session).is_empty());
    let before = session.document().clone();
    write(&mut session, "s1/p2", " 고침");
    write(&mut session, "s1/p3", "\n새 줄");
    run(&mut session, "para.delete", json!({ "from": "s1/p6", "to": "s1/p6" }));
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p6", "to": "s1/p6", "set": { "bold": true } }),
    );
    assert_eq!(
        told(&mut session),
        [
            row(SpotKind::Text, "s1/p2", "둘", "둘 고침"),
            row(SpotKind::Added, "s1/p4", "", "새 줄"),
            row(SpotKind::Removed, "s1/p6", "다섯", ""),
            row(SpotKind::Look, "s1/p6", "", "여섯"),
        ]
    );
    // 한 곳만 되돌리면 나머지는 그대로다. 되돌린 것도 되돌릴 수 있다.
    let every = spots(&mut session);
    assert_eq!(session.revert_compared(&every[2].ids).unwrap().done, 1);
    assert_eq!(told(&mut session).len(), 3);
    assert_eq!(session.undo_name(), Some("한 곳 되돌리기"));
    session.undo();
    assert_eq!(told(&mut session).len(), 4);
    assert!(undo_each(&mut session, false, ""));
    assert_eq!(plain(session.document()), plain(&before));
}

#[test]
fn 옮긴_문단은_옮겼다고_말하고_제자리로_돌아간다() {
    let mut session = six();
    let before = session.document().clone();
    run(
        &mut session,
        "para.move",
        json!({ "from": "s1/p2", "to": "s1/p3", "before": "s1/p6" }),
    );
    assert_eq!(texts(&session), ["하나", "넷", "다섯", "둘", "셋", "여섯"]);
    // 함께 옮긴 둘은 한 곳이다.
    let own = told(&mut session);
    assert_eq!(own.len(), 1, "{own:?}");
    assert_eq!(own[0].0, SpotKind::Moved);
    let ids = spots(&mut session)[0].ids.clone();
    assert_eq!(session.revert_compared(&ids).unwrap().done, 2);
    assert_eq!(plain(session.document()), plain(&before));
    // 여러 번 옮겨 뒤섞어도 하나씩 돌아온다.
    for back in [false, true] {
        for (from, to) in [("s1/p6", "s1/p1"), ("s1/p2", "s1/p5"), ("s1/p3", "s1/p1")] {
            run(
                &mut session,
                "para.move",
                json!({ "from": from, "to": from, "before": to }),
            );
        }
        assert_ne!(plain(session.document()), plain(&before));
        let own = told(&mut session);
        assert!(own.iter().all(|own| own.0 == SpotKind::Moved), "{own:?}");
        assert!(undo_each(&mut session, back, "옮기기"));
        assert_eq!(plain(session.document()), plain(&before));
    }
}

#[test]
fn 표의_줄과_구역과_빈_문서에서_시작한_것도_센다() {
    // 표에 줄을 더하면 표가 한 곳이다.
    let mut session = workshop();
    let before = session.document().clone();
    session.compare_with_past(Past::Step(0));
    let table = session
        .document()
        .every_paragraph()
        .find(|(path, _)| !path.is_body())
        .map(|(path, _)| doocom_engine::Address::of(session.document(), &path).to_string())
        .unwrap();
    let table = table.rsplit_once("/r").unwrap().0.to_owned();
    run(
        &mut session,
        "table.insert_rows",
        json!({ "table": table, "row": 1, "side": "below" }),
    );
    let own = told(&mut session);
    assert_eq!(own.iter().map(|own| own.0).collect::<Vec<_>>(), [SpotKind::Rebuilt]);
    assert!(undo_each(&mut session, false, "줄"));
    assert_eq!(plain(session.document()), plain(&before));
    // 구역을 나눈 것은 말하되 따로 되돌리지 못한다.
    let mut session = six();
    run(&mut session, "section.split", json!({ "at": "s1/p4" }));
    let own = spots(&mut session);
    let sections = own.iter().find(|own| own.setting.is_some()).unwrap();
    assert!(!sections.can_revert, "{own:#?}");
    // 빈 문서에서 시작해도 새 문서 하나로 묶지 않는다.
    let mut session = Session::new(FileFormat::Hwpx, fonts());
    session.compare_with_past(Past::Step(0));
    write(&mut session, "s1/p1", "첫 줄\n둘째 줄");
    let own = spots(&mut session);
    assert!(own.iter().all(|own| own.kind != SpotKind::Begun), "{own:#?}");
    let after: Vec<_> = own.iter().filter_map(|own| own.after.clone()).collect();
    assert_eq!(after.join("\n"), "첫 줄\n둘째 줄");
}

/// 사람이 고치고, AI가 다른 곳을 고치고, 사람의 것을 견주어 되돌렸다. AI의 것을 모두 되돌려도 그것만 돌아간다.
#[test]
fn 견주어_되돌린_것은_두컴_ai의_고침이_아니다() {
    let mut session = six();
    write(&mut session, "s1/p1", " 사람");
    write(&mut session, "s1/p2", " 사람");
    ask(
        &mut session,
        json!([{ "do": "text.rewrite", "with": { "at": "s1/p5", "text": "AI의 글" } }]),
    );
    let review = session.review().unwrap();
    assert_eq!((review.spots.len(), spots(&mut session).len()), (1, 3));
    let first = spots(&mut session)[0].ids.clone();
    session.revert_compared(&first).unwrap();
    assert_eq!(session.review().unwrap().spots.len(), 1);
    session.revert_all().unwrap();
    assert_eq!(texts(&session), ["하나", "둘 사람", "셋", "넷", "다섯", "여섯"]);
    // 견주는 것은 되돌리기 기록에 들지 않고, 끝내면 AI의 표시도 그대로다.
    let steps = session.history().len();
    session.end_comparing();
    assert!(session.comparison().is_none() && session.comparison_marks(0..1).is_empty());
    assert_eq!(session.history().len(), steps);
}

/// 다른 곳을 고치고 문단을 끼워도 같은 곳은 같은 이름표다. 아니면 펼쳐 둔 줄이 닫힌다.
#[test]
fn 다른_곳을_고쳐도_이름표가_그대로다() {
    let mut session = six();
    write(&mut session, "s1/p2", " 고침");
    write(&mut session, "s1/p4", "\n새 줄\n또 새 줄");
    run(&mut session, "para.delete", json!({ "from": "s1/p8", "to": "s1/p8" }));
    let ids = |session: &mut Session| -> Vec<Vec<u64>> { spots(session).into_iter().map(|own| own.ids).collect() };
    let before = ids(&mut session);
    assert_eq!(before.len(), 3);
    write(&mut session, "s1/p1", "\n끼운 줄");
    let after = ids(&mut session);
    assert_eq!(after.len(), 4);
    assert_eq!(after[1..], before);
    // 같은 곳을 더 고쳐도 그 곳이다.
    write(&mut session, "s1/p3", " 더");
    assert_eq!(ids(&mut session), after);
    let every: HashSet<u64> = after.iter().flatten().copied().collect();
    assert_eq!(every.len(), after.iter().flatten().count());
    // 센 뒤에 문서가 달라졌어도 그 곳을 되돌린다.
    write(&mut session, "s1/p1", "!");
    session.revert_compared(&before[0]).unwrap();
    assert_eq!(texts(&session)[..4], ["하나!", "끼운 줄", "둘", "셋"]);
}

/// 구역의 설정은 첫 문단에 산다. 첫 문단을 없애고 다른 문단을 앞에 두었어도 한 곳씩 되돌아간다.
#[test]
fn 첫_문단이_바뀌었어도_한_곳씩_되돌린다() {
    for back in [false, true] {
        let mut session = six();
        let before = session.document().clone();
        run(&mut session, "para.delete", json!({ "from": "s1/p1", "to": "s1/p1" }));
        run(
            &mut session,
            "text.insert",
            json!({ "at": "s1/p1@0", "text": "새 제목이다\n그 아래 줄도 있다\n" }),
        );
        run(
            &mut session,
            "table.create",
            json!({ "at": "s1/p1", "rows": 9, "columns": 9 }),
        );
        assert!(spots(&mut session).len() > 1, "{:?}", told(&mut session));
        assert!(undo_each(&mut session, back, "첫 문단"));
        assert_eq!(plain(session.document()), plain(&before));
        assert_eq!(rules::broken(session.document()), rules::broken(&before));
    }
}

/// 누름틀의 처음과 끝이 다른 문단에 있으면 한쪽만 되돌릴 수 없다. 함께 되돌린다.
#[test]
fn 짝이_걸린_두_문단은_함께_되돌린다() {
    let mut session = workshop_with_fields();
    let before = session.document().clone();
    session.compare_with_past(Past::Step(0));
    run(&mut session, "field.remove", json!({ "field": { "at": "s1/p8@24" } }));
    let every = spots(&mut session);
    assert_eq!(every.len(), 2, "{every:#?}");
    let done = session.revert_compared(&every[0].ids).unwrap();
    assert_eq!((done.done, done.left), (2, 0));
    assert!(spots(&mut session).is_empty());
    assert_eq!(rules::broken(session.document()), rules::broken(&before));
}

/// 저장한 뒤 되돌리고 다르게 고치면, 저장한 문서의 모양 번호와 지금의 번호가 같은 수로 다른 모양을 가리킨다.
#[test]
fn 되돌린_뒤_다르게_고친_모양도_찾는다() {
    for (command, first, second) in [
        ("char.format", json!({ "bold": true }), json!({ "size": "31pt" })),
        ("char.format", json!({ "font": "바탕" }), json!({ "font": "굴림" })),
        (
            "para.format",
            json!({ "alignment": "center" }),
            json!({ "alignment": "right" }),
        ),
        (
            "para.format",
            json!({ "tabs": { "stops": [{ "position": "30mm" }] } }),
            json!({ "tabs": { "stops": [{ "position": "50mm" }] } }),
        ),
    ] {
        let folder = tempfile::tempdir().unwrap();
        let mut session = six();
        let set = |set: &Value| json!({ "from": "s1/p2", "to": "s1/p2", "set": set });
        run(&mut session, command, set(&first));
        session.save_as(&folder.path().join("a.hwpx"), false, true).unwrap();
        let saved = session.document().clone();
        session.undo();
        run(&mut session, command, set(&second));
        assert!(session.compare_with_past(Past::Saved));
        let own = told(&mut session);
        assert_eq!(
            own.iter().map(|own| own.0).collect::<Vec<_>>(),
            [SpotKind::Look],
            "{first} {second}"
        );
        // 되돌리면 저장한 때의 모양이다.
        assert!(undo_each(&mut session, false, ""));
        let look = |own: &Document| {
            let text = &own.sections[0].paragraphs[1];
            let (char, para) = (
                own.styles.char_shape(text.shape_at(0)).unwrap(),
                own.styles.para_shape(text.para_shape).unwrap(),
            );
            format!(
                "{} {:?} {:?} {:?} {:?}",
                char.bold,
                char.size,
                own.styles.fonts.0[0].get(usize::from(char.font.0[0])),
                para.alignment,
                own.styles.tab_stops(para.tab_stops).cloned().unwrap_or_default()
            )
        };
        assert_eq!(look(session.document()), look(&saved));
    }
}

/// 그림을 넣고 저장한 뒤 되돌리면 그림의 목록도 줄어, 다음에 넣은 그림이 같은 번호를 받는다.
#[test]
fn 되돌린_뒤_넣은_다른_그림도_찾는다() {
    let put = |tail: &[u8]| {
        let own = [&PNG[..], tail].concat();
        json!({ "at": "s1/p2", "data": base64(&own), "width": "20mm", "as_character": true })
    };
    let saved = |then: &dyn Fn(&mut Session)| {
        let folder = tempfile::tempdir().unwrap();
        let mut session = six();
        run(&mut session, "picture.insert", put(b"A"));
        session.save_as(&folder.path().join("a.hwpx"), false, true).unwrap();
        session.undo();
        then(&mut session);
        session.compare_with_past(Past::Saved);
        session
    };
    // 다른 그림이 같은 자리에 있다.
    let mut session = saved(&|session| run(session, "picture.insert", put(b"B")));
    assert_eq!(spots(&mut session).len(), 1);
    // 같은 그림이면 바뀐 것이 없다.
    let mut session = saved(&|session| run(session, "picture.insert", put(b"A")));
    assert_eq!(told(&mut session), []);
    // 글만 고쳤으면 되돌릴 때 그림도 돌아오고, 저장하고 열어도 있다.
    let mut session = saved(&|session| write(session, "s1/p2", "!"));
    assert!(undo_each(&mut session, false, ""));
    let bytes = session.to_bytes().unwrap().0;
    let mut again = Session::from_bytes(&bytes, fonts()).unwrap();
    let at = again.document().sections[0].paragraphs[1].controls().count();
    assert_eq!(
        (at, again.pictures_in(&"s1/p2/o1".to_owned().try_into().unwrap())),
        (1, (1, None))
    );
    // 그림이 든 채로 저장한 것은 번호만 달라질 뿐 바뀐 것이 아니다.
    let mut session = six();
    run(&mut session, "picture.insert", put(b"A"));
    let folder = tempfile::tempdir().unwrap();
    session.save_as(&folder.path().join("a.hwpx"), false, true).unwrap();
    write(&mut session, "s1/p5", "!");
    let before = session.history()[1].id;
    for past in [Past::Saved, Past::Step(before)] {
        session.compare_with_past(past);
        assert_eq!(told(&mut session).len(), 1, "{past:?}");
    }
}

/// 책갈피와 누름틀은 글에 달린 것이다. 나눈 문단을 한 조각씩 되돌려도 원래 자리에 하나만 있다.
#[test]
fn 나눈_문단의_책갈피는_제자리로_돌아온다() {
    for back in [false, true] {
        for at in [4, 14, 19, 22] {
            let mut session = workshop_with_fields();
            let before = plain(session.document());
            session.compare_with_past(Past::Step(0));
            run(
                &mut session,
                "text.insert",
                json!({ "at": format!("s1/p8@{at}"), "text": "\n" }),
            );
            run(
                &mut session,
                "text.insert",
                json!({ "at": "s1/p9@0", "text": "아주 다른 문단이 끼었다\n" }),
            );
            assert!(undo_each(&mut session, back, "나누기"), "{at} {back}");
            assert_eq!(plain(session.document()), before, "{at} {back}");
        }
    }
}

#[test]
fn 번호의_모양과_스타일의_이름도_찾고_되돌린다() {
    let mut session = six();
    run(&mut session, "list.number", json!({ "from": "s1/p2", "to": "s1/p3" }));
    let step = session.history()[1].id;
    run(
        &mut session,
        "list.number",
        json!({ "from": "s1/p2", "to": "s1/p3", "start": 5 }),
    );
    session.compare_with_past(Past::Step(step));
    let own = spots(&mut session);
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].look.as_ref().unwrap().object, ["번호 모양"]);
    // 이름만 바꾼 스타일은 이름이 돌아오고, 문단도 그 스타일이다.
    let mut session = workshop();
    session.compare_with_past(Past::Step(0));
    let names = |session: &Session| -> Vec<String> {
        session
            .document()
            .styles
            .named
            .iter()
            .map(|own| own.name.clone())
            .collect()
    };
    let before = names(&session);
    run(
        &mut session,
        "style.edit",
        json!({ "style": before[0], "name": "새 이름" }),
    );
    assert!(undo_each(&mut session, false, ""));
    assert_eq!(names(&session), before);
}

/// 새 문단 앞에 새 문단을 더 끼워도 이름표가 옆으로 옮겨 가지 않는다. 옮겨 가면 고르지 않은 문단이 지워진다.
#[test]
fn 새_문단의_이름표는_그_문단을_따라간다() {
    let mut session = six();
    write(&mut session, "s1/p2", "\n가을 문단");
    let ids = spots(&mut session)[0].ids.clone();
    write(&mut session, "s1/p2", "\n봄 여름");
    assert_eq!(session.revert_compared(&ids).unwrap().done, 1);
    assert_eq!(texts(&session)[..4], ["하나", "둘", "봄 여름", "셋"]);
}

/// 모든 문단의 말을 바꾸고 한 문단을 끼워도 곳마다 센다.
#[test]
fn 수백_문단이_잇달아_바뀌어도_곳마다_센다() {
    let own: Vec<String> = (0..650)
        .map(|own| format!("{own}번째 사업의 이름과 {}원의 예산", own * 37))
        .collect();
    let mut session = with(&own.iter().map(|own| &own[..]).collect::<Vec<_>>());
    session.compare_with_past(Past::Step(0));
    run(
        &mut session,
        "text.replace",
        json!({ "find": { "text": "사업" }, "replace": "과제" }),
    );
    assert_eq!(spots(&mut session).len(), 650);
    for at in [1, 300, 500] {
        run(
            &mut session,
            "text.insert",
            json!({ "at": format!("s1/p{at}@0"), "text": "아주 다른 새 글이다\n" }),
        );
    }
    let start = std::time::Instant::now();
    let kinds: Vec<_> = spots(&mut session).iter().map(|own| own.kind).collect();
    let count = |kind| kinds.iter().filter(|own| **own == kind).count();
    assert_eq!(
        (count(SpotKind::Text), count(SpotKind::Added), kinds.len()),
        (650, 3, 653)
    );
    println!("{:?}", start.elapsed());
}

#[test]
fn 저장한_때와_견준다() {
    let mut session = six();
    assert!(!session.compare_with_past(Past::Saved), "저장한 적이 없다");
    assert!(session.comparison().is_some(), "앞서 견주던 것은 남는다");
    let folder = tempfile::tempdir().unwrap();
    write(&mut session, "s1/p1", " 저장 전");
    session.save_as(&folder.path().join("a.hwpx"), false, true).unwrap();
    write(&mut session, "s1/p2", " 저장 뒤");
    assert!(session.compare_with_past(Past::Saved));
    assert_eq!(told(&mut session), [row(SpotKind::Text, "s1/p2", "둘", "둘 저장 뒤")]);
    let marks = session.comparison_marks(0..1);
    assert_eq!((marks.len(), marks[0].written.len()), (1, 1));
}

/// 아무 명령이나 시키고 견주어 한 곳씩 되돌리면 처음의 문서다.
#[test]
fn 무엇을_시켜도_한_곳씩_되돌리면_처음이다() {
    let number = |name: &str, usual: u64| {
        std::env::var(name)
            .ok()
            .and_then(|own| own.parse().ok())
            .unwrap_or(usual)
    };
    let (first, seeds) = (number("DOOCOM_COMPARE_FIRST", 0), number("DOOCOM_COMPARE_SEEDS", 300));
    let (mut most, mut skipped, mut refused) = (0, 0, 0);
    for seed in first..first + seeds {
        let mut dice = Dice(seed * 86_028_121 + 7);
        let mut session = workshop_with_fields();
        let before = session.document().clone();
        session.compare_with_past(Past::Step(0));
        let mut done = vec![];
        for _ in 0..=dice.roll(4) {
            let command = dice.pick(doocom_engine::commands());
            let places = Places::of(&session);
            let with = arguments(&session, &places, &command.schema(), &mut dice);
            if session.run(command.id, with.clone()).is_ok() {
                done.push(format!("{} {with}", command.id));
            }
        }
        let every = spots(&mut session);
        most = most.max(every.len());
        if every.iter().any(|own| !own.can_revert) {
            skipped += 1;
            continue;
        }
        let told_as = format!("{seed}: {done:#?}");
        // 본문의 문단을 칸으로 옮긴 뒤 옮긴 것만 되돌리면 짝이 이웃에 남기도 한다. 아주 드물어야 한다.
        if !undo_each(&mut session, seed % 2 == 0, &told_as) {
            refused += 1;
            continue;
        }
        let (now, then) = (plain(session.document()), plain(&before));
        assert_eq!(now, then, "{told_as}");
        assert_eq!(rules::broken(session.document()), rules::broken(&before), "{told_as}");
    }
    assert!(
        most > 3 && skipped * 5 < seeds && refused * 1000 <= seeds,
        "{most} {skipped} {refused}"
    );
    if refused > 0 {
        println!("{refused}번 거절");
    }
}

/// 저장한 뒤 되돌리고 다른 일을 해, 저장한 문서가 지금 문서의 앞이 아닐 때도 한 곳씩 되돌리면 저장한 때와 같다. 글자와 문단의 모양은 번호가 아니라 뜻으로 견준다.
#[test]
fn 갈라진_문서도_한_곳씩_되돌리면_저장한_때다() {
    let number = |name: &str, usual: u64| {
        std::env::var(name)
            .ok()
            .and_then(|own| own.parse().ok())
            .unwrap_or(usual)
    };
    let (first, seeds) = (
        number("DOOCOM_COMPARE_FIRST", 0),
        number("DOOCOM_COMPARE_SEEDS", 300) / 3,
    );
    let looks = |own: &Document| -> Vec<String> {
        let every = own.every_paragraph().filter(|(_, text)| !text.is_empty());
        let told = |id| {
            let shape = own.styles.char_shape(id).cloned().unwrap_or_default();
            // 글꼴의 표가 빈 문서의 0번은 함초롬바탕이다.
            let font = own.styles.fonts.0[0]
                .get(usize::from(shape.font.0[0]))
                .map_or("함초롬바탕", |own| &own.name);
            let fill = shape.border_fill.and_then(|id| own.styles.border_fills.get(id.0));
            format!("{font:?} {:?} {} {:?} {fill:?}", shape.size, shape.bold, shape.color)
        };
        every
            .map(|(path, text)| {
                let para = own.styles.para_shape(text.para_shape).cloned().unwrap_or_default();
                let fill = para.border.fill.and_then(|id| own.styles.border_fills.get(id.0));
                // 구역 설정처럼 보이지 않는 것의 글자 모양은 보지 않는다.
                let letters = (0..text.len()).filter(|at| text.units()[*at] != doocom_model::paragraph::OBJECT);
                let mut runs: Vec<_> = letters.map(|at| told(text.shape_at(at))).collect();
                runs.dedup();
                format!(
                    "{path:?} {:?} {:?} {fill:?} {runs:?}",
                    para.alignment, para.line_spacing
                )
            })
            .collect()
    };
    let folder = tempfile::tempdir().unwrap();
    let mut refused = 0;
    for seed in first..first + seeds {
        let mut dice = Dice(seed * 32_452_843 + 13);
        let mut session = workshop_with_fields();
        let mut done = vec![];
        let mut some = |session: &mut Session, dice: &mut Dice| {
            for _ in 0..=dice.roll(2) {
                let command = dice.pick(doocom_engine::commands());
                let places = Places::of(session);
                let with = arguments(session, &places, &command.schema(), dice);
                if session.run(command.id, with.clone()).is_ok() {
                    done.push(format!("{} {with}", command.id));
                }
            }
            done.push("다음".into());
        };
        some(&mut session, &mut dice);
        if session
            .save_as(&folder.path().join(format!("{seed}.hwpx")), false, true)
            .is_err()
        {
            continue;
        }
        let saved = session.document().clone();
        while session.undo() {}
        some(&mut session, &mut dice);
        session.compare_with_past(Past::Saved);
        if spots(&mut session).iter().any(|own| !own.can_revert) {
            continue;
        }
        let told_as = format!("{seed}: {done:#?}");
        if !undo_each(&mut session, seed % 2 == 0, &told_as) {
            refused += 1;
            continue;
        }
        assert_eq!(plain(session.document()), plain(&saved), "{told_as}");
        assert_eq!(looks(session.document()), looks(&saved), "{told_as}");
        assert_eq!(rules::broken(session.document()), rules::broken(&saved), "{told_as}");
    }
    assert!(refused * 500 <= seeds, "{refused}번 거절");
}

/// 실제 문서에서 바꾼 곳을 다 찾고, 그 밖은 세지 않고, 하나씩 되돌리면 처음과 같은가: `DOOCOM_DOCUMENTS=폴더 cargo test --release -p doocom-engine --test comparing -- --ignored --nocapture`
#[test]
#[ignore]
fn 실제_문서() {
    let folder = std::env::var("DOOCOM_DOCUMENTS").unwrap();
    let mut slowest = (Duration::ZERO, String::new());
    let (mut tried, mut bare, mut odd) = (0, 0, vec![]);
    for own in std::fs::read_dir(folder).unwrap() {
        let path = own.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let Ok(mut session) = std::fs::read(&path)
            .map_err(drop)
            .and_then(|own| Session::from_bytes(&own, fonts()).map_err(drop))
        else {
            continue;
        };
        session.compare_with_past(Past::Step(0));
        if !spots(&mut session).is_empty() {
            odd.push(format!("{name}: 고치지 않았는데 {:?}", told(&mut session)));
            continue;
        }
        let before = session.document().clone();
        // 글이 넉넉하고 저마다 다른 본문 문단들. 넷을 바꾸고, 지우고, 더하고, 굵게 한다.
        let mut seen = HashSet::new();
        let long = before
            .paragraphs()
            .filter(|(_, own)| own.plain_text().trim().chars().count() > 12 && own.controls().next().is_none());
        let long: Vec<String> = long
            .filter(|(_, own)| seen.insert(own.plain_text()))
            .map(|(path, _)| doocom_engine::Address::of(&before, &path).to_string())
            .collect();
        if long.len() < 12 {
            bare += 1;
            continue;
        }
        let at = |part: usize| &long[long.len() * part / 5];
        // 배포용 문서는 고칠 수 없다.
        let set = json!({ "from": at(4), "to": at(4), "set": { "size": "31pt" } });
        if session.run("char.format", set).is_err() {
            bare += 1;
            continue;
        }
        run(
            &mut session,
            "text.insert",
            json!({ "at": format!("{}@0", at(3)), "text": "새로 끼운 문단이다\n" }),
        );
        run(&mut session, "para.delete", json!({ "from": at(2), "to": at(2) }));
        run(
            &mut session,
            "text.insert",
            json!({ "at": format!("{}@3", at(1)), "text": "고침" }),
        );
        let start = std::time::Instant::now();
        let mut every = spots(&mut session);
        let took = start.elapsed();
        // 쪽이나 단을 나누던 문단의 앞에 끼우면 그 나눔은 새 문단으로 간다. 그것도 바뀐 것이다.
        every.retain(|own| own.look.as_ref().is_none_or(|own| own.object.is_empty()));
        let own: Vec<_> = every
            .iter()
            .map(|own| (own.kind, own.at.to_string(), &own.before, &own.after))
            .collect();
        let kinds: Vec<_> = own.iter().map(|own| own.0).collect();
        if kinds != [SpotKind::Text, SpotKind::Removed, SpotKind::Added, SpotKind::Look] {
            odd.push(format!("{name}: {own:?}"));
        }
        if took > slowest.0 {
            slowest = (took, name.clone());
        }
        assert!(undo_each(&mut session, tried % 2 == 0, &name));
        if plain(session.document()) != plain(&before) {
            odd.push(format!("{name}: 되돌려도 처음과 다르다"));
        }
        tried += 1;
    }
    println!("고쳐 본 문서 {tried}개, 고칠 문단이 모자란 문서 {bare}개. 가장 오래 걸린 것 {slowest:?}");
    assert!(odd.is_empty(), "{}개: {odd:#?}", odd.len());
}
