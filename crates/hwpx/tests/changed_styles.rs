//! 고친 모양 표의 저장. 기대값은 손으로 쓴 XML에서 바뀌어야 할 글자만 바꾼 것이다.

#![allow(clippy::unwrap_used)]

use doocom_geom::unit::HwpUnit;
use doocom_hwpx::{read, write};
use doocom_model::{save::SaveReport, stored_layout::SettledLayout, style::*};
use std::{
    io::{Cursor, Read, Write},
    sync::Arc,
};

const FONTS: &str = r#"<hh:fontfaces itemCnt="1"><hh:fontface lang="HANGUL" fontCnt="1"><hh:font id="0" face="바탕" type="TTF" isEmbedded="0"><hh:typeInfo familyType="FCAT_GOTHIC" weight="6"/></hh:font></hh:fontface></hh:fontfaces>"#;
/// 모르는 속성(`vendor`)과 모르는 자식(`mystery`)이 있고, 홑따옴표와 겹친 빈칸으로 적은 글자 모양
const SHAPE: &str = r##"<hh:charPr id="0"  height='1000' textColor="#000000" vendor="x"><hh:fontRef hangul="0" latin="0"/><hh:mystery deep="1"><hh:inner/></hh:mystery><hh:underline type="NONE" shape="SOLID" color="#123456"/></hh:charPr>"##;
const OTHER: &str = r##"<hh:charPr id="1" height="900" textColor="#000000"/>"##;
const TABS: &str =
    r#"<hh:tabProperties itemCnt="1"><hh:tabPr id="0" autoTabLeft="0" autoTabRight="0"/></hh:tabProperties>"#;
/// 갈래 없이 두 배로 적은 옛 꼴의 길이
const OLD_PARA: &str = r#"<hh:paraPr id="0" tabPrIDRef="0" condense="0" checked="1"><hh:align horizontal="LEFT" vertical="BASELINE"/><hh:margin><hc:left value="2000" unit="HWPUNIT"/></hh:margin><hh:lineSpacing type="PERCENT" value="130"/><hh:border borderFillIDRef="0"/></hh:paraPr>"#;

fn lists(shapes: &str, count: usize, para: &str) -> String {
    format!(
        r#"{FONTS}<hh:charProperties itemCnt="{count}">{shapes}</hh:charProperties>{TABS}<hh:paraProperties itemCnt="1">{para}</hh:paraProperties>"#
    )
}

fn header(lists: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?><hh:head xmlns:hh="http://www.hancom.co.kr/hwpml/2011/head" xmlns:hc="http://www.hancom.co.kr/hwpml/2011/core" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph" version="1.5" secCnt="1"><hh:refList>{lists}</hh:refList><hh:compatibleDocument targetProgram="HWP201X"/></hh:head>"#
    )
}

fn package(header: &str) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    let content = r#"<opf:package xmlns:opf="http://www.idpf.org/2007/opf/"><opf:manifest><opf:item id="s" href="Contents/section0.xml" media-type="application/xml"/></opf:manifest><opf:spine><opf:itemref idref="s"/></opf:spine></opf:package>"#;
    let section = r#"<hs:sec xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph"><hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>가</hp:t></hp:run></hp:p></hs:sec>"#;
    for (name, body) in [
        ("Contents/header.xml", header),
        ("Contents/section0.xml", section),
        ("Contents/content.hpf", content),
    ] {
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file(name, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// 모양 표를 고쳐 저장한 `header.xml`. 다시 읽은 표가 고친 것과 같은지 함께 본다.
fn save(header: &str, change: impl FnOnce(&mut Styles)) -> (String, SaveReport) {
    let opened = read(&package(header)).unwrap();
    let mut document = opened.document.clone();
    change(Arc::make_mut(&mut document.styles));
    let settled = SettledLayout::default();
    let (saved, report) = write(&document, &settled, Some(&opened.source), Some(&opened.inventory)).unwrap();
    if report.lost.is_empty() {
        assert_eq!(read(&saved).unwrap().document.styles, document.styles);
    }
    let mut text = String::new();
    let mut zip = zip::ZipArchive::new(Cursor::new(&saved)).unwrap();
    zip.by_name("Contents/header.xml")
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    (text, report)
}

#[test]
fn 바뀐_속성과_자식만_바뀌고_모르는_것은_남는다() {
    let both = [SHAPE, OTHER].concat();
    let (text, report) = save(&header(&lists(&both, 2, OLD_PARA)), |styles| {
        styles.char_shapes[0].size = HwpUnit(1200);
        styles.char_shapes[0].bold = true;
    });
    let changed = SHAPE
        .replace("'1000'", "'1200'")
        .replace("<hh:underline", "<hh:bold/><hh:underline");
    let expected = header(&lists(&[&changed, OTHER].concat(), 2, OLD_PARA));
    assert_eq!(text, expected);
    assert_eq!((report.lost, report.rewritten), (vec![], vec!["모양 표".to_owned()]));

    // 켜져 있던 것을 끄면 그 자식만 사라진다.
    let bold = header(&lists(&changed, 1, OLD_PARA));
    let (text, _) = save(&bold, |styles| styles.char_shapes[0].bold = false);
    assert_eq!(text, bold.replace("<hh:bold/>", ""));
}

#[test]
fn 옛_꼴의_길이는_고쳤을_때만_새_꼴이_된다() {
    let original = header(&lists(OTHER, 1, OLD_PARA));
    let (text, _) = save(&original, |styles| styles.para_shapes[0].alignment = Alignment::Center);
    assert_eq!(text, original.replace(r#"horizontal="LEFT""#, r#"horizontal="CENTER""#));

    let (text, _) = save(&original, |styles| {
        styles.para_shapes[0].margin_left = HwpUnit(500).into();
    });
    // 옛 꼴은 남지 않고, 고치지 않은 속성과 자식은 그대로다.
    assert_eq!(text.matches("<hh:margin>").count(), 2);
    assert!(text.contains(r#"checked="1"><hh:align horizontal="LEFT" vertical="BASELINE"/><hp:switch>"#));
    assert!(text.contains(r#"</hp:switch><hh:border borderFillIDRef="0"/></hh:paraPr>"#));
}

#[test]
fn 늘어난_모양과_없던_표가_제자리에_들어간다() {
    let original = header(&lists(OTHER, 1, OLD_PARA));
    let (text, report) = save(&original, |styles| {
        styles.char_shapes[0].size = HwpUnit(900);
        styles.char_shapes.push(CharShape::default());
        styles.char_shapes.push(CharShape::default());
        styles.border_fills.push(BorderFill {
            shadow: true,
            ..BorderFill::default()
        });
        styles.fonts.0[1].push(FontFace {
            name: "A&B".into(),
            ..FontFace::default()
        });
        styles.named.push(NamedStyle {
            name: "바탕글".into(),
            ..NamedStyle::default()
        });
    });
    assert_eq!(report.lost, Vec::<String>::new());
    // 원본에 없던 0번 모양은 고쳤으므로 새로 적힌다.
    assert!(text.contains(r#"charProperties itemCnt="4""#));
    let order = [
        "fontfaces itemCnt=\"2\"",
        "lang=\"LATIN\" fontCnt=\"1\"",
        "borderFills itemCnt=\"1\"",
        "charProperties",
        "tabProperties",
        "paraProperties",
        "styles itemCnt=\"1\"",
        "</hh:refList>",
    ];
    let places: Vec<usize> = order
        .iter()
        .map(|what| text.find(what).unwrap_or_else(|| panic!("{what}: {text}")))
        .collect();
    assert!(places.is_sorted(), "{places:?}");
    assert!(text.contains(r#"face="A&amp;B""#));
    // 고치지 않은 글꼴의 생김새
    assert!(
        text.contains(
            FONTS
                .split("<hh:fontface ")
                .nth(1)
                .unwrap()
                .trim_end_matches("</hh:fontfaces>")
        )
    );
}

#[test]
fn 자식이_없는_표에도_넣고_표를_비울_수도_있다() {
    let original = header(
        &lists(SHAPE, 1, OLD_PARA).replace("<hh:tabProperties", r#"<hh:bullets itemCnt="0"/><hh:tabProperties"#),
    );
    let bullet = Bullet {
        character: '•',
        ..Bullet::default()
    };
    let (text, _) = save(&original, |styles| {
        styles.bullets.push(bullet);
    });
    assert!(text.contains(r#"<hh:bullets itemCnt="1"><hh:bullet id="1""#), "{text}");
    assert!(text.contains("</hh:bullets><hh:tabProperties"));

    let (text, _) = save(&original, |styles| styles.tab_stops.clear());
    assert_eq!(
        text,
        original.replace(TABS, r#"<hh:tabProperties itemCnt="0"></hh:tabProperties>"#)
    );
}

/// 한글이 아닌 프로그램은 쓰지 않는 이름 공간을 선언하지 않기도 한다. 새로 쓴 조각이 그것을 쓰면 한글이 파일을 열지 못한다.
#[test]
fn 새로_쓴_조각의_이름_공간을_선언한다() {
    let hp = r#" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph""#;
    let original = header(&lists(OTHER, 1, OLD_PARA)).replace(hp, "");
    let (text, _) = save(&original, |styles| {
        styles.para_shapes[0].margin_left = HwpUnit(500).into()
    });
    assert_eq!(text.matches(hp).count(), 1);
    // 쓰지 않았으면 더하지 않는다.
    let (text, _) = save(&original, |styles| styles.char_shapes[1].bold = true);
    assert_eq!(text.matches(hp).count(), 0);
}

#[test]
fn 형식이_담지_못하는_모양은_잃었다고_말한다() {
    let (_, report) = save(&header(&lists(OTHER, 1, OLD_PARA)), |styles| {
        let gradient = Gradient {
            kind: GradientKind::Linear,
            angle: 0,
            center_x: 0,
            center_y: 0,
            steps: 0,
            step_center: 0,
            // 이 형식에는 색의 자리가 없다.
            stops: vec![(doocom_geom::color::Color::BLACK, Some(30)); 3],
            alpha: 0,
        };
        styles.border_fills.push(BorderFill {
            fill: Fill {
                gradient: Some(gradient),
                ..Fill::default()
            },
            ..BorderFill::default()
        });
    });
    assert_eq!(report.lost, ["바뀐 테두리와 배경"]);
}

/// 한글이 아닌 프로그램이 만든 표에는 건너뛴 번호가 있다. 그 자리를 새로 가리키면 항목도 있어야 한다. 새 항목은 번호의 차례에 놓는다.
#[test]
fn 건너뛴_번호를_새로_가리키면_그_항목을_제자리에_적는다() {
    let tables = r##"<hh:numberings itemCnt="1"><hh:numbering id="2" start="0"/></hh:numberings><hh:bullets itemCnt="1"><hh:bullet id="2" char="*"/></hh:bullets>"##;
    let own = lists(OTHER, 1, OLD_PARA).replace("<hh:paraProperties", &format!("{tables}<hh:paraProperties"));
    let own = own.replace(r#"<hh:font id="0""#, r#"<hh:font id="1""#);
    let original = header(&own);
    let ids = |text: &str, item: &str| -> Vec<String> {
        let tag = format!("<hh:{item} id=\"");
        let found = text.split(&tag).skip(1);
        found.map(|own| own.split('"').next().unwrap().to_owned()).collect()
    };
    let heading = |heading: Heading| save(&original, |styles| styles.para_shapes[0].heading = heading);
    let (text, report) = heading(Heading::Number {
        numbering: NumberingId(1),
        level: 0,
    });
    assert_eq!(
        (ids(&text, "numbering"), report.lost),
        (vec!["1".into(), "2".into()], vec![])
    );
    assert!(text.contains(r#"<hh:numberings itemCnt="2">"#), "{text}");
    assert_eq!(ids(&text, "bullet"), ["2"], "가리키지 않는 것은 더하지 않는다");
    let (text, report) = heading(Heading::Bullet {
        bullet: BulletId(1),
        level: 0,
    });
    assert_eq!(
        (ids(&text, "bullet"), report.lost),
        (vec!["1".into(), "2".into()], vec![])
    );
    assert_eq!(ids(&text, "numbering"), ["2"]);

    // 1번 글자 모양은 한글 글꼴 1번을 쓰고 있었다.
    let wide = original.replace(
        r##"textColor="#000000"/>"##,
        r##"textColor="#000000"><hh:fontRef hangul="1"/></hh:charPr>"##,
    );
    let (text, report) = save(&wide, |styles| styles.char_shapes[1].font.0[0] = 0);
    assert_eq!(
        (ids(&text, "font"), report.lost),
        (vec!["0".into(), "1".into()], vec![])
    );
    assert!(text.contains(r#"lang="HANGUL" fontCnt="2""#), "{text}");
}

/// 개요 번호는 모양 표가 아니라 구역이 가리킨다.
#[test]
fn 건너뛴_번호를_구역이_개요로_가리켜도_적는다() {
    let table = r#"<hh:numberings itemCnt="1"><hh:numbering id="2" start="0"/></hh:numberings>"#;
    let own = lists(OTHER, 1, OLD_PARA).replace("<hh:paraProperties", &format!("{table}<hh:paraProperties"));
    let opened = read(&package(&header(&own))).unwrap();
    let mut document = opened.document.clone();
    Arc::make_mut(&mut document.sections[0]).outline = Some(NumberingId(1));
    let (saved, _) = write(&document, &SettledLayout::default(), Some(&opened.source), None).unwrap();
    let mut text = String::new();
    let mut zip = zip::ZipArchive::new(Cursor::new(&saved)).unwrap();
    zip.by_name("Contents/header.xml")
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert!(text.contains(r#"<hh:numbering id="1""#), "{text}");
}
