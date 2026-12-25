//! 글자 문서의 읽기와 쓰기. 기대값은 손으로 쓴 XML이다.

#![allow(clippy::unwrap_used)]

use base64::{Engine, prelude::BASE64_STANDARD};
use doocom_geom::{color::Color, drawing, unit::HwpUnit};
use doocom_hwpx::{Opened, ReadError, WriteError, read, read_with, write};
use doocom_model::{
    columns::{ColumnKind, ColumnOrder, ColumnWidth, ColumnWidths, Columns},
    document::Document,
    document_setup::{Compatibility, DocumentSetup, FirstNumbers, ForbiddenCharacters},
    frame::{Align, Area, Caption, CaptionSide, Extent, Frame, Position, TextFlow, TextWrap},
    information::{Information, Timestamp},
    number::{
        AutoNumber, HeaderFooter, Hidden, MasterPage, MasterPages, NewNumber, NumberFormat, NumberKind, PageEdge,
        PageNumber, PageNumberPlace, Pages,
    },
    object::{
        self, ArcKind, ArcRange, Arrow, ArrowKind, ArrowSize, Aspect, ControlPoint, Corner, Crop, Embedded,
        EmbeddedKind, Equation, Joint, LineAlignment, LineCap, Link, Object, Picture, Placing, Point, Route, Segment,
        Shadow, ShadowKind, Shape, ShapeKind, Size, TextBox,
    },
    paragraph::{Control, ControlKind, DEEPEST, Inline, ListRole, NoteKind, Paragraph, Setting},
    position::ParagraphPath,
    protection::{Password, Protection},
    resource::{Resource, ResourceData},
    save::SaveReport,
    section_setup::{
        BackgroundArea, Binding, BorderBase, FirstPage, NoteLineLength, NoteNumbering, NotePlace, NoteShape,
        PageBorder, PageBorders, SectionSetup, Shown, StartNumbers,
    },
    stored_layout::{Line, SettledLayout},
    style::ResourceId,
    style::{
        Border, BorderFill, BorderFillId, BreakUnit, CharShape, CharShapeId, Image, ImageEffect, ImageFill, LineKind,
        LineSpacing, Measure, ParaShape, Script, Wrap,
    },
    table::{Cell, CellAlignment, Sides, Table, TableBreak, TextDirection, Zone},
};
use std::{
    io::{Cursor, Read, Write},
    sync::Arc,
};

const HEADER: &str = r##"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?><hh:head xmlns:hh="http://www.hancom.co.kr/hwpml/2011/head" xmlns:hc="http://www.hancom.co.kr/hwpml/2011/core" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph" version="1.5" secCnt="1"><hh:refList><hh:fontfaces itemCnt="2"><hh:fontface lang="HANGUL" fontCnt="2"><hh:font id="0" face="함초롬돋움" type="TTF" isEmbedded="0"/><hh:font id="1" face="함초롬바탕" type="TTF" isEmbedded="0"/></hh:fontface><hh:fontface lang="LATIN" fontCnt="1"><hh:font id="0" face="Arial" type="TTF" isEmbedded="0"/></hh:fontface></hh:fontfaces><hh:charProperties itemCnt="2"><hh:charPr id="0" height="1000" textColor="#000000"><hh:fontRef hangul="1" latin="0" hanja="0" japanese="0" other="0" symbol="0" user="0"/><hh:ratio hangul="100" latin="90" hanja="100" japanese="100" other="100" symbol="100" user="100"/><hh:spacing hangul="-5" latin="0" hanja="0" japanese="0" other="0" symbol="0" user="0"/><hh:relSz hangul="100" latin="100" hanja="100" japanese="100" other="100" symbol="100" user="100"/><hh:offset hangul="0" latin="0" hanja="0" japanese="0" other="0" symbol="0" user="0"/></hh:charPr><hh:charPr id="1" height="1600" textColor="#FF8000"><hh:fontRef hangul="0" latin="0" hanja="0" japanese="0" other="0" symbol="0" user="0"/><hh:bold/></hh:charPr></hh:charProperties><hh:paraProperties itemCnt="2"><hh:paraPr id="0" condense="0"><hh:align horizontal="JUSTIFY" vertical="BASELINE"/><hh:breakSetting breakLatinWord="KEEP_WORD" breakNonLatinWord="KEEP_WORD"/><hp:switch><hp:case hp:required-namespace="http://www.hancom.co.kr/hwpml/2016/HwpUnitChar"><hh:margin><hc:intent value="-1000" unit="HWPUNIT"/><hc:left value="1500" unit="HWPUNIT"/><hc:right value="0" unit="HWPUNIT"/><hc:prev value="0" unit="HWPUNIT"/><hc:next value="0" unit="HWPUNIT"/></hh:margin><hh:lineSpacing type="PERCENT" value="160" unit="HWPUNIT"/></hp:case><hp:default><hh:margin><hc:intent value="-2000" unit="HWPUNIT"/><hc:left value="3000" unit="HWPUNIT"/><hc:right value="0" unit="HWPUNIT"/><hc:prev value="0" unit="HWPUNIT"/><hc:next value="0" unit="HWPUNIT"/></hh:margin><hh:lineSpacing type="PERCENT" value="160" unit="HWPUNIT"/></hp:default></hp:switch></hh:paraPr><hh:paraPr id="1" condense="20"><hh:align horizontal="CENTER" vertical="BASELINE"/><hh:breakSetting breakNonLatinWord="BREAK_WORD"/><hh:margin><hc:intent value="0" unit="HWPUNIT"/><hc:left value="0" unit="HWPUNIT"/><hc:right value="0" unit="HWPUNIT"/><hc:prev value="500" unit="HWPUNIT"/><hc:next value="0" unit="HWPUNIT"/></hh:margin><hh:lineSpacing type="FIXED" value="1800" unit="HWPUNIT"/></hh:paraPr></hh:paraProperties></hh:refList></hh:head>"##;

const SECTION_OPEN: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?><hs:sec xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph">"#;
const SECTION_CLOSE: &str = "</hs:sec>";
/// 구역 정보(8칸), 단 정보(8칸), 글, 탭(8칸), 줄 나눔, 묶음 빈칸이 든 첫 문단. 둘째 줄은 "다"에서 시작한다: 8 + 8 + 2 = 18
const FIRST: &str = r#"<hp:p id="7" paraPrIDRef="0" styleIDRef="3" pageBreak="0" columnBreak="0" merged="0"><hp:run charPrIDRef="0"><hp:secPr id=""><hp:pagePr landscape="WIDELY" width="59528" height="84186" gutterType="LEFT_ONLY"><hp:margin header="4252" footer="4251" gutter="0" left="8504" right="8503" top="5668" bottom="4250"/></hp:pagePr></hp:secPr><hp:ctrl><hp:colPr id="" type="NEWSPAPER" colCount="1"/></hp:ctrl></hp:run><hp:run charPrIDRef="0"><hp:t>가나다&amp;</hp:t></hp:run><hp:run charPrIDRef="1"><hp:t><hp:tab width="4000" leader="3" type="1"/>라<hp:lineBreak/>마<hp:nbSpace/>바</hp:t></hp:run><hp:linesegarray><hp:lineseg textpos="0" vertpos="0" vertsize="1000" textheight="1000" baseline="850" spacing="600" horzpos="0" horzsize="42520" flags="393216"/><hp:lineseg textpos="18" vertpos="1600" vertsize="1600" textheight="1600" baseline="1360" spacing="960" horzpos="0" horzsize="42520" flags="393216"/></hp:linesegarray></hp:p>"#;
const SECOND: &str = r#"<hp:p  id='8'  paraPrIDRef="1" styleIDRef="0" pageBreak="1" columnBreak="0" merged="0" vendor="x"><hp:run charPrIDRef="0"><hp:t>둘째 문단</hp:t></hp:run><hp:linesegarray><hp:lineseg textpos="0" vertpos="4160" vertsize="1000" textheight="1000" baseline="850" spacing="600" horzpos="0" horzsize="42520" flags="393216"/></hp:linesegarray></hp:p>"#;
const THIRD: &str = r#"<hp:p id="9" paraPrIDRef="0" styleIDRef="0" pageBreak="0" columnBreak="0" merged="0"><hp:run charPrIDRef="0"><hp:t>앞</hp:t><hp:tbl id="55" rowCnt="1"><hp:tr><hp:tc><hp:subList><hp:p id="0"><hp:run charPrIDRef="0"><hp:t>칸 &lt;1&gt;</hp:t></hp:run></hp:p></hp:subList></hp:tc></hp:tr></hp:tbl><hp:t>뒤</hp:t></hp:run></hp:p>"#;

fn package(section: &str) -> Vec<u8> {
    package_with(section, &[])
}

fn package_with(section: &str, extra: &[(&str, &str)]) -> Vec<u8> {
    package_from(section, CONTENT, extra)
}

fn package_from(section: &str, content: &str, extra: &[(&str, &str)]) -> Vec<u8> {
    package_of(HEADER, section, content, extra)
}

fn package_of(header: &str, section: &str, content: &str, extra: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated = zip::write::SimpleFileOptions::default();
    for (name, body, options) in [
        ("mimetype", "application/hwp+zip", stored),
        ("version.xml", "<v/>", deflated),
        ("Contents/header.xml", header, deflated),
        ("Contents/section0.xml", section, deflated),
        ("Preview/PrvText.txt", "미리보기", deflated),
        ("Contents/content.hpf", content, deflated),
        ("Unknown/thing.bin", "?", deflated),
    ]
    .into_iter()
    .chain(extra.iter().map(|(name, body)| (*name, *body, deflated)))
    {
        zip.start_file(name, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

const CONTENT: &str = r#"<opf:package xmlns:opf="http://www.idpf.org/2007/opf/"><opf:manifest><opf:item id="header" href="Contents/header.xml" media-type="application/xml"/><opf:item id="section0" href="Contents/section0.xml" media-type="application/xml"/></opf:manifest><opf:spine><opf:itemref idref="header"/><opf:itemref idref="section0"/></opf:spine></opf:package>"#;

fn section(paragraphs: &[&str]) -> String {
    format!("{SECTION_OPEN}{}{SECTION_CLOSE}", paragraphs.concat())
}

fn open(paragraphs: &[&str]) -> Opened {
    read(&package(&section(paragraphs))).unwrap()
}

/// 파일에 있던 줄 배치를 그대로 다시 적는다.
fn stored_lines(opened: &Opened) -> SettledLayout {
    let mut settled = SettledLayout::default();
    for (path, paragraph) in opened.document.paragraphs() {
        if let Some(lines) = paragraph
            .source
            .and_then(|token| opened.stored_layout.lines.get(&token))
        {
            settled.lines.insert(path, lines.clone());
        }
    }
    settled
}

fn save(opened: &Opened, document: &Document, settled: &SettledLayout) -> (Vec<u8>, SaveReport) {
    write(document, settled, Some(&opened.source), Some(&opened.inventory)).unwrap()
}

fn part(file: &[u8], name: &str) -> String {
    let mut text = String::new();
    zip::ZipArchive::new(Cursor::new(file))
        .unwrap()
        .by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

fn paragraph(document: &Document, index: usize) -> &Paragraph {
    &document.sections[0].paragraphs[index]
}

fn edit(document: &mut Document, index: usize, change: impl FnOnce(&mut Paragraph)) {
    let section = Arc::make_mut(&mut document.sections[0]);
    change(Arc::make_mut(&mut section.paragraphs[index]));
}

fn path(paragraph: usize) -> ParagraphPath {
    ParagraphPath::body(0, paragraph)
}

#[test]
fn 글과_컨트롤과_모양을_읽는다() {
    let opened = open(&[FIRST, SECOND, THIRD]);
    let first = paragraph(&opened.document, 0);
    assert_eq!(first.plain_text(), "가나다&\t라\n마\u{a0}바");
    let kinds: Vec<Option<ControlKind>> = first
        .inlines()
        .iter()
        .map(|inline| match inline {
            Inline::Control(control) => Some(control.kind),
            Inline::Tab(tab) => {
                assert_eq!((tab.width, tab.leader, tab.kind), (HwpUnit(4000), 3, 1));
                None
            }
        })
        .collect();
    assert_eq!(
        kinds,
        [Some(ControlKind::SectionStart), Some(ControlKind::Columns), None]
    );
    assert_eq!((first.shape_at(5), first.shape_at(6)), (CharShapeId(0), CharShapeId(1)));
    assert_eq!(first.style.0, 3);
    assert!(paragraph(&opened.document, 1).breaks.page);
    assert_eq!(paragraph(&opened.document, 2).plain_text(), "앞뒤");

    let page = opened.document.sections[0].page;
    assert_eq!((page.width.0, page.height.0), (59528, 84186));
    assert_eq!(
        (page.left.0, page.right.0, page.top.0, page.bottom.0),
        (8504, 8503, 5668, 4250)
    );
    assert_eq!((page.header.0, page.footer.0), (4252, 4251));
}

#[test]
fn 모양_표를_읽는다() {
    let styles = open(&[FIRST]).document.styles;
    assert_eq!(styles.fonts[Script::Hangul][1].name, "함초롬바탕");
    let plain = &styles.char_shapes[0];
    assert_eq!(
        (plain.size, plain.font[Script::Hangul], plain.ratio[Script::Latin]),
        (HwpUnit(1000), 1, 90)
    );
    assert_eq!((plain.spacing[Script::Hangul], plain.bold), (-5, false));
    let title = &styles.char_shapes[1];
    assert_eq!((title.bold, title.color.red, title.color.green), (true, 255, 128));
    // 적혀 있지 않은 값은 100%, 0이다.
    assert_eq!(
        (title.ratio[Script::Hangul], title.relative_size[Script::User]),
        (100, 100)
    );

    let body = &styles.para_shapes[0];
    assert_eq!(
        (body.indent, body.margin_left),
        (HwpUnit(-1000).into(), HwpUnit(1500).into()),
        "HwpUnitChar 갈래의 값이 실제 길이다"
    );
    assert_eq!(
        (body.line_spacing, body.hangul_break),
        (LineSpacing::Percent(160), BreakUnit::Character)
    );
    // 갈래가 없으면 길이가 두 배로 적혀 있다. 한글이 저장한 문서의 줄 위치로 확인했다.
    let centered = &styles.para_shapes[1];
    assert_eq!((centered.condense, centered.hangul_break), (20, BreakUnit::Word));
    assert_eq!(centered.line_spacing, LineSpacing::Fixed(HwpUnit(900)));
    assert_eq!(centered.space_before, HwpUnit(250).into());
}

#[test]
fn 저장된_줄의_위치를_글자_자리로_바꾼다() {
    let opened = open(&[FIRST, SECOND]);
    let token = paragraph(&opened.document, 0).source.unwrap();
    let lines = &opened.stored_layout.lines[&token];
    // 구역 정보와 단 정보가 한 자리씩이므로 "다"는 4번째 자리다.
    assert_eq!(lines.iter().map(|line| line.start).collect::<Vec<_>>(), [0, 4]);
    let expected = Line {
        start: 4,
        top: HwpUnit(1600),
        height: HwpUnit(1600),
        text_height: HwpUnit(1600),
        baseline: HwpUnit(1360),
        spacing: HwpUnit(960),
        left: HwpUnit(0),
        width: HwpUnit(42520),
        flags: 393216,
    };
    assert_eq!(lines[1], expected);
    assert_eq!(opened.stored_layout.opened, opened.document);
}

#[test]
fn 변경_추적_표시는_줄_위치에서_자리를_차지하지_않는다() {
    let marked = r#"<hp:p id="1" paraPrIDRef="0" styleIDRef="0" pageBreak="0" columnBreak="0" merged="0"><hp:run charPrIDRef="0"><hp:t>가<hp:insertBegin Id="1" TcId="1"/>나다<hp:insertEnd Id="1" TcId="1" paraend="0"/>라</hp:t></hp:run><hp:linesegarray><hp:lineseg textpos="0"/><hp:lineseg textpos="3"/></hp:linesegarray></hp:p>"#;
    let opened = open(&[marked]);
    let p = paragraph(&opened.document, 0);
    assert_eq!((p.len(), p.plain_text().as_str()), (6, "가나다라"));
    let lines = &opened.stored_layout.lines[&p.source.unwrap()];
    // 표시와 글자가 같은 위치에 있으면 줄은 표시 뒤의 글자가 아니라 표시부터 시작한다.
    assert_eq!(lines[1].start, 4);
    let mut document = opened.document.clone();
    edit(&mut document, 0, |p| {
        p.insert_text(6, "마", None);
    });
    let (saved, report) = save(&opened, &document, &stored_lines(&opened));
    let xml = part(&saved, "Contents/section0.xml");
    assert_eq!(
        xml,
        section(&[&marked
            .replace("라<", "라마<")
            .replace(r#"<hp:lineseg textpos="0"/>"#, ZERO_LINE)
            .replace(
                r#"<hp:lineseg textpos="3"/>"#,
                &ZERO_LINE.replace(r#"textpos="0""#, r#"textpos="3""#)
            )])
    );
    assert!(report.lost.is_empty());
}

const ZERO_LINE: &str = r#"<hp:lineseg textpos="0" vertpos="0" vertsize="0" textheight="0" baseline="0" spacing="0" horzpos="0" horzsize="0" flags="0"/>"#;

/// 변경 추적 번호가 붙은 run과 글자 스타일이 붙은 글
fn styled(text: &str) -> String {
    format!(r#"<hp:run charPrIDRef="0" charTcId="4"><hp:t charStyleIDRef="3">{text}</hp:t></hp:run>"#)
}

fn runs_of(file: &[u8]) -> Vec<String> {
    let xml = part(file, "Contents/section0.xml");
    let paragraphs = xml.split("<hp:p ").skip(1);
    paragraphs
        .map(|p| p[p.find("<hp:run").unwrap()..p.rfind("</hp:run>").unwrap() + 9].to_owned())
        .collect()
}

#[test]
fn 글자_스타일과_변경_추적_번호는_글을_고치고_나누고_이어도_따라간다() {
    let plain = r#"<hp:run charPrIDRef="0"><hp:t>둘째 문단</hp:t></hp:run>"#;
    let opened = open(&[SECOND, &SECOND.replace(plain, &styled("둘째 문단"))]);
    // 표시 둘이 앞에 있어서 글은 2부터다.
    assert_eq!(paragraph(&opened.document, 1).len(), 9);
    let after = |change: &dyn Fn(&mut Document)| {
        let mut document = opened.document.clone();
        change(&mut document);
        let (saved, report) = save(&opened, &document, &SettledLayout::default());
        assert!(report.lost.is_empty() && report.removed.is_empty(), "{report:?}");
        runs_of(&saved)
    };
    let typed = after(&|document| edit(document, 1, |p| drop_count(p.insert_text(3, "a", None))));
    assert_eq!(typed, [plain.to_owned(), styled("둘a째 문단")]);
    let split = after(&|document| {
        let paragraphs = &mut Arc::make_mut(&mut document.sections[0]).paragraphs;
        let tail = Arc::make_mut(&mut paragraphs[1]).split_off(4);
        paragraphs.push(Arc::new(tail));
    });
    assert_eq!(split, [plain.to_owned(), styled("둘째"), styled(" 문단")]);
    let joined = after(&|document| {
        let below = Arc::make_mut(&mut document.sections[0]).paragraphs.remove(1);
        edit(document, 0, |p| p.append(&below));
    });
    assert_eq!(joined, [format!("{plain}{}", styled("둘째 문단"))]);
    let emptied = after(&|document| edit(document, 1, |p| p.remove(2..7)));
    assert_eq!(emptied, [plain.to_owned(), styled("")]);
}

fn drop_count(_: usize) {}

/// 형광펜의 색은 시작 표시에만 있다. 색을 읽어도 표시 자체는 원본 그대로 저장된다.
#[test]
fn 형광펜의_색을_읽고_글을_고쳐도_원본의_표시가_남는다() {
    let body = |text: &str| {
        format!(
            r#"<hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>{text}</hp:t></hp:run></hp:p>"#
        )
    };
    let marked = |inside: &str| format!(r##"가<hp:markpenBegin color="#FFFF00"/>{inside}<hp:markpenEnd/>라"##);
    let opened = open(&[&body(&marked("나다"))]);
    let settings: Vec<_> = paragraph(&opened.document, 0)
        .controls()
        .map(|(_, own)| own.setting.clone())
        .collect();
    let yellow = Setting::Highlight(Color {
        red: 255,
        green: 255,
        blue: 0,
    });
    assert_eq!(settings, [Some(yellow), None]);
    let mut document = opened.document.clone();
    edit(&mut document, 0, |p| drop_count(p.insert_text(3, "새", None)));
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    assert!(report.lost.is_empty(), "{report:?}");
    assert!(part(&saved, "Contents/section0.xml").contains(&marked("나새다")));
}

#[test]
fn 탭에_모르는_속성이_있어도_남는다() {
    let tab = r#"<hp:tab width="4000" leader="3" type="1" vendor='x'/>"#;
    let opened = open(&[&SECOND.replace("둘째 문단", &format!("둘{tab}째"))]);
    let mut document = opened.document.clone();
    edit(&mut document, 0, |p| drop_count(p.insert_text(0, "a\t", None)));
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    let new = r#"<hp:tab width="0" leader="0" type="0"/>"#;
    let expected = format!(r#"<hp:run charPrIDRef="0"><hp:t>a{new}둘{tab}째</hp:t></hp:run>"#);
    assert_eq!((runs_of(&saved), report.lost.len()), (vec![expected], 0));
}

#[test]
fn 구역이_없는_문서는_저장하지_않는다() {
    let opened = open(&[FIRST, SECOND]);
    let mut document = opened.document.clone();
    document.sections.clear();
    let result = write(
        &document,
        &SettledLayout::default(),
        Some(&opened.source),
        Some(&opened.inventory),
    );
    assert!(matches!(result, Err(WriteError::Package(why)) if why.contains("구역")));
}

#[test]
fn 담을_수_없는_글자나_모르는_자식이_사라지면_알린다() {
    let odd = SECOND.replace("둘째", "둘\u{fffc}째");
    let extended = SECOND.replace("<hp:linesegarray>", "<hp:note a='1'/><hp:linesegarray>");
    let opened = open(&[&odd, &extended]);
    let (_, untouched) = save(&opened, &opened.document, &stored_lines(&opened));
    assert!(untouched.lost.is_empty());
    let mut document = opened.document.clone();
    let below = Arc::make_mut(&mut document.sections[0]).paragraphs.remove(1);
    edit(&mut document, 0, |p| p.append(&below));
    let (_, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(
        report.lost,
        ["구역 1 문단 1: 글에 담을 수 없는 글자", "문단의 note 1개"]
    );
}

#[test]
fn 이름_공간_선언이_떨어져_나갈_파일은_만들지_않는다() {
    let inner = SECOND.replace(
        "둘째 문단</hp:t>",
        r#"둘째 문단</hp:t><hp:ctrl xmlns:v="urn:v"><v:thing/></hp:ctrl>"#,
    );
    let opened = open(&[&inner]);
    save(&opened, &opened.document, &stored_lines(&opened));
    let mut document = opened.document.clone();
    edit(&mut document, 0, |p| drop_count(p.insert_text(0, "a", None)));
    let result = write(
        &document,
        &SettledLayout::default(),
        Some(&opened.source),
        Some(&opened.inventory),
    );
    assert!(matches!(result, Err(WriteError::Package(why)) if why.contains("이름 공간")));
}

#[test]
fn 작은_파일이_끝없이_불어나지_않는다() {
    let twice = CONTENT.replace(
        r#"<opf:itemref idref="section0"/>"#,
        r#"<opf:itemref idref="section0"/><opf:itemref idref="section0"/>"#,
    );
    let file = package_from(&section(&[SECOND]), &twice, &[]);
    assert!(matches!(read(&file), Err(ReadError::Damaged(why)) if why.contains("두 번")));
    let many = format!("{SECTION_OPEN}{}{SECTION_CLOSE}", "<a/>".repeat(1 << 22));
    assert!(matches!(read(&package(&many)), Err(ReadError::Damaged(why)) if why.contains("너무 많다")));
}

#[test]
fn 탭이_아주_많은_문단도_금방_읽는다() {
    let tabs = r#"<hp:tab width="1" leader="0" type="0"/>가"#.repeat(200_000);
    let started = std::time::Instant::now();
    let opened = open(&[&SECOND.replace("둘째 문단", &tabs)]);
    assert_eq!(paragraph(&opened.document, 0).len(), 400_000);
    // 1초 안팎이면 읽는다. 탭마다 앞의 글을 다시 훑으면 1분 가까이 걸린다.
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
}

#[test]
fn 글자_경계가_아닌_줄은_통째로_버린다() {
    let broken = FIRST.replace(r#"textpos="18""#, r#"textpos="12""#);
    let opened = open(&[&broken]);
    assert!(opened.stored_layout.lines.is_empty());
}

#[test]
fn 고치지_않고_저장하면_모든_파트가_같다() {
    let original = package(&section(&[FIRST, SECOND, THIRD]));
    let opened = read(&original).unwrap();
    let (saved, report) = save(&opened, &opened.document, &stored_lines(&opened));
    assert_eq!(saved, original);
    assert_eq!(
        (report.rewritten.len(), report.lost.len(), report.removed.len()),
        (0, 0, 0)
    );
}

#[test]
fn 문단_사이의_빈칸도_그대로_둔다() {
    let spaced = format!("{SECTION_OPEN}\n  {FIRST}\n  {SECOND}\n{THIRD}\n{SECTION_CLOSE}");
    let original = package(&spaced);
    let opened = read(&original).unwrap();
    assert_eq!(save(&opened, &opened.document, &stored_lines(&opened)).0, original);
}

#[test]
fn 바이트_순서_표시로_시작해도_자리가_밀리지_않는다() {
    let opened = read(&package(&format!("\u{feff}{}", section(&[SECOND, THIRD])))).unwrap();
    let mut document = opened.document.clone();
    edit(&mut document, 1, |p| {
        p.insert_text(1, "!", None);
    });
    let (saved, _) = save(&opened, &document, &SettledLayout::default());
    let expected = section(&[SECOND, &THIRD.replace("앞<", "앞!<")]);
    assert_eq!(part(&saved, "Contents/section0.xml"), format!("\u{feff}{expected}"));
}

#[test]
fn 고친_문단만_바뀐다() {
    let opened = open(&[FIRST, SECOND, THIRD]);
    let mut document = opened.document.clone();
    edit(&mut document, 1, |p| {
        p.insert_text(2, "<새>", None);
    });
    let mut settled = stored_lines(&opened);
    let line = Line {
        width: HwpUnit(42520),
        height: HwpUnit(1000),
        ..Line::default()
    };
    settled.lines.insert(path(1), [line, Line { start: 5, ..line }].into());
    let (saved, report) = save(&opened, &document, &settled);

    let expected = r#"<hp:p  id='8'  paraPrIDRef="1" styleIDRef="0" pageBreak="1" columnBreak="0" merged="0" vendor="x"><hp:run charPrIDRef="0"><hp:t>둘째&lt;새&gt; 문단</hp:t></hp:run><hp:linesegarray><hp:lineseg textpos="0" vertpos="0" vertsize="1000" textheight="0" baseline="0" spacing="0" horzpos="0" horzsize="42520" flags="0"/><hp:lineseg textpos="5" vertpos="0" vertsize="1000" textheight="0" baseline="0" spacing="0" horzpos="0" horzsize="42520" flags="0"/></hp:linesegarray></hp:p>"#;
    assert_eq!(
        part(&saved, "Contents/section0.xml"),
        section(&[FIRST, expected, THIRD])
    );
    assert_eq!(report.rewritten.len(), 1);
    assert_eq!(part(&saved, "Unknown/thing.bin"), "?");
}

#[test]
fn 고친_문단의_컨트롤과_탭과_모양이_남는다() {
    let opened = open(&[FIRST, SECOND, THIRD]);
    let mut document = opened.document.clone();
    edit(&mut document, 0, |p| {
        p.insert_text(5, "!", None);
    });
    edit(&mut document, 2, |p| {
        p.insert_text(1, "!", None);
    });
    let mut settled = stored_lines(&opened);
    settled.lines.remove(&path(2));
    let (saved, report) = save(&opened, &document, &settled);
    let xml = part(&saved, "Contents/section0.xml");
    // 고친 글자 말고는 원본과 같다. 나뉘어 있던 같은 모양의 run은 하나로 합쳐진다.
    let first = FIRST.replace(r#"</hp:run><hp:run charPrIDRef="0"><hp:t>가나다"#, "<hp:t>가나다!");
    let third = THIRD.replace("앞<", "앞!<");
    assert_eq!(xml, section(&[&first, SECOND, &third]));
    assert!(report.lost.is_empty(), "{report:?}");
}

#[test]
fn 줄의_자리만_달라지면_글은_원본_바이트_그대로다() {
    let opened = open(&[FIRST, SECOND]);
    let mut settled = stored_lines(&opened);
    let mut moved = settled.lines[&path(1)].to_vec();
    moved[0].top = HwpUnit(5760);
    settled.lines.insert(path(1), moved.into());
    let (saved, _) = save(&opened, &opened.document, &settled);
    let expected = SECOND.replace(r#"vertpos="4160""#, r#"vertpos="5760""#);
    assert_eq!(part(&saved, "Contents/section0.xml"), section(&[FIRST, &expected]));
}

#[test]
fn 문단을_나누고_지운_결과를_다시_읽으면_같다() {
    let opened = open(&[FIRST, SECOND, THIRD]);
    let mut document = opened.document.clone();
    let body = Arc::make_mut(&mut document.sections[0]);
    let mut head = Paragraph::clone(&body.paragraphs[1]);
    let tail = head.split_off(3);
    body.paragraphs.splice(1..3, [Arc::new(head), Arc::new(tail)]);
    let (saved, report) = save(&opened, &document, &SettledLayout::default());

    let again = read(&saved).unwrap().document;
    let texts: Vec<String> = again.sections[0].paragraphs.iter().map(|p| p.plain_text()).collect();
    assert_eq!(texts, ["가나다&\t라\n마\u{a0}바", "둘째 ", "문단"]);
    assert_eq!(paragraph(&again, 2).para_shape, paragraph(&document, 1).para_shape);
    assert!(!paragraph(&again, 2).breaks.page);
    // 표가 든 문단을 지운 것은 사용자가 한 일이라 손실이 아니다.
    assert_eq!(report.removed.len(), 1);
    assert!(report.lost.is_empty());
}

#[test]
fn 한글_문서가_아니면_이유를_말한다() {
    assert!(matches!(read(b"PK garbage"), Err(ReadError::Damaged(_))));
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    zip.start_file("a.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    assert!(matches!(
        read(&zip.finish().unwrap().into_inner()),
        Err(ReadError::NotHwpx)
    ));
    assert!(matches!(
        read(&package("<hs:sec><hp:p></hs:sec>")),
        Err(ReadError::Damaged(_))
    ));
}

#[test]
fn 돌려_쓰는_용지는_너비와_높이가_바뀐다() {
    let turned = FIRST.replace("WIDELY", "NARROWLY");
    let page = open(&[&turned]).document.sections[0].page;
    assert_eq!((page.width.0, page.height.0), (84186, 59528));
}

#[test]
fn 순서가_어긋난_줄은_통째로_버린다() {
    let line = |at: usize| format!(r#"<hp:lineseg textpos="{at}"/>"#);
    let stored = |lines: String| {
        let text = SECOND
            .replace("<hp:linesegarray>", "<hp:x>")
            .replace("</hp:linesegarray>", "</hp:x>");
        let body = format!("<hp:linesegarray>{lines}</hp:linesegarray></hp:p>");
        !open(&[&text.replace("</hp:p>", &body)]).stored_layout.lines.is_empty()
    };
    assert!(stored(line(0) + &line(2) + &line(4)));
    assert!(!stored(line(0) + &line(4) + &line(2)));
    assert!(!stored(line(2)), "첫 줄은 문단 처음에서 시작해야 한다");
    assert!(!stored(String::new()));
}

#[test]
fn 고친_문단에서_모르는_자식도_남는다() {
    let extended = SECOND.replace(
        "<hp:linesegarray>",
        r#"<vendor:note a='1'>x</vendor:note><hp:linesegarray>"#,
    );
    let opened = open(&[&extended]);
    let mut document = opened.document.clone();
    edit(&mut document, 0, |p| {
        p.insert_text(0, "a", None);
    });
    let (saved, _) = save(&opened, &document, &stored_lines(&opened));
    assert_eq!(
        part(&saved, "Contents/section0.xml"),
        section(&[&extended.replace("둘째", "a둘째")])
    );
}

#[test]
fn 끝없이_중첩된_파일은_손상으로_알린다() {
    let deep = format!(
        "{}{}",
        "<hp:p><hp:run>".repeat(100_000),
        "</hp:run></hp:p>".repeat(100_000)
    );
    assert!(matches!(read(&package(&section(&[&deep]))), Err(ReadError::Damaged(_))));
}

/// 두 칸과 캡션이 있고 둘째 칸 안에 또 표가 있는 문단. 줄바꿈과 모르는 속성까지 그대로 남아야 한다.
const NESTED: &str = r#"<hp:p id="9"  paraPrIDRef='0' styleIDRef="0" vendor="x"><hp:run charPrIDRef="0"><hp:t>앞</hp:t><hp:tbl id="55" rowCnt="1"><hp:caption side="TOP"><hp:subList><hp:p id="1" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>캡션</hp:t></hp:run></hp:p></hp:subList></hp:caption><hp:tr><hp:tc name="왼쪽"><hp:subList vertAlign="CENTER">
  <hp:p id="2" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>하나</hp:t></hp:run></hp:p>
  <hp:p id="3" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>둘</hp:t></hp:run></hp:p>
</hp:subList><hp:cellAddr colAddr="0" rowAddr="0"/></hp:tc><hp:tc><hp:subList><hp:p id="4" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:rect><hp:drawText><hp:subList><hp:p id="5" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>깊은 글</hp:t></hp:run></hp:p></hp:subList></hp:drawText></hp:rect></hp:run></hp:p></hp:subList></hp:tc></hp:tr></hp:tbl></hp:run></hp:p>"#;

/// `trail`은 바깥에서 안으로 적은 (컨트롤 순번, 목록, 문단)이다.
fn inside(
    paragraph: &mut Paragraph,
    trail: &[(usize, usize, usize)],
    change: &mut dyn FnMut(&mut Vec<Arc<Paragraph>>, usize),
) {
    let [(at, list, index), rest @ ..] = trail else { return };
    let (offset, _) = paragraph.controls().nth(*at).unwrap();
    let control = paragraph.control_mut(offset).unwrap();
    let own = &mut control.lists[*list].paragraphs;
    if rest.is_empty() {
        change(own, *index);
    } else {
        inside(Arc::make_mut(&mut own[*index]), rest, change);
    }
}

#[test]
fn 컨트롤_안의_글을_순서대로_읽는다() {
    let opened = open(&[NESTED, SECOND]);
    let texts: Vec<_> = opened
        .document
        .every_paragraph()
        .map(|(path, p)| (depth(&path), p.plain_text()))
        .collect();
    // 캡션은 파일에서 칸보다 앞에 있지만 칸의 순번을 밀지 않게 맨 뒤다.
    let expected = [
        (0, "앞"),
        (1, "하나"),
        (1, "둘"),
        (1, ""),
        (2, "깊은 글"),
        (1, "캡션"),
        (0, "둘째 문단"),
    ];
    assert_eq!(texts, expected.map(|(depth, text)| (depth, text.to_owned())));
    let Inline::Control(table) = &paragraph(&opened.document, 0).inlines()[0] else {
        panic!()
    };
    let roles: Vec<ListRole> = table.lists.iter().map(|list| list.role).collect();
    assert_eq!(roles, [ListRole::Cell, ListRole::Cell, ListRole::Caption]);
}

fn depth(path: &ParagraphPath) -> usize {
    path.owner().map_or(0, |(owner, _)| 1 + depth(&owner.path))
}

#[test]
fn 안쪽_글을_고치면_그_문단의_글자만_바뀐다() {
    let opened = open(&[NESTED, SECOND]);
    let after = |trail: &[(usize, usize, usize)], change: &mut dyn FnMut(&mut Vec<Arc<Paragraph>>, usize)| {
        let mut document = opened.document.clone();
        edit(&mut document, 0, |p| inside(p, trail, change));
        let (saved, report) = save(&opened, &document, &SettledLayout::default());
        assert_eq!(report.lost, Vec::<String>::new());
        part(&saved, "Contents/section0.xml")
    };
    let mut insert =
        |own: &mut Vec<Arc<Paragraph>>, at: usize| drop_count(Arc::make_mut(&mut own[at]).insert_text(0, "!", None));
    for (trail, old) in [
        (&[(0, 0, 1)][..], "둘<"),
        (&[(0, 1, 0), (0, 0, 0)], "깊은 글<"),
        (&[(0, 2, 0)], "캡션<"),
    ] {
        let expected = section(&[&NESTED.replace(old, &format!("!{old}")), SECOND]);
        assert_eq!(after(trail, &mut insert), expected, "{old}");
    }
    // 칸에 문단을 더하고 빼는 것도 그 칸 안에서만 일어난다.
    let removed = after(&[(0, 0, 0)], &mut |own, at| drop(own.remove(at)));
    let first = r#"<hp:p id="2" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>하나</hp:t></hp:run></hp:p>
  "#;
    assert_eq!(removed, section(&[&NESTED.replace(first, ""), SECOND]));
}

#[test]
fn 안쪽_글의_줄_배치도_저장한다() {
    let opened = open(&[NESTED, SECOND]);
    let (path, _) = opened.document.every_paragraph().nth(4).unwrap();
    let mut settled = SettledLayout::default();
    let line = Line {
        height: HwpUnit(777),
        ..Line::default()
    };
    settled.lines.insert(path, vec![line].into());
    let (saved, _) = save(&opened, &opened.document, &settled);
    let text = part(&saved, "Contents/section0.xml");
    let start = text.find("깊은 글").unwrap();
    assert!(text[start..start + 200].contains(r#"vertsize="777""#), "{text}");
    assert_eq!(
        text.matches("lineseg ").count(),
        section(&[NESTED, SECOND]).matches("lineseg ").count() + 1
    );
}

#[test]
fn 칸을_비우면_잃었다고_말한다() {
    let opened = open(&[NESTED, SECOND]);
    let lost = |change: &dyn Fn(&mut doocom_model::paragraph::Control)| {
        let mut document = opened.document.clone();
        edit(&mut document, 0, |p| change(p.control_mut(1).unwrap()));
        save(&opened, &document, &SettledLayout::default()).1.lost
    };
    assert_eq!(
        lost(&|control| control.lists[1].paragraphs.clear()),
        ["구역 1 문단 1: 2번째 글을 비운 것"]
    );
}

/// 속성이 붙은 글(변경 추적 번호 등) 가운데서 문단을 나누고 그 사이에 고치지 않은 문단을 둔 것
#[test]
fn 속성이_지나가는_고치지_않은_문단에도_속성을_적는다() {
    let styled = SECOND.replace(
        r#"<hp:run charPrIDRef="0">"#,
        r#"<hp:run charPrIDRef="0" charTcId="4">"#,
    );
    let opened = open(&[&styled, SECOND]);
    let mut document = opened.document.clone();
    let own = &mut Arc::make_mut(&mut document.sections[0]).paragraphs;
    let tail = Arc::make_mut(&mut own[0]).split_off(3);
    own.push(Arc::new(tail));
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(report.lost, Vec::<String>::new());
    assert_eq!(
        part(&saved, "Contents/section0.xml").matches(r#"charTcId="4""#).count(),
        3
    );
}

#[test]
fn 표의_틀을_읽는다() {
    let cell = |attributes: &str, list: &str, rest: &str| {
        format!(
            r#"<hp:tc {attributes}><hp:subList {list}><hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"/></hp:p></hp:subList>{rest}</hp:tc>"#
        )
    };
    let first = cell(
        r#"header="1" hasMargin="1" protect="1" editable="1" borderFillIDRef="4""#,
        r#"textDirection="VERTICALALL" lineWrap="SQUEEZE" vertAlign="BOTTOM""#,
        r#"<hp:cellAddr colAddr="0" rowAddr="0"/><hp:cellSpan colSpan="2" rowSpan="3"/><hp:cellSz width="1000" height="2000"/><hp:cellMargin left="1" right="2" top="3" bottom="4"/>"#,
    );
    let second = cell(
        r#"header="0" hasMargin="0" protect="0" editable="0" borderFillIDRef="0""#,
        r#"textDirection="HORIZONTAL" lineWrap="BREAK" vertAlign="CENTER""#,
        r#"<hp:cellAddr colAddr="2" rowAddr="0"/><hp:cellSpan colSpan="1" rowSpan="1"/><hp:cellSz width="500" height="600"/>"#,
    );
    let xml = format!(
        r#"<hp:p id="1" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:tbl pageBreak="TABLE" repeatHeader="1" rowCnt="3" colCnt="3" cellSpacing="7" borderFillIDRef="2" noAdjust="1"><hp:inMargin left="5" right="6" top="7" bottom="8"/><hp:cellzoneList><hp:cellzone startRowAddr="1" startColAddr="0" endRowAddr="2" endColAddr="1" borderFillIDRef="9"/></hp:cellzoneList><hp:tr>{first}{second}</hp:tr><hp:tr/><hp:tr/></hp:tbl></hp:run></hp:p>"#
    );
    let opened = open(&[&xml]);
    let table = paragraph(&opened.document, 0)
        .controls()
        .next()
        .unwrap()
        .1
        .table
        .clone()
        .unwrap();
    assert_eq!(*table, expected_table());
    // 칸과 글의 짝이 맞지 않으면 틀을 믿지 않고 글만 다룬다.
    let broken = xml.replacen(
        "<hp:subList textDirection=\"HORIZONTAL\"",
        "<hp:other textDirection=\"HORIZONTAL\"",
        1,
    );
    let end = broken.rfind("</hp:subList>").unwrap();
    let broken = format!(
        "{}</hp:other>{}",
        &broken[..end],
        &broken[end + "</hp:subList>".len()..]
    );
    let opened = open(&[&broken]);
    let (_, control) = paragraph(&opened.document, 0).controls().next().unwrap();
    assert_eq!((control.lists.len(), &control.table), (1, &None));
}

fn expected_table() -> Table {
    let sides = |values: [i32; 4]| {
        let [left, right, top, bottom] = values.map(HwpUnit);
        Sides {
            left,
            right,
            top,
            bottom,
        }
    };
    Table {
        rows: 3,
        columns: 3,
        cells: vec![
            Cell {
                row: 0,
                column: 0,
                row_span: 3,
                column_span: 2,
                width: HwpUnit(1000),
                height: HwpUnit(2000),
                padding: sides([1, 2, 3, 4]),
                own_padding: true,
                border_fill: Some(BorderFillId(4)),
                vertical_alignment: CellAlignment::Bottom,
                wrap: Wrap::Squeeze,
                direction: TextDirection::VerticalUpright,
                header: true,
                protected: true,
                editable: true,
                name: String::new(),
            },
            Cell {
                column: 2,
                row_span: 1,
                column_span: 1,
                width: HwpUnit(500),
                height: HwpUnit(600),
                vertical_alignment: CellAlignment::Center,
                ..Cell::default()
            },
        ],
        spacing: HwpUnit(7),
        padding: sides([5, 6, 7, 8]),
        border_fill: Some(BorderFillId(2)),
        zones: vec![Zone {
            first_row: 1,
            first_column: 0,
            last_row: 2,
            last_column: 1,
            border_fill: Some(BorderFillId(9)),
        }],
        page_break: TableBreak::BetweenCells,
        repeat_header: true,
        fixed: true,
        label: None,
    }
}

const MASTER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<masterPage xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph" id="masterpage0" type="EVEN" pageNumber="0" pageDuplicate="0" pageFront="0"><hp:subList vertAlign="TOP"><hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>짝수 쪽</hp:t></hp:run></hp:p>
<hp:p id="1" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>둘째 줄</hp:t></hp:run></hp:p></hp:subList></masterPage>"#;

/// 바탕쪽은 구역 정의가 이름으로 가리키는 다른 파트에 있다.
#[test]
fn 바탕쪽을_읽고_고친다() {
    let odd = MASTER.replace("짝수", "홀수").replace("masterpage0", "masterpage1");
    let odd = odd.replace(
        r#"type="EVEN" pageNumber="0" pageDuplicate="0""#,
        r#"type="OPTIONAL_PAGE" pageNumber="3" pageDuplicate="1""#,
    );
    let first = r#"<hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:secPr id=""><hp:masterPage idRef="masterpage0"/><hp:masterPage idRef="masterpage1"/><hp:masterPage idRef="masterpage0"/><hp:masterPage idRef="없음"/></hp:secPr><hp:t>본문</hp:t></hp:run></hp:p>"#;
    let items = [0, 1].map(|n| format!(r#"<opf:item id="masterpage{n}" href="Contents/masterpage{n}.xml"/>"#));
    let content = CONTENT.replace("</opf:manifest>", &format!("{}</opf:manifest>", items.concat()));
    let parts = [
        ("Contents/masterpage0.xml", MASTER),
        ("Contents/masterpage1.xml", &odd[..]),
    ];
    let body = section(&[first, SECOND]);
    let file = package_from(&body, &content, &parts);
    let opened = read(&file).unwrap();
    let texts: Vec<_> = opened.document.every_paragraph().map(|(_, p)| p.plain_text()).collect();
    assert_eq!(texts, ["본문", "짝수 쪽", "둘째 줄", "홀수 쪽", "둘째 줄", "둘째 문단"]);
    let (_, settings) = paragraph(&opened.document, 0).controls().next().unwrap();
    let roles: Vec<ListRole> = settings.lists.iter().map(|list| list.role).collect();
    assert_eq!(roles, [ListRole::MasterPage; 2]);
    let even = MasterPage {
        pages: MasterPages::Even,
        ..MasterPage::default()
    };
    let third = MasterPage {
        pages: MasterPages::At(3),
        overlaps: true,
        in_front: false,
    };
    assert_eq!(settings.setting, Some(Setting::MasterPages(vec![even, third])));
    assert_eq!(save(&opened, &opened.document, &SettledLayout::default()).0, file);

    // 본문과 홀수 쪽을 함께 고쳐도 각자의 파트에서 그 글만 바뀐다.
    let mut document = opened.document.clone();
    edit(&mut document, 0, |p| {
        p.insert_text(p.len(), "!", None);
        inside(p, &[(0, 1, 1)], &mut |own, at| {
            Arc::make_mut(&mut own[at]).insert_text(0, "?", None);
        });
    });
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(report.lost, Vec::<String>::new());
    assert_eq!(part(&saved, "Contents/section0.xml"), body.replace("본문", "본문!"));
    assert_eq!(part(&saved, "Contents/masterpage0.xml"), MASTER);
    assert_eq!(part(&saved, "Contents/masterpage1.xml"), odd.replace("둘째", "?둘째"));
}

/// 앞 구역의 것으로만 읽으므로, 다른 형식으로 바꾸면 뒤 구역의 바탕쪽이 없어진다고 말해야 한다.
#[test]
fn 두_구역이_함께_쓰는_바탕쪽은_목록에_적는다() {
    let first = r#"<hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:secPr id=""><hp:masterPage idRef="masterpage0"/></hp:secPr><hp:t>본문</hp:t></hp:run></hp:p>"#;
    let items = r#"<opf:item id="masterpage0" href="Contents/masterpage0.xml"/><opf:item id="section1" href="Contents/section1.xml"/></opf:manifest>"#;
    let content = CONTENT.replace("</opf:manifest>", items);
    let content = content.replace("</opf:spine>", r#"<opf:itemref idref="section1"/></opf:spine>"#);
    let body = section(&[first]);
    let parts = [
        ("Contents/masterpage0.xml", MASTER),
        ("Contents/section1.xml", &body[..]),
    ];
    let opened = read(&package_from(&body, &content, &parts)).unwrap();
    assert_eq!(opened.document.sections.len(), 2);
    let left: Vec<String> = opened.inventory.left_behind().collect();
    assert_eq!(left, ["다른 구역과 함께 쓰는 바탕쪽 1개", "파트 Unknown/thing.bin 1개"]);
    let mut document = opened.document.clone();
    edit(&mut document, 0, |p| {
        p.insert_text(p.len(), "!", None);
    });
    let (_, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(report.lost, Vec::<String>::new());
}

/// 그림을 가리키는 이름에는 정해진 꼴이 없다. `bmp1`과 `image1`은 다른 그림이고, 모르는 이름은 아무것도 아니다.
#[test]
fn 그림을_목차의_이름으로_찾는다() {
    let item = |id: &str, href: &str, inside: u8| {
        format!(r#"<opf:item id="{id}" href="{href}" media-type="image/x" isEmbeded="{inside}"/>"#)
    };
    let items = [
        item("image1", "BinData/image1.PNG", 1),
        item("bmp1", "BinData/b.bmp", 1),
        item("logo", "BinData/l.jpg", 0),
        item("밖", r"D:\그림\밖.png", 0),
        item("없음", "BinData/none.gif", 1),
    ];
    let content = CONTENT.replace("</opf:manifest>", &format!("{}</opf:manifest>", items.concat()));
    let fill = |id: usize, name: &str| {
        format!(
            r#"<hh:borderFill id="{id}" threeD="0"><hc:fillBrush><hc:imgBrush mode="TILE"><hc:img binaryItemIDRef="{name}" bright="0" contrast="0" effect="REAL_PIC" alpha="0"/></hc:imgBrush></hc:fillBrush></hh:borderFill>"#
        )
    };
    let names = ["image1", "bmp1", "logo", "image7"];
    let fills: String = (1..).zip(names).map(|(id, name)| fill(id, name)).collect();
    let bullet = r#"<hh:bullets itemCnt="1"><hh:bullet id="1" char="•" useImage="1"><hc:img binaryItemIDRef="bmp1" bright="0" contrast="0" effect="REAL_PIC" alpha="0"/></hh:bullet></hh:bullets>"#;
    let tables = format!(r#"<hh:borderFills itemCnt="4">{fills}</hh:borderFills>{bullet}</hh:refList>"#);
    let header = HEADER.replace("</hh:refList>", &tables);
    let files = [
        ("BinData/image1.PNG", "하나"),
        ("BinData/b.bmp", "둘"),
        ("BinData/l.jpg", "셋"),
    ];
    let opened = read(&package_of(&header, &section(&[SECOND]), &content, &files)).unwrap();

    let Document { styles, resources, .. } = &opened.document;
    let fill_of = |id: u32| {
        styles
            .border_fills
            .get(id)
            .unwrap()
            .fill
            .image
            .map(|fill| fill.image.resource)
    };
    let content_of = |id: ResourceId| match &resources.get(id.0).unwrap().data {
        ResourceData::Stored(token) => String::from_utf8(opened.source.resource(*token).unwrap()).unwrap(),
        other => panic!("{other:?}"),
    };
    let fills = [1, 2, 3].map(|id| content_of(fill_of(id).unwrap()));
    assert_eq!((fills, fill_of(4)), (["하나", "둘", "셋"].map(str::to_owned), None));
    assert_eq!(content_of(styles.bullets.get(1).unwrap().image.unwrap().resource), "둘");
    let extensions: Vec<&str> = resources.as_slice().iter().map(|own| &own.extension[..]).collect();
    assert_eq!(extensions, ["png", "bmp", "jpg", "png", "gif"]);
    assert_eq!(
        resources.get(4).unwrap().data,
        ResourceData::Linked(r"D:\그림\밖.png".into())
    );
    assert_eq!(resources.get(5).unwrap().data, ResourceData::Missing);

    // 고치거나 더한 채우기도 목차의 이름으로 적는다.
    let mut document = opened.document.clone();
    let styles = Arc::make_mut(&mut document.styles);
    let mut added = styles.border_fills.get(3).unwrap().clone();
    added.shadow = true;
    styles.border_fills.get_mut(2).unwrap().fill = added.fill.clone();
    styles.border_fills.push(added);
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(report.lost, Vec::<String>::new());
    let written = part(&saved, "Contents/header.xml");
    assert_eq!(written.matches(r#"binaryItemIDRef="logo""#).count(), 3);
    assert_eq!(
        written.matches(r#"binaryItemIDRef="bmp1""#).count(),
        1,
        "글머리표의 것만 남는다"
    );
}

/// 지운 글이 미리보기에 남으면 파일을 받은 사람이 읽을 수 있다. 표의 칸은 `<글>`로, 줄마다 줄을 바꿔 적는다.
#[test]
fn 본문을_고치면_미리보기_글도_새로_적는다() {
    let cell = |row: u32, column: u32, rows: u32, text: &str| {
        format!(
            r#"<hp:tc><hp:subList><hp:p paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>{text}</hp:t></hp:run></hp:p></hp:subList><hp:cellAddr colAddr="{column}" rowAddr="{row}"/><hp:cellSpan colSpan="1" rowSpan="{rows}"/></hp:tc>"#
        )
    };
    let rows = [
        [cell(0, 0, 1, "가"), cell(0, 1, 1, "나")],
        [cell(1, 0, 2, "다"), cell(1, 1, 1, "라")],
    ]
    .map(|row| row.concat());
    let rows = format!(
        "<hp:tr>{}</hp:tr><hp:tr>{}</hp:tr><hp:tr>{}</hp:tr>",
        rows[0],
        rows[1],
        cell(2, 1, 1, "마")
    );
    let table = format!(
        r#"<hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:tbl rowCnt="3" colCnt="2">{rows}</hp:tbl></hp:run></hp:p>"#
    );
    let opened = open(&[&table, SECOND, SECOND]);
    let preview = |document: &Document| {
        part(
            &save(&opened, document, &SettledLayout::default()).0,
            "Preview/PrvText.txt",
        )
    };
    assert_eq!(preview(&opened.document), "미리보기");
    let mut document = opened.document.clone();
    edit(&mut document, 1, |p| p.remove(0..p.len()));
    assert_eq!(preview(&document), "<가><나>\r\n<다><라><마>\r\n\r\n둘째 문단\r\n");
}

#[test]
fn 문서_정보를_읽고_바뀐_것만_새로_적는다() {
    let metadata = r#"<opf:metadata><opf:title>제목 &amp; 더</opf:title><opf:language>ko</opf:language><opf:meta name="creator" content="text">성진</opf:meta><opf:meta name="subject" content="text"/><opf:meta name="description" content="text" xml:space="preserve">첫 줄
둘째 줄</opf:meta><opf:meta name="CreatedDate" content="text">2026-12-24T13:40:59Z</opf:meta><opf:meta name="ModifiedDate" content="text"></opf:meta><opf:meta name="회사" content="text">두컴</opf:meta></opf:metadata>"#;
    let content = |metadata: &str| CONTENT.replace("<opf:manifest>", &format!("{metadata}<opf:manifest>"));
    let opened = read(&package_from(&section(&[SECOND]), &content(metadata), &[])).unwrap();
    let expected = Information {
        title: "제목 & 더".into(),
        author: "성진".into(),
        comments: "첫 줄\n둘째 줄".into(),
        created: Some(Timestamp(1_798_119_659)),
        ..Information::default()
    };
    assert_eq!(*opened.document.information, expected);
    let unknown = opened.inventory.items.keys().filter(|name| name.contains("문서 정보"));
    assert_eq!(
        unknown.collect::<Vec<_>>(),
        ["문서 정보의 회사"],
        "다른 형식으로 옮기지 못하는 것"
    );

    let mut document = opened.document.clone();
    let information = Arc::make_mut(&mut document.information);
    information.title = "<새> 제목".into();
    information.subject = "주제".into();
    information.keywords = "하나".into();
    information.created = None;
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(report.lost, Vec::<String>::new());
    let space = r#"content="text" xml:space="preserve""#;
    let written = metadata
        .replace("제목 &amp; 더", "&lt;새&gt; 제목")
        .replace(
            r#"<opf:meta name="subject" content="text"/>"#,
            &format!(r#"<opf:meta name="subject" {space}>주제</opf:meta>"#),
        )
        .replace(
            r#"<opf:meta name="CreatedDate" content="text">2026-12-24T13:40:59Z<"#,
            &format!(r#"<opf:meta name="CreatedDate" {space}><"#),
        )
        .replace(
            "</opf:metadata>",
            &format!(r#"<opf:meta name="keyword" {space}>하나</opf:meta></opf:metadata>"#),
        );
    assert_eq!(part(&saved, "Contents/content.hpf"), content(&written));
    assert_eq!(read(&saved).unwrap().document.information, document.information);
}

/// 다른 프로그램이 만든 목차에는 문서 정보의 자리가 없기도 하다.
#[test]
fn 정보의_자리가_없는_목차에도_문서_정보를_적는다() {
    let content = |metadata: &str| CONTENT.replace("<opf:manifest>", &format!("{metadata}<opf:manifest>"));
    assert!(!CONTENT.contains("metadata"));
    let opened = open(&[SECOND]);
    let mut document = opened.document.clone();
    Arc::make_mut(&mut document.information).title = "새 제목".into();
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(report.lost, Vec::<String>::new());
    let written = "<opf:metadata><opf:title>새 제목</opf:title></opf:metadata>";
    assert_eq!(part(&saved, "Contents/content.hpf"), content(written));
    assert_eq!(read(&saved).unwrap().document.information, document.information);
}

/// 구역 파트(문단 `SECOND` 하나)를 우리 코드가 아니라 파이썬 `cryptography`로 잠근 것. 암호는 `abc123`이다.
const LOCKED: &str = "lcAbQvRbWKgGFIJ/0ms01c4IutSedUFBpzJv8MFtPSANWLeUrbCD5L0R7r6k2afMUbNJWn+PGSccTw4t5WBW+3ECML+LO4mxoOfMXHoQaVE+jbm1iafDHeQoWSHpFIiVmdfE2yi0wYNKEoAZ2LEAML0Eso15H5X3E+1IlE+l8DXTMAGUUCeCuQ2MQu+daACz98uGT7Z5tnRYF5ZA8r8oEYUC9M4oweMJoMtEqdsFkkkRGgB9orapaXkTRYtVXraTtL3Y7niS5ReVcc2K9bJvusgJAWkP/LBfKg6UEKlQCVHRYPfPropaJIjYkdt1HUX4nzH7U0ugE0Y0y6mKFJZPACG4wHinyjABK9QZV/ewwCiGzIS3BrURSfJqZVwzk58jDmVuTqg9nSrchcoDK/XyNynIT0TfHkuVdtvy4q3QEho2atNJ+YkgwlUv4FfRhfLY";
const LOCKED_SUM: &str = "0lWd4yHJPWXufQqlHb1fnu0Q+Gfxyqbezn5N81Cjwlk=";

fn locked_file(cipher: &str) -> Vec<u8> {
    let manifest = format!(
        r##"<?xml version="1.0" encoding="UTF-8"?><odf:manifest xmlns:odf="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><odf:file-entry full-path="Contents/section0.xml" media-type="application/xml" size="529"><odf:encryption-data checksum-type="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0#sha256-1k" checksum="{LOCKED_SUM}"><odf:algorithm algorithm-name="{cipher}" initialisation-vector="EBESExQVFhcYGRobHB0eHw=="/><odf:key-derivation key-derivation-name="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0#pbkdf2" key-size="32" iteration-count="1024" salt="AAECAwQFBgcICQoLDA0ODw=="/><odf:start-key-generation start-key-generation-name="http://www.w3.org/2000/09/xmldsig#sha256" key-size="32"/></odf:encryption-data></odf:file-entry></odf:manifest>"##
    );
    let file = package_with("자리", &[("META-INF/manifest.xml", &manifest)]);
    let section = BASE64_STANDARD.decode(LOCKED).unwrap();
    let mut input = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(vec![]));
    for index in 0..input.len() {
        let own = input.by_index_raw(index).unwrap();
        if own.name().unwrap() == "Contents/section0.xml" {
            let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            out.start_file("Contents/section0.xml", stored).unwrap();
            out.write_all(&section).unwrap();
        } else {
            out.raw_copy_file(own).unwrap();
        }
    }
    out.finish().unwrap().into_inner()
}

const AES: &str = "http://www.w3.org/2001/04/xmlenc#aes256-cbc";

fn password(text: &str) -> Password {
    Password::new(text)
}

#[test]
fn 암호_문서를_열고_고쳐도_암호가_걸려_있다() {
    let file = locked_file(AES);
    assert!(matches!(read(&file), Err(ReadError::Encrypted)));
    assert!(matches!(
        read_with(&file, Some(&password("abc124"))),
        Err(ReadError::WrongPassword)
    ));
    let opened = read_with(&file, Some(&password("abc123"))).unwrap();
    assert_eq!(paragraph(&opened.document, 0).plain_text(), "둘째 문단");
    assert_eq!(save(&opened, &opened.document, &SettledLayout::default()).0, file);

    let mut document = opened.document.clone();
    edit(&mut document, 0, |p| drop_count(p.insert_text(0, "!", None)));
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(report.lost, Vec::<String>::new());
    assert!(matches!(read(&saved), Err(ReadError::Encrypted)));
    let again = read_with(&saved, Some(&password("abc123"))).unwrap();
    assert_eq!(paragraph(&again.document, 0).plain_text(), "!둘째 문단");

    let error = read_with(&locked_file("urn:other"), Some(&password("abc123"))).unwrap_err();
    assert!(
        matches!(&error, ReadError::UnknownEncryption(name) if name == "urn:other"),
        "{error}"
    );
}

#[test]
fn 암호를_걸고_바꾸고_푼다() {
    let extra = [("Preview/PrvImage.png", "그림"), ("BinData/a.png", "비밀 그림")];
    let opened = read(&package_with(&section(&[SECOND]), &extra)).unwrap();
    let with = |opened: &Opened, protection: Protection| {
        let document = Document {
            protection,
            ..opened.document.clone()
        };
        let (saved, report) = save(opened, &document, &SettledLayout::default());
        assert_eq!(report.lost, Vec::<String>::new());
        saved
    };
    let bytes = |file: &[u8], name: &str| {
        let mut zip = zip::ZipArchive::new(Cursor::new(file)).unwrap();
        let mut own = zip.by_name(name).ok()?;
        let mut out = vec![];
        own.read_to_end(&mut out).unwrap();
        Some(out)
    };
    let locked = with(&opened, Protection::Password(password("one")));
    assert_eq!(
        bytes(&locked, "Preview/PrvImage.png"),
        None,
        "첫 쪽 그림이 읽히면 안 된다"
    );
    for name in [
        "BinData/a.png",
        "Contents/header.xml",
        "Contents/section0.xml",
        "Preview/PrvText.txt",
    ] {
        let own = bytes(&locked, name).unwrap();
        assert!(
            own != bytes(&package_with(&section(&[SECOND]), &extra), name).unwrap(),
            "{name}"
        );
    }
    let opened = read_with(&locked, Some(&password("one"))).unwrap();
    let changed = with(&opened, Protection::Password(password("two")));
    assert!(matches!(
        read_with(&changed, Some(&password("one"))),
        Err(ReadError::WrongPassword)
    ));
    let plain = with(&read_with(&changed, Some(&password("two"))).unwrap(), Protection::None);
    assert_eq!(part(&plain, "Contents/section0.xml"), section(&[SECOND]));
    assert_eq!(part(&plain, "BinData/a.png"), "비밀 그림");
    assert!(!part(&plain, "META-INF/manifest.xml").contains("encryption-data"));
}

/// 다른 압축 프로그램이 넣은 폴더 항목은 파트가 아니라서 잠그지 않는다.
#[test]
fn 폴더_항목은_잠그지_않는다() {
    let opened = read(&package_with(
        &section(&[SECOND]),
        &[("BinData/", ""), ("Preview/", "")],
    ))
    .unwrap();
    let document = Document {
        protection: Protection::Password(password("one")),
        ..opened.document.clone()
    };
    let (locked, _) = save(&opened, &document, &SettledLayout::default());
    assert!(!part(&locked, "META-INF/manifest.xml").contains(r#"full-path="BinData/""#));
    assert_eq!(part(&locked, "BinData/"), "");
}

/// 우리가 아는 것은 32바이트 열쇠뿐이다. 다른 길이를 같은 것으로 보고 풀지 않는다.
#[test]
fn 모르는_열쇠_길이는_거절한다() {
    let file = locked_file(AES);
    let manifest =
        part(&file, "META-INF/manifest.xml").replace(r#"key-size="32" iteration"#, r#"key-size="16" iteration"#);
    let mut input = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(vec![]));
    for index in 0..input.len() {
        let own = input.by_index_raw(index).unwrap();
        if own.name().unwrap() != "META-INF/manifest.xml" {
            out.raw_copy_file(own).unwrap();
        }
    }
    out.start_file("META-INF/manifest.xml", zip::write::SimpleFileOptions::default())
        .unwrap();
    out.write_all(manifest.as_bytes()).unwrap();
    let file = out.finish().unwrap().into_inner();
    let error = read_with(&file, Some(&password("abc123"))).unwrap_err();
    assert!(matches!(error, ReadError::UnknownEncryption(_)), "{error}");
}

/// 한글이 저장한 hwpx에는 0번 테두리가 한 번도 없다. "테두리 없음"은 선도 채움도 없는 테두리를 가리켜 적는다.
#[test]
fn 새로_쓴_문서는_보이지_않는_테두리로_없음을_적는다() {
    let opened = read(&package(&section(&[SECOND]))).unwrap();
    let framed = BorderFill {
        left: Some(Border {
            kind: LineKind::Solid,
            width: 0,
            color: Color::default(),
        }),
        ..BorderFill::default()
    };
    // 테두리가 하나도 없는 문서와, 1번 테두리에 선이 있는 문서
    for (borders, none) in [(vec![], 1), (vec![framed, BorderFill::default()], 2)] {
        let mut document = opened.document.clone();
        let styles = Arc::make_mut(&mut document.styles);
        styles.border_fills = borders.into();
        styles.char_shapes = vec![CharShape::default()];
        styles.para_shapes = vec![ParaShape::default()];
        let (saved, report) = write(&document, &SettledLayout::default(), None, None).unwrap();
        assert_eq!(report.lost, Vec::<String>::new());
        let text = [
            part(&saved, "Contents/header.xml"),
            part(&saved, "Contents/section0.xml"),
        ]
        .concat();
        assert!(!text.contains(r#"borderFillIDRef="0""#));
        assert_eq!(
            text.matches(&format!(r#"borderFillIDRef="{none}""#)).count(),
            5,
            "글자, 문단, 쪽 셋"
        );
        assert!(text.contains(&format!(r#"<hh:borderFill id="{none}""#)));
    }
}

/// `run` 하나에 든 요소들에서 읽은 첫 컨트롤
fn only_control(run: &str) -> Arc<Control> {
    let opened = open(&[&format!(
        r#"<hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0">{run}</hp:run></hp:p>"#
    )]);
    let (_, control) = paragraph(&opened.document, 0).controls().next().unwrap();
    control.clone()
}

fn setting(element: &str) -> Setting {
    only_control(&format!("<hp:ctrl>{element}</hp:ctrl>"))
        .setting
        .clone()
        .unwrap()
}

const PICTURE: &str = r#"<hp:pic id="1" zOrder="-7" numberingType="PICTURE" textWrap="IN_FRONT_OF_TEXT" textFlow="LEFT_ONLY" lock="0"><hp:sz width="5000" widthRelTo="COLUMN" height="1200" heightRelTo="ABSOLUTE" protect="0"/><hp:pos treatAsChar="0" affectLSpacing="1" flowWithText="0" allowOverlap="1" holdAnchorAndSO="1" vertRelTo="PAPER" horzRelTo="PAGE" vertAlign="CENTER" horzAlign="RIGHT" vertOffset="4294966996" horzOffset="700"/><hp:outMargin left="1" right="2" top="3" bottom="4"/><hp:caption side="RIGHT" fullSz="1" width="8504" gap="-283" lastWidth="42520"><hp:subList><hp:p id="0"><hp:run charPrIDRef="0"><hp:t>캡션</hp:t></hp:run></hp:p></hp:subList></hp:caption></hp:pic>"#;

#[test]
fn 개체의_크기와_자리와_캡션을_읽는다() {
    let control = only_control(PICTURE);
    let length = HwpUnit;
    let expected = Frame {
        width: Extent::Share {
            area: Area::Column,
            share: 5000,
        },
        height: Extent::Length(length(1200)),
        margin: Sides {
            left: length(1),
            right: length(2),
            top: length(3),
            bottom: length(4),
        },
        as_character: false,
        affects_line_spacing: true,
        wrap: TextWrap::InFrontOfText,
        flow: TextFlow::Left,
        horizontal: Position {
            area: Area::Page,
            align: Align::End,
            offset: length(700),
        },
        // 음수를 부호 없는 32비트로 적는다: 4294967296 - 300
        vertical: Position {
            area: Area::Paper,
            align: Align::Center,
            offset: length(-300),
        },
        keep_in_page: false,
        allow_overlap: true,
        keep_with_anchor: true,
        z_order: -7,
        numbering: Some(NumberKind::Figure),
        caption: Some(Caption {
            side: CaptionSide::Right,
            width: length(8504),
            gap: length(-283),
            over_margin: true,
            vertical_alignment: CellAlignment::Top,
        }),
        description: String::new(),
        fixed_size: false,
        locked: false,
    };
    assert_eq!(control.frame.as_deref(), Some(&expected));
}

/// 한글은 차트를 두 갈래로 적는다. 틀도 앞 갈래의 것을 읽는다.
#[test]
fn 갈래로_적은_개체와_모자란_개체의_틀을_읽는다() {
    let chart = r#"<hp:switch><hp:case><hp:chart zOrder="4" textWrap="SQUARE"><hp:sz width="100" widthRelTo="ABSOLUTE" height="200" heightRelTo="ABSOLUTE"/><hp:pos treatAsChar="1"/></hp:chart></hp:case><hp:default><hp:ole zOrder="9"/></hp:default></hp:switch>"#;
    let frame = only_control(chart).frame.clone().unwrap();
    assert!(frame.as_character);
    assert_eq!((frame.z_order, frame.width), (4, Extent::Length(HwpUnit(100))));

    // 모르는 이름과 읽을 수 없는 수는 기본값이고, 크기가 없으면 틀이 없다.
    let odd = r#"<hp:rect zOrder="x" textWrap="?"><hp:sz width="7" widthRelTo="?" height="8" heightRelTo="AT_LEAST"/></hp:rect>"#;
    let expected = Frame {
        width: Extent::Length(HwpUnit(7)),
        height: Extent::Length(HwpUnit(8)),
        margin: Sides::default(),
        as_character: false,
        affects_line_spacing: false,
        wrap: TextWrap::Square,
        flow: TextFlow::Both,
        horizontal: Position::default(),
        vertical: Position::default(),
        keep_in_page: false,
        allow_overlap: false,
        keep_with_anchor: false,
        z_order: 0,
        numbering: None,
        caption: None,
        description: String::new(),
        fixed_size: false,
        locked: false,
    };
    assert_eq!(only_control(odd).frame.as_deref(), Some(&expected));
    assert_eq!(only_control(r#"<hp:rect zOrder="1"/>"#).frame, None);
}

#[test]
fn 단_설정을_읽는다() {
    let equal = setting(
        r##"<hp:colPr id="" type="BALANCED_NEWSPAPER" layout="MIRROR" colCount="2" sameSz="1" sameGap="850"><hp:colLine type="DOT" width="0.12 mm" color="#102030"/></hp:colPr>"##,
    );
    let expected = Columns {
        kind: ColumnKind::Balanced,
        count: 2,
        widths: ColumnWidths::Equal { gap: HwpUnit(850) },
        order: ColumnOrder::Mirrored,
        line: Some(Border {
            kind: LineKind::Dot,
            width: 1,
            color: Color {
                red: 0x10,
                green: 0x20,
                blue: 0x30,
            },
        }),
    };
    assert_eq!(equal, Setting::Columns(expected));

    let own = |count: u16| {
        let Setting::Columns(own) = setting(&format!(
            r#"<hp:colPr type="PARALLEL" layout="RIGHT" colCount="{count}" sameSz="0" sameGap="0"><hp:colSz width="13722" gap="590"/><hp:colSz width="18456" gap="0"/></hp:colPr>"#
        )) else {
            panic!()
        };
        assert_eq!((own.kind, own.order), (ColumnKind::Parallel, ColumnOrder::FromRight));
        own.widths
    };
    let width = |width, gap| ColumnWidth { width, gap };
    assert_eq!(own(2), ColumnWidths::Each(vec![width(13722, 590), width(18456, 0)]));
    // 적힌 수가 모자라도 단의 수와 짝이 맞는다.
    assert_eq!(
        own(3),
        ColumnWidths::Each(vec![width(13722, 590), width(18456, 0), width(0, 0)])
    );
    assert_eq!(setting("<hp:colPr/>"), Setting::Columns(Columns::default()));
}

#[test]
fn 번호와_감추기와_머리말을_읽는다() {
    let number = setting(
        r#"<hp:autoNum num="7" numType="TABLE"><hp:autoNumFormat type="HANGUL_SYLLABLE" userChar="" prefixChar="&lt;" suffixChar="&gt;" supscript="1"/></hp:autoNum>"#,
    );
    let expected = AutoNumber {
        kind: NumberKind::Table,
        number: 7,
        format: NumberFormat {
            number_kind: 8,
            symbol: None,
            prefix: Some('<'),
            suffix: Some('>'),
            superscript: true,
        },
    };
    assert_eq!(number, Setting::AutoNumber(expected));
    let expected = NewNumber {
        kind: NumberKind::Endnote,
        number: 23,
    };
    assert_eq!(
        setting(r#"<hp:newNum num="23" numType="ENDNOTE"/>"#),
        Setting::NewNumber(expected)
    );

    let expected = PageNumber {
        place: Some(PageNumberPlace {
            edge: PageEdge::Bottom,
            align: Align::Outside,
        }),
        number_kind: 3,
        dash: Some('-'),
    };
    let place = setting(r#"<hp:pageNum pos="OUTSIDE_BOTTOM" formatType="ROMAN_SMALL" sideChar="-"/>"#);
    assert_eq!(place, Setting::PageNumber(expected));
    let none = setting(r#"<hp:pageNum pos="NONE" formatType="DIGIT" sideChar=""/>"#);
    assert_eq!(none, Setting::PageNumber(PageNumber::default()));

    let expected = Hidden {
        footer: true,
        page_number: true,
        ..Hidden::default()
    };
    let hidden = r#"<hp:pageHiding hideHeader="0" hideFooter="1" hideMasterPage="0" hideBorder="0" hideFill="0" hidePageNum="1"/>"#;
    assert_eq!(setting(hidden), Setting::Hidden(expected));

    let running = |edge, pages| {
        Setting::HeaderFooter(HeaderFooter {
            edge,
            pages,
            vertical_alignment: CellAlignment::Top,
        })
    };
    assert_eq!(
        setting(r#"<hp:header id="1" applyPageType="EVEN"/>"#),
        running(PageEdge::Top, Pages::Even)
    );
    assert_eq!(
        setting(r#"<hp:footer id="1" applyPageType="ODD"/>"#),
        running(PageEdge::Bottom, Pages::Odd)
    );
    let bottom = setting(r#"<hp:footer applyPageType="BOTH"><hp:subList vertAlign="BOTTOM"/></hp:footer>"#);
    assert!(matches!(bottom, Setting::HeaderFooter(own) if own.vertical_alignment == CellAlignment::Bottom));
    assert_eq!(setting("<hp:footNote/>"), Setting::Note(NoteKind::Footnote));
    assert_eq!(setting("<hp:endNote/>"), Setting::Note(NoteKind::Endnote));
}

fn setup_of(section_properties: &str) -> Opened {
    open(&[&format!(
        r#"<hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0">{section_properties}</hp:run></hp:p>"#
    )])
}

const SETUP: &str = r##"<hp:secPr id="" textDirection="VERTICAL" spaceColumns="1200" tabStop="8001" tabStopVal="4000" tabStopUnit="CHAR" outlineShapeIDRef="3"><hp:grid lineGrid="500" charGrid="0" wonggojiFormat="0"/><hp:startNum pageStartsOn="ODD" page="11" pic="0" tbl="5" equation="6"/><hp:visibility hideFirstHeader="1" hideFirstFooter="0" hideFirstMasterPage="1" border="SHOW_FIRST" fill="HIDE_FIRST" hideFirstPageNum="1" hideFirstEmptyLine="1" showLineNumber="0"/><hp:pagePr landscape="NARROWLY" width="59528" height="84186" gutterType="LEFT_RIGHT"/><hp:footNotePr><hp:autoNumFormat type="USER_CHAR" userChar="*" prefixChar="" suffixChar=")" supscript="1"/><hp:noteLine length="-1" type="SOLID" width="0.12 mm" color="#000000"/><hp:noteSpacing betweenNotes="283" belowLine="567" aboveLine="850"/><hp:numbering type="ON_PAGE" newNum="4"/><hp:placement place="RIGHT_MOST_COLUMN" beneathText="1"/></hp:footNotePr><hp:endNotePr><hp:autoNumFormat type="DIGIT" userChar="" prefixChar="[" suffixChar="]" supscript="0"/><hp:noteLine length="-4" type="NONE" width="0.1 mm" color="#000000"/><hp:noteSpacing betweenNotes="3" belowLine="2" aboveLine="1"/><hp:numbering type="ON_SECTION" newNum="1"/><hp:placement place="END_OF_SECTION" beneathText="0"/></hp:endNotePr><hp:pageBorderFill type="ODD" borderFillIDRef="0" textBorder="CONTENT" headerInside="0" footerInside="1" fillArea="BORDER"/><hp:pageBorderFill type="BOTH" borderFillIDRef="2" textBorder="PAPER" headerInside="0" footerInside="0" fillArea="PAPER"><hp:offset left="1417" right="1418" top="1419" bottom="1420"/></hp:pageBorderFill></hp:secPr>"##;

#[test]
fn 구역_설정과_주석_모양과_쪽_테두리를_읽는다() {
    let opened = setup_of(SETUP);
    let format = NumberFormat {
        number_kind: 0x81,
        symbol: Some('*'),
        prefix: None,
        suffix: Some(')'),
        superscript: true,
    };
    let footnotes = NoteShape {
        format,
        line: Some(Border {
            kind: LineKind::Solid,
            width: 1,
            color: Color::BLACK,
        }),
        line_length: NoteLineLength::Length(HwpUnit(14173)),
        above_line: HwpUnit(850),
        below_line: HwpUnit(567),
        between_notes: HwpUnit(283),
        numbering: NoteNumbering::EachPage,
        start: 4,
        place: NotePlace::RightmostColumn,
        beneath_text: true,
    };
    let format = NumberFormat {
        prefix: Some('['),
        suffix: Some(']'),
        ..NumberFormat::default()
    };
    let endnotes = NoteShape {
        format,
        line: None,
        line_length: NoteLineLength::Column,
        above_line: HwpUnit(1),
        below_line: HwpUnit(2),
        between_notes: HwpUnit(3),
        numbering: NoteNumbering::EachSection,
        start: 1,
        place: NotePlace::SectionEnd,
        beneath_text: false,
    };
    let margin = Sides {
        left: HwpUnit(1417),
        right: HwpUnit(1418),
        top: HwpUnit(1419),
        bottom: HwpUnit(1420),
    };
    let expected = SectionSetup {
        landscape: true,
        binding: Binding::Facing,
        starts_on: Pages::Odd,
        start_numbers: StartNumbers {
            // 홀수에 맞추는 구역이라 적힌 11은 쓰이지 않는다.
            page: None,
            figure: None,
            table: Some(5),
            equation: Some(6),
        },
        first_page: FirstPage {
            hide_header: true,
            hide_footer: false,
            hide_master_page: true,
            hide_page_number: true,
            border: Shown::OnlyFirst,
            background: Shown::ExceptFirst,
        },
        hide_empty_lines: true,
        line_grid: Some(HwpUnit(500)),
        character_grid: None,
        column_gap: HwpUnit(1200),
        default_tab: Measure::Characters(4000),
        direction: TextDirection::Vertical,
        footnotes,
        endnotes,
        // 적힌 차례가 아니라 이름으로 찾고, 없는 것은 없다.
        borders: PageBorders {
            every: Some(PageBorder {
                border_fill: Some(BorderFillId(2)),
                // `textBorder`의 이름은 하는 일과 반대다.
                from: BorderBase::Body,
                margin,
                ..PageBorder::default()
            }),
            even: None,
            odd: Some(PageBorder {
                from: BorderBase::Paper,
                around_footer: true,
                background: BackgroundArea::Border,
                ..PageBorder::default()
            }),
        },
    };
    assert_eq!(opened.document.sections[0].setup, expected);
}

#[test]
fn 빈_구역_설정은_기본값이고_옛_탭_간격은_두_배다() {
    let setup = |xml: &str| setup_of(xml).document.sections[0].setup;
    assert_eq!(setup("<hp:secPr/>"), SectionSetup::default());
    let tab = |xml: &str| setup(xml).default_tab;
    assert_eq!(tab(r#"<hp:secPr tabStop="8000"/>"#), Measure::Length(HwpUnit(4000)));
    assert_eq!(tab(r#"<hp:secPr tabStop="4001"/>"#), Measure::Characters(2000));
}

#[test]
fn 잘못_적힌_설정은_쓸_수_있는_값으로_읽는다() {
    // 단의 수에 상한이 없으면 요소 하나가 6만 단어치 메모리를 부른다.
    let many = r#"<hp:colPr colCount="65535" sameSz="0"><hp:colSz width="1" gap="0"/></hp:colPr>"#;
    let Setting::Columns(columns) = setting(many) else {
        panic!()
    };
    assert_eq!(columns.count, 255);
    // 몫의 합이 0이면 나눌 수 없다.
    let empty = r#"<hp:colPr colCount="2" sameSz="0"><hp:colSz width="0" gap="0"/></hp:colPr>"#;
    let Setting::Columns(columns) = setting(empty) else {
        panic!()
    };
    assert_eq!(columns.widths, ColumnWidths::Equal { gap: HwpUnit::ZERO });

    let setup = |inside: &str| setup_of(&format!(r#"<hp:secPr>{inside}</hp:secPr>"#)).document.sections[0].setup;
    let notes =
        setup(r#"<hp:footNotePr><hp:numbering type="ON_SECTION"/><hp:noteSpacing aboveLine="5"/></hp:footNotePr>"#);
    assert_eq!(notes.footnotes.start, 1);
    assert_eq!(notes.footnotes.above_line, HwpUnit(5));
    assert_eq!(notes.footnotes.below_line, NoteShape::FOOTNOTE.below_line);
    let grid = setup(r#"<hp:grid lineGrid="-100" charGrid="4294967196"/>"#);
    assert_eq!((grid.line_grid, grid.character_grid), (None, None));
    let line = setup(r#"<hp:footNotePr><hp:noteLine length="-5" type="SOLID"/></hp:footNotePr>"#);
    assert_eq!(line.footnotes.line_length, NoteLineLength::Length(HwpUnit::ZERO));
}

#[test]
fn 세로의_기준에_단은_없다() {
    let own = only_control(
        r#"<hp:rect><hp:sz width="5000" widthRelTo="COLUMN" height="2000" heightRelTo="COLUMN"/><hp:pos treatAsChar="0" vertRelTo="COLUMN" horzRelTo="COLUMN"/></hp:rect>"#,
    );
    let frame = own.frame.as_deref().unwrap();
    assert_eq!(
        frame.width,
        Extent::Share {
            area: Area::Column,
            share: 5000
        }
    );
    assert_eq!(frame.height, Extent::Length(HwpUnit(2000)));
    assert_eq!(
        (frame.vertical.area, frame.horizontal.area),
        (Area::Paragraph, Area::Column)
    );
}

#[test]
fn 갈래로_감싼_설정도_읽는다() {
    let own =
        setting(r#"<hp:switch><hp:case><hp:colPr colCount="2" sameSz="1" sameGap="1134"/></hp:case></hp:switch>"#);
    assert!(matches!(own, Setting::Columns(columns) if columns.count == 2));
}

#[test]
fn 기준이_모두_종이인_글자처럼_취급하는_개체의_크기는_길이다() {
    let size = |inline: u8, height_base: &str| {
        let own = only_control(&format!(
            r#"<hp:rect><hp:sz width="5000" widthRelTo="PAPER" height="4209" heightRelTo="{height_base}"/><hp:pos treatAsChar="{inline}"/></hp:rect>"#
        ));
        let frame = own.frame.as_deref().unwrap();
        (frame.width, frame.height)
    };
    let length = |length| Extent::Length(HwpUnit(length));
    let share = |share| Extent::Share {
        area: Area::Paper,
        share,
    };
    assert_eq!(size(1, "PAPER"), (length(5000), length(4209)));
    assert_eq!(size(0, "PAPER"), (share(5000), share(4209)));
    assert_eq!(size(1, "ABSOLUTE"), (share(5000), length(4209)));
}

const IMAGES: &str = r#"<opf:package xmlns:opf="http://www.idpf.org/2007/opf/"><opf:metadata><opf:title/><opf:language>ko</opf:language></opf:metadata><opf:manifest><opf:item id="header" href="Contents/header.xml" media-type="application/xml"/><opf:item id="그림" href="BinData/a.png" media-type="image/png" isEmbeded="1"/><opf:item id="ole1" href="BinData/ole1.ole" media-type="application/ole" isEmbeded="1"/><opf:item id="section0" href="Contents/section0.xml" media-type="application/xml"/></opf:manifest><opf:spine><opf:itemref idref="section0"/></opf:spine></opf:package>"#;
const CHART: &str = "<c:chartSpace/>";

/// `run` 하나에 든 요소들을 그림, OLE 개체, 차트가 든 문서로 연다.
fn with_resources(run: &str) -> Opened {
    let paragraph =
        format!(r#"<hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0">{run}</hp:run></hp:p>"#);
    let extra = [
        ("BinData/a.png", "그림"),
        ("BinData/ole1.ole", "저장소"),
        ("Chart/chart1.xml", CHART),
    ];
    read(&package_from(&section(&[&paragraph]), IMAGES, &extra)).unwrap()
}

fn control_of(opened: &Opened) -> Arc<Control> {
    let (_, control) = paragraph(&opened.document, 0).controls().next().unwrap();
    control.clone()
}

fn shape(element: &str) -> Shape {
    match control_of(&with_resources(element)).object.as_deref() {
        Some(Object::Shape(shape)) => shape.clone(),
        other => panic!("{other:?}"),
    }
}

fn point(x: i32, y: i32) -> Point {
    Point {
        x: HwpUnit(x),
        y: HwpUnit(y),
    }
}

fn joint(at: Point, shape: u32, site: u32) -> Joint {
    Joint {
        at,
        to: Some(Link { shape, site }),
    }
}

fn passing(x: i32, y: i32, kind: u16) -> ControlPoint {
    ControlPoint { at: point(x, y), kind }
}

fn size(width: i32, height: i32) -> Size {
    Size {
        width: HwpUnit(width),
        height: HwpUnit(height),
    }
}

const RED: Color = Color {
    red: 0xFF,
    green: 0x10,
    blue: 0x20,
};

/// 개체 요소가 함께 갖는 것. 지금 너비는 비워 두었다.
const BODY: &str = r#"<hp:offset x="0" y="0"/><hp:orgSz width="400" height="300"/><hp:curSz width="0" height="40"/><hp:flip horizontal="1" vertical="0"/><hp:rotationInfo angle="90" centerX="125" centerY="20" rotateimage="1"/><hp:renderingInfo><hc:transMatrix e1="1" e2="0" e3="10" e4="0" e5="1" e6="20"/><hc:scaMatrix e1="2" e2="0" e3="0" e4="0" e5="3" e6="0"/><hc:rotMatrix e1="0" e2="-1" e3="100" e4="1" e5="0" e6="0"/><hc:scaMatrix e1="1" e2="0" e3="5" e4="0" e5="1" e6="0"/><hc:rotMatrix e1="1" e2="0" e3="0" e4="0" e5="1" e6="0"/></hp:renderingInfo>"#;

#[test]
fn 선과_채우기와_그림자와_행렬을_읽는다() {
    let read = shape(&format!(
        r##"<hp:line isReverseHV="1">{BODY}<hp:lineShape color="#FF1020" width="113" style="DASH" endCap="ROUND" headStyle="EMPTY_DIAMOND" tailStyle="CONCAVE_ARROW" headfill="0" tailfill="1" headSz="SMALL_LARGE" tailSz="LARGE_MEDIUM" outlineStyle="INNER" alpha="127"/><hc:fillBrush><hc:winBrush faceColor="#FFFF00" hatchColor="#000000" alpha="9"/></hc:fillBrush><hp:shadow type="PARELLEL_RIGHTBOTTOM" color="#FF1020" offsetX="-283" offsetY="283" alpha="5"/><hc:startPt x="1" y="2"/><hc:endPt x="100" y="50"/></hp:line>"##
    ));
    let line = ShapeKind::Line {
        start: point(1, 2),
        end: point(100, 50),
        reversed: true,
    };
    assert_eq!(read.kind, line);
    let expected = object::Line {
        kind: LineKind::Dash,
        width: HwpUnit(113),
        color: RED,
        cap: LineCap::Round,
        alignment: LineAlignment::Inside,
        start: Some(Arrow {
            kind: ArrowKind::Diamond,
            filled: false,
            width: ArrowSize::Small,
            length: ArrowSize::Large,
        }),
        end: Some(Arrow {
            kind: ArrowKind::ConcaveArrow,
            filled: true,
            width: ArrowSize::Large,
            length: ArrowSize::Medium,
        }),
        alpha: 127,
    };
    assert_eq!(read.line, Some(expected));
    let solid = read.fill.solid.unwrap();
    let yellow = Color {
        red: 0xFF,
        green: 0xFF,
        blue: 0,
    };
    assert_eq!((solid.color, solid.alpha), (Some(yellow), 9));
    let expected = Shadow {
        kind: ShadowKind::Parallel(Corner::RightBottom),
        color: RED,
        x: HwpUnit(-283),
        y: HwpUnit(283),
        alpha: 5,
    };
    assert_eq!(read.shadow, Some(expected));
    // 한글은 지금 크기가 처음과 같으면 0으로 적는다.
    assert_eq!((read.original, read.current), (size(400, 300), size(400, 40)));
    assert_eq!((read.flip.horizontal, read.flip.vertical), (true, false));
    assert_eq!((read.rotation.degrees, read.rotation.center), (90, point(125, 20)));
    // (1, 1) → 안에서 5를 옮겨 (6, 1) → 늘여 (12, 3) → 돌려 (97, 12) → 옮겨 (107, 32)
    let at = read
        .placing
        .whole()
        .transform()
        .apply(drawing::Point { x: 1.0, y: 1.0 });
    assert_eq!((at.x, at.y), (107.0, 32.0));
}

#[test]
fn 도형마다의_모양을_읽는다() {
    let kind = |name: &str, attributes: &str, own: &str| {
        shape(&format!(
            r#"<hp:{name} {attributes}><hp:orgSz width="400" height="300"/>{own}</hp:{name}>"#
        ))
        .kind
    };
    let corners = r#"<hc:pt0 x="0" y="0"/><hc:pt1 x="400" y="0"/><hc:pt2 x="400" y="300"/><hc:pt3 x="0" y="300"/>"#;
    let rectangle = ShapeKind::Rectangle {
        corners: [point(0, 0), point(400, 0), point(400, 300), point(0, 300)],
        roundness: 20,
    };
    assert_eq!(kind("rect", r#"ratio="20""#, corners), rectangle);

    let oval = r#"<hc:center x="200" y="150"/><hc:ax1 x="400" y="150"/><hc:ax2 x="200" y="0"/><hc:start1 x="400" y="150"/><hc:end1 x="200" y="300"/><hc:start2 x="7" y="7"/><hc:end2 x="8" y="8"/>"#;
    let whole = |arc| ShapeKind::Ellipse {
        center: point(200, 150),
        axes: [point(400, 150), point(200, 0)],
        arc,
    };
    assert_eq!(kind("ellipse", r#"hasArcPr="0" arcType="PIE""#, oval), whole(None));
    let range = ArcRange {
        kind: ArcKind::Pie,
        start: point(400, 150),
        end: point(200, 300),
    };
    assert_eq!(
        kind("ellipse", r#"hasArcPr="1" arcType="PIE""#, oval),
        whole(Some(range))
    );
    let expected = ShapeKind::Arc {
        kind: ArcKind::Chord,
        center: point(200, 150),
        axes: [point(400, 150), point(200, 0)],
    };
    assert_eq!(kind("arc", r#"type="CHORD""#, oval), expected);

    let polygon = r#"<hc:pt x="0" y="300"/><hc:pt x="200" y="0"/><hc:pt x="400" y="4294967295"/>"#;
    let expected = ShapeKind::Polygon(vec![point(0, 300), point(200, 0), point(400, -1)]);
    assert_eq!(kind("polygon", "", polygon), expected);

    let curve = r#"<hp:seg type="CURVE" x1="0" y1="300" x2="200" y2="0"/><hp:seg type="LINE" x1="200" y1="0" x2="400" y2="300"/>"#;
    let segment = |to, curved| Segment { to, curved };
    let expected = ShapeKind::Curve {
        start: point(0, 300),
        segments: vec![segment(point(200, 0), true), segment(point(400, 300), false)],
    };
    assert_eq!(kind("curve", "", curve), expected);

    let connector = r#"<hp:startPt x="0" y="0" subjectIDRef="11" subjectIdx="1"/><hp:endPt x="400" y="300" subjectIDRef="12" subjectIdx="3"/><hp:controlPoints><hp:point x="0" y="0" type="3"/><hp:point x="200" y="0" type="2"/><hp:point x="400" y="300" type="26"/></hp:controlPoints>"#;
    let expected = |route| ShapeKind::Connector {
        start: joint(point(0, 0), 11, 1),
        end: joint(point(400, 300), 12, 3),
        route,
        points: vec![passing(0, 0, 3), passing(200, 0, 2), passing(400, 300, 26)],
    };
    for (name, route) in [
        ("STRAIGHT_BOTH", Route::Straight),
        ("STROKE_ONEWAY", Route::Bent),
        ("ARC_NOARROW", Route::Curved),
    ] {
        let attributes = format!(r#"type="{name}""#);
        assert_eq!(kind("connectLine", &attributes, connector), expected(route));
    }
}

#[test]
fn 그림을_읽는다() {
    let read = |own: &str| {
        shape(&format!(
            r##"<hp:pic>{BODY}<hp:lineShape color="#FF1020" width="28" style="SOLID" endCap="FLAT" alpha="5"/>{own}</hp:pic>"##
        ))
    };
    let whole = read(
        r#"<hp:imgRect><hc:pt0 x="0" y="0"/><hc:pt1 x="400" y="0"/><hc:pt2 x="400" y="300"/><hc:pt3 x="0" y="300"/></hp:imgRect><hp:imgClip left="75" right="7500" top="150" bottom="6000"/><hp:inMargin left="1" right="2" top="3" bottom="4"/><hp:imgDim dimwidth="15000" dimheight="12000"/><hc:img binaryItemIDRef="그림" bright="70" contrast="-50" effect="GRAY_SCALE" alpha="127"/>"#,
    );
    let expected = Picture {
        image: Some(Image {
            resource: ResourceId(1),
            brightness: 70,
            contrast: -50,
            effect: ImageEffect::Grayscale,
        }),
        corners: [point(0, 0), point(400, 0), point(400, 300), point(0, 300)],
        crop: Some(Crop {
            left: HwpUnit(75),
            top: HwpUnit(150),
            right: HwpUnit(7500),
            bottom: HwpUnit(6000),
        }),
        source: Some(size(15000, 12000)),
        padding: Sides {
            left: HwpUnit(1),
            right: HwpUnit(2),
            top: HwpUnit(3),
            bottom: HwpUnit(4),
        },
        alpha: 127,
        has_effects: false,
    };
    assert_eq!(whole.kind, ShapeKind::Picture(Box::new(expected)));
    let line = whole.line.unwrap();
    assert_eq!((line.width, line.color, line.alpha), (HwpUnit(28), RED, 5));

    // 목록에 없는 그림, 남는 것이 없는 자르기, 0으로 적은 원본 크기
    let odd = read(
        r#"<hp:imgClip left="5" right="5" top="0" bottom="9"/><hp:imgDim dimwidth="0" dimheight="0"/><hc:img binaryItemIDRef="없음"/>"#,
    );
    assert_eq!(odd.kind, ShapeKind::Picture(Box::default()));
}

/// 차트의 새 자료는 목차에 없는 파트에 있고, 옛 한글이 읽을 OLE 개체가 다른 갈래에 있다.
#[test]
fn ole_개체와_차트를_읽는다() {
    let ole = r##"<hp:ole objectType="EQUATION" binaryItemIDRef="ole1" hasMoniker="1" drawAspect="ICON" eqBaseLine="80"><hp:orgSz width="7200" height="7200"/><hc:extent x="22799" y="51299"/><hp:lineShape color="#000000" width="0" style="NONE"/></hp:ole>"##;
    let expected = Embedded {
        resource: Some(ResourceId(2)),
        chart: None,
        extent: size(22799, 51299),
        kind: EmbeddedKind::Equation,
        aspect: Aspect::Icon,
        linked: true,
        baseline: Some(79),
    };
    let read = shape(ole);
    assert_eq!(read.kind, ShapeKind::Embedded(Box::new(expected.clone())));
    assert_eq!(read.line, None);

    let chart = r#"<hp:chart chartIDRef="Chart/chart1.xml"><hp:sz width="100" height="200"/></hp:chart>"#;
    let opened = with_resources(&format!(
        "<hp:switch><hp:case>{chart}</hp:case><hp:default>{ole}</hp:default></hp:switch>"
    ));
    let control = control_of(&opened);
    let Some(Object::Shape(read)) = control.object.as_deref() else {
        panic!()
    };
    let both = Embedded {
        chart: Some(ResourceId(3)),
        ..expected
    };
    assert_eq!(read.kind, ShapeKind::Embedded(Box::new(both)));
    assert_eq!(read.original, size(7200, 7200));
    let data = opened.document.resources.get(3).map(|own| own.data.clone());
    let Some(ResourceData::Stored(token)) = data else {
        panic!()
    };
    assert_eq!(opened.source.resource(token).as_deref(), Some(CHART.as_bytes()));

    let ShapeKind::Embedded(alone) = shape(chart).kind else {
        panic!()
    };
    assert_eq!((alone.resource, alone.chart), (None, Some(ResourceId(3))));
}

/// 캡션이 달린 차트 셋(`7406_OLE__CHART` 하나와 `1790387_prep_final_report` 둘)은 모두 두 갈래에 같은 캡션이 있다.
#[test]
fn 차트의_두_갈래에_되풀이된_캡션은_하나로_읽는다() {
    let caption = |text: &str| {
        format!(
            r#"<hp:caption side="BOTTOM"><hp:subList><hp:p id="0"><hp:run charPrIDRef="0"><hp:t>{text}</hp:t></hp:run></hp:p></hp:subList></hp:caption>"#
        )
    };
    let opened = with_resources(&format!(
        r#"<hp:switch><hp:case><hp:chart chartIDRef="Chart/chart1.xml"><hp:sz width="100" height="200"/>{}</hp:chart></hp:case><hp:default><hp:ole binaryItemIDRef="ole1"><hp:sz width="100" height="200"/>{}</hp:ole></hp:default></hp:switch>"#,
        caption("그림 1"),
        caption("그림 1")
    ));
    let lists = &control_of(&opened).lists;
    let texts: Vec<_> = lists.iter().map(|list| list.paragraphs[0].plain_text()).collect();
    assert_eq!(texts, ["그림 1"]);
}

#[test]
fn 묶음_안의_글상자가_글의_목록을_가리킨다() {
    let paragraph = |text: &str| format!(r#"<hp:p id="0"><hp:run charPrIDRef="0"><hp:t>{text}</hp:t></hp:run></hp:p>"#);
    let run = format!(
        r#"<hp:container><hp:caption side="TOP"><hp:subList>{}</hp:subList></hp:caption><hp:orgSz width="9" height="9"/><hp:rect ratio="0"><hp:orgSz width="4" height="3"/><hp:drawText lastWidth="380"><hp:subList textDirection="VERTICALALL" lineWrap="SQUEEZE" vertAlign="CENTER">{}</hp:subList><hp:textMargin left="1" right="2" top="3" bottom="4"/></hp:drawText></hp:rect><hp:container><hp:orgSz width="9" height="9"/><hp:rect><hp:orgSz width="4" height="3"/><hp:drawText><hp:subList>{}</hp:subList></hp:drawText></hp:rect></hp:container></hp:container>"#,
        paragraph("캡션"),
        paragraph("첫째"),
        paragraph("둘째")
    );
    let control = control_of(&with_resources(&run));
    let Some(Object::Shape(read)) = control.object.as_deref() else {
        panic!()
    };
    let ShapeKind::Group(children) = &read.kind else {
        panic!()
    };
    let ShapeKind::Group(inner) = &children[1].kind else {
        panic!()
    };
    let boxes = [children[0].text.unwrap(), inner[0].text.unwrap()];
    let texts = boxes.map(|own| control.lists[own.list.unwrap()].paragraphs[0].plain_text());
    assert_eq!(texts, ["첫째", "둘째"]);
    let expected = TextBox {
        list: Some(0),
        margin: Sides {
            left: HwpUnit(1),
            right: HwpUnit(2),
            top: HwpUnit(3),
            bottom: HwpUnit(4),
        },
        width: HwpUnit(380),
        vertical_alignment: CellAlignment::Center,
        direction: TextDirection::VerticalUpright,
        wrap: Wrap::Squeeze,
    };
    assert_eq!(boxes[0], expected);
    assert_eq!(boxes[1].margin, TextBox::MARGIN);
}

#[test]
fn 수식을_읽는다() {
    let read = |element: &str| match control_of(&with_resources(element)).object.as_deref() {
        Some(Object::Equation(own)) => own.clone(),
        other => panic!("{other:?}"),
    };
    let expected = Equation {
        script: "a over b\n+가 < c".into(),
        size: HwpUnit(1100),
        color: RED,
        baseline: 71,
        whole_line: true,
        version: "Equation Version 60".into(),
        font: "HYhwpEQ".into(),
    };
    let whole = "<hp:equation version=\"Equation Version 60\" baseLine=\"71\" textColor=\"#FF1020\" baseUnit=\"1100\" lineMode=\"LINE\" font=\"HYhwpEQ\"><hp:script>a over b\r\n+가 &lt; c</hp:script></hp:equation>";
    assert_eq!(read(whole), expected);
    let empty = read("<hp:equation/>");
    assert_eq!(
        (empty.script.as_str(), empty.color, empty.whole_line),
        ("", Color::BLACK, false)
    );
}

#[test]
fn 깨진_개체는_모르는_것이나_기본값이_된다() {
    let sized = r#"<hp:orgSz width="4" height="3"/>"#;
    assert_eq!(
        shape(&format!("<hp:textart>{sized}</hp:textart>")).kind,
        ShapeKind::Unknown
    );
    let strange = shape(&format!(
        r#"<hp:rect ratio="300">{sized}<hp:renderingInfo><hc:transMatrix e1="NaN" e5="1"/><hc:scaMatrix e1="inf" e5="1"/></hp:renderingInfo><hp:lineShape style="?" width="-5"/><hp:shadow type="?"/></hp:rect>"#
    ));
    assert_eq!(
        (strange.placing, strange.line, strange.shadow),
        (Placing::default(), None, None)
    );
    assert_eq!(shape(&format!("<hp:curve>{sized}</hp:curve>")).kind, ShapeKind::Unknown);

    // 한도를 넘는 안쪽 묶음은 모르는 것이다.
    let open = format!("<hp:container>{sized}");
    let deep = open.repeat(200) + &"</hp:container>".repeat(200);
    let mut inner = &shape(&deep);
    let mut depth = 0;
    while let ShapeKind::Group(children) = &inner.kind {
        inner = &children[0];
        depth += 1;
    }
    assert_eq!((depth, &inner.kind), (DEEPEST, &ShapeKind::Unknown));
}

/// 차트의 자료가 그림의 목록 뒤에 있어도, 새로 넣은 그림은 자기 번호로 가리켜진다.
#[test]
fn 차트가_있는_문서에_그림을_더할_수_있다() {
    let opened = with_resources("<hp:t>글</hp:t>");
    let mut document = opened.document.clone();
    let id = Arc::make_mut(&mut document.resources).push(Resource {
        extension: "png".into(),
        data: ResourceData::New(b"new"[..].into()),
    });
    let mut fill = BorderFill::default();
    fill.fill.image = Some(ImageFill {
        image: Image {
            resource: ResourceId(id),
            brightness: 0,
            contrast: 0,
            effect: ImageEffect::Original,
        },
        alpha: 0,
        mode: 0,
    });
    Arc::make_mut(&mut document.styles).border_fills.push(fill);
    let (file, report) = save(&opened, &document, &SettledLayout::default());
    assert!(report.lost.is_empty(), "{:?}", report.lost);
    let again = read(&file).unwrap();
    let fills = again.document.styles.border_fills.as_slice();
    let image = fills.last().unwrap().fill.image.unwrap().image;
    let Some(ResourceData::Stored(token)) = again
        .document
        .resources
        .get(image.resource.0)
        .map(|own| own.data.clone())
    else {
        panic!()
    };
    assert_eq!(again.source.resource(token).as_deref(), Some(&b"new"[..]));
}

#[test]
fn 지금_크기의_0은_줄인_배율이_0일_때만_정말_0이다() {
    // `task1725/text_footnote_tail_overpagination`의 수평선이 이렇게 적혀 있고 hwp에는 (3900, 0)이다.
    let line = |sy: &str| {
        shape(&format!(
            r#"<hp:line><hp:orgSz width="100" height="100"/><hp:curSz width="3900" height="0"/><hp:renderingInfo><hc:transMatrix e1="1" e5="1"/><hc:scaMatrix e1="39" e5="{sy}"/><hc:rotMatrix e1="1" e5="1"/></hp:renderingInfo></hp:line>"#
        ))
        .current
    };
    assert_eq!(line("0"), size(3900, 0));
    assert_eq!(line("1"), size(3900, 100));
}

#[test]
fn 고유_번호와_효과가_있다는_것을_읽는다() {
    let picture = shape(
        r#"<hp:pic instid="99"><hp:orgSz width="4" height="3"/><hp:effects><hp:softEdge radius="1000"/></hp:effects></hp:pic>"#,
    );
    let ShapeKind::Picture(own) = picture.kind else {
        panic!()
    };
    assert_eq!((picture.id, own.has_effects), (99, true));
}

/// 모양 표 앞의 시작 번호와, 모양 표 뒤에 다른 설정이 있는 문서
fn with_settings(first_numbers: &str, settings: &str) -> Vec<u8> {
    let header = HEADER.replace("<hh:refList>", &format!("{first_numbers}<hh:refList>"));
    let header = header.replace("</hh:head>", &format!("{settings}</hh:head>"));
    package_of(&header, &section(&[SECOND]), CONTENT, &[])
}

/// 금칙 글자는 UTF-16으로 적은 글의 base64이고, 빈 목록은 빈칸 하나(`IAA=`)로 적는다. 한글이 저장한 `issue2083_hide_fill_page.hwpx`의 꼴이다.
#[test]
fn 문서_전체의_설정을_읽는다() {
    let numbers = r#"<hh:beginNum page="2" footnote="3" endnote="4" pic="5" tbl="6" equation="7"/>"#;
    let words = |lists: [&str; 4]| {
        let own = lists.map(|list| format!("<hh:forbiddenWord>{list}</hh:forbiddenWord>"));
        format!(
            r#"<hh:forbiddenWordList itemCnt="4">{}</hh:forbiddenWordList>"#,
            own.concat()
        )
    };
    let program = |name: &str| {
        format!(r#"<hh:compatibleDocument targetProgram="{name}"><hh:layoutCompatibility/></hh:compatibleDocument>"#)
    };
    // "!)"와 "("
    let forbidden = words(["IAA=", "IAA=", "IQAp\nAA==", "KAA="]);
    let opened = read(&with_settings(numbers, &(forbidden + &program("MS_WORD")))).unwrap();
    let expected = DocumentSetup {
        first_numbers: FirstNumbers {
            page: 2,
            footnote: 3,
            endnote: 4,
            figure: 5,
            table: 6,
            equation: 7,
        },
        compatibility: Compatibility::Word,
        forbidden: Some(Arc::new(ForbiddenCharacters(["", "", "!)", "("].map(str::to_owned)))),
    };
    assert_eq!(opened.document.setup, expected);
    let opened = read(&with_settings("", &(words(["IAA="; 4]) + &program("HWP200X")))).unwrap();
    let expected = DocumentSetup {
        compatibility: Compatibility::Hangul2007,
        ..DocumentSetup::default()
    };
    assert_eq!(opened.document.setup, expected);
}

#[test]
fn 옮길_수_없는_문서_설정을_말한다() {
    let left = |settings: &str| -> Vec<String> {
        let opened = read(&with_settings("", settings)).unwrap();
        let mut document = opened.document.clone();
        edit(&mut document, 0, |own| {
            own.insert_text(0, "새 ", None);
        });
        let (_, report) = save(&opened, &document, &SettledLayout::default());
        assert_eq!(report.lost, [""; 0]);
        let known = |own: &String| own.starts_with("파트 ");
        opened.inventory.left_behind().filter(|own| !known(own)).collect()
    };
    let layout = |inside: &str| {
        format!(
            r#"<hh:compatibleDocument targetProgram="MS_WORD"><hh:layoutCompatibility>{inside}</hh:layoutCompatibility></hh:compatibleDocument>"#
        )
    };
    // 새 한글은 정한 것이 없어도 갈래 다섯을 적는다.
    let empty = "<hh:char/><hh:paragraph/><hh:section/><hh:object/><hh:field/>";
    assert_eq!(left(&layout(empty)), [""; 0]);
    assert_eq!(
        left(&layout("<hh:applyFontWeightToBold/>")),
        ["레이아웃 호환성 설정 1개"]
    );
    let inside = "<hh:char><hh:applyFontWeightToBold/></hh:char>";
    assert_eq!(left(&layout(inside)), ["레이아웃 호환성 설정 1개"]);
    let unknown = r#"<hh:compatibleDocument targetProgram="Hunmin"/>"#;
    assert_eq!(left(unknown), ["모르는 프로그램에 맞춘 호환 문서 1개"]);
    let broken = "<hh:forbiddenWordList><hh:forbiddenWord>?</hh:forbiddenWord></hh:forbiddenWordList>";
    assert_eq!(left(broken), ["금칙 글자 1개"]);
}

/// 어느 항목과도 맞지 않는 차례가 많으면 차례마다 목차를 처음부터 훑어서는 끝나지 않는다. 10만 개씩이면 비교가 100억 번이다.
#[test]
fn 목차와_차례가_아주_길어도_금방_열린다() {
    const COUNT: usize = 100_000;
    let items: String = (0..COUNT)
        .map(|at| format!(r#"<opf:item id="i{at}" href="x"/>"#))
        .collect();
    let order: String = (0..COUNT).map(|_| r#"<opf:itemref idref="none"/>"#).collect();
    let content = CONTENT.replace("</opf:manifest>", &format!("{items}</opf:manifest>"));
    let content = content.replace("</opf:spine>", &format!("{order}</opf:spine>"));
    let file = package_from(&section(&[SECOND]), &content, &[]);
    let start = std::time::Instant::now();
    assert_eq!(paragraph(&read(&file).unwrap().document, 0).plain_text(), "둘째 문단");
    let taken = start.elapsed();
    assert!(taken.as_secs() < 5, "{taken:?}");
}

/// 같은 이름이 두 번 적힌 목차에서는 앞의 것을 쓴다.
#[test]
fn 이름이_겹친_목차에서는_앞의_항목이_구역이다() {
    let content = CONTENT.replace(
        "</opf:manifest>",
        r#"<opf:item id="section0" href="Contents/header.xml"/></opf:manifest>"#,
    );
    let opened = read(&package_from(&section(&[SECOND]), &content, &[])).unwrap();
    assert_eq!(paragraph(&opened.document, 0).plain_text(), "둘째 문단");
}

/// 캡션의 세로 정렬은 두 형식에 모두 자리가 있어 모델에 담는다. 나머지는 옮기지 못한다고 말한다.
#[test]
fn 글_목록의_놓이는_방식을_읽거나_말한다() {
    let list = |attributes: &str| {
        format!(
            r#"<hp:subList {attributes}><hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>글</hp:t></hp:run></hp:p></hp:subList>"#
        )
    };
    let caption = |attributes: &str| {
        format!(
            r#"<hp:tbl rowCnt="1" colCnt="1"><hp:sz width="100" height="200"/><hp:pos/><hp:caption side="LEFT">{}</hp:caption><hp:tr><hp:tc>{}</hp:tc></hp:tr></hp:tbl>"#,
            list(attributes),
            list("")
        )
    };
    let read = |run: &str| {
        let own =
            format!(r#"<hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0">{run}</hp:run></hp:p>"#);
        let opened = open(&[&own]);
        let left = opened.inventory.left_behind();
        let left: Vec<String> = left.filter(|own| !own.starts_with("파트 ")).collect();
        (opened, left)
    };
    let (opened, left) = read(&caption(
        r#"vertAlign="CENTER" lineWrap="BREAK" textDirection="HORIZONTAL""#,
    ));
    let own = control_of(&opened).frame.as_deref().unwrap().caption.unwrap();
    assert_eq!((own.vertical_alignment, left), (CellAlignment::Center, vec![]));

    let told = ["글의 방향과 줄바꿈과 세로 정렬 1개"];
    assert_eq!(read(&caption(r#"lineWrap="SQUEEZE""#)).1, told);
    assert_eq!(read(&caption(r#"textDirection="VERTICAL""#)).1, told);
    for name in ["footNote", "endNote", "hiddenComment"] {
        let own = |attributes| format!("<hp:ctrl><hp:{name}>{}</hp:{name}></hp:ctrl>", list(attributes));
        assert_eq!(read(&own(r#"vertAlign="TOP""#)).1, [""; 0], "{name}");
        assert_eq!(read(&own(r#"vertAlign="CENTER""#)).1, told, "{name}");
    }
    let header = |attributes| {
        format!(
            r#"<hp:ctrl><hp:header applyPageType="BOTH">{}</hp:header></hp:ctrl>"#,
            list(attributes)
        )
    };
    assert_eq!(
        read(&header(r#"vertAlign="CENTER""#)).1,
        [""; 0],
        "머리말의 세로 정렬은 모델에 있다"
    );
    assert_eq!(read(&header(r#"lineWrap="KEEP""#)).1, told);
}

#[test]
fn 바탕쪽_글의_놓이는_방식을_말하고_구역을_지우면_잃었다고_하지_않는다() {
    let start = |tag: &str| {
        format!(
            r#"<hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:secPr id="">{tag}</hp:secPr></hp:run></hp:p>"#
        )
    };
    let first = start(r#"<hp:masterPage idRef="masterpage0"/>"#);
    let items = r#"<opf:item id="masterpage0" href="Contents/masterpage0.xml"/><opf:item id="section1" href="Contents/section1.xml"/>"#;
    let content = CONTENT.replace("</opf:manifest>", &format!("{items}</opf:manifest>"));
    let content = content.replace("</opf:spine>", r#"<opf:itemref idref="section1"/></opf:spine>"#);
    let master = MASTER.replace(r#"vertAlign="TOP""#, r#"vertAlign="BOTTOM""#);
    let second = section(&[&start("")]);
    let extra = [
        ("Contents/masterpage0.xml", &master[..]),
        ("Contents/section1.xml", &second),
    ];
    let opened = read(&package_from(&section(&[&first]), &content, &extra)).unwrap();
    let left: Vec<String> = opened.inventory.left_behind().collect();
    assert!(
        left.contains(&"글의 방향과 줄바꿈과 세로 정렬 1개".to_owned()),
        "{left:?}"
    );
    let mut document = opened.document.clone();
    document.sections.remove(0);
    let (_, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(report.lost, [""; 0]);
}

/// 두 형식의 짝에서 돌린 개체 29개의 `rotateimage`가 모두 HWP 속성의 19번 비트와 같다.
#[test]
fn 그림도_함께_돌리는지를_읽는다() {
    let turns = |attribute: &str| {
        let own = shape(&format!(
            r#"<hp:rect><hp:orgSz width="400" height="300"/><hp:rotationInfo angle="30" {attribute}/></hp:rect>"#
        ));
        own.rotation.turns_image
    };
    assert_eq!(
        [r#"rotateimage="0""#, r#"rotateimage="1""#, ""].map(turns),
        [false, true, true]
    );
}

/// 첫 쪽의 그림은 새로 그리지 못한다. 옛것을 두면 지운 내용이 그림으로 남는다. 그 그림이 없는 문서도 한글이 연다: 한글의 PDF가 있는 개발용 hwpx 967개 가운데 355개에 없다.
#[test]
fn 고친_문서에는_옛_첫_쪽의_그림이_남지_않는다() {
    let extra = [("Preview/PrvImage.png", "옛 첫 쪽")];
    let original = package_with(&section(&[FIRST, SECOND]), &extra);
    let opened = read(&original).unwrap();
    let has = |file: &[u8]| {
        let mut zip = zip::ZipArchive::new(Cursor::new(file)).unwrap();
        zip.by_name("Preview/PrvImage.png").is_ok()
    };
    let (same, _) = save(&opened, &opened.document, &stored_lines(&opened));
    assert!(same == original && has(&same));
    // 문서 정보는 쪽에 보이지 않는다.
    let mut document = opened.document.clone();
    Arc::make_mut(&mut document.information).title = "제목".into();
    let (titled, _) = save(&opened, &document, &stored_lines(&opened));
    assert!(has(&titled));
    let mut document = opened.document.clone();
    edit(&mut document, 1, |own| own.remove(0..2));
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!((has(&saved), report.lost), (false, vec![]));
    assert_eq!(read(&saved).unwrap().document.sections[0].paragraphs.len(), 2);
    // 모양만 바꾸어도 첫 쪽이 달라진다.
    let mut document = opened.document.clone();
    Arc::make_mut(&mut document.styles).char_shapes[0].bold = true;
    let (saved, report) = save(&opened, &document, &stored_lines(&opened));
    assert_eq!((has(&saved), report.lost), (false, vec![]));
}
