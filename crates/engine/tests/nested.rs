//! 표 칸, 글상자, 각주, 캡션 안의 글을 주소로 가리켜 고친다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{Address, CommandError, Outcome, Script, Session};
use serde_json::json;

/// 첫 줄을 합친 2행 2열 표. 마지막 칸에는 글상자가 있고, 표에 캡션이 있다.
const GRID: &str = r#"<hp:t>표</hp:t><hp:tbl rowCnt="2" colCnt="2"><hp:caption><hp:subList><hp:p id="9" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>캡션</hp:t></hp:run></hp:p></hp:subList></hp:caption><hp:tr><hp:tc><hp:subList><hp:p id="10" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>제목</hp:t></hp:run></hp:p></hp:subList><hp:cellAddr colAddr="0" rowAddr="0"/><hp:cellSpan colSpan="2" rowSpan="1"/></hp:tc></hp:tr><hp:tr><hp:tc><hp:subList><hp:p id="11" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>하나</hp:t></hp:run></hp:p><hp:p id="12" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>둘</hp:t></hp:run></hp:p></hp:subList><hp:cellAddr colAddr="0" rowAddr="1"/><hp:cellSpan colSpan="1" rowSpan="1"/></hp:tc><hp:tc><hp:subList><hp:p id="13" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>셋</hp:t><hp:rect><hp:drawText><hp:subList><hp:p id="14" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>상자</hp:t></hp:run></hp:p></hp:subList></hp:drawText></hp:rect></hp:run></hp:p></hp:subList><hp:cellAddr colAddr="1" rowAddr="1"/><hp:cellSpan colSpan="1" rowSpan="1"/></hp:tc></hp:tr></hp:tbl>"#;

const NOTE: &str = r#"<hp:t>주</hp:t><hp:ctrl><hp:footNote><hp:subList><hp:p id="15" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>각주</hp:t></hp:run></hp:p></hp:subList></hp:footNote></hp:ctrl>"#;

/// 표의 높이만큼 다음 문단이 내려가 있다.
fn nested_bytes() -> Vec<u8> {
    hwpx(&[
        ("<hp:t>처음</hp:t>", &[(0, 0)]),
        (GRID, &[(0, 1600)]),
        (NOTE, &[(0, 7000)]),
    ])
}

fn nested() -> Session {
    Session::from_bytes(&nested_bytes(), fonts()).unwrap()
}

fn insert(session: &mut Session, at: &str, text: &str) -> Result<Outcome, CommandError> {
    session.run("text.insert", json!({ "at": at, "text": text }))
}

fn delete(session: &mut Session, from: &str, to: &str) -> Result<Outcome, CommandError> {
    session.run("text.delete", json!({ "from": from, "to": to }))
}

fn every_text(session: &Session) -> Vec<String> {
    let paragraphs = session.document().every_paragraph();
    paragraphs.map(|(_, p)| p.plain_text()).collect()
}

fn section(bytes: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    std::io::read_to_string(zip.by_name("Contents/section0.xml").unwrap()).unwrap()
}

#[test]
fn 컨트롤_안의_주소도_글로_적고_다시_읽으면_같다() {
    for text in [
        "s1/p2/t1/r2c1/p2@1",
        "s1/p2/t1/r2c2/p1/o1/p1",
        "s1/p2/o1/b2/p1",
        "s3/p1/t2/caption/p1@0",
        "s1/p9/n1/p1",
        "s2/p1/m1/b2/p1",
    ] {
        assert_eq!(text.parse::<Address>().unwrap().to_string(), text);
    }
    for wrong in [
        "s1/p2/t1",
        "s1/p2/t1/r2c1",
        "s1/p2/t0/r1c1/p1",
        "s1/p2/t1/r0c1/p1",
        "s1/p2/t1/c1r1/p1",
        "s1/p2/z1/p1",
        "s1/p2/t1/r1c1/r1c1/p1",
        "s1/p2@1/t1/r1c1/p1",
        "s1/p2/t1/r1c1/p1/",
        "s01/p1",
        "s1/p1@01",
    ] {
        let error = wrong.parse::<Address>().unwrap_err().to_string();
        assert!(error.contains("r2c3"), "{wrong}: {error}");
    }
}

#[test]
fn 안쪽_글까지_주소와_함께_차례로_보여_준다() {
    let mut session = nested();
    let part = serde_json::to_value(session.text(None, 100, None).unwrap()).unwrap();
    let rows: Vec<_> = part["paragraphs"].as_array().unwrap().iter().collect();
    let seen: Vec<_> = rows
        .iter()
        .map(|row| {
            let text = row["text"].as_str().unwrap().replace('\u{FFFC}', "");
            (row["at"].as_str().unwrap(), text, row["editable"].as_bool().unwrap())
        })
        .collect();
    let expected = [
        ("s1/p1", "처음", true),
        ("s1/p2", "표", true),
        ("s1/p2/t1/r1c1/p1", "제목", true),
        ("s1/p2/t1/r2c1/p1", "하나", true),
        ("s1/p2/t1/r2c1/p2", "둘", true),
        ("s1/p2/t1/r2c2/p1", "셋", true),
        ("s1/p2/t1/r2c2/p1/o1/p1", "상자", true),
        ("s1/p2/t1/caption/p1", "캡션", true),
        ("s1/p3", "주", true),
        ("s1/p3/n1/p1", "각주", true),
    ];
    assert_eq!(
        seen,
        expected.map(|(at, text, editable)| (at, text.to_owned(), editable))
    );
    // 보여 준 주소는 그대로 이어 읽기와 명령에 쓸 수 있다.
    let from = address("s1/p2/t1/r2c2/p1/o1/p1");
    let rest = session.text(Some(&from), 1, None).unwrap();
    assert_eq!(
        (rest.paragraphs[0].at.clone(), rest.next),
        (from, Some(address("s1/p2/t1/caption/p1")))
    );
    let found = session.text(None, 100, Some("각주")).unwrap();
    assert_eq!(found.paragraphs[0].at, address("s1/p3/n1/p1"));
    let summary = session.summary();
    assert_eq!((summary.paragraphs, summary.characters), (3, 16));
    assert_eq!(summary.objects.get("text_box"), Some(&1));
}

#[test]
fn 칸과_글상자와_각주의_글을_고친다() {
    let mut session = nested();
    for (at, text, changed) in [
        // 합친 칸은 덮는 자리 어디로 불러도 되고, 결과는 대표 자리로 알린다.
        ("s1/p2/t1/r1c2/p1", "!", "s1/p2/t1/r1c1/p1"),
        ("s1/p2/t1/r2c1/p2@0", "@", "s1/p2/t1/r2c1/p2"),
        ("s1/p2/t1/r2c2/p1@0", "#", "s1/p2/t1/r2c2/p1"),
        ("s1/p2/t1/r2c2/p1/o1/p1", "$", "s1/p2/t1/r2c2/p1/o1/p1"),
        ("s1/p2/t1/caption/p1", "%", "s1/p2/t1/caption/p1"),
        ("s1/p3/n1/p1", "^", "s1/p3/n1/p1"),
    ] {
        assert_eq!(
            insert(&mut session, at, text).unwrap().changed,
            [address(changed)],
            "{at}"
        );
    }
    let expected = [
        "처음", "표", "제목!", "하나", "@둘", "#셋", "상자$", "캡션%", "주", "각주^",
    ];
    assert_eq!(every_text(&session), expected);
    (0..6).for_each(|_| assert!(session.undo()));
    assert!(!session.is_modified());
}

/// 차트는 새 형식과 옛 형식이 갈래로 함께 적혀 있고, 캡션도 갈래마다 되풀이된다. 문서의 글은 지금의 한글이 고르는 첫 갈래의 것이고, 다른 갈래는 파일에 그대로 남는다.
#[test]
fn 차트는_그림으로_세고_캡션은_첫_갈래의_것을_부른다() {
    let caption = |text: &str| {
        format!(
            r#"<hp:caption><hp:subList><hp:p id="9" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>{text}</hp:t></hp:run></hp:p></hp:subList></hp:caption>"#
        )
    };
    let chart = format!(
        r#"<hp:switch><hp:case hp:required-namespace="x"><hp:chart id="1">{}</hp:chart></hp:case><hp:default><hp:ole id="1">{}</hp:ole></hp:default></hp:switch>"#,
        caption("새"),
        caption("옛")
    );
    let mut session = Session::from_bytes(&hwpx(&[(&chart, &[(0, 0)])]), fonts()).unwrap();
    assert_eq!(session.summary().objects.get("embedded"), Some(&1));
    let at = "s1/p1/o1/caption/p1";
    assert_eq!(insert(&mut session, at, "!").unwrap().changed, [address(at)]);
    assert_eq!(every_text(&session), ["", "새!"]);
    assert!(insert(&mut session, "s1/p1/o1/b2/p1", "!").is_err());
    let (saved, _) = session.to_bytes().unwrap();
    let written = section(&saved);
    assert!(written.contains("새!") && written.contains("옛"), "{written}");
    assert_eq!(every_text(&Session::from_bytes(&saved, fonts()).unwrap()), ["", "새!"]);
}

#[test]
fn 칸_안에서_문단을_나누고_잇는다() {
    let mut session = nested();
    let outcome = insert(&mut session, "s1/p2/t1/r2c1/p1@1", "\n").unwrap();
    assert_eq!(outcome.caret, address("s1/p2/t1/r2c1/p2@0"));
    assert_eq!(every_text(&session)[2..7], ["제목", "하", "나", "둘", "셋"]);
    let outcome = delete(&mut session, "s1/p2/t1/r2c1/p1", "s1/p2/t1/r2c1/p3@0").unwrap();
    assert_eq!(outcome.caret, address("s1/p2/t1/r2c1/p1@0"));
    assert_eq!(every_text(&session)[2..5], ["제목", "둘", "셋"]);
}

#[test]
fn 틀린_칸_주소와_칸을_넘는_지우기는_이유를_말한다() {
    let mut session = nested();
    let before = session.document().clone();
    for (at, expected) in [
        ("s1/p1/t1/r1c1/p1", "표 0개"),
        ("s1/p2/t2/r1c1/p1", "표 1개"),
        ("s1/p2/t1/r3c1/p1", "2행 2열"),
        ("s1/p2/t1/p1", "2행 2열"),
        ("s1/p2/t1/r2c1/p3", "문단은 2개"),
        ("s1/p3/n1/caption/p1", "캡션"),
        ("s1/p3/n1/r1c1/p1", "표가 아니다"),
        ("s1/p3/n1/b2/p1", "1개"),
        ("s1/p2/t1/r2c2/p1/o1/b2/p1", "1개"),
        ("s1/p2/t1/r2c1/p1@9", "2글자까지"),
    ] {
        let error = insert(&mut session, at, "a").unwrap_err().to_string();
        assert!(
            error.contains(at) && error.contains(expected),
            "`{expected}`가 없다: {error}"
        );
    }
    let across = delete(&mut session, "s1/p2/t1/r2c1/p1", "s1/p2/t1/r2c2/p1")
        .unwrap_err()
        .to_string();
    assert!(across.contains("칸"), "{across}");
    // 칸 안의 글상자를 글과 함께 지우라고 하면, 말없이 남기지도 지우지도 않는다.
    let object = delete(&mut session, "s1/p2/t1/r2c2/p1", "s1/p2/t1/r2c2/p1")
        .unwrap_err()
        .to_string();
    assert!(object.contains("개체"), "{object}");
    delete(&mut session, "s1/p2/t1/r2c2/p1@0", "s1/p2/t1/r2c2/p1@1").unwrap();
    assert!(session.undo());
    assert_eq!(*session.document(), before);
}

#[test]
fn 스크립트의_칸_주소는_앞_명령이_옮긴_표를_따라간다() {
    let mut session = nested();
    let ops = json!([
        { "do": "text.insert", "with": { "at": "s1/p1", "text": "\n새 문단" } },
        { "do": "text.insert", "with": { "at": "s1/p2/t1/r2c1/p1", "text": "\n사이" } },
        { "do": "text.insert", "with": { "at": "s1/p2/t1/r2c1/p2", "text": "!" } },
    ]);
    let script: Script = serde_json::from_value(json!({ "rev": session.revision(), "ops": ops })).unwrap();
    let outcome = session.run_script(script).unwrap();
    let expected = [
        "s1/p1",
        "s1/p2",
        "s1/p3/t1/r2c1/p1",
        "s1/p3/t1/r2c1/p2",
        "s1/p3/t1/r2c1/p3",
    ];
    assert_eq!(outcome.changed, expected.map(address));
    assert_eq!(every_text(&session)[4..8], ["하나", "사이", "둘!", "셋"]);
    // 쪽수에는 커진 표가 들어 있으므로, 모르는 것은 한컴 편집기의 쪽 나눔뿐이다.
    assert!(
        matches!(&outcome.unknown[..], [note] if note.contains("한컴")),
        "{:?}",
        outcome.unknown
    );
}

/// 표가 든 문단은 그대로이므로 그 줄(표의 높이)과 뒤 문단의 자리가 남아야 한다.
#[test]
fn 칸을_고쳐_저장하면_그_칸의_글만_바뀐다() {
    let mut session = nested();
    let pages = session.pages().iter().len();
    insert(&mut session, "s1/p2/t1/r2c1/p1", "!").unwrap();
    assert_eq!(session.pages().iter().len(), pages);
    let (saved, report) = session.to_bytes().unwrap();
    assert_eq!(report.lost, Vec::<String>::new());
    assert_eq!(section(&saved), section(&nested_bytes()).replace("하나", "하나!"));
    let folder = tempfile::tempdir().unwrap();
    session.save_as(&folder.path().join("칸.hwpx"), false, false).unwrap();
}

/// 글을 지워도 각주는 남는다. 남은 각주를 가리키던 주소는 옮겨 간 자리에서도 그 각주다.
#[test]
fn 지운_글_사이에_남은_각주는_뒤_명령이_고칠_수_있다() {
    let note =
        |body: &str| NOTE.replace("각주", body).replace("<hp:t>주</hp:t>", "<hp:t>앞</hp:t>") + "<hp:t>뒤</hp:t>";
    let (one, two) = (note("하나"), note("둘"));
    let bytes = hwpx(&[
        ("<hp:t>처음</hp:t>", &[]),
        (&one, &[]),
        (&two, &[]),
        ("<hp:t>끝</hp:t>", &[]),
    ]);
    let run = |ops: serde_json::Value| {
        let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
        let script = json!({ "rev": session.revision(), "ops": ops });
        let outcome = session.run_script(serde_json::from_value(script).unwrap());
        let changed = outcome.map(|outcome| outcome.changed.iter().map(ToString::to_string).collect::<Vec<_>>());
        (changed.unwrap(), every_text(&session))
    };
    let op = |name: &str, with: serde_json::Value| json!({ "do": name, "with": with });
    let within = op("text.delete", json!({ "from": "s1/p2", "to": "s1/p2" }));
    let edit = op("text.insert", json!({ "at": "s1/p2/n1/p1", "text": "!" }));
    let expected = (
        vec!["s1/p2".to_owned(), "s1/p2/n1/p1".to_owned()],
        ["처음", "", "하나!", "앞뒤", "둘", "끝"].map(str::to_owned).to_vec(),
    );
    assert_eq!(run(json!([within, edit])), expected);
    assert_eq!(
        run(json!([edit, within])),
        expected,
        "먼저 고친 각주도 바뀐 것으로 알린다"
    );

    let across = op("text.delete", json!({ "from": "s1/p2@1", "to": "s1/p4@0" }));
    let edit = op("text.insert", json!({ "at": "s1/p3/n1/p1", "text": "!" }));
    let (changed, texts) = run(json!([across, edit]));
    assert_eq!(texts, ["처음", "앞끝", "하나", "둘!"]);
    assert_eq!(changed, ["s1/p2", "s1/p2/n2/p1"]);
}

/// 칸이 아닌 글이 표 안에 먼저 있으면 칸의 순번과 글의 순번이 어긋난다. 그런 표는 순번으로만 부른다.
#[test]
fn 칸과_글의_짝이_맞지_않는_표는_자리로_부르지_않는다() {
    let extra = r#"<hp:extra><hp:subList><hp:p id="8" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>기타</hp:t></hp:run></hp:p></hp:subList></hp:extra><hp:tr>"#;
    let odd = GRID.replacen("<hp:tr>", extra, 1);
    let mut session = Session::from_bytes(&hwpx(&[(&odd, &[])]), fonts()).unwrap();
    let error = insert(&mut session, "s1/p1/t1/r1c1/p1", "!").unwrap_err().to_string();
    assert!(error.contains("b1에서 b5"), "{error}");
    insert(&mut session, "s1/p1/t1/b2/p1", "!").unwrap();
    assert_eq!(every_text(&session)[1..3], ["기타", "제목!"]);
}
