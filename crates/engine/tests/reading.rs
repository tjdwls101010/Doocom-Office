//! AI가 읽는 꼴: 문단마다 한 줄, 표는 줄마다 한 줄, 모양의 요약

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{Address, FileFormat, Operation, Part, Session, Stage, View};
use serde_json::{Value, json};
use std::path::Path;

fn read(session: &mut Session, part: Part, view: &View) -> Value {
    session.inspect(part, view, Path::new("")).unwrap()
}

/// 값들이 적힌 차례는 뜻이 없다. 함께 빌드한 것에 따라 달라지기도 한다.
fn in_order(own: &str) -> String {
    own.replace("{\"size\":\"14pt\",\"bold\":true}", "{\"bold\":true,\"size\":\"14pt\"}")
}

fn lines(session: &mut Session, view: &View) -> Vec<String> {
    let own = read(session, Part::Lines, view);
    own["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|own| own.as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn 문단마다_한_줄이고_표는_줄마다_한_줄이다() {
    let mut session = workshop_with_fields();
    let own = lines(&mut session, &View::default());
    assert_eq!(
        own,
        [
            // 첫 문단은 14pt로 진하지만 모두 그러하므로 섞인 것이 아니다.
            "[s1/p1 · 1쪽] 가나다라마",
            "[s1/p2] 바사 아자차",
            "[s1/p3 · 번호 1.] 카타 파하",
            "[s1/p4 · 2쪽 · ⟦t1⟧=표 32×14mm] ⟦t1⟧",
            "[s1/p4/t1] 표 3줄 3칸",
            // 합친 칸은 덮는 줄과 칸의 범위로 부른다.
            "[s1/p4/t1/r1] c1-2: 이름 | r1-2c3: 비고",
            "[s1/p4/t1/r2] c1: 성진 | c2: 서울",
            "[s1/p4/t1/r3] c1: | c2: 부산 | c3: 없음",
            "[s1/p4/t1/caption/p1 · 캡션] 표 이름",
            "[s1/p5 · 3쪽 · ⟦o1⟧=그림 11×5mm · ⟦o2⟧=글상자 11×5mm] 그림⟦o1⟧상자⟦o2⟧",
            "[s1/p5/o2/p1 · 글상자] 상자",
            "[s1/p6 · ⟦n1⟧=주석] 주석⟦n1⟧뒤",
            "[s1/p6/n1/p1 · 주석] 각주",
            "[s1/p7] 끝",
        ]
        .into_iter()
        .chain(own[14..].iter().map(|own| &own[..]))
        .collect::<Vec<_>>()
    );
    // 빈 누름틀은 안내문이 글이 아니라는 것을 말한다.
    let blank = own.iter().find(|own| own.contains("누름틀")).unwrap();
    assert!(blank.contains("⟦f1⟧"), "{blank}");
}

#[test]
fn 섞인_모양은_명령에_줄_수_있는_값으로_말한다() {
    let mut session = Session::from_bytes(
        &hwpx(&[("<hp:t>처음</hp:t>", &[]), ("<hp:t>예산은 백만 원이다</hp:t>", &[])]),
        fonts(),
    )
    .unwrap();
    let set = json!({ "from": "s1/p2@4", "to": "s1/p2@8", "set": { "bold": true, "size": "14pt" } });
    session.run("char.format", set).unwrap();
    let second = |session: &mut Session| in_order(&lines(session, &View::default())[1]);
    assert_eq!(
        second(&mut session),
        "[s1/p2 · ⟦1⟧={\"bold\":true,\"size\":\"14pt\"}] 예산은 ⟦1⟧백만 원⟦/1⟧이다"
    );
    // 줄을 맞추려고 자간만 바꾼 것은 적지 않는다. 고쳐 써도 고치지 않은 글자의 자간은 남는다.
    session.undo();
    session
        .run(
            "char.format",
            json!({ "from": "s1/p2@4", "to": "s1/p2@8", "set": { "spacing": -7 } }),
        )
        .unwrap();
    assert_eq!(second(&mut session), "[s1/p2] 예산은 백만 원이다");
    let spacing = |session: &Session, at: usize| {
        let own = &session.document().sections[0].paragraphs[1];
        session
            .document()
            .styles
            .char_shape(own.shape_at(at))
            .unwrap()
            .spacing
            .0[0]
    };
    let outcome = session
        .run(
            "text.rewrite",
            json!({ "at": "s1/p2", "text": "올해 예산은 백만 원이다" }),
        )
        .unwrap();
    assert!(outcome.said.is_empty(), "{:?}", outcome.said);
    assert_eq!([3, 7, 8, 11, 12].map(|at| spacing(&session, at)), [0, -7, -7, 0, 0]);
}

#[test]
fn 길면_끊고_이어_읽을_곳을_준다() {
    let long = "가나다라마바사아자차 ".repeat(200);
    let own: Vec<String> = (0..20).map(|own| format!("<hp:t>{own} {long}</hp:t>")).collect();
    let own: Vec<(&str, &[(usize, i32)])> = own.iter().map(|own| (&own[..], &[][..])).collect();
    let mut session = Session::from_bytes(&hwpx(&own), fonts()).unwrap();
    let (mut view, mut all, mut calls) = (View::default(), vec![], 0);
    loop {
        let own = read(&mut session, Part::Lines, &view);
        assert_eq!(own["total"], 20);
        all.extend(
            own["lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|own| own.as_str().unwrap().len()),
        );
        calls += 1;
        // 이어 읽은 첫 줄에도 쪽이 있다.
        assert!(own["lines"][0].as_str().unwrap().contains("쪽]"));
        let Some(next) = own["next"].as_str() else { break };
        view.cursor = Some(next.to_owned());
    }
    assert_eq!((all.len(), calls > 1), (20, true));
}

#[test]
fn 글이_없는_문단이_많아도_끊는다() {
    let own = vec![("<hp:t></hp:t>", &[][..]); 3000];
    let mut session = Session::from_bytes(&hwpx(&own), fonts()).unwrap();
    let own = read(&mut session, Part::Lines, &View::default());
    let size: usize = own["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|own| own.as_str().unwrap().len())
        .sum();
    assert!(size < 20_000 && own["next"].is_string(), "{size}");
}

/// 줄을 맞추려고 앞의 몇 글자만 좁힌 문단에 새 글을 넣어도 그 자간이 번지지 않는다.
#[test]
fn 새_글은_가장_많은_글자의_자간을_받는다() {
    let mut session = Session::from_bytes(
        &hwpx(&[
            ("<hp:t>처음</hp:t>", &[]),
            ("<hp:t>올해 예산은 백만 원이다</hp:t>", &[]),
        ]),
        fonts(),
    )
    .unwrap();
    for (from, to, set) in [(0, 2, json!({ "spacing": -15 })), (7, 9, json!({ "bold": true }))] {
        let own = json!({ "from": format!("s1/p2@{from}"), "to": format!("s1/p2@{to}"), "set": set });
        session.run("char.format", own).unwrap();
    }
    session
        .run(
            "text.rewrite",
            json!({ "at": "s1/p2", "text": "올해 예산은 ⟦1⟧백만⟦/1⟧ 원이라고 한다" }),
        )
        .unwrap();
    let own = &session.document().sections[0].paragraphs[1];
    let spacing = |at| {
        session
            .document()
            .styles
            .char_shape(own.shape_at(at))
            .unwrap()
            .spacing
            .0[0]
    };
    let all: Vec<_> = (0..own.len()).map(spacing).collect();
    assert_eq!(all[..2], [-15, -15]);
    assert!(all[2..].iter().all(|own| *own == 0), "{all:?}");
}

#[test]
fn 고른_곳과_찾는_말로_좁힌다() {
    let mut session = workshop();
    let at = |own: &str| View {
        at: Some(own.parse().unwrap()),
        ..View::default()
    };
    assert_eq!(lines(&mut session, &at("s1/p2")), ["[s1/p2 · 1쪽] 바사 아자차"]);
    let words = View {
        query: Some("서울".into()),
        ..View::default()
    };
    let own = lines(&mut session, &words);
    // 표의 머리와 그 말이 든 줄
    assert_eq!(own.len(), 2);
    assert!(own[1].ends_with("c1: 성진 | c2: 서울"));
}

#[test]
fn 모양의_요약은_많은_것부터고_나머지는_다른_것만_적는다() {
    let mut session = workshop();
    let own = read(&mut session, Part::Looks, &View::default());
    let looks: Vec<&str> = own["looks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|own| own.as_str().unwrap())
        .collect();
    assert_eq!(own["total"], 3);
    // 2번과 5~7번 문단, 글이 있는 칸 여섯, 캡션, 글상자, 각주
    assert!(
        looks[0].starts_with("13문단(s1/p2, s1/p5~p7, s1/p4/t1 안 7문단, s1/p5/o2 안 1문단, s1/p6/n1 안 1문단) {"),
        "{}",
        looks[0]
    );
    assert!(looks[0].contains("\"size\":\"10pt\"") && looks[0].contains("\"alignment\":\"left\""));
    // 많으면 나누어 읽는다.
    let one = |session: &mut Session, cursor: Option<String>| {
        read(
            session,
            Part::Looks,
            &View {
                limit: Some(1),
                cursor,
                ..View::default()
            },
        )
    };
    let head = one(&mut session, None);
    assert_eq!(head["looks"][0], own["looks"][0]);
    let second = one(&mut session, head["next"].as_str().map(str::to_owned));
    assert_eq!(second["looks"][0], own["looks"][1]);
    let rest: Vec<String> = looks[1..].iter().map(|own| in_order(own)).collect();
    assert!(
        rest.contains(&"1문단(s1/p1) {\"char\":{\"bold\":true,\"size\":\"14pt\"}}".to_owned()),
        "{rest:?}"
    );
    assert!(
        rest.iter().any(|own| own.starts_with("1문단(s1/p3) {\"list\":")),
        "{rest:?}"
    );
}

/// `[주소 · 사실들] 글`을 주소와 글로. 표의 줄은 칸마다 하나씩이다. 글이 따로 온 칸(`c2↓`)과 문단이 여럿인 칸의 둘째부터는 빼지 않고 함께 준다.
fn taken(line: &str) -> Vec<(String, String)> {
    let inside = |own: &str| -> usize {
        // 사실 속의 대괄호와 따옴표를 건너 닫는 자리를 찾는다. 사실은 문단의 글을 `…`로 감싸 담는다.
        let (mut depth, mut quoted) = (0, false);
        for (at, letter) in own.char_indices() {
            match letter {
                '`' | '"' => quoted = !quoted,
                '[' if !quoted => depth += 1,
                ']' if !quoted => {
                    depth -= 1;
                    if depth == 0 {
                        return at;
                    }
                }
                _ => {}
            }
        }
        panic!("닫히지 않았다: {own}")
    };
    let end = inside(line);
    let address = line[1..end].split(" · ").next().unwrap().to_owned();
    let text = line[end + 1..].strip_prefix(' ').unwrap_or("");
    let last = address.rsplit('/').next().unwrap();
    if !last.starts_with('r') {
        return if last.starts_with('t') {
            vec![]
        } else {
            vec![(address, text.to_owned())]
        };
    }
    let row: usize = last[1..].parse().unwrap();
    let table = address.rsplit_once('/').unwrap().0;
    let mut out = vec![];
    for cell in text.split(" | ").filter(|own| !own.ends_with('↓')) {
        let at = cell.find([':', '[']).unwrap();
        let name = &cell[..at];
        // `r1-2c3`과 `c1-2`는 첫 줄과 첫 칸의 자리다.
        let (own_row, column) = name.split_once('c').unwrap_or(("", ""));
        let first = |own: &str| own.split('-').next().unwrap().to_owned();
        let own_row = own_row.strip_prefix('r').map_or(row.to_string(), first);
        let place = if name.starts_with('b') {
            name.to_owned()
        } else {
            format!("r{own_row}c{}", first(column))
        };
        for (index, own) in cell[at..].split(" ¶").enumerate() {
            let own = own.strip_prefix(':').unwrap_or(own);
            let own = if own.starts_with('[') {
                &own[inside(own) + 1..]
            } else {
                own
            };
            let own = own.strip_prefix(':').unwrap_or(own);
            out.push((
                format!("{table}/{place}/p{}", index + 1),
                own.strip_prefix(' ').unwrap_or("").to_owned(),
            ));
        }
    }
    out
}

/// 읽은 글을 그대로 돌려주면 아무것도 바뀌지 않는다. 돌려준 문단의 수를 준다.
fn give_back(session: &mut Session) -> usize {
    let (mut view, mut all) = (everything(), vec![]);
    loop {
        let own = read(session, Part::Lines, &view);
        all.extend(
            own["lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|own| own.as_str().unwrap().to_owned()),
        );
        let Some(next) = own["next"].as_str() else { break };
        view.cursor = Some(next.to_owned());
    }
    let was = session.document().clone();
    let given: Vec<(String, String)> = all.iter().flat_map(|own| taken(own)).collect();
    let ops: Vec<Value> = given
        .iter()
        .map(|(at, text)| json!({ "do": "text.rewrite", "with": { "at": at, "text": text } }))
        .collect();
    let ops: Vec<Operation> = serde_json::from_value(ops.into()).unwrap();
    let again = ops.clone();
    let mut errand = session.errand(None).unwrap();
    let outcome = errand.run(ops).unwrap_or_else(|error| panic!("{error:?}"));
    assert!(outcome.said.is_empty(), "{:?}", outcome.said);
    if errand.has_changes() {
        session.run_all(again, None).unwrap();
        for (path, own) in was.every_paragraph() {
            let now = session.document().paragraph(&path).unwrap();
            assert_eq!(now.units(), own.units(), "{}", Address::of(&was, &path));
            assert!(now == own, "{} {own:?} {now:?}", Address::of(&was, &path));
        }
        panic!("문단 밖이 바뀌었다");
    }
    given.len()
}

/// 여러 가지가 섞인 문서. 7번 문단부터가 더한 것이다.
fn mixed() -> Session {
    let begin = |id: u32, kind: &str, name: &str| {
        format!(
            r#"<hp:ctrl><hp:fieldBegin id="{id}" type="{kind}" name="{name}" editable="1" dirty="1" zorder="1" fieldid="{id}"><hp:parameters cnt="1" name=""><hp:stringParam name="Command">x</hp:stringParam></hp:parameters>"#
        )
    };
    let end = |id: u32| {
        format!(r#"</hp:ctrl><hp:t>이음</hp:t><hp:ctrl><hp:fieldEnd beginIDRef="{id}" fieldid="{id}"/></hp:ctrl>"#)
    };
    let link = format!(
        "<hp:t>앞</hp:t>{}</hp:fieldBegin>{}<hp:t>뒤</hp:t>",
        begin(21, "HYPERLINK", ""),
        end(21)
    );
    let note = r#"<hp:subList><hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>숨은말</hp:t></hp:run></hp:p></hp:subList>"#;
    let memo = format!("{}{note}</hp:fieldBegin>{}", begin(22, "MEMO", ""), end(22));
    let hidden = format!("<hp:t>글</hp:t><hp:ctrl><hp:hiddenComment>{note}</hp:hiddenComment></hp:ctrl>");
    let deleted = r#"<hp:t>금액 <hp:deleteBegin Id="7" TcId="1"/>백만<hp:deleteEnd Id="7" TcId="1"/>이백만 원</hp:t>"#;
    let more = [
        &link[..],
        &memo,
        &hidden,
        deleted,
        "<hp:t>성명:          </hp:t>",
        "<hp:t>  </hp:t>",
    ];
    let bytes = workshop_bytes(&more);
    // 5번 문단의 그림만 떠 있게 한다.
    let float = |own: String| {
        let at = own.find("<hp:pic ").unwrap_or(0);
        let (head, tail) = own.split_at(at);
        head.to_owned() + &tail.replacen("treatAsChar=\"1\"", "treatAsChar=\"0\"", 1)
    };
    Session::from_bytes(&patched(&bytes, float, &[]), fonts()).unwrap()
}

#[test]
fn 글만_보아서는_모르는_것을_말한다() {
    let mut session = mixed();
    let own = lines(&mut session, &View::default());
    let of = |at: &str| {
        own.iter()
            .find(|own| own[1..].starts_with(at))
            .unwrap_or_else(|| panic!("{own:#?}"))
    };
    // 떠 있는 것은 글에 자리가 없다.
    assert!(
        of("s1/p5 ").ends_with("⟦o2⟧=글상자 11×5mm · 떠 있는 그림 11×5mm o1] 그림상자⟦o2⟧"),
        "{}",
        of("s1/p5 ")
    );
    assert_eq!(of("s1/p8 "), "[s1/p8 · 4쪽 · 링크 안의 글 `이음`] 앞이음뒤");
    assert_eq!(of("s1/p9/"), "[s1/p9/x1/p1 · 메모] 숨은말");
    assert_eq!(of("s1/p10/"), "[s1/p10/x1/p1 · 숨은 설명] 숨은말");
    assert_eq!(
        of("s1/p11 "),
        "[s1/p11 · 변경 추적으로 지운 글 @4~6 `백만`] 금액 백만이백만 원"
    );
    // 서명란의 빈칸도 글이다.
    assert_eq!(of("s1/p12"), "[s1/p12] 성명:          ");
}

#[test]
fn 칸에서도_글과_사실이_섞이지_않는다() {
    let mut session = workshop();
    for (at, text) in [
        ("s1/p4/t1/r2c1/p1", "성진 과장"),
        ("s1/p4/t1/r3c2/p1", "가 | c3: 나 ¶ 다"),
    ] {
        session.run("text.rewrite", json!({ "at": at, "text": text })).unwrap();
    }
    session
        .run(
            "char.format",
            json!({ "from": "s1/p4/t1/r2c1/p1@0", "to": "s1/p4/t1/r2c1/p1@2", "set": { "bold": true } }),
        )
        .unwrap();
    session
        .run("list.number", json!({ "paragraphs": ["s1/p4/t1/r2c2/p1"], "level": 1 }))
        .unwrap();
    session
        .run("text.insert", json!({ "at": "s1/p4/t1/r3c1/p1", "text": "하나\n둘" }))
        .unwrap();
    session
        .run(
            "style.apply",
            json!({ "from": "s1/p4/t1/r3c1/p2", "to": "s1/p4/t1/r3c1/p2", "style": "제목" }),
        )
        .unwrap();
    let own = lines(&mut session, &View::default());
    let of = |at: &str| {
        own.iter()
            .find(|own| own[1..].starts_with(at))
            .unwrap_or_else(|| panic!("{own:#?}"))
    };
    // 진한 글자가 둘, 그렇지 않은 글자가 둘이면 먼저 나온 것이 바탕이다.
    let second = of("s1/p4/t1/r2]");
    assert!(
        second.starts_with("[s1/p4/t1/r2] c1[⟦1⟧={\"bold\":false}]: 성진⟦1⟧ 과장⟦/1⟧ | c2[번호 "),
        "{second}"
    );
    assert!(second.ends_with("]: 서울"), "{second}");
    // 칸을 나누는 글자가 글에 있으면 그 칸은 따로 한 줄이다.
    assert!(
        of("s1/p4/t1/r3]").contains("c1: 하나 ¶[스타일 제목] 둘 | c2↓ | c3: 없음"),
        "{}",
        of("s1/p4/t1/r3]")
    );
    assert_eq!(of("s1/p4/t1/r3c2/p1"), "[s1/p4/t1/r3c2/p1] 가 | c3: 나 ¶ 다");
    // 본문 7, 칸의 문단 8, 캡션과 글상자와 각주
    assert_eq!(give_back(&mut session), 18);
}

#[test]
fn 읽은_글을_그대로_돌려주면_아무것도_바뀌지_않는다() {
    assert!(give_back(&mut workshop_with_fields()) > 15);
    assert!(give_back(&mut mixed()) > 20);
    // 실제 문서로도 재려면 폴더를 준다.
    every_given_file(give_back);
}

/// 환경 변수로 준 폴더의 한글 문서마다 한다. 하나가 어긋나도 끝까지 가서 모두 말한다.
fn every_given_file(check: fn(&mut Session) -> usize) {
    let Some(folder) = std::env::var_os("DOOCOM_READ_FILES") else {
        return;
    };
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|own| own.unwrap().path())
        .collect();
    files.sort();
    let (mut count, mut wrong) = (0, 0);
    for own in files {
        let Ok(mut session) = Session::open(&own, None, fonts()) else {
            continue;
        };
        if session.summary().protection.is_some() {
            continue;
        }
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(&mut session))) {
            Ok(own) => count += own,
            Err(_) => {
                println!("어긋남: {}", own.display());
                wrong += 1;
            }
        }
    }
    println!("{count}");
    assert_eq!(wrong, 0);
}

/// 요약한 모양을 첫 모양의 문단에 그대로 넣으면 그 모양이 된다.
fn put_on(session: &mut Session) -> usize {
    let own = read(session, Part::Looks, &everything());
    // 표나 글상자 안에만 있는 모양은 문단의 주소가 적혀 있지 않다.
    let looks: Vec<(Option<String>, Value)> = own["looks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|own| {
            let (places, look) = own.as_str().unwrap().split_once(") {").unwrap();
            let first = places.split_once('(').unwrap().1.split(", ").next().unwrap();
            let first = (!first.contains(' ')).then(|| first.split('~').next().unwrap().to_owned());
            (first, serde_json::from_str(&format!("{{{look}")).unwrap())
        })
        .collect();
    let Some((Some(first), _)) = looks.first() else {
        return 0;
    };
    let mut count = 0;
    for (there, look) in looks[1..].iter().filter_map(|(own, look)| Some((own.as_ref()?, look))) {
        let mut work = session.duplicate();
        let len = work
            .document()
            .paragraph(&address(first).resolve(work.document()).unwrap())
            .unwrap()
            .len();
        for (command, name) in [("para.format", "para"), ("char.format", "char")] {
            if look[name].is_object() {
                let own = json!({ "from": first, "to": format!("{first}@{len}"), "set": look[name] });
                work.run(command, own)
                    .unwrap_or_else(|error| panic!("{error:?} {look}"));
            }
        }
        let [now, own] = [(&mut work, first), (session, there)].map(|(session, at)| {
            let view = View {
                at: Some(at.parse().unwrap()),
                ..View::default()
            };
            read(session, Part::Formats, &view)["paragraphs"][0]["para"].clone()
        });
        assert_eq!(now, own, "{first} {there} {look}");
        count += 1;
    }
    count
}

fn everything() -> View {
    View {
        limit: Some(usize::MAX),
        ..View::default()
    }
}

#[test]
fn 요약한_모양을_그대로_명령에_넣을_수_있다() {
    let mut session = workshop();
    session
        .run(
            "para.format",
            json!({ "from": "s1/p2", "to": "s1/p2", "set": { "line_spacing": { "fixed": "20pt" } } }),
        )
        .unwrap();
    assert_eq!(put_on(&mut session), 3);
    every_given_file(put_on);
}

#[test]
fn 고른_것이_걸친_문단들을_말한다() {
    let mut session = workshop();
    let told = |session: &Session| {
        session
            .chosen_paragraphs()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    };
    assert!(told(&session).is_empty());
    let at = |session: &Session, own: &str| {
        let own = address(own);
        doocom_model::position::Position {
            path: own.resolve(session.document()).unwrap(),
            offset: own.offset.unwrap(),
        }
    };
    let (from, to) = (at(&session, "s1/p2@3"), at(&session, "s1/p3@1"));
    session.select(from, to);
    assert_eq!(told(&session), ["s1/p2", "s1/p3"]);
    session
        .select_cells(
            &"s1/p4/t1".to_owned().try_into().unwrap(),
            Some(serde_json::from_value(json!("r2c1:r3c2")).unwrap()),
        )
        .unwrap();
    assert_eq!(
        told(&session),
        [
            "s1/p4/t1/r2c1/p1",
            "s1/p4/t1/r2c2/p1",
            "s1/p4/t1/r3c1/p1",
            "s1/p4/t1/r3c2/p1"
        ]
    );
    session
        .select_object(&"s1/p5/o1".to_owned().try_into().unwrap())
        .unwrap();
    assert_eq!(told(&session), ["s1/p5"]);
}

/// 이름 칸 옆의 빈칸이 다섯이면 양식이고, 넷이거나 빈칸끼리 이어지면 아니다.
#[test]
fn 채울_칸이_많은_문서를_알아본다() {
    let made = |rows: Value| {
        let mut session = Session::from_bytes(&hwpx(&[("<hp:t>양식</hp:t>", &[])]), fonts()).unwrap();
        let count = rows.as_array().unwrap().len();
        let table = json!({ "at": "s1/p1", "rows": count, "columns": 2, "text": rows });
        session.run("table.create", table).unwrap();
        session.stage()
    };
    let rows = |count: usize| Value::Array(vec![json!(["이름", ""]); count]);
    assert_eq!(made(rows(5)), Stage::Form);
    assert_eq!(made(rows(4)), Stage::Written);
    assert_eq!(made(Value::Array(vec![json!(["", ""]); 8])), Stage::Written);
    // 막 만든 빈 문서와, 용지만 바꾼 것과, 채우는 중인 템플릿
    let mut own = Session::new(FileFormat::Hwpx, fonts());
    assert_eq!(own.stage(), Stage::Blank);
    own.run("page.setup", json!({ "at": "s1/p1", "set": { "landscape": true } }))
        .unwrap();
    assert_eq!(own.stage(), Stage::Blank);
    let own = Session::from_template("minutes", FileFormat::Hwpx, fonts()).unwrap();
    assert_eq!(own.stage(), Stage::Template);
}
