//! 손으로 만든 작은 hwpx. 본문 너비 10,000에 10pt라서 시험용 글꼴의 한글이 한 줄에 10자, 한 쪽에 6줄이다.

#![allow(dead_code, clippy::unwrap_used)]

use doocom_engine::{Address, Session};
use doocom_fonts::Fonts;
use std::io::{Cursor, Write};

pub const HP: &str = r#"xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph" xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hh="http://www.hancom.co.kr/hwpml/2011/head" xmlns:hc="http://www.hancom.co.kr/hwpml/2011/core""#;

pub fn fonts() -> Fonts {
    Fonts::from_file(std::fs::read("../../tests/fonts/test.ttf").unwrap().into(), 0).unwrap()
}

/// 문단마다 (본문 XML, 줄마다의 (textpos, vertpos))
pub fn hwpx(paragraphs: &[(&str, &[(usize, i32)])]) -> Vec<u8> {
    hwpx_with(paragraphs, |section| section)
}

/// 만든 구역 XML을 `change`로 고친 hwpx
pub fn hwpx_with(paragraphs: &[(&str, &[(usize, i32)])], change: impl FnOnce(String) -> String) -> Vec<u8> {
    let header = format!(
        r#"<hh:head {HP}><hh:refList><hh:charProperties itemCnt="1"><hh:charPr id="0" height="1000"/></hh:charProperties><hh:paraProperties itemCnt="1"><hh:paraPr id="0"><hh:align horizontal="LEFT"/><hh:breakSetting breakNonLatinWord="KEEP_WORD"/><hh:lineSpacing type="PERCENT" value="160"/></hh:paraPr></hh:paraProperties></hh:refList></hh:head>"#
    );
    let page = r#"<hp:secPr><hp:pagePr landscape="WIDELY" width="12000" height="14000"><hp:margin header="500" footer="500" gutter="0" left="1000" right="1000" top="1500" bottom="1500"/></hp:pagePr></hp:secPr>"#;
    let mut section = format!("<hs:sec {HP}>");
    for (index, (body, lines)) in paragraphs.iter().enumerate() {
        let start = if index == 0 { page } else { "" };
        let lines: String = lines
            .iter()
            .map(|(at, top)| format!(r#"<hp:lineseg textpos="{at}" vertpos="{top}" vertsize="1000" textheight="1000" baseline="850" spacing="600" horzpos="0" horzsize="10000" flags="393216"/>"#))
            .collect();
        section += &format!(
            r#"<hp:p id="{index}" paraPrIDRef="0" styleIDRef="0" pageBreak="0" columnBreak="0" merged="0"><hp:run charPrIDRef="0">{start}{body}</hp:run><hp:linesegarray>{lines}</hp:linesegarray></hp:p>"#
        );
    }
    section += "</hs:sec>";
    let section = change(section);
    let content = r#"<opf:package><opf:manifest><opf:item id="s" href="Contents/section0.xml"/></opf:manifest><opf:spine><opf:itemref idref="s"/></opf:spine></opf:package>"#;
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    for (name, body) in [
        ("mimetype", "application/hwp+zip"),
        ("Contents/header.xml", &header),
        ("Contents/section0.xml", &section),
        ("Contents/content.hpf", content),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

pub const TABLE: &str = r#"<hp:t>표 </hp:t><hp:tbl id="1"/>"#;

/// 구역 정보가 있는 첫 문단 "가나다", "라마바", 표가 든 문단, "사아자"
pub fn sample_bytes() -> Vec<u8> {
    hwpx(&[
        ("<hp:t>가나다</hp:t>", &[(0, 0)]),
        ("<hp:t>라마바</hp:t>", &[(0, 1600)]),
        (TABLE, &[(0, 3200)]),
        ("<hp:t>사아자</hp:t>", &[(0, 4800)]),
    ])
}

pub fn sample() -> Session {
    Session::from_bytes(&sample_bytes(), fonts()).unwrap()
}

pub fn texts(session: &Session) -> Vec<String> {
    session.document().paragraphs().map(|(_, p)| p.plain_text()).collect()
}

pub fn address(text: &str) -> Address {
    text.parse().unwrap()
}
