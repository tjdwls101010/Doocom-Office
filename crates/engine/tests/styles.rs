//! 스타일을 고치면 그 모양을 쓰는 문단만 바뀐다.
//!
//! 저장된 줄은 우리가 나누면 나올 수 없는 자리(앞 문단에 바로 붙지 않고 300씩 띄운 것)에 적어 둔다. 그래서 줄의 자리만 보아도 저장된 줄을 썼는지 다시 나눴는지 안다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::Session;
use doocom_geom::unit::HwpUnit;
use doocom_model::position::ParagraphPath;
use serde_json::json;
use std::sync::Arc;

/// "바탕글"(0), "제목"(1). 문단 모양 1은 왼쪽 여백을 글자 수 단위로 적었다.
const HEAD: &str = r##"<hh:refList><hh:charProperties itemCnt="2"><hh:charPr id="0" height="1000"/><hh:charPr id="1" height="1000" textColor="#FF0000"/></hh:charProperties><hh:paraProperties itemCnt="2"><hh:paraPr id="0"><hh:align horizontal="LEFT"/><hh:breakSetting breakNonLatinWord="KEEP_WORD"/><hh:lineSpacing type="PERCENT" value="160"/></hh:paraPr><hh:paraPr id="1"><hh:align horizontal="LEFT"/><hh:breakSetting breakNonLatinWord="KEEP_WORD"/><hh:margin><hc:left value="401" unit="HWPUNIT"/></hh:margin><hh:lineSpacing type="PERCENT" value="160"/></hh:paraPr></hh:paraProperties><hh:styles itemCnt="2"><hh:style id="0" type="PARA" name="바탕글" engName="Normal" paraPrIDRef="0" charPrIDRef="0" nextStyleIDRef="0" langID="1042" lockForm="0"/><hh:style id="1" type="PARA" name="제목" engName="Title" paraPrIDRef="0" charPrIDRef="0" nextStyleIDRef="0" langID="1042" lockForm="0"/></hh:styles></hh:refList>"##;

const FIFTEEN: &str = "가나다라마바사아자차카타파하거";

/// (글자 모양, 글)이 이어진 것
type Runs<'a> = &'a [(u32, &'a str)];

/// 문단마다 (문단 모양, 스타일, 글)
fn document(paragraphs: &[(u32, u32, Runs<'_>)]) -> Session {
    let mut top = 0;
    let bodies: Vec<String> = paragraphs
        .iter()
        .map(|(para, style, runs)| {
            let runs: String = runs
                .iter()
                .map(|(shape, text)| format!(r#"<hp:run charPrIDRef="{shape}"><hp:t>{text}</hp:t></hp:run>"#))
                .collect();
            format!("{para}|{style}|{runs}")
        })
        .collect();
    let lines: Vec<Vec<(usize, i32)>> = paragraphs
        .iter()
        .enumerate()
        .map(|(index, (_, _, runs))| {
            // 구역 설정이 있는 첫 문단은 글이 8칸 밀려 있다.
            let shift = if index == 0 { 8 } else { 0 };
            let length: usize = runs.iter().map(|(_, text)| text.chars().count()).sum();
            let starts: Vec<usize> = (0..length).step_by(10).collect();
            let own = starts
                .iter()
                .map(|at| {
                    let start = if *at == 0 { 0 } else { at + shift };
                    let line = (start, top);
                    top += 1600;
                    line
                })
                .collect();
            top += 300;
            own
        })
        .collect();
    let given: Vec<(&str, &[(usize, i32)])> = lines.iter().map(|lines| ("@", &lines[..])).collect();
    let mut left = bodies.iter();
    let bytes = package(
        HEAD,
        &hwpx_section(&given, |section| {
            let mut out = String::new();
            for piece in section.split_inclusive("</hp:p>") {
                if !piece.contains("<hp:p ") {
                    out += piece;
                    continue;
                }
                let mut body = left.next().unwrap().splitn(3, '|');
                let (para, style, runs) = (body.next().unwrap(), body.next().unwrap(), body.next().unwrap());
                out += &piece
                    .replace(r#"paraPrIDRef="0""#, &format!(r#"paraPrIDRef="{para}""#))
                    .replace(r#"styleIDRef="0""#, &format!(r#"styleIDRef="{style}""#))
                    .replace("@</hp:run>", &format!("</hp:run>{runs}"));
            }
            out
        }),
    );
    Session::from_bytes(&bytes, fonts()).unwrap()
}

/// 문단마다 줄들의 (시작, 자리)
fn lines(session: &mut Session, paragraph: usize) -> Vec<(usize, i32)> {
    let path = ParagraphPath::body(0, paragraph);
    let pages = session.pages().clone();
    let lines = pages.iter().flat_map(|page| page.lines().to_vec());
    lines
        .filter(|line| line.path == path)
        .map(|line| (line.line.start, line.line.top.0))
        .collect()
}

fn size_at(session: &Session, paragraph: usize, at: usize) -> HwpUnit {
    let paragraph = session
        .document()
        .paragraph(&ParagraphPath::body(0, paragraph))
        .unwrap();
    session
        .document()
        .styles
        .char_shape(paragraph.shape_at(at))
        .unwrap()
        .size
}

#[test]
fn 스타일을_고치면_그_스타일의_문단만_다시_나누고_되돌리면_저장된_줄이_돌아온다() {
    let mut session = document(&[
        (0, 0, &[(0, "가나다")]),
        (0, 1, &[(0, FIFTEEN)]),
        (0, 0, &[(0, FIFTEEN)]),
    ]);
    let before: Vec<_> = (0..3).map(|at| lines(&mut session, at)).collect();
    assert_eq!(
        before,
        [vec![(0, 0)], vec![(0, 1900), (10, 3500)], vec![(0, 5400), (10, 7000)]]
    );
    let opened = session.document().clone();

    // 20pt면 한 줄에 다섯 자다.
    let outcome = session
        .run("style.edit", json!({ "style": "제목", "char": { "size": "20pt" } }))
        .unwrap();
    assert_eq!(outcome.changed, [address("s1/p2")]);
    let starts: Vec<usize> = lines(&mut session, 1).iter().map(|line| line.0).collect();
    assert_eq!(starts, [0, 5, 10]);
    assert_eq!(size_at(&session, 1, 0), HwpUnit(2000));
    let now = session.document();
    for same in [0, 2] {
        let path = ParagraphPath::body(0, same);
        assert!(
            Arc::ptr_eq(now.paragraph(&path).unwrap(), opened.paragraph(&path).unwrap()),
            "{same}"
        );
    }
    assert_eq!(lines(&mut session, 0), before[0]);
    let kept: Vec<usize> = lines(&mut session, 2).iter().map(|line| line.0).collect();
    assert_eq!(kept, [0, 10]);

    session.undo();
    assert!(*session.document() == opened);
    let after: Vec<_> = (0..3).map(|at| lines(&mut session, at)).collect();
    assert_eq!(after, before);
    session.redo();
    assert_eq!(size_at(&session, 1, 0), HwpUnit(2000));
}

#[test]
fn 문단에서_직접_바꾼_모양은_스타일을_고쳐도_남는다() {
    // 가운데 두 글자만 빨강이다.
    let mut session = document(&[(0, 1, &[(0, "가"), (1, "나다"), (0, "라")])]);
    session
        .run(
            "style.edit",
            json!({ "style": "제목", "char": { "size": "12pt", "color": "#0000FF" } }),
        )
        .unwrap();
    let paragraph = session
        .document()
        .paragraph(&ParagraphPath::body(0, 0))
        .unwrap()
        .clone();
    let shape = |at| session.document().styles.char_shape(paragraph.shape_at(at)).unwrap();
    // 0번 자리는 구역 설정이다.
    let seen: Vec<_> = (1..5)
        .map(|at| (shape(at).size.0, shape(at).color.red, shape(at).color.blue))
        .collect();
    assert_eq!(seen, [(1200, 0, 255), (1200, 255, 0), (1200, 255, 0), (1200, 0, 255)]);
}

#[test]
fn 바탕글의_글자_크기가_바뀌면_글자_수로_잰_여백을_쓰는_문단도_다시_나눈다() {
    // 두 번째 문단은 "제목"이고 왼쪽 여백이 2글자(바탕글 10pt면 10pt)다. 저장된 줄은 여백을 무시하고 10자씩이라 쓰였는지 드러난다.
    let mut session = document(&[
        (0, 0, &[(0, "가나다")]),
        (1, 1, &[(0, FIFTEEN)]),
        (0, 1, &[(0, FIFTEEN)]),
    ]);
    let starts = |session: &mut Session, at| -> Vec<usize> { lines(session, at).iter().map(|line| line.0).collect() };
    assert_eq!(starts(&mut session, 1), [0, 10]);
    session
        .run("style.edit", json!({ "style": "바탕글", "char": { "size": "20pt" } }))
        .unwrap();
    // 여백이 20pt가 되어 10pt 글자 여덟 자가 들어간다. 여백이 없는 셋째 문단은 저장된 줄 그대로다.
    assert_eq!(starts(&mut session, 1), [0, 8]);
    assert_eq!(starts(&mut session, 2), [0, 10]);
    session.undo();
    assert_eq!(starts(&mut session, 1), [0, 10]);
}

#[test]
fn 지금_모양으로_스타일을_고치면_글머리표와_번호도_쓰던_문단에_옮겨진다() {
    use doocom_model::style::Heading;

    let heading_of = |session: &Session, paragraph: usize| {
        let own = session
            .document()
            .paragraph(&ParagraphPath::body(0, paragraph))
            .unwrap();
        session.document().styles.para_shape(own.para_shape).unwrap().heading
    };

    // 셋 모두 "바탕글" 스타일이다. 1번에는 글머리표, 3번에는 따로 문단 번호를 붙인다.
    let mut session = document(&[(0, 0, &[(0, "하나")]), (0, 0, &[(0, "둘")]), (0, 0, &[(0, "셋")])]);
    session
        .run(
            "list.bullet",
            json!({ "from": "s1/p1", "to": "s1/p1", "character": "■" }),
        )
        .unwrap();
    session
        .run("list.number", json!({ "from": "s1/p3", "to": "s1/p3" }))
        .unwrap();
    let bullet = heading_of(&session, 0);
    let custom_number = heading_of(&session, 2);
    assert!(matches!(bullet, Heading::Bullet { .. }));
    assert!(matches!(custom_number, Heading::Number { .. }));

    // 1번 문단의 지금 모양으로 "바탕글"을 고치면 2번에도 글머리표가 옮겨지고, 따로 바꾼 3번은 남는다.
    session
        .run("style.edit", json!({ "style": "바탕글", "like": "s1/p1" }))
        .unwrap();
    assert_eq!(heading_of(&session, 1), bullet);
    assert_eq!(heading_of(&session, 2), custom_number);

    // 글머리표를 없앤 1번 문단으로 다시 고치면 2번도 없어지고, 따로 바꾼 3번은 여전히 남는다.
    session
        .run("list.remove", json!({ "from": "s1/p1", "to": "s1/p1" }))
        .unwrap();
    session
        .run("style.edit", json!({ "style": "바탕글", "like": "s1/p1" }))
        .unwrap();
    assert_eq!(heading_of(&session, 1), Heading::None);
    assert_eq!(heading_of(&session, 2), custom_number);

    // 번호 목록으로 고쳐도 2번에 옮겨진다.
    session
        .run("list.number", json!({ "from": "s1/p1", "to": "s1/p1" }))
        .unwrap();
    let style_number = heading_of(&session, 0);
    session
        .run("style.edit", json!({ "style": "바탕글", "like": "s1/p1" }))
        .unwrap();
    assert_eq!(heading_of(&session, 1), style_number);
    assert_eq!(heading_of(&session, 2), custom_number);
}
