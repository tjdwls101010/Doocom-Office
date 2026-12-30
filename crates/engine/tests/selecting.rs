//! 고르기와 고른 것 바꾸기. 사용자가 고르지 않은 것이 함께 지워지지 않아야 한다. 기대값은 손으로 만든 문서(`workshop`)의 짜임에서 왔다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{Motion, ObjectAddress, Selected, Session};
use doocom_model::position::Position;
use serde_json::{Value, json};
use std::time::Duration;

fn run(session: &mut Session, id: &str, params: Value) {
    session
        .run(id, params.clone())
        .unwrap_or_else(|error| panic!("{id} {params}: {error}"));
}

fn at(session: &Session, own: &str) -> Position {
    let (path, offset) = own.split_once('@').unwrap();
    let path = address(path).resolve(session.document()).unwrap();
    let offset = offset.parse().unwrap();
    Position { path, offset }
}

fn every(session: &Session) -> Vec<String> {
    session
        .document()
        .every_paragraph()
        .map(|(_, own)| own.plain_text())
        .collect()
}

/// `workshop`의 표의 첫 칸에 한 줄 두 칸짜리 안쪽 표 "가"·"나"를 넣은 것
fn nested() -> Session {
    let mut session = workshop();
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p4/t1/r2c1/p1", "rows": 1, "columns": 2, "text": [["가", "나"]] }),
    );
    session
}

const INNER: &str = "s1/p4/t1/r2c1/p1/t1/r1c1/p1";

#[test]
fn 안쪽_표에서_바깥_표의_다른_칸까지_고르면_그_칸들이지_표_전체가_아니다() {
    let table = "s1/p4/t1";
    for (from, to) in [(INNER, "s1/p4/t1/r2c2/p1"), ("s1/p4/t1/r2c2/p1", INNER)] {
        // 끌기와 ⇧화살표가 지나는 길과, 주소 둘로 고르는 길
        let extend: [fn(&mut Session, Position, Position); 2] = [
            |session, from, to| {
                session.move_to(from, false);
                session.move_to(to, true);
            },
            |session, from, to| session.select(from, to),
        ];
        for extend in extend {
            let mut session = nested();
            let (from, to) = (at(&session, &format!("{from}@0")), at(&session, &format!("{to}@1")));
            extend(&mut session, from, to);
            let Selected::Cells { table: own, cells, .. } = session.selected() else {
                panic!("{:?}", session.selected())
            };
            assert_eq!(
                (String::from(own), String::from(cells)),
                (table.into(), "r2c1:r2c2".into())
            );
            session.delete_backward().unwrap();
            assert!(every(&session).contains(&"부산".into()), "다른 칸은 그대로다");
            assert!(session.undo());
        }
    }
}

#[test]
fn 표의_캡션에서_칸까지_고르려_해도_표가_통째로_골라지지_않는다() {
    for (from, to) in [
        ("s1/p4/t1/caption/p1@1", "s1/p4/t1/r1c1/p1@1"),
        ("s1/p4/t1/r1c1/p1@1", "s1/p4/t1/caption/p1@1"),
    ] {
        let mut session = workshop();
        let before = every(&session);
        let (from, to) = (at(&session, from), at(&session, to));
        session.select(from.clone(), to);
        // 고르기 시작한 글 안에서만 늘어난다.
        let range = session.selection().unwrap();
        assert!(
            range.start.path == from.path && range.end.path == from.path,
            "{range:?}"
        );
        session.delete_backward().unwrap();
        assert_eq!(every(&session).len(), before.len(), "표도 칸도 그대로다");
    }
}

#[test]
fn 칸을_넘어_끌었다가_돌아오면_처음의_글이_골라진다() {
    let mut session = workshop();
    let (start, end) = (at(&session, "s1/p4/t1/r2c1/p1@0"), at(&session, "s1/p4/t1/r2c1/p1@1"));
    let other = at(&session, "s1/p4/t1/r2c2/p1@1");
    session.move_to(start.clone(), false);
    session.move_to(other, true);
    assert!(matches!(session.selected(), Selected::Cells { .. }));
    session.move_to(end.clone(), true);
    assert_eq!(session.selection(), Some(start..end));
}

#[test]
fn 머리말에서_본문까지는_고를_수_없다() {
    let mut session = workshop();
    run(&mut session, "page.header", json!({ "at": "s1/p1", "text": "머리" }));
    let header = session.caret().clone();
    let before = every(&session);
    let body = at(&session, "s1/p2@2");
    session.select(header, body);
    session.delete_backward().unwrap();
    assert!(
        every(&session).contains(&"머리".into()),
        "보이지 않는 머리말이 지워지지 않는다"
    );
    assert_eq!(every(&session).len(), before.len());
}

/// 두 낱말을 함께 고를 때 앞뒤는 문서의 차례로 정한다.
#[test]
fn 두_범위를_함께_고르면_앞의_처음부터_뒤의_끝까지다() {
    let mut session = workshop();
    let cell = at(&session, "s1/p4/t1/r1c1/p1@0")..at(&session, "s1/p4/t1/r1c1/p1@2");
    let after = at(&session, "s1/p5@0")..at(&session, "s1/p5@2");
    let before = at(&session, "s1/p2@0")..at(&session, "s1/p2@2");
    for (first, now, start, end) in [
        (&cell, &after, "s1/p4@0", "s1/p5@2"),
        (&after, &cell, "s1/p4@0", "s1/p5@2"),
        (&before, &cell, "s1/p2@0", "s1/p4@1"),
        (&cell, &before, "s1/p2@0", "s1/p4@1"),
        (&before, &after, "s1/p2@0", "s1/p5@2"),
    ] {
        session.select_both(first.clone(), now.clone());
        assert_eq!(session.selection(), Some(at(&session, start)..at(&session, end)));
    }
}

/// 첫 구역이 비어 있고 둘째 구역에 글이 있다.
fn blank_first_section() -> Session {
    let mut session = workshop();
    run(&mut session, "section.split", json!({ "at": "s1/p7@0" }));
    run(
        &mut session,
        "text.delete",
        json!({ "from": "s1/p1@0", "to": "s1/p6", "objects": true }),
    );
    assert_eq!(texts(&session), ["", "끝"]);
    session
}

#[test]
fn 첫_구역이_비어도_모두_고르고_치면_처음에_들어간다() {
    let mut session = blank_first_section();
    session.select_all();
    session.type_text("새", Duration::ZERO).unwrap();
    assert_eq!(texts(&session), ["새", ""]);
    assert!(session.undo());
    assert_eq!(texts(&session), ["", "끝"], "되돌리기 한 번이다");
}

#[test]
fn 구역이_여럿이어도_모두_고르고_붙인다() {
    for make in [blank_first_section as fn() -> Session, || {
        let mut session = workshop();
        run(&mut session, "section.split", json!({ "at": "s1/p6@0" }));
        session
    }] {
        let mut session = make();
        session.select_all();
        let Selected::Text { from, to } = session.selected() else {
            panic!()
        };
        run(
            &mut session,
            "text.paste",
            json!({ "from": from, "to": to, "text": "새 글" }),
        );
        assert_eq!(texts(&session), ["새 글", ""]);
    }
}

#[test]
fn 여러_구역을_개요로_만들면_구역마다_번호가_있다() {
    let mut session = workshop();
    run(&mut session, "section.split", json!({ "at": "s1/p6@0" }));
    run(&mut session, "list.outline", json!({ "from": "s1/p2", "to": "s2/p2" }));
    let sections = &session.document().sections;
    assert!(sections.iter().all(|own| own.outline.is_some()));
}

/// 왼쪽 칸은 한 줄이고 오른쪽 칸은 두 쪽을 넘게 길어, 표의 둘째 줄이 셋째 쪽에 있다.
#[test]
fn 표의_줄이_여러_쪽에_걸쳐도_다음_줄을_찾아간다() {
    let mut session = workshop();
    let long = vec!["긴 글"; 14].join("\n");
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p7@0", "rows": 2, "columns": 2, "text": [["짧다", ""], ["아래", "끝"]] }),
    );
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p7/t1/r1c2/p1@0", "text": long }),
    );
    run(
        &mut session,
        "object.format",
        json!({ "object": "s1/p7/t1", "set": { "as_character": false } }),
    );
    let page = |session: &mut Session, own: &str| {
        let own = at(session, own);
        session.move_to(own, false);
        session.caret_place().unwrap().page
    };
    let (first, last) = (
        page(&mut session, "s1/p7/t1/r1c1/p1@0"),
        page(&mut session, "s1/p7/t1/r2c1/p1@0"),
    );
    assert!(last >= first + 2, "{first} {last}");
    session.move_caret(Motion::Up, false);
    assert_eq!(session.caret().clone(), at(&session, "s1/p7/t1/r1c1/p1@0"));
    session.move_caret(Motion::Down, false);
    assert_eq!(session.caret().clone(), at(&session, "s1/p7/t1/r2c1/p1@0"));
}

#[test]
fn 고른_글과_같은_글을_붙여도_이어_친_글이_그것을_지우지_않는다() {
    let mut session = workshop();
    let (from, to) = (at(&session, "s1/p2@0"), at(&session, "s1/p2@2"));
    session.select(from, to);
    let text = texts(&session)[1].clone();
    run(
        &mut session,
        "text.paste",
        json!({ "from": "s1/p2@0", "to": "s1/p2@2", "text": "바사" }),
    );
    session.type_text("!", Duration::ZERO).unwrap();
    assert_eq!(texts(&session)[1], text.replacen("바사", "바사!", 1));
}

#[test]
fn 셀_블록에서_이어_고르면_처음_고른_칸부터다() {
    let mut session = workshop();
    let table = || "s1/p4/t1".to_owned().try_into().unwrap();
    session
        .select_cells(&table(), Some("r2c1:r2c2".to_owned().try_into().unwrap()))
        .unwrap();
    let last = address("s1/p4/t1/r3c2/p1").resolve(session.document()).unwrap();
    session.move_to(Position { path: last, offset: 0 }, true);
    let doocom_engine::Selected::Cells { cells, .. } = session.selected() else {
        panic!("{:?}", session.selected())
    };
    assert_eq!(String::from(cells), "r2c1:r3c2");
}

// ---- 고른 개체와 칸에 글을 칠 때 ----

const NOW: Duration = Duration::from_secs(10);

/// 글을 넣는 세 길. macOS의 두벌식은 첫째와 둘째로, 표시로 조합하는 입력기는 셋째로 온다.
type Typing = fn(&mut Session, &str) -> Result<(), doocom_engine::CommandError>;
const TYPING: [Typing; 3] = [
    |session, text| session.type_text(text, NOW),
    |session, text| session.type_over(0..0, text, NOW),
    |session, text| session.set_composing(text, NOW),
];

fn pick_cells(session: &mut Session, cells: &str) {
    let table = "s1/p4/t1".to_owned().try_into().unwrap();
    session
        .select_cells(&table, Some(cells.to_owned().try_into().unwrap()))
        .unwrap();
}

#[test]
fn 고른_개체에_글을_쳐도_개체는_남고_까닭을_말한다() {
    for typing in TYPING {
        for text in ["가", " ", "\n"] {
            let mut session = workshop();
            let before = session.document().clone();
            let picture: doocom_engine::ObjectAddress = "s1/p5/o1".to_owned().try_into().unwrap();
            session.select_object(&picture).unwrap();
            let told = typing(&mut session, text).unwrap_err().to_string();
            assert!(told.contains("개체를 선택한"), "{told}");
            session.commit_composing();
            assert!(*session.document() == before && !session.can_undo(), "{text:?}");
            assert_eq!(session.selected(), Selected::Object { object: picture });
        }
    }
}

#[test]
fn 한_칸을_고르고_치면_그_내용을_바꾼다() {
    let cell = "s1/p4/t1/r2c2/p1";
    for typing in TYPING {
        let mut session = workshop();
        pick_cells(&mut session, "r2c2");
        typing(&mut session, "1").unwrap();
        session.commit_composing();
        // 이어 친 글은 그 뒤에 붙는다.
        session.type_text("20", NOW).unwrap();
        let path = address(cell).resolve(session.document()).unwrap();
        assert_eq!(session.document().paragraph(&path).unwrap().plain_text(), "120");
        assert_eq!(
            session.selected(),
            Selected::Caret {
                at: address(&format!("{cell}@3"))
            }
        );
        session.undo();
        while session.can_undo() {
            session.undo();
        }
        assert!(every(&session).contains(&"서울".into()));
    }
    // 합친 칸은 두 칸에 걸쳐 있어도 하나다.
    let mut session = workshop();
    pick_cells(&mut session, "r1c1");
    let Selected::Cells { cells, .. } = session.selected() else {
        panic!()
    };
    assert_eq!(String::from(cells), "r1c1:r1c2");
    session.type_text("7", NOW).unwrap();
    assert!(every(&session).contains(&"7".into()) && !every(&session).contains(&"이름".into()));
}

#[test]
fn 칸의_내용과_같은_글자로_치기_시작해도_잃지_않는다() {
    for typing in TYPING {
        let mut session = workshop();
        pick_cells(&mut session, "r2c2");
        session.type_text("1", NOW).unwrap();
        // 내용이 "1"인 칸을 다시 고르고 "120"을 친다. 첫 글자로는 문서가 달라지지 않는다.
        pick_cells(&mut session, "r2c2");
        typing(&mut session, "1").unwrap();
        session.commit_composing();
        for digit in ["2", "0"] {
            session.type_text(digit, NOW).unwrap();
        }
        assert!(every(&session).contains(&"120".into()), "{:?}", every(&session));
    }
}

#[test]
fn 그림이나_누름틀이_든_칸은_글로_갈아_치우지_않는다() {
    let table = json!({ "at": "s1/p4/t1/r2c2/p1", "rows": 1, "columns": 1 });
    let guide = json!({ "at": "s1/p4/t1/r2c2/p1", "guide": "이름", "name": "이름" });
    for (command, params) in [("table.create", table), ("field.click_here", guide)] {
        let mut session = workshop();
        run(&mut session, command, params);
        let before = session.document().clone();
        pick_cells(&mut session, "r2c2");
        let told = session.type_text("홍", NOW).unwrap_err().to_string();
        assert!(told.contains("글 말고도"), "{command}: {told}");
        assert!(*session.document() == before);
    }
}

#[test]
fn 문서에_넣을_수_없는_글자만_오면_고른_칸도_그대로다() {
    let mut session = workshop();
    pick_cells(&mut session, "r2c2");
    session.type_text("\u{7}", NOW).unwrap();
    assert!(every(&session).contains(&"서울".into()) && !session.can_undo());
    assert!(matches!(session.selected(), Selected::Cells { .. }));
}

#[test]
fn 고른_칸에서_줄바꿈과_탭은_내용을_지우지_않고_여러_칸이면_글도_받지_않는다() {
    for typing in TYPING {
        for (cells, text) in [
            ("r2c2", "\n"),
            ("r2c2", "\t"),
            ("r2c2", "\u{2028}"),
            ("r2c1:r2c2", "1"),
            ("r2c1:r2c2", "\n"),
        ] {
            let mut session = workshop();
            let before = session.document().clone();
            pick_cells(&mut session, cells);
            let picked = session.selected();
            let told = typing(&mut session, text).unwrap_err().to_string();
            assert!(told.contains("칸을"), "{told}");
            session.commit_composing();
            assert!(*session.document() == before && !session.can_undo(), "{cells} {text:?}");
            assert_eq!(session.selected(), picked);
        }
    }
}

/// 고른 글의 (글자, 빈칸을 뺀 글자)
fn counted(session: &Session) -> Option<(usize, usize)> {
    let own = session.selection_count()?;
    Some((own.characters, own.characters_without_spaces))
}

fn pick(session: &mut Session, from: &str, to: &str) {
    let (from, to) = (at(session, from), at(session, to));
    session.move_to(from, false);
    session.move_to(to, true);
}

#[test]
fn 고른_글자의_수는_손으로_센_것과_같다() {
    let mut session = workshop();
    // "바사 아자차"의 앞 네 자, 거꾸로 골라도 같다.
    for (from, to) in [("s1/p2@0", "s1/p2@4"), ("s1/p2@4", "s1/p2@0")] {
        pick(&mut session, from, to);
        assert_eq!(counted(&session), Some((4, 3)), "{from} {to}");
    }
    // "다라마" + "바사 아자차" + "카타". 문단을 나누는 것은 글자가 아니다. 첫 문단의 앞에는 구역 설정이 한 자리 있다.
    pick(&mut session, "s1/p1@3", "s1/p3@2");
    assert_eq!(counted(&session), Some((3 + 6 + 2, 3 + 5 + 2)));
    // 표를 끼면 칸 일곱의 글 이름·비고·성진·서울·부산·없음과 캡션 "표 이름"까지다.
    pick(&mut session, "s1/p3@3", "s1/p5@0");
    assert_eq!(counted(&session), Some((2 + 12 + 4, 2 + 12 + 3)));
    // "그림상자"의 뒤 두 자와 그림과 글상자 "상자"
    pick(&mut session, "s1/p5@2", "s1/p5@6");
    assert_eq!(counted(&session), Some((4, 4)));
    // 각주가 달린 글은 각주의 글까지. "주석" 뒤에 각주 "각주"가 있다.
    pick(&mut session, "s1/p6@0", "s1/p6@2");
    assert_eq!(counted(&session), Some((2, 2)));
    pick(&mut session, "s1/p6@0", "s1/p6@4");
    assert_eq!(counted(&session), Some((5, 5)));
}

#[test]
fn 이모지는_한_글자다() {
    let mut session = workshop();
    // 앞의 것은 UTF-16으로 두 단위다. 글자 수는 문서 정보와 같이 유니코드 글자로 센다.
    run(&mut session, "text.insert", json!({ "at": "s1/p7@1", "text": "😀 가" }));
    pick(&mut session, "s1/p7@1", "s1/p7@5");
    assert_eq!(counted(&session), Some((3, 2)));
}

#[test]
fn 고른_것이_글이_아니면_세지_않는다() {
    let mut session = workshop();
    let caret = at(&session, "s1/p2@3");
    session.move_to(caret, false);
    assert_eq!(counted(&session), None);
    let picture: ObjectAddress = serde_json::from_value(json!("s1/p5/o1")).unwrap();
    session.select_object(&picture).unwrap();
    assert_eq!(counted(&session), None);
}

#[test]
fn 셀_블록은_고른_칸의_글만_세고_합친_칸은_한_번_센다() {
    let mut session = workshop();
    let table: ObjectAddress = serde_json::from_value(json!("s1/p4/t1")).unwrap();
    let mut cells = |own: &str| {
        let cells = serde_json::from_value(json!(own)).unwrap();
        session.select_cells(&table, Some(cells)).unwrap();
        counted(&session)
    };
    assert_eq!(cells("r2c1:r2c1"), Some((2, 2)), "성진");
    assert_eq!(cells("r2c1:r2c2"), Some((4, 4)), "성진, 서울");
    // 합친 칸 "비고"가 걸쳐 첫 줄까지 넓어진다: 이름, 비고, 성진, 서울
    assert_eq!(cells("r2c2:r2c3"), Some((8, 8)));
    assert_eq!(cells("r3c1:r3c1"), Some((0, 0)), "빈칸");
    assert_eq!(cells("r1c1:r3c3"), Some((12, 12)), "캡션은 칸이 아니다");
}

#[test]
fn 머리말은_본문을_골라도_세지_않고_머리말을_고치는_중이면_그_글만_센다() {
    let mut session = workshop();
    run(
        &mut session,
        "page.header",
        json!({ "at": "s1/p1", "text": "머리말 글" }),
    );
    // 명령이 커서를 머리말 안에 둔다.
    session.select_all();
    assert_eq!(counted(&session), Some((5, 4)));
    // 머리말은 첫 문단의 글 앞에 달려 있다. 제목 한 줄을 골랐는데 보이지 않는 글까지 세면 수가 틀려 보인다.
    let body = session.document().sections[0].paragraphs[0].clone();
    assert_eq!(body.plain_text(), "가나다라마");
    pick(&mut session, "s1/p1@0", &format!("s1/p1@{}", body.len()));
    assert_eq!(counted(&session), Some((5, 5)));
}

#[test]
fn 고른_자리에_보이지_않는_메모와_숨은_설명은_세지_않는다() {
    let hidden = r#"<hp:t>숨은</hp:t><hp:ctrl><hp:hiddenComment><hp:subList id="" textDirection="HORIZONTAL" lineWrap="BREAK" vertAlign="TOP" linkListIDRef="0" linkListNextIDRef="0" textWidth="0" textHeight="0" hasTextRef="0" hasNumRef="0"><hp:p id="0" paraPrIDRef="0" styleIDRef="0" pageBreak="0" columnBreak="0" merged="0"><hp:run charPrIDRef="0"><hp:t>설명</hp:t></hp:run></hp:p></hp:subList></hp:hiddenComment></hp:ctrl>"#;
    let mut session = Session::from_bytes(&workshop_bytes(&[hidden]), fonts()).unwrap();
    assert!(every(&session).contains(&"설명".to_owned()), "숨은 설명을 읽었다");
    let end = session.document().sections[0].paragraphs[7].len();
    pick(&mut session, "s1/p8@0", &format!("s1/p8@{end}"));
    assert_eq!(counted(&session), Some((2, 2)));
}

#[test]
fn 전체_선택은_문서의_글에서_머리말과_바탕쪽을_뺀_것이다() {
    let mut session = workshop();
    session.select_all();
    let all = session.statistics();
    assert_eq!(counted(&session), Some((all.characters, all.characters_without_spaces)));
    run(&mut session, "page.header", json!({ "at": "s1/p1", "text": "머리말" }));
    let body = at(&session, "s1/p2@0");
    session.move_to(body, false);
    session.select_all();
    assert_eq!(counted(&session).unwrap().0, session.statistics().characters - 3);
}
