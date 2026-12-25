//! 문단을 통째로 지우고 옮겨도 나머지 문단의 글과 모양, 구역과 단의 설정이 그대로인가.

#![allow(clippy::unwrap_used)]

mod common;

use common::{rules::broken, *};
use doocom_engine::{Operation, Session};
use doocom_model::paragraph::{ControlKind, Paragraph};
use serde_json::{Value, json};
use std::sync::Arc;

fn body(session: &Session) -> Vec<Arc<Paragraph>> {
    session.document().paragraphs().map(|(_, own)| own.clone()).collect()
}

/// 문단마다 (글, 진한가, 정렬이 가운데인가)
fn looks(session: &Session) -> Vec<(String, bool, bool)> {
    let styles = &session.document().styles;
    let own = body(session).into_iter().map(|own| {
        let bold = styles.char_shape(own.shape_at(own.text_start())).unwrap().bold;
        let align = json!(format!("{:?}", styles.para_shape(own.para_shape).unwrap().alignment));
        (own.plain_text(), bold, align == "Center")
    });
    own.collect()
}

/// 글 다섯 줄. 둘째는 진하고, 셋째는 비었고, 넷째는 가운데다.
fn five() -> Session {
    let own = ["하나", "둘", "", "넷", "다섯"].map(|own| format!("<hp:t>{own}</hp:t>"));
    let own: Vec<(&str, &[(usize, i32)])> = own.iter().map(|own| (&own[..], &[][..])).collect();
    let mut session = Session::from_bytes(&hwpx(&own), fonts()).unwrap();
    for (id, own) in [
        (
            "char.format",
            json!({ "from": "s1/p2", "to": "s1/p2", "set": { "bold": true } }),
        ),
        (
            "para.format",
            json!({ "from": "s1/p4", "to": "s1/p4", "set": { "alignment": "center" } }),
        ),
    ] {
        session.run(id, own).unwrap();
    }
    session
}

fn row(text: &str, bold: bool, center: bool) -> (String, bool, bool) {
    (text.into(), bold, center)
}

#[test]
fn 지우면_앞뒤_문단의_글과_모양은_그대로다() {
    let every = [
        row("하나", false, false),
        row("둘", true, false),
        row("", false, false),
        row("넷", false, true),
        row("다섯", false, false),
    ];
    for (from, to) in [(1, 1), (2, 2), (3, 3), (2, 4), (5, 5), (1, 3), (4, 5)] {
        let mut session = five();
        assert_eq!(looks(&session), every);
        let before = session.document().clone();
        let own = json!({ "from": format!("s1/p{from}"), "to": format!("s1/p{to}") });
        session.run("para.delete", own).unwrap();
        let left = every
            .iter()
            .enumerate()
            .filter(|(at, _)| !(from..=to).contains(&(at + 1)));
        let left: Vec<_> = left.map(|(_, own)| own.clone()).collect();
        assert_eq!(looks(&session), left, "{from}~{to}");
        // 구역의 설정은 새 첫 문단에 있다.
        let first = &body(&session)[0];
        assert!(
            first.controls().any(|(_, own)| own.kind == ControlKind::SectionStart),
            "{from}~{to}"
        );
        assert!(broken(session.document()).is_empty());
        assert!(session.undo());
        assert_eq!(*session.document(), before);
    }
}

#[test]
fn 모두_지우면_빈_문단_하나가_남는다() {
    let mut session = five();
    session
        .run("para.delete", json!({ "from": "s1/p1", "to": "s1/p5" }))
        .unwrap();
    assert_eq!(texts(&session), [""]);
    assert!(broken(session.document()).is_empty());
    let mut session = workshop();
    session
        .run(
            "para.delete",
            json!({ "from": "s1/p4/t1/r2c1/p1", "to": "s1/p4/t1/r2c1/p1" }),
        )
        .unwrap();
    let own = address("s1/p4/t1/r2c1/p1").resolve(session.document()).unwrap();
    assert_eq!(session.document().paragraph(&own).unwrap().plain_text(), "");
}

#[test]
fn 표가_있는_문단은_그러라고_해야_지운다() {
    let mut session = workshop();
    let error = session
        .run("para.delete", json!({ "from": "s1/p3", "to": "s1/p4" }))
        .unwrap_err();
    assert!(error.to_string().starts_with("s1/p4: "), "{error}");
    session
        .run(
            "para.delete",
            json!({ "from": "s1/p3", "to": "s1/p4", "objects": true }),
        )
        .unwrap();
    assert_eq!(
        texts(&session),
        ["가나다라마", "바사 아자차", "그림상자", "주석뒤", "끝"]
    );
    let outcome = session
        .run("para.delete", json!({ "from": "s1/p4", "to": "s1/p4" }))
        .unwrap();
    assert_eq!(outcome.said, ["각주와 미주 1개를 문단과 함께 지웠다"]);
}

/// 앞 명령이 문단을 끼웠어도, 거절하는 말의 주소는 부른 쪽이 준 것이다.
#[test]
fn 거절하는_말은_부른_쪽이_아는_주소로_말한다() {
    let run = |id: &str, with: Value| -> String {
        let mut session = workshop();
        let ops = json!([
            { "do": "text.insert", "with": { "at": "s1/p1", "text": "\n끼움\n끼움" } },
            { "do": id, "with": with },
        ]);
        let ops: Vec<Operation> = serde_json::from_value(ops).unwrap();
        session.run_all(ops, None).unwrap_err().to_string()
    };
    for (id, with) in [
        ("para.delete", json!({ "from": "s1/p4", "to": "s1/p4" })),
        ("text.delete", json!({ "from": "s1/p3", "to": "s1/p5" })),
    ] {
        let error = run(id, with);
        assert!(error.contains("s1/p4: ") && !error.contains("s1/p6"), "{error}");
    }
}

#[test]
fn 옮긴_문단은_모양을_지니고_설정은_자리에_남는다() {
    for (from, to, side, near, after) in [
        (4, 4, "before", 1, "넷 하나 둘 _ 다섯"),
        (1, 1, "after", 2, "둘 하나 _ 넷 다섯"),
        (1, 2, "after", 5, "_ 넷 다섯 하나 둘"),
        (5, 5, "after", 1, "하나 다섯 둘 _ 넷"),
        (2, 4, "before", 1, "둘 _ 넷 하나 다섯"),
        (2, 3, "before", 4, "하나 둘 _ 넷 다섯"),
        (2, 3, "after", 1, "하나 둘 _ 넷 다섯"),
    ] {
        let mut session = five();
        let before = session.document().clone();
        let mut own = json!({ "from": format!("s1/p{from}"), "to": format!("s1/p{to}") });
        own[side] = json!(format!("s1/p{near}"));
        session.run("para.move", own.clone()).unwrap();
        let expected = after.split(' ').map(|own| match own {
            "둘" => row("둘", true, false),
            "넷" => row("넷", false, true),
            "_" => row("", false, false),
            own => row(own, false, false),
        });
        assert_eq!(looks(&session), expected.collect::<Vec<_>>(), "{own}");
        assert!(
            body(&session)[0]
                .controls()
                .any(|(_, own)| own.kind == ControlKind::SectionStart),
            "{own}"
        );
        assert!(broken(session.document()).is_empty(), "{own}");
        if *session.document() != before {
            assert!(session.undo());
            assert_eq!(*session.document(), before);
        }
    }
}

#[test]
fn 표도_통째로_옮기고_칸_안으로도_옮긴다() {
    let mut session = workshop();
    session
        .run(
            "para.move",
            json!({ "from": "s1/p4", "to": "s1/p4", "before": "s1/p1" }),
        )
        .unwrap();
    assert!(
        session
            .document()
            .paragraph(&address("s1/p1/t1/r1c1/p1").resolve(session.document()).unwrap())
            .is_some()
    );
    assert!(broken(session.document()).is_empty());
    let mut session = workshop();
    session
        .run(
            "para.move",
            json!({ "from": "s1/p2", "to": "s1/p3", "after": "s1/p4/t1/r2c1/p1" }),
        )
        .unwrap();
    // 앞에서 둘을 들어냈으니 표는 둘째 문단에 있다.
    let inside = |at: &str| {
        let own = address(at).resolve(session.document()).unwrap();
        session.document().paragraph(&own).unwrap().plain_text()
    };
    assert_eq!(
        ["p1", "p2", "p3"].map(|own| inside(&format!("s1/p2/t1/r2c1/{own}"))),
        ["성진", "바사 아자차", "카타 파하"]
    );
    let mut session = workshop();
    let error = session
        .run(
            "para.move",
            json!({ "from": "s1/p4", "to": "s1/p4", "after": "s1/p4/t1/r2c1/p1" }),
        )
        .unwrap_err();
    assert!(error.to_string().contains("옮길 문단의 안으로는"), "{error}");
    let error = session
        .run("para.move", json!({ "from": "s1/p1", "to": "s1/p3", "after": "s1/p2" }))
        .unwrap_err();
    assert!(error.to_string().contains("사이로는"), "{error}");
}

/// 옮긴 뒤에도 같은 스크립트의 다음 명령은 처음 주소로 그 문단과 그 안의 칸을 부른다.
#[test]
fn 옮긴_문단을_뒤_명령이_처음_주소로_부른다() {
    let mut session = workshop();
    let ops = json!([
        { "do": "para.move", "with": { "from": "s1/p3", "to": "s1/p4", "before": "s1/p1" } },
        { "do": "text.insert", "with": { "at": "s1/p3", "text": "!" } },
        { "do": "text.insert", "with": { "at": "s1/p4/t1/r2c1/p1", "text": "?" } },
        { "do": "text.insert", "with": { "at": "s1/p1", "text": "." } },
        { "do": "text.insert", "with": { "at": "s1/p5@0", "text": "새 " } },
    ]);
    let ops: Vec<Operation> = serde_json::from_value(ops).unwrap();
    let outcome = session.run_all(ops, None).unwrap();
    assert_eq!(
        texts(&session),
        [
            "카타 파하!",
            "",
            "가나다라마.",
            "바사 아자차",
            "새 그림상자",
            "주석뒤",
            "끝"
        ]
    );
    let own = address("s1/p2/t1/r2c1/p1").resolve(session.document()).unwrap();
    assert_eq!(session.document().paragraph(&own).unwrap().plain_text(), "성진?");
    let changed: Vec<String> = outcome.changed.iter().map(ToString::to_string).collect();
    for own in ["s1/p1", "s1/p2/t1/r2c1/p1", "s1/p3", "s1/p5"] {
        assert!(changed.contains(&own.to_owned()), "{own}: {changed:?}");
    }
}

#[test]
fn 떨어진_문단들에_한_번호를_매긴다() {
    let mut session = five();
    let own = json!({ "paragraphs": ["s1/p2", "s1/p4", "s1/p5"], "levels": [{ "format": "제^1조" }] });
    session.run("list.number", own).unwrap();
    let list = |session: &mut Session| -> Vec<String> {
        let own = session.document().clone();
        let styles = &own.styles;
        let own = own
            .paragraphs()
            .map(|(_, own)| format!("{:?}", styles.para_shape(own.para_shape).unwrap().heading));
        own.collect()
    };
    let own = list(&mut session);
    assert_eq!((&own[0], &own[2]), (&"None".to_owned(), &"None".to_owned()));
    assert!(own[1] != "None" && own[1] == own[3] && own[3] == own[4], "{own:?}");
    // 이미 번호가 있는 첫 문단에 잇는다.
    let mut session = five();
    session
        .run("list.number", json!({ "from": "s1/p2", "to": "s1/p2" }))
        .unwrap();
    session
        .run("list.number", json!({ "paragraphs": ["s1/p2", "s1/p4"] }))
        .unwrap();
    let own = list(&mut session);
    assert!(own[1] != "None" && own[1] == own[3] && own[2] == "None", "{own:?}");
    let error = session
        .run("list.number", json!({ "from": "s1/p2", "paragraphs": ["s1/p2"] }))
        .unwrap_err();
    assert!(error.to_string().contains("`paragraphs`만"), "{error}");
}

fn many(session: &mut Session, own: Value) -> Result<(), String> {
    let ops: Vec<Operation> = serde_json::from_value(own).unwrap();
    session
        .run_all(ops, None)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// 앞에서 옮긴 문단이 끼거나 빠진 범위로는 지우지 않는다. 두 끝만 따라가면 부른 적 없는 문단까지 지운다.
#[test]
fn 옮긴_뒤의_범위가_이어지지_않으면_거절한다() {
    let own: Vec<String> = (1..=8).map(|own| format!("<hp:t>글{own}</hp:t>")).collect();
    let own: Vec<(&str, &[(usize, i32)])> = own.iter().map(|own| (&own[..], &[][..])).collect();
    let bytes = hwpx(&own);
    for (moved, from, to, id) in [
        (
            json!({ "from": "s1/p3", "to": "s1/p3", "after": "s1/p7" }),
            2,
            3,
            "para.delete",
        ),
        (
            json!({ "from": "s1/p7", "to": "s1/p7", "before": "s1/p3" }),
            2,
            4,
            "para.delete",
        ),
        (
            json!({ "from": "s1/p2", "to": "s1/p2", "after": "s1/p7" }),
            2,
            3,
            "para.delete",
        ),
        (
            json!({ "from": "s1/p3", "to": "s1/p3", "after": "s1/p7" }),
            2,
            3,
            "text.delete",
        ),
    ] {
        let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
        let range = json!({ "from": format!("s1/p{from}"), "to": format!("s1/p{to}") });
        let error = many(
            &mut session,
            json!([{ "do": "para.move", "with": moved }, { "do": id, "with": range }]),
        )
        .unwrap_err();
        assert!(error.contains("이어져 있지 않다"), "{error}");
        assert_eq!(texts(&session).len(), 8);
    }
    // 옮긴 것이 범위 밖이면 그대로 한다.
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    many(
        &mut session,
        json!([
            { "do": "para.move", "with": { "from": "s1/p6", "to": "s1/p7", "before": "s1/p1" } },
            { "do": "para.delete", "with": { "from": "s1/p2", "to": "s1/p4" } },
            { "do": "para.delete", "with": { "from": "s1/p6", "to": "s1/p7" } },
        ]),
    )
    .unwrap();
    assert_eq!(texts(&session), ["글1", "글5", "글8"]);
}

/// 문단마다 거기 놓인, 보이지 않는 것의 이름
fn unseen(session: &Session) -> Vec<Vec<&'static str>> {
    let name = |own: &doocom_model::paragraph::Control| match own.kind {
        ControlKind::SectionStart => Some("구역"),
        ControlKind::Columns => Some("단"),
        ControlKind::HeaderFooter => Some("머리말"),
        ControlKind::PageNumber => Some("쪽 번호"),
        ControlKind::Bookmark => Some("책갈피"),
        _ => None,
    };
    body(session)
        .iter()
        .map(|own| own.controls().filter_map(|(_, own)| name(own)).collect())
        .collect()
}

#[test]
fn 첫_문단을_옮겨도_머리말과_쪽_번호는_그_쪽에_남는다() {
    let mut session = five();
    for (id, own) in [
        ("page.header", json!({ "at": "s1/p1", "text": "머리말" })),
        (
            "page.number",
            json!({ "at": "s1/p1", "place": { "edge": "bottom", "align": "center" } }),
        ),
        ("field.bookmark", json!({ "at": "s1/p1", "name": "표시" })),
    ] {
        session.run(id, own).unwrap();
    }
    let before = unseen(&session);
    let mut place: Vec<_> = before[0].iter().filter(|own| **own != "책갈피").copied().collect();
    place.sort_unstable();
    session
        .run("para.move", json!({ "from": "s1/p1", "to": "s1/p1", "after": "s1/p5" }))
        .unwrap();
    let mut now = unseen(&session);
    now[0].sort_unstable();
    assert_eq!(now[0], place);
    assert_eq!(now[4], ["책갈피"]);
    assert_eq!(looks(&session)[4], row("하나", false, false));
    assert!(broken(session.document()).is_empty());
}

#[test]
fn 단_설정은_글을_따라가지_않고_앞_문단에_붙지도_않는다() {
    let mut session = five();
    session
        .run("column.format", json!({ "at": "s1/p4", "set": { "count": 2 } }))
        .unwrap();
    let columns = |session: &Session| -> Vec<usize> {
        let own = unseen(session)
            .into_iter()
            .enumerate()
            .filter(|(_, own)| own.contains(&"단"));
        own.map(|(at, _)| at + 1).collect()
    };
    let set = columns(&session);
    assert!(set.contains(&4), "{set:?}");
    let without: Vec<usize> = set.iter().copied().filter(|own| *own != 4).collect();
    for (id, own, expected) in [
        (
            "para.move",
            json!({ "from": "s1/p4", "to": "s1/p4", "before": "s1/p1" }),
            [without.clone(), vec![5]].concat(),
        ),
        (
            "para.move",
            json!({ "from": "s1/p3", "to": "s1/p4", "after": "s1/p5" }),
            [without.clone(), vec![3]].concat(),
        ),
        (
            "para.move",
            json!({ "from": "s1/p4", "to": "s1/p5", "before": "s1/p1" }),
            without.clone(),
        ),
        (
            "para.delete",
            json!({ "from": "s1/p4", "to": "s1/p5" }),
            without.clone(),
        ),
        (
            "para.delete",
            json!({ "from": "s1/p3", "to": "s1/p4" }),
            [without.clone(), vec![3]].concat(),
        ),
    ] {
        session.run(id, own.clone()).unwrap();
        assert_eq!(columns(&session), expected, "{id} {own}");
        assert!(broken(session.document()).is_empty(), "{id} {own}");
        session.undo();
    }
}

#[test]
fn 각주의_첫_문단을_지우거나_옮겨도_번호가_남는다() {
    let fresh = || {
        let mut session = workshop();
        session
            .run(
                "note.insert",
                json!({ "at": "s1/p1", "kind": "footnote", "text": "새 각주" }),
            )
            .unwrap();
        session
    };
    let inside = "s1/p1/n1/p1";
    let first = |session: &Session| {
        let own = address(inside).resolve(session.document()).unwrap();
        let own = session.document().paragraph(&own).unwrap();
        (
            own.controls()
                .filter(|(_, own)| matches!(own.setting, Some(doocom_model::paragraph::Setting::AutoNumber(_))))
                .count(),
            own.plain_text().trim().to_owned(),
        )
    };
    let mut session = fresh();
    assert_eq!(first(&session), (1, "새 각주".into()));
    session
        .run("para.delete", json!({ "from": inside, "to": inside }))
        .unwrap();
    assert_eq!(first(&session), (1, String::new()));
    let mut session = fresh();
    session
        .run("text.insert", json!({ "at": inside, "text": "\n둘째 줄" }))
        .unwrap();
    session
        .run("para.delete", json!({ "from": inside, "to": inside }))
        .unwrap();
    assert_eq!(first(&session), (1, "둘째 줄".into()));
    let mut session = fresh();
    session
        .run("para.move", json!({ "from": inside, "to": inside, "after": "s1/p2" }))
        .unwrap();
    assert_eq!(first(&session).0, 1);
    let error = session
        .run(
            "para.move",
            json!({ "from": "s1/p1", "to": "s1/p1", "after": "s1/p7/n1/p1" }),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("각주나 미주가 달린 문단"), "{error}");
}

#[test]
fn 떨어진_문단들을_이름으로도_부른다() {
    let mut session = five();
    many(
        &mut session,
        json!([
            { "do": "text.insert", "as": "a", "with": { "at": "s1/p5", "text": "\n첫째\n\n둘째" } },
            { "do": "list.number", "with": { "paragraphs": ["$a/p2", "$a/p4"] } },
        ]),
    )
    .unwrap();
    let styles = &session.document().styles;
    let own = body(&session)
        .iter()
        .map(|own| {
            (
                own.plain_text(),
                format!("{:?}", styles.para_shape(own.para_shape).unwrap().heading) != "None",
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        own[5..],
        [("첫째".into(), true), (String::new(), false), ("둘째".into(), true)]
    );
}
