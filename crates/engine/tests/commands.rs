#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{Address, CommandError, Session, commands};
use doocom_model::paragraph::{ControlKind, Inline, has_inline};
use serde_json::json;

fn insert(session: &mut Session, at: &str, text: &str) -> Result<doocom_engine::Outcome, CommandError> {
    session.run("text.insert", json!({ "at": at, "text": text }))
}

fn delete(session: &mut Session, from: &str, to: &str) -> Result<doocom_engine::Outcome, CommandError> {
    session.run("text.delete", json!({ "from": from, "to": to }))
}

#[test]
fn 주소는_글로_적고_다시_읽어도_같다() {
    for text in ["s1/p12", "s2/p3@0", "s1/p1@57"] {
        assert_eq!(text.parse::<Address>().unwrap().to_string(), text);
    }
    for wrong in [
        "",
        "p1",
        "s0/p1",
        "s1/p0",
        "s1/p1@",
        "s1/p1@-1",
        "s1/p+1",
        "s1/p1@1@2",
        "S1/P1",
        "s1/p99999999999999999999999",
    ] {
        let error = wrong.parse::<Address>().unwrap_err().to_string();
        assert!(error.contains("s1/p12@5"), "어떻게 쓰는지 알려 줘야 한다: {error}");
    }
}

#[test]
fn 글을_넣고_지운다() {
    let mut session = sample();
    let outcome = insert(&mut session, "s1/p2@1", "!").unwrap();
    assert_eq!(
        (outcome.caret, outcome.changed),
        (address("s1/p2@2"), vec![address("s1/p2")])
    );
    insert(&mut session, "s1/p2", "끝").unwrap();
    assert_eq!(texts(&session)[1], "라!마바끝");
    delete(&mut session, "s1/p2@0", "s1/p2@2").unwrap();
    assert_eq!(texts(&session)[1], "마바끝");
    delete(&mut session, "s1/p2", "s1/p2").unwrap();
    assert_eq!(texts(&session)[1], "");
}

#[test]
fn 줄바꿈마다_새_문단이_되고_줄만_바꿀_수도_있다() {
    let mut session = sample();
    let outcome = insert(&mut session, "s1/p2@1", "1\r\n2\u{2028}3\n").unwrap();
    assert_eq!(texts(&session), ["가나다", "라1", "2\n3", "마바", "표 ", "사아자"]);
    assert_eq!(outcome.caret, address("s1/p4@0"));
    assert_eq!(outcome.changed, ["s1/p2", "s1/p3", "s1/p4"].map(address));
}

/// 구역 설정(용지)과 단 설정은 문단 맨 앞에 보이지 않게 놓여 있다. 어느 문단에 몇 번째로 있는지 센다.
fn settings(session: &Session) -> Vec<(usize, usize)> {
    let is_setting = |inline: &Inline| matches!(inline, Inline::Control(c) if matches!(c.kind, ControlKind::SectionStart | ControlKind::Columns));
    let mut out = vec![];
    for (path, paragraph) in session.document().paragraphs() {
        let places = (0..paragraph.len()).filter(|at| has_inline(paragraph.units()[*at]));
        let found = places.zip(paragraph.inlines()).filter(|(_, inline)| is_setting(inline));
        out.extend(found.map(|(at, _)| (path.index(), at)));
    }
    out
}

const COLUMNS: &str = r#"<hp:ctrl><hp:colPr type="NEWSPAPER" colCount="2"/></hp:ctrl>"#;

/// "가나", 단 설정이 앞에 있는 "다라", "마바"
fn with_columns() -> Session {
    let second = format!("{COLUMNS}<hp:t>다라</hp:t>");
    let bytes = hwpx(&[("<hp:t>가나</hp:t>", &[]), (&second, &[]), ("<hp:t>마바</hp:t>", &[])]);
    Session::from_bytes(&bytes, fonts()).unwrap()
}

#[test]
fn 문단_맨_앞을_고쳐도_구역_설정은_첫_문단에_남는다() {
    for text in ["\n", "새 글", "새\n글"] {
        let mut session = sample();
        let outcome = insert(&mut session, "s1/p1@0", text).unwrap();
        assert_eq!(settings(&session), [(0, 0)], "{text:?}");
        assert_ne!(outcome.caret, address("s1/p1@0"));
        let saved = Session::from_bytes(&session.to_bytes().unwrap().0, fonts()).unwrap();
        assert_eq!((settings(&saved), texts(&saved)), (vec![(0, 0)], texts(&session)));
    }
    // 자리를 적지 않으면 문단의 글 전체다.
    let mut session = sample();
    delete(&mut session, "s1/p1", "s1/p1").unwrap();
    assert_eq!((settings(&session), &texts(&session)[0][..]), (vec![(0, 0)], ""));
}

#[test]
fn 단_설정은_글을_고쳐도_그_문단의_맨_앞에_남는다() {
    let mut session = with_columns();
    insert(&mut session, "s1/p2@0", "새\n글").unwrap();
    assert_eq!(texts(&session), ["가나", "새", "글다라", "마바"]);
    assert_eq!(settings(&session), [(0, 0), (1, 0)]);
    // 앞 문단에 이으면 단 설정이 글 가운데로 밀리고, 문단째 지우면 말없이 사라진다.
    for (from, to) in [("s1/p1@2", "s1/p2@1"), ("s1/p1@2", "s1/p3@1")] {
        let mut session = with_columns();
        let error = delete(&mut session, from, to).unwrap_err().to_string();
        assert!(error.contains("s1/p2") && error.contains("단 설정"), "{error}");
        assert_eq!(texts(&session), ["가나", "다라", "마바"]);
    }
    let mut session = with_columns();
    delete(&mut session, "s1/p2", "s1/p3@1").unwrap();
    assert_eq!(
        (texts(&session), settings(&session)),
        (vec!["가나".to_owned(), "바".into()], vec![(0, 0), (1, 0)])
    );
}

#[test]
fn 문단을_넘어_지우면_앞뒤가_이어진다() {
    let bytes = hwpx(&[
        ("<hp:t>가나</hp:t>", &[]),
        ("<hp:t>다라</hp:t>", &[]),
        ("<hp:t>마바</hp:t>", &[]),
        ("<hp:t>사아</hp:t>", &[]),
    ]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    // 첫 문단의 0번째 자리는 구역 정보라서 글은 1부터다.
    let outcome = delete(&mut session, "s1/p1@2", "s1/p3@1").unwrap();
    assert_eq!(texts(&session), ["가바", "사아"]);
    assert_eq!(
        (outcome.caret, outcome.changed),
        (address("s1/p1@2"), vec![address("s1/p1")])
    );
}

#[test]
fn 되돌리기와_다시_실행은_문서와_배치를_똑같이_되살린다() {
    let mut session = sample();
    let mut moments = vec![];
    let mut snapshot = |session: &mut Session| {
        let lines: Vec<_> = session
            .pages()
            .iter()
            .flat_map(|p| p.lines().iter().map(|l| (l.path.clone(), l.line)))
            .collect();
        moments.push((session.document().clone(), lines));
    };
    snapshot(&mut session);
    for step in 0..3 {
        match step {
            0 => insert(&mut session, "s1/p2@3", "가나다라마바사아자차카타").unwrap(),
            1 => insert(&mut session, "s1/p4", "\n새 문단").unwrap(),
            _ => delete(&mut session, "s1/p1@1", "s1/p2@4").unwrap(),
        };
        snapshot(&mut session);
    }
    let mut seen = vec![];
    while session.undo() {
        let lines: Vec<_> = session
            .pages()
            .iter()
            .flat_map(|p| p.lines().iter().map(|l| (l.path.clone(), l.line)))
            .collect();
        seen.push((session.document().clone(), lines));
    }
    assert!(!session.is_modified() && !session.can_undo());
    let expected: Vec<_> = moments[..3].iter().rev().cloned().collect();
    assert!(seen == expected);
    while session.redo() {}
    assert!(*session.document() == moments[3].0);
}

#[test]
fn 되돌린_뒤에_새로_고치면_다시_실행할_것이_없다() {
    let mut session = sample();
    insert(&mut session, "s1/p2", "a").unwrap();
    session.undo();
    assert!(session.can_redo());
    insert(&mut session, "s1/p2", "b").unwrap();
    assert!(!session.can_redo() && !session.redo());
    assert_eq!(texts(&session)[1], "라마바b");
}

#[test]
fn 이모지의_가운데는_주소가_아니다() {
    let bytes = hwpx(&[("<hp:t>😀</hp:t>", &[])]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    let error = insert(&mut session, "s1/p1@2", "a").unwrap_err().to_string();
    assert!(error.contains("가운데"), "{error}");
    insert(&mut session, "s1/p1@1", "a").unwrap();
    assert_eq!(texts(&session), ["a😀"]);
}

/// 창은 세션을 전용 스레드에 두고, 그리는 스레드는 배치를 잠금 없이 읽는다.
#[test]
fn 세션과_배치는_다른_스레드로_넘길_수_있다() {
    fn send<T: Send>() {}
    fn share<T: Sync + Send>() {}
    send::<Session>();
    share::<doocom_layout::Pages>();
}

#[test]
fn 틀린_명령은_이유를_말하고_문서를_바꾸지_않는다() {
    let mut session = sample();
    let before = session.document().clone();
    let cases = [
        ("text.insrt", json!({}), "text.insert"),
        ("text.insert", json!({ "at": "s1/p2" }), "text"),
        (
            "text.insert",
            json!({ "at": "s1/p2", "text": "a", "bold": true }),
            "bold",
        ),
        ("text.insert", json!({ "at": "2번째", "text": "a" }), "s1/p12@5"),
        ("text.insert", json!({ "at": "s2/p1", "text": "a" }), "구역은 1개"),
        ("text.insert", json!({ "at": "s1/p5", "text": "a" }), "문단은 4개"),
        ("text.insert", json!({ "at": "s1/p2@4", "text": "a" }), "3글자까지"),
        ("text.insert", json!({ "at": "s1/p3", "text": "a" }), "s1/p3"),
        (
            "text.delete",
            json!({ "from": "s1/p2@2", "to": "s1/p2@1" }),
            "뒤에 있다",
        ),
        ("text.delete", json!({ "from": "s1/p2", "to": "s1/p4" }), "s1/p3"),
        ("text.delete", json!({ "from": "s1/p1@0", "to": "s1/p1@1" }), "s1/p1@1"),
    ];
    for (id, params, expected) in cases {
        let error = session.run(id, params.clone()).unwrap_err().to_string();
        assert!(error.contains(expected), "{id} {params}: `{expected}`가 없다: {error}");
        assert!(*session.document() == before && !session.can_undo(), "{id} {params}");
    }
}

#[test]
fn 아무_인자로_모든_명령을_불러도_문서가_망가지지_않는다() {
    let values = [
        json!(null),
        json!(-1),
        json!("s1/p1@99999999"),
        json!("s1/p2@1"),
        json!(""),
        json!([1]),
        json!({ "a": 1 }),
        json!("\u{0}\u{fffc}"),
    ];
    for command in commands() {
        let schema = command.schema();
        let names: Vec<String> = schema["properties"].as_object().unwrap().keys().cloned().collect();
        for first in &values {
            for second in &values {
                let mut session = sample();
                let before = session.document().clone();
                let params: serde_json::Map<_, _> =
                    names.iter().cloned().zip([first.clone(), second.clone()]).collect();
                match session.run(command.id, params.into()) {
                    Err(error) => {
                        assert!(!matches!(error, CommandError::Internal(_)), "{}: {error}", command.id);
                        assert!(*session.document() == before);
                    }
                    Ok(_) => {
                        session.undo();
                        assert!(*session.document() == before);
                    }
                }
            }
        }
    }
}

#[test]
fn 등록된_예시는_스키마대로고_그대로_부를_수_있다() {
    for command in commands() {
        let example: serde_json::Value = serde_json::from_str(command.example).unwrap();
        let schema = command.schema();
        for key in example.as_object().unwrap().keys() {
            let property = &schema["properties"][key];
            assert!(property.is_object(), "{}의 {key}가 스키마에 없다", command.id);
        }
        let long = hwpx(&[("<hp:t>가나다라마</hp:t>", &[] as &[(usize, i32)]); 5]);
        let mut session = Session::from_bytes(&long, fonts()).unwrap();
        session.run(command.id, example).unwrap();
    }
}

mod script {
    use super::*;
    use doocom_engine::ScriptError;

    fn run(session: &mut Session, ops: serde_json::Value) -> Result<doocom_engine::ScriptOutcome, ScriptError> {
        let script = json!({ "rev": session.revision(), "ops": ops });
        session.run_script(serde_json::from_value(script).unwrap())
    }

    #[test]
    fn 앞_명령이_문단을_늘려도_주소는_연_시점의_것이다() {
        let mut session = sample();
        let outcome = run(
            &mut session,
            json!([
                { "do": "text.insert", "with": { "at": "s1/p1", "text": "\n새 문단" } },
                { "do": "text.insert", "with": { "at": "s1/p2@0", "text": "A" } },
                { "do": "text.insert", "with": { "at": "s1/p2@0", "text": "B" } },
                { "do": "text.delete", "with": { "from": "s1/p2@1", "to": "s1/p2@2" } },
                { "do": "text.insert", "with": { "at": "s1/p4", "text": "끝" } }
            ]),
        );
        assert_eq!(texts(&session), ["가나다", "새 문단", "AB라바", "표 ", "사아자끝"]);
        assert_eq!(
            outcome.unwrap().changed,
            ["s1/p1", "s1/p2", "s1/p3", "s1/p5"].map(address)
        );
        assert!(session.undo());
        assert!(!session.is_modified(), "스크립트는 한 번에 되돌려진다");
    }

    #[test]
    fn 하나라도_실패하면_아무것도_바뀌지_않는다() {
        let mut session = sample();
        let error = run(
            &mut session,
            json!([
                { "do": "text.insert", "with": { "at": "s1/p1", "text": "a" } },
                { "do": "text.insert", "with": { "at": "s1/p9", "text": "b" } }
            ]),
        );
        let error = error.unwrap_err();
        assert!(matches!(error, ScriptError::Command { index: 2, .. }), "{error}");
        assert!(!session.is_modified());
    }

    #[test]
    fn 앞_명령이_지운_곳을_가리키면_누가_지웠는지_말한다() {
        let bytes = hwpx(&[
            ("<hp:t>가나</hp:t>", &[]),
            ("<hp:t>다라</hp:t>", &[]),
            ("<hp:t>마바</hp:t>", &[]),
        ]);
        let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
        let error = run(
            &mut session,
            json!([
                { "do": "text.insert", "with": { "at": "s1/p3", "text": "!" } },
                { "do": "text.delete", "with": { "from": "s1/p1@2", "to": "s1/p3@0" } },
                { "do": "text.insert", "with": { "at": "s1/p2", "text": "x" } }
            ]),
        );
        let error = std::error::Error::source(&error.unwrap_err()).unwrap().to_string();
        assert!(error.contains("s1/p2") && error.contains("2번째 명령"), "{error}");
    }

    #[test]
    fn 이어진_문단과_지워진_글의_주소도_따라간다() {
        let bytes = hwpx(&[("<hp:t>가나</hp:t>", &[]), ("<hp:t>다라마바</hp:t>", &[])]);
        let join = json!({ "do": "text.delete", "with": { "from": "s1/p1@2", "to": "s1/p2@1" } });
        let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
        let insert = json!({ "do": "text.insert", "with": { "at": "s1/p2@3", "text": "!" } });
        run(&mut session, json!([join, insert])).unwrap();
        assert_eq!(texts(&session), ["가라마!바"]);

        let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
        let cut = json!({ "do": "text.delete", "with": { "from": "s1/p2@0", "to": "s1/p2@3" } });
        let inside = json!({ "do": "text.insert", "with": { "at": "s1/p2@1", "text": "!" } });
        let error = run(&mut session, json!([cut, inside])).unwrap_err();
        assert!(
            std::error::Error::source(&error)
                .unwrap()
                .to_string()
                .contains("1번째 명령")
        );
    }

    #[test]
    fn 지우는_명령은_앞_명령이_그_경계에_넣은_글을_남긴다() {
        let delete = |from: &str, to: &str| json!({ "do": "text.delete", "with": { "from": from, "to": to } });
        let insert = |at: &str, text: &str| json!({ "do": "text.insert", "with": { "at": at, "text": text } });
        let cases = [
            // 새 글을 옛 글의 앞이나 뒤에 넣고 옛 글을 지운다.
            (vec![insert("s1/p2@0", "새"), delete("s1/p2@0", "s1/p2@3")], "새"),
            (vec![insert("s1/p2@3", "새"), delete("s1/p2", "s1/p2")], "새"),
            (
                vec![
                    insert("s1/p2@0", "앞\n"),
                    insert("s1/p2", "뒤"),
                    delete("s1/p2", "s1/p2"),
                ],
                "앞|뒤",
            ),
            // 지우라고 한 범위 안에 넣은 글은 함께 지워진다.
            (vec![insert("s1/p2@1", "새"), delete("s1/p2", "s1/p2")], ""),
            // 앞에서 지운 글 때문에 두 자리가 겹쳐도, 범위 밖에 넣은 글은 남는다.
            (
                vec![
                    delete("s1/p2@0", "s1/p2@2"),
                    insert("s1/p2@2", "새"),
                    delete("s1/p2@2", "s1/p2@3"),
                ],
                "새",
            ),
            // 빈 범위를 지우는 것은 아무 일도 아니다.
            (vec![insert("s1/p2@1", "새"), delete("s1/p2@1", "s1/p2@1")], "라새마바"),
        ];
        for (ops, expected) in cases {
            let mut session = sample();
            run(&mut session, json!(ops)).unwrap();
            let texts = texts(&session);
            assert_eq!(texts[1..texts.len() - 2].join("|"), expected, "{ops:?}");
        }
    }

    #[test]
    fn 저장하지_않은_변경이_있으면_실행하지_않는다() {
        let mut session = sample();
        insert(&mut session, "s1/p1", "\n끼어든 문단").unwrap();
        let ops = json!([{ "do": "text.insert", "with": { "at": "s1/p2", "text": "!" } }]);
        assert!(matches!(run(&mut session, ops.clone()), Err(ScriptError::Unsaved)));
        assert_eq!(texts(&session)[1..3], ["끼어든 문단", "라마바"]);
        session.undo();
        run(&mut session, ops).unwrap();
        assert_eq!(texts(&session)[1], "라마바!");
    }

    #[test]
    fn 파일이_바뀌었으면_실행하지_않는다() {
        let mut session = sample();
        let stale = json!({ "rev": "0000", "ops": [] });
        let error = session.run_script(serde_json::from_value(stale).unwrap()).unwrap_err();
        assert!(error.to_string().contains(session.revision()));
    }
}

#[test]
fn 구역_설정_앞에_표시가_있어도_설정은_첫_문단에_남는다() {
    // 변경 추적 번호가 붙은 run 안에 구역 설정이 있으면, 폭 없는 표시가 설정보다 먼저 온다.
    let plain = r#"<hp:run charPrIDRef="0"><hp:secPr>"#;
    let tracked = r#"<hp:run charPrIDRef="0" charTcId="1"><hp:secPr>"#;
    let bytes = hwpx_with(
        &[("<hp:t>가나다</hp:t>", &[]), ("<hp:t>라</hp:t>", &[])],
        |section| section.replace(plain, tracked),
    );
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    assert_eq!((settings(&session), session.caret().offset), (vec![(0, 1)], 2));
    insert(&mut session, "s1/p1@0", "\n").unwrap();
    assert_eq!(
        (settings(&session), texts(&session)),
        (vec![(0, 1)], vec!["".into(), "가나다".into(), "라".into()])
    );
}

#[test]
fn 글이_시작하는_자리의_빈_범위를_지우는_것은_아무_일도_아니다() {
    let mut session = sample();
    delete(&mut session, "s1/p1@1", "s1/p1@1").unwrap();
    assert!(
        delete(&mut session, "s1/p1", "s1/p1@1").is_err(),
        "설정을 지우라는 말이다"
    );
    assert_eq!(texts(&session)[0], "가나다");
}

#[test]
fn 바꾼_것이_없으면_바꿨다고_하지_않는다() {
    let mut session = sample();
    assert_eq!(insert(&mut session, "s1/p2", "").unwrap().changed, []);
    assert_eq!(delete(&mut session, "s1/p2@1", "s1/p2@1").unwrap().changed, []);
    assert!(!session.is_modified() && !session.can_undo());
}
