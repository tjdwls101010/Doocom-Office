//! 새 문서와, 텍스트·Markdown 내보내기

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{FileFormat, Session};
use serde_json::{Value, json};

fn run(session: &mut Session, id: &str, params: Value) {
    session
        .run(id, params.clone())
        .unwrap_or_else(|error| panic!("{id} {params}: {error}"));
}

#[test]
fn 새_문서를_고쳐_두_형식으로_저장하고_다시_연다() {
    for (format, extension) in [(FileFormat::Hwpx, "hwpx"), (FileFormat::Hwp, "hwp")] {
        let mut session = Session::new(format, fonts());
        assert!(!session.is_modified() && session.pages().iter().len() == 1);
        assert_eq!(rules::broken(session.document()), Default::default());
        let names: Vec<_> = session
            .document()
            .styles
            .named
            .iter()
            .map(|own| own.name.clone())
            .collect();
        assert_eq!(
            (names.len(), &names[0][..], &names[12][..], &names[21][..]),
            (22, "바탕글", "쪽 번호", "캡션")
        );
        run(
            &mut session,
            "text.insert",
            json!({ "at": "s1/p1", "text": "제목\n본문" }),
        );
        run(
            &mut session,
            "style.apply",
            json!({ "from": "s1/p1", "to": "s1/p1", "style": "개요 1" }),
        );
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(format!("새 문서.{extension}"));
        let report = session.save_as(&path, false, false).unwrap();
        assert_eq!(report.lost, Vec::<String>::new());
        assert!(!session.is_modified() && !session.revision().is_empty());
        let mut again = Session::open(&path, None, fonts()).unwrap();
        assert_eq!(
            (texts(&again), again.format()),
            (vec!["제목".to_owned(), "본문".into()], format)
        );
        let style = |session: &Session| session.formats(&address("s1/p1"), &address("s1/p1")).unwrap();
        assert_eq!(style(&again).style.as_deref(), Some("개요 1"));
        assert_eq!(style(&again).list, style(&session).list);
        // 저장한 뒤에 이어 고쳐 다시 저장할 수 있다.
        run(&mut session, "text.insert", json!({ "at": "s1/p2", "text": "!" }));
        session.save(false).unwrap();
        assert_eq!(texts(&Session::open(&path, None, fonts()).unwrap())[1], "본문!");
        assert_eq!(again.pages().iter().len(), 1);
    }
}

#[test]
fn 텍스트는_표를_탭으로_나누고_각주를_뒤에_모은다() {
    let own = workshop().to_text();
    let expected = "가나다라마\n바사 아자차\n1. 카타 파하\n이름\t\t비고\n성진\t서울\t\n\t부산\t없음\n표 이름\n그림상자\n상자\n주석1)뒤\n끝\n1) 각주\n";
    assert_eq!(own.text, expected);
    assert_eq!(own.left_out, ["그림 1개", "글상자의 틀 1개"]);
}

#[test]
fn 마크다운은_제목과_목록과_표와_강조를_옮긴다() {
    let mut session = Session::new(FileFormat::Hwpx, fonts());
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p1", "text": "사업 개요\n굵은 말과 *별*\n하나\n둘\n점\n# 샵\n1. 숫자\n표" }),
    );
    run(
        &mut session,
        "style.apply",
        json!({ "from": "s1/p1", "to": "s1/p1", "style": "개요 2" }),
    );
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p2@2", "to": "s1/p2@5", "set": { "bold": true } }),
    );
    run(&mut session, "list.number", json!({ "from": "s1/p3", "to": "s1/p4" }));
    run(
        &mut session,
        "list.level",
        json!({ "from": "s1/p4", "to": "s1/p4", "by": 1 }),
    );
    run(&mut session, "list.bullet", json!({ "from": "s1/p5", "to": "s1/p5" }));
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p8", "rows": 2, "columns": 2, "text": [["가|나", "다\n라"], ["마"]] }),
    );
    run(
        &mut session,
        "note.insert",
        json!({ "at": "s1/p6", "kind": "footnote", "text": "주석" }),
    );
    let expected = [
        "## 가. 사업 개요",
        // 굵게 한 것은 " 말과"이고, 표시는 빈칸의 안쪽에 놓인다.
        "굵은 **말과** \\*별\\*",
        "1. 하나\n   1. 둘\n- 점",
        "\\# 샵[^1]",
        "1\\. 숫자",
        "표",
        "| 가\\|나 | 다<br>라 |\n| --- | --- |\n| 마 |  |",
        "[^1]: 주석",
    ];
    assert_eq!(session.to_markdown().text, expected.join("\n\n") + "\n");
}

/// 깨진 문서는 칸 하나로 65535×65535라고 적을 수 있다. 적힌 대로 자리를 잡으면 100GB가 넘는다.
#[test]
fn 칸보다_훨씬_큰_표를_적힌_대로_내보내지_않는다() {
    let cell = r#"<hp:tr><hp:tc><hp:subList><hp:p id="1" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>칸</hp:t></hp:run></hp:p></hp:subList><hp:cellAddr colAddr="0" rowAddr="0"/><hp:cellSpan colSpan="1" rowSpan="1"/></hp:tc></hp:tr>"#;
    let table = format!(r#"<hp:tbl rowCnt="4000" colCnt="4000">{cell}</hp:tbl>"#);
    let session = Session::from_bytes(&hwpx(&[(&table, &[(0, 0)])]), fonts()).unwrap();
    for own in [session.to_text(), session.to_markdown()] {
        assert!(
            own.text.contains('칸') && own.text.len() < 9 << 20,
            "{}",
            own.text.len()
        );
        assert_eq!(own.left_out, ["너무 큰 표의 뒷줄 1개"]);
    }
}

/// 기대값은 CommonMark 0.31의 강조 규칙으로 읽었을 때 글자마다의 굵기와 기울임이 문서와 같은 글이다.
#[test]
fn 이웃한_강조는_겹치는_표시만_잇는다() {
    // 두 글자마다 켤 것과 기대하는 글
    for (looks, expected) in [
        (["bi", "bi"], "***가나다라***"),
        (["b", "b"], "**가나다라**"),
        (["i", "i"], "*가나다라*"),
        (["bi", "b"], "***가나*다라**"),
        (["b", "bi"], "**가나*다라***"),
        (["bi", "i"], "***가나**다라*"),
        (["i", "bi"], "*가나**다라***"),
        (["s", "s"], "~~가나다라~~"),
        (["bs", "bs"], "**~~가나다라~~**"),
        (["b", ""], "**가나**다라"),
    ] {
        let mut session = Session::new(FileFormat::Hwpx, fonts());
        run(
            &mut session,
            "text.insert",
            json!({ "at": "s1/p1", "text": "\n가나다라" }),
        );
        for (look, from) in looks.iter().zip([0, 2]) {
            let mut set = json!({ "color": if from == 0 { "#FF0000" } else { "#0000FF" } });
            for (mark, key, on) in [
                ('b', "bold", json!(true)),
                ('i', "italic", json!(true)),
                ('s', "strike", json!({ "kind": "solid" })),
            ] {
                if look.contains(mark) {
                    set[key] = on;
                }
            }
            let (from, to) = (format!("s1/p2@{from}"), format!("s1/p2@{}", from + 2));
            run(
                &mut session,
                "char.format",
                json!({ "from": from, "to": to, "set": set }),
            );
        }
        assert_eq!(session.to_markdown().text.trim(), expected, "{looks:?}");
    }
}
