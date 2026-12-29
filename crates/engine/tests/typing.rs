//! 원칙 7과 글자 입력: 조합 중인 글자는 조판에만 반영되고, 되돌리기 기록은 확정할 때 한 번만 남는다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{Motion, Selected, Session};
use doocom_model::position::{ParagraphPath, Position};
use serde_json::json;
use std::time::Duration;

fn ms(at: u64) -> Duration {
    Duration::from_millis(at)
}

fn at(paragraph: usize, offset: usize) -> Position {
    Position {
        path: ParagraphPath::body(0, paragraph),
        offset,
    }
}

/// 화면에 보이는 글. 조합 중인 글자도 들어 있다.
fn screen(session: &mut Session) -> String {
    session
        .pages()
        .iter()
        .flat_map(|page| page.glyphs())
        .map(|glyph| glyph.character)
        .collect()
}

/// 2벌식으로 "한글"을 칠 때 입력기가 보내는 차례: 조합이 바뀌다가 다음 글자가 시작될 때 앞 글자가 확정된다.
fn type_hangul(session: &mut Session, start: u64) {
    for (step, text) in ["ㅎ", "하", "한"].iter().enumerate() {
        session.set_composing(text, ms(start + step as u64 * 50)).unwrap();
    }
    session.type_text("한", ms(start + 200)).unwrap();
    for (step, text) in ["ㄱ", "그", "글"].iter().enumerate() {
        session.set_composing(text, ms(start + 200 + step as u64 * 50)).unwrap();
    }
    session.type_text("글", ms(start + 400)).unwrap();
}

#[test]
fn 커서는_구역_정보_뒤의_글에서_시작한다() {
    assert_eq!(*sample().caret(), at(0, 1));
}

#[test]
fn 커서는_어떻게_옮겨도_구역_정보_앞에_서지_않는다() {
    let mut session = sample();
    session.move_to(at(0, 3), false);
    session.move_caret(Motion::LineStart, false);
    assert_eq!(*session.caret(), at(0, 1));
    session.move_caret(Motion::Left, false);
    assert_eq!(*session.caret(), at(0, 1));
    session.move_to(at(0, 0), false);
    session.type_text("\n", ms(0)).unwrap();
    assert_eq!(
        (texts(&session)[..2].join("|"), session.caret().clone()),
        ("|가나다".into(), at(1, 0))
    );
    session.move_caret(Motion::Left, false);
    assert_eq!(*session.caret(), at(0, 1));
    // 둘째 문단의 맨 앞에 보이지 않는 단 설정이 있어도 왼쪽 화살표 한 번에 앞 문단으로 간다.
    let columns = r#"<hp:ctrl><hp:colPr type="NEWSPAPER" colCount="2"/></hp:ctrl><hp:t>다라</hp:t>"#;
    let mut session = Session::from_bytes(&hwpx(&[("<hp:t>가나</hp:t>", &[]), (columns, &[])]), fonts()).unwrap();
    session.move_to(at(0, 3), false);
    session.move_caret(Motion::Right, false);
    assert_eq!(*session.caret(), at(1, 1));
    session.move_caret(Motion::Left, false);
    assert_eq!(*session.caret(), at(0, 3));
}

#[test]
fn 조합하는_동안_글은_밀리지만_문서와_기록은_그대로다() {
    let mut session = sample();
    session.move_to(at(1, 1), false);
    let before = session.document().clone();
    session.set_composing("ㅎ", ms(0)).unwrap();
    session.set_composing("한", ms(50)).unwrap();
    assert_eq!(screen(&mut session), "가나다라한마바표 사아자");
    assert!(*session.document() == before && !session.can_undo());
    // 마지막 자모까지 지우면 조합이 사라진다.
    session.set_composing("", ms(100)).unwrap();
    assert_eq!(screen(&mut session), "가나다라마바표 사아자");
    assert!(!session.can_undo() && !session.is_modified());
}

#[test]
fn 이어서_친_한글은_되돌리기_한_번이다() {
    let mut session = sample();
    session.move_to(at(1, 1), false);
    type_hangul(&mut session, 0);
    assert_eq!(texts(&session)[1], "라한글마바");
    assert_eq!(*session.caret(), at(1, 3));
    assert!(session.undo());
    assert!(!session.is_modified() && !session.can_undo());
    assert_eq!(*session.caret(), at(1, 1));
    assert!(session.redo());
    assert_eq!((texts(&session)[1].as_str(), session.caret().offset), ("라한글마바", 3));
}

#[test]
fn 쉬거나_움직이거나_줄을_바꾸면_기록이_나뉜다() {
    let undo_count = |act: &dyn Fn(&mut Session)| {
        let mut session = sample();
        session.move_to(at(1, 3), false);
        session.type_text("a", ms(0)).unwrap();
        act(&mut session);
        session.type_text("b", ms(1500)).unwrap();
        session.type_text("c", ms(1600)).unwrap();
        std::iter::from_fn(|| session.undo().then_some(())).count()
    };
    assert_eq!(undo_count(&|_| {}), 2, "1초 넘게 쉼");
    assert_eq!(undo_count(&|s| s.type_text("d", ms(900)).unwrap()), 1);
    let moved = |s: &mut Session| {
        s.type_text("d", ms(900)).unwrap();
        s.move_caret(Motion::Left, false);
        s.move_caret(Motion::Right, false);
    };
    assert_eq!(undo_count(&moved), 2);
    assert_eq!(undo_count(&|s| s.type_text("\n", ms(900)).unwrap()), 2);
}

#[test]
fn 이어_지운_글자는_한_번에_돌아오고_친_글과는_따로다() {
    // 표본의 둘째 문단은 "라마바"다.
    let mut session = sample();
    session.move_to(at(1, 3), false);
    session.type_text("abcd", ms(0)).unwrap();
    for time in [100, 200, 300, 900, 1800] {
        session.erase(false, ms(time)).unwrap();
    }
    assert_eq!(texts(&session)[1], "라마");
    assert!(session.undo());
    assert_eq!(texts(&session)[1], "라마바abcd", "친 글까지 되돌리지 않는다");
    assert_eq!(
        (session.selection(), session.caret().offset),
        (None, 7),
        "지우기 전의 커서다"
    );
    assert!(session.redo());
    assert_eq!((texts(&session)[1].as_str(), session.caret().offset), ("라마", 2));
    assert!(session.undo() && session.undo());
    assert_eq!(texts(&session)[1], "라마바");
    // 앞으로 지우는 글쇠도 같다.
    session.move_to(at(1, 0), false);
    session.erase(true, ms(5000)).unwrap();
    session.erase(true, ms(5100)).unwrap();
    assert_eq!(texts(&session)[1], "바");
    assert!(session.undo());
    assert_eq!((texts(&session)[1].as_str(), session.caret().offset), ("라마바", 0));
}

/// macOS의 두벌식은 방금 친 글자를 지울 때 자모를 하나씩 뺀 글자로 바꿔 넣고, 다 빠진 뒤에 지우기를 보낸다. 실제 글쇠로 "한글"을 치고 지우며 적은 차례다(macOS 26, 2026-12-29).
#[test]
fn 입력기가_자모를_빼며_지운_것도_지우기_하나로_돌아온다() {
    let mut session = sample();
    session.move_to(at(1, 0), false);
    type_hangul(&mut session, 0);
    assert_eq!(texts(&session)[1], "한글라마바");
    let mut time = 1000;
    let mut next = || {
        time += 100;
        ms(time)
    };
    session.erase_over(1..2, "그", next()).unwrap();
    session.erase_over(1..2, "ㄱ", next()).unwrap();
    session.erase_over(1..2, "ㄱ", next()).unwrap();
    session.erase(false, next()).unwrap();
    session.erase(false, next()).unwrap();
    assert_eq!(texts(&session)[1], "라마바");
    assert!(session.undo());
    assert_eq!(texts(&session)[1], "한글라마바");
    assert_eq!((session.selection(), session.caret().offset), (None, 2));
    assert!(session.undo());
    assert_eq!(texts(&session)[1], "라마바");
}

/// 되살린 것이 골라져 있으면 다음에 친 글이 그것을 다시 지운다.
#[test]
fn 지운_것을_되돌리면_고르지_않은_채로_지우기_전의_커서에_있다() {
    for forward in [false, true] {
        // 문단을 합친 것
        let mut session = sample();
        let start = if forward { at(0, 4) } else { at(1, 0) };
        let before = texts(&session);
        session.move_to(start.clone(), false);
        session.erase(forward, ms(0)).unwrap();
        assert_eq!(texts(&session).len(), before.len() - 1);
        assert!(session.undo());
        assert_eq!((session.selection(), session.caret()), (None, &start));
        session.type_text("X", ms(2000)).unwrap();
        assert_eq!(texts(&session).len(), before.len(), "문단이 다시 붙지 않는다");
        // 글자처럼 놓인 표를 지운 것
        let mut session = sample();
        let table = session.document().sections[0].paragraphs[2].clone();
        let (at_table, _) = table.controls().next().expect("표본의 셋째 문단에는 표가 있다");
        let start = at(2, if forward { at_table } else { at_table + 1 });
        session.move_to(start.clone(), false);
        session.erase(forward, ms(0)).unwrap();
        assert_eq!(session.document().sections[0].paragraphs[2].controls().count(), 0);
        assert!(session.undo());
        assert_eq!((session.selection(), session.caret()), (None, &start));
        session.type_text("X", ms(2000)).unwrap();
        assert_eq!(session.document().sections[0].paragraphs[2].controls().count(), 1);
    }
}

#[test]
fn 쉬거나_움직이거나_문단을_합치거나_고른_글을_지우면_지운_기록이_나뉜다() {
    let undo_count = |act: &dyn Fn(&mut Session)| {
        let mut session = sample();
        session.move_to(at(1, 3), false);
        session.erase(false, ms(0)).unwrap();
        act(&mut session);
        session.erase(false, ms(1500)).unwrap();
        std::iter::from_fn(|| session.undo().then_some(())).count()
    };
    assert_eq!(undo_count(&|_| {}), 2, "1초 넘게 쉼");
    assert_eq!(undo_count(&|s| s.erase(false, ms(900)).unwrap()), 1);
    let moved = |s: &mut Session| {
        s.erase(false, ms(900)).unwrap();
        s.move_caret(Motion::Left, false);
        s.move_caret(Motion::Right, false);
    };
    assert_eq!(undo_count(&moved), 2);
    // 두 글자를 더 지워 빈 문단이 되면, 다음 지우기는 앞 문단과 합친다.
    let joined = |s: &mut Session| {
        s.erase(false, ms(700)).unwrap();
        s.erase(false, ms(800)).unwrap();
        s.erase(false, ms(900)).unwrap();
    };
    assert_eq!(undo_count(&joined), 3);
    let selected = |s: &mut Session| {
        s.move_caret(Motion::Left, true);
        s.erase(false, ms(900)).unwrap();
    };
    assert_eq!(undo_count(&selected), 3);
    // 지운 뒤에 친 글은 새 기록이다.
    assert_eq!(undo_count(&|s| s.type_text("글", ms(900)).unwrap()), 3);
}

#[test]
fn 조합_중에_다른_곳을_누르면_그_자리에서_확정된다() {
    let mut session = sample();
    session.move_to(at(1, 0), false);
    session.set_composing("한", ms(0)).unwrap();
    session.move_to(at(3, 1), false);
    assert_eq!((texts(&session)[1].as_str(), session.composing()), ("한라마바", None));
    assert_eq!(*session.caret(), at(3, 1));
    session.move_to(at(1, 0), false);
    session.set_composing("글", ms(0)).unwrap();
    session.select_all();
    assert_eq!(texts(&session)[1], "글한라마바");
    assert_eq!(session.selection().unwrap(), at(0, 1)..at(3, 3));
}

#[test]
fn 선택한_글_위에서_조합하면_바꿔_치고_한_번에_되돌린다() {
    let mut session = sample();
    session.move_to(at(1, 0), false);
    session.move_to(at(1, 2), true);
    session.set_composing("ㅎ", ms(0)).unwrap();
    assert_eq!(screen(&mut session), "가나다ㅎ바표 사아자");
    session.type_text("하", ms(100)).unwrap();
    assert_eq!(texts(&session)[1], "하바");
    assert!(session.undo());
    assert!(!session.is_modified());
}

/// "가", 단 설정, "나"가 한 문단에 있다. 단 설정은 지울 수 없다.
fn columns_between() -> Session {
    let body = r#"<hp:t>가</hp:t><hp:ctrl><hp:colPr type="NEWSPAPER" colCount="2"/></hp:ctrl><hp:t>나</hp:t>"#;
    Session::from_bytes(&hwpx(&[("<hp:t>앞</hp:t>", &[]), (body, &[])]), fonts()).unwrap()
}

#[test]
fn 지울_수_없는_것을_고른_채로는_조합을_시작하지_않는다() {
    let mut session = columns_between();
    session.move_to(at(1, 0), false);
    session.move_to(at(1, 3), true);
    assert!(session.set_composing("ㅎ", ms(0)).is_err());
    assert_eq!(session.composing(), None);
    assert!(session.type_text("a", ms(0)).is_err());
    assert!(!session.is_modified());
}

#[test]
fn 표가_든_문단에도_글을_넣고_표는_글자처럼_지운다() {
    let mut session = sample();
    // "표 " 뒤에 표가 있다.
    session.move_to(at(2, 3), false);
    session.type_text("뒤", ms(0)).unwrap();
    assert_eq!(texts(&session)[2], "표 뒤");
    session.move_caret(Motion::Left, false);
    session.delete_backward().unwrap();
    let paragraph = session.document().paragraph(&at(2, 0).path).unwrap().clone();
    assert_eq!((paragraph.controls().count(), paragraph.len()), (0, 3));
    session.undo();
    assert_eq!(
        session.document().paragraph(&at(2, 0).path).unwrap().controls().count(),
        1
    );
}

#[test]
fn 이모지는_한_글자로_움직이고_지운다() {
    let mut session = sample();
    session.move_to(at(1, 1), false);
    // 가족 이모지는 문자 다섯 개가 이어진 한 글자다.
    session.type_text("👨‍👩‍👧😀", ms(0)).unwrap();
    let after = session.caret().offset;
    session.move_caret(Motion::Left, false);
    session.move_caret(Motion::Left, false);
    assert_eq!(session.caret().offset, 1);
    session.set_composing("한", ms(10)).unwrap();
    session.type_text("한", ms(20)).unwrap();
    assert_eq!(texts(&session)[1], "라한👨‍👩‍👧😀마바");
    session.move_to(at(1, after + 1), false);
    session.delete_backward().unwrap();
    session.delete_backward().unwrap();
    assert_eq!(texts(&session)[1], "라한마바");
}

#[test]
fn 문단_처음에서_지우면_앞_문단과_이어진다() {
    let mut session = sample();
    session.move_to(at(1, 0), false);
    session.delete_backward().unwrap();
    assert_eq!(texts(&session)[0], "가나다라마바");
    assert_eq!(*session.caret(), at(0, 4));
    session.undo();
    session.move_to(at(0, 4), false);
    session.delete_forward().unwrap();
    assert_eq!(texts(&session)[0], "가나다라마바");
    // 문서 처음에서는 아무 일도 없다. 구역 정보는 지워지지 않는다.
    session.move_caret(Motion::DocumentStart, false);
    session.delete_backward().unwrap();
    assert_eq!(texts(&session)[0], "가나다라마바");
    assert_eq!(session.selection(), None);
}

#[test]
fn 위아래로는_가로_위치를_지키며_움직인다() {
    let text = "<hp:t>가나다라마바사아자차카타</hp:t>";
    let bytes = hwpx(&[(text, &[]), ("<hp:t>가</hp:t>", &[]), (text, &[])]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    session.move_to(at(0, 6), false); // 첫 줄 다섯 글자 뒤(구역 정보가 한 자리)
    let mut offsets = vec![];
    for _ in 0..4 {
        session.move_caret(Motion::Down, false);
        offsets.push((session.caret().path.index(), session.caret().offset));
    }
    // 둘째 줄은 두 글자, 가운데 문단은 한 글자뿐이라 끝에 섰다가, 긴 줄에서 다섯 글자 자리로 돌아온다.
    assert_eq!(offsets, [(0, 13), (1, 1), (2, 5), (2, 12)]);
    session.move_caret(Motion::LineStart, true);
    assert_eq!(session.selection().unwrap(), at(2, 10)..at(2, 12));
}

#[test]
fn 조합_중에_명령을_실행하면_먼저_확정된다() {
    let mut session = sample();
    session.move_to(at(1, 3), false);
    session.set_composing("한", ms(0)).unwrap();
    session
        .run("text.insert", serde_json::json!({ "at": "s1/p4", "text": "!" }))
        .unwrap();
    assert_eq!(texts(&session)[1..], ["라마바한", "표 ", "사아자!"]);
    session.undo();
    assert_eq!(texts(&session)[1..], ["라마바한", "표 ", "사아자"]);
}

#[test]
fn 되돌릴_것이_없어도_버린_조합은_화면과_저장에서_사라진다() {
    for redo in [false, true] {
        let mut session = sample();
        session.move_to(at(1, 1), false);
        // 한 줄이 늘 만큼 길어서, 남으면 뒤 문단의 자리가 바뀐다.
        session.set_composing("가나다라마바사아자차카타", ms(0)).unwrap();
        assert_ne!(screen(&mut session), "가나다라마바표 사아자");
        assert!(!if redo { session.redo() } else { session.undo() });
        assert_eq!(screen(&mut session), "가나다라마바표 사아자");
        assert!(!session.is_modified() && session.to_bytes().unwrap().0 == sample_bytes());
    }
}

#[test]
fn 조합_중에_스크립트를_부르면_아무것도_바꾸지_않고_거절한다() {
    let mut session = sample();
    session.move_to(at(1, 3), false);
    session.set_composing("한", ms(0)).unwrap();
    let ops = serde_json::json!([{ "do": "text.insert", "with": { "at": "s1/p4", "text": "!" } }]);
    let script = serde_json::json!({ "rev": session.revision(), "ops": ops });
    let refused = session.run_script(serde_json::from_value(script).unwrap());
    assert!(matches!(refused, Err(doocom_engine::ScriptError::Unsaved)));
    assert!(session.composing() == Some("한") && !session.is_modified() && !session.can_undo());
}

#[test]
fn 지우기는_앞서_친_글과_따로_되돌려진다() {
    let mut session = sample();
    session.move_to(at(1, 3), false);
    session.type_text("ab", ms(10_000)).unwrap();
    session.delete_backward().unwrap();
    session.undo();
    assert_eq!(texts(&session)[1], "라마바ab");
    session.undo();
    assert_eq!(texts(&session)[1], "라마바");
}

#[test]
fn 조합은_시작한_때를_기준으로_앞_글자와_묶인다() {
    // 앞 글자를 치고 조합을 시작할 때까지 쉰 시간, 한 글자를 조합하는 데 걸린 시간, 한 번 되돌린 뒤의 글
    for (pause, composing, expected) in [(300, 2_000, "라마바"), (5_000, 100, "라마바가")] {
        let mut session = sample();
        session.move_to(at(1, 3), false);
        session.type_text("가", ms(10_000)).unwrap();
        let start = 10_000 + pause;
        session.set_composing("ㅎ", ms(start)).unwrap();
        session.set_composing("한", ms(start + composing)).unwrap();
        // 다른 곳을 누르면 그대로 확정된다.
        session.commit_composing();
        assert_eq!(texts(&session)[1], "라마바가한");
        session.undo();
        assert_eq!(texts(&session)[1], expected);
    }
}

#[test]
fn 고른_글을_천천히_조합해_바꿔도_한_번에_되돌려진다() {
    let mut session = sample();
    session.move_to(at(1, 0), false);
    session.move_to(at(1, 3), true);
    session.set_composing("ㅎ", ms(0)).unwrap();
    session.set_composing("한", ms(3_000)).unwrap();
    session.type_text("한", ms(3_000)).unwrap();
    assert_eq!(texts(&session)[1], "한");
    session.undo();
    assert_eq!(texts(&session)[1], "라마바");
}

#[test]
fn 고른_글을_바꿔_치면_지운_글의_모양을_따른다() {
    // 둘째 문단: "나"는 모양 0, "라"는 모양 1
    let body = r#"<hp:t>나</hp:t></hp:run><hp:run charPrIDRef="1"><hp:t>라</hp:t>"#;
    let open = || {
        let mut session = Session::from_bytes(&hwpx(&[("<hp:t>가</hp:t>", &[]), (body, &[])]), fonts()).unwrap();
        session.move_to(at(1, 1), false);
        session.move_to(at(1, 2), true);
        session
    };
    let shapes = |paragraph: &doocom_model::paragraph::Paragraph| {
        (0..paragraph.len())
            .map(|at| paragraph.shape_at(at).0)
            .collect::<Vec<_>>()
    };
    let mut session = open();
    session.type_text("새글", ms(0)).unwrap();
    assert_eq!(shapes(session.document().paragraph(&at(1, 0).path).unwrap()), [0, 1, 1]);

    // 한글은 조합을 시작할 때 고른 글을 먼저 지우고, 확정은 나중에 온다.
    let mut session = open();
    session.set_composing("새", ms(0)).unwrap();
    let on_screen: Vec<_> = session.pages().iter().flat_map(|page| page.lines().to_vec()).collect();
    assert_eq!(shapes(&on_screen[1].paragraph), [0, 1]);
    session.type_text("새", ms(100)).unwrap();
    session.type_text("글", ms(200)).unwrap();
    assert_eq!(shapes(session.document().paragraph(&at(1, 0).path).unwrap()), [0, 1, 1]);

    // 지우기만 하고 다른 곳에 다녀오면 앞 글자를 따른다.
    let mut session = open();
    session.set_composing("새", ms(0)).unwrap();
    session.set_composing("", ms(50)).unwrap();
    session.move_to(at(0, 1), false);
    session.move_to(at(1, 1), false);
    session.type_text("새", ms(100)).unwrap();
    assert_eq!(shapes(session.document().paragraph(&at(1, 0).path).unwrap()), [0, 0]);
}

/// 구역 정보까지 31자리. 줄은 0, 11, 21에서 시작한다.
const THREE_LINES: &str = "<hp:t>가나다라마바사아자차카타파하거너더러머버서어저처커터퍼허고노</hp:t>";

#[test]
fn 줄_끝을_누르면_그_줄에_커서가_보이고_거기에_글이_들어간다() {
    let mut session = Session::from_bytes(&hwpx(&[(THREE_LINES, &[])]), fonts()).unwrap();
    session.move_to_point(0, 11_500.0, 2_100.0, false);
    assert_eq!(
        (session.caret().offset, session.caret_place().unwrap().top),
        (11, 2_000.0)
    );
    // 거기서 아래로 가면 바로 다음 줄이다.
    session.move_caret(Motion::Down, false);
    assert_eq!(
        (session.caret().offset, session.caret_place().unwrap().top),
        (21, 3_600.0)
    );
    session.move_caret(Motion::LineStart, false);
    assert_eq!(
        (session.caret().offset, session.caret_place().unwrap().top),
        (11, 3_600.0)
    );
    session.move_caret(Motion::LineEnd, false);
    assert_eq!(
        (session.caret().offset, session.caret_place().unwrap().top),
        (21, 3_600.0)
    );
    session.type_text("!", ms(0)).unwrap();
    assert_eq!(session.caret().offset, 22);
    assert!(texts(&session)[0].contains("버!서"));
}

#[test]
fn 위아래로_거듭_가면_줄을_건너뛰지_않고_끝에_닿는다() {
    let mut session = Session::from_bytes(&hwpx(&[(THREE_LINES, &[])]), fonts()).unwrap();
    let mut walk = |motion: Motion| {
        let mut tops = vec![];
        for _ in 0..3 {
            tops.push(session.caret_place().unwrap().top);
            session.move_caret(motion, false);
        }
        tops
    };
    walk(Motion::DocumentEnd);
    assert_eq!(walk(Motion::Up), [5_200.0, 3_600.0, 2_000.0]);
    walk(Motion::DocumentStart);
    assert_eq!(walk(Motion::Down), [2_000.0, 3_600.0, 5_200.0]);
}

#[test]
fn 담을_수_없는_글자는_조합_중에도_자리를_차지하지_않는다() {
    let mut session = sample();
    session.move_to(at(1, 3), false);
    let place = session.caret_place().unwrap();
    session.set_composing("\u{1}", ms(0)).unwrap();
    assert_eq!(session.composing(), None);
    assert_eq!(session.caret_place().unwrap(), place);
    session.set_composing("\u{1}한", ms(0)).unwrap();
    assert_eq!(session.composing(), Some("한"));
}

#[test]
fn 형광펜_속의_글을_바꿔_치면_형광펜_안에_같은_모양으로_들어간다() {
    // 가[나다], "나다"는 모양 1. 자리는 가 0, 시작 표시 1, 나 2, 다 3, 끝 표시 4
    let body = r#"<hp:t>가<hp:markpenBegin color="FFFF00"/></hp:t></hp:run><hp:run charPrIDRef="1"><hp:t>나다<hp:markpenEnd/></hp:t>"#;
    let marked = |session: &Session| {
        let paragraph = session.document().paragraph(&at(1, 0).path).unwrap().clone();
        let text: String = paragraph
            .units()
            .iter()
            .map(|unit| {
                if *unit == 0xFFFC {
                    '|'
                } else {
                    char::from_u32((*unit).into()).unwrap()
                }
            })
            .collect();
        let shape = paragraph.shape_at(text.chars().position(|c| c == '새').unwrap()).0;
        (text, shape)
    };
    // 화살표로 고르면 시작 표시까지 골라진다. 뒤에서 앞으로 골라도 같다.
    for (from, to, expected) in [
        (1, 3, "가|새다|"),
        (3, 1, "가|새다|"),
        (2, 3, "가|새다|"),
        (1, 5, "가새"),
        (0, 3, "새|다|"),
    ] {
        for composing in [false, true] {
            let mut session = Session::from_bytes(&hwpx(&[("<hp:t>가</hp:t>", &[]), (body, &[])]), fonts()).unwrap();
            session.move_to(at(1, from), false);
            session.move_to(at(1, to), true);
            if composing {
                session.set_composing("새", ms(0)).unwrap();
            }
            session.type_text("새", ms(1)).unwrap();
            let shape = u32::from(from.min(to) > 0);
            assert_eq!(
                marked(&session),
                (expected.to_owned(), shape),
                "{from}..{to} 조합 {composing}"
            );
        }
    }
}

/// macOS의 두벌식이 보내는 차례: 자모를 넣고, 넣은 글자를 바꿔 넣기를 되풀이한다.
fn type_by_replacing(session: &mut Session, at: usize, steps: &[(&str, u64)]) {
    session.type_text(steps[0].0, ms(steps[0].1)).unwrap();
    for (text, when) in &steps[1..] {
        session.type_over(at..at + 1, text, ms(*when)).unwrap();
    }
}

#[test]
fn 입력기가_바꿔_넣은_글자는_아무리_천천히_쳐도_한_번에_되돌려진다() {
    let mut session = sample();
    session.move_to(at(1, 1), false);
    session.move_to(at(1, 3), true);
    // 자모 사이를 1초 넘게 쉰다. 한 글자 안에서는 끊기지 않는다.
    type_by_replacing(&mut session, 1, &[("ㅅ", 0), ("새", 5_000)]);
    assert_eq!(
        (texts(&session)[1].as_str(), session.caret().clone()),
        ("라새", at(1, 2))
    );
    // 다음 글자는 쉰 시간으로 묶을지 정한다.
    type_by_replacing(&mut session, 2, &[("ㄱ", 5_300), ("글", 5_600)]);
    type_by_replacing(&mut session, 3, &[("ㅎ", 9_000), ("한", 9_200)]);
    let mut seen = vec![texts(&session)[1].clone()];
    while session.undo() {
        seen.push(texts(&session)[1].clone());
    }
    assert_eq!(seen, ["라새글한", "라새글", "라마바"]);
}

#[test]
fn 앞서_친_글을_나중에_바꾸면_따로_되돌려진다() {
    let mut session = sample();
    session.move_to(at(1, 3), false);
    session.type_text("한", ms(0)).unwrap();
    session.move_to(at(1, 4), false);
    // 커서를 옮긴 뒤의 한자 변환
    session.type_over(3..4, "韓", ms(100)).unwrap();
    session.undo();
    assert_eq!(texts(&session)[1], "라마바한");
    // 바꿀 수 없는 범위면 선택도 그대로다.
    let mut session = columns_between();
    session.move_to(at(1, 1), false);
    assert!(session.type_over(0..3, "가", ms(200)).is_err());
    assert_eq!((session.caret().clone(), session.selection()), (at(1, 1), None));
}

#[test]
fn 입력기가_같은_글자로_바꿔_넣어도_다음_글자가_그것을_지우지_않는다() {
    // macOS의 두벌식이 "안녕"을 넣는 차례다. "안"을 "안"으로 한 번 더 바꾼다.
    let mut session = sample();
    session.move_to(at(1, 0), false);
    type_by_replacing(&mut session, 0, &[("ㅇ", 0), ("아", 10), ("안", 20), ("안", 30)]);
    assert_eq!((session.caret().clone(), session.selection()), (at(1, 1), None));
    session.type_text("ㄴ", ms(40)).unwrap();
    assert_eq!(texts(&session)[1], "안ㄴ라마바");
    session.undo();
    assert_eq!(texts(&session)[1], "라마바");
}

#[test]
fn 되돌린_뒤에_치거나_바꾼_글은_남은_기록에_합쳐지지_않는다() {
    // 이어 치는 글과 입력기가 바꿔 넣는 글 모두
    for replacing in [false, true] {
        let mut session = sample();
        session.move_to(at(1, 3), false);
        session.type_text("한", ms(0)).unwrap();
        session.type_text("글", ms(2_000)).unwrap();
        session.undo();
        assert_eq!(texts(&session)[1], "라마바한");
        if replacing {
            session.type_over(3..4, "韓", ms(100)).unwrap();
        } else {
            session.type_text("자", ms(100)).unwrap();
        }
        session.undo();
        assert_eq!(texts(&session)[1], "라마바한");
    }
}

#[test]
fn 떠_있는_개체는_한_번에_지워지지_않고_먼저_골라진다() {
    for forward in [false, true] {
        let mut session = workshop();
        let shape =
            json!({ "at": "s1/p2@3", "kind": "rectangle", "width": "10pt", "height": "10pt", "as_character": false });
        session.run("shape.insert", shape).unwrap();
        let start = Position {
            path: ParagraphPath::body(0, 1),
            offset: if forward { 3 } else { 4 },
        };
        let delete = |session: &mut Session| match forward {
            true => session.delete_forward().unwrap(),
            false => session.delete_backward().unwrap(),
        };
        session.move_to(start, false);
        let (before, recorded) = (session.document().clone(), session.recorded());
        delete(&mut session);
        assert!(*session.document() == before && session.recorded() == recorded);
        assert!(matches!(session.selected(), Selected::Object { .. }));
        delete(&mut session);
        assert_eq!(
            session
                .document()
                .paragraph(&ParagraphPath::body(0, 1))
                .unwrap()
                .plain_text(),
            "바사 아자차"
        );
        assert!(session.geometry(0).objects.iter().all(|own| own.kind != "rectangle"));
    }
    // 글자처럼 취급하는 그림은 글자 하나다. 보이는 곳이 커서 옆이므로 바로 지운다.
    let mut session = workshop();
    session.move_to(
        Position {
            path: ParagraphPath::body(0, 4),
            offset: 3,
        },
        false,
    );
    session.delete_backward().unwrap();
    assert!(matches!(session.selected(), Selected::Caret { .. }) && session.can_undo());
}

#[test]
fn 숨은_표시가_사이에_있어도_떠_있는_개체를_먼저_고른다() {
    for forward in [false, true] {
        let mut session = workshop();
        let shape =
            json!({ "at": "s1/p2@3", "kind": "rectangle", "width": "10pt", "height": "10pt", "as_character": false });
        session.run("shape.insert", shape).unwrap();
        for at in ["s1/p2@3", "s1/p2@5"] {
            session
                .run("field.bookmark", json!({ "at": at, "name": format!("표시 {at}") }))
                .unwrap();
        }
        // 바사_[책갈피][도형][책갈피]아자차
        let offset = if forward { 3 } else { 6 };
        let path = ParagraphPath::body(0, 1);
        session.move_to(Position { path, offset }, false);
        let before = session.document().clone();
        match forward {
            true => session.delete_forward().unwrap(),
            false => session.delete_backward().unwrap(),
        }
        assert!(*session.document() == before, "{forward}");
        assert!(matches!(session.selected(), Selected::Object { .. }), "{forward}");
    }
}

#[test]
fn 낱말과_줄을_지우는_글쇠는_사이에_달린_떠_있는_개체를_남긴다() {
    let floating = |own: &mut Session| {
        own.geometry(0)
            .objects
            .iter()
            .filter(|own| own.kind == "rectangle")
            .count()
    };
    let ready = || {
        let mut session = workshop();
        let shape =
            json!({ "at": "s1/p2@4", "kind": "rectangle", "width": "10pt", "height": "10pt", "as_character": false });
        session.run("shape.insert", shape).unwrap();
        let path = ParagraphPath::body(0, 1);
        session.move_to(
            Position {
                path: path.clone(),
                offset: 3,
            },
            false,
        );
        session.move_to(Position { path, offset: 7 }, true);
        session
    };
    let mut session = ready();
    session.delete_passed().unwrap();
    assert_eq!(
        (texts(&session)[1].clone(), floating(&mut session)),
        ("바사 ".to_owned(), 1)
    );
    assert!(session.undo());
    assert_eq!(
        (texts(&session)[1].clone(), floating(&mut session)),
        ("바사 아자차".to_owned(), 1)
    );
    // 사람이 고른 것이면 고른 대로 모두 지운다.
    let mut session = ready();
    session.delete_forward().unwrap();
    assert_eq!(
        (texts(&session)[1].clone(), floating(&mut session)),
        ("바사 ".to_owned(), 0)
    );
}
