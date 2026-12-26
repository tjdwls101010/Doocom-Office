//! 문단을 새 글로 바꾸고도 남은 글의 모양, 링크, 각주가 그대로인가. 기대값은 모두 손으로 적은 글과 자리다.

#![allow(clippy::unwrap_used)]

mod common;

use common::{arguments::*, *};
use doocom_engine::{Address, Outcome, Session};
use doocom_model::paragraph::Paragraph;
use serde_json::json;
use std::sync::Arc;

fn at(session: &Session, text: &str) -> Arc<Paragraph> {
    let path = address(text).resolve(session.document()).unwrap();
    session.document().paragraph(&path).unwrap().clone()
}

/// 글의 토막마다 진한가. 이어진 같은 것은 하나로 본다.
fn bold(session: &Session, text: &str) -> Vec<(String, bool)> {
    let own = at(session, text);
    let mut out: Vec<(String, bool)> = vec![];
    for (range, id) in own.shapes_in(own.text_start()..own.len()) {
        let bold = session.document().styles.char_shape(id).unwrap().bold;
        let text = String::from_utf16_lossy(&own.units()[range]).replace('\u{FFFC}', "");
        match out.last_mut() {
            Some((last, was)) if *was == bold => last.push_str(&text),
            _ => out.push((text, bold)),
        }
    }
    out
}

fn parts(own: &[(&str, bool)]) -> Vec<(String, bool)> {
    own.iter().map(|(text, bold)| ((*text).to_owned(), *bold)).collect()
}

/// 굵은 글이 `**`로 적힌 문단 하나를 가진 문서. 첫 문단은 구역 설정이 있어 둘째에 둔다.
fn with(text: &str) -> Session {
    let pieces: Vec<&str> = text.split("**").collect();
    let plain = pieces.concat();
    let mut session = Session::from_bytes(
        &hwpx(&[
            ("<hp:t>처음</hp:t>", &[]),
            ("<hp:t></hp:t>", &[]),
            ("<hp:t>끝</hp:t>", &[]),
        ]),
        fonts(),
    )
    .unwrap();
    session
        .run("text.insert", json!({ "at": "s1/p2", "text": plain }))
        .unwrap();
    let mut offset = 0;
    for (index, own) in pieces.iter().enumerate() {
        let end = offset + own.encode_utf16().count();
        if index % 2 == 1 {
            let set =
                json!({ "from": format!("s1/p2@{offset}"), "to": format!("s1/p2@{end}"), "set": { "bold": true } });
            session.run("char.format", set).unwrap();
        }
        offset = end;
    }
    session
}

fn rewrite(session: &mut Session, place: &str, text: &str) -> Outcome {
    session
        .run("text.rewrite", json!({ "at": place, "text": text }))
        .unwrap()
}

#[test]
fn 달라진_낱말만_바뀌고_나머지의_모양은_남는다() {
    for (before, new, after, says) in [
        (
            "사업비는 **1,200만 원**이다",
            "사업비는 1,500만 원이다",
            "사업비는 **1,500만 원**이다",
            false,
        ),
        (
            "검토 **결과를** 보고함",
            "검토 결과가 나오면 보고함",
            "검토 **결과가 나오면** 보고함",
            false,
        ),
        (
            "가나 **다라** 마바",
            "앞에 가나 다라 마바 뒤에",
            "앞에 가나 **다라** 마바 뒤에",
            false,
        ),
        // 낱말의 앞에 붙은 글자는 그 낱말의 것이고, 앞에 든 새 낱말은 아니다.
        (
            "예산은 **백만 원**이다",
            "예산은 이백만 원이다",
            "예산은 **이백만 원**이다",
            false,
        ),
        (
            "예산은 **백만 원**이다",
            "예산은 약 백만 원이다",
            "예산은 약 **백만 원**이다",
            false,
        ),
        // 문장을 통째로 새로 쓰면 어느 낱말이 굵어야 하는지 알 수 없다. 우연히 자리가 같은 낱말을 굵게 하지 않고 그렇게 말한다.
        (
            "보고서 **제출** 요망",
            "내일까지 회신 바랍니다",
            "내일까지 회신 바랍니다",
            true,
        ),
        // 표식을 적으면 적은 대로다.
        (
            "보고서 **제출** 요망",
            "내일까지 ⟦1⟧회신⟦/1⟧ 바랍니다",
            "내일까지 **회신** 바랍니다",
            false,
        ),
        (
            "보고서 **제출** 요망",
            "⟦1⟧보고서⟦/1⟧ 제출 요망",
            "**보고서** 제출 요망",
            false,
        ),
        ("가 **나** 다", "", "", true),
    ] {
        let mut session = with(before);
        let outcome = rewrite(&mut session, "s1/p2", new);
        let split: Vec<&str> = after.split("**").collect();
        let expected = split.iter().enumerate().map(|(index, own)| (*own, index % 2 == 1));
        let expected: Vec<_> = expected.filter(|(own, _)| !own.is_empty()).collect();
        assert_eq!(bold(&session, "s1/p2"), parts(&expected), "{before} → {new}");
        assert_eq!(!outcome.said.is_empty(), says, "{before} → {new}: {:?}", outcome.said);
        assert_eq!(texts(&session)[0], "처음");
        assert!(session.undo());
        assert_eq!(texts(&session)[1], before.replace("**", ""));
    }
}

#[test]
fn 표식_없이_새로_써도_굵은_앞머리가_문장으로_번지지_않는다() {
    for (old, new, expected) in [
        // 템플릿의 앞머리
        (
            "ㅇ **(핵심어)** 가장 중요한 내용을 먼저 적는다. 앞머리 괄호에 핵심어를 두면 훑어 읽기 쉽다",
            "ㅇ (직원 차량 이동) 직원 차량 40대를 공영주차장으로 옮긴다",
            parts(&[
                ("ㅇ ", false),
                ("(직원 차량 이동)", true),
                (" 직원 차량 40대를 공영주차장으로 옮긴다", false),
            ]),
        ),
        // 앞머리 뒤의 빈칸까지 굵어도 같다.
        (
            "ㅇ **(현황) **지금 어떤지 숫자와 함께 적는다",
            "ㅇ (진행) 예산 먼저 확정",
            parts(&[("ㅇ ", false), ("(진행)", true), (" 예산 먼저 확정", false)]),
        ),
        // 앞머리 다음 낱말도 굵었으면
        (
            "ㅇ **(현황)** **12개** 기관이 참여한다",
            "ㅇ (진행) 예산을 먼저 확정한다",
            parts(&[("ㅇ ", false), ("(진행)", true), (" 예산을 먼저 확정한다", false)]),
        ),
        // 앞머리를 적지 않으면 굵은 것도 없다.
        (
            "ㅇ **(현황)** 지금 어떤지, 무엇이 문제인지 숫자와 함께 적는다",
            "ㅇ 관내 65세 이상 가운데 18%만 써 보았다",
            parts(&[("ㅇ 관내 65세 이상 가운데 18%만 써 보았다", false)]),
        ),
        // 상자의 앞부분만 굵은 것
        (
            "❖ **결론과 요청할 것**을 두 줄 안에 먼저 적는다. 바쁜 사람은 이 상자만 읽는다고 생각하고 쓴다",
            "❖ 야간 개관으로 이용자가 늘어 정식 운영을 요청한다",
            parts(&[("❖ 야간 개관으로 이용자가 늘어 정식 운영을 요청한다", false)]),
        ),
        // 짧은 것은 낱말끼리 잇는다.
        (
            "마감은 **7월** 3일이다",
            "마감은 8월 4일이다",
            parts(&[("마감은 ", false), ("8월", true), (" 4일이다", false)]),
        ),
        // 굵은 글이 더 많으면 굵은 글이다.
        (
            "**무엇을 언제까지 왜 하는지 모두 굵게 적은 문장이다** 끝",
            "새로 적은 다른 문장 하나를 여기에 둔다",
            parts(&[("새로 적은 다른 문장 하나를 여기에 둔다", true)]),
        ),
    ] {
        let mut session = with(old);
        rewrite(&mut session, "s1/p2", new);
        assert_eq!(bold(&session, "s1/p2"), expected, "{old}");
    }
    // 없어진 모양은 말한다.
    let mut session = with("❖ **결론과 요청할 것**을 두 줄 안에 먼저 적는다. 바쁜 사람은 이 상자만 읽는다");
    let said = rewrite(
        &mut session,
        "s1/p2",
        "❖ 야간 개관으로 이용자가 늘어 정식 운영을 요청한다",
    )
    .said;
    assert!(said.iter().any(|own| own.contains("⟦1⟧")), "{said:?}");
}

#[test]
fn 읽은_꼴은_섞인_모양을_번호로_말한다() {
    let session = with("올해의 사업비는 **1,200만 원**이다");
    assert_eq!(
        session.marked_text(&address("s1/p2")).unwrap(),
        "올해의 사업비는 ⟦1⟧1,200만 원⟦/1⟧이다"
    );
    // 대부분이 굵으면 굵은 것이 그냥 적히는 글이다.
    let session = with("**사업비는 1,200만** 원");
    assert_eq!(
        session.marked_text(&address("s1/p2")).unwrap(),
        "사업비는 1,200만⟦1⟧ 원⟦/1⟧"
    );
    // 빈칸만 굵은 것은 보이지 않는다.
    let session = with("사업비** **예산");
    assert_eq!(session.marked_text(&address("s1/p2")).unwrap(), "사업비 예산");
    let session = with("⟦가⟧ 나");
    assert_eq!(session.marked_text(&address("s1/p2")).unwrap(), "⟦⟦가⟧ 나");
    // 글 사이의 그림, 글상자, 각주는 주소의 마지막 마디다. 채우지 않은 누름틀은 안내문까지 하나다.
    let session = workshop_with_fields();
    let of = |at: &str| session.marked_text(&address(at)).unwrap();
    assert_eq!(of("s1/p5"), "그림⟦o1⟧상자⟦o2⟧");
    assert_eq!(of("s1/p6"), "주석⟦n1⟧뒤");
}

/// 받은 그대로 돌려주면 아무것도 바뀌지 않는다. 문서의 모든 문단에서 본다.
#[test]
fn 읽은_꼴을_그대로_돌려주면_문서가_그대로다() {
    let mut session = workshop_with_fields();
    let every: Vec<Address> = session
        .document()
        .every_paragraph()
        .map(|(path, _)| Address::of(session.document(), &path))
        .collect();
    let before = session.document().clone();
    for own in every {
        let text = session.marked_text(&own).unwrap();
        let outcome = rewrite(&mut session, &own.to_string(), &text);
        assert_eq!(outcome.said, Vec::<String>::new(), "{own}");
        assert!(*session.document() == before, "{own}: {text}");
    }
}

#[test]
fn 글_사이의_각주는_제자리에_남고_빠뜨리면_거절한다() {
    let mut session = workshop();
    rewrite(&mut session, "s1/p6", "고친 주석⟦n1⟧ 뒤의 글");
    assert_eq!(texts(&session)[5], "고친 주석 뒤의 글");
    assert_eq!(session.marked_text(&address("s1/p6")).unwrap(), "고친 주석⟦n1⟧ 뒤의 글");
    let note = address("s1/p6/n1/p1").resolve(session.document()).unwrap();
    assert_eq!(session.document().paragraph(&note).unwrap().plain_text(), "각주");
    let mut fail = |text: &str| {
        let own = session.run("text.rewrite", json!({ "at": "s1/p6", "text": text }));
        own.unwrap_err().to_string()
    };
    for (text, reason) in [
        ("각주가 없는 글", "`⟦n1⟧`"),
        ("⟦n1⟧둘⟦n1⟧", "차례대로 한 번씩"),
        ("주석⟦n1⟧ ⟦3⟧셋⟦/3⟧", "있는 표식: ⟦n1⟧"),
        ("주석⟦n1", "이 문단에 없다"),
    ] {
        let error = fail(text);
        assert!(error.contains(reason), "{text}: {error}");
    }
    let error = session
        .run("text.rewrite", json!({ "at": "s1/p6@2", "text": "가" }))
        .unwrap_err();
    assert!(error.to_string().contains("글자 자리"), "{error}");
}

#[test]
fn 줄바꿈은_새_문단이_되고_앞뒤_문단은_그대로다() {
    let mut session = with("가나 **다라** 마바");
    rewrite(&mut session, "s1/p2", "가나 다라\n새 문단\n마바");
    assert_eq!(texts(&session), ["처음", "가나 다라", "새 문단", "마바", "끝"]);
    assert_eq!(bold(&session, "s1/p2"), parts(&[("가나 ", false), ("다라", true)]));
    assert_eq!(bold(&session, "s1/p4"), parts(&[("마바", false)]));
}

#[test]
fn 링크로_감싼_말을_바꾸면_링크_안에_남는다() {
    let mut session = with("자세한 것은 누리집 참고");
    let link = json!({ "from": "s1/p2@7", "to": "s1/p2@10", "kind": "web", "target": "https://example.com" });
    session.run("field.hyperlink", link).unwrap();
    let linked = |session: &Session| -> String {
        let own = at(session, "s1/p2");
        let places: Vec<usize> = own.controls().map(|(at, _)| at).collect();
        String::from_utf16_lossy(&own.units()[places[0] + 1..places[1]])
    };
    assert_eq!(linked(&session), "누리집");
    let outcome = rewrite(&mut session, "s1/p2", "자세한 것은 홈페이지 참고");
    assert_eq!((linked(&session), outcome.said), ("홈페이지".into(), vec![]));
    assert_eq!(texts(&session)[1], "자세한 것은 홈페이지 참고");
}

/// 링크의 밖에 있던 낱말을 바꾼 글은 링크가 되지 않고, 감싸던 글이 없어진 링크는 남지 않으며 그렇게 말한다.
#[test]
fn 링크의_안팎을_함께_바꿔도_경계가_남는다() {
    for (new, linked, says) in [
        ("자세한 것은 전화로 문의", Some("전화로"), false),
        ("이런 내용은 홈페이지 참고", Some("홈페이지"), false),
        ("자세한 것은 참고", None, true),
        ("다른 글", None, true),
    ] {
        let mut session = with("자세한 것은 누리집 참고");
        let link = json!({ "from": "s1/p2@7", "to": "s1/p2@10", "kind": "web", "target": "https://example.com" });
        session.run("field.hyperlink", link).unwrap();
        let outcome = rewrite(&mut session, "s1/p2", new);
        let own = at(&session, "s1/p2");
        let places: Vec<usize> = own.controls().map(|(at, _)| at).collect();
        let inside = places
            .first()
            .map(|first| String::from_utf16_lossy(&own.units()[first + 1..places[1]]));
        assert_eq!((texts(&session)[1].as_str(), inside.as_deref()), (new, linked));
        let told = outcome.said.iter().any(|own| own.contains("링크"));
        assert_eq!(told, says, "{new}: {:?}", outcome.said);
    }
}

/// 모든 문단에 아무 글이나 새로 써도, 글은 적은 그대로고 문서의 틀과 옆 문단은 그대로다.
#[test]
fn 아무_글로_바꿔도_적은_글이_된다() {
    let words = [
        "가나다라마",
        "바사 아자차",
        " ",
        "주석",
        "뒤",
        ", ",
        "1,200",
        "😀",
        "끝",
        "\t",
        "⟦⟦",
        "나",
    ];
    for seed in 0..600 {
        let mut dice = Dice(seed * 31 + 7);
        let mut session = workshop_with_fields();
        let every: Vec<_> = session.document().every_paragraph().map(|(path, _)| path).collect();
        let path = dice.pick(&every).clone();
        let own = Address::of(session.document(), &path);
        let marked = session.marked_text(&own).unwrap();
        // 글 사이의 표식은 두고 나머지를 섞는다.
        let mut text = String::new();
        let mut rest = &marked[..];
        while let Some(start) = rest.find('⟦') {
            let end = start + rest[start..].find('⟧').unwrap() + '⟧'.len_utf8();
            (0..dice.roll(3)).for_each(|_| text.push_str(dice.pick(&words)));
            text.push_str(&rest[start..end]);
            rest = &rest[end..];
        }
        (0..dice.roll(4)).for_each(|_| text.push_str(dice.pick(&words)));
        let before = session.document().clone();
        let count = before.paragraphs().count();
        session
            .run("text.rewrite", json!({ "at": own, "text": text }))
            .unwrap_or_else(|error| panic!("{seed} {own} {text}: {error}"));
        assert_eq!(session.marked_text(&own).unwrap(), text, "{seed} {own}: {marked} →");
        assert_eq!(session.document().paragraphs().count(), count);
        let broken: Vec<_> = rules::broken(session.document()).into_iter().collect();
        assert_eq!(
            broken,
            rules::broken(&before).into_iter().collect::<Vec<_>>(),
            "{seed} {own}"
        );
    }
}
