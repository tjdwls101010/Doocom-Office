//! 작업 기록의 목록과, 아무 데로나 가기와, 버린 작업 되살리기. 기대값은 되돌리기와 다시 실행을 하나씩 되풀이한 것과 손으로 적은 차례다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{HistoryDetailKind, HistoryStepKind, Motion, Operation, Password, Past, Session};
use doocom_model::document::Document;
use serde_json::{Value, json};
use std::time::Duration;

fn millis(own: u64) -> Duration {
    Duration::from_millis(own)
}

fn run(session: &mut Session, id: &str, params: Value) {
    session
        .run(id, params.clone())
        .unwrap_or_else(|error| panic!("{id} {params}: {error}"));
}

fn write(session: &mut Session, at: &str, text: &str, when: u64) {
    put(session, at);
    session.type_text(text, millis(when)).unwrap();
}

/// 이 문단의 끝에 커서를 둔다.
fn put(session: &mut Session, at: &str) {
    let path = address(at).resolve(session.document()).unwrap();
    let offset = session.document().paragraph(&path).unwrap().len();
    session.move_to(doocom_model::position::Position { path, offset }, false);
}

/// AI가 이 명령들을 한 묶음으로 한다.
fn ask(session: &mut Session, own: Value) -> Option<()> {
    let ops: Vec<Operation> = serde_json::from_value(own).unwrap();
    let mut errand = session.errand(None).ok()?;
    errand.run(ops).ok()?;
    let fitted = errand.fit(session.twin()).ok()?;
    session.take(fitted, "두컴 AI의 편집").ok()
}

/// 목록의 줄마다 이름과, 되돌린 것이면 `-`, 지금이면 `*`, 저장했으면 `|`
fn rows(session: &Session) -> Vec<String> {
    let all = session.history().into_iter();
    all.map(|own| {
        let name = if own.kind == HistoryStepKind::Done {
            own.name
        } else {
            "처음".into()
        };
        let marks = [(own.is_undone, "-"), (own.is_now, "*"), (own.saved.is_some(), "|")];
        marks.iter().filter(|own| own.0).fold(name, |name, own| name + own.1)
    })
    .collect()
}

/// 사람이 보는 것 모두: 문서, 커서와 고른 것, AI의 표시
fn seen(session: &mut Session) -> (Document, String, String) {
    (
        session.document().clone(),
        format!(
            "{:?} {:?} {:?}",
            session.caret(),
            session.selection(),
            session.selected()
        ),
        format!("{:?}", session.review()),
    )
}

/// 씨앗이 같으면 차례도 같은 수
struct Dice(u64);
impl Dice {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).unwrap() % below
    }
}

/// 되는대로 고른 고치기 하나. 되지 않는 것은 아무 일도 하지 않는다.
fn change(session: &mut Session, dice: &mut Dice, when: u64) {
    let count = session.document().sections[0].paragraphs.len();
    let at = format!("s1/p{}", dice.next(count) + 1);
    match dice.next(9) {
        0..=2 => session
            .type_text(["가", "나다", "라\n"][dice.next(3)], millis(when))
            .unwrap_or(()),
        3 => session.delete_backward().unwrap_or(()),
        4 => {
            let set = json!({ "alignment": if dice.next(2) == 0 { "center" } else { "left" } });
            let _ = session.run("para.format", json!({ "from": at, "to": at, "set": set }));
        }
        5 => drop(session.run("text.insert", json!({ "at": at, "text": "끼움" }))),
        6 => drop(session.run("table.insert_rows", json!({ "table": "s1/p4/t1", "at": 1, "count": 1 }))),
        7 => session.move_caret(
            [Motion::Up, Motion::Down, Motion::Right][dice.next(3)],
            dice.next(3) == 0,
        ),
        _ => {
            let _ = ask(
                session,
                json!([{ "do": "text.insert", "with": { "at": at, "text": "AI" } }]),
            );
        }
    }
}

/// 그 번호가 지금이 될 때까지 하나씩 되돌리거나 다시 실행한다.
fn walk(session: &mut Session, to: u64) {
    let steps = session.history();
    let is_undone = steps.iter().find(|own| own.id == to).unwrap().is_undone;
    for _ in 0..1000 {
        if session.history().iter().any(|own| own.is_now && own.id == to) {
            return;
        }
        assert!(if is_undone { session.redo() } else { session.undo() });
    }
    panic!("{to}에 닿지 못했다");
}

#[test]
fn 아무_데로나_간_것이_하나씩_되풀이한_것과_같다() {
    let mut jumps = 0;
    for seed in [1, 7, 41] {
        let mut dice = Dice(seed);
        let mut session = workshop();
        for turn in 0..200 {
            change(&mut session, &mut dice, turn * 400);
            if dice.next(4) > 0 {
                continue;
            }
            let steps = session.history();
            let from = steps.iter().find(|own| own.is_now).unwrap().id;
            let to = steps[dice.next(steps.len())].id;
            // 하나씩 간 것과, 돌아왔다가 한 번에 간 것을 견준다. 돌아온 것도 하나씩 돌아온 것과 같아야 한다.
            walk(&mut session, to);
            let there = (seen(&mut session), names(&session));
            walk(&mut session, from);
            let here = (seen(&mut session), names(&session));
            assert_eq!(session.travel(to), to != from, "{seed} {turn}");
            assert_eq!(
                (seen(&mut session), names(&session)),
                there,
                "{seed} {turn}: {from} → {to}"
            );
            assert!(!session.travel(to), "이미 거기다");
            session.travel(from);
            assert_eq!(
                (seen(&mut session), names(&session)),
                here,
                "{seed} {turn}: {to} → {from}"
            );
            jumps += usize::from(to != from);
            session.travel(to);
        }
        assert!(!session.travel(999_999));
    }
    assert!(jumps > 80, "{jumps}");
}

fn names(session: &Session) -> (Vec<String>, Option<String>, Option<String>) {
    let own = |name: Option<&str>| name.map(str::to_owned);
    (rows(session), own(session.undo_name()), own(session.redo_name()))
}

#[test]
fn 같은_문단에서_이어_쓰고_지운_것은_한_줄이고_지금과_저장한_자리에서_끊긴다() {
    let folder = tempfile::tempdir().unwrap();
    let mut session = workshop();
    assert_eq!(rows(&session), ["처음*"]);
    for (index, text) in ["가", "나", "다"].iter().enumerate() {
        // 1초씩 쉬어 되돌리기로는 셋이다.
        write(&mut session, "s1/p1", text, index as u64 * 3000);
    }
    session.delete_backward().unwrap();
    assert_eq!(rows(&session), ["처음", "입력*"]);
    write(&mut session, "s1/p2", "라", 20_000);
    run(
        &mut session,
        "para.format",
        json!({ "from": "s1/p2", "to": "s1/p2", "set": { "alignment": "center" } }),
    );
    write(&mut session, "s1/p2", "마", 30_000);
    assert_eq!(rows(&session), ["처음", "입력", "입력", "문단 모양", "입력*"]);
    session.undo();
    session.undo();
    assert_eq!(rows(&session), ["처음", "입력", "입력*", "문단 모양-", "입력-"]);
    // 묶음의 가운데로 되돌리면 거기서 끊긴다.
    for _ in 0..2 {
        session.undo();
    }
    assert_eq!(
        rows(&session),
        ["처음", "입력*", "지우기-", "입력-", "문단 모양-", "입력-"]
    );
    let last = session.history().last().unwrap().id;
    assert!(session.travel(last));
    assert_eq!(rows(&session), ["처음", "입력", "입력", "문단 모양", "입력*"]);
    // 저장하면 이어 친 글도 새 줄이다.
    session.save_as(&folder.path().join("a.hwpx"), false, true).unwrap();
    session.type_text("바", millis(30_300)).unwrap();
    assert_eq!(rows(&session), ["처음", "입력", "입력", "문단 모양", "입력|", "입력*"]);
    let ends: Vec<_> = session.history().iter().map(|own| own.at).collect();
    assert!(ends.is_sorted() && ends[0] > 1_700_000_000_000);
}

#[test]
fn 저장한_때의_문서는_이어_치거나_되돌리거나_버려도_그대로다() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.hwpx");
    let mut session = workshop();
    assert!(session.past_document(Past::Saved).is_none());
    write(&mut session, "s1/p1", "가", 0);
    session.save_as(&file, false, true).unwrap();
    let saved = session.document().clone();
    session.type_text("나", millis(300)).unwrap();
    assert_eq!(session.past_document(Past::Saved), Some(&saved));
    assert_ne!(session.document(), &saved);
    // 두벌식은 앞 글자를 바꿔 치며 이어 간다.
    session.save(true).unwrap();
    let saved = session.document().clone();
    let length = session.caret().offset;
    session.type_over(length - 1..length, "낙", millis(400)).unwrap();
    assert_eq!(session.past_document(Past::Saved), Some(&saved));
    // 되돌리고 저장한 뒤 새로 고쳐 그 기록이 버려져도 견줄 것은 남는다.
    session.undo();
    session.undo();
    session.save(true).unwrap();
    let saved = session.document().clone();
    session.undo();
    write(&mut session, "s1/p2", "새로", 9000);
    assert_eq!(session.past_document(Past::Saved), Some(&saved));
    assert!(
        !rows(&session).iter().any(|own| own.contains('|')),
        "{:?}",
        rows(&session)
    );
}

#[test]
fn 저장한_뒤_바꿔_친_글자를_되돌려도_그_글자가_골라지지_않는다() {
    let folder = tempfile::tempdir().unwrap();
    let mut session = workshop();
    write(&mut session, "s1/p1", "한나", 0);
    session.save_as(&folder.path().join("a.hwpx"), false, true).unwrap();
    let saved = session.document().clone();
    let end = session.caret().offset;
    // 두벌식은 '나' 다음의 받침을 '나'를 '낙'으로 바꿔 넣는 것으로 준다.
    session.type_over(end - 1..end, "낙", millis(300)).unwrap();
    session.type_text("서", millis(400)).unwrap();
    session.undo();
    assert_eq!((session.document(), session.selection()), (&saved, None));
    session.type_text("다", millis(5000)).unwrap();
    let text = session.document().sections[0].paragraphs[0].plain_text();
    assert!(text.ends_with("한나다"), "{text}");
}

#[test]
fn 여러_문단이나_그림을_지운_것은_저마다_한_줄이다() {
    let mut session = workshop();
    write(&mut session, "s1/p1", "앞말", 0);
    let start = session.caret().clone();
    put(&mut session, "s1/p6");
    session.move_to(start, true);
    session.delete_backward().unwrap();
    session.type_text("뒷말", millis(9000)).unwrap();
    assert_eq!(rows(&session), ["처음", "입력", "지우기", "입력*"]);
    // 앞 문단과 이은 것도 그렇다. 줄을 바꾼 것은 글이다.
    let mut session = workshop();
    write(&mut session, "s1/p2", "가\n", 0);
    session.delete_backward().unwrap();
    session.type_text("나", millis(5000)).unwrap();
    assert_eq!(rows(&session), ["처음", "입력", "지우기", "입력*"]);
    let mut session = workshop();
    write(&mut session, "s1/p5", "가", 0);
    session
        .select_object(&"s1/p5/o1".to_owned().try_into().unwrap())
        .unwrap();
    session.delete_forward().unwrap();
    session.type_text("나", millis(5000)).unwrap();
    let own = rows(&session);
    assert_eq!(own.len(), 4, "그림을 지운 줄이 따로 있다: {own:?}");
}

#[test]
fn 갈_곳이_없으면_조합_중인_글자를_버리지_않는다() {
    let mut session = workshop();
    write(&mut session, "s1/p1", "가", 0);
    let now = session.history()[1].id;
    session.set_composing("한", millis(5000)).unwrap();
    assert!(!session.travel(now) && !session.travel(999));
    session.commit_composing();
    assert!(
        session.document().sections[0].paragraphs[0]
            .plain_text()
            .ends_with("가한")
    );
}

#[test]
fn 버린_작업을_되살리면_버리기_직전이고_암호는_지금_것이다() {
    let mut session = workshop();
    write(&mut session, "s1/p1", "하나", 0);
    write(&mut session, "s1/p2", "둘", 5000);
    run(&mut session, "text.insert", json!({ "at": "s1/p3", "text": "셋" }));
    let before = session.document().clone();
    let first = session.history()[1].id;
    assert!(session.travel(first));
    session.set_password(Some(Password::new("abc123"))).unwrap();
    let dropped = session.dropped_work();
    assert_eq!((dropped.len(), dropped[0].count, dropped[0].by_travel), (1, 2, true));
    assert!(!session.can_redo());
    let locked = session.document().clone();
    assert!(session.restore_dropped(dropped[0].id));
    let mut expected = before;
    expected.protection = locked.protection.clone();
    assert_eq!(session.document(), &expected);
    assert_eq!(session.undo_name(), Some("삭제된 작업 복구"));
    assert!(session.dropped_work().is_empty() && !session.restore_dropped(dropped[0].id));
    session.undo();
    assert_eq!(session.document(), &locked);
}

#[test]
fn 돌아가_버린_것과_되돌려_버린_것을_따로_다섯씩_쥔다() {
    let mut session = workshop();
    write(&mut session, "s1/p1", "큰 것", 0);
    write(&mut session, "s1/p2", "더 큰 것", 5000);
    assert!(session.travel(0));
    write(&mut session, "s1/p3", "새 길", 9000);
    for turn in 0..8 {
        write(&mut session, "s1/p1", "오타", 20_000 + turn * 5000);
        session.undo();
        write(&mut session, "s1/p1", "바름", 21_500 + turn * 5000);
    }
    let kinds: Vec<_> = session.dropped_work().iter().map(|own| own.by_travel).collect();
    assert_eq!(kinds, [false, false, false, false, false, true]);
    // 목록으로 돌아간 뒤 한 번 더 되돌리고 고쳐도 돌아가 버린 것이다. 다시 실행해 끝까지 갔으면 아니다.
    let steps = session.history();
    assert!(session.travel(steps[steps.len() - 2].id));
    session.undo();
    write(&mut session, "s1/p2", "딴 길", 90_000);
    assert!(session.dropped_work()[0].by_travel);
    let steps = session.history();
    assert!(session.travel(steps[steps.len() - 2].id));
    assert!(session.redo());
    session.undo();
    write(&mut session, "s1/p2", "또", 99_000);
    assert!(!session.dropped_work()[0].by_travel);
}

#[test]
fn 버린_작업을_되살린_뒤에도_모두_되돌리기가_사람이_쓴_글을_지우지_않는다() {
    let mut session = workshop();
    let start = session.document().clone();
    ask(
        &mut session,
        json!([{ "do": "text.insert", "with": { "at": "s1/p1", "text": "AI가 " } }]),
    )
    .unwrap();
    write(&mut session, "s1/p2", "사람이 쓴 글", 0);
    session.undo();
    session.undo();
    assert_eq!(session.document(), &start);
    write(&mut session, "s1/p3", "딴", 9000);
    let dropped = session.dropped_work()[0].id;
    assert!(session.restore_dropped(dropped));
    assert_eq!(session.review().unwrap().spots.len(), 1);
    session.revert_all().unwrap();
    let texts: Vec<_> = session.document().sections[0]
        .paragraphs
        .iter()
        .map(|own| own.plain_text())
        .collect();
    assert!(
        texts[1].contains("사람이 쓴 글") && !texts[0].contains("AI가"),
        "{texts:?}"
    );
}

#[test]
fn 줄마다_쪽과_바뀐_글을_말한다() {
    let mut session = workshop();
    write(&mut session, "s1/p1", "새로 쓴 말", 0);
    run(
        &mut session,
        "text.delete",
        json!({ "from": "s1/p2@0", "to": "s1/p2@2" }),
    );
    run(
        &mut session,
        "para.format",
        json!({ "from": "s1/p3", "to": "s1/p3", "set": { "alignment": "center" } }),
    );
    let old = workshop();
    let text = |index: usize| old.document().sections[0].paragraphs[index].plain_text();
    let ids: Vec<_> = session.history().iter().map(|own| own.id).collect();
    let told = |session: &mut Session, id| session.history_detail(id).map(|own| (own.kind, own.text, own.was));
    assert_eq!(told(&mut session, 0), None);
    assert_eq!(
        told(&mut session, ids[1]),
        Some((HistoryDetailKind::Text, "새로 쓴 말".into(), String::new()))
    );
    assert_eq!(
        told(&mut session, ids[2]),
        Some((
            HistoryDetailKind::Text,
            String::new(),
            text(1).chars().take(2).collect()
        ))
    );
    assert_eq!(
        told(&mut session, ids[3]),
        Some((HistoryDetailKind::Look, text(2).trim().into(), String::new()))
    );
    // 앞에 한 쪽을 넣으면, 앞서 한 일도 지금 있는 쪽을 말한다.
    assert_eq!(session.history_detail(ids[1]).unwrap().page, Some(1));
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p1@0", "text": "줄\n".repeat(20) }),
    );
    assert!(session.history_detail(ids[2]).unwrap().page > Some(2));
}

/// 버린 것이 꽉 찬 채로 조합 중이어도, 고른 것이 밀려나지 않는다.
#[test]
fn 조합_중에도_고른_버린_작업을_되살린다() {
    let mut session = workshop();
    for (round, name) in ["하나", "둘", "셋", "넷", "다섯"].iter().enumerate() {
        write(&mut session, "s1/p1", name, round as u64 * 10_000);
        session.undo();
        write(&mut session, "s1/p2", "딴 일", round as u64 * 10_000 + 5000);
        session.undo();
        session.redo();
    }
    write(&mut session, "s1/p3", "되돌릴 것", 90_000);
    session.undo();
    let dropped = session.dropped_work();
    let oldest = dropped.last().unwrap().id;
    put(&mut session, "s1/p4");
    session.set_composing("한", millis(95_000)).unwrap();
    // 없는 번호면 조합도 다시 실행할 것도 그대로다.
    assert!(!session.restore_dropped(9999));
    assert!(session.composing() == Some("한") && session.can_redo());
    assert!(session.restore_dropped(oldest));
    let text = session.document().sections[0].paragraphs[0].plain_text();
    assert!(text.contains("하나"), "{text}");
}

#[test]
fn 글이_같고_ai의_표시만_돌아와도_되돌릴_수_있다() {
    let mut session = workshop();
    let edit = json!([{ "do": "text.insert", "with": { "at": "s1/p1@0", "text": "새 글" } }]);
    ask(&mut session, edit).unwrap();
    session.undo();
    run(&mut session, "text.insert", json!({ "at": "s1/p1@0", "text": "새 글" }));
    let recorded = session.recorded();
    let own = session.dropped_work()[0].id;
    assert!(session.restore_dropped(own));
    assert!(session.review().is_some() && session.recorded() == recorded + 1);
    let text = session.document().clone();
    session.undo();
    assert!(session.review().is_none());
    assert_eq!(session.document(), &text, "사람이 넣은 글은 그대로다");
}

/// 여러 쪽에 걸친 문단에서는 그 글이 놓인 쪽이고, 뒤에 문단을 나누면 옮겨 간 쪽이다.
#[test]
fn 쓴_글이_놓인_쪽을_말한다() {
    let mut session = Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p1", "text": "긴 문단이다. ".repeat(2000) }),
    );
    write(&mut session, "s1/p1", "끝에 쓴 말", 0);
    let id = session.history().last().unwrap().id;
    let last = session.pages().iter().len();
    assert!(last > 3);
    assert_eq!(session.history_detail(id).unwrap().page, Some(last));
    run(&mut session, "text.insert", json!({ "at": "s1/p1@50", "text": "\n" }));
    assert_eq!(session.history_detail(id).unwrap().page, Some(last));
    // 용지만 바꾼 것도 어디인지 말한다.
    run(
        &mut session,
        "page.setup",
        json!({ "at": "s1/p1", "set": { "left": "40mm" } }),
    );
    let id = session.history().last().unwrap().id;
    assert_eq!(session.history_detail(id).unwrap().page, Some(1));
}

/// 문단을 나누고 쓴 것은 쓴 것이다. 뒤로 밀렸을 뿐인 글을 지웠다고 하지 않는다.
#[test]
fn 줄을_바꾼_것은_저마다_한_줄이고_옮겨_간_글을_지웠다고_하지_않는다() {
    let mut session = workshop();
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p1@0", "text": "앞 문장 뒤 문장" }),
    );
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p1@5", "text": "\n새 글\n" }),
    );
    let id = session.history().last().unwrap().id;
    let own = session.history_detail(id).unwrap();
    assert_eq!((&own.text[..], &own.was[..]), ("새 글", ""));
    let mut session = workshop();
    write(&mut session, "s1/p1", "가", 0);
    session.type_text("\n", millis(3000)).unwrap();
    assert_eq!(rows(&session).len(), 3, "{:?}", rows(&session));
    // 표의 칸에서도 그렇다.
    let mut session = workshop();
    let cell = session
        .document()
        .every_paragraph()
        .map(|(path, _)| path)
        .find(|own| !own.is_body())
        .unwrap();
    let offset = session.document().paragraph(&cell).unwrap().len();
    session.move_to(doocom_model::position::Position { path: cell, offset }, false);
    session.type_text("가", millis(0)).unwrap();
    session.type_text("\n", millis(3000)).unwrap();
    assert_eq!(rows(&session).len(), 3, "{:?}", rows(&session));
}

/// 이모지는 두 단위로 적힌다. 앞의 절반이 같은 이모지로 바꿔도 온전한 글자를 말한다.
#[test]
fn 이모지를_바꾼_것도_온전하게_말한다() {
    let mut session = workshop();
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p1@0", "text": "가😀나" }),
    );
    run(
        &mut session,
        "text.replace",
        json!({ "find": { "text": "😀" }, "replace": "😁", "from": "s1/p1", "to": "s1/p1" }),
    );
    let id = session.history().last().unwrap().id;
    assert_eq!(session.history_detail(id).unwrap().text, "😁");
}

#[test]
fn 버린_작업의_수는_목록에_보이던_줄의_수다() {
    let mut session = workshop();
    write(&mut session, "s1/p1", "가", 0);
    let dir = tempfile::tempdir().unwrap();
    session.save_as(&dir.path().join("가.hwpx"), false, true).unwrap();
    session.type_text("나", millis(5000)).unwrap();
    let first = session.history()[0].id;
    session.travel(first);
    let undone = rows(&session).iter().filter(|own| own.contains('-')).count();
    write(&mut session, "s1/p2", "딴 일", 9000);
    assert_eq!((undone, session.dropped_work()[0].count), (2, 2));
}

#[test]
fn 지난_때로_가_있으면_닫을_때_잃을_줄을_센다() {
    let mut session = sample();
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.hwpx");
    let ids = |session: &Session| session.history().iter().map(|own| own.id).collect::<Vec<_>>();
    write(&mut session, "s1/p2", "하나", 0);
    run(
        &mut session,
        "para.format",
        json!({ "from": "s1/p2", "to": "s1/p2", "set": { "alignment": "center" } }),
    );
    write(&mut session, "s1/p2", "둘", 9_000);
    // 파일에 없는 줄과 있는 줄
    let left = |session: &Session| {
        let own = session.left_behind();
        (own.lost, own.in_file)
    };
    let all = ids(&session);
    assert_eq!((all.len(), left(&session)), (4, (0, 0)));
    // 되돌리기로 돌아간 것은 세지 않는다.
    session.undo();
    assert_eq!(left(&session), (0, 0));
    session.redo();
    assert!(session.travel(all[1]));
    assert_eq!(left(&session), (2, 0));
    assert!(session.travel(0));
    assert_eq!(left(&session), (3, 0));
    // 하나씩 다시 실행하면 줄고, 다 돌아오면 없다.
    session.redo();
    assert_eq!(left(&session), (2, 0));
    assert!(session.travel(all[3]));
    assert_eq!(left(&session), (0, 0));
    // 가운데에서 저장하면 파일에 없는 것은 그 뒤의 것뿐이다.
    assert!(session.travel(all[2]));
    session.save_as(&file, false, true).unwrap();
    assert_eq!(left(&session), (1, 0));
    assert!(session.travel(all[1]));
    assert_eq!(left(&session), (1, 1));
    // 다 한 채로 저장했으면 어디로 가 있어도 잃을 것이 없다.
    assert!(session.travel(all[3]));
    session.save(true).unwrap();
    assert!(session.travel(0));
    assert_eq!(left(&session), (0, 3));
    // 돌아간 채로 새 일을 하면 뒤의 것은 버린 작업이 된다.
    write(&mut session, "s1/p2", "딴 길", 20_000);
    assert_eq!((left(&session), session.dropped_work().len()), ((0, 0), 1));
}

#[test]
fn 모양을_입혀_보는_중에는_가지_않고_달라질_때마다_번호가_달라진다() {
    let mut session = workshop();
    let mut seen = vec![session.history_version()];
    let mut see = |session: &Session, what: &str| {
        assert!(!seen.contains(&session.history_version()), "{what}");
        seen.push(session.history_version());
    };
    write(&mut session, "s1/p1", "가", 0);
    see(&session, "입력");
    session.type_text("나", millis(100)).unwrap();
    see(&session, "이어 치기");
    session.undo();
    see(&session, "되돌리기");
    session.redo();
    see(&session, "다시 실행");
    assert!(session.travel(0));
    see(&session, "가기");
    write(&mut session, "s1/p1", "다", 5000);
    see(&session, "버리기");
    let first = session.history()[0].id;
    session.begin_trial("문단 모양");
    assert!(!session.travel(first) && !session.restore_dropped(session.dropped_work()[0].id));
}

#[test]
fn 오래된_것을_버리면_처음이_아니라_남은_것의_처음이라고_한다() {
    let mut session = workshop();
    for turn in 0..1005 {
        let set = json!({ "alignment": if turn % 2 == 0 { "center" } else { "left" } });
        run(
            &mut session,
            "para.format",
            json!({ "from": "s1/p1", "to": "s1/p1", "set": set }),
        );
    }
    let steps = session.history();
    assert_eq!((steps.len(), steps[0].kind), (1001, HistoryStepKind::Oldest));
    assert!(session.travel(0));
    assert!(!session.can_undo() && session.past_document(Past::Step(0)) == Some(session.document()));
    // 맨 앞의 문서가 저장한 때의 것이 아니면 선을 긋지 않고, 맞으면 긋는다.
    assert_eq!(rows(&session)[0], "처음*");
    let folder = tempfile::tempdir().unwrap();
    session.save_as(&folder.path().join("a.hwpx"), false, true).unwrap();
    assert_eq!(rows(&session)[0], "처음*|");
    assert_eq!(session.past_document(Past::Step(0)), session.past_document(Past::Saved));
    for turn in 0..1003 {
        let set = json!({ "alignment": if turn % 2 == 0 { "right" } else { "left" } });
        run(
            &mut session,
            "para.format",
            json!({ "from": "s1/p1", "to": "s1/p1", "set": set }),
        );
    }
    assert!(!rows(&session).iter().any(|own| own.contains('|')));
}

/// 기록 1,000개의 목록과 줄마다의 말이 얼마나 걸리는가: `cargo test --release -p doocom-engine --test history -- --ignored --nocapture`
#[test]
#[ignore]
fn 재기() {
    let long: Vec<String> = (0..12_000)
        .map(|own| format!("<hp:t>{own}째 문단의 글이다</hp:t>"))
        .collect();
    let long: Vec<(&str, &[(usize, i32)])> = long.iter().map(|own| (&own[..], &[][..])).collect();
    let mut session = Session::from_bytes(&hwpx(&long), fonts()).unwrap();
    for turn in 0..1000_usize {
        run(
            &mut session,
            "text.insert",
            json!({ "at": format!("s1/p{}", turn * 11 + 1), "text": "끼움" }),
        );
    }
    let pages = session.pages().iter().count();
    let start = std::time::Instant::now();
    let steps = session.history();
    let list = start.elapsed();
    let mut slowest = Duration::ZERO;
    for own in steps.iter().skip(1).step_by(97) {
        // 다른 일이 끼어든 것을 빼려고 되풀이해 가장 빠른 것을 본다.
        let times = (0..20).map(|_| {
            let start = std::time::Instant::now();
            assert_eq!(session.history_detail(own.id).unwrap().text, "끼움");
            start.elapsed()
        });
        slowest = slowest.max(times.min().unwrap());
    }
    let start = std::time::Instant::now();
    session.travel(steps[3].id);
    println!(
        "{pages}쪽, 기록 {}줄: 목록 {list:?}, 가장 느린 줄 {slowest:?}, 처음으로 가기 {:?}",
        steps.len(),
        start.elapsed()
    );
}

#[test]
fn 바꾼_글은_낱말과_수의_전체로_말한다() {
    // 앞의 글, 뒤의 글, 기록에 보일 옛 글과 지금 글. 글자가 같은 앞뒤만 떼면 "0"이나 "가"가 남아 무엇이 바뀌었는지 모른다.
    let cases = [
        ("값은 3,000이다", "값은 3,500이다", "3,000", "3,500"),
        ("값은 3,000이다", "값은 30,000이다", "3,000", "30,000"),
        ("세율은 1.5배", "세율은 1.7배", "1.5배", "1.7배"),
        ("예산은 3억 원으로 한다", "예산은 5억 원으로 한다", "3억 원", "5억 원"),
        ("조사 결과를 본다", "조사 결과가 본다", "결과를", "결과가"),
        ("참 좋다 😀 끝", "참 좋다 😁 끝", "😀", "😁"),
        ("그렇게 한다.", "그렇게 한다!", ".", "!"),
        ("가 나 다", "가 라 다", "나", "라"),
    ];
    for (before, after, was, wanted) in cases {
        let mut session = sample();
        for (from, to) in [("라마바", before), (before, after)] {
            run(
                &mut session,
                "text.replace",
                json!({ "find": { "text": from }, "replace": to }),
            );
        }
        let id = session.history().last().unwrap().id;
        let own = session.history_detail(id).unwrap();
        assert_eq!((&own.was[..], &own.text[..]), (was, wanted), "{before} → {after}");
    }
}

#[test]
fn 띄어_쓰지_않은_긴_글의_끝을_바꾼_것도_글을_바꾼_것이다() {
    let mut session = sample();
    let long = "가".repeat(80);
    write(&mut session, "s1/p2@0", &format!("{long}옛"), 1);
    run(
        &mut session,
        "text.replace",
        json!({ "find": { "text": "옛" }, "replace": "새", "from": "s1/p2", "to": "s1/p2" }),
    );
    assert_eq!(last(&mut session), (HistoryDetailKind::Text, "옛".into(), "새".into()));
    // 띄어 쓴 긴 글을 통째로 고친 것은 낱말의 처음부터 보인다.
    let (old, new) = ("이용자는 먼저 자료를 모은다. ", "이용자가 나중에 결과를 나눈다. ");
    write(&mut session, "s1/p3@0", &old.repeat(5), 2);
    run(
        &mut session,
        "text.replace",
        json!({ "find": { "text": old.repeat(5) }, "replace": new.repeat(5) }),
    );
    let (_, was, now) = last(&mut session);
    assert!(
        was.starts_with("이용자는 먼저") && now.starts_with("이용자가 나중에"),
        "{was} → {now}"
    );
}

/// 마지막 줄에서 한 일: 갈래, 옛것, 지금 것
fn last(session: &mut Session) -> (HistoryDetailKind, String, String) {
    let id = session.history().last().unwrap().id;
    let own = session.history_detail(id).unwrap();
    (own.kind, own.was, own.text)
}

#[test]
fn 개체를_넣고_지우고_바꾼_것은_그_갈래를_말한다() {
    use HistoryDetailKind::{Look, Object, Setting, Text};
    let told = |kind, was: &str, text: &str| (kind, was.to_owned(), text.to_owned());
    let table = json!({ "at": "s1/p7@1", "rows": 2, "columns": 2 });
    let mut session = workshop();
    run(&mut session, "table.create", table.clone());
    assert_eq!(last(&mut session), told(Object, "", "table"));
    // 같은 문단에 하나를 더 넣어도, 있던 것과 같은 갈래라고 놓치지 않는다.
    run(&mut session, "table.create", table);
    assert_eq!(last(&mut session), told(Object, "", "table"));
    run(&mut session, "object.delete", json!({ "object": "s1/p5/o1" }));
    assert_eq!(last(&mut session), told(Object, "picture", ""));
    // 같은 자리의 그림을 표로 바꿨다.
    let mut session = workshop();
    let batch = json!([
        { "do": "object.delete", "with": { "object": "s1/p5/o1" } },
        { "do": "table.create", "with": { "at": "s1/p5@2", "rows": 1, "columns": 1 } }
    ]);
    let ops: Vec<Operation> = serde_json::from_value(batch).unwrap();
    session.run_all(ops, None).unwrap();
    assert_eq!(last(&mut session), told(Object, "picture", "table"));
    // 글과 표를 함께 넣으면 글만 말한다.
    let batch = json!([
        { "do": "text.insert", "with": { "at": "s1/p7@1", "text": "표 앞의 글" } },
        { "do": "table.create", "with": { "at": "s1/p7@1", "rows": 1, "columns": 1 } }
    ]);
    let ops: Vec<Operation> = serde_json::from_value(batch).unwrap();
    session.run_all(ops, None).unwrap();
    assert_eq!(last(&mut session), told(Text, "", "표 앞의 글"));
    // 그림의 크기만 바꾼 것은 넣거나 지운 것이 아니다.
    let mut session = workshop();
    run(
        &mut session,
        "object.resize",
        json!({ "object": "s1/p5/o1", "width": "20pt", "height": "10pt" }),
    );
    assert_eq!(last(&mut session), told(Look, "", "그림상자"));
    run(
        &mut session,
        "page.setup",
        json!({ "at": "s1/p1", "set": { "landscape": true } }),
    );
    assert_eq!(last(&mut session), told(Setting, "", ""));
}

/// 개체 글자만 달라진 것을 글이 바뀐 것이라 하지 않는다.
#[test]
fn 링크와_각주를_단_것은_글을_바꾼_것이_아니다() {
    use HistoryDetailKind::Object;
    let told = |was: &str, text: &str| (Object, was.to_owned(), text.to_owned());
    let mut session = workshop();
    let link = json!({ "from": "s1/p2@0", "to": "s1/p2@2", "kind": "web", "target": "https://example.com" });
    run(&mut session, "field.hyperlink", link);
    assert_eq!(last(&mut session), told("", "field"));
    let mark = json!({ "at": "s1/p3@1", "name": "여기" });
    run(&mut session, "field.bookmark", mark);
    assert_eq!(last(&mut session), told("", "bookmark"));
    // 수의 가운데와 끝에 달아도 수를 바꾼 것이 아니다.
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p7@0", "text": "예산은 100원 " }),
    );
    for at in ["s1/p7@7", "s1/p7@9"] {
        let note = json!({ "at": at, "kind": "footnote", "text": "각주" });
        run(&mut session, "note.insert", note);
        assert_eq!(last(&mut session), told("", "note"), "{at}");
    }
}

#[test]
fn 두컴_ai가_고친_곳의_수는_그_부탁의_것이고_나중에_바뀌지_않는다() {
    let mut session = workshop();
    let counts = |session: &Session| {
        session
            .history()
            .into_iter()
            .filter_map(|own| own.taken)
            .collect::<Vec<_>>()
    };
    let edit = |at: &str, text: &str| json!({ "do": "text.insert", "with": { "at": at, "text": text } });
    ask(&mut session, json!([edit("s1/p1@1", "하나"), edit("s1/p3@0", "둘")])).unwrap();
    // 앞 부탁의 둘을 확인하지 않은 채 넣은 둘째 부탁은 하나다.
    ask(&mut session, json!([edit("s1/p7@0", "셋")])).unwrap();
    assert_eq!(counts(&session), [2, 1]);
    session.accept_all();
    assert_eq!(counts(&session), [2, 1]);
    session.undo();
    session.redo();
    assert_eq!(counts(&session), [2, 1]);
    write(&mut session, "s1/p2", "사람", 0);
    assert_eq!(session.history().last().unwrap().taken, None);
}

#[test]
fn 이후_작업의_수는_무엇을_한_뒤에도_새로_센_것과_같다() {
    let mut session = workshop();
    let own = |session: &Session| {
        // 되돌린 줄을 목록에서 세면 같다. 되돌리기로만 돌아갔으면 0이다.
        let undone = session.history().iter().filter(|own| own.is_undone).count();
        (session.left_behind().count(), undone)
    };
    for (at, text) in [("s1/p1", "하나"), ("s1/p2", "둘"), ("s1/p3", "셋")] {
        write(&mut session, at, text, 0);
    }
    let ids: Vec<u64> = session.history().iter().map(|own| own.id).collect();
    assert_eq!(own(&session), (0, 0));
    session.undo();
    assert_eq!(own(&session), (0, 1), "⌘Z로 돌아간 것은 세지 않는다");
    session.redo();
    assert!(session.travel(ids[1]));
    assert_eq!(own(&session), (2, 2));
    session.redo();
    assert_eq!(own(&session), (1, 1));
    assert!(session.travel(0));
    assert_eq!(own(&session), (3, 3));
    write(&mut session, "s1/p4", "새 일", 9000);
    assert_eq!(own(&session), (0, 0));
    let dropped = session.dropped_work()[0].id;
    assert!(session.restore_dropped(dropped));
    assert_eq!(own(&session), (0, 0));
}
