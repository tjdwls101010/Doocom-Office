//! 손으로 만든 작은 hwpx. 본문 너비 10,000에 10pt라서 시험용 글꼴의 한글이 한 줄에 10자, 한 쪽에 6줄이다.

#![allow(dead_code, clippy::unwrap_used)]

pub mod arguments;
pub mod rules;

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
    package(LISTS, &hwpx_section(paragraphs, change))
}

/// 글자 모양과 문단 모양이 하나씩인 모양 표
const LISTS: &str = r#"<hh:refList><hh:charProperties itemCnt="1"><hh:charPr id="0" height="1000"/></hh:charProperties><hh:paraProperties itemCnt="1"><hh:paraPr id="0"><hh:align horizontal="LEFT"/><hh:breakSetting breakNonLatinWord="KEEP_WORD"/><hh:lineSpacing type="PERCENT" value="160"/></hh:paraPr></hh:paraProperties></hh:refList>"#;

pub fn hwpx_section(paragraphs: &[(&str, &[(usize, i32)])], change: impl FnOnce(String) -> String) -> String {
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
    change(section)
}

/// 모양 표(`refList`)와 구역 하나로 만든 꾸러미. 그림 `image1`이 하나 들어 있다.
pub fn package(lists: &str, section: &str) -> Vec<u8> {
    let header = format!("<hh:head {HP}>{lists}</hh:head>");
    let content = r#"<opf:package><opf:manifest><opf:item id="s" href="Contents/section0.xml"/><opf:item id="image1" href="BinData/image1.png" media-type="image/png" isEmbeded="1"/></opf:manifest><opf:spine><opf:itemref idref="s"/></opf:spine></opf:package>"#;
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    for (name, body) in [
        ("mimetype", "application/hwp+zip"),
        ("Contents/header.xml", &header),
        ("Contents/section0.xml", section),
        ("Contents/content.hpf", content),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.start_file("BinData/image1.png", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(&PNG).unwrap();
    zip.finish().unwrap().into_inner()
}

/// 1×1 화소의 PNG
pub const PNG: [u8; 70] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8,
    6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0x64, 0xF8, 0xCF,
    0x50, 0x0F, 0, 0x03, 0x86, 0x01, 0x80, 0x5A, 0x34, 0x7D, 0x6B, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42,
    0x60, 0x82,
];

/// `PNG`를 base64로 적은 것
pub const PNG_TEXT: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

/// 문단 하나만 든 안쪽 글
fn inner(text: &str) -> String {
    format!(
        r#"<hp:subList vertAlign="CENTER" lineWrap="BREAK"><hp:p id="9" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>{text}</hp:t></hp:run></hp:p></hp:subList>"#
    )
}

/// 필드가 든 두 문단: 안내문이 보이는 누름틀 "성명", 하이퍼링크, 책갈피 "첫째", 형광펜, 그리고 두 문단에 걸친 누름틀 "주소"
pub const FIELDS: (&str, &str) = (
    r##"<hp:t>이름 </hp:t><hp:ctrl><hp:fieldBegin id="11" type="CLICK_HERE" name="성명" editable="1" dirty="0" zorder="-1" fieldid="627272811"><hp:parameters cnt="2" name=""><hp:integerParam name="Prop">9</hp:integerParam><hp:stringParam name="Command" xml:space="preserve">Clickhere:set:50:Direction:wstring:5:이름 쓰기 HelpState:wstring:3:도움말  </hp:stringParam></hp:parameters></hp:fieldBegin></hp:ctrl><hp:t>이름 쓰기</hp:t><hp:ctrl><hp:fieldEnd beginIDRef="11" fieldid="627272811"/></hp:ctrl><hp:t> 뒤 </hp:t><hp:ctrl><hp:fieldBegin id="12" type="HYPERLINK" name="" editable="0" dirty="0" zorder="-1" fieldid="627600491"><hp:parameters cnt="2" name=""><hp:integerParam name="Prop">0</hp:integerParam><hp:stringParam name="Command">http\://www.korea.kr;1;0;0;</hp:stringParam></hp:parameters></hp:fieldBegin></hp:ctrl><hp:t>누리집</hp:t><hp:ctrl><hp:fieldEnd beginIDRef="12" fieldid="627600491"/></hp:ctrl><hp:ctrl><hp:bookmark name="첫째"/></hp:ctrl><hp:t>가<hp:markpenBegin color="#FFFF00"/>나다<hp:markpenEnd/></hp:t><hp:ctrl><hp:fieldBegin id="13" type="CLICK_HERE" name="주소" editable="1" dirty="1" zorder="-1" fieldid="627272811"><hp:parameters cnt="2" name=""><hp:integerParam name="Prop">9</hp:integerParam><hp:stringParam name="Command" xml:space="preserve">Clickhere:set:43:Direction:wstring:2:주소 HelpState:wstring:0:  </hp:stringParam></hp:parameters></hp:fieldBegin></hp:ctrl><hp:t>서울</hp:t>"##,
    r##"<hp:t>종로</hp:t><hp:ctrl><hp:fieldEnd beginIDRef="13" fieldid="627272811"/></hp:ctrl><hp:t>마침</hp:t>"##,
);

/// 여러 가지가 하나씩 든 문서. 명령의 예시는 모두 이 문서에서 부를 수 있다.
///
/// 1~3번 문단은 글(3번에는 번호가 있다), 4번은 캡션이 있는 3행 3열 표(첫 줄의 두 칸과 마지막 열의 두 칸을 합쳤다. 칸의 너비는 3000, 2000, 4000이고 줄의 높이는 1200, 1200, 1500이다), 5번은 그림과 글상자, 6번은 각주, 7번은 글이다. `more`는 그 뒤의 문단들이다. 스타일은 "바탕글"과 "제목"이다.
pub fn workshop_bytes(more: &[&str]) -> Vec<u8> {
    let cell = |text: &str, row: u16, column: u16, tall: u16, wide: u16| {
        format!(
            r#"<hp:tc header="0" hasMargin="0" borderFillIDRef="1">{}<hp:cellAddr colAddr="{column}" rowAddr="{row}"/><hp:cellSpan colSpan="{wide}" rowSpan="{tall}"/><hp:cellSz width="{}" height="{}"/><hp:cellMargin left="100" right="100" top="100" bottom="100"/></hp:tc>"#,
            inner(text),
            [3000, 2000, 4000][usize::from(column)..usize::from(column + wide)]
                .iter()
                .sum::<i32>(),
            [1200, 1200, 1500][usize::from(row)..usize::from(row + tall)]
                .iter()
                .sum::<i32>()
        )
    };
    let place = r#"<hp:sz width="9000" widthRelTo="ABSOLUTE" height="3900" heightRelTo="ABSOLUTE" protect="0"/><hp:pos treatAsChar="1" affectLSpacing="0" flowWithText="1" allowOverlap="0" holdAnchorAndSO="0" vertRelTo="PARA" horzRelTo="PARA" vertAlign="TOP" horzAlign="LEFT" vertOffset="0" horzOffset="0"/><hp:outMargin left="0" right="0" top="0" bottom="0"/>"#;
    let table = format!(
        r#"<hp:tbl id="1" numberingType="TABLE" textWrap="TOP_AND_BOTTOM" pageBreak="CELL" repeatHeader="1" rowCnt="3" colCnt="3" cellSpacing="0" borderFillIDRef="1">{place}<hp:caption side="BOTTOM" fullSz="0" width="9000" gap="850" lastWidth="9000">{}</hp:caption><hp:inMargin left="100" right="100" top="100" bottom="100"/><hp:tr>{}{}</hp:tr><hp:tr>{}{}</hp:tr><hp:tr>{}{}{}</hp:tr></hp:tbl>"#,
        inner("표 이름"),
        cell("이름", 0, 0, 1, 2),
        cell("비고", 0, 2, 2, 1),
        cell("성진", 1, 0, 1, 1),
        cell("서울", 1, 1, 1, 1),
        cell("", 2, 0, 1, 1),
        cell("부산", 2, 1, 1, 1),
        cell("없음", 2, 2, 1, 1),
    );
    let place = place.replace("9000", "3000").replace("3900", "1500");
    let shape = r#"<hp:offset x="0" y="0"/><hp:orgSz width="3000" height="1500"/><hp:curSz width="3000" height="1500"/><hp:flip horizontal="0" vertical="0"/><hp:rotationInfo angle="0" centerX="1500" centerY="750"/>"#;
    let picture = format!(
        r#"<hp:pic id="2" numberingType="PICTURE" textWrap="TOP_AND_BOTTOM">{shape}<hp:imgRect><hc:pt0 x="0" y="0"/><hc:pt1 x="3000" y="0"/><hc:pt2 x="3000" y="1500"/><hc:pt3 x="0" y="1500"/></hp:imgRect><hp:imgClip left="0" right="3000" top="0" bottom="1500"/><hp:imgDim dimwidth="3000" dimheight="1500"/><hc:img binaryItemIDRef="image1" bright="0" contrast="0" effect="REAL_PIC" alpha="0"/>{place}</hp:pic>"#
    );
    let text_box = format!(
        r##"<hp:rect id="3" numberingType="PICTURE" textWrap="TOP_AND_BOTTOM" ratio="0">{shape}<hp:lineShape color="#000000" width="33" style="SOLID" endCap="FLAT"/><hp:drawText lastWidth="3000">{}<hp:textMargin left="283" right="283" top="283" bottom="283"/></hp:drawText><hc:pt0 x="0" y="0"/><hc:pt1 x="3000" y="0"/><hc:pt2 x="3000" y="1500"/><hc:pt3 x="0" y="1500"/>{place}</hp:rect>"##,
        inner("상자")
    );
    let bodies = [
        "<hp:t>가나다라마</hp:t>".to_owned(),
        "<hp:t>바사 아자차</hp:t>".into(),
        "<hp:t>카타 파하</hp:t>".into(),
        table,
        format!("<hp:t>그림</hp:t>{picture}<hp:t>상자</hp:t>{text_box}"),
        format!(
            r#"<hp:t>주석</hp:t><hp:ctrl><hp:footNote>{}</hp:footNote></hp:ctrl><hp:t>뒤</hp:t>"#,
            // 각주에 다른 정렬을 적은 한글 문서는 없고, 형식을 바꾸면 잃었다고 말한다.
            inner("각주").replace("CENTER", "TOP")
        ),
        "<hp:t>끝</hp:t>".into(),
    ];
    let paragraphs: Vec<(&str, &[(usize, i32)])> = bodies
        .iter()
        .map(|body| &body[..])
        .chain(more.iter().copied())
        .map(|body| (body, &[][..]))
        .collect();
    let line = r##"type="SOLID" width="0.12 mm" color="#000000""##;
    let head = format!(
        r##"<hh:refList><hh:borderFills itemCnt="1"><hh:borderFill id="1"><hh:leftBorder {line}/><hh:rightBorder {line}/><hh:topBorder {line}/><hh:bottomBorder {line}/></hh:borderFill></hh:borderFills><hh:charProperties itemCnt="2"><hh:charPr id="0" height="1000"/><hh:charPr id="1" height="1400"><hh:bold/></hh:charPr></hh:charProperties><hh:tabProperties itemCnt="1"><hh:tabPr id="0"/></hh:tabProperties><hh:numberings itemCnt="1"><hh:numbering id="1" start="1"><hh:paraHead start="1" level="1" align="LEFT" useInstWidth="1" autoIndent="1" numFormat="DIGIT">^1.</hh:paraHead><hh:paraHead start="1" level="2" align="LEFT" useInstWidth="1" autoIndent="1" numFormat="HANGUL_SYLLABLE">^2.</hh:paraHead></hh:numbering></hh:numberings><hh:paraProperties itemCnt="2"><hh:paraPr id="0" tabPrIDRef="0"><hh:align horizontal="LEFT"/><hh:breakSetting breakNonLatinWord="KEEP_WORD"/><hh:lineSpacing type="PERCENT" value="160"/></hh:paraPr><hh:paraPr id="1" tabPrIDRef="0"><hh:align horizontal="LEFT"/><hh:heading type="NUMBER" idRef="1" level="0"/><hh:breakSetting breakNonLatinWord="KEEP_WORD"/><hh:lineSpacing type="PERCENT" value="160"/></hh:paraPr></hh:paraProperties><hh:styles itemCnt="2"><hh:style id="0" type="PARA" name="바탕글" engName="Normal" paraPrIDRef="0" charPrIDRef="0" nextStyleIDRef="0" langID="1042" lockForm="0"/><hh:style id="1" type="PARA" name="제목" engName="Title" paraPrIDRef="0" charPrIDRef="1" nextStyleIDRef="0" langID="1042" lockForm="0"/></hh:styles></hh:refList>"##
    );
    // 첫 문단만 굵은 14pt고, 셋째 문단에만 번호가 있다.
    let shaped = |section: String| {
        let bold = section.replacen(r#"charPrIDRef="0""#, r#"charPrIDRef="1""#, 1);
        bold.replace(r#"<hp:p id="2" paraPrIDRef="0""#, r#"<hp:p id="2" paraPrIDRef="1""#)
    };
    package(&head, &hwpx_section(&paragraphs, shaped))
}

pub fn workshop() -> Session {
    Session::from_bytes(&workshop_bytes(&[]), fonts()).unwrap()
}

/// `workshop`에 필드가 든 8번과 9번 문단(`FIELDS`)을 더한 것
pub fn workshop_with_fields() -> Session {
    Session::from_bytes(&workshop_bytes(&[FIELDS.0, FIELDS.1]), fonts()).unwrap()
}

/// 예시를 부르기 전에 있어야 하는 것. 시험용 표에는 더할 수가 없고, 표는 하나뿐이다.
pub fn prepare(session: &mut Session, command: &str) {
    // 이 명령은 방금 만든 빈 문서에서만 된다.
    if command == "document.start" {
        *session = Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    }
    if command == "table.sum" {
        let own = serde_json::json!({ "find": { "text": "성진" }, "replace": "12", "from": "s1/p4/t1/r2c1/p1", "to": "s1/p4/t1/r2c1/p1" });
        session.run("text.replace", own).unwrap();
    }
    if command == "table.copy_look" {
        let own = serde_json::json!({ "at": "s1/p7@0", "rows": 4, "columns": 2 });
        session.run("table.create", own).unwrap();
    }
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

/// 꾸러미 안의 글 파일(`.xml`, `.hpf`)마다 `change`로 고치고 `more`(이름, 글)를 더한 hwpx
pub fn patched(bytes: &[u8], change: impl Fn(String) -> String, more: &[(&str, &str)]) -> Vec<u8> {
    let mut old = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut new = zip::ZipWriter::new(Cursor::new(vec![]));
    let options = zip::write::SimpleFileOptions::default();
    for at in 0..old.len() {
        let mut file = old.by_index(at).unwrap();
        let name = file.name().unwrap().into_owned();
        let mut own = vec![];
        std::io::Read::read_to_end(&mut file, &mut own).unwrap();
        if name.ends_with(".xml") || name.ends_with(".hpf") {
            own = change(String::from_utf8(own).unwrap()).into_bytes();
        }
        new.start_file(name, options).unwrap();
        new.write_all(&own).unwrap();
    }
    for (name, own) in more {
        new.start_file(*name, options).unwrap();
        new.write_all(own.as_bytes()).unwrap();
    }
    new.finish().unwrap().into_inner()
}
