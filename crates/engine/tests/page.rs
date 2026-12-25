//! 편집 용지, 구역, 단, 머리말, 쪽 번호

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::Session;
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    columns::*,
    frame::Align,
    number::*,
    paragraph::*,
    position::{ParagraphPath, Position},
    section_setup::Binding,
};
use serde_json::{Value, json};

fn run(session: &mut Session, id: &str, params: Value) -> doocom_engine::Outcome {
    session
        .run(id, params.clone())
        .unwrap_or_else(|error| panic!("{id} {params}: {error}"))
}

fn settings(session: &Session, section: usize, paragraph: usize) -> Vec<Setting> {
    let own = session
        .document()
        .paragraph(&ParagraphPath::body(section, paragraph))
        .unwrap();
    own.controls().filter_map(|(_, own)| own.setting.clone()).collect()
}

fn page_of(session: &mut Session, section: usize, paragraph: usize) -> usize {
    let path = ParagraphPath::body(section, paragraph);
    let pages = session.pages().clone();
    pages
        .iter()
        .position(|page| page.lines().iter().any(|line| line.path == path))
        .unwrap()
}

#[test]
fn 용지를_넓게_놓으면_너비와_높이가_바뀌고_다시_놓으면_돌아온다() {
    let mut session = workshop();
    run(
        &mut session,
        "page.setup",
        json!({ "at": "s1/p1", "set": { "paper": "a4", "left": "20mm", "binding": "facing" } }),
    );
    let own = |session: &Session| {
        let own = &session.document().sections[0];
        (own.page.width.0, own.page.height.0, own.setup.landscape)
    };
    assert_eq!(own(&session), (59528, 84188, false));
    // 20mm = 20 × 7200 / 25.4
    assert_eq!(session.document().sections[0].page.left, HwpUnit(5669));
    assert_eq!(session.document().sections[0].setup.binding, Binding::Facing);
    run(
        &mut session,
        "page.setup",
        json!({ "at": "s1/p1", "set": { "landscape": true } }),
    );
    assert_eq!(own(&session), (84188, 59528, true));
    run(
        &mut session,
        "page.setup",
        json!({ "at": "s1/p1", "set": { "paper": "b5" } }),
    );
    // B5는 182×257mm이고 넓게 놓여 있다.
    assert_eq!(own(&session), (72850, 51591, true));
    let error = session
        .run("page.setup", json!({ "at": "s1/p1", "set": { "width": "50pt" } }))
        .unwrap_err()
        .to_string();
    assert!(error.contains("너무 작다") && error.contains("50pt"), "{error}");
}

#[test]
fn 쪽과_단을_나누고_없앤다() {
    let mut session = workshop();
    assert_eq!(page_of(&mut session, 0, 1), 0);
    run(&mut session, "page.break", json!({ "at": "s1/p2" }));
    assert_eq!(
        (
            page_of(&mut session, 0, 1),
            session.document().sections[0].paragraphs.len()
        ),
        (1, 7)
    );
    run(&mut session, "page.break", json!({ "at": "s1/p2", "remove": true }));
    assert_eq!(page_of(&mut session, 0, 1), 0);
    // 문단 가운데면 문단도 나뉜다.
    let outcome = run(&mut session, "page.break", json!({ "at": "s1/p2@2" }));
    assert_eq!(
        (outcome.caret, texts(&session)[1..3].to_vec()),
        (address("s1/p3@0"), vec!["바사".to_owned(), " 아자차".into()])
    );
    assert_eq!(page_of(&mut session, 0, 2), 1);
    let error = session
        .run("page.break", json!({ "at": "s1/p5/t1/r2c1/p1" }))
        .unwrap_err()
        .to_string();
    assert!(error.contains("본문"), "{error}");
}

#[test]
fn 구역을_나누면_용지와_단을_물려받고_주소가_따라간다() {
    let mut session = workshop();
    run(
        &mut session,
        "column.format",
        json!({ "at": "s1/p1", "set": { "count": 2, "gap": "5pt", "line": {} } }),
    );
    let (saved, report) = session.to_bytes().unwrap();
    assert!(report.lost.is_empty(), "{:?}", report.lost);
    let saved = Session::from_bytes(&saved, fonts()).unwrap();
    let mut own = settings(&saved, 0, 0).into_iter();
    assert!(own.any(|own| matches!(own, Setting::Columns(own) if own.count == 2)));
    let mut session = workshop();
    let ops = json!([
        { "do": "column.format", "with": { "at": "s1/p1", "set": { "count": 2 } } },
        { "do": "section.split", "with": { "at": "s1/p3" } },
        { "do": "text.insert", "with": { "at": "s1/p4/t1/r2c1/p1", "text": "!" } },
        { "do": "page.setup", "with": { "at": "s1/p7", "set": { "paper": "a5" } } }
    ]);
    let script = json!({ "rev": session.revision(), "ops": ops });
    let outcome = session.run_script(serde_json::from_value(script).unwrap()).unwrap();
    let document = session.document();
    let counts: Vec<usize> = document.sections.iter().map(|own| own.paragraphs.len()).collect();
    assert_eq!(counts, [2, 5]);
    assert!(
        outcome.changed.contains(&address("s2/p2/t1/r2c1/p1")),
        "{:?}",
        outcome.changed
    );
    assert_eq!(
        (document.sections[0].page.width, document.sections[1].page.width),
        (HwpUnit(12000), HwpUnit(41953))
    );
    let first = document.paragraph(&ParagraphPath::body(1, 0)).unwrap();
    let kinds: Vec<ControlKind> = first.controls().map(|(_, own)| own.kind).collect();
    assert_eq!(
        (kinds, first.text_start()),
        (vec![ControlKind::SectionStart, ControlKind::Columns], 2)
    );
    assert!(matches!(&settings(&session, 1, 0)[..], [Setting::Columns(own)] if own.count == 2));
    assert!(first.breaks.section);
    assert_eq!(page_of(&mut session, 1, 0), 1);
}

#[test]
fn 단은_그_문단부터_바뀌고_너비는_비율로_적힌다() {
    let mut session = workshop();
    run(
        &mut session,
        "column.format",
        json!({ "at": "s1/p2", "set": { "count": 2, "widths": [{ "width": "20pt", "gap": "10pt" }, { "width": "70pt" }], "line": { "kind": "dot" } } }),
    );
    assert!(settings(&session, 0, 0).is_empty());
    let own = session.document().paragraph(&ParagraphPath::body(0, 1)).unwrap();
    assert!(own.breaks.columns);
    let [Setting::Columns(columns)] = &settings(&session, 0, 1)[..] else {
        panic!("단 설정이 없다")
    };
    let share = |width, gap| ColumnWidth { width, gap };
    assert_eq!(
        columns.widths,
        ColumnWidths::Each(vec![share(2000, 1000), share(7000, 0)])
    );
    // 같은 문단을 다시 바꾸면 하나만 남는다.
    run(
        &mut session,
        "column.format",
        json!({ "at": "s1/p2", "set": { "count": 3 } }),
    );
    let [Setting::Columns(columns)] = &settings(&session, 0, 1)[..] else {
        panic!("단 설정이 하나가 아니다")
    };
    assert_eq!((columns.count, columns.line.is_some()), (3, true));
    let error = session
        .run(
            "column.format",
            json!({ "at": "s1/p2", "set": { "count": 2, "widths": [] } }),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("2개인데"), "{error}");
}

#[test]
fn 머리말과_쪽_번호와_감추기는_문단에_하나씩이고_글은_그대로다() {
    let mut session = workshop();
    let before = texts(&session);
    let outcome = run(&mut session, "page.header", json!({ "at": "s1/p1", "text": "처음" }));
    assert_eq!(outcome.caret, address("s1/p1/h1/p1@2"));
    run(&mut session, "page.header", json!({ "at": "s1/p1", "text": "보고서" }));
    run(
        &mut session,
        "page.header",
        json!({ "at": "s1/p1", "text": "짝수", "pages": "even" }),
    );
    run(&mut session, "page.footer", json!({ "at": "s1/p1", "text": "아래" }));
    run(
        &mut session,
        "page.number",
        json!({ "at": "s1/p1", "place": { "edge": "top", "align": "outside" }, "number": "roman_small", "dash": false }),
    );
    run(&mut session, "page.number", json!({ "at": "s1/p1" }));
    run(&mut session, "page.hide", json!({ "at": "s1/p1", "header": true }));
    run(
        &mut session,
        "number.restart",
        json!({ "at": "s1/p1", "kind": "page", "number": 5 }),
    );
    let mut edges = vec![];
    let (mut numbers, mut hidden, mut restarts) = (vec![], 0, vec![]);
    for own in settings(&session, 0, 0) {
        match own {
            Setting::HeaderFooter(own) => edges.push((own.edge, own.pages)),
            Setting::PageNumber(own) => numbers.push(own),
            Setting::Hidden(own) => hidden += usize::from(own.header && !own.footer),
            Setting::NewNumber(own) => restarts.push((own.kind, own.number)),
            other => panic!("{other:?}"),
        }
    }
    edges.sort_by_key(|own| format!("{own:?}"));
    assert_eq!(
        edges,
        [
            (PageEdge::Bottom, Pages::Every),
            (PageEdge::Top, Pages::Even),
            (PageEdge::Top, Pages::Every)
        ]
    );
    let place = PageNumberPlace {
        edge: PageEdge::Bottom,
        align: Align::Center,
    };
    assert_eq!(
        numbers,
        [PageNumber {
            place: Some(place),
            number_kind: 0,
            dash: Some('-')
        }]
    );
    assert_eq!((hidden, restarts), (1, vec![(NumberKind::Page, 5)]));
    assert_eq!(texts(&session), before);
    let every: Vec<String> = session
        .document()
        .every_paragraph()
        .map(|(_, own)| own.plain_text())
        .collect();
    assert!(every.contains(&"보고서".to_owned()) && !every.contains(&"처음".to_owned()));
    run(&mut session, "page.hide", json!({ "at": "s1/p1" }));
    assert!(
        !settings(&session, 0, 0)
            .iter()
            .any(|own| matches!(own, Setting::Hidden(_)))
    );
    session.pages();
}

/// 두 줄이 한 쪽에 함께 들어가지 않는 문단에서 외톨이줄을 보호하면, 첫 줄을 데리고 다음 쪽으로 가기를 끝없이 되풀이했다. 무작위 시험이 찾은 차례를 줄인 것이다.
#[test]
fn 두_줄이_한_쪽에_들어가지_않아도_외톨이줄_보호가_끝난다() {
    let mut session = workshop();
    run(&mut session, "table.to_text", json!({ "table": "s1/p4/t1" }));
    run(&mut session, "list.bullet", json!({ "from": "s1/p1", "to": "s1/p5" }));
    run(
        &mut session,
        "page.setup",
        json!({ "at": "s1/p1", "set": { "top": "100pt", "bottom": "1pt", "right": "17mm" } }),
    );
    run(
        &mut session,
        "style.edit",
        json!({ "style": "바탕글", "para": { "widow_orphan": true } }),
    );
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p1", "rows": 1, "columns": 1 }),
    );
    assert!(session.pages().iter().len() < 20);
}

#[test]
fn 문단이나_구역을_나눈_뒤에도_범위가_뒤집히지_않고_커서는_구역_설정_뒤에_있다() {
    // 1) 빈 문단에서 구역 나누기 뒤 char.format
    let mut session = doocom_engine::Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    run(&mut session, "text.insert", json!({ "at": "s1/p1", "text": "aaa\n" }));
    let ops = serde_json::from_value(json!([
        { "do": "section.split", "with": { "at": "s1/p2" } },
        { "do": "char.format", "with": { "from": "s1/p2", "to": "s1/p2", "set": { "bold": true } } }
    ]))
    .unwrap();
    let outcome = session.run_all(ops, None).unwrap();
    let s2_p1 = session.document().sections[1].paragraphs[0].clone();
    assert!(
        outcome.caret.offset.unwrap() >= s2_p1.text_start(),
        "커서가 구역 설정 앞이다: {}",
        outcome.caret
    );
    assert!(
        session
            .document()
            .styles
            .char_shape(s2_p1.shape_at(s2_p1.len()))
            .unwrap()
            .bold,
        "빈 새 구역 문단에 굵게가 적용돼야 한다"
    );

    // 2) 문단 나눈 자리의 빈 범위에 char.format
    let mut session = doocom_engine::Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    run(&mut session, "text.insert", json!({ "at": "s1/p1", "text": "ab" }));
    let ops = serde_json::from_value(json!([
        { "do": "text.insert", "with": { "at": "s1/p1@3", "text": "\n" } },
        { "do": "char.format", "with": { "from": "s1/p1@3", "to": "s1/p1@3", "set": { "bold": true } } }
    ]))
    .unwrap();
    let outcome = session.run_all(ops, None).unwrap();
    assert!(outcome.caret.resolve(session.document()).is_ok());

    // 3) 구역 나누기 뒤 빈 범위에 text.delete -> 커서가 구역 설정 뒤
    let mut session = doocom_engine::Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    run(&mut session, "text.insert", json!({ "at": "s1/p1", "text": "aaa\n" }));
    let ops = serde_json::from_value(json!([
        { "do": "section.split", "with": { "at": "s1/p2" } },
        { "do": "text.delete", "with": { "from": "s1/p2", "to": "s1/p2" } }
    ]))
    .unwrap();
    let outcome = session.run_all(ops, None).unwrap();
    let s2_p1 = &session.document().sections[1].paragraphs[0];
    assert!(
        outcome.caret.offset.unwrap() >= s2_p1.text_start(),
        "커서가 구역 설정 앞이다: {}",
        outcome.caret
    );
}

#[test]
fn 구역을_나누면_바탕쪽의_책갈피는_앞_구역에만_있고_짝은_저마다_새것이다() {
    let mark = r##"<hp:ctrl><hp:bookmark name="바탕"/></hp:ctrl><hp:t>가<hp:markpenBegin color="#FFFF00"/>나<hp:markpenEnd/></hp:t>"##;
    // 책갈피와 형광펜이 바탕쪽의 글과, 그 안의 표의 칸에 있다.
    let page = |id: &str| {
        let paragraph = |body: &str| {
            format!(r#"<hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0">{body}</hp:run></hp:p>"#)
        };
        let inside = paragraph(&mark.replace("바탕", "칸"));
        let table = format!(
            r#"<hp:tbl id="7" rowCnt="1" colCnt="1" borderFillIDRef="1"><hp:sz width="3000" height="1000"/><hp:pos treatAsChar="1"/><hp:tr><hp:tc borderFillIDRef="1"><hp:subList>{inside}</hp:subList><hp:cellAddr colAddr="0" rowAddr="0"/><hp:cellSpan colSpan="1" rowSpan="1"/><hp:cellSz width="3000" height="1000"/></hp:tc></hp:tr></hp:tbl>"#
        );
        let body = paragraph(&format!("{mark}{table}"));
        format!(r#"<masterPage {HP} id="{id}" type="BOTH"><hp:subList>{body}</hp:subList></masterPage>"#)
    };
    let link = |own: String| {
        own.replace("</hp:pagePr>", r#"</hp:pagePr><hp:masterPage idRef="masterpage0"/>"#).replace(
            "</opf:manifest>",
            r#"<opf:item id="masterpage0" href="Contents/masterpage0.xml" media-type="application/xml"/></opf:manifest>"#,
        )
    };
    let bytes = patched(
        &workshop_bytes(&[]),
        link,
        &[("Contents/masterpage0.xml", &page("masterpage0"))],
    );
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    assert_eq!(rules::broken(session.document()), Default::default());
    let names = |session: &Session| -> Vec<String> {
        let own = session.fields(None, 100, None).unwrap().fields.into_iter();
        own.map(|own| own.name).collect()
    };
    assert_eq!(names(&session), ["바탕", "칸"]);
    run(&mut session, "section.split", json!({ "at": "s1/p2" }));
    assert_eq!(rules::broken(session.document()), Default::default());
    assert_eq!(names(&session), ["바탕", "칸"]);
    // 글과 형광펜은 두 구역의 바탕쪽에 모두 있다.
    let every: Vec<_> = session
        .document()
        .every_paragraph()
        .map(|(_, own)| own.clone())
        .collect();
    assert_eq!(every.iter().filter(|own| own.plain_text() == "가나").count(), 4);
    let marks = every.iter().flat_map(|own| own.controls());
    let marks = marks.filter(|(_, own)| matches!(own.setting, Some(Setting::Highlight(_))));
    assert_eq!(marks.count(), 4);
    // 머리말은 새 구역으로 복사하지 않는다.
    let mut session = workshop();
    run(&mut session, "page.header", json!({ "at": "s1/p1", "text": "머리" }));
    run(&mut session, "section.split", json!({ "at": "s1/p2" }));
    let every = session.document().every_paragraph();
    assert_eq!(every.filter(|(_, own)| own.plain_text() == "머리").count(), 1);
}

/// 다른 프로그램이 만든 문서에는 구역의 가운데 문단에 구역 정의가 또 있기도 하다. 거기서 나누면 새 구역의 정의는 그것 하나다.
#[test]
fn 구역_정의가_든_문단에서_나눠도_정의는_하나다() {
    let again = |own: String| {
        let start = own.find("<hp:secPr>").unwrap_or(0);
        let end = own.find("</hp:secPr>").map_or(0, |at| at + "</hp:secPr>".len());
        let definition = own[start..end].to_owned();
        own.replace(
            "<hp:t>바사 아자차</hp:t>",
            &format!("{definition}<hp:t>바사 아자차</hp:t>"),
        )
    };
    let bytes = patched(&workshop_bytes(&[]), again, &[]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    let starts = |session: &Session, section: usize| {
        let first = &session.document().sections[section].paragraphs[0];
        first
            .controls()
            .filter(|(_, own)| own.kind == ControlKind::SectionStart)
            .count()
    };
    run(&mut session, "section.split", json!({ "at": "s1/p2" }));
    assert_eq!([starts(&session, 0), starts(&session, 1)], [1, 1]);
    let (bytes, report) = session.to_bytes().unwrap();
    assert_eq!(report.lost, [""; 0]);
    let again = Session::from_bytes(&bytes, fonts()).unwrap();
    assert_eq!([starts(&again, 0), starts(&again, 1)], [1, 1]);
}

/// 다른 프로그램은 머리말을 구역 정의 안에 적기도 한다. 머리말은 앞 구역에서 이어지므로 새 구역의 정의로 옮기지 않는다.
#[test]
fn 구역_정의_안의_머리말은_새_구역으로_복사하지_않는다() {
    let header = r#"</hp:pagePr><hp:header id="1" applyPageType="BOTH"><hp:subList><hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>머리</hp:t></hp:run></hp:p></hp:subList></hp:header>"#;
    let bytes = patched(&workshop_bytes(&[]), |own| own.replace("</hp:pagePr>", header), &[]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    let heads = |session: &Session| {
        let every = session.document().every_paragraph();
        every.filter(|(_, own)| own.plain_text() == "머리").count()
    };
    assert_eq!(heads(&session), 1);
    run(&mut session, "section.split", json!({ "at": "s1/p2" }));
    assert_eq!(heads(&session), 1);
    let (_, report) = session.to_bytes().unwrap();
    assert_eq!(report.lost, [""; 0]);
}

#[test]
fn 구역을_나눠도_홀수_짝수_바탕쪽의_쓰이는_쪽이_저장까지_남는다() {
    let master = |id: &str, kind: &str, text: &str, front: bool| {
        let front = if front { r#" pageFront="1""# } else { "" };
        format!(
            r#"<masterPage {HP} id="{id}" type="{kind}"{front}><hp:subList><hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>{text}</hp:t></hp:run></hp:p></hp:subList></masterPage>"#
        )
    };
    let link = |own: String| {
        own.replace(
            "</hp:pagePr>",
            r#"</hp:pagePr><hp:masterPage idRef="masterpage0"/><hp:masterPage idRef="masterpage1"/>"#,
        )
        .replace(
            "</opf:manifest>",
            r#"<opf:item id="masterpage0" href="Contents/masterpage0.xml" media-type="application/xml"/><opf:item id="masterpage1" href="Contents/masterpage1.xml" media-type="application/xml"/></opf:manifest>"#,
        )
    };
    let bytes = patched(
        &hwpx(&[
            ("<hp:t>첫째</hp:t>", &[]),
            ("<hp:t>둘째</hp:t>", &[]),
            ("<hp:t>셋째</hp:t>", &[]),
            ("<hp:t>넷째</hp:t>", &[]),
        ]),
        link,
        &[
            (
                "Contents/masterpage0.xml",
                &master("masterpage0", "EVEN", "짝수바탕", false),
            ),
            (
                "Contents/masterpage1.xml",
                &master("masterpage1", "ODD", "홀수바탕", false),
            ),
        ],
    );
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    run(&mut session, "page.break", json!({ "at": "s1/p2" }));
    run(&mut session, "section.split", json!({ "at": "s1/p3" }));
    run(&mut session, "page.break", json!({ "at": "s2/p2" }));

    for format in [doocom_engine::FileFormat::Hwpx, doocom_engine::FileFormat::Hwp] {
        let (saved, report) = session.to_bytes_as(format).unwrap();
        assert!(report.lost.is_empty(), "{format:?}: {:?}", report.lost);
        let mut opened = Session::from_bytes(&saved, fonts()).unwrap();
        let masters: Vec<MasterPages> = settings(&opened, 1, 0)
            .into_iter()
            .find_map(|own| match own {
                Setting::MasterPages(pages) => Some(pages.into_iter().map(|own| own.pages).collect()),
                _ => None,
            })
            .expect("새 구역에 바탕쪽 설정이 없다");
        assert_eq!(masters, [MasterPages::Even, MasterPages::Odd], "{format:?}");
        let texts_per_page: Vec<String> = opened
            .pages()
            .iter()
            .map(|page| page.glyphs().into_iter().map(|own| own.character).collect())
            .collect();
        assert_eq!(texts_per_page.len(), 4, "{format:?}: {texts_per_page:?}");
        for (page, text) in texts_per_page.iter().enumerate() {
            let odd = (page + 1) % 2 == 1;
            assert_eq!(text.contains("홀수바탕"), odd, "{format:?} {}쪽: {text}", page + 1);
            assert_eq!(text.contains("짝수바탕"), !odd, "{format:?} {}쪽: {text}", page + 1);
        }
    }

    // 본문 앞에 놓는 양쪽 바탕쪽도 잃지 않는다.
    let link_front = |own: String| {
        own.replace("</hp:pagePr>", r#"</hp:pagePr><hp:masterPage idRef="masterpage0"/>"#).replace(
            "</opf:manifest>",
            r#"<opf:item id="masterpage0" href="Contents/masterpage0.xml" media-type="application/xml"/></opf:manifest>"#,
        )
    };
    let bytes = patched(
        &hwpx(&[("<hp:t>앞</hp:t>", &[]), ("<hp:t>뒤</hp:t>", &[])]),
        link_front,
        &[(
            "Contents/masterpage0.xml",
            &master("masterpage0", "BOTH", "앞바탕", true),
        )],
    );
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    run(&mut session, "section.split", json!({ "at": "s1/p2" }));
    let (saved, report) = session.to_bytes().unwrap();
    assert!(report.lost.is_empty(), "{:?}", report.lost);
    let opened = Session::from_bytes(&saved, fonts()).unwrap();
    assert!(matches!(
        &settings(&opened, 1, 0)[..],
        [Setting::MasterPages(pages), ..] if pages.len() == 1 && pages[0].pages == MasterPages::Every && pages[0].in_front
    ));
}

#[test]
fn 머리말이나_새_번호를_넣은_문단에서_쪽과_단과_구역을_나누면_부호가_새_쪽으로_함께_간다() {
    let page_texts = |session: &mut Session| -> Vec<String> {
        session
            .pages()
            .iter()
            .map(|page| page.glyphs().into_iter().map(|own| own.character).collect())
            .collect()
    };

    // 1) 스크립트: number.restart 뒤 page.break
    let mut session = workshop();
    run(&mut session, "page.number", json!({ "at": "s1/p1", "dash": false }));
    let count = session.document().sections[0].paragraphs.len();
    let ops = serde_json::from_value(json!([
        { "do": "number.restart", "with": { "at": "s1/p2", "kind": "page", "number": 1 } },
        { "do": "page.break", "with": { "at": "s1/p2" } }
    ]))
    .unwrap();
    session.run_all(ops, None).unwrap();
    assert_eq!(session.document().sections[0].paragraphs.len(), count);
    assert!(
        settings(&session, 0, 1)
            .iter()
            .any(|own| matches!(own, Setting::NewNumber(n) if n.kind == NumberKind::Page && n.number == 1))
    );
    assert_eq!(page_of(&mut session, 0, 1), 1);
    let pages = page_texts(&mut session);
    assert!(
        pages[1].contains("바사") && pages[1].contains('1') && !pages[1].contains('2'),
        "{pages:?}"
    );

    // 2) 스크립트: page.header 뒤 page.break
    let mut session = workshop();
    let ops = serde_json::from_value(json!([
        { "do": "page.header", "with": { "at": "s1/p2", "text": "둘째머리" } },
        { "do": "page.break", "with": { "at": "s1/p2" } }
    ]))
    .unwrap();
    session.run_all(ops, None).unwrap();
    assert_eq!(session.document().sections[0].paragraphs.len(), count);
    let pages = page_texts(&mut session);
    assert!(
        !pages[0].contains("둘째머리") && pages[1].contains("둘째머리"),
        "{pages:?}"
    );

    // 3) 스크립트: text.insert @0 뒤 page.break (글자 자리를 적지 않은 at은 문단 처음)
    let mut session = workshop();
    let ops = serde_json::from_value(json!([
        { "do": "text.insert", "with": { "at": "s1/p2@0", "text": "제1장 " } },
        { "do": "page.break", "with": { "at": "s1/p2" } }
    ]))
    .unwrap();
    session.run_all(ops, None).unwrap();
    assert_eq!(session.document().sections[0].paragraphs.len(), count);
    assert_eq!(texts(&session)[1], "제1장 바사 아자차");
    assert_eq!(page_of(&mut session, 0, 1), 1);

    // 4) column.break와 section.split도 같다.
    for command in ["column.break", "section.split"] {
        let mut session = workshop();
        let ops = serde_json::from_value(json!([
            { "do": "page.header", "with": { "at": "s1/p2", "text": "새쪽머리" } },
            { "do": command, "with": { "at": "s1/p2" } }
        ]))
        .unwrap();
        session.run_all(ops, None).unwrap();
        assert_eq!(session.document().paragraphs().count(), count, "{command}");
        let pages = page_texts(&mut session);
        assert!(
            !pages[0].contains("새쪽머리") && pages[1].contains("새쪽머리"),
            "{command}: {pages:?}"
        );
    }

    // 5) 앱에서 커서가 부호 뒤에 선 채(@1) 쪽·단·구역을 나눠도 문단을 가르지 않는다.
    for command in ["page.break", "column.break", "section.split"] {
        let mut session = workshop();
        run(&mut session, "page.header", json!({ "at": "s1/p2", "text": "부호뒤" }));
        run(&mut session, command, json!({ "at": "s1/p2@1" }));
        assert_eq!(session.document().paragraphs().count(), count, "{command}");
        let pages = page_texts(&mut session);
        assert!(
            !pages[0].contains("부호뒤") && pages[1].contains("부호뒤"),
            "{command}: {pages:?}"
        );
    }

    // 6) 구역 첫 문단(s1/p1)에서도 부호 뒤에서 나누면 부호가 글과 함께 다음 쪽으로 간다.
    let mut session = workshop();
    run(
        &mut session,
        "page.header",
        json!({ "at": "s1/p1", "text": "첫문단머리" }),
    );
    run(&mut session, "page.break", json!({ "at": "s1/p1@2" }));
    let pages = page_texts(&mut session);
    assert!(
        !pages[0].contains("첫문단머리") && pages[1].contains("첫문단머리"),
        "{pages:?}"
    );
}

#[test]
fn 구역_가운데의_단_설정을_없애고_지우기와_모두_고르기도_거절되지_않는다() {
    use doocom_model::position::Position;
    use std::time::Duration;

    // 3번 문단에서 단을 둘로 바꾸고 저장한 뒤 다시 연다.
    let with_mid_columns = || {
        let mut session = workshop();
        run(
            &mut session,
            "column.format",
            json!({ "at": "s1/p3", "set": { "count": 2 } }),
        );
        let (bytes, report) = session.to_bytes().unwrap();
        assert!(report.lost.is_empty(), "{:?}", report.lost);
        Session::from_bytes(&bytes, fonts()).unwrap()
    };

    // 1) column.format remove로 앞의 단 설정으로 돌아간다.
    let mut session = with_mid_columns();
    let before = session.document().clone();
    run(&mut session, "column.format", json!({ "at": "s1/p3", "remove": true }));
    let p3 = session.document().paragraph(&ParagraphPath::body(0, 2)).unwrap();
    assert!(!p3.breaks.columns);
    assert!(settings(&session, 0, 2).is_empty());
    session.move_to(
        Position {
            path: ParagraphPath::body(0, 2),
            offset: 0,
        },
        false,
    );
    assert_eq!(
        session.properties("column.format").unwrap().params["set"]["count"],
        json!(1)
    );
    assert!(session.undo() && *session.document() == before);
    assert!(session.redo());
    // 구역 첫 문단과 단 설정이 없는 문단, set과 함께 주는 것은 거절한다.
    assert!(
        session
            .run("column.format", json!({ "at": "s1/p1", "remove": true }))
            .is_err()
    );
    assert!(
        session
            .run("column.format", json!({ "at": "s1/p2", "remove": true }))
            .is_err()
    );
    assert!(
        session
            .run(
                "column.format",
                json!({ "at": "s1/p3", "set": { "count": 2 }, "remove": true })
            )
            .is_err()
    );

    // 2) 문단 처음에서 ⌫를 누르면 먼저 단 설정이 없어지고, 한 번 더 누르면 앞 문단에 이어진다.
    let mut session = with_mid_columns();
    let before = session.document().clone();
    let p3_start = session
        .document()
        .paragraph(&ParagraphPath::body(0, 2))
        .unwrap()
        .text_start();
    assert!(p3_start > 0);
    session.move_to(
        Position {
            path: ParagraphPath::body(0, 2),
            offset: p3_start,
        },
        false,
    );
    session.delete_backward().unwrap();
    assert!(settings(&session, 0, 2).is_empty());
    assert_eq!(texts(&session)[2], "카타 파하");
    assert!(session.undo() && *session.document() == before);
    assert!(session.redo());
    session.delete_backward().unwrap();
    assert_eq!(texts(&session)[1], "바사 아자차카타 파하");

    // 앞 문단 끝에서 앞으로 지우기(⌦)도 단 설정을 없앤다.
    let mut session = with_mid_columns();
    let p2_end = session.document().paragraph(&ParagraphPath::body(0, 1)).unwrap().len();
    session.move_to(
        Position {
            path: ParagraphPath::body(0, 1),
            offset: p2_end,
        },
        false,
    );
    session.delete_forward().unwrap();
    assert!(settings(&session, 0, 2).is_empty());
    assert_eq!(texts(&session)[2], "카타 파하");

    // 3) ⌘A 뒤 지우기, 치기, 조합, 붙이기(text.paste)가 모두 거절되지 않는다.
    let mut session = with_mid_columns();
    session.select_all();
    session.delete_backward().unwrap();
    assert!(texts(&session).iter().all(String::is_empty));
    assert_eq!(rules::broken(session.document()), Default::default());

    let mut session = with_mid_columns();
    session.select_all();
    session.type_text("새 글", Duration::from_secs(1)).unwrap();
    assert_eq!(texts(&session)[0], "새 글");
    assert_eq!(rules::broken(session.document()), Default::default());

    let mut session = with_mid_columns();
    session.select_all();
    session.set_composing("ㅎ", Duration::from_secs(1)).unwrap();
    session.type_text("한", Duration::from_secs(2)).unwrap();
    assert_eq!(texts(&session)[0], "한");
    assert_eq!(rules::broken(session.document()), Default::default());

    let mut session = with_mid_columns();
    session.select_all();
    let doocom_engine::Selected::Text { from, to } = session.selected() else {
        panic!("글이 골라지지 않았다");
    };
    run(
        &mut session,
        "text.paste",
        json!({ "from": from, "to": to, "text": "붙인 글" }),
    );
    assert_eq!(texts(&session)[0], "붙인 글");
    assert_eq!(rules::broken(session.document()), Default::default());
}

#[test]
fn 쪽마다_실제로_찍히는_번호를_안다() {
    let mut session = workshop();
    for at in ["s1/p2", "s1/p3"] {
        run(&mut session, "page.break", json!({ "at": at }));
    }
    let numbers = |session: &mut Session| -> Vec<Option<String>> { session.printed_numbers() };
    assert!(numbers(&mut session).iter().all(Option::is_none), "넣지 않았다");
    // 꼬리말에 넣은 번호도 찍힌다. 전체 쪽수는 번호가 아니다.
    run(
        &mut session,
        "page.footer",
        json!({ "at": "s1/p1", "text": "모두 {pages}쪽" }),
    );
    assert!(numbers(&mut session).iter().all(Option::is_none));
    run(
        &mut session,
        "page.footer",
        json!({ "at": "s1/p1", "text": "{page}/{pages}" }),
    );
    assert_eq!(
        numbers(&mut session)[..3],
        ["1", "2", "3"].map(|own| Some(own.to_owned()))
    );
    // 쪽 번호 매기기. 표지는 감추고 둘째 쪽부터 1이다.
    let mut session = workshop();
    for at in ["s1/p2", "s1/p3"] {
        run(&mut session, "page.break", json!({ "at": at }));
    }
    run(&mut session, "page.number", json!({ "at": "s1/p1" }));
    run(&mut session, "page.hide", json!({ "at": "s1/p1", "page_number": true }));
    run(
        &mut session,
        "number.restart",
        json!({ "at": "s1/p2", "kind": "page", "number": 1 }),
    );
    assert_eq!(
        numbers(&mut session)[..3],
        [None, Some("1".to_owned()), Some("2".to_owned())]
    );
}

#[test]
fn 새_번호를_없애면_앞에서_이어서_세고_지금_값을_안다() {
    let mut session = workshop();
    for at in ["s1/p2", "s1/p3"] {
        run(&mut session, "page.break", json!({ "at": at }));
    }
    run(&mut session, "page.number", json!({ "at": "s1/p1" }));
    let before = session.document().clone();
    let now = |session: &mut Session, paragraph: usize| {
        let path = ParagraphPath::body(0, paragraph);
        session.move_to(Position { path, offset: 0 }, false);
        session.pages();
        session.properties("number.restart").unwrap().params
    };
    assert_eq!(
        now(&mut session, 1),
        json!({ "at": "s1/p2", "kind": "page", "number": "none" })
    );
    // 없는 것을 없애도 문서는 그대로다.
    run(
        &mut session,
        "number.restart",
        json!({ "at": "s1/p2", "kind": "page", "number": "none" }),
    );
    assert!(*session.document() == before);
    run(
        &mut session,
        "number.restart",
        json!({ "at": "s1/p2", "kind": "page", "number": 7 }),
    );
    // 다른 번호는 남는다.
    run(
        &mut session,
        "number.restart",
        json!({ "at": "s1/p2", "kind": "table", "number": 3 }),
    );
    assert_eq!(
        session.printed_numbers()[..3],
        ["1", "7", "8"].map(|own| Some(own.to_owned()))
    );
    assert_eq!(now(&mut session, 1)["number"], 7);
    // 같은 쪽의 다른 문단에서도 그 쪽의 것을 말한다. 앞뒤 쪽의 것은 아니다.
    assert_eq!(now(&mut session, 0)["number"], "none");
    assert_eq!(now(&mut session, 2)["number"], "none");
    let at = now(&mut session, 1);
    run(
        &mut session,
        "number.restart",
        json!({ "at": at["at"], "kind": "page", "number": "none" }),
    );
    assert_eq!(
        session.printed_numbers()[..3],
        ["1", "2", "3"].map(|own| Some(own.to_owned()))
    );
    let left = settings(&session, 0, 1);
    assert!(
        left.iter()
            .any(|own| matches!(own, Setting::NewNumber(own) if own.kind == doocom_model::number::NumberKind::Table)),
        "{left:?}"
    );
}

#[test]
fn 이_쪽에만_할_것을_앞쪽에서_이어진_문단에_달지_않는다() {
    // 첫 문단이 세 쪽에 걸치고, 셋째 쪽에서 둘째 문단이 시작한다.
    let long = format!("<hp:t>{}</hp:t>", "가".repeat(130));
    let mut session = Session::from_bytes(&hwpx(&[(&long, &[]), ("<hp:t>둘째</hp:t>", &[])]), fonts()).unwrap();
    run(&mut session, "page.number", json!({ "at": "s1/p1" }));
    let second = page_of(&mut session, 0, 1);
    assert!(second > 1, "{second}");
    let last = Position {
        path: ParagraphPath::body(0, 0),
        offset: session.document().paragraph(&ParagraphPath::body(0, 0)).unwrap().len(),
    };
    session.move_to(last, false);
    assert_eq!(session.caret_place().unwrap().page, second);
    for command in ["number.restart", "page.hide"] {
        assert_eq!(session.properties(command).unwrap().params["at"], "s1/p2", "{command}");
    }
    let mut own = session.properties("number.restart").unwrap().params;
    own["number"] = json!(7);
    run(&mut session, "number.restart", own);
    let numbers = session.printed_numbers();
    assert_eq!(numbers[0].as_deref(), Some("1"));
    assert_eq!(numbers[second].as_deref(), Some("7"));
    assert_eq!(session.properties("number.restart").unwrap().params["number"], 7);
    // 가운데 쪽에는 시작하는 문단이 없다.
    session.move_to_point(1, 1500.0, 3000.0, false);
    assert_eq!(session.caret_place().unwrap().page, 1);
    let refused = session.properties("number.restart").unwrap_err().to_string();
    assert!(refused.contains("이 쪽에서 시작하는 문단이 없다"), "{refused}");
}
