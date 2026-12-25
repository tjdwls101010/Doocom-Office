//! 찾기와 바꾸기, 셀 블록과 개체 선택

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{Motion, Query, Selected, Session};
use serde_json::{Value, json};

fn query(own: Value) -> Query {
    serde_json::from_value(own).unwrap()
}

/// 찾은 곳들을 "처음-끝" 꼴로
fn found(session: &mut Session, own: Value) -> Vec<String> {
    let found = session.find(&query(own), 100).unwrap();
    found
        .iter()
        .map(|own| format!("{}-{}", own.from, own.to.offset.unwrap()))
        .collect()
}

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

#[test]
fn 표와_글상자와_각주_안까지_문서의_차례로_찾는다() {
    let mut session = workshop();
    assert_eq!(
        found(&mut session, json!({ "text": "상자" })),
        ["s1/p5@3-5", "s1/p5/o2/p1@0-2"]
    );
    assert_eq!(found(&mut session, json!({ "text": "각주" })), ["s1/p6/n1/p1@0-2"]);
    assert_eq!(
        found(&mut session, json!({ "text": "표 이름" })),
        ["s1/p4/t1/caption/p1@0-4"]
    );
    assert_eq!(
        found(&mut session, json!({ "text": "이름" })),
        ["s1/p4/t1/r1c1/p1@0-2", "s1/p4/t1/caption/p1@2-4"]
    );
    assert_eq!(found(&mut session, json!({ "text": "없는 말" })), Vec::<String>::new());
}

#[test]
fn 정규식과_대소문자와_온전한_낱말() {
    let bytes = hwpx(&[("<hp:t>Cat cat concat 고양이 고양이가 a.c abc</hp:t>", &[])]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    // 0번 자리는 구역 설정이라 글은 1부터다.
    assert_eq!(
        found(&mut session, json!({ "text": "cat" })),
        ["s1/p1@1-4", "s1/p1@5-8", "s1/p1@12-15"]
    );
    assert_eq!(
        found(&mut session, json!({ "text": "cat", "match_case": true })),
        ["s1/p1@5-8", "s1/p1@12-15"]
    );
    assert_eq!(
        found(&mut session, json!({ "text": "cat", "whole_word": true })),
        ["s1/p1@1-4", "s1/p1@5-8"]
    );
    assert_eq!(
        found(&mut session, json!({ "text": "고양이", "whole_word": true })),
        ["s1/p1@16-19"]
    );
    // 정규식이 아니면 점은 점이다.
    assert_eq!(found(&mut session, json!({ "text": "a.c" })), ["s1/p1@25-28"]);
    assert_eq!(
        found(&mut session, json!({ "text": "a.c", "regex": true })),
        ["s1/p1@25-28", "s1/p1@29-32"]
    );
    let error = session
        .find(&query(json!({ "text": "(", "regex": true })), 1)
        .unwrap_err()
        .to_string();
    assert!(error.contains("정규식"), "{error}");
    assert!(session.find(&query(json!({})), 1).is_err());
}

#[test]
fn 책갈피가_낀_낱말도_이모지_뒤의_글도_제자리에서_찾는다() {
    let body = r#"<hp:t>😀가</hp:t><hp:ctrl><hp:bookmark name="표시"/></hp:ctrl><hp:t>나다</hp:t>"#;
    let bytes = hwpx(&[("<hp:t>앞</hp:t>", &[]), (body, &[])]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    // 이모지가 두 자리, 책갈피가 한 자리다: 😀0-1 가2 책갈피3 나4 다5
    assert_eq!(found(&mut session, json!({ "text": "가나" })), ["s1/p2@2-5"]);
    run(
        &mut session,
        "text.replace",
        json!({ "find": { "text": "가나" }, "replace": "하" }),
    );
    let own = session.document().sections[0].paragraphs[1].clone();
    assert_eq!(
        (own.plain_text().as_str(), own.controls().count()),
        ("😀하다", 1),
        "책갈피는 남는다"
    );
}

#[test]
fn 모양과_스타일로_찾는다() {
    let mut session = workshop();
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p2@3", "to": "s1/p2@5", "set": { "color": "#FF0000" } }),
    );
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p2@4", "to": "s1/p2@6", "set": { "underline": {} } }),
    );
    // 밑줄이 달라 모양이 셋으로 나뉘어도 빨간 글은 하나로 이어진다.
    assert_eq!(
        found(&mut session, json!({ "char": { "color": "#FF0000" } })),
        ["s1/p2@3-5"]
    );
    assert_eq!(
        found(
            &mut session,
            json!({ "text": "아자차", "char": { "color": "#FF0000" } })
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        found(
            &mut session,
            json!({ "text": "아자", "char": { "color": "#FF0000", "ratio": 100 } })
        ),
        ["s1/p2@3-5"]
    );
    run(
        &mut session,
        "style.apply",
        json!({ "from": "s1/p7", "to": "s1/p7", "style": "제목" }),
    );
    assert_eq!(found(&mut session, json!({ "style": "제목" })), ["s1/p7@0-1"]);
    run(
        &mut session,
        "para.format",
        json!({ "from": "s1/p3", "to": "s1/p3", "set": { "alignment": "right" } }),
    );
    assert_eq!(
        found(&mut session, json!({ "text": "파", "para": { "alignment": "right" } })),
        ["s1/p3@3-4"]
    );
}

#[test]
fn 바꾼_글은_찾은_글의_모양을_따르고_한_번에_되돌려진다() {
    let mut session = workshop();
    let before = session.document().clone();
    run(
        &mut session,
        "text.replace",
        json!({ "find": { "text": "(.)울|부(산)", "regex": true }, "replace": "<$1$2>", "set": { "bold": true } }),
    );
    let texts = every(&session);
    assert!(
        texts.contains(&"<서>".to_owned()) && texts.contains(&"<산>".to_owned()),
        "{texts:?}"
    );
    assert_eq!(
        found(&mut session, json!({ "text": "<서>", "char": { "bold": true } })).len(),
        1
    );
    session.undo();
    assert!(*session.document() == before);
    // 한 문단에 여럿이고 줄바꿈으로 문단이 늘어도 자리가 어긋나지 않는다.
    let bytes = hwpx(&[("<hp:t>가,나,다</hp:t>", &[]), ("<hp:t>라,마</hp:t>", &[])]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    run(
        &mut session,
        "text.replace",
        json!({ "find": { "text": "," }, "replace": "\n" }),
    );
    assert_eq!(common::texts(&session), ["가", "나", "다", "라", "마"]);
    let error = session
        .run("text.replace", json!({ "find": { "text": "," }, "replace": "" }))
        .unwrap_err()
        .to_string();
    assert!(error.contains("맞는 곳이 없다"), "{error}");
}

#[test]
fn 여러_곳을_바꾼_뒤의_커서는_마지막으로_나온_것에_있다() {
    let mut session = workshop();
    // "상자"는 본문과, 같은 문단에 놓인 글상자 안에 있다. 본문의 글이 길어지면 글상자의 자리가 밀린다.
    let outcome = session
        .run(
            "text.replace",
            json!({ "find": { "text": "상자" }, "replace": "길어진 글" }),
        )
        .unwrap();
    // 바꾼 글의 뒤다. "길어진 글"은 다섯 자다.
    assert_eq!(outcome.caret.to_string(), "s1/p5/o2/p1@5");
    assert!(outcome.caret.resolve(session.document()).is_ok());
}

#[test]
fn 몇_곳을_바꾸거나_지웠는지_말한다() {
    // 첫 문단에 두 곳, 둘째에 한 곳이다. 바뀐 문단은 둘이지만 곳은 셋이다.
    let bytes = hwpx(&[("<hp:t>가,나,다</hp:t>", &[]), ("<hp:t>라,마</hp:t>", &[])]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    let mut said = |params| session.run("text.replace", params).unwrap().said;
    assert_eq!(
        said(json!({ "find": { "text": "," }, "replace": "·" })),
        ["3곳을 바꿨다"]
    );
    let shaped = json!({ "find": { "text": "가" }, "set": { "bold": true } });
    assert_eq!(said(shaped), ["1곳을 바꿨다"]);
    assert_eq!(
        said(json!({ "find": { "text": "·" }, "replace": "" })),
        ["3곳을 지웠다"]
    );
    // 지울 글에 입힌 모양은 남는 곳이 없다. 한 일은 지운 것이다.
    let styled = json!({ "find": { "text": "나" }, "replace": "", "set": { "bold": true } });
    assert_eq!(said(styled), ["1곳을 지웠다"]);
    // 할 말이 없는 명령은 아무 말도 하지 않는다.
    let silent = session
        .run("text.insert", json!({ "at": "s1/p1", "text": "!" }))
        .unwrap();
    assert!(silent.said.is_empty());
}

#[test]
fn 다음_찾기는_끝에서_처음으로_돌아온다() {
    let mut session = workshop();
    let text = |session: &Session| match session.selected() {
        Selected::Text { from, .. } => from.to_string(),
        other => panic!("{other:?}"),
    };
    let own = query(json!({ "text": "이름" }));
    let mut seen = vec![];
    for backward in [false, false, false, true] {
        assert!(session.find_next(&own, backward).unwrap());
        seen.push(text(&session));
    }
    let (first, second) = ("s1/p4/t1/r1c1/p1@0", "s1/p4/t1/caption/p1@2");
    assert_eq!(seen, [first, second, first, second]);
    assert!(!session.find_next(&query(json!({ "text": "없는 말" })), false).unwrap());
    assert_eq!(text(&session), second, "없으면 고른 것이 그대로다");
}

#[test]
fn 셀_블록을_늘리고_그_주소를_명령에_준다() {
    let mut session = workshop();
    assert!(!session.select_cell_at_caret(), "본문에서는 고를 칸이 없다");
    session
        .select_cells(
            &"s1/p4/t1".to_owned().try_into().unwrap(),
            Some("r2c1".to_owned().try_into().unwrap()),
        )
        .unwrap();
    assert!(session.move_cells(Motion::Right, true) && session.move_cells(Motion::Down, true));
    let Selected::Cells { cells, from, to, .. } = session.selected() else {
        panic!("셀 블록이 아니다")
    };
    assert_eq!(
        (String::from(cells), from.to_string(), to.to_string()),
        ("r2c1:r3c2".into(), "s1/p4/t1/r2c1/p1".into(), "s1/p4/t1/r3c2/p1".into())
    );
    run(
        &mut session,
        "char.format",
        json!({ "from": from, "to": to, "set": { "bold": true } }),
    );
    assert!(
        matches!(session.selected(), Selected::Cells { .. }),
        "모양만 바꾸면 블록이 남는다"
    );
    // 3열에는 1~2행을 합친 칸이 있어, 거기까지 품도록 1행부터로 넓어진다.
    assert!(session.move_cells(Motion::Right, true));
    let Selected::Cells { cells, .. } = session.selected() else {
        panic!("셀 블록이 아니다")
    };
    assert_eq!(String::from(cells), "r1c1:r3c3");
    session.delete_backward().unwrap();
    let texts = every(&session);
    let cells = ["이름", "비고", "성진", "서울", "부산", "없음"];
    assert!(!texts.iter().any(|own| cells.contains(&&own[..])), "{texts:?}");
    assert!(texts.contains(&"표 이름".to_owned()), "캡션은 칸이 아니다");
    session.move_caret(Motion::DocumentStart, false);
    assert!(matches!(session.selected(), Selected::Caret { .. }));
}

#[test]
fn 고른_개체는_지우기로_지워진다() {
    let mut session = workshop();
    let picture = || "s1/p5/o1".to_owned().try_into().unwrap();
    session.select_object(&picture()).unwrap();
    assert_eq!(session.selected(), Selected::Object { object: picture() });
    session.delete_forward().unwrap();
    assert_eq!(session.document().sections[0].paragraphs[4].controls().count(), 1);
    session.undo();
    assert_eq!(session.document().sections[0].paragraphs[4].controls().count(), 2);
}

#[test]
fn 범위_안의_온전한_일치와_잘린_모양만_바꾼다() {
    let bytes = hwpx(&[
        ("<hp:t>foobar</hp:t>", &[]),
        ("<hp:t>foobar</hp:t>", &[]),
        ("<hp:t>foobar</hp:t>", &[]),
    ]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    // 1문단의 "foo"(1..4)만 범위로 주면 끝이 범위를 넘는 "foobar"는 바꾸지 않는다.
    let err = session.run(
        "text.replace",
        json!({ "find": { "text": "foobar" }, "replace": "X", "from": "s1/p1@1", "to": "s1/p1@4" }),
    );
    assert!(err.is_err(), "범위를 넘는 일치는 바꾸지 않아야 한다");
    assert_eq!(common::texts(&session)[0], "foobar");

    // 문단을 넘는 범위(s1/p1@4..s1/p3@3)에서는 s1/p2의 온전한 "foobar"만 바뀐다.
    run(
        &mut session,
        "text.replace",
        json!({ "find": { "text": "foobar" }, "replace": "X", "from": "s1/p1@4", "to": "s1/p3@3" }),
    );
    assert_eq!(common::texts(&session), ["foobar", "X", "foobar"]);

    // 모양만 찾을 때는 범위에서 잘라 그 안의 부분만 바꾼다.
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p1", "to": "s1/p3", "set": { "bold": true } }),
    );
    run(
        &mut session,
        "text.replace",
        json!({ "find": { "char": { "bold": true } }, "replace": "Z", "from": "s1/p1@4", "to": "s1/p3@3" }),
    );
    assert_eq!(common::texts(&session), ["fooZ", "Z", "Zbar"]);
}

#[test]
fn 찾은_범위의_양끝에_숨은_컨트롤을_넣지_않는다() {
    let body = r#"<hp:t>가</hp:t><hp:ctrl><hp:bookmark name="표시"/></hp:ctrl><hp:t>나</hp:t>"#;
    let bytes = hwpx(&[("<hp:t>앞</hp:t>", &[]), (body, &[])]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    // 가0 책갈피1 나2: "가"는 0..1, "나"는 2..3이어야 한다.
    assert_eq!(found(&mut session, json!({ "text": "가" })), ["s1/p2@0-1"]);
    assert_eq!(found(&mut session, json!({ "text": "나" })), ["s1/p2@2-3"]);

    // 숨은 컨트롤이 앞뒤에 있는 문단에서 모양만 찾아도 앞뒤의 숨은 컨트롤은 들지 않는다.
    let mut session = doocom_engine::Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    run(&mut session, "text.insert", json!({ "at": "s1/p1", "text": "가" }));
    run(&mut session, "page.hide", json!({ "at": "s1/p1", "header": true }));
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p1", "to": "s1/p1", "set": { "bold": true } }),
    );
    // SectionStart(0), Columns(1), Hidden(2), '가'(3)
    assert_eq!(found(&mut session, json!({ "char": { "bold": true } })), ["s1/p1@3-4"]);
}

/// 범위를 주면 그 안에서부터 찾는다. 문단 처음부터 찾아 거르면, 이어진 빈칸의 가운데처럼 앞에서부터 센 것과 어긋나는 자리를 놓친다.
#[test]
fn 범위를_준_바꾸기는_범위_안에서_찾기_시작한다() {
    let replaced = |text: &str, from: usize, to: usize, find: serde_json::Value| {
        let mut session = Session::from_bytes(&hwpx(&[(&format!("<hp:t>{text}</hp:t>"), &[])]), fonts()).unwrap();
        // 첫 문단에는 보이지 않는 구역 설정이 앞에 있다.
        let start = session.document().sections[0].paragraphs[0].text_start();
        let at = |own: usize| format!("s1/p1@{}", start + own);
        let params = json!({ "find": find, "replace": "가", "from": at(from), "to": at(to) });
        session
            .run("text.replace", params)
            .map(|_| texts(&session)[0].trim_start_matches('\u{FFFC}').to_owned())
    };
    assert_eq!(
        replaced("          ", 3, 8, json!({ "text": "     " })).unwrap(),
        "   가  "
    );
    assert_eq!(replaced("aaaa", 1, 3, json!({ "text": "aa" })).unwrap(), "a가a");
    // 범위의 끝은 넘지 않고, 앞의 글은 정규식이 볼 수 있다.
    assert_eq!(
        replaced("aaaa", 1, 3, json!({ "text": "a+", "regex": true })).unwrap(),
        "a가a"
    );
    assert!(replaced("xab", 1, 3, json!({ "text": r"\bab", "regex": true })).is_err());
}

#[test]
fn 모두_몇_곳이고_지금_고른_것이_몇_번째인지_센다() {
    let mut session = workshop();
    let every = session.find(&query(json!({ "text": "가" })), usize::MAX).unwrap();
    let own = session.matches(&query(json!({ "text": "가" })), 0).unwrap();
    assert_eq!((own.total, own.here, own.found.len()), (every.len(), None, 0));
    // 커서 앞의 것이 없으므로 뒤로 찾으면 마지막 것이다.
    session.move_to(session.caret().clone(), false);
    assert!(session.find_next(&query(json!({ "text": "가" })), true).unwrap());
    let own = session.matches(&query(json!({ "text": "가" })), 1).unwrap();
    assert_eq!(own.found, every[..1]);
    assert_eq!(own.here, Some(own.total - 1));
}

#[test]
fn 바꾼_글이_찾는_말을_품어도_다음은_그_뒤의_것이다() {
    let mut session = Session::from_bytes(&hwpx(&[("<hp:t>문서와 문서와 문서</hp:t>", &[])]), fonts()).unwrap();
    let wanted = || query(json!({ "text": "문서" }));
    for expected in [
        "문서들와 문서와 문서",
        "문서들와 문서들와 문서",
        "문서들와 문서들와 문서들",
    ] {
        assert!(session.find_next(&wanted(), false).unwrap());
        let own = session.selection().unwrap();
        let at = |own| doocom_engine::Address::at(session.document(), own).to_string();
        let (from, to) = (at(&own.start), at(&own.end));
        let params = json!({ "find": { "text": "문서" }, "replace": "문서들", "from": from, "to": to });
        run(&mut session, "text.replace", params);
        assert_eq!(every(&session)[0], expected);
    }
}

#[test]
fn 고른_칸들_안에서만_바꾼다() {
    let mut session = workshop();
    // 표: 이름(합침)·비고 / 성진·서울 / (빈칸)·부산·없음
    for (at, text) in [("r1c1", "가 "), ("r2c1", "가 "), ("r2c2", "가 "), ("r3c2", "가 ")] {
        run(
            &mut session,
            "text.insert",
            json!({ "at": format!("s1/p4/t1/{at}/p1@0"), "text": text }),
        );
    }
    let own = json!({ "find": { "text": "가 " }, "replace": "나", "table": "s1/p4/t1", "cells": "r2c1:r3c2" });
    let said = session.run("text.replace", own).unwrap().said;
    assert_eq!(said, ["3곳을 바꿨다"]);
    let texts = every(&session).join("|");
    assert!(
        texts.contains("가 이름") && texts.contains("나성진") && texts.contains("나서울") && texts.contains("나부산"),
        "{texts}"
    );
    assert!(texts.contains("가나다라마"), "표 밖은 그대로다");
    for bad in [
        json!({ "cells": "r1c1:r1c1" }),
        json!({ "table": "s1/p4/t1", "from": "s1/p1", "to": "s1/p1" }),
    ] {
        let mut own = json!({ "find": { "text": "가" }, "replace": "나" });
        own.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
        assert!(session.run("text.replace", own).is_err());
    }
}

#[test]
fn 표에서_찾은_곳은_줄과_칸의_이름을_함께_말한다() {
    let mut session = Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    let text = json!([
        ["구분", "1분기", "기한"],
        ["설계", "완료", "3월 말"],
        ["개발", "", "6월 말"]
    ]);
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p1", "rows": 3, "columns": 3, "text": text }),
    );
    let mut find = |text: &str| {
        let query: Query = serde_json::from_value(json!({ "text": text })).unwrap();
        json!(session.find(&query, 10).unwrap()[0].cell)
    };
    assert_eq!(
        find("6월"),
        json!({ "row": 3, "column": 3, "row_name": "개발", "column_name": "기한" })
    );
    // 이름의 칸은 저를 이름으로 말하지 않는다.
    assert_eq!(find("기한"), json!({ "row": 1, "column": 3, "row_name": "구분" }));
    assert_eq!(find("설계"), json!({ "row": 2, "column": 1, "column_name": "구분" }));
}
