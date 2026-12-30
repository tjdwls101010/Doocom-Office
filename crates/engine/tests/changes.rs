//! 고친 곳마다 무엇이 무엇으로 바뀌었는지(`Spot::changes`)와, 종이에서 그 글이 놓인 줄(`ReviewMark::rows`, `gone`). 기대값은 모두 손으로 적었다.
//!
//! 두컴 AI의 고침과 지난 때와의 비교는 짝을 찾는 길이 다르지만 같은 말을 해야 한다. 그래서 같은 고침을 두 길로 본다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{Operation, Past, ReviewMark, Session, Spot, SpotKind};
use serde_json::{Value, json};

fn with(own: &[&str]) -> Session {
    let own: Vec<String> = own.iter().map(|own| format!("<hp:t>{own}</hp:t>")).collect();
    let own: Vec<(&str, &[(usize, i32)])> = own.iter().map(|own| (&own[..], &[][..])).collect();
    Session::from_bytes(&hwpx(&own), fonts()).unwrap()
}

/// 지금 글을 처음의 문서로 삼는다.
fn again(mut session: Session) -> Session {
    Session::from_bytes(&session.to_bytes().unwrap().0, fonts()).unwrap()
}

fn ops(own: &Value) -> Vec<Operation> {
    serde_json::from_value(own.clone()).unwrap()
}

/// 견주는 두 길
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// 두컴 AI가 한 묶음으로 한다.
    Asked,
    /// 사람이 하고, 하기 전과 견준다.
    Compared,
}
const WAYS: [Way; 2] = [Way::Asked, Way::Compared];

fn changed(mut session: Session, own: &Value, way: Way) -> Session {
    match way {
        Way::Asked => {
            let mut errand = session.errand(None).unwrap();
            errand.run(ops(own)).unwrap();
            let fitted = errand.fit(session.twin()).unwrap();
            session.take(fitted, "두컴 AI의 편집").unwrap();
        }
        Way::Compared => {
            session.run_all(ops(own), None).unwrap();
            assert!(session.compare_with_past(Past::Step(0)));
        }
    }
    session
}

fn spots(session: &mut Session, way: Way) -> Vec<Spot> {
    match way {
        Way::Asked => session.review().map_or(vec![], |own| own.spots),
        Way::Compared => session.comparison().map_or(vec![], |own| own.report.spots),
    }
}

fn marks(session: &mut Session, way: Way) -> Vec<ReviewMark> {
    let all = 0..session.pages().iter().len();
    match way {
        Way::Asked => session.review_marks(all),
        Way::Compared => session.comparison_marks(all),
    }
}

/// 모든 곳의 토막을 이은 것
fn pairs(own: &[Spot]) -> Vec<(String, String)> {
    let all = own.iter().flat_map(|own| &own.changes);
    all.map(|own| (own.before.clone(), own.after.clone())).collect()
}

fn told(own: &[(&str, &str)]) -> Vec<(String, String)> {
    own.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
}

/// 이 문서에 이것을 하면 두 길 모두 이 토막들이다.
fn check(session: impl Fn() -> Session, own: Value, wanted: &[(&str, &str)]) {
    for way in WAYS {
        let mut session = changed(session(), &own, way);
        let found = spots(&mut session, way);
        assert_eq!(pairs(&found), told(wanted), "{way:?} {own}\n{found:#?}");
    }
}

fn rewrite(at: &str, text: &str) -> Value {
    json!({ "do": "text.rewrite", "with": { "at": at, "text": text } })
}

fn insert(at: &str, text: &str) -> Value {
    json!({ "do": "text.insert", "with": { "at": at, "text": text } })
}

#[test]
fn 한_문단의_처음과_끝을_고치면_토막이_둘이고_가운데_글은_들지_않는다() {
    let before = "올해 예산은 3억 원이고 인력은 그대로이며 점검은 3,000건이다";
    let after = "내년 예산은 3억 원이고 인력은 그대로이며 점검은 3,500건이다";
    check(
        || with(&["앞", before]),
        json!([rewrite("s1/p2", after)]),
        &[("올해", "내년"), ("3,000건", "3,500건")],
    );
    let mut session = changed(with(&["앞", before]), &json!([rewrite("s1/p2", after)]), Way::Asked);
    let own = spots(&mut session, Way::Asked).remove(0);
    // 앞뒤의 말은 그 문단의 바뀌지 않은 글에서만 가져온다.
    let around: Vec<_> = own.changes.iter().map(|own| (&own.head[..], &own.tail[..])).collect();
    assert_eq!(
        around,
        [
            ("", " 예산은 3억 원이고 인력은 그대로이며 점검은 "),
            (" 예산은 3억 원이고 인력은 그대로이며 점검은 ", "이다")
        ]
    );
    assert_eq!(own.changes[1].at.to_string(), "s1/p2@28");
    assert_eq!((own.change_count, own.changes[0].is_cut), (2, false));
}

#[test]
fn 띄어쓰기와_부호와_이모지만_고친_것도_보인다() {
    for (before, after, wanted) in [
        ("이 일은 할수있다", "이 일은 할 수 있다", ("할수있다", "할 수 있다")),
        ("그렇게 한다.", "그렇게 한다!", (".", "!")),
        ("좋다 😀 끝", "좋다 😁 끝", ("😀", "😁")),
        ("값은 가나다", "값은 가다", ("가나다", "가다")),
    ] {
        check(|| with(&[before]), json!([rewrite("s1/p1", after)]), &[wanted]);
    }
}

#[test]
fn 더하고_없앤_문단은_한쪽만_있다() {
    let own = || with(&["하나", "둘", "셋", "넷"]);
    check(
        own,
        json!([insert("s1/p2@1", "\n새로 쓴 문단")]),
        &[("", "새로 쓴 문단")],
    );
    check(
        own,
        json!([{ "do": "para.delete", "with": { "from": "s1/p3", "to": "s1/p3" } }]),
        &[("셋", "")],
    );
    // 모양만 바꾸거나 옮긴 것은 글이 바뀌지 않았다.
    check(
        own,
        json!([{ "do": "char.format", "with": { "from": "s1/p1", "to": "s1/p1", "set": { "bold": true } } }]),
        &[],
    );
    check(
        own,
        json!([{ "do": "page.setup", "with": { "at": "s1/p1", "set": { "landscape": true } } }]),
        &[],
    );
}

/// 글 그대로 나누고 이으면 옮겨 갔을 뿐이다. 목록에도 종이에도 더함과 지움이 없고, 회색 막대만 있다.
#[test]
fn 글_그대로_나누고_이은_것은_바뀐_글이_없다() {
    let long = "개요 사업의 목적은 지역의 독서 문화를 넓히는 것이다";
    let split = |at: usize, count: usize| json!([{ "do": "text.replace", "with": { "find": { "text": long }, "replace": format!("{}\n{}", &long.chars().take(at).collect::<String>(), &long.chars().skip(at + count).collect::<String>()) } }]);
    let three = json!([rewrite(
        "s1/p1",
        "개요\n사업의 목적은\n지역의 독서 문화를 넓히는 것이다"
    )]);
    for own in [split(2, 1), split(3, 0), split(14, 0), three] {
        for way in WAYS {
            let mut session = changed(with(&[long, "뒤"]), &own, way);
            assert!(session.document().sections[0].paragraphs.len() > 2, "{own}");
            let found = spots(&mut session, way);
            assert!(
                !found.is_empty() && pairs(&found).is_empty(),
                "{way:?} {own}\n{found:#?}"
            );
            let marks = marks(&mut session, way);
            assert!(
                marks.iter().all(|own| own.rows.is_empty()
                    && own.gone.is_empty()
                    && own.written.is_empty()
                    && own.cut.is_empty()
                    && !own.lines.is_empty()),
                "{way:?} {own}\n{marks:#?}"
            );
        }
    }
    // 짧은 앞 문단을 긴 뒤 문단에 잇는다.
    let join = json!([
        { "do": "para.delete", "with": { "from": "s1/p1", "to": "s1/p1" } },
        insert("s1/p2@0", "개요 ")
    ]);
    for way in WAYS {
        let mut session = changed(with(&["개요", &long[7..], "뒤"]), &join, way);
        let found = spots(&mut session, way);
        assert!(!found.is_empty() && pairs(&found).is_empty(), "{way:?}\n{found:#?}");
        let marks = marks(&mut session, way);
        assert!(
            marks.iter().all(|own| own.rows.is_empty() && own.gone.is_empty()),
            "{found:#?} {marks:#?}"
        );
    }
}

#[test]
fn 나누고_이으며_글도_고치면_고친_글만_보인다() {
    check(
        || with(&["앞의 말과 뒤의 말", "끝"]),
        json!([rewrite("s1/p1", "앞의 말과\n뒤의 글")]),
        &[("말", "글")],
    );
    check(
        || with(&["사업비를 집행한다", "끝"]),
        json!([rewrite("s1/p1", "사업비\n를 집행하였다")]),
        &[("집행한다", "집행하였다")],
    );
    // 고친 글은 둘째 문단의 것이다.
    let mut session = changed(
        with(&["앞의 말과 뒤의 말", "끝"]),
        &json!([rewrite("s1/p1", "앞의 말과\n뒤의 글")]),
        Way::Compared,
    );
    let own: Vec<String> = spots(&mut session, Way::Compared)
        .iter()
        .flat_map(|own| &own.changes)
        .map(|own| own.at.to_string())
        .collect();
    assert_eq!(own, ["s1/p2@3"]);
}

fn table(rows: &[&[&str]]) -> impl Fn() -> Session + use<> {
    let own = json!({ "at": "s1/p2", "rows": rows.len(), "columns": rows[0].len(), "text": rows });
    move || {
        let mut session = with(&["앞", "", "뒤"]);
        session.run("table.create", own.clone()).unwrap();
        // 여기부터가 처음의 문서다.
        again(session)
    }
}

fn rows(at: usize) -> Value {
    json!({ "do": "table.insert_rows", "with": { "table": "s1/p2/t1", "row": at, "count": 1 } })
}

fn cell(own: &str, text: &str) -> Value {
    rewrite(&format!("s1/p2/t1/{own}/p1"), text)
}

#[test]
fn 표의_틀이_바뀌어도_칸마다_무엇이_바뀌었는지_말한다() {
    let own = table(&[&["구분", "예산"], &["인건비", "3억 원"], &["운영비", "1억 원"]]);
    // 줄을 더하며 다른 칸도 고친다.
    check(&own, json!([cell("r2c2", "5억 원"), rows(3)]), &[("3억 원", "5억 원")]);
    // 빈 줄을 더하며 두 칸의 글을 맞바꾼다.
    check(
        &own,
        json!([cell("r2c2", "1억 원"), cell("r3c2", "3억 원"), rows(1)]),
        &[("3억 원", "1억 원"), ("1억 원", "3억 원")],
    );
    // 빈 줄만 더하면 글은 그대로다.
    check(&own, json!([rows(2)]), &[]);
    // 이름만 있던 줄을 채우며 위에 빈 줄을 더한다. 빈칸이 많은 빈 줄이 짝을 빼앗지 않는다.
    check(
        table(&[&["성명", "", "", ""]]),
        json!([
            cell("r1c2", "홍길동"),
            cell("r1c3", "서울"),
            cell("r1c4", "010"),
            rows(1)
        ]),
        &[("", "홍길동"), ("", "서울"), ("", "010")],
    );
    // 한 줄의 두 칸이 모두 바뀌었다.
    check(
        table(&[&["가", "나"], &["끝", "말"]]),
        json!([cell("r1c1", "나"), cell("r1c2", "가"), rows(1)]),
        &[("가", "나"), ("나", "가")],
    );
    // 줄을 지우면 그 글이 빠졌다.
    check(
        &own,
        json!([{ "do": "table.delete_rows", "with": { "table": "s1/p2/t1", "from": 3 } }]),
        &[("운영비", ""), ("1억 원", "")],
    );
    // 칸을 더해도 줄마다 같은 칸끼리다.
    check(
        &own,
        json!([cell("r2c2", "5억 원"), { "do": "table.insert_columns", "with": { "table": "s1/p2/t1", "column": 2, "count": 1 } }]),
        &[("3억 원", "5억 원")],
    );
}

/// 줄이나 칸을 지우고, 더하고, 합치고, 나누어도 건드리지 않은 칸은 그대로다.
#[test]
fn 합친_칸이_있거나_합치고_나누어도_건드리지_않은_칸은_말하지_않는다() {
    let edit = |name: &str, more: Value| {
        let mut with = json!({ "table": "s1/p2/t1" });
        with.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        json!({ "do": name, "with": with })
    };
    let after = |own: &dyn Fn() -> Session, name: &str, more: Value| {
        let mut session = own();
        session.run_all(ops(&json!([edit(name, more)])), None).unwrap();
        again(session)
    };
    let merge = |cells: &str| edit("cell.merge", json!({ "cells": cells }));
    let own = table(&[&["인건비", "급여", "100"], &["", "수당", "200"], &["", "여비", "300"]]);
    // 첫 칸이 세 줄에 걸쳤다. 첫 줄을 지우면 둘째 줄에서 시작한다.
    let labelled = || after(&own, "cell.merge", json!({ "cells": "r1c1:r3c1" }));
    check(
        labelled,
        json!([edit("table.delete_rows", json!({ "from": 1 }))]),
        &[("급여", ""), ("100", "")],
    );
    // 제목이 첫 줄 전체다. 첫 열을 지운다.
    let own = table(&[&["제목", "", ""], &["가", "나", "다"], &["라", "마", "바"]]);
    let titled = || after(&own, "cell.merge", json!({ "cells": "r1c1:r1c3" }));
    check(
        titled,
        json!([edit("table.delete_columns", json!({ "from": 1 }))]),
        &[("가", ""), ("라", "")],
    );
    // 합치고, 합친 것을 다시 나눈다.
    let own = table(&[&["가", "나", "다"], &["라", "마", "바"]]);
    check(&own, json!([merge("r1c1:r1c2")]), &[]);
    check(&own, json!([merge("r1c1:r2c1")]), &[]);
    let merged = || after(&own, "cell.merge", json!({ "cells": "r1c1:r1c2" }));
    check(
        merged,
        json!([edit("cell.split", json!({ "cells": "r1c1", "rows": 1, "columns": 2 }))]),
        &[],
    );
    // 첫 칸을 가로세로로 나누며 끝 칸을 고친다. 줄과 열의 수가 함께 달라진다.
    check(
        &own,
        json!([
            cell("r2c3", "사"),
            edit("cell.split", json!({ "cells": "r1c1", "rows": 2, "columns": 2 }))
        ]),
        &[("바", "사")],
    );
    // 줄과 열을 함께 더하며 칸과 캡션을 고친다.
    check(
        &own,
        json!([
            cell("r2c3", "사"),
            { "do": "object.caption", "with": { "object": "s1/p2/t1", "caption": { "side": "bottom" }, "text": "이름" } },
            rows(1),
            edit("table.insert_columns", json!({ "column": 1, "count": 1 }))
        ]),
        &[("바", "사"), ("", "표 이름")],
    );
    // 칸의 띄어쓰기만 고쳐도 고친 것이다.
    check(&own, json!([cell("r1c1", " 가"), rows(1)]), &[("", " ")]);
}

/// 지운 줄의 글은 남은 줄의 경계에, 지운 열의 글은 옆 칸에 표시한다.
#[test]
fn 지운_줄과_열은_종이에도_자리가_있다() {
    let own = table(&[&["가", "나"], &["다", "라"], &["마", "바"]]);
    let at = |name: &str, from: usize| {
        let edit = json!([{ "do": name, "with": { "table": "s1/p2/t1", "from": from } }]);
        let mut session = changed(own(), &edit, Way::Compared);
        let mut all = marks(&mut session, Way::Compared);
        assert_eq!(all.len(), 1);
        all.remove(0)
    };
    let middle = at("table.delete_rows", 2);
    assert_eq!(
        middle
            .gone
            .iter()
            .map(|own| (own.is_above, own.changes.clone()))
            .collect::<Vec<_>>(),
        [(true, vec![0]), (true, vec![1])]
    );
    let last = at("table.delete_rows", 3);
    assert_eq!(
        last.gone.iter().map(|own| own.is_above).collect::<Vec<_>>(),
        [false, false]
    );
    assert!(last.gone[0].area.top > middle.gone[0].area.top - 1.0);
    let column = at("table.delete_columns", 1);
    assert_eq!(
        column
            .rows
            .iter()
            .map(|own| (own.is_written, own.changes.clone()))
            .collect::<Vec<_>>(),
        [(false, vec![0]), (false, vec![1]), (false, vec![2])]
    );
    // 옆에 남은 칸의 글이 시작하는 자리에 빨간 선이 하나씩 있다. 맨 뒤의 열이면 글의 끝이다.
    assert_eq!(column.cut.len(), 3);
    let last = at("table.delete_columns", 2);
    assert_eq!(last.cut.len(), 3);
    assert!(last.cut.iter().zip(&column.cut).all(|(a, b)| a.x > b.x));
}

/// 글이 없는 개체만 넣었어도 그 줄에 표시가 있다. 보일 토막은 없다.
#[test]
fn an_object_without_text_marks_its_line() {
    let own = || with(&["첫 문단이다", "둘째 문단이다", "셋째 문단이다"]);
    let table = json!({ "do": "table.create", "with": { "at": "s1/p2@3", "rows": 2, "columns": 2 } });
    let shape = json!({ "do": "shape.insert", "with": { "at": "s1/p2@3", "kind": "rectangle", "width": "10mm", "height": "10mm" } });
    for way in WAYS {
        for op in [&table, &shape] {
            let mut session = changed(own(), &json!([op]), way);
            let found = marks(&mut session, way);
            assert_eq!(found.len(), 1, "{way:?} {op}");
            let mark = &found[0];
            assert!(!mark.rows.is_empty() && mark.gone.is_empty(), "{way:?} {op} {mark:#?}");
            assert!(
                mark.rows
                    .iter()
                    .all(|own| own.is_written && !own.is_inside && own.changes.is_empty())
            );
            // 자리를 차지하는 표의 글자는 표의 아랫줄에 있다. 표시는 표의 높이에 있다.
            let area = mark.rows[0].area;
            let placed = session.geometry(0).objects.remove(0);
            let gap = (area.top / 100.0 - placed.y).abs() + (area.height / 100.0 - placed.height).abs();
            assert!(gap < 0.1, "{area:?} {placed:?}");
        }
        // 낱말의 가운데에 넣어도 그 낱말이 바뀐 것은 아니다.
        let middle = json!({ "do": "shape.insert", "with": { "at": "s1/p2@1", "kind": "rectangle", "width": "10mm", "height": "10mm" } });
        let mut session = changed(own(), &json!([middle]), way);
        assert_eq!(
            marks(&mut session, way).iter().map(|own| own.rows.len()).sum::<usize>(),
            1,
            "{way:?}"
        );
        // 쪽을 넘는 표는 어느 쪽들을 물어도 같은 자리에 표시가 있다.
        let long = json!({ "do": "table.create", "with": { "at": "s1/p2@3", "rows": 75, "columns": 2 } });
        let mut session = changed(own(), &json!([long]), way);
        let all = marks(&mut session, way).remove(0).rows;
        assert!(all.len() > 1);
        let first = match way {
            Way::Asked => session.review_marks(0..1),
            Way::Compared => session.comparison_marks(0..1),
        };
        assert_eq!(first[0].rows, all[..1]);
        // 글도 함께 썼으면 글이 있는 줄의 표시로 충분하다.
        let mut session = changed(
            own(),
            &json!([shape, { "do": "text.insert", "with": { "at": "s1/p3@0", "text": "새 " } }]),
            way,
        );
        assert!(marks(&mut session, way).iter().all(|own| own.rows.len() == 1));
    }
}

/// 갈래와 순번이 아니라 글로 짝짓는다.
#[test]
fn 앞에_하나를_더해도_뒤의_것이_바뀌었다고_하지_않는다() {
    let note =
        |at: &str, text: &str| json!({ "do": "note.insert", "with": { "at": at, "kind": "footnote", "text": text } });
    let noted = |all: &[Value]| {
        let mut session = with(&["예산은 삼백이다", "끝"]);
        session.run_all(ops(&json!(all)), None).unwrap();
        again(session)
    };
    check(
        || noted(&[note("s1/p1@8", "인사처 자료")]),
        json!([note("s1/p1@2", "기재부 고시")]),
        &[("", "기재부 고시")],
    );
    // 틀이 바뀐 표의 칸에서 첫 문단을 지우고 끝에 하나를 더한다. 문단의 수는 같다.
    let own = || {
        let mut session = table(&[&["첫째 일", "값"]])();
        session
            .run_all(ops(&json!([insert("s1/p2/t1/r1c1/p1@4", "\n둘째 일\n셋째 일")])), None)
            .unwrap();
        again(session)
    };
    let last = |own: usize| format!("s1/p2/t1/r1c1/p{own}");
    let turned = json!([
        { "do": "para.delete", "with": { "from": last(1), "to": last(1) } },
        insert(&format!("{}@4", last(2)), "\n넷째 것"),
        rows(1),
    ]);
    check(own, turned, &[("첫째 일", ""), ("", "넷째 것")]);
    // 들여 쓰기만 고친 것과 새 문단이 한 칸에 있다.
    let spaced = json!([
        insert(&format!("{}@0", last(2)), "  "),
        insert(&format!("{}@4", last(3)), "\n넷째 것"),
        rows(1)
    ]);
    check(own, spaced, &[("", "  "), ("", "넷째 것")]);
}

#[test]
fn 고친_문단의_옆에_비슷한_문단을_더한_것은_나눈_것이_아니다() {
    check(
        || with(&["앞", "인건비는 300만 원이다", "뒤"]),
        json!([
            rewrite("s1/p2", "인건비는 500만 원이다"),
            insert("s1/p2@13", "\n운영비는 300만 원이다")
        ]),
        &[("300만 원", "500만 원"), ("", "운영비는 300만 원이다")],
    );
    check(
        || with(&["앞", "버릴 글", "남는 글", "뒤"]),
        json!([insert("s1/p3@0", "  "), { "do": "para.delete", "with": { "from": "s1/p2", "to": "s1/p2" } }]),
        &[("버릴 글", ""), ("", "  ")],
    );
}

#[test]
fn 개체만_넣고_지운_것은_바뀐_글이_아니다() {
    check(
        || with(&["예산은 삼백이다", "끝"]),
        json!([{ "do": "note.insert", "with": { "at": "s1/p1@2", "kind": "footnote", "text": "각주의 글" } }]),
        &[("", "각주의 글")],
    );
    // 빈 문단을 지운 자리는 있지만, 가리킬 토막은 없다.
    let edit = json!([{ "do": "para.delete", "with": { "from": "s1/p2", "to": "s1/p2" } }]);
    let mut session = changed(with(&["앞", "", "뒤"]), &edit, Way::Compared);
    let all = marks(&mut session, Way::Compared);
    assert_eq!(
        (all[0].gone.len(), all[0].gone[0].changes.len(), all[0].changes.len()),
        (1, 0, 0)
    );
}

#[test]
fn 아주_긴_문단을_글_그대로_나누어도_바뀐_글이_없다() {
    let long = format!("{} {}", "가".repeat(40_000), "나".repeat(40_000));
    check(
        || with(&[&long, "끝"]),
        json!([{ "do": "text.replace", "with": { "find": { "text": "가 나" }, "replace": "가\n나" } }]),
        &[],
    );
    // 나누며 뒷부분의 글자만 지워도 종이에 그 자리가 있다.
    for replace in ["\n중간", " \n중간"] {
        let edit = json!([{ "do": "text.replace", "with": { "find": { "text": " 중간말" }, "replace": replace } }]);
        let mut session = changed(with(&["앞의 문장과 중간말 뒤의 문장", "끝"]), &edit, Way::Asked);
        assert_eq!(pairs(&spots(&mut session, Way::Asked)), told(&[("중간말", "중간")]));
        let all = marks(&mut session, Way::Asked);
        assert!(
            all.iter().any(|own| own.rows.iter().any(|own| !own.is_written)),
            "{all:#?}"
        );
    }
}

/// 줄마다 값이 바뀐 큰 표에서도 이름이 같은 줄끼리다.
#[test]
fn 줄이_천이_넘는_표도_줄마다_짝짓는다() {
    let texts: Vec<[String; 2]> = (0..1_001)
        .map(|own| [format!("항목 {own}"), format!("{own}원")])
        .collect();
    let texts: Vec<Vec<&str>> = texts
        .iter()
        .map(|own| own.iter().map(|own| &own[..]).collect())
        .collect();
    let own = table(&texts.iter().map(|own| &own[..]).collect::<Vec<_>>());
    let mut edits: Vec<Value> = (0..1_001)
        .map(|own| cell(&format!("r{}c2", own + 1), &format!("{}명", own + 7)))
        .collect();
    edits.push(rows(1));
    let mut session = changed(own(), &json!(edits), Way::Compared);
    let all = spots(&mut session, Way::Compared);
    assert_eq!((all.len(), all[0].change_count), (1, 1_001));
    assert_eq!(
        (&all[0].changes[3].before[..], &all[0].changes[3].after[..]),
        ("3원", "10명")
    );
}

#[test]
fn 새_표와_각주와_캡션과_안쪽_표의_글도_보인다() {
    check(
        || with(&["앞", "뒤"]),
        json!([{ "do": "table.create", "with": { "at": "s1/p1@1", "rows": 2, "columns": 2, "text": [["가", "나"], ["다", "라"]] } }]),
        &[("", "가"), ("", "나"), ("", "다"), ("", "라")],
    );
    // 문단은 본문에 더했지만 글은 칸에 있다.
    let create =
        json!([{ "do": "table.create", "with": { "at": "s1/p1@1", "rows": 1, "columns": 2, "text": [["가", "나"]] } }]);
    let mut session = changed(with(&["앞", "뒤"]), &create, Way::Asked);
    let all = marks(&mut session, Way::Asked);
    assert!(
        !all[0].inside && all[0].rows.len() == 2 && all[0].rows.iter().all(|own| own.is_inside),
        "{all:#?}"
    );
    let own = table(&[&["구분", "예산"], &["인건비", "3억 원"]]);
    check(
        &own,
        json!([{ "do": "object.caption", "with": { "object": "s1/p2/t1", "caption": { "side": "bottom" }, "text": "올해의 예산" } }]),
        // 한글처럼 앞에 "표"와 번호가 붙는다.
        &[("", "표 올해의 예산")],
    );
    // 각주를 달며 글도 고친 문단은, 견줄 때는 새 문단으로 본다. 되돌리는 단위가 그렇다.
    let noted = json!([
        rewrite("s1/p1", "예산은 사백이다"),
        { "do": "note.insert", "with": { "at": "s1/p1@7", "kind": "footnote", "text": "각주의 글" } }
    ]);
    for (way, wanted) in [
        (Way::Asked, &[("삼백이다", "사백이다"), ("", "각주의 글")][..]),
        (
            Way::Compared,
            &[("", "예산은 사백이다"), ("", "각주의 글"), ("예산은 삼백이다", "")],
        ),
    ] {
        let mut session = changed(with(&["예산은 삼백이다", "끝"]), &noted, way);
        assert_eq!(pairs(&spots(&mut session, way)), told(wanted));
    }
    // 바깥 표에 줄을 더하며 안쪽 표의 글을 고친다.
    let nested = || {
        let mut session = own();
        session
            .run(
                "table.create",
                json!({ "at": "s1/p2/t1/r2c2/p1", "rows": 1, "columns": 1, "text": [["안"]] }),
            )
            .unwrap();
        again(session)
    };
    check(
        nested,
        json!([rewrite("s1/p2/t1/r2c2/p1/t1/r1c1/p1", "밖"), rows(2)]),
        &[("안", "밖")],
    );
}

#[test]
fn 길면_자르고_많으면_앞의_것만_적는다() {
    let long = "가".repeat(500);
    let mut session = changed(
        with(&["앞", "뒤"]),
        &json!([insert("s1/p1@2", &format!("\n{long}"))]),
        Way::Asked,
    );
    let own = spots(&mut session, Way::Asked).remove(0);
    assert!(!own.changes.is_empty(), "{own:#?}");
    assert_eq!(
        (own.changes[0].after.chars().count(), own.changes[0].is_cut),
        (400, true)
    );
    // 한 문단에서 예순 곳을 고친다. 번호가 하나 걸러 바뀐다.
    let text = |letter: &str| {
        (0..60)
            .map(|own| format!("{letter}{own} 그대로{own}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut session = changed(
        with(&[&text("옛")]),
        &json!([rewrite("s1/p1", &text("새"))]),
        Way::Asked,
    );
    let own = spots(&mut session, Way::Asked).remove(0);
    assert_eq!((own.changes.len(), own.change_count), (50, 60));
    // 종이에는 마지막 것까지 있다.
    let marks = marks(&mut session, Way::Asked);
    assert!(
        marks[0]
            .changes
            .iter()
            .any(|(at, own)| (*at, &own.after[..]) == (59, "새59")),
        "{marks:#?}"
    );
}

/// 글이 한 줄에 열 자 들어가는 종이다(`common::hwpx`).
#[test]
fn 바뀐_글이_놓인_줄만_표시하고_밀려_내려간_줄은_표시하지_않는다() {
    let before = "가나다라 마바사아 자차카타 파하가나 다라마바";
    let mut session = changed(
        with(&["앞", before]),
        &json!([rewrite("s1/p2", &before.replace("마바사아", "새말이 들어감"))]),
        Way::Asked,
    );
    let marks = marks(&mut session, Way::Asked);
    let lines = {
        let pages = session.pages();
        pages
            .iter()
            .flat_map(|page| {
                page.lines()
                    .iter()
                    .filter(|own| own.path.index() == 1)
                    .map(|own| (own.line.start, own.end))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    let changed = 5..12;
    let wanted = lines
        .iter()
        .filter(|(start, end)| *start < changed.end && *end > changed.start)
        .count();
    assert!(wanted < lines.len(), "밀려난 줄이 있어야 뜻이 있다: {lines:?}");
    assert_eq!(marks[0].rows.len(), wanted, "{lines:?} {:#?}", marks[0].rows);
    assert!(marks[0].rows.iter().all(|own| own.is_written && own.changes == [0]));
    // 줄의 전체 폭이다. 본문은 100pt이다.
    assert!(
        marks[0].rows.iter().all(|own| (own.area.width - 10_000.0).abs() < 1.0),
        "{:?}",
        marks[0].rows
    );
}

#[test]
fn 빠지기만_한_줄과_같은_줄의_두_토막() {
    let mut session = changed(
        with(&["앞", "하나 둘 셋"]),
        &json!([{ "do": "text.replace", "with": { "find": { "text": "둘 " }, "replace": "" } }]),
        Way::Compared,
    );
    let own = marks(&mut session, Way::Compared);
    assert_eq!(
        (own[0].rows.len(), own[0].rows[0].is_written, own[0].gone.len()),
        (1, false, 0)
    );
    // 한 줄에서 하나는 빠지고 하나는 바뀌었으면 줄은 하나이고 글이 있다.
    let mut session = changed(
        with(&["가 나 다 라"]),
        &json!([rewrite("s1/p1", "나 다 마")]),
        Way::Compared,
    );
    let own = marks(&mut session, Way::Compared);
    assert_eq!(
        (
            own[0].rows.len(),
            own[0].rows[0].is_written,
            &own[0].rows[0].changes[..]
        ),
        (1, true, &[0, 1][..])
    );
}

/// 빠진 문단의 선은 남은 이웃의 위나 아래에 하나다. 이웃이 다음 쪽에 있으면 거기 있다.
#[test]
fn 통째로_빠진_문단의_자리는_이웃의_위나_아래다() {
    let gone = |own: &Value, texts: &[&str]| {
        let mut session = changed(with(texts), own, Way::Compared);
        let marks = marks(&mut session, Way::Compared);
        assert_eq!(marks.len(), 1, "{marks:#?}");
        let own = marks[0].gone.clone();
        assert_eq!(own.len(), 1, "{marks:#?}");
        assert!(marks[0].rows.is_empty());
        (own[0].area.page, own[0].area.top, own[0].is_above)
    };
    let delete = |own: usize| json!([{ "do": "para.delete", "with": { "from": format!("s1/p{own}"), "to": format!("s1/p{own}") } }]);
    // 줄 하나가 16pt이고 본문은 20pt에서 시작한다.
    let texts = ["하나", "둘", "셋"];
    assert_eq!(gone(&delete(1), &texts), (0, 2000.0, true));
    assert_eq!(gone(&delete(2), &texts).0, 0);
    let (_, top, is_above) = gone(&delete(3), &texts);
    assert!(
        !is_above && top > 2000.0,
        "마지막 문단이 빠졌으면 앞 문단의 아래다: {top}"
    );
    // 쪽을 넘는 이웃이면 첫 줄이 있는 쪽에만 있다.
    let long = "가나다라 마바사아 ".repeat(60);
    let (page, _, is_above) = gone(&delete(1), &["하나", &long]);
    assert_eq!((page, is_above), (0, true));
}

/// 빠진 문단의 앞뒤가 다른 쪽이나 다른 단에 있으면, 선은 뒤 문단이 시작하는 데 하나만 있다.
#[test]
fn 이웃이_다음_쪽이나_다음_단에_있으면_선도_거기_있다() {
    let gone = |command: &str, columns: usize| {
        let mut session = with(&["하나", "둘", "셋", "넷"]);
        let split = json!([
            { "do": "column.format", "with": { "at": "s1/p1", "set": { "count": columns } } },
            { "do": command, "with": { "at": "s1/p3" } },
        ]);
        session.run_all(ops(&split), None).unwrap();
        let mut session = again(session);
        // 나눈 자리의 뒤 문단은 그대로 두고, 앞쪽의 마지막 문단을 없앤다.
        let last = json!([{ "do": "para.delete", "with": { "from": "s1/p2", "to": "s1/p2" } }]);
        session = changed(session, &last, Way::Compared);
        let marks = marks(&mut session, Way::Compared);
        assert_eq!(marks.len(), 1, "{marks:#?}");
        assert_eq!(marks[0].gone.len(), 1, "{marks:#?}");
        marks[0].gone[0].clone()
    };
    let own = gone("page.break", 1);
    assert_eq!(
        (own.area.page, own.area.top, own.is_above),
        (1, 2000.0, true),
        "{own:?}"
    );
    let first = gone("column.break", 2);
    assert_eq!(
        (first.area.page, first.area.top, first.is_above),
        (0, 2000.0, true),
        "{first:?}"
    );
    assert!(
        first.area.x > own.area.x + own.area.width / 2.0 - 1.0,
        "둘째 단에 있다: {first:?}"
    );
}

#[test]
fn 앞이_다른_문단들을_한_모양으로_맞추면_한_곳이고_앞의_값은_말하지_않는다() {
    let start = |percents: [i32; 2]| {
        let mut session = with(&["하나", "둘", "셋"]);
        for (at, own) in percents.into_iter().enumerate() {
            let at = format!("s1/p{}", at + 1);
            session
                .run(
                    "para.format",
                    json!({ "from": at, "to": at, "set": { "line_spacing": { "percent": own } } }),
                )
                .unwrap();
        }
        again(session)
    };
    let set = json!([{ "do": "para.format", "with": { "from": "s1/p1", "to": "s1/p2", "set": { "line_spacing": { "percent": 180 } } } }]);
    for way in WAYS {
        let one = |percents| {
            let own = spots(&mut changed(start(percents), &set, way), way);
            assert_eq!((own.len(), own[0].kind), (1, SpotKind::Look), "{way:?} {own:#?}");
            own.into_iter().next().unwrap().look.unwrap()
        };
        assert!(one([140, 160]).was.para.is_empty());
        let same = one([140, 140]);
        assert_eq!(
            same.was.para.get("line_spacing"),
            Some(&json!({ "percent": 140 })),
            "{same:#?}"
        );
        // 이미 그 값이던 문단은 바뀌지 않았다.
        assert_eq!(
            one([140, 180]).was.para.get("line_spacing"),
            Some(&json!({ "percent": 140 }))
        );
    }
    // 칠하지 않았던 것도 값이다.
    let shade =
        json!([{ "do": "char.format", "with": { "from": "s1/p1", "to": "s1/p1", "set": { "shade": "#FFFF00" } } }]);
    let own = spots(&mut changed(with(&["하나", "둘"]), &shade, Way::Asked), Way::Asked);
    assert_eq!(
        own[0].look.as_ref().unwrap().was.char.get("shade"),
        Some(&json!("none"))
    );
}

/// 실제 문서의 문단마다 낱말 하나를 바꾸고, 그 낱말만 토막으로 나오는지 본다: `DOOCOM_DOCUMENTS=<폴더> cargo test --release -p doocom-engine --test changes 실제 -- --ignored --nocapture`
#[test]
#[ignore]
fn 실제_문서에서도_바꾼_낱말만_보인다() {
    let mut tried = (0, 0);
    let mut files: Vec<_> = std::fs::read_dir(std::env::var("DOOCOM_DOCUMENTS").unwrap())
        .unwrap()
        .map(|own| own.unwrap().path())
        .collect();
    files.sort();
    for path in files {
        let Some(mut session) = std::fs::read(&path)
            .ok()
            .and_then(|own| Session::from_bytes(&own, fonts()).ok())
        else {
            continue;
        };
        // 이미 있는 말과 우연히 이어지지 않는 낱말로 바꾼다.
        let (mut wanted, mut edits) = (vec![], vec![]);
        let all: Vec<_> = session
            .document()
            .every_paragraph()
            .map(|(path, own)| (path, own.clone()))
            .collect();
        // 표가 달린 문단이면 찾아 바꾸기가 칸 안까지 바꾼다.
        for (path, own) in all.iter().filter(|(_, own)| own.controls().next().is_none()).step_by(7) {
            let text = own.plain_text();
            let is_word = |own: &&str| own.chars().count() > 1 && own.chars().all(|own| ('가'..='힣').contains(&own));
            let Some(word) = text
                .split(' ')
                .find(|own| is_word(own) && text.matches(own).count() == 1)
            else {
                continue;
            };
            // 되풀이되는 머리말과 바탕쪽은 본문의 배치에 없다.
            let at = doocom_engine::Address::of(session.document(), path).to_string();
            let new = "바뀐말".to_owned();
            edits.push(json!({ "do": "text.replace", "with": { "find": { "text": word }, "replace": new, "from": at, "to": at } }));
            wanted.push((word.to_owned(), new));
            if edits.len() == 60 {
                break;
            }
        }
        if edits.is_empty() || !session.compare_with_past(Past::Step(0)) {
            continue;
        }
        if session
            .run_all(serde_json::from_value(json!(edits)).unwrap(), None)
            .is_err()
        {
            continue;
        }
        let found = spots(&mut session, Way::Compared);
        let mut own = pairs(&found);
        own.sort();
        wanted.sort();
        assert_eq!(own, wanted, "{path:?}");
        // 보이는 줄마다 토막이 있고, 토막마다 줄이 있다.
        let seen: usize = marks(&mut session, Way::Compared)
            .iter()
            .filter(|own| !own.rows.is_empty())
            .count();
        assert!(seen > 0 && seen <= found.len(), "{path:?}");
        tried = (tried.0 + 1, tried.1 + own.len());
    }
    println!("문서 {}개, 낱말 {}개", tried.0, tried.1);
}

/// 문단 1만 개에서 500곳을 고쳤을 때와, 800줄인 표의 줄마다 값을 고치고 빈 줄을 더했을 때: `cargo test --release -p doocom-engine --test changes 재기 -- --ignored --nocapture`
#[test]
#[ignore]
fn 재기() {
    let texts: Vec<String> = (0..10_000)
        .map(|own| format!("{own}째 문단의 글이고 예산은 {own}억 원이며 점검은 한 번이다"))
        .collect();
    let texts: Vec<&str> = texts.iter().map(|own| &own[..]).collect();
    let mut session = with(&texts);
    session.compare_with_past(Past::Step(0));
    let edits: Vec<Value> = (0..500)
        .map(|own| {
            rewrite(
                &format!("s1/p{}", own * 20 + 1),
                &texts[own * 20].replace("예산은", "올해 예산은"),
            )
        })
        .collect();
    // 첫 쪽들에 고친 곳이 몰린 것도 본다.
    let near: Vec<Value> = (1..40)
        .map(|own| rewrite(&format!("s1/p{}", own + 1), &texts[own].replace("점검은", "확인은")))
        .collect();
    session.run_all(ops(&json!([near, edits].concat())), None).unwrap();
    session.pages();
    let start = std::time::Instant::now();
    let count = spots(&mut session, Way::Compared).len();
    let first = start.elapsed();
    let marks = (0..50).map(|_| {
        let start = std::time::Instant::now();
        assert!(session.comparison_marks(0..10).len() > 5);
        start.elapsed()
    });
    println!(
        "곳 {count}: 처음 세기 {first:?}, 열 쪽의 표시 {:?}",
        marks.min().unwrap()
    );

    let texts: Vec<[String; 2]> = (0..800)
        .map(|own| [format!("항목 {own}"), format!("{own}원")])
        .collect();
    let texts: Vec<Vec<&str>> = texts
        .iter()
        .map(|own| own.iter().map(|own| &own[..]).collect())
        .collect();
    let own = table(&texts.iter().map(|own| &own[..]).collect::<Vec<_>>());
    let mut edits: Vec<Value> = (0..800).map(|own| cell(&format!("r{}c2", own + 1), "새 값")).collect();
    edits.push(rows(1));
    let mut session = changed(own(), &json!(edits), Way::Compared);
    session.pages();
    let start = std::time::Instant::now();
    session.comparison();
    let first = start.elapsed();
    let marks = (0..20).map(|_| {
        let start = std::time::Instant::now();
        session.comparison_marks(0..10);
        start.elapsed()
    });
    println!("표: 처음 세기 {first:?}, 열 쪽의 표시 {:?}", marks.min().unwrap());
}

/// 표를 더하고 지우고 합치고 나누는 무작위 차례에서, 고친 칸의 글과 지운 칸의 글만 나온다. `DOOCOM_SEEDS`로 더 오래 돌린다.
#[test]
fn 표의_틀을_아무렇게나_바꾸어도_고치고_지운_글만_보인다() {
    let count = std::env::var("DOOCOM_SEEDS")
        .ok()
        .and_then(|own| own.parse().ok())
        .unwrap_or(60);
    for seed in 1..=count {
        let mut state = 0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(seed);
        let mut pick = |most: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            usize::try_from(state % most as u64).unwrap()
        };
        let texts: Vec<Vec<String>> = (0..5)
            .map(|row| (0..4).map(|column| format!("칸{row}{column}번")).collect())
            .collect();
        let shown: Vec<Vec<&str>> = texts
            .iter()
            .map(|own| own.iter().map(|own| &own[..]).collect())
            .collect();
        let own = table(&shown.iter().map(|own| &own[..]).collect::<Vec<_>>());
        let mut session = own();
        session.compare_with_past(Past::Step(0));
        let mut done = vec![];
        let mut edited: Vec<(String, String)> = vec![];
        let size = |session: &Session| {
            let mut all = session.document().every_paragraph();
            let table = all.find_map(|(_, own)| own.controls().find_map(|(_, own)| own.table.clone()));
            let own = table.unwrap();
            (usize::from(own.rows), usize::from(own.columns), own.cells.len())
        };
        for nth in 0..4 {
            let (rows, columns, _) = size(&session);
            let (row, column) = (pick(rows) + 1, pick(columns) + 1);
            let at = "s1/p2/t1";
            // 합친 칸을 다시 나누면 글이 모두 첫 칸에 남고, 다른 칸과 또 합치면 글의 차례가 바뀐다. 옮겨 간 글이 생긴다.
            let is_merged = done.iter().any(|own: &Value| own["do"] == "cell.merge");
            let own = match pick(7) {
                0 => json!({ "do": "table.insert_rows", "with": { "table": at, "row": row, "count": pick(2) + 1 } }),
                1 => json!({ "do": "table.insert_columns", "with": { "table": at, "column": column, "count": 1 } }),
                2 if rows > 3 => json!({ "do": "table.delete_rows", "with": { "table": at, "from": row } }),
                3 if columns > 2 => json!({ "do": "table.delete_columns", "with": { "table": at, "from": column } }),
                4 if !is_merged && edited.is_empty() => {
                    json!({ "do": "cell.merge", "with": { "table": at, "cells": format!("r{row}c{column}:r{}c{}", (row + pick(2)).min(rows), (column + 1).min(columns)) } })
                }
                5 if !is_merged => {
                    json!({ "do": "cell.split", "with": { "table": at, "cells": format!("r{row}c{column}"), "rows": pick(2) + 1, "columns": 2 } })
                }
                _ => {
                    let old = texts[pick(5)][pick(4)].clone();
                    // 고친 칸을 옆과 합치고 제 줄까지 지우면 어느 칸의 글인지 알 수 없어, 지운 글과 새 글로 나온다.
                    if is_merged || edited.iter().any(|own| own.0 == old) {
                        continue;
                    }
                    let new = format!("새것{nth}");
                    edited.push((old.clone(), new.clone()));
                    json!({ "do": "text.replace", "with": { "find": { "text": old }, "replace": new } })
                }
            };
            // 합친 칸을 가로지르는 것처럼 할 수 없는 것은 건너뛴다.
            if session.run_all(ops(&json!([own])), None).is_ok() {
                done.push(own);
            } else if own["do"] == "text.replace" {
                edited.pop();
            }
        }
        // 지운 만큼 더해 크기가 그대로면 틀이 바뀌었다고 보지 않고 칸마다 견준다.
        if size(&session) == (5, 4, 20) {
            continue;
        }
        let now: String = session
            .document()
            .every_paragraph()
            .map(|(_, own)| own.plain_text() + "\n")
            .collect();
        let mut wanted: Vec<(String, String)> = vec![];
        for old in texts.iter().flatten() {
            let new = edited.iter().find(|own| own.0 == *old).map_or(old, |own| &own.1);
            if !now.contains(new.as_str()) {
                wanted.push((old.clone(), String::new()));
            } else if new != old {
                wanted.push((old.clone(), new.clone()));
            }
        }
        let mut found = pairs(&spots(&mut session, Way::Compared));
        found.sort();
        wanted.sort();
        assert_eq!(found, wanted, "{seed}: {}", json!(done));
    }
}

/// 칸에서 지운 문단과, 들여 쓴 문단을 여럿 지운 것도 종이에 자리가 있다.
#[test]
fn 지운_문단은_어디에_있었든_종이에_자리가_있다() {
    let delete = |from: &str, to: &str| json!({ "do": "para.delete", "with": { "from": from, "to": to } });
    let own = || {
        let mut session = table(&[&["첫째 일", "값"]])();
        session
            .run_all(ops(&json!([insert("s1/p2/t1/r1c1/p1@4", "\n둘째 일\n셋째 일")])), None)
            .unwrap();
        again(session)
    };
    let second = "s1/p2/t1/r1c1/p2";
    let mut session = changed(own(), &json!([delete(second, second), rows(1)]), Way::Compared);
    let all = spots(&mut session, Way::Compared);
    assert_eq!(pairs(&all), told(&[("둘째 일", "")]));
    assert_eq!(all[0].changes[0].at.to_string(), "s1/p2/t1/r1c1/p2@0");
    let all = marks(&mut session, Way::Compared);
    assert_eq!(
        all[0]
            .gone
            .iter()
            .map(|own| (own.is_above, own.changes.clone()))
            .collect::<Vec<_>>(),
        [(true, vec![0])]
    );
    // 들여 쓴 빈칸까지 지웠다. 두 문단이 한 토막이어도 그 번호는 하나다.
    let mut session = changed(
        with(&["앞", "  첫째 문단", "둘째 문단  ", "뒤"]),
        &json!([delete("s1/p2", "s1/p3")]),
        Way::Compared,
    );
    let all = marks(&mut session, Way::Compared);
    assert_eq!(
        all.iter()
            .map(|own| own.gone.iter().map(|own| own.changes.clone()).collect::<Vec<_>>())
            .collect::<Vec<_>>(),
        [[vec![0]]]
    );
}

#[test]
fn 똑같은_것이_비슷한_것보다_먼저_짝이다() {
    let note =
        |at: &str, text: &str| json!({ "do": "note.insert", "with": { "at": at, "kind": "footnote", "text": text } });
    let own = || {
        let mut session = with(&["예산은 삼백이다", "끝"]);
        session
            .run_all(
                ops(&json!([
                    note("s1/p1@8", "참고 자료 나"),
                    note("s1/p1@2", "참고 자료 가")
                ])),
                None,
            )
            .unwrap();
        again(session)
    };
    // 견줄 때는 각주의 수가 그대로면 차례대로 짝이다. 곳을 묶는 규칙이 그렇다.
    let edit = json!([{ "do": "object.delete", "with": { "object": "s1/p1/n1" } }, note("s1/p1@10", "참고 자료 다")]);
    let mut session = changed(own(), &edit, Way::Asked);
    assert_eq!(
        pairs(&spots(&mut session, Way::Asked)),
        told(&[("참고 자료 가", ""), ("", "참고 자료 다")])
    );
    // 한 낱말의 오타를 고치며 앞에 한 줄을 더한다.
    check(
        table(&[&["김철스", "값"]]),
        json!([
            rewrite("s1/p2/t1/r1c1/p1", "담당자"),
            insert("s1/p2/t1/r1c1/p1@3", "\n김철수"),
            rows(1)
        ]),
        &[("", "담당자"), ("김철스", "김철수")],
    );
}

#[test]
fn 합친_칸의_첫_줄을_지우며_열을_더해도_그_칸은_그대로다() {
    let own = || {
        let mut session = table(&[&["인건비", "급여", "100"], &["", "수당", "200"], &["", "여비", "300"]])();
        let merge = json!([{ "do": "cell.merge", "with": { "table": "s1/p2/t1", "cells": "r1c1:r3c1" } }]);
        session.run_all(ops(&merge), None).unwrap();
        again(session)
    };
    check(
        own,
        json!([
            { "do": "table.delete_rows", "with": { "table": "s1/p2/t1", "from": 1 } },
            { "do": "table.insert_columns", "with": { "table": "s1/p2/t1", "column": 1, "count": 1 } }
        ]),
        &[("급여", ""), ("100", "")],
    );
    // 옆 칸의 글을 지우고 같은 글을 첫 칸에 새로 썼다. 합친 것이 아니다.
    check(
        table(&[&["제목", "비고"], &["인건비", "100"]]),
        json!([cell("r1c2", ""), insert("s1/p2/t1/r1c1/p1@2", "\n비고"), rows(2)]),
        &[("", "비고"), ("비고", "")],
    );
}

#[test]
fn 낱말_하나를_둘로_바꾸어도_한_토막이고_낱말_사이의_빈칸은_남는다() {
    let one = |before: &str, after: &str| {
        let mut session = changed(with(&[before, "끝"]), &json!([rewrite("s1/p1", after)]), Way::Asked);
        let all = spots(&mut session, Way::Asked)[0].changes.clone();
        all.into_iter()
            .map(|own| (own.head, own.before, own.after, own.tail))
            .collect::<Vec<_>>()
    };
    let own = |head: &str, before: &str, after: &str, tail: &str| {
        (head.to_owned(), before.to_owned(), after.to_owned(), tail.to_owned())
    };
    assert_eq!(
        one(
            "저장하는 편집기를 만들어 길게 썼다",
            "저장하는 작업 도구를 만들어 아주 길게 썼다"
        ),
        [
            own("저장하는 ", "편집기를", "작업 도구를", " 만들어"),
            own(" 만들어 ", "", "아주", " 길게 썼다")
        ]
    );
    // 종이에는 두 낱말이 다 표시된다.
    let edit = json!([rewrite("s1/p1", "저장하는 작업 도구를 만들어 아주 길게 썼다")]);
    let mut session = changed(with(&["저장하는 편집기를 만들어 길게 썼다", "끝"]), &edit, Way::Asked);
    assert_eq!(spots(&mut session, Way::Asked)[0].written.len(), 3);
    // 한 글자만 바뀌어도 진하게 칠할 것은 그 수의 전체다. 되돌리는 범위는 그대로다.
    let edit = json!([rewrite("s1/p1", "예산은 5억 원이다")]);
    let mut session = changed(with(&["예산은 3억 원이다", "끝"]), &edit, Way::Asked);
    let mark = &marks(&mut session, Way::Asked)[0];
    assert_eq!((mark.written.len(), mark.words.len()), (1, 1));
    assert!(mark.words[0].width > mark.written[0].width * 2.5, "{mark:#?}");
    assert_eq!(
        one("값이 매우 큰 편이다", "값이 큰 편이다"),
        [own("값이 ", "매우", "", " 큰 편이다")]
    );
}

#[test]
fn 앞뒤의_글은_낱말의_가운데에서_자르지_않는다() {
    let around = |before: &str, after: &str| {
        let text = |own: &str| format!("{before}{own}{after}");
        let mut session = changed(
            with(&[&text("가"), "끝"]),
            &json!([rewrite("s1/p1", &text("나"))]),
            Way::Asked,
        );
        let own = spots(&mut session, Way::Asked)[0].changes[0].clone();
        (own.head, own.tail)
    };
    assert_eq!(around("예산은 ", " 원이다"), ("예산은 ".into(), " 원이다".into()));
    let (head, tail) = around(
        "우리 기관은 이용자가 크게 늘어 야간에도 문을 열기로 정하고 올해의 예산은 모두 ",
        " 원으로 하되 남는 돈은 다음 해의 준비와 점검에 쓰고 까닭을 적어 보고한다",
    );
    assert_eq!(head, "…야간에도 문을 열기로 정하고 올해의 예산은 모두 ");
    assert_eq!(tail, " 원으로 하되 남는 돈은 다음 해의 준비와 점검에…");
}

#[test]
fn 글이_없는_표를_넣고_지우면_갈래로_말한다() {
    let create = json!([{ "do": "table.create", "with": { "at": "s1/p1@1", "rows": 1, "columns": 2 } }]);
    let mut session = changed(with(&["앞", "뒤"]), &create, Way::Asked);
    let own = &spots(&mut session, Way::Asked)[0];
    assert_eq!(
        (own.change_count, &own.added_objects[..], &own.gone_objects[..]),
        (0, &["table"][..], &[][..])
    );
    // 견줄 때는 표가 있던 문단이 없어지고 빈 문단이 생긴 것이다.
    let delete = json!([{ "do": "object.delete", "with": { "object": "s1/p2/t1" } }]);
    for way in [Way::Asked, Way::Compared] {
        let mut session = changed(table(&[&["", ""]])(), &delete, way);
        let gone: Vec<_> = spots(&mut session, way)
            .into_iter()
            .flat_map(|own| own.gone_objects)
            .collect();
        assert_eq!(gone, ["table"]);
    }
}

/// 두 문단을 하나로 줄여 쓰거나, 고치며 둘로 나눈 것은 한 곳이다. 갈라 두면 빠진 문단은 할 말이 없는 곳이 되고, 그것만 되돌리면 같은 글이 두 번 있다.
#[test]
fn a_paragraph_whose_text_went_to_a_neighbour_is_one_spot_with_it() {
    let long = "올해 이용자는 12만 명으로 늘었다. 그래서 야간 운영을 확대한다.";
    let next = "주민 의견을 모아 프로그램을 다시 짠다.";
    let gone = |at: &str| json!({ "do": "para.delete", "with": { "from": at, "to": at } });
    let joined = "올해 이용자가 늘어 야간 운영을 확대하고 주민 의견을 모아 프로그램을 짠다.";
    let split = json!({ "do": "text.insert", "with": { "at": "s1/p2@20", "text": "\n" } });
    let cases = [
        // 뒤의 문단을 앞으로
        (
            json!([rewrite("s1/p2", joined), gone("s1/p3")]),
            vec!["1. 배경", joined, "2. 일정"],
        ),
        // 앞의 문단을 뒤로
        (
            json!([rewrite("s1/p3", joined), gone("s1/p2")]),
            vec!["1. 배경", joined, "2. 일정"],
        ),
        // 앞을 고치며 나누기
        (
            json!([split, { "do": "text.replace", "with": { "find": { "text": "이용자는" }, "replace": "이용객은" } }]),
            vec![
                "1. 배경",
                "올해 이용객은 12만 명으로 늘었다.",
                " 그래서 야간 운영을 확대한다.",
                next,
                "2. 일정",
            ],
        ),
    ];
    for way in WAYS {
        // 지난 때와 견주는 길은 이은 글과 옛 문단을 짝짓지 않는다. 옛 두 문단과 새 문단을 통째로 보인다.
        for (own, wanted) in &cases[if way == Way::Asked { 0 } else { 2 }..] {
            let mut session = changed(with(&["1. 배경", long, next, "2. 일정"]), own, way);
            assert_eq!(texts(&session), *wanted, "{own}");
            let found = spots(&mut session, way);
            assert_eq!(found.len(), 1, "{way:?} {own}\n{found:#?}");
            assert!(found[0].change_count > 0 && found[0].ids.len() == 2);
            // 손대지 않은 문단에는 표시가 없다.
            for mark in marks(&mut session, way) {
                assert!(
                    mark.lines.is_empty() && !mark.rows.is_empty(),
                    "{way:?} {own}\n{mark:#?}"
                );
            }
            match way {
                Way::Asked => drop(session.revert(&found[0].ids).unwrap()),
                Way::Compared => drop(session.revert_compared(&found[0].ids).unwrap()),
            }
            assert_eq!(texts(&session), ["1. 배경", long, next, "2. 일정"], "{way:?} {own}");
        }
    }
}

/// 글을 주고받지 않은 것은 옆에서 잇거나 나누어도 저마다 한 곳이다. 한 문단의 글이 양쪽 이웃에 갔으면 셋이 한 곳이다.
#[test]
fn only_paragraphs_that_exchanged_text_become_one_spot() {
    let gone = |at: &str| json!({ "do": "para.delete", "with": { "from": at, "to": at } });
    let count = |own: &[&str], op: Value| {
        let mut session = changed(with(own), &op, Way::Asked);
        let found = spots(&mut session, Way::Asked);
        let ids: Vec<usize> = found.iter().map(|own| own.ids.len()).collect();
        (ids, pairs(&found))
    };
    let own = [
        "야간 운영을 확대한다",
        "주차장 공사는 내년으로 미룬다",
        "행사는 봄에 열고 여름에는 쉰다",
        "끝",
    ];
    // 첫 문단의 끝을 고치고, 둘째를 없애고, 셋째를 고치며 나눈다.
    let split = json!([
        rewrite("s1/p1", "야간 운영을 검토한다"),
        { "do": "text.insert", "with": { "at": "s1/p3@7", "text": "\n" } },
        { "do": "text.replace", "with": { "find": { "text": "여름에는" }, "replace": "여름은" } },
        gone("s1/p2"),
    ]);
    let (ids, all) = count(&own, split);
    assert_eq!(ids, [1, 1, 2], "{all:?}");
    assert_eq!(
        all[..2],
        told(&[("확대한다", "검토한다"), ("주차장 공사는 내년으로 미룬다", "")])
    );
    // 잇는 옆에서 빈 문단을 없앤다.
    let own = ["하나를 먼저 한다", "둘을 다음에 한다", "셋은 그대로 둔다", "", "끝"];
    let blank = json!([
        rewrite("s1/p1", "하나를 먼저 하고 둘을 다음에 한다"),
        rewrite("s1/p3", "셋은 그대로 놓는다"),
        gone("s1/p4"),
        gone("s1/p2"),
    ]);
    let (ids, all) = count(&own, blank);
    assert_eq!(ids, [2, 1, 1], "{all:?}");
    // 가운데 문단의 앞은 앞 문단에, 뒤는 뒤 문단에 넣는다.
    let own = [
        "앞 문단이다",
        "먼저 자료를 모으고 나중에 결과를 나눈다",
        "뒤 문단이다",
        "끝",
    ];
    let halves = json!([
        rewrite("s1/p1", "앞 문단이다 먼저 자료를 모으고"),
        rewrite("s1/p3", "나중에 결과를 나눈다 뒤 문단이다"),
        gone("s1/p2"),
    ]);
    let (ids, all) = count(&own, halves);
    assert_eq!(ids, [3], "{all:?}");
}

/// 구역의 첫 문단에는 용지와 단의 설정이 보이지 않는 글자로 있고, 그 글자의 모양은 글과 다르다. 문서 전체의 크기를 바꿔도 앞의 값을 말한다.
#[test]
fn the_look_before_is_told_even_with_the_first_paragraph() {
    let size = |from: &str, size: &str| json!({ "do": "char.format", "with": { "from": from, "to": "s1/p3", "set": { "size": size } } });
    let first = json!({ "do": "char.format", "with": { "from": "s1/p1", "to": "s1/p3", "set": { "size": "14pt" } } });
    for way in WAYS {
        let mut own = with(&["첫 문단", "둘째 문단", "셋째 문단"]);
        own.run_all(ops(&json!([first])), None).unwrap();
        // 설정 글자는 처음의 모양으로 남아 있어야 이 시험이 뜻이 있다.
        let paragraph = own.document().sections[0].paragraphs[0].clone();
        assert_ne!(paragraph.shape_at(0), paragraph.shape_at(paragraph.text_start()));
        let mut session = changed(again(own), &json!([size("s1/p1", "16pt")]), way);
        let found = spots(&mut session, way);
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].look.as_ref().unwrap().was.char.get("size"),
            Some(&json!("14pt")),
            "{way:?}"
        );
    }
}

/// 두컴 AI는 머리말을 통째로 바꾼다. 바깥 문단의 틀이 바뀐 것이지만, 보일 것은 옛 머리말과 새 머리말이다. 다른 것과 함께 바뀌어도 그렇다.
#[test]
fn a_rewritten_header_shows_both_texts() {
    let header = |text: &str, pages: &str| json!({ "do": "page.header", "with": { "at": "s1/p1", "text": text, "pages": pages } });
    let start = |body: &'static str, all: Vec<Value>| {
        move || {
            let mut session = with(&[body, "끝"]);
            session.run_all(ops(&json!(all)), None).unwrap();
            again(session)
        }
    };
    let one = |body: &'static str| start(body, vec![header("옛 머리말", "every")]);
    let new = header("아주 다른 말", "every");
    let both = [("옛 머리말", "아주 다른 말")];
    check(one("본문"), json!([new]), &both);
    let footer = json!({ "do": "page.footer", "with": { "at": "s1/p1", "text": "꼬리" } });
    check(one("본문"), json!([new, footer]), &both);
    let title = json!({ "do": "text.replace", "with": { "find": { "text": "2025년" }, "replace": "2026년", "from": "s1/p1", "to": "s1/p1" } });
    check(
        one("2025년 계획"),
        json!([title, new]),
        &[("2025년", "2026년"), ("옛 머리말", "아주 다른 말")],
    );
    // 홀수 쪽과 짝수 쪽의 것은 저마다의 옛것과 견준다.
    check(
        start("본문", vec![header("첫 문구", "odd"), header("둘째 문구", "even")]),
        json!([header("둘째 문구", "odd"), header("첫 문구", "even")]),
        &[("첫", "둘째"), ("둘째", "첫")],
    );
}
