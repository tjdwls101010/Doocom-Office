//! 복사와 붙이기: 내부 조각, HTML, 일반 글

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{Clip, PasteStyle, Session};
use doocom_model::{paragraph::*, position::*, resource::ResourceData, style::*};
use serde_json::{Value, json};

fn run(session: &mut Session, id: &str, params: Value) {
    session
        .run(id, params.clone())
        .unwrap_or_else(|error| panic!("{id} {params}: {error}"));
}

fn at(paragraph: usize, offset: usize) -> Position {
    Position {
        path: ParagraphPath::body(0, paragraph),
        offset,
    }
}

fn copy(session: &mut Session, from: Position, to: Position) -> Clip {
    session.move_to(from, false);
    session.move_to(to, true);
    session.copy().unwrap()
}

fn copy_object(session: &mut Session, object: &str) -> Clip {
    session.select_object(&object.to_owned().try_into().unwrap()).unwrap();
    session.copy().unwrap()
}

fn copy_cells(session: &mut Session, cells: &str) -> Clip {
    let table = "s1/p4/t1".to_owned().try_into().unwrap();
    session
        .select_cells(&table, Some(cells.to_owned().try_into().unwrap()))
        .unwrap();
    session.copy().unwrap()
}

fn char_at(session: &Session, at: Position) -> CharShape {
    let own = session.document().paragraph(&at.path).unwrap();
    session
        .document()
        .styles
        .char_shape(own.shape_at(at.offset))
        .unwrap()
        .clone()
}

fn every(session: &Session) -> Vec<String> {
    session
        .document()
        .every_paragraph()
        .map(|(_, own)| own.plain_text())
        .collect()
}

#[test]
fn 여러_문단을_복사해_글_가운데에_붙이고_한_번에_되돌린다() {
    let mut session = workshop();
    assert!(session.copy().is_none(), "고른 것이 없으면 복사할 것도 없다");
    // "다라마" / "바사"
    let clip = copy(&mut session, at(0, 3), at(1, 2));
    assert_eq!(clip.text(), "다라마\n바사");
    session.move_to(at(6, 1), false);
    let before = session.document().clone();
    session.paste(&clip, PasteStyle::Keep).unwrap();
    assert_eq!(texts(&session)[6..], ["끝다라마", "바사"]);
    assert_eq!(session.caret(), &at(7, 2));
    assert!(
        char_at(&session, at(6, 1)).bold && !char_at(&session, at(6, 0)).bold,
        "원래 모양을 지킨다"
    );
    assert_eq!(rules::broken(session.document()), Default::default());
    session.undo();
    assert!(*session.document() == before);
    session.paste(&clip, PasteStyle::Match).unwrap();
    assert!(!char_at(&session, at(6, 1)).bold, "붙일 자리의 모양을 따른다");
}

#[test]
fn 고른_글에_붙이면_바꿔_넣고_잘라_내면_지워진다() {
    let mut session = workshop();
    let clip = copy(&mut session, at(0, 1), at(0, 3));
    session.move_to(at(1, 0), false);
    session.move_to(at(1, 2), true);
    session.paste(&clip, PasteStyle::Keep).unwrap();
    assert_eq!(texts(&session)[1], "가나 아자차");
    session.undo();
    assert_eq!(texts(&session)[1], "바사 아자차");
    session.move_to(at(1, 0), false);
    session.move_to(at(1, 3), true);
    let cut = session.cut().unwrap().unwrap();
    assert_eq!(
        (cut.text(), texts(&session)[1].clone()),
        ("바사 ".to_owned(), "아자차".to_owned())
    );
}

#[test]
fn 다른_문서에_붙이면_같은_모양은_다시_쓰고_없는_모양은_더한다() {
    let mut source = workshop();
    run(
        &mut source,
        "char.format",
        json!({ "from": "s1/p2@0", "to": "s1/p2@2", "set": { "font": "바탕", "color": "#FF0000" } }),
    );
    run(
        &mut source,
        "para.format",
        json!({ "from": "s1/p2", "to": "s1/p2", "set": { "tabs": { "stops": [{ "position": "10pt" }] }, "border": { "fill": "#EEEEEE" } } }),
    );
    run(
        &mut source,
        "style.create",
        json!({ "name": "강조", "char": { "bold": true } }),
    );
    run(
        &mut source,
        "style.apply",
        json!({ "from": "s1/p7", "to": "s1/p7", "style": "강조" }),
    );
    let clip = copy(&mut source, at(1, 0), at(6, 1));
    let mut target = Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    target.paste(&clip, PasteStyle::Keep).unwrap();
    assert_eq!(rules::broken(target.document()), Default::default());
    assert_eq!(every(&target), every(&source)[1..]);
    let own = char_at(&target, at(0, 3));
    // 새 문서의 첫 문단에는 구역 설정과 단 설정이 있어 글이 2부터다.
    let styles = target.document().styles.clone();
    assert_eq!(
        (
            own.color.red,
            &styles.fonts[Script::Hangul][usize::from(own.font[Script::Hangul])].name[..]
        ),
        (255, "바탕")
    );
    let last = target.document().sections[0].paragraphs.last().unwrap();
    assert_eq!(styles.named[last.style.0 as usize].name, "강조");
    // 이미 있는 "바탕글"은 새로 만들지 않는다.
    assert_eq!(styles.named.iter().filter(|own| own.name == "바탕글").count(), 1);
    let (chars, paras) = (styles.char_shapes.len(), styles.para_shapes.len());
    target.paste(&clip, PasteStyle::Keep).unwrap();
    let styles = &target.document().styles;
    assert_eq!(
        (styles.char_shapes.len(), styles.para_shapes.len()),
        (chars, paras),
        "두 번 붙여도 모양이 늘지 않는다"
    );
}

#[test]
fn 그림은_다른_문서로_내용까지_옮겨지고_같은_문서에서는_하나로_남는다() {
    let mut session = workshop();
    let clip = copy_object(&mut session, "s1/p5/o1");
    let count = session.document().resources.as_slice().len();
    session.move_to(at(6, 1), false);
    session.paste(&clip, PasteStyle::Keep).unwrap();
    assert_eq!(session.document().resources.as_slice().len(), count);
    let ids: Vec<u32> = session
        .document()
        .every_paragraph()
        .flat_map(|(_, own)| own.controls())
        .filter_map(|(_, own)| match own.object.as_deref() {
            Some(doocom_model::object::Object::Shape(own)) => Some(own.id),
            _ => None,
        })
        .collect();
    // 시험 문서의 도형에는 번호가 적혀 있지 않다(0). 붙인 것만 새 번호를 갖는다.
    assert_eq!(ids, [0, 0, 1]);

    let mut target = Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    target.paste(&clip, PasteStyle::Keep).unwrap();
    drop(session);
    let resources = target.document().resources.as_slice();
    assert!(matches!(resources, [own] if own.data == ResourceData::New(PNG.to_vec().into())));
}

#[test]
fn 셀_블록은_칸마다_채우고_본문에는_표로_붙는다() {
    let mut session = workshop();
    let clip = copy_cells(&mut session, "r2c1:r3c2");
    assert_eq!(clip.text(), "성진\t서울\n\t부산");
    session.move_to(at(6, 1), false);
    session.paste(&clip, PasteStyle::Keep).unwrap();
    let own = session.document().sections[0].paragraphs[6].clone();
    let table = own.controls().next().unwrap().1.table.clone().unwrap();
    assert_eq!((table.rows, table.columns, table.problem()), (2, 2, None));
    session.undo();
    // 1행 1열에 두면 표를 벗어나지 않고, 2행 2열부터면 벗어난다.
    let table = || "s1/p4/t1".to_owned().try_into().unwrap();
    session
        .select_cells(&table(), Some("r3c2".to_owned().try_into().unwrap()))
        .unwrap();
    let before = session.document().clone();
    let error = session.paste(&clip, PasteStyle::Keep).unwrap_err().to_string();
    assert!(error.contains("2줄 2칸") && *session.document() == before, "{error}");
    let one = copy_cells(&mut session, "r2c2");
    session
        .select_cells(&table(), Some("r3c3".to_owned().try_into().unwrap()))
        .unwrap();
    session.paste(&one, PasteStyle::Keep).unwrap();
    let texts = every(&session);
    assert_eq!(
        (
            texts.iter().filter(|own| *own == "서울").count(),
            texts.contains(&"없음".to_owned())
        ),
        (2, false)
    );
}

#[test]
fn 누름틀은_두_끝을_다_골랐을_때만_누름틀로_옮긴다() {
    let field = r#"<hp:ctrl><hp:fieldBegin id="7" type="CLICK_HERE" name="이름"/></hp:ctrl><hp:t>홍길동</hp:t><hp:ctrl><hp:fieldEnd beginIDRef="7"/></hp:ctrl>"#;
    let bytes = hwpx(&[("<hp:t>앞</hp:t>", &[]), (field, &[])]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    for (from, controls) in [(1, 1), (0, 3)] {
        let clip = copy(&mut session, at(1, from), at(1, 5));
        session.move_to(at(0, 2), false);
        session.paste(&clip, PasteStyle::Keep).unwrap();
        let own = &session.document().sections[0].paragraphs[0];
        // 하나는 구역 설정이다.
        assert_eq!((&own.plain_text()[..], own.controls().count()), ("앞홍길동", controls));
        session.undo();
    }
}

/// 워드와 브라우저가 놓는 것을 줄인 것
const WEB: &str = r##"<html><head><style>p{color:red}</style></head><body><!--StartFragment-->
<h2 style="text-align:center">사업 <em>개요</em></h2>
<p style="font-size:12pt;color:rgb(0, 0, 255)">첫&nbsp;줄<br>둘째   줄 <b>굵게</b> a &lt; b</p>
<ul><li>하나<ul><li>안쪽</li></ul><li>둘</ul>
<ol><li>셋</ol>
<table><tr><th colspan="2">제목</th><td rowspan=2 style="background:#eee">옆</td></tr><tr><td>가<td>나</td></tr></table>
<img src="data:image/png;base64,PNG" width="40">
<!--EndFragment--></body></html>"##;

#[test]
fn 웹의_글을_제목과_목록과_표로_붙인다() {
    let mut session = Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    session
        .paste_html(&WEB.replace("PNG", PNG_TEXT), PasteStyle::Keep)
        .unwrap();
    assert_eq!(rules::broken(session.document()), Default::default());
    let body = texts(&session);
    assert_eq!(
        body,
        [
            "사업 개요",
            "첫\u{a0}줄\n둘째 줄 굵게 a < b",
            "하나",
            "안쪽",
            "둘",
            "셋",
            "",
            ""
        ]
    );
    let formats = |line: usize| {
        let own = address(&format!("s1/p{line}"));
        session.formats(&own, &own).unwrap()
    };
    assert_eq!(
        (formats(1).style.as_deref(), formats(1).para["alignment"].clone()),
        (Some("개요 2"), json!("center"))
    );
    assert!(char_at(&session, at(0, 5)).italic);
    let second = char_at(&session, at(1, 0));
    assert_eq!((second.size.0, second.color.blue, second.bold), (1200, 255, false));
    let lists: Vec<Value> = (3..=6)
        .map(|line| serde_json::to_value(formats(line).list).unwrap())
        .collect();
    assert_eq!(
        lists,
        [
            json!({ "kind": "bullet", "level": 1, "character": "●" }),
            json!({ "kind": "bullet", "level": 2, "character": "●" }),
            json!({ "kind": "bullet", "level": 1, "character": "●" }),
            json!({ "kind": "number", "level": 1 }),
        ]
    );
    let control = session.document().sections[0].paragraphs[6]
        .controls()
        .next()
        .unwrap()
        .1
        .clone();
    let table = control.table.as_ref().unwrap();
    let shown: Vec<_> = table
        .cells
        .iter()
        .zip(&control.lists)
        .map(|(cell, list)| {
            (
                cell.row,
                cell.column,
                cell.row_span,
                cell.column_span,
                list.paragraphs[0].plain_text(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            (0, 0, 1, 2, "제목".into()),
            (0, 2, 2, 1, "옆".into()),
            (1, 0, 1, 1, "가".into()),
            (1, 1, 1, 1, "나".to_owned())
        ]
    );
    let picture = session.document().sections[0].paragraphs[7]
        .controls()
        .next()
        .unwrap()
        .1
        .clone();
    assert_eq!(picture.kind, ControlKind::Shape);
    // 현재 서식에 맞추면 제목도 색도 없다.
    let mut session = Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    session.paste_html(WEB, PasteStyle::Match).unwrap();
    let own = session.formats(&address("s1/p1"), &address("s1/p6")).unwrap();
    assert_eq!(
        (own.char_mixed.len(), own.para_mixed.len(), own.style.as_deref()),
        (0, 0, Some("바탕글"))
    );
}

#[test]
fn 우리가_낸_html을_다시_읽으면_글과_모양과_표가_같다() {
    let mut source = workshop();
    run(
        &mut source,
        "char.format",
        json!({ "from": "s1/p2@0", "to": "s1/p2@2", "set": { "italic": true, "underline": {}, "color": "#123456", "size": "13.5pt" } }),
    );
    run(
        &mut source,
        "para.format",
        json!({ "from": "s1/p2", "to": "s1/p2", "set": { "alignment": "right" } }),
    );
    let clip = copy(&mut source, at(0, 1), at(3, 1));
    let mut target = Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    target.paste_html(&clip.html(), PasteStyle::Keep).unwrap();
    assert_eq!(texts(&target)[..3], ["가나다라마", "바사 아자차", "카타 파하"]);
    let own = char_at(&target, at(1, 0));
    assert_eq!(
        (own.size.0, own.italic, own.bold, own.underline.is_some()),
        (1350, true, false, true)
    );
    assert_eq!((own.color.red, own.color.green, own.color.blue), (0x12, 0x34, 0x56));
    let formats = |line: &str| target.formats(&address(line), &address(line)).unwrap();
    assert_eq!(formats("s1/p2").para["alignment"], json!("right"));
    assert_eq!(
        serde_json::to_value(formats("s1/p3").list).unwrap()["kind"],
        json!("number")
    );
    let (_, table) = target.document().sections[0]
        .paragraphs
        .iter()
        .flat_map(|own| own.controls())
        .find(|(_, own)| own.table.is_some())
        .unwrap();
    let spans = |own: &Control| {
        own.table
            .as_ref()
            .unwrap()
            .cells
            .iter()
            .map(|cell| (cell.row, cell.column, cell.row_span, cell.column_span))
            .collect::<Vec<_>>()
    };
    let original = source.document().sections[0].paragraphs[3]
        .controls()
        .next()
        .unwrap()
        .1
        .clone();
    assert_eq!(spans(table), spans(&original));
}

#[test]
fn 망가진_html에서도_글을_잃거나_멈추지_않는다() {
    let deep = "<div>".repeat(5000) + "깊은 글" + &"</div>".repeat(10);
    let tables = "<table><tr><td>".repeat(300) + "안쪽";
    for (html, expected) in [
        ("그냥 글 & 그것 < 이것", "그냥 글 & 그것 < 이것"),
        ("<p>하나<p>둘", "둘"),
        ("<b><i>엇갈린</b></i>", "엇갈린"),
        ("<p title='a>b'>따옴표</p>", "따옴표"),
        ("<p title=\"닫지 않은>글</p>", "글"),
        ("</td></table>짝이 없는", "짝이 없는"),
        ("<table><tr><td rowspan=9 colspan=0>칸", "칸"),
        ("&#x41;&#99999999;&unknown;", "A&#99999999;&unknown;"),
    ] {
        let mut session = workshop();
        session.move_to(at(6, 0), false);
        session
            .paste_html(html, PasteStyle::Keep)
            .unwrap_or_else(|error| panic!("{html}: {error}"));
        assert!(
            every(&session).iter().any(|own| own.starts_with(expected)),
            "{html}: {:?}",
            every(&session)
        );
        assert_eq!(rules::broken(session.document()), Default::default(), "{html}");
    }
    for html in [
        &deep[..],
        &tables,
        "<p",
        "<table><tr><td colspan=250 rowspan=5000>",
        "<!--",
    ] {
        let mut session = workshop();
        let _ = session.paste_html(html, PasteStyle::Keep);
        assert_eq!(rules::broken(session.document()), Default::default());
    }
    // 65,536줄이 넘어 u16이 돌아가도 한도를 우회하지 않고 거절한다.
    let wrapped = format!(
        "<table><tr><td>처음</td></tr>{}<tr><td>넘침</td></tr></table>",
        "<tr></tr>".repeat(65535)
    );
    let mut session = workshop();
    let err = session.paste_html(&wrapped, PasteStyle::Keep).unwrap_err();
    assert!(err.to_string().contains("너무 크다"), "{err}");
}

#[test]
fn 칸과_글상자와_각주_안의_지운_글은_복사하지_않는다() {
    let deleted = r#"<hp:t>산<hp:deleteBegin Id="7" TcId="1"/>감춘비밀<hp:deleteEnd Id="7" TcId="1"/>글</hp:t>"#;
    let change = |own: String| {
        ["성진", "상자", "각주"]
            .iter()
            .fold(own, |own, text| own.replace(&format!("<hp:t>{text}</hp:t>"), deleted))
    };
    let mut session = Session::from_bytes(&patched(&workshop_bytes(&[]), change, &[]), fonts()).unwrap();
    assert!(!session.to_text().text.contains("비밀"));
    session.select_all();
    let clip = session.copy().unwrap();
    // 칸, 글상자와 그 옆의 본문, 각주
    assert_eq!(clip.text().matches("산글").count(), 4, "{}", clip.text());
    assert!(!clip.text().contains("비밀") && !clip.html().contains("비밀"));
    let mut other = workshop();
    other.paste(&clip, PasteStyle::Keep).unwrap();
    assert!(every(&other).iter().all(|own| !own.contains("비밀")));
    assert_eq!(rules::broken(other.document()), Default::default());
}

#[test]
fn 캡션과_글상자의_안내문은_html로도_나가지_않는다() {
    let mut session = workshop();
    for at in ["s1/p4/t1/caption/p1@0", "s1/p5/o2/p1@0"] {
        run(
            &mut session,
            "field.click_here",
            json!({ "at": at, "guide": "숨길안내" }),
        );
    }
    session.select_all();
    let clip = session.copy().unwrap();
    assert!(clip.html().contains("표 이름") && clip.html().contains("상자"));
    assert!(!clip.text().contains("숨길") && !clip.html().contains("숨길"));
}

#[test]
fn 칸_안의_글을_고르고_셀_블록을_붙이면_고른_자리만_바뀐다() {
    let mut session = workshop();
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p4/t1/r2c1/p1", "text": "다라" }),
    );
    // r2c1은 "성진다라"다. r2c2("서울") 한 칸을 셀 블록으로 복사한다.
    let clip = copy_cells(&mut session, "r2c2");
    let native = clip.name();
    // "진"(@1..@2)만 골라 text.paste로 붙인다.
    run(
        &mut session,
        "text.paste",
        json!({ "from": "s1/p4/t1/r2c1/p1@1", "to": "s1/p4/t1/r2c1/p1@2", "native": native }),
    );
    let cell = session
        .document()
        .paragraph(&ParagraphPath::inside(&at(3, 0), 2, 0))
        .unwrap()
        .clone();
    assert_eq!(cell.plain_text(), "성다라", "고르지 않은 글이 남는다");
    let inner = cell.controls().next().unwrap().1.table.as_ref().unwrap();
    assert_eq!((inner.rows, inner.columns), (1, 1));
    assert_eq!(
        cell.controls().next().unwrap().1.lists[0].paragraphs[0].plain_text(),
        "서울"
    );
    assert_eq!(rules::broken(session.document()), Default::default());

    // 같은 상황에서 Session::paste와 결과가 같다.
    let via_cmd = session.document().clone();
    session.undo();
    let path = ParagraphPath::inside(&at(3, 0), 2, 0);
    session.select(
        Position {
            path: path.clone(),
            offset: 1,
        },
        Position { path, offset: 2 },
    );
    session.paste(&clip, PasteStyle::Keep).unwrap();
    assert_eq!(*session.document(), via_cmd);

    // 고른 글이 없으면(from == to, to 없음, 또는 글자 자리 없는 셀 블록 선택) 칸을 채운다.
    for params in [
        json!({ "from": "s1/p4/t1/r2c1/p1@1", "to": "s1/p4/t1/r2c1/p1@1", "native": clip.name() }),
        json!({ "from": "s1/p4/t1/r2c1/p1@1", "native": clip.name() }),
        json!({ "from": "s1/p4/t1/r2c1/p1", "to": "s1/p4/t1/r2c1/p1", "native": clip.name() }),
    ] {
        let mut session = workshop();
        run(&mut session, "text.paste", params.clone());
        let cell = session
            .document()
            .paragraph(&ParagraphPath::inside(&at(3, 0), 2, 0))
            .unwrap();
        assert_eq!(cell.plain_text(), "서울", "{params}");
        assert_eq!(cell.controls().count(), 0, "{params}");
    }
}

#[test]
fn html의_pre_빈_줄과_표의_캡션을_잃지_않는다() {
    use doocom_model::frame::CaptionSide;

    // 1) <pre> 안의 빈 줄과 인라인 태그
    for (html, expected) in [
        (
            "<pre>첫 줄\n\n셋째 줄\n\n\n여섯째 줄</pre>",
            vec!["첫 줄", "", "셋째 줄", "", "", "여섯째 줄"],
        ),
        ("<pre>\n첫 줄\n\n셋째 줄\n</pre>", vec!["첫 줄", "", "셋째 줄"]),
        ("<pre><b>가</b>\n\n<i>나</i></pre>", vec!["가", "", "나"]),
    ] {
        let mut session = Session::new(doocom_engine::FileFormat::Hwpx, fonts());
        session.paste_html(html, PasteStyle::Keep).unwrap();
        assert_eq!(texts(&session), expected, "{html}");
        assert_eq!(rules::broken(session.document()), Default::default(), "{html}");
    }

    // 2) 표의 <caption>은 우리 표의 캡션이 된다.
    let mut session = Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    session
        .paste_html(
            "<table><caption><b>표 1.</b> 분기별 매출</caption><tr><td>1분기</td><td>100</td></tr></table>",
            PasteStyle::Keep,
        )
        .unwrap();
    assert_eq!(rules::broken(session.document()), Default::default());
    let control = session.document().sections[0].paragraphs[0]
        .controls()
        .find(|(_, own)| own.table.is_some())
        .unwrap()
        .1
        .clone();
    assert_eq!(control.frame.as_ref().unwrap().caption.unwrap().side, CaptionSide::Top);
    let caption = control.lists.iter().find(|own| own.role == ListRole::Caption).unwrap();
    assert_eq!(caption.paragraphs[0].plain_text(), "표 1. 분기별 매출");
    assert!(
        session
            .document()
            .styles
            .char_shape(caption.paragraphs[0].shape_at(0))
            .unwrap()
            .bold
    );
    assert!(address("s1/p1/t1/caption/p1").resolve(session.document()).is_ok());
    let (saved, report) = session.to_bytes().unwrap();
    assert!(report.lost.is_empty(), "{:?}", report.lost);
    let reopened = Session::from_bytes(&saved, fonts()).unwrap();
    let caption_path = address("s1/p1/t1/caption/p1").resolve(reopened.document()).unwrap();
    assert_eq!(
        reopened.document().paragraph(&caption_path).unwrap().plain_text(),
        "표 1. 분기별 매출"
    );

    // 3) 닫지 않은 <caption>과 아래쪽 캡션도 잃지 않는다.
    let mut session = Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    session
        .paste_html(
            "<table><caption style=\"caption-side:bottom\">아래 캡션<tr><td>가</td></tr></table>",
            PasteStyle::Keep,
        )
        .unwrap();
    assert_eq!(rules::broken(session.document()), Default::default());
    let control = session.document().sections[0].paragraphs[0]
        .controls()
        .find(|(_, own)| own.table.is_some())
        .unwrap()
        .1
        .clone();
    assert_eq!(
        control.frame.as_ref().unwrap().caption.unwrap().side,
        CaptionSide::Bottom
    );
    let caption = control.lists.iter().find(|own| own.role == ListRole::Caption).unwrap();
    assert_eq!(caption.paragraphs[0].plain_text(), "아래 캡션");
    assert_eq!(control.lists[0].paragraphs[0].plain_text(), "가");
}

#[test]
fn 셀_블록을_합친_칸에_붙여도_들어갈_칸이_없는_글을_빠뜨리지_않는다() {
    let cell_texts = |session: &Session, list: usize| -> Vec<String> {
        let control = session.document().sections[0].paragraphs[3]
            .controls()
            .next()
            .unwrap()
            .1;
        control.lists[list]
            .paragraphs
            .iter()
            .map(|own| own.plain_text())
            .collect()
    };

    // 1) "성진 | 서울" 두 칸을 가로 합친 칸 r1c1(r1c1:r1c2)에 붙이면 "서울"이 이어 들어간다.
    let mut session = workshop();
    let before = session.document().clone();
    let clip = copy_cells(&mut session, "r2c1:r2c2");
    let table = "s1/p4/t1".to_owned().try_into().unwrap();
    session
        .select_cells(&table, Some("r1c1".to_owned().try_into().unwrap()))
        .unwrap();
    session.paste(&clip, PasteStyle::Keep).unwrap();
    assert_eq!(cell_texts(&session, 0), ["성진", "서울"]);
    assert_eq!(rules::broken(session.document()), Default::default());
    assert!(session.undo() && *session.document() == before);

    // 2) 첫 칸이 비고 둘째 칸만 글이 있는 블록("" | "부산")을 가로 합친 칸에 붙이면 "부산"만 남는다.
    let mut session = workshop();
    let clip = copy_cells(&mut session, "r3c1:r3c2");
    let table = "s1/p4/t1".to_owned().try_into().unwrap();
    session
        .select_cells(&table, Some("r1c1".to_owned().try_into().unwrap()))
        .unwrap();
    session.paste(&clip, PasteStyle::Keep).unwrap();
    assert_eq!(cell_texts(&session, 0), ["부산"]);

    // 3) 둘째 칸이 빈 블록("성진" / "")을 세로 합친 칸 r1c3(r1c3:r2c3)에 붙이면 빈 줄을 덧붙이지 않는다.
    let mut session = workshop();
    let clip = copy_cells(&mut session, "r2c1:r3c1");
    let table = "s1/p4/t1".to_owned().try_into().unwrap();
    session
        .select_cells(&table, Some("r1c3".to_owned().try_into().unwrap()))
        .unwrap();
    session.paste(&clip, PasteStyle::Keep).unwrap();
    assert_eq!(cell_texts(&session, 1), ["성진"]);

    // 4) r2c2에 두 칸("성진 | 서울")을 붙이면 r2c3를 덮는 합친 칸 r1c3("비고")에 "서울"이 이어 들어간다.
    let mut session = workshop();
    let clip = copy_cells(&mut session, "r2c1:r2c2");
    let table = "s1/p4/t1".to_owned().try_into().unwrap();
    session
        .select_cells(&table, Some("r2c2".to_owned().try_into().unwrap()))
        .unwrap();
    session.paste(&clip, PasteStyle::Keep).unwrap();
    assert_eq!(cell_texts(&session, 3), ["성진"]);
    assert_eq!(cell_texts(&session, 1), ["비고", "서울"]);
    assert_eq!(rules::broken(session.document()), Default::default());
}

/// 화면은 그림 여럿을 뒤의 것부터 같은 자리에 붙인다. 앞서 붙인 것의 앞에 놓여야 차례가 지켜진다.
#[test]
fn 같은_자리에_이어_붙이면_앞서_붙인_것의_앞에_놓인다() {
    let mut session = workshop();
    let at = json!("s1/p1@1");
    let paste = |text: &str| json!({ "do": "text.paste", "with": { "from": at, "to": at, "text": text } });
    let ops = serde_json::from_value(json!([paste("둘"), paste("하나")])).unwrap();
    let before = session.document().sections[0].paragraphs[0].plain_text();
    session.run_all(ops, None).unwrap();
    let after = session.document().sections[0].paragraphs[0].plain_text();
    assert!(after.contains("하나둘"), "{before} → {after}");
}

/// 책갈피의 이름들
fn bookmarks(session: &Session) -> Vec<String> {
    let own = serde_json::to_value(session.fields(None, 100, None).unwrap()).unwrap();
    let own = own["fields"].as_array().unwrap().iter();
    own.filter(|own| own["kind"] == "bookmark")
        .map(|own| own["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn 오려_붙인_표와_글은_책갈피를_잃지_않고_복사한_것은_둘이_되지_않는다() {
    let mut session = workshop();
    run(
        &mut session,
        "field.bookmark",
        json!({ "at": "s1/p4/t1/r2c1/p1", "name": "표 안" }),
    );
    run(
        &mut session,
        "field.bookmark",
        json!({ "at": "s1/p2@0", "to": "s1/p2@2", "name": "글" }),
    );
    let every = ["표 안", "글"];
    let has = |session: &Session, wanted: &[&str]| {
        let own = bookmarks(session);
        own.len() == wanted.len() && wanted.iter().all(|name| own.iter().any(|own| own == name))
    };
    assert!(has(&session, &every));
    // 표를 통째로 오려 다른 곳에 붙인다.
    session
        .select_object(&"s1/p4/t1".to_owned().try_into().unwrap())
        .unwrap();
    let clip = session.cut().unwrap().unwrap();
    assert!(has(&session, &["글"]));
    session.move_to(at(6, 0), false);
    session.paste(&clip, PasteStyle::Keep).unwrap();
    assert!(has(&session, &every), "{:?}", bookmarks(&session));
    // 한 번 더 붙이면 이미 있으므로 이름이 둘이 되지 않는다.
    session.paste(&clip, PasteStyle::Keep).unwrap();
    assert!(has(&session, &every), "{:?}", bookmarks(&session));
    // 블록 책갈피도 두 끝이 함께 오간다. 복사한 것을 붙이면 글만 온다.
    let clip = copy(&mut session, at(1, 0), at(1, 6));
    session.move_to(at(0, 5), false);
    session.paste(&clip, PasteStyle::Keep).unwrap();
    assert!(has(&session, &every), "{:?}", bookmarks(&session));
    let mut other = workshop();
    other.paste(&clip, PasteStyle::Keep).unwrap();
    assert!(has(&other, &["글"]), "다른 문서에는 없으므로 함께 간다");
    let (bytes, report) = other.to_bytes().unwrap();
    assert_eq!(report.lost, [""; 0]);
    assert!(has(&Session::from_bytes(&bytes, fonts()).unwrap(), &["글"]));
}

#[test]
fn 책갈피가_든_칸을_복사해_그_칸에_붙여도_책갈피가_남는다() {
    let mut session = workshop();
    let own = json!({ "at": "s1/p4/t1/r2c1/p1", "name": "칸" });
    run(&mut session, "field.bookmark", own);
    let clip = copy_cells(&mut session, "r2c1:r3c2");
    session.paste(&clip, PasteStyle::Keep).unwrap();
    assert_eq!(bookmarks(&session), ["칸"]);
    // 다른 칸에 붙이면 이미 있으므로 글만 간다.
    let table = "s1/p4/t1".to_owned().try_into().unwrap();
    let below = "r3c1:r3c1".to_owned().try_into().unwrap();
    let one = copy_cells(&mut session, "r2c1:r2c1");
    session.select_cells(&table, Some(below)).unwrap();
    session.paste(&one, PasteStyle::Keep).unwrap();
    assert_eq!(bookmarks(&session), ["칸"]);
}

/// 그림이 하나도 없고 메모가 하나 든 문서
fn with_memo() -> Session {
    let memo = r#"<hp:t>앞</hp:t><hp:ctrl><hp:fieldBegin id="7" type="MEMO" name="" editable="1" dirty="1" zorder="1" fieldid="623209829"><hp:parameters cnt="1" name=""><hp:integerParam name="Number">3</hp:integerParam></hp:parameters><hp:subList><hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>살펴볼 것</hp:t></hp:run></hp:p></hp:subList></hp:fieldBegin></hp:ctrl><hp:t>본디</hp:t><hp:ctrl><hp:fieldEnd beginIDRef="7" fieldid="623209829"/></hp:ctrl><hp:t>뒤</hp:t>"#;
    Session::from_bytes(&hwpx(&[(memo, &[]), ("<hp:t>끝</hp:t>", &[])]), fonts()).unwrap()
}

#[test]
fn 메모는_오린_문서에만_돌아가고_다른_문서로는_글만_간다() {
    let memos = |session: &Session| {
        let own = serde_json::to_value(session.fields(None, 100, None).unwrap()).unwrap();
        let own = own["fields"].as_array().unwrap().iter();
        own.filter(|own| own["kind"] == "memo").count()
    };
    let mut session = with_memo();
    assert_eq!(memos(&session), 1);
    session.move_to(at(0, 0), false);
    let length = session.document().paragraph(&at(0, 0).path).unwrap().len();
    session.move_to(at(0, length), true);
    let clip = session.cut().unwrap().unwrap();
    assert_eq!(memos(&session), 0);
    let mut other = Session::from_bytes(&hwpx(&[("<hp:t>딴 글</hp:t>", &[])]), fonts()).unwrap();
    other.paste(&clip, PasteStyle::Keep).unwrap();
    assert_eq!((memos(&other), every(&other)), (0, vec!["앞본디뒤딴 글".to_owned()]));
    session.paste(&clip, PasteStyle::Keep).unwrap();
    assert_eq!(memos(&session), 1);
}

#[test]
fn 글_끝에_붙인_표는_그_글의_아래에_온다() {
    let mut session = workshop();
    let end = session.document().paragraph(&at(0, 0).path).unwrap().len();
    session.move_to(at(0, end), false);
    session
        .paste_html("<table><tr><td>하나</td><td>둘</td></tr></table>", PasteStyle::Keep)
        .unwrap();
    let texts = texts(&session);
    assert_eq!(texts[0], "가나다라마");
    let table = session.geometry(0).tables[0].clone();
    assert_eq!(table.table.to_string(), "s1/p2/t1");
}

#[test]
fn 붙인_표의_칸에_든_표는_글과_함께_흐른다() {
    let mut session = workshop();
    let html = "<table><tr><td>밖<table><tr><td>안</td></tr></table></td></tr></table>";
    session.move_to(at(6, 0), false);
    session.paste_html(html, PasteStyle::Keep).unwrap();
    let floats = |path: &ParagraphPath, own: &Paragraph| -> Vec<(bool, bool)> {
        let tables = own.controls().filter(|(_, own)| own.table.is_some());
        tables
            .map(|(_, own)| (path.is_body(), own.frame.as_ref().unwrap().as_character))
            .collect()
    };
    let every = session
        .document()
        .every_paragraph()
        .filter(|(path, _)| path.section() == 0);
    let mut every: Vec<_> = every.flat_map(|(path, own)| floats(&path, own)).collect();
    // 문서에 있던 표는 글자처럼 취급한다.
    every.sort_unstable();
    assert_eq!(every, [(false, true), (true, false), (true, true)]);
}
