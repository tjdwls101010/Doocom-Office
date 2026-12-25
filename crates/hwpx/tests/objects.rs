//! 표·개체·번호·구역 설정의 쓰기. 기대하는 XML은 한글이 저장한 개발용 문서에서 떼어 온 요소이고(글만 짧게 바꿨다), 바꾼 값의 기대값은 그 요소에서 바뀌어야 할 글자만 바꾼 것이다.

#![allow(clippy::unwrap_used)]

use doocom_geom::{color::Color, unit::HwpUnit};
use doocom_hwpx::{Opened, read, validate, write};
use doocom_model::{
    columns::{ColumnKind, ColumnWidth, ColumnWidths, Columns},
    document::{Document, PageSetup, Section},
    frame::{Area, Extent, Frame, TextWrap},
    number::{AutoNumber, HeaderFooter, MasterPage, MasterPages, NumberKind, PageEdge, Pages},
    object::{
        Arrow, ArrowKind, ArrowSize, Embedded, Line, LineAlignment, LineCap, Object, Picture, Shape, ShapeKind, Size,
    },
    paragraph::{Control, ControlKind, Inline, List, ListRole, NoteKind, Paragraph, Setting},
    position::ParagraphPath,
    resource::{Resource, ResourceData},
    save::SaveReport,
    section_setup::Binding,
    stored_layout::SettledLayout,
    style::{
        Border, BorderFill, BorderFillId, CharShape, FontFace, Gradient, GradientKind, Image, ImageEffect, LineKind,
        NamedStyle, ParaShape, PerScript, ResourceId, StyleKind, Styles, TabStops,
    },
    table::{Cell, CellAlignment, Sides, Table, TableBreak, TextDirection},
};
use std::{
    io::{Cursor, Read, Write},
    sync::Arc,
};

const HEADER: &str = r##"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?><hh:head xmlns:hh="http://www.hancom.co.kr/hwpml/2011/head" version="1.5" secCnt="1"><hh:refList><hh:borderFills itemCnt="2"><hh:borderFill id="1" threeD="0" shadow="0" centerLine="NONE" breakCellSeparateLine="0"><hh:leftBorder type="NONE" width="0.1 mm" color="#000000"/></hh:borderFill><hh:borderFill id="2" threeD="0" shadow="0" centerLine="NONE" breakCellSeparateLine="0"><hh:leftBorder type="SOLID" width="0.1 mm" color="#000000"/></hh:borderFill></hh:borderFills><hh:charProperties itemCnt="1"><hh:charPr id="0" height="1000" textColor="#000000"/></hh:charProperties></hh:refList></hh:head>"##;
const CONTENT: &str = r#"<opf:package xmlns:opf="http://www.idpf.org/2007/opf/"><opf:metadata><opf:title/></opf:metadata><opf:manifest><opf:item id="header" href="Contents/header.xml" media-type="application/xml"/><opf:item id="image1" href="BinData/image1.png" media-type="image/png" isEmbeded="1"/><opf:item id="ole1" href="BinData/ole1.ole" media-type="application/ole" isEmbeded="0"/><opf:item id="section0" href="Contents/section0.xml" media-type="application/xml"/><opf:item id="scripts" href="Scripts/a.js" media-type="application/x-javascript"/></opf:manifest><opf:spine><opf:itemref idref="header" linear="yes"/><opf:itemref idref="section0" linear="yes"/><opf:itemref idref="scripts" linear="yes"/></opf:spine></opf:package>"#;
const OPEN: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?><hs:sec xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph" xmlns:hc="http://www.hancom.co.kr/hwpml/2011/core">"#;
const CLOSE: &str = "</hs:sec>";
const TEXT: &str = r#"<hp:p id="2147483648" paraPrIDRef="0" styleIDRef="0" pageBreak="0" columnBreak="0" merged="0"><hp:run charPrIDRef="0"><hp:t>글</hp:t></hp:run></hp:p>"#;
const LIST: &str = r#"<hp:subList id="" textDirection="HORIZONTAL" lineWrap="BREAK" vertAlign="TOP" linkListIDRef="0" linkListNextIDRef="0" textWidth="0" textHeight="0" hasTextRef="0" hasNumRef="0">"#;
/// 묶음 밖의 개체가 맨 뒤에 갖는 것
const PLACE: &str = r#"<hp:sz width="3850" widthRelTo="ABSOLUTE" height="1440" heightRelTo="ABSOLUTE" protect="0"/><hp:pos treatAsChar="0" affectLSpacing="0" flowWithText="0" allowOverlap="1" holdAnchorAndSO="0" vertRelTo="PAPER" horzRelTo="COLUMN" vertAlign="TOP" horzAlign="LEFT" vertOffset="2229" horzOffset="4294964867"/><hp:outMargin left="0" right="0" top="0" bottom="0"/>"#;
const LINE: &str = r##"<hp:lineShape color="#000000" width="33" style="SOLID" endCap="FLAT" headStyle="ARROW" tailStyle="NORMAL" headfill="1" tailfill="1" headSz="MEDIUM_LARGE" tailSz="SMALL_SMALL" outlineStyle="NORMAL" alpha="0"/>"##;
const NO_SHADOW: &str = r##"<hp:shadow type="NONE" color="#B2B2B2" offsetX="0" offsetY="0" alpha="0"/>"##;
const SECTION: &str = r##"<hp:secPr id="" textDirection="HORIZONTAL" spaceColumns="1134" tabStop="8000" tabStopVal="4000" tabStopUnit="HWPUNIT" outlineShapeIDRef="0" memoShapeIDRef="0" textVerticalWidthHead="0" masterPageCnt="0"><hp:grid lineGrid="0" charGrid="0" wonggojiFormat="0"/><hp:startNum pageStartsOn="BOTH" page="0" pic="0" tbl="0" equation="0"/><hp:visibility hideFirstHeader="0" hideFirstFooter="0" hideFirstMasterPage="0" border="SHOW_ALL" fill="SHOW_ALL" hideFirstPageNum="0" hideFirstEmptyLine="0" showLineNumber="0"/><hp:lineNumberShape restartType="0" countBy="0" distance="0" startNumber="0"/><hp:pagePr landscape="WIDELY" width="59528" height="84186" gutterType="LEFT_RIGHT"><hp:margin header="4252" footer="4250" gutter="100" left="11338" right="5669" top="5668" bottom="4251"/></hp:pagePr><hp:footNotePr><hp:autoNumFormat type="DIGIT" userChar="" prefixChar="" suffixChar=")" supscript="0"/><hp:noteLine length="-1" type="SOLID" width="0.12 mm" color="#000000"/><hp:noteSpacing betweenNotes="283" belowLine="567" aboveLine="850"/><hp:numbering type="CONTINUOUS" newNum="1"/><hp:placement place="EACH_COLUMN" beneathText="0"/></hp:footNotePr><hp:endNotePr><hp:autoNumFormat type="DIGIT" userChar="" prefixChar="" suffixChar=")" supscript="0"/><hp:noteLine length="14692344" type="SOLID" width="0.12 mm" color="#000000"/><hp:noteSpacing betweenNotes="0" belowLine="567" aboveLine="850"/><hp:numbering type="CONTINUOUS" newNum="1"/><hp:placement place="END_OF_DOCUMENT" beneathText="0"/></hp:endNotePr><hp:pageBorderFill type="BOTH" borderFillIDRef="1" textBorder="PAPER" headerInside="0" footerInside="0" fillArea="PAPER"><hp:offset left="1417" right="1417" top="1417" bottom="1417"/></hp:pageBorderFill><hp:pageBorderFill type="EVEN" borderFillIDRef="2" textBorder="CONTENT" headerInside="1" footerInside="0" fillArea="PAGE"><hp:offset left="1417" right="1417" top="1417" bottom="1417"/></hp:pageBorderFill><hp:pageBorderFill type="ODD" borderFillIDRef="1" textBorder="PAPER" headerInside="0" footerInside="0" fillArea="PAPER"><hp:offset left="1417" right="1417" top="1417" bottom="1417"/></hp:pageBorderFill></hp:secPr>"##;

fn open_with(section: &str, extra: &[(&str, &str)]) -> Opened {
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    let own = [
        ("Contents/header.xml", HEADER),
        ("Contents/section0.xml", section),
        ("Contents/content.hpf", CONTENT),
        ("BinData/image1.png", "그림"),
        ("BinData/ole1.ole", "저장소"),
        ("Chart/chart1.xml", "<c:chartSpace/>"),
    ];
    let kept = own
        .iter()
        .filter(|(name, _)| !extra.iter().any(|(known, _)| known == name));
    for (name, body) in kept.chain(extra) {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    read(&zip.finish().unwrap().into_inner()).unwrap()
}

/// 문단 하나의 `run` 하나에 이것들이 든 문서
fn open(run: &str) -> Opened {
    open_with(&format!("{OPEN}{}{CLOSE}", paragraph_of(run)), &[])
}

fn paragraph_of(run: &str) -> String {
    format!(
        r#"<hp:p id="0" paraPrIDRef="0" styleIDRef="0" pageBreak="0" columnBreak="0" merged="0"><hp:run charPrIDRef="0">{run}</hp:run></hp:p>"#
    )
}

fn parts(file: &[u8]) -> Vec<String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let names = (0..zip.len()).map(|at| zip.by_index(at).unwrap().name().unwrap().into_owned());
    names.collect()
}

fn part(file: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut out = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut out).unwrap();
    out
}

fn save(opened: &Opened, document: &Document) -> (Vec<u8>, SaveReport) {
    let (source, inventory) = (Some(&opened.source), Some(&opened.inventory));
    write(document, &SettledLayout::default(), source, inventory).unwrap()
}

/// `at`에 있는 컨트롤만 바꾸어 저장한 첫 구역과 보고
fn changed(opened: &Opened, at: usize, change: impl FnOnce(&mut Control)) -> (String, SaveReport) {
    let mut document = opened.document.clone();
    change(first(&mut document).control_mut(at).unwrap());
    let (file, report) = save(opened, &document);
    (part(&file, "Contents/section0.xml"), report)
}

fn first(document: &mut Document) -> &mut Paragraph {
    Arc::make_mut(&mut Arc::make_mut(&mut document.sections[0]).paragraphs[0])
}

/// 구역의 글이 이 문단들과 같은지 본다. 다르면 처음 다른 곳만 보인다.
fn assert_section(xml: &str, paragraphs: &str) {
    let expected = format!("{OPEN}{paragraphs}{CLOSE}");
    let same = xml.chars().zip(expected.chars()).take_while(|(a, b)| a == b).count();
    let near = |text: &str| text.chars().skip(same.saturating_sub(40)).take(200).collect::<String>();
    assert!(
        xml == expected,
        "\n  적은 것: {}\n  기대한 것: {}",
        near(xml),
        near(&expected)
    );
}

/// 문서에서 겹치지 않게 지은 번호는 지운다.
fn without_ids(xml: &str) -> String {
    let mut out = xml.to_owned();
    for name in [" id=\"", " instId=\""] {
        let mut pieces = out.split(name);
        let head = pieces.next().unwrap().to_owned();
        out = pieces.fold(head, |out, piece| {
            let rest = piece.split_once('"').unwrap().1;
            format!("{out}{name}\"{rest}")
        });
    }
    out
}

fn body(size: &str, matrices: &str) -> String {
    format!(
        r#"{size}<hp:flip horizontal="0" vertical="1"/><hp:rotationInfo angle="0" centerX="502" centerY="484" rotateimage="1"/><hp:renderingInfo>{matrices}</hp:renderingInfo>"#
    )
}

const ONE: &str = r#"<hc:transMatrix e1="1" e2="0" e3="-1431" e4="0" e5="1" e6="67"/><hc:scaMatrix e1="12.57" e2="0" e3="-172" e4="0" e5="0.8" e6="0"/><hc:rotMatrix e1="0.707107" e2="-0.707107" e3="1145.724365" e4="0.707107" e5="0.707107" e6="0"/>"#;
const TWO: &str = r#"<hc:transMatrix e1="1" e2="0" e3="5940" e4="0" e5="1" e6="0"/><hc:scaMatrix e1="1" e2="0" e3="0" e4="0" e5="1" e6="0"/><hc:rotMatrix e1="1" e2="0" e3="0" e4="0" e5="1" e6="0"/><hc:scaMatrix e1="0.8" e2="0" e3="0" e4="0" e5="0.958333" e6="0"/><hc:rotMatrix e1="1" e2="0" e3="0" e4="0" e5="1" e6="0"/>"#;

fn attributes(counted: &str, level: usize, instance: u32) -> String {
    let (order, wrap) = if level == 0 {
        (513, "IN_FRONT_OF_TEXT")
    } else {
        (0, "TOP_AND_BOTTOM")
    };
    format!(
        r#"id="0" zOrder="{order}" numberingType="{counted}" textWrap="{wrap}" textFlow="BOTH_SIDES" lock="0" dropcapstyle="None" href="" groupLevel="{level}" instid="{instance}""#
    )
}

/// 맨 바깥 개체 하나. `own`은 이 종류에만 있는 속성이고 `inside`는 크기와 행렬 뒤에 오는 것이다.
fn object(tag: &str, own: &str, inside: &str) -> String {
    let size =
        r#"<hp:offset x="4294965865" y="67"/><hp:orgSz width="832" height="968"/><hp:curSz width="1257" height="0"/>"#;
    let (head, body) = (attributes("PICTURE", 0, 448_354_835), body(size, ONE));
    format!("<hp:{tag} {head}{own}>{body}{inside}{PLACE}</hp:{tag}>")
}

fn table(rows: &str, cells: &str) -> String {
    format!(
        r#"<hp:tbl id="0" zOrder="3" numberingType="TABLE" textWrap="SQUARE" textFlow="LARGEST_ONLY" lock="0" dropcapstyle="None" pageBreak="TABLE" repeatHeader="1" rowCnt="{rows}" colCnt="2" cellSpacing="198" borderFillIDRef="2" noAdjust="1">{PLACE}<hp:caption side="TOP" fullSz="0" width="8504" gap="-283" lastWidth="3850">{LIST}{TEXT}</hp:subList></hp:caption><hp:inMargin left="510" right="510" top="141" bottom="141"/><hp:cellzoneList><hp:cellzone startRowAddr="0" startColAddr="0" endRowAddr="0" endColAddr="1" borderFillIDRef="2"/></hp:cellzoneList>{cells}</hp:tbl>"#
    )
}

fn cell(name: &str, row: u16, column: u16, text: &str) -> String {
    let list = LIST
        .replace("BREAK", "SQUEEZE")
        .replace("TOP", "CENTER")
        .replace("HORIZONTAL", "VERTICALALL");
    format!(
        r#"<hp:tc name="{name}" header="0" hasMargin="1" protect="1" editable="0" dirty="0" borderFillIDRef="2">{list}{text}</hp:subList><hp:cellAddr colAddr="{column}" rowAddr="{row}"/><hp:cellSpan colSpan="1" rowSpan="1"/><hp:cellSz width="3719" height="2776"/><hp:cellMargin left="708" right="4294967295" top="0" bottom="0"/></hp:tc>"#
    )
}

fn text(own: &str) -> String {
    TEXT.replace("글", own)
}

/// 한글이 쓰는 꼴의 요소들. 이름표를 떼고 모델만으로 다시 적어도 글자까지 같아야 한다.
fn elements() -> Vec<String> {
    let child = |tag: &str, own: &str, inside: &str| {
        let size =
            r#"<hp:offset x="5940" y="0"/><hp:orgSz width="4200" height="1440"/><hp:curSz width="0" height="0"/>"#;
        let (head, body) = (attributes("NONE", 1, 978_451_952), body(size, TWO));
        format!("<hp:{tag} {head}{own}>{body}{inside}</hp:{tag}>")
    };
    let line = format!(r#"{LINE}{NO_SHADOW}<hc:startPt x="0" y="0"/><hc:endPt x="4200" y="-1440"/>"#);
    let image = r#"<hp:imgRect><hc:pt0 x="0" y="0"/><hc:pt1 x="6000" y="0"/><hc:pt2 x="6000" y="2640"/><hc:pt3 x="0" y="2640"/></hp:imgRect><hp:imgClip left="10" right="7500" top="20" bottom="3300"/><hp:inMargin left="1" right="2" top="3" bottom="4"/><hp:imgDim dimwidth="7500" dimheight="3300"/><hp:effects/>"#;
    let picture = r#"<hc:img binaryItemIDRef="image1" bright="-5" contrast="8" effect="GRAY_SCALE" alpha="127"/>"#;
    let boxed = r##"<hc:fillBrush><hc:gradation type="RADIAL" angle="0" centerX="50" centerY="50" step="50" colorNum="2" stepCenter="50" alpha="0"><hc:color value="#C8CCF8"/><hc:color value="#FFFFFF"/></hc:gradation></hc:fillBrush><hp:shadow type="PARELLEL_RIGHTBOTTOM" color="#B2B2B2" offsetX="-283" offsetY="283" alpha="127"/>"##;
    let corners = r#"<hc:pt0 x="0" y="0"/><hc:pt1 x="832" y="0"/><hc:pt2 x="832" y="968"/><hc:pt3 x="0" y="968"/>"#;
    let own = format!(
        r#"<hp:drawText lastWidth="45880" name="" editable="0">{LIST}{TEXT}</hp:subList><hp:textMargin left="284" right="283" top="282" bottom="281"/></hp:drawText>"#
    );
    let connector = r#"<hp:startPt x="0" y="0" subjectIDRef="978451952" subjectIdx="2"/><hp:endPt x="100" y="100" subjectIDRef="0" subjectIdx="0"/><hp:controlPoints><hp:point x="0" y="0" type="3"/><hp:point x="100" y="0" type="26"/></hp:controlPoints>"#;
    let ellipse = r#"<hc:center x="416" y="484"/><hc:ax1 x="832" y="484"/><hc:ax2 x="416" y="0"/><hc:start1 x="7" y="0"/><hc:end1 x="14" y="-1"/><hc:start2 x="7" y="0"/><hc:end2 x="14" y="-1"/>"#;
    let equation = |space: &str, script: &str| {
        format!(
            r##"<hp:equation id="0" zOrder="13" numberingType="EQUATION" textWrap="TOP_AND_BOTTOM" textFlow="BOTH_SIDES" lock="0" dropcapstyle="None" version="Equation Version 60" baseLine="72" textColor="#FF0000" baseUnit="900" lineMode="CHAR" font="HYhwpEQ">{PLACE}<hp:script{space}>{script}</hp:script></hp:equation>"##
        )
    };
    let running = |tag: &str, pages: &str, place: &str, height: u32| {
        let list = LIST.replace("TOP", place).replace(
            r#"textWidth="0" textHeight="0""#,
            // 59528 - 11338 - 5669 - 100
            &format!(r#"textWidth="42421" textHeight="{height}""#),
        );
        format!(r#"<hp:ctrl><hp:{tag} id="0" applyPageType="{pages}">{list}{TEXT}</hp:subList></hp:{tag}></hp:ctrl>"#)
    };
    let numbered = |tag: &str, kind: &str, characters: &str, format: &str| {
        let number = format!(
            r#"<hp:ctrl><hp:autoNum num="16" numType="{kind}"><hp:autoNumFormat {format} supscript="0"/></hp:autoNum></hp:ctrl>"#
        );
        let inside = paragraph_of(&format!("{number}<hp:t> 5</hp:t>"));
        format!(
            r#"<hp:ctrl><hp:{tag} number="16" {characters} instId="0">{LIST}{inside}</hp:subList></hp:{tag}></hp:ctrl>"#
        )
    };
    let chart = |tag: &str, own: &str, inside: &str| {
        let head = r#"id="0" zOrder="4" numberingType="PICTURE" textWrap="SQUARE" textFlow="BOTH_SIDES" lock="0" dropcapstyle="None""#;
        format!("<hp:{tag} {head} {own}>{inside}{PLACE}</hp:{tag}>")
    };
    let size =
        r#"<hp:offset x="4294965865" y="67"/><hp:orgSz width="7200" height="7200"/><hp:curSz width="0" height="0"/>"#;
    let old = format!(
        r##"{}<hc:extent x="7200" y="7200"/>{}"##,
        body(size, ONE),
        LINE.replace("ARROW", "NORMAL").replace("MEDIUM_LARGE", "SMALL_SMALL")
    );
    let old = chart(
        "ole",
        r#"href="" groupLevel="0" instid="5" objectType="EMBEDDED" binaryItemIDRef="ole1" hasMoniker="0" drawAspect="ICON" eqBaseLine="86""#,
        &old,
    );
    vec![
        object("line", r#" isReverseHV="1""#, &line),
        object(
            "connectLine",
            r#" type="STROKE_ONEWAY""#,
            &format!("{LINE}{NO_SHADOW}{connector}"),
        ),
        object("rect", r#" ratio="10""#, &format!("{LINE}{boxed}{own}{corners}")),
        object(
            "ellipse",
            r#" intervalDirty="0" hasArcPr="1" arcType="PIE""#,
            &format!("{LINE}{NO_SHADOW}{ellipse}"),
        ),
        object(
            "polygon",
            "",
            &format!(r#"{LINE}{NO_SHADOW}<hc:pt x="0" y="0"/><hc:pt x="161" y="-278"/><hc:pt x="0" y="0"/>"#),
        ),
        object(
            "curve",
            "",
            &format!(
                r#"{LINE}{NO_SHADOW}<hp:seg type="CURVE" x1="1682" y1="0" x2="6" y2="5462"/><hp:seg type="LINE" x1="6" y1="5462" x2="2241" y2="11110"/>"#
            ),
        ),
        object("pic", r#" reverse="0""#, &format!("{picture}{image}")),
        object("pic", r#" reverse="0""#, &format!("{picture}{LINE}{image}")),
        object(
            "container",
            "",
            &format!(
                "{}{}",
                child("line", r#" isReverseHV="0""#, &line),
                child("rect", r#" ratio="0""#, &format!("{LINE}{NO_SHADOW}{own}{corners}"))
                    .replace(r#"instid="978451952""#, r#"instid="978451953""#)
            ),
        ),
        format!(
            r#"<hp:switch><hp:case hp:required-namespace="http://www.hancom.co.kr/hwpml/2016/ooxmlchart">{}</hp:case><hp:default>{old}</hp:default></hp:switch>"#,
            chart("chart", r#"chartIDRef="Chart/chart1.xml""#, "")
        ),
        old,
        equation("", "LEFT ( {2 ^{sqrt {3}}} over {2} RIGHT ) &lt; 1"),
        equation(r#" xml:space="preserve""#, " log_2 ` 96 "),
        table(
            "2",
            &format!(
                "<hp:tr>{}{}</hp:tr><hp:tr>{}{}</hp:tr>",
                cell("", 0, 0, TEXT),
                cell("", 0, 1, TEXT),
                cell("", 1, 0, TEXT),
                cell("", 1, 1, TEXT)
            ),
        ),
        r##"<hp:ctrl><hp:colPr id="" type="NEWSPAPER" layout="MIRROR" colCount="2" sameSz="1" sameGap="850"><hp:colLine type="SOLID" width="0.12 mm" color="#000000"/></hp:colPr></hp:ctrl>"##.into(),
        r#"<hp:ctrl><hp:colPr id="" type="PARALLEL" layout="LEFT" colCount="1" sameSz="1" sameGap="0"/></hp:ctrl>"#.into(),
        r#"<hp:ctrl><hp:newNum num="23" numType="PICTURE"/></hp:ctrl>"#.into(),
        r#"<hp:ctrl><hp:pageNum pos="OUTSIDE_BOTTOM" formatType="ROMAN_SMALL" sideChar="-"/></hp:ctrl>"#.into(),
        r#"<hp:ctrl><hp:pageNum pos="NONE" formatType="DIGIT" sideChar=""/></hp:ctrl>"#.into(),
        r#"<hp:ctrl><hp:pageHiding hideHeader="1" hideFooter="0" hideMasterPage="1" hideBorder="0" hideFill="1" hidePageNum="0"/></hp:ctrl>"#.into(),
        numbered(
            "endNote",
            "ENDNOTE",
            r#"prefixChar="47928" suffixChar="65289""#,
            r#"type="DIGIT" userChar="" prefixChar="문" suffixChar="）""#,
        ),
        numbered(
            "footNote",
            "FOOTNOTE",
            r#"userChar="42""#,
            r#"type="USER_CHAR" userChar="*" prefixChar="" suffixChar="""#,
        ),
        running("header", "EVEN", "BOTTOM", 4252),
        running("footer", "BOTH", "CENTER", 4250),
    ]
}

#[test]
fn 한글이_쓴_요소를_모델만으로_똑같이_적는다() {
    for element in elements() {
        let opened = open(&format!("{SECTION}{element}<hp:t>뒤</hp:t>"));
        let mut document = opened.document.clone();
        let own = first(&mut document);
        for at in [0, 1] {
            own.control_mut(at).unwrap().source = None;
        }
        let (file, report) = save(&opened, &document);
        assert_eq!(report.lost, Vec::<String>::new(), "{element}");
        let written = without_ids(&part(&file, "Contents/section0.xml"));
        let expected = paragraph_of(&format!("{SECTION}{element}<hp:t>뒤</hp:t>"));
        assert_section(&written, &without_ids(&expected));
    }
}

#[test]
fn 새로_적은_개체의_번호는_겹치지_않는다() {
    let one = &elements()[0].replace("448354835", "1073741824");
    let opened = open(&one.repeat(3));
    let mut document = opened.document.clone();
    for at in [0, 1] {
        let own = first(&mut document).control_mut(at).unwrap();
        own.source = None;
        if let Some(Object::Shape(shape)) = own.object.as_deref_mut() {
            shape.id = 0;
        }
    }
    let (file, _) = save(&opened, &document);
    let xml = part(&file, "Contents/section0.xml");
    let numbers = |name: &str| -> Vec<u32> {
        let own = xml.split(name).skip(1);
        own.map(|own| own.split('"').next().unwrap().parse().unwrap()).collect()
    };
    let mut own = numbers(" instid=\"");
    own.extend(&numbers("<hp:line id=\"")[..2]);
    let count = own.len();
    own.sort_unstable();
    own.dedup();
    assert_eq!((count, own.len()), (5, 5), "{own:?}");

    // 묶음 안의 개체에는 한글이 0을 적는다.
    let opened = open(&elements()[8]);
    let (xml, _) = changed(&opened, 0, |own| own.source = None);
    assert!(
        xml.contains(r#"<hp:line id="0" "#) && xml.contains(r#"<hp:rect id="0" "#),
        "{xml}"
    );
}

/// 한글은 `run`이 개체로 끝나면 빈 `t`를 두고, 번호나 단의 설정으로 끝나면 두지 않는다.
#[test]
fn 새_개체로_끝나는_run에는_빈_글을_둔다() {
    for (element, tail) in [(&elements()[11], "<hp:t/>"), (&elements()[16], "")] {
        let opened = open(element);
        let (xml, _) = changed(&opened, 0, |own| own.source = None);
        assert_section(
            &without_ids(&xml),
            &without_ids(&paragraph_of(&format!("{element}{tail}"))),
        );
    }
}

/// 모델이 모르는 속성과 자식이 있는 요소들과, 바꿀 값과, 바뀌어야 할 글자
#[test]
fn 바뀐_값만_고치고_모르는_것은_남긴다() {
    type Change = fn(&mut Control);
    let odd = |element: &str| {
        let element = element.replacen(r#"lock="0""#, r#"lock="1"  vendor='x'"#, 1);
        element.replacen(PLACE, &format!("{PLACE}<hp:shapeComment>설명</hp:shapeComment>"), 1)
    };
    let own = elements();
    let cases: Vec<(String, Change, &str, &str)> = vec![
        (
            odd(&own[13]),
            |own| own.table.as_mut().unwrap().repeat_header = false,
            r#"repeatHeader="1""#,
            r#"repeatHeader="0""#,
        ),
        (
            odd(&own[13]),
            |own| own.table.as_mut().unwrap().zones.clear(),
            r#"<hp:cellzoneList><hp:cellzone startRowAddr="0" startColAddr="0" endRowAddr="0" endColAddr="1" borderFillIDRef="2"/></hp:cellzoneList>"#,
            "",
        ),
        (
            odd(&own[6]),
            |own| own.frame.as_mut().unwrap().vertical.offset = HwpUnit(-1),
            r#"vertOffset="2229""#,
            r#"vertOffset="4294967295""#,
        ),
        (
            odd(&own[2]),
            |own| {
                shape_of(own).line = None;
            },
            LINE,
            r##"<hp:lineShape color="#000000" width="0" style="NONE" endCap="FLAT" headStyle="NORMAL" tailStyle="NORMAL" headfill="1" tailfill="1" headSz="SMALL_SMALL" tailSz="SMALL_SMALL" outlineStyle="NORMAL" alpha="0"/>"##,
        ),
        (
            odd(&own[2]),
            |own| {
                shape_of(own).shadow = None;
            },
            r##"<hp:shadow type="PARELLEL_RIGHTBOTTOM" color="#B2B2B2" offsetX="-283" offsetY="283" alpha="127"/>"##,
            NO_SHADOW,
        ),
        (
            odd(&own[11]),
            |own| {
                let Some(Object::Equation(equation)) = own.object.as_deref_mut() else {
                    panic!()
                };
                equation.script = "a < b".into();
            },
            "LEFT ( {2 ^{sqrt {3}}} over {2} RIGHT ) &lt; 1",
            "a &lt; b",
        ),
        (
            own[14].replace("<hp:colLine", "<hp:other/><hp:colLine"),
            |own| {
                let Some(Setting::Columns(columns)) = &mut own.setting else {
                    panic!()
                };
                columns.line = None;
            },
            r##"<hp:colLine type="SOLID" width="0.12 mm" color="#000000"/>"##,
            "",
        ),
        (
            own[22].clone(),
            |own| {
                let Some(Setting::HeaderFooter(running)) = &mut own.setting else {
                    panic!()
                };
                running.vertical_alignment = CellAlignment::Top;
            },
            r#"vertAlign="BOTTOM""#,
            r#"vertAlign="TOP""#,
        ),
    ];
    for (element, change, old, new) in cases {
        // 다른 `run`과 빈칸까지 그대로여야 하므로 문단의 나머지도 한글이 쓰지 않는 꼴로 둔다.
        let run = format!("{element}</hp:run><hp:run  charPrIDRef='0'><hp:t>뒤</hp:t>");
        let opened = open(&run);
        let (xml, report) = changed(&opened, 0, change);
        assert_eq!(report.lost, Vec::<String>::new());
        let before = format!("{OPEN}{}{CLOSE}", paragraph_of(&run));
        assert!(before.contains(old), "{old}");
        assert_eq!(xml, before.replacen(old, new, 1));
    }
}

#[test]
fn 묶음의_도형은_차례가_바뀌어도_모르는_것을_지닌다() {
    let element = &elements()[8];
    let start = element.find("<hp:line ").unwrap();
    let middle = element.find("<hp:rect ").unwrap();
    let end = element.find("</hp:rect>").unwrap() + "</hp:rect>".len();
    // 같은 종류의 도형 둘이라 고유 번호로만 가릴 수 있다.
    let one = &element[start..middle];
    let two = one
        .replace("978451952", "7")
        .replace("isReverseHV", "vendor='x' isReverseHV");
    let (head, tail) = (&element[..start], &element[end..]);
    let opened = open(&format!("{head}{one}{two}{tail}"));
    let (xml, report) = changed(&opened, 0, |own| {
        let ShapeKind::Group(children) = &mut shape_of(own).kind else {
            panic!()
        };
        children.reverse();
    });
    assert_eq!(report.lost, Vec::<String>::new());
    assert_section(&xml, &paragraph_of(&format!("{head}{two}{one}{tail}")));
}

#[test]
fn 도형의_종류를_바꿔도_모르는_것을_지닌다() {
    let corners = r#"<hc:pt0 x="0" y="0"/><hc:pt1 x="832" y="0"/><hc:pt2 x="832" y="968"/><hc:pt3 x="0" y="968"/>"#;
    let note = "<hp:shapeComment>설명</hp:shapeComment>";
    let rectangle = |inside: &str| object("rect", r#" ratio="0""#, inside).replace(PLACE, &format!("{PLACE}{note}"));
    let opened = open(&rectangle(&format!("{LINE}{NO_SHADOW}{corners}")));
    let (xml, report) = changed(&opened, 0, |own| {
        let at = |x, y| doocom_model::object::Point {
            x: HwpUnit(x),
            y: HwpUnit(y),
        };
        shape_of(own).kind = ShapeKind::Polygon(vec![at(0, 0), at(5, 6)]);
    });
    assert_eq!(report.lost, Vec::<String>::new());
    let points = r#"<hc:pt x="0" y="0"/><hc:pt x="5" y="6"/>"#;
    let expected = rectangle(&format!("{LINE}{NO_SHADOW}{points}"));
    let expected = expected.replace("hp:rect", "hp:polygon").replace(r#" ratio="0""#, "");
    assert_section(&xml, &paragraph_of(&expected));
}

fn new_paragraph(text: &str) -> Arc<Paragraph> {
    let mut own = Paragraph::new(Default::default(), Default::default(), Default::default());
    own.insert_text(0, text, None);
    Arc::new(own)
}

fn list(role: ListRole, text: &str) -> List {
    List {
        role,
        paragraphs: vec![new_paragraph(text)],
    }
}

/// 네 칸 표의 첫 줄 아래에 줄을 넣고 첫 칸과 넷째 칸을 지운다. 남은 칸은 이름을 그대로 갖는다.
#[test]
fn 칸을_넣고_지워도_짝지은_칸의_모르는_것은_남는다() {
    let cells = format!(
        "<hp:tr>{}{}</hp:tr><hp:tr>{}{}</hp:tr>",
        cell("가", 0, 0, &text("하나")),
        cell("나", 0, 1, &text("둘")),
        cell("다", 1, 0, &text("셋")),
        cell("라", 1, 1, &text("넷"))
    );
    let opened = open(&table("2", &cells));
    let (xml, report) = changed(&opened, 0, |own| {
        let table = own.table.as_deref_mut().unwrap();
        let place = |cell: &Cell, row, column, span| Cell {
            row,
            column,
            column_span: span,
            ..cell.clone()
        };
        let old = table.cells.clone();
        let unnamed = Cell {
            name: String::new(),
            ..old[0].clone()
        };
        table.rows = 3;
        table.cells = vec![
            place(&old[1], 0, 0, 2),
            place(&unnamed, 1, 0, 1),
            place(&unnamed, 1, 1, 1),
            place(&old[2], 2, 0, 2),
        ];
        let (one, three, caption) = (own.lists[1].clone(), own.lists[2].clone(), own.lists[4].clone());
        own.lists = vec![
            one,
            list(ListRole::Cell, "새"),
            list(ListRole::Cell, "칸"),
            three,
            caption,
        ];
    });
    // 지운 칸의 이름은 사용자가 지운 것이라 잃은 것이 아니다.
    assert_eq!(report.lost, Vec::<String>::new());
    let new = |own: &str| text(own).replace("2147483648", "0");
    let wide = |cell: String| cell.replace(r#"colSpan="1""#, r#"colSpan="2""#);
    let rows = format!(
        "<hp:tr>{}</hp:tr><hp:tr>{}{}</hp:tr><hp:tr>{}</hp:tr>",
        wide(cell("나", 0, 0, &text("둘"))),
        cell("", 1, 0, &new("새")),
        cell("", 1, 1, &new("칸")),
        wide(cell("다", 2, 0, &text("셋"))),
    );
    assert_section(&xml, &paragraph_of(&table("3", &rows)));
}

#[test]
fn 안의_글과_틀을_함께_고친다() {
    let cells = format!("<hp:tr>{}{}</hp:tr>", cell("가", 0, 0, TEXT), cell("나", 0, 1, TEXT));
    let opened = open(&table("1", &cells));
    let (xml, report) = changed(&opened, 0, |own| {
        own.table.as_mut().unwrap().cells[1].height = HwpUnit(9);
        Arc::make_mut(&mut own.lists[1].paragraphs[0]).insert_text(1, "씨", None);
    });
    assert_eq!(report.lost, Vec::<String>::new());
    let second = cell("나", 0, 1, &text("글씨")).replace("2776", "9");
    let cells = format!("<hp:tr>{}{second}</hp:tr>", cell("가", 0, 0, TEXT));
    assert_section(&xml, &paragraph_of(&table("1", &cells)));
}

/// 다른 프로그램이 접두사를 다르게 붙이고 뿌리에 `core`를 선언하지 않은 문서
#[test]
fn 파트의_접두사를_따르고_없는_이름_공간은_선언한다() {
    let foreign = |xml: &str| {
        let xml = xml.replace("<hp:", "<ns1:").replace("</hp:", "</ns1:");
        xml.replace("xmlns:hp=", "xmlns:ns1=")
            .replace(r#" xmlns:hc="http://www.hancom.co.kr/hwpml/2011/core""#, "")
    };
    let opened = open_with(&foreign(&format!("{OPEN}{}{CLOSE}", paragraph_of(""))), &[]);
    let donor = open(&elements()[4]);
    let mut own = Control::clone(first(&mut donor.document.clone()).controls().next().unwrap().1);
    own.source = None;
    let mut document = opened.document.clone();
    first(&mut document).insert_inline(0, Inline::Control(Arc::new(own)), None);
    let (file, report) = save(&opened, &document);
    assert_eq!(report.lost, Vec::<String>::new());
    let xml = part(&file, "Contents/section0.xml");
    let polygon = foreign(&elements()[4]).replace(r#"id="0""#, "");
    let polygon = polygon.trim_start_matches("<ns1:polygon ");
    assert!(xml.contains(polygon.trim_start()), "{xml}");
    assert!(xml.contains(r#"xmlns:hc="http://www.hancom.co.kr/hwpml/2011/core""#));
}

fn control(kind: ControlKind) -> Control {
    Control {
        kind,
        pair: None,
        source: None,
        lists: vec![],
        table: None,
        frame: None,
        object: None,
        setting: None,
    }
}

fn frame(width: i32, height: i32) -> Frame {
    Frame {
        width: Extent::Length(HwpUnit(width)),
        height: Extent::Length(HwpUnit(height)),
        margin: Sides::default(),
        as_character: true,
        affects_line_spacing: false,
        wrap: TextWrap::TopAndBottom,
        flow: Default::default(),
        horizontal: Default::default(),
        vertical: Default::default(),
        keep_in_page: true,
        allow_overlap: false,
        keep_with_anchor: false,
        z_order: 0,
        numbering: None,
        caption: None,
        description: String::new(),
        fixed_size: false,
        locked: false,
    }
}

fn picture(resource: u32) -> Control {
    let size = Size {
        width: HwpUnit(7500),
        height: HwpUnit(3300),
    };
    let own = Picture {
        image: Some(Image {
            resource: ResourceId(resource),
            brightness: 0,
            contrast: 0,
            effect: ImageEffect::Original,
        }),
        ..Picture::default()
    };
    let shape = Shape {
        kind: ShapeKind::Picture(Box::new(own)),
        original: size,
        current: size,
        ..Shape::default()
    };
    Control {
        frame: Some(Box::new(frame(7500, 3300))),
        object: Some(Box::new(Object::Shape(shape))),
        ..control(ControlKind::Shape)
    }
}

fn new_table(texts: &[&str]) -> Control {
    let cells = (0..).zip(texts).map(|(column, _)| Cell {
        column,
        row_span: 1,
        column_span: 1,
        width: HwpUnit(1000),
        height: HwpUnit(500),
        ..Cell::default()
    });
    let table = Table {
        rows: 1,
        columns: texts.len() as u16,
        cells: cells.collect(),
        spacing: HwpUnit::ZERO,
        padding: Sides::default(),
        border_fill: None,
        zones: vec![],
        page_break: TableBreak::InsideCells,
        repeat_header: true,
        fixed: false,
        label: None,
    };
    Control {
        table: Some(Box::new(table)),
        frame: Some(Box::new(frame(2000, 500))),
        lists: texts.iter().map(|text| list(ListRole::Cell, text)).collect(),
        ..control(ControlKind::Table)
    }
}

fn new_resource(document: &mut Document, extension: &str, bytes: &[u8]) -> u32 {
    Arc::make_mut(&mut document.resources).push(Resource {
        extension: extension.into(),
        data: ResourceData::New(bytes.into()),
    })
}

/// 한글은 그림과 OLE 개체를 목차에 적고 이름으로 가리킨다. 차트의 자료는 목차에 없다.
#[test]
fn 새_그림과_차트를_파일로_담는다() {
    let opened = open("<hp:t>글</hp:t>");
    let mut document = opened.document.clone();
    let image = new_resource(&mut document, "png", b"new picture");
    let chart = new_resource(&mut document, "xml", b"<c:new/>");
    let storage = new_resource(&mut document, "ole", b"new storage");
    let own = Embedded {
        resource: Some(ResourceId(storage)),
        chart: Some(ResourceId(chart)),
        ..Embedded::default()
    };
    let mut graph = picture(0);
    graph.object = Some(Box::new(Object::Shape(Shape {
        kind: ShapeKind::Embedded(Box::new(own)),
        ..Shape::default()
    })));
    let paragraph = first(&mut document);
    paragraph.insert_inline(0, Inline::Control(Arc::new(picture(image))), None);
    paragraph.insert_inline(1, Inline::Control(Arc::new(graph)), None);
    let (file, report) = save(&opened, &document);
    assert_eq!(report.lost, Vec::<String>::new());
    let content = part(&file, "Contents/content.hpf");
    let xml = part(&file, "Contents/section0.xml");
    let name = |tag: &str| {
        let after = xml.split(tag).nth(1).unwrap();
        after
            .split("IDRef=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap()
            .to_owned()
    };
    let path = |id: &str| {
        let item = content
            .split("<opf:item ")
            .find(|own| own.contains(&format!("id=\"{id}\"")))
            .unwrap();
        item.split("href=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap()
            .to_owned()
    };
    let (image, storage, chart) = (name("<hc:img "), name("<hp:ole "), name("<hp:chart "));
    assert_eq!(part(&file, &path(&image)), "new picture");
    assert_eq!(part(&file, &path(&storage)), "new storage");
    assert_eq!(part(&file, &chart), "<c:new/>");
    assert!(
        chart.starts_with("Chart/chart") && chart != "Chart/chart1.xml",
        "{chart}"
    );
    assert!(!content.contains("chart"), "{content}");
}

/// 0번 테두리는 이 형식에 없다. 보이지 않는 테두리가 모양 표에 없으면 더한다.
#[test]
fn 테두리가_없는_칸은_보이지_않는_테두리를_가리킨다() {
    let only = HEADER.replace(r#"type="NONE" width"#, r#"type="DOT" width"#);
    for (header, expected, count) in [(HEADER, "1", 2), (&only, "3", 3)] {
        let section = format!("{OPEN}{}{CLOSE}", paragraph_of(""));
        let opened = open_with(&section, &[("Contents/header.xml", header)]);
        let mut document = opened.document.clone();
        first(&mut document).insert_inline(0, Inline::Control(Arc::new(new_table(&["가"]))), None);
        let (file, report) = save(&opened, &document);
        assert_eq!(report.lost, Vec::<String>::new());
        let xml = part(&file, "Contents/section0.xml");
        assert_eq!(
            xml.matches(&format!(r#"borderFillIDRef="{expected}""#)).count(),
            2,
            "{xml}"
        );
        assert_eq!(
            read(&file).unwrap().document.styles.border_fills.as_slice().len(),
            count
        );
    }
}

fn lost_of(run: &str, change: impl FnOnce(&mut Control)) -> Vec<String> {
    let opened = open(run);
    changed(&opened, 0, |own| {
        change(own);
        own.source = None;
    })
    .1
    .lost
}

fn shape_of(own: &mut Control) -> &mut Shape {
    match own.object.as_deref_mut() {
        Some(Object::Shape(shape)) => shape,
        _ => panic!(),
    }
}

#[test]
fn 이_형식에_없는_값은_조용히_바꾸지_않고_알린다() {
    let own = elements();
    let lost = |what: &str| vec![format!("구역 1 문단 1: 이 형식에 담지 못한 {what}")];
    // 세로의 기준에 단은 없다.
    let area = lost_of(&own[6], |own| own.frame.as_mut().unwrap().vertical.area = Area::Column);
    assert_eq!(area, lost("개체의 크기와 자리"));
    // 무늬 효과는 이름이 없다.
    let effect = lost_of(&own[6], |own| {
        let ShapeKind::Picture(own) = &mut shape_of(own).kind else {
            panic!()
        };
        own.image.as_mut().unwrap().effect = ImageEffect::Pattern;
    });
    assert_eq!(effect, lost("개체의 내용"));
    // 색이 놓이는 곳은 적지 않는다.
    let gradient = lost_of(&own[2], |own| {
        shape_of(own).fill.gradient = Some(Gradient {
            kind: GradientKind::Linear,
            angle: 0,
            center_x: 0,
            center_y: 0,
            steps: 50,
            step_center: 50,
            stops: vec![(Color::BLACK, Some(0)), (Color::BLACK, Some(10))],
            alpha: 0,
        });
    });
    assert_eq!(gradient, lost("개체의 내용"));
    let effects = own[6].replace("<hp:effects/>", "<hp:effects><hp:glow/></hp:effects>");
    assert_eq!(
        lost_of(&effects, |_| {}),
        lost("그림의 효과(그림자·네온·부드러운 가장자리·반사)")
    );
    let missing = lost_of(&own[6], |own| {
        let ShapeKind::Picture(own) = &mut shape_of(own).kind else {
            panic!()
        };
        own.image.as_mut().unwrap().resource = ResourceId(99);
    });
    assert_eq!(
        missing,
        [
            "구역 1 문단 1: 이 형식에 담지 못한 목록에 없는 그림",
            "구역 1 문단 1: 이 형식에 담지 못한 개체의 내용",
        ]
    );
}

/// 선이 없는 도형과 화살표가 없는 선에도 한글은 화살표의 꼴과 크기를 적어 둔다. 그때까지 보이지 않던 값이 선을 그으면서 되살아나지 않는다.
#[test]
fn 없던_선과_화살표를_그으면_남아_있던_값이_되살아나지_않는다() {
    let line =
        |rest: &str| format!(r##"<hp:lineShape color="#00FF00" width="7" {rest} outlineStyle="NORMAL" alpha="0"/>"##);
    let none = line(
        r#"style="NONE" endCap="ROUND" headStyle="NORMAL" tailStyle="ARROW" headfill="0" tailfill="1" headSz="LARGE_LARGE" tailSz="SMALL_LARGE""#,
    );
    let plain = line(
        r#"style="SOLID" endCap="FLAT" headStyle="NORMAL" tailStyle="NORMAL" headfill="1" tailfill="1" headSz="MEDIUM_MEDIUM" tailSz="MEDIUM_MEDIUM""#,
    );
    let own = &elements()[2];
    assert!(own.contains(LINE));
    let black = Line {
        kind: LineKind::Solid,
        width: HwpUnit(33),
        color: Color::BLACK,
        cap: LineCap::Flat,
        alignment: LineAlignment::Center,
        start: None,
        end: None,
        alpha: 0,
    };
    let arrow = Arrow {
        kind: ArrowKind::Arrow,
        filled: false,
        width: ArrowSize::Small,
        length: ArrowSize::Small,
    };
    let green = Color {
        green: 255,
        ..Color::BLACK
    };
    let with_arrow = Line {
        width: HwpUnit(7),
        color: green,
        end: Some(arrow),
        ..black
    };
    for (old, was, new) in [(none, false, black), (plain, true, with_arrow)] {
        let opened = open(&own.replace(LINE, &old));
        let (xml, report) = changed(&opened, 0, |own| {
            assert_eq!(shape_of(own).line.is_some(), was);
            shape_of(own).line = Some(new);
        });
        assert_eq!(report.lost, Vec::<String>::new());
        let again = open_with(&xml, &[]);
        let (_, control) = again.document.sections[0].paragraphs[0].controls().next().unwrap();
        assert_eq!(shape_of(&mut Control::clone(control)).line, Some(new));
    }
}

/// 구분선이 없는 각주 모양에 남은 굵기와 색도 같다.
#[test]
fn 없던_구분선을_그으면_남아_있던_굵기가_되살아나지_않는다() {
    let old = r##"<hp:noteLine length="-1" type="SOLID" width="0.12 mm" color="#000000"/>"##;
    assert!(SECTION.contains(old));
    let none = r##"<hp:noteLine length="-1" type="NONE" width="0.7 mm" color="#FF0000"/>"##;
    let opened = open(&SECTION.replacen(old, none, 1));
    let mut document = opened.document.clone();
    let setup = &mut Arc::make_mut(&mut document.sections[0]).setup;
    let plain = Border {
        kind: LineKind::Solid,
        width: 0,
        color: Color::BLACK,
    };
    assert_eq!(setup.footnotes.line, None);
    setup.footnotes.line = Some(plain);
    let (file, report) = save(&opened, &document);
    assert_eq!(report.lost, Vec::<String>::new());
    let again = read(&file).unwrap().document;
    assert_eq!(again.sections[0].setup.footnotes.line, Some(plain));
}

/// 원본이 있는 그림은 값을 바꿔도 효과를 잃지 않는다.
#[test]
fn 값을_바꿔도_그림의_효과는_남는다() {
    let element = elements()[6].replace("<hp:effects/>", r#"<hp:effects><hp:glow alpha="1"/></hp:effects>"#);
    let opened = open(&element);
    let (xml, report) = changed(&opened, 0, |own| shape_of(own).flip.horizontal = true);
    assert_eq!(report.lost, Vec::<String>::new());
    let expected = element.replace(r#"horizontal="0""#, r#"horizontal="1""#);
    assert_section(&xml, &paragraph_of(&expected));
}

#[test]
fn 뜻을_모르는_종류와_다른_문서의_컨트롤은_알린다() {
    let marked = r#"<hp:ctrl><hp:새것 name="가"/></hp:ctrl>"#;
    let opened = open(&format!("{marked}{}", elements()[16]));
    let mut document = opened.document.clone();
    first(&mut document).control_mut(0).unwrap().source = None;
    let (_, report) = save(&opened, &document);
    assert_eq!(report.lost, ["구역 1 문단 1의 1번째 컨트롤: 원본이 없는 컨트롤 Other"]);
    // 같은 내용이지만 따로 연 문서라 이름표가 다르다.
    let other = open(&elements()[16]);
    let (file, report) = save(&opened, &{
        let mut document = opened.document.clone();
        Arc::make_mut(&mut document.sections[0]).paragraphs = other.document.sections[0].paragraphs.clone();
        document
    });
    assert_eq!(
        report.lost,
        ["구역 1 문단 1: 다른 문서에서 온 컨트롤의, 모델에 없는 값"]
    );
    assert!(part(&file, "Contents/section0.xml").contains(r#"<hp:newNum num="23" numType="PICTURE"/>"#));
}

// ---- 구역

fn values(document: &Document) -> Vec<(i32, String)> {
    let own = document.sections.iter();
    own.map(|own| (own.page.left.0, own.paragraphs[0].plain_text().trim().to_owned()))
        .collect()
}

/// 모든 표가 갖춰진 새 문서. 구조 규칙을 다 지키는지 볼 수 있다.
fn whole(sections: Vec<Section>) -> Document {
    let mut styles = Styles {
        fonts: PerScript(std::array::from_fn(|_| {
            vec![FontFace {
                name: "바탕".into(),
                kind: doocom_model::style::FontKind::TrueType,
                substitute: None,
            }]
        })),
        char_shapes: vec![CharShape::default()],
        para_shapes: vec![ParaShape::default()],
        tab_stops: vec![TabStops::default()],
        named: vec![NamedStyle {
            name: "바탕글".into(),
            english_name: "Normal".into(),
            kind: StyleKind::Paragraph,
            ..NamedStyle::default()
        }],
        ..Styles::default()
    };
    styles.border_fills.push(BorderFill::default());
    Document {
        sections: sections.into_iter().map(Arc::new).collect(),
        styles: Arc::new(styles),
        ..Document::default()
    }
}

fn section(left: i32, text: &str) -> Section {
    Section {
        page: PageSetup {
            width: HwpUnit(59528),
            height: HwpUnit(84186),
            left: HwpUnit(left),
            ..PageSetup::default()
        },
        outline: None,
        setup: Default::default(),
        paragraphs: vec![new_paragraph(text)],
        source: None,
    }
}

fn reopen(document: &Document) -> Opened {
    let (file, report) = write(document, &SettledLayout::default(), None, None).unwrap();
    assert_eq!(report.lost, Vec::<String>::new());
    assert_eq!(validate(&file, None).unwrap(), []);
    read(&file).unwrap()
}

/// 저장하고, 규칙을 지키는지 보고, 다시 연다.
fn saved(opened: &Opened, document: &Document) -> (Vec<u8>, Opened) {
    let (file, report) = save(opened, document);
    assert_eq!(report.lost, Vec::<String>::new());
    assert_eq!(validate(&file, None).unwrap(), []);
    let again = read(&file).unwrap();
    (file, again)
}

#[test]
fn 편집_용지와_구역_설정을_바꾸면_그_값만_달라진다() {
    let definition = SECTION.replacen("<hp:grid", "<hp:unknown/><hp:grid", 1);
    let run = format!("{definition}<hp:t>글</hp:t>");
    let opened = open(&run);
    let mut document = opened.document.clone();
    let own = Arc::make_mut(&mut document.sections[0]);
    own.page.left = HwpUnit(1);
    own.setup.binding = Binding::Top;
    own.setup.start_numbers.figure = Some(7);
    own.setup.borders.even.as_mut().unwrap().border_fill = None;
    let (file, report) = save(&opened, &document);
    assert_eq!(report.lost, Vec::<String>::new());
    let expected = run
        .replace(r#"left="11338""#, r#"left="1""#)
        .replace("LEFT_RIGHT", "TOP_BOTTOM")
        .replace(r#"pic="0""#, r#"pic="7""#)
        .replace(
            r#"type="EVEN" borderFillIDRef="2""#,
            r#"type="EVEN" borderFillIDRef="1""#,
        );
    assert_section(&part(&file, "Contents/section0.xml"), &paragraph_of(&expected));
}

/// `pageStartsOn`이 `BOTH`·`EVEN`·`ODD`면 한글은 적힌 쪽 번호를 쓰지 않는다. 직접 정한 번호를 어떻게 적는지는 모른다.
#[test]
fn 직접_정한_시작_쪽_번호는_잃었다고_말한다() {
    let opened = open(SECTION);
    let mut document = opened.document.clone();
    Arc::make_mut(&mut document.sections[0]).setup.start_numbers.page = Some(7);
    let (file, report) = save(&opened, &document);
    assert_eq!(report.lost, ["구역 1 문단 1: 담지 못한 구역 설정"]);
    let again = read(&file).unwrap().document;
    assert_eq!(again.sections[0].setup.start_numbers.page, None);
}

#[test]
fn 돌려_쓰는_용지는_적힌_너비와_높이를_바꿔_적는다() {
    let opened = open(SECTION);
    let mut document = opened.document.clone();
    let own = Arc::make_mut(&mut document.sections[0]);
    own.setup.landscape = true;
    (own.page.width, own.page.height) = (own.page.height, own.page.width);
    let (file, _) = save(&opened, &document);
    let xml = part(&file, "Contents/section0.xml");
    assert!(
        xml.contains(r#"landscape="NARROWLY" width="59528" height="84186""#),
        "{xml}"
    );
}

#[test]
fn 구역을_더하고_옮기고_지운다() {
    let opened = reopen(&whole(vec![section(1, "가"), section(2, "나")]));
    let mut document = opened.document.clone();
    document.sections.reverse();
    document.sections.insert(1, Arc::new(section(3, "새")));
    let (file, again) = saved(&opened, &document);
    let expected = [(2, "나"), (3, "새"), (1, "가")].map(|(left, text)| (left, text.to_owned()));
    assert_eq!(values(&again.document), expected);
    assert!(part(&file, "Contents/header.xml").contains(r#"secCnt="3""#));

    document.sections.truncate(1);
    let (file, again) = saved(&opened, &document);
    assert_eq!(values(&again.document), expected[..1]);
    assert!(!parts(&file).contains(&"Contents/section1.xml".to_owned()));
    assert!(!part(&file, "Contents/content.hpf").contains("section1"));

    document.sections = vec![opened.document.sections[0].clone(); 2];
    let (_, again) = saved(&opened, &document);
    assert_eq!(values(&again.document), [(1, "가".into()), (1, "가".into())]);
}

/// 목차의 읽는 차례에서 구역은 스크립트의 앞에 있다.
#[test]
fn 새_구역은_마지막_구역_뒤에서_읽는다() {
    let relations = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"/>"#;
    let section_part = format!("{OPEN}{}{CLOSE}", paragraph_of(SECTION));
    let opened = open_with(&section_part, &[("META-INF/container.rdf", relations)]);
    let mut document = opened.document.clone();
    document.sections.push(Arc::new(section(3, "새")));
    let (file, _) = save(&opened, &document);
    let content = part(&file, "Contents/content.hpf");
    assert!(content.contains(r#"<opf:itemref idref="section0" linear="yes"/><opf:itemref idref="section1" linear="yes"/><opf:itemref idref="scripts" linear="yes"/>"#), "{content}");
    let relations = part(&file, "META-INF/container.rdf");
    assert_eq!(relations.matches("SectionFile").count(), 2, "{relations}");
}

fn masters(pages: &[(MasterPages, &str)]) -> Section {
    let mut own = section(1, "본문");
    own.page.header = HwpUnit(1000);
    let start = Control {
        lists: pages.iter().map(|(_, text)| list(ListRole::MasterPage, text)).collect(),
        setting: Some(Setting::MasterPages(
            pages
                .iter()
                .map(|(pages, _)| MasterPage {
                    pages: *pages,
                    overlaps: *pages == MasterPages::At(4),
                    in_front: false,
                })
                .collect(),
        )),
        ..control(ControlKind::SectionStart)
    };
    Arc::make_mut(&mut own.paragraphs[0]).insert_inline(0, Inline::Control(Arc::new(start)), None);
    own
}

fn master_texts(document: &Document) -> Vec<(MasterPages, String)> {
    let mut out = vec![];
    for section in &document.sections {
        let (_, own) = section.paragraphs[0].controls().next().unwrap();
        let Some(Setting::MasterPages(pages)) = &own.setting else {
            continue;
        };
        let texts = own.lists.iter().map(|list| list.paragraphs[0].plain_text());
        out.extend(pages.iter().map(|own| own.pages).zip(texts));
    }
    out
}

#[test]
fn 바탕쪽을_새로_쓰고_고치고_더하고_지운다() {
    use MasterPages::*;
    let opened = reopen(&whole(vec![masters(&[(Even, "짝"), (At(4), "넷")])]));
    let own = |pages: &[(MasterPages, &str)]| -> Vec<_> {
        pages.iter().map(|(pages, text)| (*pages, (*text).to_owned())).collect()
    };
    assert_eq!(master_texts(&opened.document), own(&[(Even, "짝"), (At(4), "넷")]));
    let mut document = opened.document.clone();
    let start = first(&mut document).control_mut(0).unwrap();
    start.lists.remove(0);
    start.lists.push(list(ListRole::MasterPage, "끝"));
    Arc::make_mut(&mut start.lists[0].paragraphs[0]).insert_text(1, "째", None);
    let page = |pages| MasterPage {
        pages,
        ..MasterPage::default()
    };
    start.setting = Some(Setting::MasterPages(vec![page(At(5)), page(Last)]));
    let (file, again) = saved(&opened, &document);
    assert_eq!(master_texts(&again.document), own(&[(At(5), "넷째"), (Last, "끝")]));
    let left: Vec<String> = parts(&file)
        .into_iter()
        .filter(|name| name.contains("masterpage"))
        .collect();
    assert_eq!(left.len(), 2, "{left:?}");
    // 고친 파트는 한글이 적는 이름 그대로 쓰이는 곳을 적는다.
    let xml = part(&file, "Contents/masterpage1.xml");
    assert!(
        xml.contains(r#"type="OPTIONAL_PAGE" pageNumber="5" pageDuplicate="0" pageFront="0""#),
        "{xml}"
    );
    // 59528 - 1과 84186 - 1000(머리말)
    assert!(xml.contains(r#"textWidth="59527" textHeight="83186""#), "{xml}");
}

#[test]
fn 바탕쪽이_있는_구역을_복사하면_파트도_따로_갖는다() {
    let opened = reopen(&whole(vec![masters(&[(MasterPages::Every, "바탕")])]));
    let mut document = opened.document.clone();
    document.sections.push(document.sections[0].clone());
    let (file, again) = saved(&opened, &document);
    let both = [
        (MasterPages::Every, "바탕".to_owned()),
        (MasterPages::Every, "바탕".to_owned()),
    ];
    assert_eq!(master_texts(&again.document), both);
    assert_eq!(
        parts(&file).iter().filter(|name| name.contains("masterpage")).count(),
        2
    );
    document.sections.truncate(1);
    Arc::make_mut(&mut document.sections[0]).page.left = HwpUnit(5);
    let (file, _) = saved(&opened, &document);
    assert_eq!(part(&file, "Contents/masterpage0.xml"), {
        let (old, _) = save(&opened, &opened.document);
        part(&old, "Contents/masterpage0.xml")
    });
}

/// 다른 프로그램은 구역 정의 안에 머리말을 적기도 한다. 모델은 그 글의 자리를 모르지만 원본에는 자리가 있다.
#[test]
fn 구역_정의_안의_글도_설정과_함께_고친다() {
    let inside = format!("<hp:headerApply>{LIST}{TEXT}</hp:subList></hp:headerApply></hp:secPr>");
    let run = SECTION.replace("</hp:secPr>", &inside);
    let opened = open(&run);
    let mut document = opened.document.clone();
    Arc::make_mut(&mut document.sections[0]).page.left = HwpUnit(1);
    let own = first(&mut document).control_mut(0).unwrap();
    Arc::make_mut(&mut own.lists[0].paragraphs[0]).insert_text(1, "씨", None);
    let (file, report) = save(&opened, &document);
    assert_eq!(report.lost, Vec::<String>::new());
    let expected = run.replace("글", "글씨").replace(r#"left="11338""#, r#"left="1""#);
    assert_section(&part(&file, "Contents/section0.xml"), &paragraph_of(&expected));
}

#[test]
fn 새_문서에_표와_그림과_각주와_머리말과_단을_담는다() {
    let mut own = masters(&[(MasterPages::Odd, "바탕")]);
    let paragraph = Arc::make_mut(&mut own.paragraphs[0]);
    let columns = Columns {
        kind: ColumnKind::Parallel,
        count: 2,
        widths: ColumnWidths::Each(vec![
            ColumnWidth { width: 13722, gap: 590 },
            ColumnWidth { width: 18456, gap: 0 },
        ]),
        ..Columns::default()
    };
    let number = AutoNumber {
        kind: NumberKind::Footnote,
        number: 3,
        ..AutoNumber::default()
    };
    let mut note = list(ListRole::Note, " 주석");
    let auto = Control {
        setting: Some(Setting::AutoNumber(number)),
        ..control(ControlKind::Number)
    };
    Arc::make_mut(&mut note.paragraphs[0]).insert_inline(0, Inline::Control(Arc::new(auto)), None);
    let mut boxed = new_table(&["가", "나"]);
    // 칸 안에 표와 그림
    let inside = Arc::make_mut(&mut boxed.lists[1].paragraphs[0]);
    inside.insert_inline(0, Inline::Control(Arc::new(new_table(&["안"]))), None);
    inside.insert_inline(1, Inline::Control(Arc::new(picture(1))), None);
    let controls = [
        Control {
            setting: Some(Setting::Columns(columns)),
            ..control(ControlKind::Columns)
        },
        boxed,
        Control {
            setting: Some(Setting::Note(NoteKind::Footnote)),
            lists: vec![note],
            ..control(ControlKind::Note)
        },
        Control {
            setting: Some(Setting::HeaderFooter(HeaderFooter {
                edge: PageEdge::Bottom,
                pages: Pages::Odd,
                vertical_alignment: CellAlignment::Bottom,
            })),
            lists: vec![list(ListRole::HeaderFooter, "꼬리")],
            ..control(ControlKind::HeaderFooter)
        },
    ];
    for (at, own) in (1..).zip(controls) {
        paragraph.insert_inline(at, Inline::Control(Arc::new(own)), None);
    }
    let mut document = whole(vec![own]);
    new_resource(&mut document, "png", b"picture");
    let again = reopen(&document);
    let texts =
        |document: &Document| -> Vec<String> { document.every_paragraph().map(|(_, own)| own.plain_text()).collect() };
    assert_eq!(texts(&again.document), texts(&document));
    let settings = |document: &Document| -> Vec<_> {
        let own = document.every_paragraph();
        own.flat_map(|(_, own)| own.controls().map(|(_, own)| own.setting.clone()).collect::<Vec<_>>())
            .collect()
    };
    assert_eq!(settings(&again.document), settings(&document));
    let inner = ParagraphPath::inside(
        &doocom_model::position::Position {
            path: ParagraphPath::body(0, 0),
            offset: 2,
        },
        1,
        0,
    );
    let inner = again.document.paragraph(&inner).unwrap();
    let (_, own) = inner.controls().nth(1).unwrap();
    let Some(Object::Shape(Shape {
        kind: ShapeKind::Picture(own),
        ..
    })) = own.object.as_deref()
    else {
        panic!()
    };
    let resource = again.document.resources.get(own.image.unwrap().resource.0).unwrap();
    let ResourceData::Stored(token) = resource.data else {
        panic!()
    };
    assert_eq!(again.source.resource(token).as_deref(), Some(&b"picture"[..]));
}

/// 다른 형식으로 쓰는 쪽은 이 목록을 보고 옮기지 못한 것을 말한다.
#[test]
fn 모델에_담지_않는_것은_원본의_목록에_적는다() {
    let tag = r##"<hp:metaTag>{"name":"#본문"}</hp:metaTag>"##;
    let element = elements()[6].replace(PLACE, &format!("{PLACE}{tag}"));
    let tagged = cell("이름", 0, 0, TEXT).replace("<hp:subList ", r##"<hp:subList metatag="#기관명" "##);
    let named = table("1", &format!("<hp:tr>{tagged}{}</hp:tr>", cell("", 0, 1, TEXT)));
    let memo = SECTION.replace(r#"memoShapeIDRef="0""#, r#"memoShapeIDRef="1""#);
    let opened = open(&format!("{memo}{element}{named}"));
    let left: Vec<String> = opened.inventory.left_behind().collect();
    for name in ["개체의 매개변수와 메타태그 1개", "칸의 메타태그 1개"] {
        assert!(left.iter().any(|own| own == name), "{name}: {left:?}");
    }
    // 메모가 없는 문서의 메모 모양은 내용이 아니다.
    assert!(!left.iter().any(|own| own.contains("메모")), "{left:?}");
    // 사용자가 지운 것은 잃은 것이 아니다.
    let mut document = opened.document.clone();
    first(&mut document).remove(1..3);
    assert_eq!(save(&opened, &document).1.lost, Vec::<String>::new());
}

#[test]
fn 칸이_틀을_꼭_덮지_않는_표는_칸에_맞추고_알린다() {
    for columns in [1, 12] {
        broken_table(columns);
    }
}

/// 칸은 셋인데 열의 수를 다르게 적은 표
fn broken_table(columns: u16) {
    let opened = open("");
    let mut document = opened.document.clone();
    let mut own = new_table(&["가", "나", "다"]);
    let table = own.table.as_deref_mut().unwrap();
    (table.columns, table.cells[2].direction) = (columns, TextDirection::Vertical);
    first(&mut document).insert_inline(0, Inline::Control(Arc::new(own)), None);
    let (file, report) = save(&opened, &document);
    assert_eq!(report.lost, ["구역 1 문단 1: 이 형식에 담지 못한 표의 틀"]);
    assert!(part(&file, "Contents/section0.xml").contains(r#"rowCnt="1" colCnt="3""#));
    let again = read(&file).unwrap();
    let (_, own) = again.document.sections[0].paragraphs[0].controls().next().unwrap();
    assert_eq!(own.lists[2].paragraphs[0].plain_text(), "다");
    assert_eq!(own.table.as_ref().unwrap().cells[0].border_fill, Some(BorderFillId(1)));
}

#[test]
fn 앞에서_잃은_것이_있어도_나머지_손실을_모두_알린다() {
    let opened = open("");
    let mut document = opened.document.clone();
    let picture = Control {
        kind: ControlKind::Shape,
        pair: None,
        source: None,
        lists: vec![List {
            role: ListRole::TextBox,
            paragraphs: vec![Arc::new(Paragraph::new(
                Default::default(),
                Default::default(),
                Default::default(),
            ))],
        }],
        table: None,
        frame: Some(Box::new(Frame {
            width: Extent::Length(HwpUnit(3000)),
            height: Extent::Length(HwpUnit(2000)),
            ..Frame::default()
        })),
        object: Some(Box::new(Object::Shape(Shape {
            kind: ShapeKind::Picture(Box::new(Picture {
                has_effects: true,
                ..Picture::default()
            })),
            original: Size {
                width: HwpUnit(3000),
                height: HwpUnit(2000),
            },
            current: Size {
                width: HwpUnit(3000),
                height: HwpUnit(2000),
            },
            ..Shape::default()
        }))),
        setting: None,
    };
    first(&mut document).insert_inline(0, Inline::Control(Arc::new(picture)), None);
    let (_, report) = save(&opened, &document);
    assert!(
        report.lost.iter().any(|item| item.contains("그림의 효과")),
        "{:?}",
        report.lost
    );
    assert!(
        report.lost.iter().any(|item| item.ends_with("안의 글")),
        "{:?}",
        report.lost
    );
}

#[test]
fn 정하지_않은_쪽_테두리는_본문_기준으로_적는다() {
    let mut styles = Styles::default();
    for fonts in &mut styles.fonts.0 {
        fonts.push(FontFace {
            name: "바탕".into(),
            kind: Default::default(),
            substitute: None,
        });
    }
    styles.char_shapes.push(CharShape::default());
    styles.para_shapes.push(ParaShape::default());
    styles.tab_stops.push(TabStops::default());
    styles.named.push(NamedStyle::default());
    styles.border_fills.push(BorderFill::default());
    let doc = Document {
        sections: vec![Arc::new(Section {
            page: PageSetup::A4,
            outline: None,
            setup: Default::default(),
            paragraphs: vec![Arc::new(Paragraph::new(
                Default::default(),
                Default::default(),
                Default::default(),
            ))],
            source: None,
        })],
        styles: Arc::new(styles),
        ..Document::default()
    };
    let (file, report) = write(&doc, &SettledLayout::default(), None, None).unwrap();
    assert!(report.lost.is_empty(), "{:?}", report.lost);
    let xml = part(&file, "Contents/section0.xml");
    assert!(xml.contains(r#"textBorder="PAPER""#), "{xml}");
    let again = read(&file).unwrap();
    assert_eq!(
        again.document.sections[0].setup.borders.every.unwrap().from,
        doocom_model::section_setup::BorderBase::Body
    );
}

#[test]
fn 묶음이_너무_깊으면_거절한다() {
    let mut shape = Shape {
        kind: ShapeKind::Rectangle {
            corners: Default::default(),
            roundness: 0,
        },
        original: Size {
            width: HwpUnit(1000),
            height: HwpUnit(1000),
        },
        current: Size {
            width: HwpUnit(1000),
            height: HwpUnit(1000),
        },
        ..Shape::default()
    };
    for _ in 0..=doocom_model::paragraph::DEEPEST {
        shape = Shape {
            kind: ShapeKind::Group(vec![shape]),
            original: Size {
                width: HwpUnit(1000),
                height: HwpUnit(1000),
            },
            current: Size {
                width: HwpUnit(1000),
                height: HwpUnit(1000),
            },
            ..Shape::default()
        };
    }
    let opened = open("");
    let mut doc = opened.document.clone();
    first(&mut doc).insert_inline(
        0,
        Inline::Control(Arc::new(Control {
            kind: ControlKind::Shape,
            pair: None,
            source: None,
            lists: vec![],
            table: None,
            frame: Some(Box::new(Frame {
                width: Extent::Length(HwpUnit(1000)),
                height: Extent::Length(HwpUnit(1000)),
                ..Frame::default()
            })),
            object: Some(Box::new(Object::Shape(shape))),
            setting: None,
        })),
        None,
    );
    assert!(matches!(
        write(&doc, &SettledLayout::default(), Some(&opened.source), None),
        Err(doocom_hwpx::WriteError::TooDeep)
    ));
}

#[test]
fn 칸이_없는_표와_틀이_없는_개체는_쓰지_않고_알린다() {
    let opened = open("");
    let mut doc = opened.document.clone();
    let empty_table = Control {
        kind: ControlKind::Table,
        pair: None,
        source: None,
        lists: vec![],
        table: Some(Box::new(Table {
            rows: 1,
            columns: 1,
            cells: vec![],
            spacing: HwpUnit::ZERO,
            padding: Sides::default(),
            border_fill: None,
            zones: vec![],
            page_break: TableBreak::None,
            repeat_header: false,
            fixed: false,
            label: None,
        })),
        frame: Some(Box::new(Frame {
            width: Extent::Length(HwpUnit(3000)),
            height: Extent::Length(HwpUnit(1000)),
            ..Frame::default()
        })),
        object: None,
        setting: None,
    };
    let frameless_eq = Control {
        kind: ControlKind::Equation,
        pair: None,
        source: None,
        lists: vec![],
        table: None,
        frame: None,
        object: Some(Box::new(Object::Equation(doocom_model::object::Equation {
            script: "a+b".into(),
            size: HwpUnit(1000),
            color: Color::BLACK,
            baseline: 85,
            whole_line: false,
            version: String::new(),
            font: String::new(),
        }))),
        setting: None,
    };
    let frameless_shape = Control {
        kind: ControlKind::Shape,
        pair: None,
        source: None,
        lists: vec![],
        table: None,
        frame: None,
        object: Some(Box::new(Object::Shape(Shape {
            kind: ShapeKind::Rectangle {
                corners: Default::default(),
                roundness: 0,
            },
            original: Size {
                width: HwpUnit(1000),
                height: HwpUnit(1000),
            },
            current: Size {
                width: HwpUnit(1000),
                height: HwpUnit(1000),
            },
            ..Shape::default()
        }))),
        setting: None,
    };
    for ctrl in [frameless_shape, frameless_eq, empty_table] {
        first(&mut doc).insert_inline(0, Inline::Control(Arc::new(ctrl)), None);
    }
    let (file, report) = save(&opened, &doc);
    assert_eq!(
        report.lost,
        [
            "구역 1 문단 1의 1번째 컨트롤: 원본이 없는 컨트롤 Table",
            "구역 1 문단 1의 2번째 컨트롤: 원본이 없는 컨트롤 Equation",
            "구역 1 문단 1의 3번째 컨트롤: 원본이 없는 컨트롤 Shape",
        ]
    );
    let xml = part(&file, "Contents/section0.xml");
    assert!(!xml.contains("<hp:tbl") && !xml.contains("<hp:equation") && !xml.contains("<hp:rect"));
}

#[test]
fn 극단적인_용지_크기에서도_머리말과_바탕쪽이_넘치지_않는다() {
    let opened = open(SECTION);
    let mut doc = opened.document.clone();
    let section = Arc::make_mut(&mut doc.sections[0]);
    section.page.width = HwpUnit(i32::MIN);
    section.page.left = HwpUnit(100);
    section.page.height = HwpUnit(i32::MIN);
    section.page.top = HwpUnit(100);
    let p = Arc::make_mut(&mut section.paragraphs[0]);
    let secd = p.control_mut(0).unwrap();
    secd.setting = Some(Setting::MasterPages(vec![MasterPage::default()]));
    secd.lists.push(List {
        role: ListRole::MasterPage,
        paragraphs: vec![Arc::new(Paragraph::new(
            Default::default(),
            Default::default(),
            Default::default(),
        ))],
    });
    p.insert_inline(
        1,
        Inline::Control(Arc::new(Control {
            kind: ControlKind::HeaderFooter,
            pair: None,
            source: None,
            lists: vec![List {
                role: ListRole::HeaderFooter,
                paragraphs: vec![Arc::new(Paragraph::new(
                    Default::default(),
                    Default::default(),
                    Default::default(),
                ))],
            }],
            table: None,
            frame: None,
            object: None,
            setting: Some(Setting::HeaderFooter(HeaderFooter {
                edge: PageEdge::Top,
                pages: Pages::Every,
                vertical_alignment: CellAlignment::Top,
            })),
        })),
        None,
    );
    let (file, _) = save(&opened, &doc);
    read(&file).unwrap();
}

#[test]
fn 줄의_경계가_바뀐_표도_칸마다_제_원본_속성을_지킨다() {
    let row0 = format!(
        "<hp:tr>{}{}</hp:tr>",
        cell("첫칸", 0, 0, TEXT),
        cell("둘째칸", 0, 1, TEXT).replace(r#"rowSpan="1""#, r#"rowSpan="2""#),
    );
    let row1 = format!("<hp:tr>{}</hp:tr>", cell("셋째칸", 1, 0, TEXT));
    let opened = open(&table("2", &format!("{row0}{row1}")));
    let (xml, report) = changed(&opened, 0, |own| {
        let table = own.table.as_deref_mut().unwrap();
        table.cells[0].column_span = 2;
        table.cells[1].row = 1;
        table.cells[1].column = 0;
        table.cells[1].row_span = 1;
        table.cells[2].row = 1;
        table.cells[2].column = 1;
    });
    assert!(report.lost.is_empty(), "{:?}", report.lost);
    let names: Vec<&str> = xml
        .match_indices("<hp:tc ")
        .map(|(at, _)| {
            let rest = &xml[at..];
            rest.split(r#"name=""#).nth(1).unwrap().split('"').next().unwrap()
        })
        .collect();
    assert_eq!(names, ["첫칸", "둘째칸", "셋째칸"]);
}

#[test]
fn 복사한_도형과_연결선은_새_번호를_받고_서로_가리킨다() {
    use doocom_model::object::{Joint, Link, Point, Route};
    let rect = |id: u32| Shape {
        kind: ShapeKind::Rectangle {
            corners: Default::default(),
            roundness: 0,
        },
        id,
        original: Size {
            width: HwpUnit(1000),
            height: HwpUnit(1000),
        },
        current: Size {
            width: HwpUnit(1000),
            height: HwpUnit(1000),
        },
        ..Shape::default()
    };
    let conn = Shape {
        kind: ShapeKind::Connector {
            start: Joint {
                at: Point::default(),
                to: Some(Link { shape: 100, site: 1 }),
            },
            end: Joint {
                at: Point {
                    x: HwpUnit(1000),
                    y: HwpUnit(0),
                },
                to: Some(Link { shape: 200, site: 2 }),
            },
            route: Route::Straight,
            points: vec![],
        },
        id: 300,
        original: Size {
            width: HwpUnit(1000),
            height: HwpUnit(100),
        },
        current: Size {
            width: HwpUnit(1000),
            height: HwpUnit(100),
        },
        ..Shape::default()
    };
    let group = Control {
        kind: ControlKind::Shape,
        pair: None,
        source: None,
        lists: vec![],
        table: None,
        frame: Some(Box::new(Frame {
            width: Extent::Length(HwpUnit(3000)),
            height: Extent::Length(HwpUnit(1000)),
            ..Frame::default()
        })),
        object: Some(Box::new(Object::Shape(Shape {
            kind: ShapeKind::Group(vec![rect(100), rect(200), conn]),
            id: 50,
            original: Size {
                width: HwpUnit(3000),
                height: HwpUnit(1000),
            },
            current: Size {
                width: HwpUnit(3000),
                height: HwpUnit(1000),
            },
            ..Shape::default()
        }))),
        setting: None,
    };
    let opened = open("");
    let mut doc = opened.document.clone();
    first(&mut doc).insert_inline(0, Inline::Control(Arc::new(group)), None);
    let (file, _) = save(&opened, &doc);
    let mut opened = read(&file).unwrap();
    let copy = opened.document.sections[0].paragraphs[0]
        .controls()
        .next()
        .unwrap()
        .1
        .clone();
    let mut second = Paragraph::new(Default::default(), Default::default(), Default::default());
    second.insert_inline(0, Inline::Control(copy), None);
    Arc::make_mut(&mut opened.document.sections[0])
        .paragraphs
        .push(Arc::new(second));
    let (saved, report) = save(&opened, &opened.document);
    assert!(report.lost.is_empty(), "{:?}", report.lost);
    let again = read(&saved).unwrap();
    let shapes: Vec<&Shape> = again.document.sections[0]
        .paragraphs
        .iter()
        .map(|p| match p.controls().next().unwrap().1.object.as_deref() {
            Some(Object::Shape(own)) => own,
            _ => panic!("도형이 없다"),
        })
        .collect();
    assert_eq!(shapes[0].id, 50);
    assert_ne!(shapes[1].id, 50);
    let ShapeKind::Group(c1) = &shapes[1].kind else {
        panic!()
    };
    assert_ne!(c1[0].id, 100);
    assert_ne!(c1[1].id, 200);
    assert_ne!(c1[2].id, 300);
    let ShapeKind::Connector { start, end, .. } = &c1[2].kind else {
        panic!()
    };
    assert_eq!(
        start.to,
        Some(Link {
            shape: c1[0].id,
            site: 1
        })
    );
    assert_eq!(
        end.to,
        Some(Link {
            shape: c1[1].id,
            site: 2
        })
    );
    // 바깥 id 속성도 겹치지 않는다.
    let xml = part(&saved, "Contents/section0.xml");
    let outer_ids: Vec<&str> = xml
        .match_indices("<hp:container ")
        .map(|(at, _)| xml[at..].split(r#"id=""#).nth(1).unwrap().split('"').next().unwrap())
        .collect();
    assert_eq!(outer_ids.len(), 2);
    assert_ne!(outer_ids[0], outer_ids[1]);
}

/// 다른 프로그램은 목차의 이름과 다른 파일 이름을 쓰기도 한다. 새 그림의 파일이 이미 있는 것을 덮으면 원래 그림이 있던 자리에도 새 그림이 나온다.
#[test]
fn 새_그림은_꾸러미에_이미_있는_파일을_덮지_않는다() {
    let content = CONTENT.replace(
        r#"id="image1" href="BinData/image1.png""#,
        r#"id="photo" href="BinData/image4.png""#,
    );
    let section = format!("{OPEN}{}{CLOSE}", paragraph_of("<hp:t>글</hp:t>"));
    let extra = [
        ("Contents/content.hpf", &content[..]),
        ("BinData/image4.png", "원래 그림"),
    ];
    let opened = open_with(&section, &extra);
    let mut document = opened.document.clone();
    let id = new_resource(&mut document, "png", b"new picture");
    first(&mut document).insert_inline(0, Inline::Control(Arc::new(picture(id))), None);
    let (file, report) = save(&opened, &document);
    assert_eq!(report.lost, [""; 0]);
    assert_eq!(part(&file, "BinData/image4.png"), "원래 그림");
    let saved = read(&file).unwrap();
    let contents = saved
        .document
        .resources
        .as_slice()
        .iter()
        .filter_map(|own| match own.data {
            ResourceData::Stored(token) => saved.source.resource(token),
            _ => None,
        });
    let contents: Vec<Vec<u8>> = contents.collect();
    assert!(contents.contains(&b"new picture".to_vec()) && contents.contains(&"원래 그림".as_bytes().to_vec()));
}

#[test]
fn 캡션의_세로_정렬과_그림도_함께_돌리기를_적는다() {
    use doocom_model::{
        frame::{Caption, CaptionSide},
        object::Rotation,
    };
    let mut own = picture(0);
    own.lists.push(list(ListRole::Caption, "캡션"));
    own.frame.as_mut().unwrap().caption = Some(Caption {
        side: CaptionSide::Left,
        width: HwpUnit(1000),
        vertical_alignment: CellAlignment::Bottom,
        ..Caption::default()
    });
    let Some(Object::Shape(shape)) = own.object.as_deref_mut() else {
        panic!()
    };
    shape.rotation = Rotation {
        degrees: 30,
        turns_image: false,
        ..Rotation::default()
    };
    let opened = open("<hp:t>글</hp:t>");
    for turns in ["0", "1"] {
        let mut document = opened.document.clone();
        let Some(Object::Shape(shape)) = own.object.as_deref_mut() else {
            panic!()
        };
        shape.rotation.turns_image = turns == "1";
        first(&mut document).insert_inline(0, Inline::Control(Arc::new(own.clone())), None);
        let (file, _) = save(&opened, &document);
        let xml = part(&file, "Contents/section0.xml");
        assert!(xml.contains(&format!(r#"rotateimage="{turns}""#)), "{xml}");
        assert!(xml.contains(r#"lineWrap="BREAK" vertAlign="BOTTOM""#), "{xml}");
    }
}
