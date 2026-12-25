//! 커서를 옮기고 고르기. 기대값은 손으로 만든 문서(`workshop`)의 짜임에서 왔다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{Motion, Selected, Session};
use doocom_model::position::Position;
use serde_json::{Value, json};
use std::time::Duration;

fn run(session: &mut Session, id: &str, params: Value) {
    session
        .run(id, params.clone())
        .unwrap_or_else(|error| panic!("{id} {params}: {error}"));
}

fn every(session: &Session) -> Vec<String> {
    session
        .document()
        .every_paragraph()
        .map(|(_, own)| own.plain_text())
        .collect()
}

fn place(session: &Session) -> String {
    match session.selected() {
        Selected::Caret { at } => at.to_string(),
        other => format!("{other:?}"),
    }
}

/// `s1/p4/t1/r1c1/p1@0` 꼴의 자리에 커서를 둔다.
fn put(session: &mut Session, at: &str) {
    let (path, offset) = at.split_once('@').unwrap();
    let path = address(path).resolve(session.document()).unwrap();
    let offset = offset.parse().unwrap();
    session.move_to(Position { path, offset }, false);
}

/// `motion`으로 거듭 옮기며 선 문단들
fn walk(session: &mut Session, motion: Motion, steps: usize) -> Vec<String> {
    let mut out = vec![];
    for _ in 0..steps {
        session.move_caret(motion, false);
        let at = place(session);
        out.push(at.split('@').next().unwrap().to_owned());
    }
    out
}

#[test]
fn 위아래로_표에_들어가_줄을_따라_내려가고_나온다() {
    let mut session = workshop();
    put(&mut session, "s1/p3@0");
    let table = |cell: &str| format!("s1/p4/t1/{cell}/p1");
    let down = [table("r1c1"), table("r2c1"), table("r3c1"), "s1/p5".into()];
    assert_eq!(walk(&mut session, Motion::Down, 4), down);
    let up = [table("r3c1"), table("r2c1"), table("r1c1"), "s1/p3".into()];
    assert_eq!(walk(&mut session, Motion::Up, 4), up);
    // 셋째 칸의 첫 줄과 둘째 줄은 합쳐져 있다.
    put(&mut session, "s1/p4/t1/r1c3/p1@0");
    assert_eq!(walk(&mut session, Motion::Down, 1), [table("r3c3")]);
    assert_eq!(walk(&mut session, Motion::Up, 2), [table("r1c3"), "s1/p3".into()]);
}

#[test]
fn 칸에_줄이_여럿이면_옆_칸이_아니라_다음_줄로_간다() {
    let mut session = workshop();
    put(&mut session, "s1/p4/t1/r2c1/p1@1");
    session.type_text("\n둘\n셋", Duration::ZERO).unwrap();
    put(&mut session, "s1/p4/t1/r2c1/p1@0");
    let cell = |paragraph: usize| format!("s1/p4/t1/r2c1/p{paragraph}");
    let down = [cell(2), cell(3), "s1/p4/t1/r3c1/p1".into()];
    assert_eq!(walk(&mut session, Motion::Down, 3), down);
    assert_eq!(walk(&mut session, Motion::Up, 3), [cell(3), cell(2), cell(1)]);
}

#[test]
fn 문서가_표로_끝나면_표_뒤로_나온다() {
    let mut session = workshop();
    run(
        &mut session,
        "text.delete",
        json!({ "from": "s1/p4@1", "to": "s1/p7@1", "objects": true }),
    );
    put(&mut session, "s1/p4/t1/r3c1/p1@0");
    session.move_caret(Motion::Down, false);
    assert_eq!(place(&session), "s1/p4@1", "여기서 글을 이어 쓸 수 있어야 한다");
    session.move_caret(Motion::Up, false);
    assert!(place(&session).starts_with("s1/p4/t1/r3"));
}

/// 칸의 순서는 줄마다 왼쪽부터다. 합친 칸은 한 번만 지난다.
const CELLS: [&str; 7] = ["r1c1", "r1c3", "r2c1", "r2c2", "r3c1", "r3c2", "r3c3"];

#[test]
fn 좌우_화살표는_칸의_끝에서_옆_칸으로_간다() {
    let mut session = workshop();
    put(&mut session, "s1/p4/t1/r1c1/p1@0");
    let mut stops = vec![place(&session)];
    loop {
        session.move_caret(Motion::Right, false);
        if stops.last() == Some(&place(&session)) {
            break;
        }
        stops.push(place(&session));
    }
    let mut cells: Vec<_> = stops.iter().map(|at| at.split('/').nth(3).unwrap()).collect();
    cells.dedup();
    assert_eq!(cells, CELLS);
    for at in stops.iter().rev().skip(1) {
        session.move_caret(Motion::Left, false);
        assert_eq!(place(&session), *at);
    }
}

#[test]
fn 칸의_처음과_끝에서_지워도_옆_칸은_그대로다() {
    let mut session = workshop();
    let before = every(&session);
    put(&mut session, "s1/p4/t1/r2c1/p1@0");
    session.delete_backward().unwrap();
    put(&mut session, "s1/p4/t1/r1c1/p1@2");
    session.delete_forward().unwrap();
    assert_eq!(every(&session), before);
}

#[test]
fn 다음_칸으로_가기는_합친_칸을_한_번씩_지난다() {
    let mut session = workshop();
    put(&mut session, "s1/p4/t1/r1c1/p1@1");
    let mut seen = vec!["r1c1".to_owned()];
    while session.step_cell(true) {
        seen.push(place(&session).split('/').nth(3).unwrap().to_owned());
    }
    assert_eq!(seen, CELLS);
    while session.step_cell(false) {
        assert_eq!(seen.pop().as_deref(), place_after(&session));
    }
    put(&mut session, "s1/p1@0");
    assert!(!session.step_cell(true), "표 밖이다");
}

fn place_after(session: &Session) -> Option<&'static str> {
    let at = place(session);
    let here = CELLS.iter().position(|cell| at.contains(cell)).unwrap();
    CELLS.get(here + 1).copied()
}

#[test]
fn 고르기를_늘려_다른_칸에_닿으면_셀_블록이_된다() {
    let mut session = workshop();
    put(&mut session, "s1/p4/t1/r2c1/p1@0");
    session.move_caret(Motion::Right, true);
    assert!(
        matches!(session.selected(), Selected::Text { .. }),
        "칸 안에서는 글이다"
    );
    session.move_caret(Motion::Down, true);
    let Selected::Cells { cells, .. } = session.selected() else {
        panic!("{:?}", session.selected())
    };
    assert_eq!(String::from(cells), "r2c1:r3c1");
    // 칸의 끝에서 →로 늘려도 옆 칸의 글이 섞이지 않는다.
    put(&mut session, "s1/p4/t1/r2c1/p1@2");
    session.move_caret(Motion::Right, true);
    assert_eq!(place(&session), "s1/p4/t1/r2c1/p1@2");
}

#[test]
fn 보이지_않는_표시만_고른_것은_고르지_않은_것이다() {
    let mut session = workshop_with_fields();
    let (path, own) = session
        .document()
        .paragraphs()
        .nth(7)
        .map(|(path, own)| (path, own.clone()))
        .unwrap();
    // 링크의 끝과 책갈피가 나란히 있다.
    let bookmark = own.units().windows(2).position(|two| two == [0xFFFC, 0xFFFC]).unwrap();
    let at = |offset| Position {
        path: path.clone(),
        offset,
    };
    session.move_to(at(bookmark + 1), false);
    session.move_to(at(bookmark + 2), true);
    assert_eq!(session.selection(), None);
    let before = every(&session);
    session.delete_backward().unwrap();
    assert_ne!(every(&session), before, "고른 것이 없으니 앞의 글자를 지운다");
}

#[test]
fn 더_갈_줄이_없으면_줄의_끝으로_가고_고른_것에서는_그_바깥으로_나간다() {
    let mut session = workshop();
    let start = {
        session.move_caret(Motion::DocumentStart, false);
        place(&session)
    };
    session.move_caret(Motion::Right, false);
    session.move_caret(Motion::Right, false);
    let inside = place(&session);
    session.move_caret(Motion::Up, false);
    assert_eq!(place(&session), start);
    session.move_caret(Motion::Down, false);
    assert!(place(&session).starts_with("s1/p2@"));
    session.move_caret(Motion::Up, false);
    assert_eq!(place(&session), inside, "가로 자리는 잊지 않는다");
    put(&mut session, "s1/p7@0");
    session.move_caret(Motion::Down, true);
    assert!(
        matches!(session.selected(), Selected::Text { .. }),
        "마지막 줄에서 ⇧↓는 끝까지 고른다"
    );
    // 2번에서 3번 문단까지 고르면 커서는 3번에 있다. 위로는 2번의 위, 아래로는 3번의 아래(표)다.
    let select = |session: &mut Session| {
        put(session, "s1/p2@0");
        session.move_caret(Motion::Down, true);
    };
    select(&mut session);
    session.move_caret(Motion::Up, false);
    assert!(place(&session).starts_with("s1/p1@"));
    select(&mut session);
    session.move_caret(Motion::Down, false);
    assert!(place(&session).starts_with("s1/p4/t1/r1c1/"));
}

/// 빈 누름틀과, 안내문이 글로 든 누름틀(`FIELDS`)
#[test]
fn 안내문은_어디를_눌러도_누름틀_안이다() {
    let empty = FIELDS.0.replace("<hp:t>이름 쓰기</hp:t>", "");
    for field in [FIELDS.0, &empty] {
        let bytes = workshop_bytes(&[field, FIELDS.1]);
        let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
        // "이름 " 다음이 누름틀이다. 안내문 "이름 쓰기"는 한 글자가 1000, 빈칸이 500 안팎이다.
        put(&mut session, "s1/p8@3");
        let before = session.caret_place().unwrap();
        put(&mut session, "s1/p8@4");
        let inside = session.caret_place().unwrap();
        assert_eq!(before, inside, "커서는 안내문 앞에 보인다");
        for x in [100.0, 900.0, 2500.0, 3900.0] {
            session.move_to_point(before.page, before.x + x, before.top + 100.0, false);
            assert_eq!(place(&session), "s1/p8@4", "{x}");
        }
        session.type_text("김", Duration::ZERO).unwrap();
        assert!(every(&session).iter().any(|own| own.starts_with("이름 김")));
        let fields = session.fields(None, 100, None).unwrap().fields;
        assert_eq!(fields.iter().find(|own| own.name == "성명").unwrap().text, "김");
        // 왼쪽 화살표도 오른쪽 화살표가 선 곳들에 선다.
        while session.undo() {}
        put(&mut session, "s1/p8@2");
        let mut way = vec![place(&session)];
        for _ in 0..4 {
            session.move_caret(Motion::Right, false);
            way.push(place(&session));
        }
        for at in way.iter().rev().skip(1) {
            session.move_caret(Motion::Left, false);
            assert_eq!(place(&session), *at);
        }
    }
}

#[test]
fn 옛한글과_이모지의_가운데에는_커서가_서지_않는다() {
    // 두 단위인 이모지, 자모 셋으로 적은 한 음절, 네 사람이 이어진 이모지
    for letter in ["😀", "\u{1112}\u{119E}\u{11AB}", "👨\u{200D}👩\u{200D}👧\u{200D}👦"] {
        let mut session = workshop();
        put(&mut session, "s1/p2@0");
        session.type_text(letter, Duration::ZERO).unwrap();
        let width = letter.encode_utf16().count();
        let edges = ["s1/p2@0".to_owned(), format!("s1/p2@{width}")];
        put(&mut session, &edges[0]);
        let left = session.caret_place().unwrap();
        put(&mut session, &edges[1]);
        let right = session.caret_place().unwrap();
        for step in 0..=10 {
            let x = left.x + (right.x - left.x) * f64::from(step) / 10.0;
            session.move_to_point(left.page, x, left.top + 100.0, false);
            assert!(edges.contains(&place(&session)), "{letter} {step} {}", place(&session));
        }
        // 위 문단에서 내려와도 같다.
        session.move_to_point(left.page, right.x, left.top + 100.0, false);
        session.move_caret(Motion::Up, false);
        session.move_caret(Motion::Down, false);
        assert_eq!(place(&session), edges[1]);
    }
}

#[test]
fn 본문에서_표나_상자_안까지_고르면_그것을_통째로_고른다() {
    // 2번 문단에서 표의 둘째 줄까지, 그리고 거꾸로 표 안에서 5번 문단까지
    for (from, to, expected) in [
        ("s1/p2@1", "s1/p4/t1/r2c1/p1@1", ("s1/p2@1", "s1/p4@1")),
        ("s1/p4/t1/r2c1/p1@1", "s1/p2@1", ("s1/p2@1", "s1/p4@1")),
        ("s1/p4/t1/r2c1/p1@1", "s1/p5@1", ("s1/p4@0", "s1/p5@1")),
        ("s1/p6/n1/p1@1", "s1/p7@1", ("s1/p6@2", "s1/p7@1")),
    ] {
        let mut session = workshop();
        put(&mut session, from);
        let (path, offset) = to.split_once('@').unwrap();
        let path = address(path).resolve(session.document()).unwrap();
        let offset = offset.parse().unwrap();
        session.move_to(Position { path, offset }, true);
        let Selected::Text { from: start, to: end } = session.selected() else {
            panic!("{:?}", session.selected())
        };
        assert_eq!((&start.to_string()[..], &end.to_string()[..]), expected);
        // 고른 것은 지우거나 바꿔 칠 수 있고, 한 번에 되돌려진다.
        let before = every(&session);
        session.type_text("새", Duration::ZERO).unwrap();
        assert!(every(&session).iter().any(|own| own.contains('새')));
        assert!(session.undo());
        assert_eq!(every(&session), before);
    }
}

#[test]
fn 칸_밖으로_끌었다가_돌아오면_칸_안의_글만_고른다() {
    let mut session = workshop();
    put(&mut session, "s1/p4/t1/r2c1/p1@0");
    let inside = session.caret().clone();
    let outside = address("s1/p5").resolve(session.document()).unwrap();
    session.move_to(
        Position {
            path: outside,
            offset: 1,
        },
        true,
    );
    session.move_to(
        Position {
            offset: 1,
            ..inside.clone()
        },
        true,
    );
    assert_eq!(
        session.selection(),
        Some(inside.clone()..Position { offset: 1, ..inside })
    );
}

#[test]
fn 모두_고르면_구역이_여럿이어도_지우고_치고_꾸민다() {
    let two = || {
        let mut session = workshop();
        run(&mut session, "section.split", json!({ "at": "s1/p6@0" }));
        assert_eq!(session.document().sections.len(), 2);
        session.select_all();
        session
    };
    // 용지는 구역마다 다를 수 있어 구역은 남고, 글만 모두 없어진다.
    let mut session = two();
    let before = every(&session);
    session.type_text("새 글", Duration::ZERO).unwrap();
    assert_eq!(every(&session), ["새 글", ""]);
    assert!(session.undo());
    assert_eq!(every(&session), before, "되돌리기 한 번이다");
    session.select_all();
    session.delete_backward().unwrap();
    assert_eq!(every(&session), ["", ""]);
    // 구역이 나뉜 자리 자체는 지울 수 없다. 까닭을 말하고 아무것도 고르지 않은 채로 둔다.
    let mut session = two();
    put(&mut session, "s2/p1@0");
    let caret = session.caret().clone();
    assert!(session.delete_backward().unwrap_err().to_string().contains("구역"));
    assert_eq!((session.caret(), session.selection()), (&caret, None));
    // 모양도 두 구역에 모두 입힌다.
    let mut session = two();
    let Selected::Text { from, to } = session.selected() else {
        panic!("글이 아니다")
    };
    run(
        &mut session,
        "char.format",
        json!({ "from": from, "to": to, "set": { "size": "30pt" } }),
    );
    for at in ["s1/p1", "s1/p5", "s2/p1", "s2/p2"] {
        let formats = session.formats(&address(at), &address(at)).unwrap();
        assert_eq!(serde_json::to_value(formats).unwrap()["char"]["size"], "30pt", "{at}");
    }
    // 복사한 것에도 두 구역의 글이 모두 있다.
    session.select_all();
    let text = session.copy().unwrap().text();
    assert!(text.contains("가나다라마") && text.contains('끝'), "{text}");
}

/// 글자처럼 취급하지 않는 표는 줄에 들어 있지 않고 따로 놓인다. 보이는 차례대로 지나야 한다.
#[test]
fn 따로_놓인_표에도_위아래로_들어가고_나온다() {
    let floating = |xml: String| xml.replacen(r#"treatAsChar="1""#, r#"treatAsChar="0""#, 1);
    let mut session = Session::from_bytes(&patched(&workshop_bytes(&[]), floating, &[]), fonts()).unwrap();
    put(&mut session, "s1/p3@0");
    let table = |cell: &str| format!("s1/p4/t1/{cell}/p1");
    let down = [table("r1c1"), table("r2c1"), table("r3c1"), "s1/p5".into()];
    assert_eq!(walk(&mut session, Motion::Down, 4), down);
    let up = [table("r3c1"), table("r2c1"), table("r1c1"), "s1/p3".into()];
    assert_eq!(walk(&mut session, Motion::Up, 4), up);
}
