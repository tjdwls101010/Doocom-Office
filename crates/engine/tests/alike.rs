//! 같은 기호로 시작하는데 모양이 다른 문단들을 찾고, 고른 것들을 한 번에 맞춘다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{Alike, FileFormat, Part, Session, View, Zone};
use serde_json::{Value, json};
use std::path::Path;

fn written(text: &str) -> Session {
    let mut own = Session::new(FileFormat::Hwpx, fonts());
    own.run("text.insert", json!({ "at": "s1/p1", "text": text })).unwrap();
    own
}

fn run(own: &mut Session, command: &str, with: Value) {
    own.run(command, with).unwrap();
}

fn size(own: &mut Session, paragraph: usize, size: &str) {
    let at = format!("s1/p{paragraph}");
    run(
        own,
        "char.format",
        json!({ "from": at, "to": at, "set": { "size": size } }),
    );
}

fn group<'a>(all: &'a [Alike], zone: Zone, mark: &str) -> &'a Alike {
    let own = all
        .iter()
        .find(|own| own.zone == zone && own.mark.as_deref() == Some(mark));
    own.unwrap_or_else(|| {
        panic!(
            "{zone:?} {mark}: {:?}",
            all.iter().map(|own| (own.zone, &own.mark)).collect::<Vec<_>>()
        )
    })
}

/// 모양마다의 문단들
fn places(own: &Alike) -> Vec<Vec<String>> {
    let looks = own.looks.iter();
    looks
        .map(|own| own.paragraphs.iter().map(|own| own.at.to_string()).collect())
        .collect()
}

#[test]
fn 글머리의_기호를_갈래로_묶는다() {
    let own = |text: &str| {
        let all = written(text).alike(false);
        all[0].mark.clone().unwrap_or_default()
    };
    for (text, mark) in [
        ("Ⅰ. 총칙", "Ⅰ."),
        ("Ⅳ 결론", "Ⅰ."),
        ("제3장 업무", "제1장"),
        ("제12조(목적) 이 규정은", "제1조"),
        ("3. 추진 배경", "1."),
        ("12.추진 일정", "1."),
        ("2.1. 세부 과제", "1.1."),
        ("2.1.3 세부 과제", "1.1.1"),
        ("나. 운영", "가."),
        ("다) 운영", "가)"),
        ("2) 운영", "1)"),
        ("(3) 운영", "(1)"),
        ("(라) 운영", "(가)"),
        ("③ 운영", "①"),
        ("❷ 운영", "❶"),
        ("□ 배경", "□"),
        ("ㅇ 이유", "ㅇ"),
        ("o 이유", "ㅇ"),
        ("- 세부", "-"),
        ("– 세부", "-"),
        ("※ 근거", "*"),
        ("* 근거", "*"),
        ("• 항목", "·"),
        ("❍ 항목", "❍"),
        ("▣ 항목", "▣"),
        ("IV. 결론", "Ⅰ."),
        ("➋ 운영", "➊"),
        ("➂ 운영", "➀"),
        ("\u{F02B3} 운영", "\u{F02B1}"),
        ("△ 14개 기관이 참여", "△"),
        ("- 3월 실적", "-"),
        ("- 3개소", "-"),
        ("△ 2단계", "△"),
        ("- 2026년", "-"),
        // 기호가 아닌 것들
        ("2026년 계획", ""),
        ("12. 5. 까지 낸다", ""),
        ("2026. 12. 5.", ""),
        ("1.5배로 늘었다", ""),
        ("3 개를 샀다", ""),
        ("○○○ 과장", ""),
        ("-5% 줄었다", ""),
        ("가운데를 본다", ""),
        ("office는 닫는다", ""),
        ("--- 자르는 선 ---", ""),
        ("△14.4", ""),
        ("▲240,000", ""),
        ("- 0.7", ""),
        ("- 14 -", ""),
        ("△14.4억원", ""),
        ("▼ 3.5%p", ""),
        ("△1,200 (△3.4)", ""),
        ("1.1 목적", ""),
        ("보통 글이다", ""),
    ] {
        assert_eq!(own(text), mark, "{text}");
    }
    // 뒤에 글이 없으면 기호가 아니다.
    assert_eq!(own("□"), "");
}

#[test]
fn 목차의_장_제목과_붙임은_본문이_아니다() {
    let mut session = written(
        "Ⅰ. 총칙\n1. 목적\t1\n2. 범위\t2\nⅡ. 업무\n1. 접수\t5\n붙임 1. 서식\t9\n\nⅠ. 총칙\n1. 목적\n본문이다\n[별지 제1호 서식]\n1. 신청인",
    );
    let all = session.alike(false);
    assert_eq!(places(group(&all, Zone::Contents, "Ⅰ.")), [["s1/p1", "s1/p4"]]);
    assert_eq!(places(group(&all, Zone::Contents, "1.")), [["s1/p2", "s1/p3", "s1/p5"]]);
    assert_eq!(places(group(&all, Zone::Body, "Ⅰ.")), [["s1/p8"]]);
    assert_eq!(places(group(&all, Zone::Body, "1.")), [["s1/p9"]]);
    assert_eq!(places(group(&all, Zone::Appendix, "1.")), [["s1/p12"]]);
}

#[test]
fn 자리가_다르면_같은_기호여도_따로_묶는다() {
    let mut session = written(
        "차 례\n1. 배경\t1\n2. 내용\t3\n3. 일정\t7\n1. 배경\n본문이다. 모두 12\n2. 내용\n표\n붙임  계획서 1부.  끝.\n붙임 1. 세부 계획\n1. 준비물",
    );
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p8", "rows": 2, "columns": 2, "text": [["1. 항목", "값"], ["(53)", "(12) 명"]] }),
    );
    let all = session.alike(false);
    assert_eq!(places(group(&all, Zone::Contents, "1.")), [["s1/p2", "s1/p3", "s1/p4"]]);
    assert_eq!(places(group(&all, Zone::Body, "1.")), [["s1/p5", "s1/p7"]]);
    assert_eq!(places(group(&all, Zone::Appendix, "1.")), [["s1/p12"]]);
    assert_eq!(places(group(&all, Zone::Table, "1.")), [["s1/p9/t1/r1c1/p1"]]);
    // 표 안의 괄호 수는 값이다.
    assert!(!all.iter().any(|own| own.mark.as_deref() == Some("(1)")), "{all:?}");
}

#[test]
fn 굵은_말이_더_많아도_보통_글이_섞였으면_보통_글의_모양이다() {
    let mut session = written("○ 굵은 말이 훨씬 많은 문단 그리고 보통\n○ 굵은 말이 적은 문단\n○ 모두 굵은 제목");
    for (from, to) in [("s1/p1@0", "s1/p1@15"), ("s1/p2@0", "s1/p2@4"), ("s1/p3", "s1/p3")] {
        run(
            &mut session,
            "char.format",
            json!({ "from": from, "to": to, "set": { "bold": true } }),
        );
    }
    let all = session.alike(false);
    assert_eq!(
        places(group(&all, Zone::Body, "○")),
        [vec!["s1/p1", "s1/p2"], vec!["s1/p3"]]
    );
    // 맞춰도 굵은 말은 굵은 채로 남는다.
    size(&mut session, 2, "12pt");
    run(
        &mut session,
        "format.match",
        json!({ "like": "s1/p2", "paragraphs": ["s1/p1"] }),
    );
    let own = session.inspect(Part::Formats, &View::default(), Path::new("")).unwrap();
    let first = own["paragraphs"][0].to_string();
    assert!(first.contains("\"bold\":true") && first.contains("12pt"), "{first}");
}

#[test]
fn 기호만_보통인_굵은_제목은_짧아도_굵은_글이다() {
    let mut session = written(
        "머리\n ➊ 현장 전문가\n ➋ 지역 혁신 및 공공서비스 공급 강화와 제도 개선\n ➌ (도입) 검정 굵은 본문을 길게 적은 문단",
    );
    for (from, to) in [("s1/p2@3", "s1/p2@9"), ("s1/p3@3", "s1/p3@26"), ("s1/p4@7", "s1/p4@25")] {
        run(
            &mut session,
            "char.format",
            json!({ "from": from, "to": to, "set": { "bold": true } }),
        );
    }
    // 머리말만 파란 보통 글이다. 굵기만 다른 것이 아니라 강조다.
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p4@3", "to": "s1/p4@7", "set": { "color": "#0000FF" } }),
    );
    let all = session.alike(false);
    let own = group(&all, Zone::Body, "➊");
    assert_eq!(places(own), [["s1/p2", "s1/p3", "s1/p4"]]);
    assert_eq!(own.looks[0].char["bold"], true);
}

#[test]
fn 이어지는_두_단계_번호는_기호다() {
    let mut session = written("1.1\t목적\n글이다\n1.2 범위\n1.5 배로 늘었다\n3.2 결과가 나왔다\n2.1 준비");
    let all = session.alike(false);
    // 1.1과 1.2가 이어지는 1장만이다. 3.2와 2.1은 혼자라 값일 수 있다.
    assert_eq!(places(group(&all, Zone::Body, "1.1")), [["s1/p1", "s1/p3", "s1/p4"]]);
}

#[test]
fn 수로_끝나는_각주는_목차가_아니고_표_안의_목차는_목차다() {
    let mut session = written(
        "○ 수출은 늘었다\n    * 증감률 : [4월] 13.6 → [5월] 11.5\n    * 일평균 : [4월] 11.2 → [5월] 9.0\n    * 누계    : [4월] 10.1 → [5월] 10.3\n○ 수입은 줄었다\n표",
    );
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p6", "rows": 1, "columns": 1, "text": [["Ⅰ. 총칙 ········ 1\nⅡ. 업무 ········ 4\nⅢ. 부칙 ········ 9"]] }),
    );
    let all = session.alike(false);
    assert_eq!(places(group(&all, Zone::Body, "○")), [["s1/p1", "s1/p5"]]);
    assert_eq!(group(&all, Zone::Body, "*").looks[0].paragraphs.len(), 3);
    assert_eq!(group(&all, Zone::Contents, "Ⅰ.").looks[0].paragraphs.len(), 3);
}

#[test]
fn 표로_꾸민_붙임_머리부터_붙임이다() {
    let mut session = written("□ 추진 배경\n본문이다\n표\n□ 수립 배경\n표\n□ 다음");
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p5", "rows": 1, "columns": 2, "text": [["붙임 1", "안전관리 계획의 개요"]] }),
    );
    // 별표를 말하기만 하는 칸은 머리가 아니다.
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p3", "rows": 2, "columns": 2, "text": [["별표 1 참고", "값"], ["둘", "셋"]] }),
    );
    let all = session.alike(false);
    let body = &places(group(&all, Zone::Body, "□"))[0];
    let appendix = &places(group(&all, Zone::Appendix, "□"))[0];
    assert_eq!((body.len(), appendix.len()), (2, 1), "{body:?} {appendix:?}");
}

#[test]
fn 표로_꾸민_붙임은_다음_장이나_구역에서_끝난다() {
    let mut session = written("제1장 총칙\n□ 하나\n표\n□ 서식 설명\n제2장 업무\n□ 둘\n□ 셋\n표\n□ 넷\n□ 다음 구역");
    for (at, text) in [("s1/p8", "붙임 자료를 참고하시기 바랍니다"), ("s1/p3", "붙임 1")] {
        run(
            &mut session,
            "table.create",
            json!({ "at": at, "rows": 1, "columns": 2, "text": [[text, "제목"]] }),
        );
    }
    let count = |all: &[Alike], zone: Zone| {
        group(all, zone, "□")
            .looks
            .iter()
            .map(|own| own.paragraphs.len())
            .sum::<usize>()
    };
    let all = session.alike(false);
    assert_eq!((count(&all, Zone::Body), count(&all, Zone::Appendix)), (5, 1));
    // 구역이 바뀌어도 본문으로 돌아온다.
    let mut session = written("□ 하나\n□ 둘\n표\n□ 붙임의 글\n□ 다음 구역");
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p3", "rows": 1, "columns": 2, "text": [["붙임", "제목"]] }),
    );
    let last = group(&session.alike(false), Zone::Appendix, "□").looks[0].paragraphs[1]
        .at
        .clone();
    run(&mut session, "section.split", json!({ "at": last }));
    let all = session.alike(false);
    assert_eq!((count(&all, Zone::Body), count(&all, Zone::Appendix)), (3, 1));
}

#[test]
fn 글자가_쓰지_않는_모양의_빈칸은_함께_맞춘다() {
    let mut session = written("□ 하나\n□ 둘 셋 넷 다섯\n□ 여섯 일곱 여덟");
    for (at, set) in [
        // 기호 뒤의 빈칸만 크다.
        ("s1/p2@1", json!({ "size": "20pt" })),
        // 밑줄을 친 빈칸은 빈칸도 보이는 것이다.
        ("s1/p3@4", json!({ "underline": { "place": "below" } })),
    ] {
        let (path, from) = at.split_once('@').unwrap();
        let to = format!("{path}@{}", from.parse::<usize>().unwrap() + 1);
        run(&mut session, "char.format", json!({ "from": at, "to": to, "set": set }));
    }
    for at in ["s1/p2", "s1/p3"] {
        run(
            &mut session,
            "char.format",
            json!({ "from": at, "to": at, "set": { "color": "#0000FF" } }),
        );
    }
    run(
        &mut session,
        "format.match",
        json!({ "like": "s1/p1", "paragraphs": ["s1/p2", "s1/p3"] }),
    );
    let own = session.inspect(Part::Formats, &View::default(), Path::new("")).unwrap();
    let paragraphs = &own["paragraphs"].as_array().unwrap()[1..];
    assert!(!paragraphs[0].to_string().contains("20pt"), "{own}");
    assert!(paragraphs[1]["runs"].to_string().contains("underline"), "{own}");
}

#[test]
fn 강조한_말_속의_빈칸은_강조로_남고_들여_쓴_빈칸에는_선이_생기지_않는다() {
    let mut session = written("□ 밑줄이 있는 기준 문단\n   □ 보통으로 시작해 굵은 말 하나를 둔 문단");
    let mut set = |from: &str, to: &str, set: Value| {
        run(
            &mut session,
            "char.format",
            json!({ "from": from, "to": to, "set": set }),
        );
    };
    set(
        "s1/p1",
        "s1/p1",
        json!({ "underline": { "place": "below" }, "size": "15pt" }),
    );
    // 앞의 빈칸은 글과 크기가 다르다. 실제 문서의 글자에는 보이지 않는 테두리의 번호가 있기도 하다.
    set("s1/p2@0", "s1/p2@3", json!({ "size": "13pt" }));
    set("s1/p2@15", "s1/p2@19", json!({ "bold": true }));
    set("s1/p2@17", "s1/p2@18", json!({ "spacing": -5 }));
    run(
        &mut session,
        "format.match",
        json!({ "like": "s1/p1", "paragraphs": ["s1/p2"] }),
    );
    let own = session.document().paragraphs().nth(1).unwrap().1.clone();
    let styles = &session.document().styles;
    let look = |at: usize| styles.char_shape(own.shape_at(own.text_start() + at)).cloned().unwrap();
    assert_eq!((look(1).size, look(1).underline), (look(5).size, None));
    assert!(look(5).underline.is_some());
    assert!(
        look(17).bold && look(17).size == look(16).size && look(17).underline.is_some(),
        "{:?}",
        look(17)
    );
}

#[test]
fn 들여_쓴_빈칸은_글과_모양이_같아도_밑줄을_받지_않고_0장도_읽는다() {
    let mut session = written("제0장 서론\n□ 밑줄이 있는 기준\n    □ 들여 쓴 문단");
    assert_eq!(group(&session.alike(false), Zone::Body, "제1장").looks.len(), 1);
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p2", "to": "s1/p2", "set": { "underline": { "place": "below" }, "size": "15pt" } }),
    );
    run(
        &mut session,
        "format.match",
        json!({ "like": "s1/p2", "paragraphs": ["s1/p3"] }),
    );
    let own = session.document().paragraphs().nth(2).unwrap().1.clone();
    let look = |at: usize| {
        session
            .document()
            .styles
            .char_shape(own.shape_at(own.text_start() + at))
            .cloned()
            .unwrap()
    };
    assert!(look(3).underline.is_none() && look(3).size == look(4).size && look(4).underline.is_some());
    // 거꾸로 맞추면 빈칸의 밑줄도 함께 없어진다.
    let mut session = written("머리\n□ 보통 기준\n    □ 밑줄이 있던 문단");
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p3", "to": "s1/p3", "set": { "underline": { "place": "below" }, "shade": "#FFFF00" } }),
    );
    run(
        &mut session,
        "format.match",
        json!({ "like": "s1/p2", "paragraphs": ["s1/p3"] }),
    );
    let own = session.document().paragraphs().nth(2).unwrap().1.clone();
    for (_, id) in own.shapes_in(own.text_start()..own.len()) {
        let look = session.document().styles.char_shape(id).unwrap();
        assert!(look.underline.is_none() && look.shade.is_none());
    }
}

/// 여덟 문단. 넷째와 여섯째는 크기가, 일곱째는 색이 다르고, 둘째에는 굵은 강조가 있다.
fn uneven() -> Session {
    let mut own = written(
        "ㅇ 하나 둘 셋 넷\nㅇ 강조 말을 둔 글\nㅇ 셋째 글\nㅇ 넷째 글\n- 다른 기호\nㅇ 여섯째 글\nㅇ 일곱째 글\nㅇ 여덟째 글",
    );
    size(&mut own, 4, "15pt");
    size(&mut own, 6, "15pt");
    run(
        &mut own,
        "char.format",
        json!({ "from": "s1/p7", "to": "s1/p7", "set": { "color": "#FF0000" } }),
    );
    run(
        &mut own,
        "char.format",
        json!({ "from": "s1/p2@2", "to": "s1/p2@4", "set": { "bold": true } }),
    );
    // 줄을 맞추려고 준 자간은 다른 모양이 아니다.
    run(
        &mut own,
        "char.format",
        json!({ "from": "s1/p3", "to": "s1/p3", "set": { "spacing": -3 } }),
    );
    run(
        &mut own,
        "char.format",
        json!({ "from": "s1/p6@0", "to": "s1/p6@4", "set": { "spacing": -7, "ratio": 95 } }),
    );
    run(
        &mut own,
        "char.format",
        json!({ "from": "s1/p6@2", "to": "s1/p6@4", "set": { "bold": true } }),
    );
    own
}

#[test]
fn 가장_많은_글자의_모양으로_가르고_강조와_자간은_보지_않는다() {
    let mut session = uneven();
    let all = session.alike(false);
    let own = group(&all, Zone::Body, "ㅇ");
    assert_eq!(
        places(own),
        [
            vec!["s1/p1", "s1/p2", "s1/p3", "s1/p8"],
            vec!["s1/p4", "s1/p6"],
            vec!["s1/p7"]
        ]
    );
    assert_eq!(own.looks[1].char["size"], "15pt");
    assert_eq!(own.looks[2].char["color"], "#FF0000");
    assert!(own.looks[0].char.get("spacing").is_none() && own.looks[0].para.is_none());
    assert_eq!(own.looks[0].paragraphs[0].text, "ㅇ 하나 둘 셋 넷");
    assert_eq!(own.looks[0].paragraphs[0].page, Some(1));
    // 간격까지 견주면 더 갈린다.
    run(
        &mut session,
        "para.format",
        json!({ "from": "s1/p8", "to": "s1/p8", "set": { "space_before": "5pt" } }),
    );
    assert_eq!(group(&session.alike(false), Zone::Body, "ㅇ").looks.len(), 3);
    let all = session.alike(true);
    let own = group(&all, Zone::Body, "ㅇ");
    assert_eq!(own.looks.len(), 4);
    let last = own
        .looks
        .iter()
        .find(|own| own.paragraphs[0].at.to_string() == "s1/p8")
        .unwrap();
    assert_eq!(last.para.as_ref().unwrap()["space_before"], "5pt");
}

#[test]
fn 고른_문단들만_맞추고_강조와_자간을_지킨다() {
    let mut session = uneven();
    run(
        &mut session,
        "para.format",
        json!({ "from": "s1/p1", "to": "s1/p1", "set": { "line_spacing": { "percent": 180 }, "space_after": "3pt", "margin_left": "9pt" } }),
    );
    let before = session.document().clone();
    let look = |own: &mut Session, at: &str| {
        let view = View {
            at: Some(at.parse().unwrap()),
            ..View::default()
        };
        own.inspect(Part::Formats, &view, Path::new("")).unwrap()["paragraphs"][0].clone()
    };
    run(
        &mut session,
        "format.match",
        json!({ "like": "s1/p1", "paragraphs": ["s1/p4", "s1/p6"] }),
    );
    let all = session.alike(false);
    let own = group(&all, Zone::Body, "ㅇ");
    assert_eq!(places(own)[0], ["s1/p1", "s1/p2", "s1/p3", "s1/p4", "s1/p6", "s1/p8"]);
    // 여섯째의 굵은 말은 굵은 채 크기만 따라오고, 자간은 글자마다 남는다.
    let six = look(&mut session, "s1/p6");
    let runs = six["runs"].as_array().unwrap();
    let bold = runs.iter().find(|own| own["char"]["bold"] == true).unwrap();
    assert_eq!(
        (&six["char"]["size"], &bold["char"]["spacing"]),
        (&json!("10pt"), &json!(-7)),
        "{six}"
    );
    assert!(runs.iter().all(|own| own["char"].get("size").is_none()), "{six}");
    assert!(
        runs.iter()
            .any(|own| own["char"]["spacing"] == -7 && own["char"]["bold"] != true),
        "{six}"
    );
    // 문단의 간격은 그대로다.
    assert_ne!(
        look(&mut session, "s1/p4")["para"]["line_spacing"],
        json!({ "percent": 180 })
    );
    assert_eq!(session.undo_name(), Some("서식 맞추기"));
    assert!(session.undo() && *session.document() == before);
    // 간격까지. 여백은 문단의 것이다.
    run(
        &mut session,
        "format.match",
        json!({ "like": "s1/p1", "paragraphs": ["s1/p7"], "gaps": true }),
    );
    let seven = look(&mut session, "s1/p7")["para"].clone();
    assert_eq!(
        (&seven["line_spacing"], &seven["space_after"], &seven["margin_left"]),
        (&json!({ "percent": 180 }), &json!("3pt"), &json!("0pt"))
    );
    let error = session
        .run("format.match", json!({ "like": "s1/p1", "paragraphs": [] }))
        .unwrap_err();
    assert!(error.to_string().contains("하나 이상"), "{error}");
}

#[test]
fn 떨어진_칸들도_맞추고_저장하고_다시_열어도_같다() {
    let mut session = written("표");
    let rows: Vec<Value> = (1..=4).map(|own| json!([format!("- 항목 {own}"), "값"])).collect();
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p1", "rows": 4, "columns": 2, "text": rows }),
    );
    let cell = |row: usize| format!("s1/p2/t1/r{row}c1/p1");
    for row in [2, 4] {
        run(
            &mut session,
            "char.format",
            json!({ "from": cell(row), "to": cell(row), "set": { "size": "8pt", "bold": true } }),
        );
    }
    assert_eq!(group(&session.alike(false), Zone::Table, "-").looks.len(), 2);
    run(
        &mut session,
        "format.match",
        json!({ "like": cell(1), "paragraphs": [cell(2), cell(4)] }),
    );
    assert_eq!(group(&session.alike(false), Zone::Table, "-").looks.len(), 1);
    for format in [FileFormat::Hwpx, FileFormat::Hwp] {
        let bytes = session.to_bytes_as(format).unwrap().0;
        let mut again = Session::from_bytes(&bytes, fonts()).unwrap();
        assert_eq!(
            group(&again.alike(false), Zone::Table, "-").looks.len(),
            1,
            "{format:?}"
        );
    }
}

#[test]
fn 모양_보기가_같은_묶음을_한_줄로_말한다() {
    let mut session = uneven();
    let told = session.inspect(Part::Looks, &View::default(), Path::new("")).unwrap();
    let alike = told["alike"].as_array().unwrap();
    assert_eq!(alike.len(), 1);
    let line = alike[0].as_str().unwrap();
    assert!(
        line.starts_with("본문 ㅇ: 4문단(s1/p1~p3, s1/p8)") && line.contains("2문단(s1/p4, s1/p6) {\"size\":\"15pt\"}"),
        "{line}"
    );
    let mut session = written("ㅇ 하나\nㅇ 둘");
    let told = session.inspect(Part::Looks, &View::default(), Path::new("")).unwrap();
    assert!(told.get("alike").is_none());
}
