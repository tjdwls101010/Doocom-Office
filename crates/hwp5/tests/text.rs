//! 글자 문서의 읽기와 쓰기. 기대값은 명세의 표를 보고 손으로 적은 레코드다.

#![allow(clippy::unwrap_used)]

use doocom_geom::{color::Color, drawing, unit::HwpUnit};
use doocom_hwp5::{Opened, ReadError, WriteError, read, read_with, write};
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
    paragraph::{Control, ControlKind, DEEPEST, Inline, ListRole, NoteKind, Paragraph, Setting, Tab},
    position::ParagraphPath,
    protection::{Password, Protection},
    resource::ResourceData,
    save::SaveReport,
    section_setup::{
        BackgroundArea, Binding, BorderBase, FirstPage, NoteLineLength, NoteNumbering, NotePlace, NoteShape,
        PageBorder, PageBorders, SectionSetup, Shown, StartNumbers,
    },
    stored_layout::{Line, SettledLayout},
    style::{
        Alignment, Border, BorderFill, BorderFillId, BreakUnit, CharShapeId, FontFace, FontKind, Image, ImageEffect,
        LineKind, LineSpacing, Measure, NamedStyle, ResourceId, Script, StyleId, Wrap,
    },
    table::{Cell, CellAlignment, Sides, Table, TableBreak, TextDirection, Zone},
};
use std::{
    io::{Cursor, Read, Write},
    sync::Arc,
};

const LAST: u32 = 0x8000_0000;

/// 레코드 머리: 태그 10비트, 수준 10비트, 길이 12비트. 4095바이트부터는 길이를 뒤에 따로 적는다.
fn record(tag: u32, level: u32, data: &[u8]) -> Vec<u8> {
    let size = data.len() as u32;
    if size < 4095 {
        [&(tag | level << 10 | size << 20).to_le_bytes()[..], data].concat()
    } else {
        let head = tag | level << 10 | 4095 << 20;
        [&head.to_le_bytes()[..], &size.to_le_bytes(), data].concat()
    }
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn units(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

/// 문단 머리의 앞부분
struct Head {
    count: u32,
    mask: u32,
    shape: u16,
    style: u8,
    breaks: u8,
    /// 글자 모양, 영역 태그, 줄의 수
    counts: [u16; 3],
}

const PLAIN: Head = Head {
    count: 1,
    mask: 0,
    shape: 0,
    style: 0,
    breaks: 0,
    counts: [1, 0, 0],
};

/// 고유 번호와 변경 추적 병합 여부
const TAIL: [u8; 6] = [0x44, 0x33, 0x22, 0x11, 0x01, 0x00];

fn header(head: &Head, tail: &[u8]) -> Vec<u8> {
    let mut data = words(&[head.count, head.mask]);
    data.extend(head.shape.to_le_bytes());
    data.extend([head.style, head.breaks]);
    data.extend(units(&head.counts));
    data.extend(tail);
    record(66, 0, &data)
}

fn text(parts: &[&[u16]]) -> Vec<u8> {
    record(67, 1, &units(&parts.concat()))
}

fn hangul(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn shapes(runs: &[[u32; 2]]) -> Vec<u8> {
    record(68, 1, &words(&runs.concat()))
}

fn lines(lines: &[[u32; 9]]) -> Vec<u8> {
    record(69, 1, &words(&lines.concat()))
}

fn ranges(ranges: &[[u32; 3]]) -> Vec<u8> {
    record(70, 1, &words(&ranges.concat()))
}

/// 확장 컨트롤이 글 속에서 차지하는 8단위. 이름은 거꾸로 적고, 가운데 4단위에는 아무 값이나 있을 수 있다.
fn control(code: u16, id: &[u8; 4]) -> [u16; 8] {
    let pair = |high: u8, low: u8| u16::from(high) << 8 | u16::from(low);
    [code, pair(id[2], id[3]), pair(id[0], id[1]), 7, 0, 0, 9, code]
}

fn control_header(id: &[u8; 4], rest: &[u8]) -> Vec<u8> {
    let name: Vec<u8> = id.iter().rev().copied().collect();
    record(71, 1, &[&name[..], rest].concat())
}

const PAGE: [u32; 10] = [59528, 84186, 8504, 8503, 5668, 4250, 4252, 4251, 0, 0];
const TAB_UNITS: [u16; 8] = [9, 4000, 0, 0x0103, 32, 32, 32, 9];

/// 구역 정보(8칸), 단 정보(8칸), 글, 탭(8칸), 줄 나눔, 묶음 빈칸이 든 첫 문단. 둘째 줄은 "다"에서 시작한다: 8 + 8 + 2 = 18
fn first_with(page: [u32; 10]) -> Vec<u8> {
    let head = Head {
        count: 34,
        // 구역·단(2번), 탭(9번), 줄 나눔(10번), 묶음 빈칸(30번)
        mask: 0x4000_0604,
        style: 3,
        breaks: 3,
        counts: [2, 0, 2],
        ..PLAIN
    };
    [
        header(&head, &TAIL),
        text(&[
            &control(2, b"secd"),
            &control(2, b"cold"),
            &hangul("가나다&"),
            &TAB_UNITS,
            &hangul("라\n마"),
            &[30],
            &hangul("바"),
            &[13],
        ]),
        shapes(&[[0, 0], [20, 1]]),
        lines(&[
            [0, 0, 1000, 1000, 850, 600, 0, 42520, 393216],
            [18, 1600, 1600, 1600, 1360, 960, 0, 42520, 393216],
        ]),
        control_header(b"secd", &[0; 26]),
        record(73, 2, &words(&page)),
        control_header(b"cold", &[4, 0]),
    ]
    .concat()
}

fn first() -> Vec<u8> {
    first_with(PAGE)
}

/// 머리 뒤에 모르는 2바이트가 더 있고, 모르는 하위 레코드도 있는 문단
fn second() -> Vec<u8> {
    second_with(6, 1, &text(&[&hangul("둘째 문단"), &[13]]), &[SECOND_LINE])
}

const SECOND_LINE: [u32; 9] = [0, 4160, 1000, 1000, 850, 600, 0, 42520, 393216];

fn second_with(count: u32, runs: u16, body: &[u8], own_lines: &[[u32; 9]]) -> Vec<u8> {
    let head = Head {
        count,
        shape: 1,
        breaks: 4,
        counts: [runs, 0, own_lines.len() as u16],
        ..PLAIN
    };
    let line_record = if own_lines.is_empty() { vec![] } else { lines(own_lines) };
    [
        header(&head, &[&TAIL[..], &[0xAB, 0xCD]].concat()),
        body.to_vec(),
        shapes(&[[0, 0]]),
        line_record,
        record(500, 1, b"unknown"),
        record(501, 2, b"child"),
    ]
    .concat()
}

fn table() -> Vec<u8> {
    [
        control_header(b"tbl ", &[1, 2, 3]),
        record(77, 2, &[0; 8]),
        record(72, 2, &[1, 0, 0, 0, 0, 0]),
        // 칸 안의 문단도 자기 목록의 마지막이다.
        record(66, 2, &[&words(&[2 | LAST, 0])[..], &[0; 14]].concat()),
        record(67, 3, &units(&[0xAC00, 13])),
        record(68, 3, &words(&[0, 0])),
    ]
    .concat()
}

/// "앞", 표, "뒤". `last`는 구역의 마지막 문단인지다.
fn third_with(last: u32, front: &str) -> Vec<u8> {
    let front = hangul(front);
    let head = Head {
        count: (front.len() as u32 + 10) | last,
        mask: 1 << 11,
        ..PLAIN
    };
    [
        header(&head, &TAIL),
        text(&[&front, &control(11, b"tbl "), &hangul("뒤"), &[13]]),
        shapes(&[[0, 0]]),
        table(),
    ]
    .concat()
}

fn third() -> Vec<u8> {
    third_with(LAST, "앞")
}

fn face(name: &str) -> Vec<u8> {
    let name = hangul(name);
    record(19, 1, &[&[0][..], &units(&[name.len() as u16]), &units(&name)].concat())
}

fn char_shape(fonts: [u16; 7], ratio: u8, spacing: u8, size: u32, attributes: u32, color: u32) -> Vec<u8> {
    let mut data = units(&fonts);
    data.extend([100, ratio, 100, 100, 100, 100, 100]);
    data.extend([spacing, 0, 0, 0, 0, 0, 0]);
    data.extend([100, 100, 100, 100, 100, 100, 80]);
    data.extend([0, 0, 0, 0, 0, 0, 246]);
    data.extend(words(&[size, attributes]));
    data.extend([10, 10]);
    data.extend(words(&[color, 0, 0xFFFF_FFFF, 0]));
    data.extend([0, 0]);
    record(21, 1, &data)
}

/// 옛 자리의 줄 간격은 160%이고, `newer`가 있으면 새 자리에 종류와 값이 있다.
fn para_shape(attributes: u32, lengths: [i32; 5], newer: Option<[u32; 2]>) -> Vec<u8> {
    let mut data = words(&[attributes]);
    data.extend(words(&lengths.map(i32::cast_unsigned)));
    data.extend(words(&[160]));
    data.extend([0; 14]);
    if let Some([kind, value]) = newer {
        data.extend(words(&[0, kind, value]));
    }
    record(25, 1, &data)
}

fn doc_info(sections: u16) -> Vec<u8> {
    let mut properties = units(&[sections]);
    properties.extend([0; 24]);
    // 바이너리 데이터 0개, 한글 글꼴 2개, 영문 글꼴 1개
    let mut counts = [0u32; 18];
    counts[1] = 2;
    counts[2] = 1;
    [
        record(16, 0, &properties),
        record(17, 0, &words(&counts)),
        face("함초롬돋움"),
        face("함초롬바탕"),
        face("Arial"),
        char_shape([1, 0, 0, 0, 0, 0, 0], 90, 251, 1000, 0, 0),
        // 진하게(1번 비트). 색은 0x00BBGGRR이다.
        char_shape([0; 7], 100, 0, 1600, 2, 0x0000_80FF),
        // 한글은 글자 단위(7번 비트)
        para_shape(1 << 7, [3000, 0, -2000, 0, 0], Some([0, 160])),
        // 가운데 정렬(2~4번 비트에 3), 빈칸 최소값 20%(9~15번 비트)
        para_shape(3 << 2 | 20 << 9, [0, 0, 0, 500, 0], Some([1, 1800])),
        // 옛 문서: 줄 간격이 옛 자리에만 있다. 종류 2는 "여백만 지정"이다.
        para_shape(2, [0; 5], None),
        para_shape(4 << 2, [0; 5], Some([3, 2400])),
    ]
    .concat()
}

fn deflate(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::best());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

fn package(section: &[u8]) -> Vec<u8> {
    package_with(1, doc_info(1), &[deflate(section)])
}

/// `flags`의 0번 비트는 압축, 1번은 암호, 2번은 배포용이다. 구역은 파일에 적힐 바이트 그대로 준다.
fn package_with(flags: u32, info: Vec<u8>, sections: &[Vec<u8>]) -> Vec<u8> {
    let mut file_header = b"HWP Document File".to_vec();
    file_header.resize(32, 0);
    file_header.extend(words(&[0x0501_0001, flags]));
    file_header.resize(44, 0);
    // 암호 방식의 번호. 한글은 암호가 없어도 적는다.
    file_header.push(4);
    file_header.resize(256, 0);
    let info = if flags & 1 == 0 { info } else { deflate(&info) };
    let mut file = cfb::CompoundFile::create(Cursor::new(vec![])).unwrap();
    let mut add = |name: &str, bytes: &[u8]| file.create_stream(name).unwrap().write_all(bytes).unwrap();
    add("/FileHeader", &file_header);
    add("/DocInfo", &info);
    add("/PrvText", "미리보기".as_bytes());
    add("/\u{5}HwpSummaryInformation", &[7; 5000]);
    file.create_storage("/BodyText").unwrap();
    for (index, section) in sections.iter().enumerate() {
        let mut stream = file.create_stream(format!("/BodyText/Section{index}")).unwrap();
        stream.write_all(section).unwrap();
    }
    file.flush().unwrap();
    file.into_inner().into_inner()
}

fn open(paragraphs: &[Vec<u8>]) -> Opened {
    read(&package(&paragraphs.concat())).unwrap()
}

fn raw(file: &[u8], name: &str) -> Vec<u8> {
    let mut bytes = vec![];
    let mut file = cfb::CompoundFile::open(Cursor::new(file)).unwrap();
    file.open_stream(name).unwrap().read_to_end(&mut bytes).unwrap();
    bytes
}

fn section_of(file: &[u8]) -> Vec<u8> {
    let mut bytes = vec![];
    let data = raw(file, "/BodyText/Section0");
    flate2::read::DeflateDecoder::new(&data[..])
        .read_to_end(&mut bytes)
        .unwrap();
    bytes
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

fn paragraph(document: &Document, index: usize) -> &Paragraph {
    &document.sections[0].paragraphs[index]
}

fn paragraphs(document: &mut Document) -> &mut Vec<Arc<Paragraph>> {
    &mut Arc::make_mut(&mut document.sections[0]).paragraphs
}

fn edit(document: &mut Document, index: usize, change: impl FnOnce(&mut Paragraph)) {
    change(Arc::make_mut(&mut paragraphs(document)[index]));
}

fn insert(document: &mut Document, index: usize, at: usize, text: &str) {
    edit(document, index, |p| {
        p.insert_text(at, text, None);
    });
}

fn path(paragraph: usize) -> ParagraphPath {
    ParagraphPath::body(0, paragraph)
}

/// 글자 모양 하나에 줄 배치도 컨트롤도 없는 마지막 문단
fn simple(units: &[u16]) -> Vec<u8> {
    marked(units, 0, &[])
}

/// 영역 태그가 있는 마지막 문단. `units`에 문단 끝 표시까지 적는다.
fn marked(own: &[u16], mask: u32, own_ranges: &[[u32; 3]]) -> Vec<u8> {
    let head = Head {
        count: own.len() as u32 | LAST,
        mask,
        counts: [1, own_ranges.len() as u16, 0],
        ..PLAIN
    };
    let range_record = if own_ranges.is_empty() {
        vec![]
    } else {
        ranges(own_ranges)
    };
    [header(&head, &TAIL), text(&[own]), shapes(&[[0, 0]]), range_record].concat()
}

fn ended(text: &str) -> Vec<u16> {
    [&hangul(text)[..], &[13]].concat()
}

#[test]
fn 글과_컨트롤과_모양을_읽는다() {
    let opened = open(&[first(), second(), third()]);
    let p = paragraph(&opened.document, 0);
    assert_eq!(p.plain_text(), "가나다&\t라\n마\u{a0}바");
    let kinds: Vec<Option<ControlKind>> = p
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
    assert_eq!((p.shape_at(5), p.shape_at(6)), (CharShapeId(0), CharShapeId(1)));
    assert_eq!((p.style.0, p.breaks.section, p.breaks.columns), (3, true, true));
    let p = paragraph(&opened.document, 1);
    assert_eq!(
        (p.plain_text().as_str(), p.para_shape.0, p.breaks.page),
        ("둘째 문단", 1, true)
    );
    let p = paragraph(&opened.document, 2);
    assert_eq!((p.plain_text().as_str(), p.len()), ("앞뒤", 3));

    let page = opened.document.sections[0].page;
    assert_eq!((page.width.0, page.height.0), (59528, 84186));
    assert_eq!(
        (page.left.0, page.right.0, page.top.0, page.bottom.0),
        (8504, 8503, 5668, 4250)
    );
    assert_eq!((page.header.0, page.footer.0), (4252, 4251));
}

#[test]
fn 하이픈과_고정폭_빈칸도_글자로_읽는다() {
    let special = marked(&[24, 30, 31, 13], 0xC100_0000, &[]);
    let opened = open(std::slice::from_ref(&special));
    assert_eq!(paragraph(&opened.document, 0).plain_text(), "\u{ad}\u{a0}\u{2007}");
    let mut document = opened.document.clone();
    insert(&mut document, 0, 3, "a");
    let (saved, _) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(section_of(&saved), marked(&[24, 30, 31, 0x61, 13], 0xC100_0000, &[]));
}

#[test]
fn 모양_표를_읽는다() {
    let styles = open(&[first(), third()]).document.styles;
    assert_eq!(styles.fonts[Script::Hangul][1].name, "함초롬바탕");
    assert_eq!(styles.fonts[Script::Latin][0].name, "Arial");
    assert!(styles.fonts[Script::Hanja].is_empty());
    let plain = &styles.char_shapes[0];
    assert_eq!(
        (plain.size, plain.font[Script::Hangul], plain.ratio[Script::Latin]),
        (HwpUnit(1000), 1, 90)
    );
    assert_eq!(
        (plain.spacing[Script::Hangul], plain.bold, plain.italic),
        (-5, false, false)
    );
    assert_eq!(
        (plain.relative_size[Script::User], plain.offset[Script::User]),
        (80, -10)
    );
    let title = &styles.char_shapes[1];
    assert_eq!((title.bold, title.italic), (true, false));
    assert_eq!((title.color.red, title.color.green, title.color.blue), (255, 128, 0));

    let [body, centered, old, least] = &styles.para_shapes[..] else {
        panic!("{styles:?}")
    };
    // 길이는 두 배로 적혀 있다.
    assert_eq!(
        (body.indent, body.margin_left),
        (HwpUnit(-1000).into(), HwpUnit(1500).into())
    );
    assert_eq!(
        (body.alignment, body.hangul_break),
        (Alignment::Justify, BreakUnit::Character)
    );
    assert_eq!(body.line_spacing, LineSpacing::Percent(160));
    assert_eq!((centered.alignment, centered.condense), (Alignment::Center, 20));
    assert_eq!(
        (centered.hangul_break, centered.space_before),
        (BreakUnit::Word, HwpUnit(250).into())
    );
    assert_eq!(centered.line_spacing, LineSpacing::Fixed(HwpUnit(900)));
    assert_eq!(old.line_spacing, LineSpacing::BetweenLines(HwpUnit(80)));
    assert_eq!(
        (least.alignment, least.line_spacing),
        (Alignment::Distribute, LineSpacing::AtLeast(HwpUnit(1200)))
    );
}

#[test]
fn 저장된_줄의_위치를_글자_자리로_바꾼다() {
    let opened = open(&[first(), second(), third()]);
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
fn 글자_경계가_아니거나_순서가_어긋난_줄은_통째로_버린다() {
    let at = |start: u32| [start, 0, 0, 0, 0, 0, 0, 0, 0];
    let stored = |starts: &[u32]| {
        let own: Vec<_> = starts.iter().map(|start| at(*start)).collect();
        let body = text(&[&control(11, b"gso "), &hangul("가나"), &[13]]);
        let own = second_with(11, 1, &body, &own);
        !open(&[own, third()]).stored_layout.lines.is_empty()
    };
    assert!(stored(&[0, 8, 9]));
    assert!(!stored(&[0, 4]), "컨트롤 한가운데");
    assert!(!stored(&[0, 9, 8]));
    assert!(!stored(&[8]), "첫 줄은 문단 처음에서 시작해야 한다");
    assert!(!stored(&[0, 11]), "문단 끝 표시를 넘었다");
}

#[test]
fn 고치지_않고_저장하면_파일이_같다() {
    let original = package(&[first(), second(), third()].concat());
    let opened = read(&original).unwrap();
    for settled in [stored_lines(&opened), SettledLayout::default()] {
        let (saved, report) = save(&opened, &opened.document, &settled);
        assert_eq!(saved, original);
        assert_eq!((report.preserved, report.rewritten.len()), (3, 0));
        assert_eq!((report.lost.len(), report.removed.len()), (0, 0));
    }
}

#[test]
fn 끝_표시가_틀린_원본도_고치지_않으면_그대로_둔다() {
    let original = package(&[first(), third_with(0, "앞")].concat());
    let opened = read(&original).unwrap();
    assert_eq!(save(&opened, &opened.document, &stored_lines(&opened)).0, original);
}

/// 내려받다가 뒤에 다른 바이트가 붙은 파일. 섹터 할당표가 모르는 곳이라 버려도 잃는 것이 없다.
#[test]
fn 뒤에_남는_바이트가_붙은_파일도_저장한다() {
    let mut original = package(&[first(), third()].concat());
    original.resize(original.len() + (6 << 20), 0);
    let opened = read(&original).unwrap();
    let mut document = opened.document.clone();
    // 압축해도 길어서 섹터를 새로 할당해야 하는 글
    let mut code = 1u32;
    let long: String = std::iter::repeat_with(|| {
        code = code.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        char::from_u32(0xAC00 + (code >> 8) % 11_172).unwrap()
    })
    .take(20_000)
    .collect();
    insert(&mut document, 1, 1, &long);
    let (saved, _) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(
        section_of(&saved),
        [first(), third_with(LAST, &format!("앞{long}"))].concat()
    );
}

#[test]
fn 고친_문단만_바뀐다() {
    let opened = open(&[first(), second(), third()]);
    let mut document = opened.document.clone();
    insert(&mut document, 1, 2, "새");
    let mut settled = stored_lines(&opened);
    let line = Line {
        width: HwpUnit(42520),
        height: HwpUnit(1000),
        ..Line::default()
    };
    settled.lines.insert(path(1), [line, Line { start: 5, ..line }].into());
    let (saved, report) = save(&opened, &document, &settled);

    let expected = second_with(
        7,
        1,
        &text(&[&hangul("둘째새 문단"), &[13]]),
        &[[0, 0, 1000, 0, 0, 0, 0, 42520, 0], [5, 0, 1000, 0, 0, 0, 0, 42520, 0]],
    );
    assert_eq!(section_of(&saved), [first(), expected, third()].concat());
    assert_eq!((report.preserved, report.rewritten.len(), report.lost.len()), (2, 1, 0));
    for name in ["/DocInfo", "/FileHeader", "/\u{5}HwpSummaryInformation"] {
        assert_eq!(raw(&saved, name), raw(&package(&[]), name));
    }
}

#[test]
fn 고친_문단의_컨트롤과_탭과_모양이_남는다() {
    let opened = open(&[first(), second(), third()]);
    let mut document = opened.document.clone();
    insert(&mut document, 0, 5, "!");
    insert(&mut document, 2, 1, "!");
    let mut settled = stored_lines(&opened);
    settled.lines.remove(&path(0));
    let (saved, report) = save(&opened, &document, &settled);
    let head = Head {
        count: 35,
        mask: 0x4000_0604,
        style: 3,
        breaks: 3,
        counts: [2, 0, 0],
        ..PLAIN
    };
    let expected = [
        header(&head, &TAIL),
        text(&[
            &control(2, b"secd"),
            &control(2, b"cold"),
            &hangul("가나다!&"),
            &TAB_UNITS,
            &hangul("라\n마"),
            &[30],
            &hangul("바"),
            &[13],
        ]),
        shapes(&[[0, 0], [21, 1]]),
        control_header(b"secd", &[0; 26]),
        record(73, 2, &words(&PAGE)),
        control_header(b"cold", &[4, 0]),
    ]
    .concat();
    assert_eq!(
        section_of(&saved),
        [expected, second(), third_with(LAST, "앞!")].concat()
    );
    assert!(report.lost.is_empty(), "{report:?}");
}

#[test]
fn 줄의_자리만_달라지면_줄_레코드와_개수만_바뀐다() {
    let opened = open(&[first(), second(), third()]);
    let mut settled = stored_lines(&opened);
    let mut moved = settled.lines[&path(1)].to_vec();
    moved[0].top = HwpUnit(5760);
    moved.push(Line { start: 3, ..moved[0] });
    settled.lines.insert(path(1), moved.into());
    // 원본에 줄 배치가 없던 문단에 새로 생긴 줄. 글자 모양 다음, 컨트롤 앞에 온다.
    settled.lines.insert(
        path(2),
        [
            Line::default(),
            Line {
                start: 2,
                ..Line::default()
            },
        ]
        .into(),
    );
    let (saved, report) = save(&opened, &opened.document, &settled);

    let mut line = SECOND_LINE;
    line[1] = 5760;
    let mut next = line;
    next[0] = 3;
    let expected = second_with(6, 1, &text(&[&hangul("둘째 문단"), &[13]]), &[line, next]);
    let head = Head {
        count: 11 | LAST,
        mask: 1 << 11,
        counts: [1, 0, 2],
        ..PLAIN
    };
    let last = [
        header(&head, &TAIL),
        text(&[&hangul("앞"), &control(11, b"tbl "), &hangul("뒤"), &[13]]),
        shapes(&[[0, 0]]),
        // 표는 8칸이므로 "뒤"는 9번째 칸이다.
        lines(&[[0; 9], [9, 0, 0, 0, 0, 0, 0, 0, 0]]),
        table(),
    ]
    .concat();
    assert_eq!(section_of(&saved), [first(), expected, last].concat());
    assert_eq!((report.preserved, report.rewritten.len()), (1, 2));
}

#[test]
fn 글을_모두_지운_문단에는_글_레코드가_없다() {
    let opened = open(&[first(), second(), third()]);
    let mut document = opened.document.clone();
    edit(&mut document, 1, |p| p.remove(0..5));
    let (saved, _) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(
        section_of(&saved),
        [first(), second_with(1, 1, &[], &[]), third()].concat()
    );
    // 한글이 저장한 빈 문단도 글 레코드가 없다.
    assert!(paragraph(&read(&saved).unwrap().document, 1).is_empty());
}

#[test]
fn 구역의_마지막_문단이_바뀌면_끝_표시도_옮겨_간다() {
    let opened = open(&[first(), second(), third()]);

    let mut removed = opened.document.clone();
    paragraphs(&mut removed).pop();
    let (saved, report) = save(&opened, &removed, &stored_lines(&opened));
    let mut second_last = second();
    second_last[7] |= 0x80;
    assert_eq!(section_of(&saved), [first(), second_last].concat());
    assert_eq!((report.removed, report.lost), (vec!["tbl".to_owned()], vec![]));

    let mut added = opened.document.clone();
    let own = paragraph(&added, 1);
    let new = Paragraph::new(own.para_shape, own.style, CharShapeId(1));
    paragraphs(&mut added).push(Arc::new(new));
    let (saved, report) = save(&opened, &added, &stored_lines(&opened));
    let head = Head {
        count: 1 | LAST,
        shape: 1,
        ..PLAIN
    };
    // 새 문단의 머리는 이 구역의 다른 문단과 같은 길이다.
    let new = [header(&head, &[0; 6]), shapes(&[[0, 1]])].concat();
    assert_eq!(
        section_of(&saved),
        [first(), second(), third_with(0, "앞"), new].concat()
    );
    assert!(report.lost.is_empty());
}

#[test]
fn 문단을_나누고_지운_결과를_다시_읽으면_같다() {
    let opened = open(&[first(), second(), third()]);
    let mut document = opened.document.clone();
    let mut head = Paragraph::clone(paragraph(&document, 1));
    let tail = head.split_off(3);
    paragraphs(&mut document).splice(1..3, [Arc::new(head), Arc::new(tail)]);
    let (saved, report) = save(&opened, &document, &SettledLayout::default());

    let again = read(&saved).unwrap().document;
    let texts: Vec<String> = again.sections[0].paragraphs.iter().map(|p| p.plain_text()).collect();
    assert_eq!(texts, ["가나다&\t라\n마\u{a0}바", "둘째 ", "문단"]);
    assert_eq!(paragraph(&again, 2).para_shape, paragraph(&document, 1).para_shape);
    assert!(!paragraph(&again, 2).breaks.page);
    assert_eq!(report.removed, ["tbl"]);
    assert!(report.lost.is_empty());
}

#[test]
fn 구역_끝의_바탕쪽과_메모는_마지막_문단이_바뀌어도_구역_끝에_남는다() {
    let list = [
        record(72, 1, &[1; 10]),
        record(66, 1, &[&words(&[1 | LAST, 0])[..], &[0; 14]].concat()),
    ]
    .concat();
    let tail = [list.clone(), record(93, 1, &[1, 0, 0, 0]), list].concat();
    let opened = open(&[first(), third(), tail.clone()]);
    let mut document = opened.document.clone();
    paragraphs(&mut document).pop();
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    let mut only = first();
    only[7] |= 0x80;
    assert_eq!(section_of(&saved), [only, tail].concat());
    assert!(report.lost.is_empty());
}

/// 형광펜(종류 2)
const PEN: u32 = 0x02FF_FF00;

#[test]
fn 영역_태그는_글을_고치면_따라_움직인다() {
    let own = marked(&ended("가나다라"), 0, &[[1, 3, PEN], [3, 4, 7]]);
    let opened = open(&[own]);
    let p = paragraph(&opened.document, 0);
    assert_eq!((p.plain_text().as_str(), p.len()), ("가나다라", 8));
    let is_mark = |inline: &Inline| matches!(inline, Inline::Control(c) if c.kind == ControlKind::Mark);
    assert!(p.inlines().iter().all(is_mark));
    // 색은 빨강이 아래 바이트다. 종류가 7인 것은 형광펜이 아니다.
    let settings: Vec<_> = p.controls().map(|(_, own)| own.setting.clone()).collect();
    let pen = Setting::Highlight(Color {
        red: 0,
        green: 255,
        blue: 255,
    });
    assert_eq!(settings, [Some(pen), None, None, None]);
    // 가 [ 나 다 ] [ 라 ]
    assert_eq!(p.units()[2..4], hangul("나다"));

    let mut document = opened.document.clone();
    insert(&mut document, 0, 3, "새");
    insert(&mut document, 0, 0, "앞");
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    let expected = marked(&ended("앞가나새다라"), 0, &[[2, 5, PEN], [5, 6, 7]]);
    assert_eq!(section_of(&saved), expected);
    assert!(report.lost.is_empty(), "{report:?}");
}

#[test]
fn 겹친_영역은_원본의_순서대로_적는다() {
    // 뒤에 적힌 영역이 먼저 끝난다. 시작 위치의 순서와도 다르다.
    let own = |text: &str, last: u32| marked(&ended(text), 0, &[[1, last, PEN], [0, 3, 7], [2, 3, 8]]);
    let opened = open(&[own("가나다라", 4)]);
    let mut document = opened.document.clone();
    let end = paragraph(&document, 0).len();
    // 마지막 표시 앞에 넣어야 영역 안이다.
    insert(&mut document, 0, end - 1, "마");
    let (saved, _) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(section_of(&saved), own("가나다라마", 5));
}

#[test]
fn 폭_없는_표시에만_걸린_글자_모양은_적지_않는다() {
    let opened = open(&[marked(&ended("가나"), 0, &[[1, 2, PEN]])]);
    let mut document = opened.document.clone();
    // 가 [ 나 ] 에서 "["만 다른 모양으로 바꾼다. 파일에서는 "나"와 위치가 같다.
    edit(&mut document, 0, |p| p.set_shape(1..2, CharShapeId(1)));
    let (saved, _) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(section_of(&saved), marked(&ended("가나"), 0, &[[1, 2, PEN]]));
}

#[test]
fn 문단_끝까지_덮은_영역은_뒤에_더한_글을_덮지_않는다() {
    // 끝 위치가 글자 수와 같으면 문단 끝 표시까지 덮은 것이다. 더한 글은 화면에서 영역 밖이므로 다시 열어도 밖이어야 한다.
    for own in [PEN, 0x0100_0001] {
        let opened = open(&[marked(&ended("가나"), 0, &[[1, 3, own]])]);
        let mut document = opened.document.clone();
        let end = paragraph(&document, 0).len();
        insert(&mut document, 0, end, "다");
        let (saved, _) = save(&opened, &document, &SettledLayout::default());
        assert_eq!(section_of(&saved), marked(&ended("가나다"), 0, &[[1, 2, own]]));
    }
}

#[test]
fn 영역_가운데서_문단을_나누면_나뉜_문단이_모두_덮인다() {
    let opened = open(&[marked(&ended("가나다라"), 0, &[[1, 4, PEN]])]);
    let mut document = opened.document.clone();
    let mut head = Paragraph::clone(paragraph(&document, 0));
    // 가 [ 나 | 다 | 라 ]
    let mut middle = head.split_off(3);
    let tail = middle.split_off(1);
    *paragraphs(&mut document) = [head, middle, tail].map(Arc::new).into();
    let (saved, report) = save(&opened, &document, &SettledLayout::default());

    let own = |text: &str, last: u32, tail: &[u8], range: [u32; 3]| {
        let units = ended(text);
        let head = Head {
            count: units.len() as u32 | last,
            counts: [1, 1, 0],
            ..PLAIN
        };
        [
            header(&head, tail),
            text_of(&units),
            shapes(&[[0, 0]]),
            ranges(&[range]),
        ]
        .concat()
    };
    let expected = [
        own("가나", 0, &TAIL, [1, 3, PEN]),
        own("다", 0, &[0; 6], [0, 2, PEN]),
        own("라", LAST, &[0; 6], [0, 1, PEN]),
    ];
    assert_eq!(section_of(&saved), expected.concat());
    assert!(report.lost.is_empty(), "{report:?}");
}

fn text_of(units: &[u16]) -> Vec<u8> {
    text(&[units])
}

#[test]
fn 한쪽_끝만_지워진_영역은_잃었다고_말한다() {
    let opened = open(&[marked(&ended("가나다"), 0, &[[1, 2, PEN]])]);
    let mut half = opened.document.clone();
    // 가 [ 나 ] 다에서 "가["를 지운다.
    edit(&mut half, 0, |p| p.remove(0..2));
    let (saved, report) = save(&opened, &half, &SettledLayout::default());
    assert_eq!(section_of(&saved), simple(&ended("나다")));
    assert_eq!(report.lost.len(), 1, "{report:?}");
    assert!(report.lost[0].contains("영역 표시"));

    let mut whole = opened.document.clone();
    edit(&mut whole, 0, |p| p.remove(1..4));
    let (_, report) = save(&opened, &whole, &SettledLayout::default());
    assert_eq!((report.lost.len(), report.removed.len()), (0, 1), "{report:?}");
}

#[test]
fn 글에_담을_수_없는_단위도_원본대로_남는다() {
    // U+FFFC, 짝 없는 서로게이트, 예약된 제어 문자(25번)는 한 칸, 필드 끝과 제목 차례 표시는 여덟 칸이다.
    let field_end = [4, 0x6B6C, 0x2563, 1, 2, 3, 4, 4];
    let title = [8, 0x6974, 0x4D74, 32, 32, 32, 32, 8];
    let own = |tail: &str| {
        let head = [&[0xFFFC, 0xD800, 0xAC00, 25][..], &field_end, &title].concat();
        let all = [&head[..], &ended(tail)].concat();
        marked(&all, 1 << 25 | 1 << 4 | 1 << 8, &[])
    };
    let opened = open(&[own("나")]);
    let p = paragraph(&opened.document, 0);
    let kinds: Vec<_> = p
        .inlines()
        .iter()
        .filter_map(|inline| match inline {
            Inline::Control(control) => Some(control.kind),
            Inline::Tab(_) => None,
        })
        .collect();
    use ControlKind::{FieldEnd, Mark, Other};
    assert_eq!(kinds, [Other, Other, Other, FieldEnd, Mark]);
    assert_eq!(p.plain_text(), "가나");
    let mut document = opened.document.clone();
    let end = p.len();
    insert(&mut document, 0, end, "다");
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(section_of(&saved), own("나다"));
    assert!(report.lost.is_empty());
}

#[test]
fn 글자로_적힌_빈칸은_제어_문자로_바꾸지_않는다() {
    let own = |text: &str, code: u16| marked(&[&hangul(text)[..], &[code, 0xAC00, 13]].concat(), 1 << 30, &[]);
    let opened = open(&[own("가\u{a0}나", 30)]);
    let mut document = opened.document.clone();
    insert(&mut document, 0, 0, "앞");
    let (saved, _) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(section_of(&saved), own("앞가\u{a0}나", 30));
}

#[test]
fn 탭에_덧붙은_값은_탭마다_따로_남는다() {
    let tab = |fill: u16| [9, 100, 1, 0, fill, fill, fill, 9];
    let own = |parts: &[&[u16]]| marked(&[&parts.concat()[..], &[13]].concat(), 1 << 9, &[]);
    let opened = open(&[own(&[&tab(0), &hangul("가"), &tab(32), &hangul("나"), &tab(0)])]);
    let p = paragraph(&opened.document, 0);
    assert!(matches!(
        p.inlines()[0],
        Inline::Tab(Tab {
            width: HwpUnit(65636),
            leader: 0,
            kind: 0,
            ..
        })
    ));
    let mut document = opened.document.clone();
    edit(&mut document, 0, |p| p.remove(0..1));
    insert(&mut document, 0, 3, "\t다");
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    // 새로 친 탭은 그 문단에 있는 첫 탭처럼 적는다.
    let new = [9, 0, 0, 0, 32, 32, 32, 9];
    let expected = own(&[&hangul("가"), &tab(32), &hangul("나"), &new, &hangul("다"), &tab(0)]);
    assert_eq!(section_of(&saved), expected);
    assert!(report.lost.is_empty(), "{report:?}");

    // 문단을 나눠도 뒷문단의 탭은 자기 값을 갖는다.
    let mut document = opened.document.clone();
    let tail = Arc::make_mut(&mut paragraphs(&mut document)[0]).split_off(2);
    paragraphs(&mut document).push(Arc::new(tail));
    let (saved, _) = save(&opened, &document, &SettledLayout::default());
    let reopened = read(&saved).unwrap();
    let mut again = reopened.document.clone();
    edit(&mut again, 1, |p| p.remove(1..2));
    let (saved, _) = save(&reopened, &again, &SettledLayout::default());
    let bytes = section_of(&saved);
    let kept = units(&[&tab(32)[..], &tab(0)[..]].concat());
    assert!(bytes.windows(kept.len()).any(|part| part == kept));
}

#[test]
fn 옮기지_못하는_것은_잃었다고_말한다() {
    // 컨트롤 한가운데에서 바뀌는 글자 모양
    let head = Head {
        count: 11 | LAST,
        mask: 1 << 11,
        counts: [2, 0, 0],
        ..PLAIN
    };
    let own = [
        header(&head, &TAIL),
        text(&[&control(11, b"gso "), &hangul("가나"), &[13]]),
        shapes(&[[0, 0], [3, 1]]),
        control_header(b"gso ", &[]),
    ];
    let opened = open(&own);
    assert_eq!(paragraph(&opened.document, 0).shape_at(1), CharShapeId(1));
    let mut document = opened.document.clone();
    insert(&mut document, 0, 1, "a");
    let (_, report) = save(&opened, &document, &SettledLayout::default());
    assert!(report.lost[0].contains("글자 모양의 위치"), "{report:?}");

    // 다른 문서에서 온, 틀을 읽지 못한 표
    let other = open(&[first(), third()]);
    let mut document = opened.document.clone();
    let foreign = paragraph(&other.document, 1).inlines()[0].clone();
    edit(&mut document, 0, |p| p.insert_inline(0, foreign, None));
    let (_, report) = save(&opened, &document, &SettledLayout::default());
    let told = |lost: &String| lost.contains("원본이 없는 컨트롤");
    assert!(report.lost.iter().any(told), "{report:?}");
}

#[test]
fn 모르는_레코드가_든_문단이_합쳐지면_잃었다고_말한다() {
    let opened = open(&[first(), second(), third()]);
    let mut document = opened.document.clone();
    let gone = paragraphs(&mut document).remove(1);
    edit(&mut document, 0, |p| p.append(&gone));
    let (_, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(report.lost, ["모르는 레코드 500 1개"]);
}

#[test]
fn 건드리지_않은_구역은_압축된_바이트까지_그대로다() {
    let body = [first(), third()].concat();
    // 한글은 압축된 내용 뒤에 원본의 CRC32와 길이를 붙인다.
    let mut crc = flate2::Crc::new();
    crc.update(&body);
    let packed = [deflate(&body), words(&[crc.sum(), body.len() as u32])].concat();
    let opened = read(&package_with(1, doc_info(2), &[packed.clone(), packed.clone()])).unwrap();
    let mut document = opened.document.clone();
    insert(&mut document, 1, 0, "!");
    let (saved, _) = save(&opened, &document, &SettledLayout::default());
    assert_ne!(raw(&saved, "/BodyText/Section0"), packed);

    let mut document = opened.document.clone();
    insert(&mut document, 1, 1, "!");
    let own = [first(), third_with(LAST, "앞!")].concat();
    let (saved, _) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(raw(&saved, "/BodyText/Section1"), packed);
    assert_eq!(section_of(&saved), own);
    let mut crc = flate2::Crc::new();
    crc.update(&own);
    let written = raw(&saved, "/BodyText/Section0");
    assert!(written.ends_with(&words(&[crc.sum(), own.len() as u32])));
}

#[test]
fn 압축하지_않은_문서는_압축하지_않고_저장한다() {
    let opened = read(&package_with(0, doc_info(1), &[[first(), third()].concat()])).unwrap();
    let mut document = opened.document.clone();
    insert(&mut document, 1, 1, "!");
    let (saved, _) = save(&opened, &document, &SettledLayout::default());
    let expected = [first(), third_with(LAST, "앞!")].concat();
    assert_eq!(raw(&saved, "/BodyText/Section0"), expected);
}

#[test]
fn 긴_레코드도_읽고_쓴다() {
    let long = "가".repeat(3000);
    let opened = open(&[simple(&ended(&long))]);
    let mut document = opened.document.clone();
    insert(&mut document, 0, 3000, "나");
    let (saved, _) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(section_of(&saved), simple(&ended(&(long + "나"))));
}

#[test]
fn 돌려_쓰는_용지는_너비와_높이가_바뀐다() {
    let mut turned = PAGE;
    turned[9] = 1;
    let page = open(&[first_with(turned), third()]).document.sections[0].page;
    assert_eq!((page.width.0, page.height.0), (84186, 59528));
}

#[test]
fn 열_수_없는_파일은_이유를_말한다() {
    assert!(matches!(read(b"PK garbage"), Err(ReadError::NotHwp5)));
    let body = [deflate(&[first(), third()].concat())];
    let flagged = |flags| read(&package_with(flags, doc_info(1), &body));
    assert!(matches!(flagged(0b011), Err(ReadError::Encrypted)));
    let mut other = cfb::CompoundFile::create(Cursor::new(vec![])).unwrap();
    other.create_stream("/WordDocument").unwrap().write_all(b"x").unwrap();
    other.flush().unwrap();
    assert!(matches!(
        read(&other.into_inner().into_inner()),
        Err(ReadError::NotHwp5)
    ));
    let whole = package(&[first(), third()].concat());
    assert!(matches!(read(&whole[..700]), Err(ReadError::Damaged(_))));
}

#[test]
fn 구조가_어긋난_파일은_손상으로_알린다() {
    let damaged = |section: &[u8]| matches!(read(&package(section)), Err(ReadError::Damaged(_)));
    assert!(damaged(&[]), "문단이 없다");
    assert!(damaged(&first()[..first().len() - 1]), "레코드가 잘렸다");
    assert!(damaged(&control_header(b"secd", &[])), "문단으로 시작하지 않는다");
    assert!(
        damaged(&second_with(7, 1, &text(&[&ended("둘째 문단")]), &[])),
        "글자 수가 다르다"
    );
    assert!(
        damaged(&second_with(3, 1, &text(&[&[13, 13, 13]]), &[])),
        "가운데에 끝 표시가 있다"
    );
    assert!(
        damaged(&second_with(3, 1, &text(&[&[11, 0, 13]]), &[])),
        "컨트롤이 잘렸다"
    );
    let body = deflate(&[first(), third()].concat());
    let cut = package_with(1, doc_info(1), &[body[..body.len() / 2].to_vec()]);
    assert!(matches!(read(&cut), Err(ReadError::Damaged(_))), "압축이 잘렸다");
    let missing = package_with(1, doc_info(2), &[body]);
    assert!(matches!(read(&missing), Err(ReadError::Damaged(_))), "구역 하나가 없다");
}

#[test]
fn 구역을_비운_문서는_저장하지_않는다() {
    let body = deflate(&[first(), third()].concat());
    let opened = read(&package_with(1, doc_info(2), &[body.clone(), body])).unwrap();
    let write = |document: &Document| {
        write(
            document,
            &SettledLayout::default(),
            Some(&opened.source),
            Some(&opened.inventory),
        )
    };
    let mut empty = opened.document.clone();
    paragraphs(&mut empty).clear();
    assert!(matches!(write(&empty), Err(WriteError::EmptySection)));
}

/// 컨트롤이 수십만 개인 문단 하나를 읽는 데 길이의 제곱만큼 걸리면 이 시험은 끝나지 않는다.
#[test]
fn 컨트롤이_아주_많은_문단도_금방_읽는다() {
    let count = 400_000;
    let own = [&TAB_UNITS.repeat(count)[..], &[13]].concat();
    let opened = open(&[simple(&own)]);
    assert_eq!(paragraph(&opened.document, 0).inlines().len(), count);
}

#[test]
fn 터무니없이_많은_내용은_손상으로_알린다() {
    let bomb = deflate(&vec![0; 600 << 20]);
    let file = package_with(1, doc_info(1), &[bomb]);
    assert!(file.len() < 1 << 20);
    assert!(matches!(read(&file), Err(ReadError::Damaged(_))));
}

/// 파일의 아무 바이트나 바꿔도 패닉하지 않는다. 바꿀 자리는 정해진 순서로 고르므로 결과가 늘 같다.
#[test]
fn 망가진_파일을_읽고_써도_패닉하지_않는다() {
    let section = [first(), second(), marked(&ended("가나다"), 0, &[[1, 2, PEN]])].concat();
    let original = package_with(0, doc_info(1), &[section]);
    let mut seed = 1u64;
    let mut next = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize
    };
    let mut readable = 0;
    for _ in 0..4000 {
        let mut broken = original.clone();
        for _ in 0..1 + next() % 4 {
            let at = next() % broken.len();
            broken[at] = [0, 1, 0x7F, 0x80, 0xFF, next() as u8][next() % 6];
        }
        let Ok(opened) = read(&broken) else { continue };
        readable += 1;
        let mut document = opened.document.clone();
        for index in 0..document.sections[0].paragraphs.len() {
            insert(&mut document, index, 0, "가");
        }
        let _ = write(
            &document,
            &stored_lines(&opened),
            Some(&opened.source),
            Some(&opened.inventory),
        );
    }
    assert!(readable > 1000, "{readable}");
}

fn info_of(file: &[u8]) -> Vec<u8> {
    let mut bytes = vec![];
    let data = raw(file, "/DocInfo");
    flate2::read::DeflateDecoder::new(&data[..])
        .read_to_end(&mut bytes)
        .unwrap();
    bytes
}

/// 우리가 모르는 비트가 켜진 모양 하나와, 모양 표 사이에 낀 모르는 레코드가 있는 문서 정보
fn odd_doc_info() -> (Vec<Vec<u8>>, usize) {
    let mut properties = units(&[1]);
    properties.extend([0; 24]);
    let mut counts = [0u32; 18];
    (counts[1], counts[9], counts[13], counts[17]) = (1, 2, 1, 77);
    // 글자 모양의 17번 비트는 명세에 "Reserved"다. 레코드 끝에 모르는 두 바이트도 있다.
    let mut odd = char_shape([0; 7], 100, 0, 1000, 1 << 17 | 1, 0);
    odd.extend([0xAB, 0xCD]);
    let length = odd.len() as u32 - 4;
    odd[..4].copy_from_slice(&(21 | 1 << 10 | length << 20).to_le_bytes());
    let mut font = face("바탕");
    // 글꼴의 생김새 10바이트(6번 비트)
    font.extend([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    let length = font.len() as u32 - 4;
    font[..4].copy_from_slice(&(19 | 1 << 10 | length << 20).to_le_bytes());
    font[4] = 0x40;
    let parts = vec![
        record(16, 0, &properties),
        record(17, 0, &words(&counts)),
        font,
        odd,
        char_shape([0; 7], 90, 0, 1000, 0, 0),
        record(500, 1, b"unknown"),
        para_shape(1 << 7, [0; 5], Some([0, 160])),
        record(30, 0, b"after the tables"),
    ];
    (parts, 3)
}

fn open_with(info: &[Vec<u8>]) -> Opened {
    let first = [
        header(
            &Head {
                count: LAST | 2,
                ..PLAIN
            },
            &TAIL,
        ),
        text(&[&hangul("가"), &[13]]),
        shapes(&[[0, 0]]),
    ]
    .concat();
    read(&package_with(1, info.concat(), &[deflate(&first)])).unwrap()
}

#[test]
fn 고친_모양만_바뀌고_모르는_비트와_레코드는_남는다() {
    let (parts, odd) = odd_doc_info();
    let opened = open_with(&parts);
    let mut document = opened.document.clone();
    let shape = &mut Arc::make_mut(&mut document.styles).char_shapes[0];
    (shape.bold, shape.size) = (true, HwpUnit(1200));
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!((report.lost, report.rewritten), (vec![], vec!["모양 표".to_owned()]));
    // 진하게(1번 비트)와 크기만 다르다. 레코드의 자료는 머리 4바이트 뒤에 있고 크기는 42, 속성은 46부터다.
    let mut expected = parts.clone();
    expected[odd][4 + 42..4 + 46].copy_from_slice(&1200u32.to_le_bytes());
    expected[odd][4 + 46..4 + 50].copy_from_slice(&(1u32 << 17 | 3).to_le_bytes());
    assert_eq!(info_of(&saved), expected.concat());
    assert_eq!(read(&saved).unwrap().document.styles, document.styles);
}

#[test]
fn 늘어난_모양은_그_표의_끝에_놓이고_수가_고쳐진다() {
    let (parts, _) = odd_doc_info();
    let opened = open_with(&parts);
    let mut document = opened.document.clone();
    let styles = Arc::make_mut(&mut document.styles);
    let mut added = styles.char_shapes[1].clone();
    added.italic = true;
    styles.char_shapes.push(added);
    // 없던 표도 생긴다.
    let id = styles.border_fills.push(BorderFill {
        three_d: true,
        ..BorderFill::default()
    });
    styles.fonts.0[1].push(FontFace {
        name: "Arial".into(),
        ..FontFace::default()
    });
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!((id, report.lost), (1, vec![]));
    assert_eq!(read(&saved).unwrap().document.styles, document.styles);
    let info = info_of(&saved);
    let tags = |bytes: &[u8]| {
        let (mut at, mut out) = (0, vec![]);
        while at < bytes.len() {
            let word = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            out.push(word & 0x3FF);
            at += 4 + (word >> 20) as usize;
        }
        out
    };
    assert_eq!(tags(&info), [16, 17, 19, 19, 20, 21, 21, 21, 500, 25, 30]);
    let count = |at: usize| u32::from_le_bytes(info[34 + at * 4..][..4].try_into().unwrap());
    // 한글 글꼴 1개, 영문 글꼴 1개, 테두리 1개, 글자 모양 3개, 그대로인 문단 모양과 모르는 칸
    assert_eq!([1, 2, 8, 9, 13, 17].map(count), [1, 1, 1, 3, 1, 77]);
}

#[test]
fn 형식이_담지_못하는_모양은_잃었다고_말한다() {
    let opened = open_with(&odd_doc_info().0);
    let mut document = opened.document.clone();
    let styles = Arc::make_mut(&mut document.styles);
    styles.named.push(NamedStyle {
        next: StyleId(300),
        ..NamedStyle::default()
    });
    let (_, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(report.lost, ["바뀐 스타일"]);
}

#[test]
fn 글꼴의_생김새는_이름이_같을_때만_남는다() {
    let opened = open_with(&odd_doc_info().0);
    let details = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
    let keeps = |change: &dyn Fn(&mut FontFace)| {
        let mut document = opened.document.clone();
        change(&mut Arc::make_mut(&mut document.styles).fonts.0[0][0]);
        let (saved, _) = save(&opened, &document, &SettledLayout::default());
        assert_eq!(read(&saved).unwrap().document.styles, document.styles);
        info_of(&saved).windows(10).any(|bytes| bytes == details)
    };
    assert!(keeps(&|font| font.kind = FontKind::TrueType));
    assert!(!keeps(&|font| font.name = "돋움".into()));
}

/// 문단 하나의 레코드. `last`면 자기 목록의 마지막이다.
fn cell_paragraph(level: u32, body: &str, last: bool, inside: &[u8], control: &[u16]) -> Vec<u8> {
    let own = [control, &hangul(body), &[13]].concat();
    let count = own.len() as u32 | if last { LAST } else { 0 };
    let mask = if control.is_empty() { 0 } else { 1 << 11 };
    let mut head = words(&[count, mask]);
    head.extend([0, 0, 0, 0, 1, 0, 0, 0, 0, 0]);
    head.extend(TAIL);
    let mut out = [
        record(66, level, &head),
        record(67, level + 1, &units(&own)),
        record(68, level + 1, &words(&[0, 0])),
    ]
    .concat();
    out.extend(inside);
    out
}

/// 캡션과 두 칸이 있고, 둘째 칸 안에 글상자가 있는 표
fn nested(first: &[Vec<u8>], deep: &str) -> Vec<u8> {
    let list = |level: u32, count: u16| record(72, level, &[&count.to_le_bytes()[..], &[9, 9, 7, 7]].concat());
    let shape = [
        record(71, 3, b" osg"),
        record(76, 4, &[1; 6]),
        list(5, 1),
        cell_paragraph(5, deep, true, &[], &[]),
    ]
    .concat();
    let table = [
        record(71, 1, b" lbt"),
        list(2, 1),
        cell_paragraph(2, "캡션", true, &[], &[]),
        record(77, 2, &[0; 8]),
        list(2, first.len() as u16),
        first.concat(),
        list(2, 1),
        cell_paragraph(2, "", true, &shape, &control(11, b"gso ")),
    ]
    .concat();
    cell_paragraph(0, "뒤", true, &table, &control(11, b"tbl "))
}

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
fn 컨트롤_안의_글을_읽고_고친_문단의_레코드만_바꾼다() {
    let cell = |text: &str, last| cell_paragraph(2, text, last, &[], &[]);
    let original = nested(&[cell("하나", false), cell("둘", true)], "깊은 글");
    let opened = open(std::slice::from_ref(&original));
    let texts: Vec<_> = opened.document.every_paragraph().map(|(_, p)| p.plain_text()).collect();
    assert_eq!(texts, ["뒤", "하나", "둘", "", "깊은 글", "캡션"]);

    let after = |trail: &[(usize, usize, usize)], change: &mut dyn FnMut(&mut Vec<Arc<Paragraph>>, usize)| {
        let mut document = opened.document.clone();
        edit(&mut document, 0, |p| inside(p, trail, change));
        let (saved, report) = save(&opened, &document, &SettledLayout::default());
        assert_eq!(report.lost, Vec::<String>::new());
        section_of(&saved)
    };
    let mut insert = |own: &mut Vec<Arc<Paragraph>>, at: usize| {
        Arc::make_mut(&mut own[at]).insert_text(0, "!", None);
    };
    let both = [cell("하나", false), cell("!둘", true)];
    assert_eq!(after(&[(0, 0, 1)], &mut insert), nested(&both, "깊은 글"));
    let both = [cell("하나", false), cell("둘", true)];
    assert_eq!(after(&[(0, 1, 0), (0, 0, 0)], &mut insert), nested(&both, "!깊은 글"));
    // 마지막 문단을 지우면 목록 머리의 문단 수와 끝 표시가 따라간다.
    let removed = after(&[(0, 0, 1)], &mut |own, at| drop(own.remove(at)));
    assert_eq!(removed, nested(&[cell("하나", true)], "깊은 글"));
}

/// 표 하나가 깨졌다고 문서를 못 열지 않는다. 그 표는 속을 모르는 것으로 두고 원본대로 저장한다.
#[test]
fn 안의_글이_깨진_컨트롤은_속을_모르는_것으로_둔다() {
    let mut broken = cell_paragraph(2, "하나", true, &[], &[]);
    // 글자 수를 틀리게 적는다.
    broken[4] = 99;
    let original = nested(&[broken], "깊은 글");
    let opened = open(std::slice::from_ref(&original));
    assert_eq!(opened.document.every_paragraph().count(), 1);
    let mut document = opened.document.clone();
    edit(&mut document, 0, |p| {
        p.insert_text(p.len(), "!", None);
    });
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!((report.lost, report.removed), (vec![], vec![]));
    let table = |bytes: &[u8]| {
        let at = bytes.windows(4).rposition(|own| own == b" lbt").unwrap();
        bytes[at..].to_vec()
    };
    assert_eq!(table(&section_of(&saved)), table(&original));
}

/// 표 안에 있던 문단을 본문으로 옮기면 레코드의 수준이 달라진다.
#[test]
fn 다른_깊이로_옮긴_문단은_수준을_바꿔_적는다() {
    let cell = |text: &str, last| cell_paragraph(2, text, last, &[], &[]);
    let opened = open(&[nested(&[cell("하나", true)], "깊은 글")]);
    let mut document = opened.document.clone();
    let (_, moved) = opened.document.every_paragraph().nth(1).unwrap();
    let moved = moved.clone();
    paragraphs(&mut document).insert(0, moved);
    let (saved, _) = save(&opened, &document, &SettledLayout::default());
    let expected = [
        cell_paragraph(0, "하나", false, &[], &[]),
        nested(&[cell("하나", true)], "깊은 글"),
    ]
    .concat();
    assert_eq!(section_of(&saved), expected);
}

/// 칸 안에 표가 또 있으면 그 표의 레코드도 바깥 칸들보다 뒤에 있다. 바깥 칸을 캡션으로 잘못 알면 칸의 순번이 틀어진다.
#[test]
fn 칸_안의_표가_바깥_칸을_캡션으로_만들지_않는다() {
    let list = |level: u32| record(72, level, &[1, 0, 9, 9, 7, 7]);
    let table = |level: u32, cells: &[Vec<u8>]| {
        let mut out = [record(71, level, b" lbt"), record(77, level + 1, &[0; 8])].concat();
        cells
            .iter()
            .for_each(|cell| out.extend([list(level + 1), cell.clone()].concat()));
        out
    };
    let deep = table(3, &[cell_paragraph(4, "안", true, &[], &[])]);
    let outer = table(
        1,
        &[
            cell_paragraph(2, "처음", true, &[], &[]),
            cell_paragraph(2, "", true, &deep, &control(11, b"tbl ")),
        ],
    );
    let opened = open(&[cell_paragraph(0, "뒤", true, &outer, &control(11, b"tbl "))]);
    let Inline::Control(table) = &paragraph(&opened.document, 0).inlines()[0] else {
        panic!()
    };
    let cells: Vec<_> = table
        .lists
        .iter()
        .map(|list| (list.role, list.paragraphs[0].plain_text()))
        .collect();
    assert_eq!(
        cells,
        [(ListRole::Cell, "처음".to_owned()), (ListRole::Cell, String::new())]
    );
}

fn deep_tables(depth: u32) -> Vec<u8> {
    fn inside(level: u32, left: u32) -> Vec<u8> {
        if left == 0 {
            return cell_paragraph(level, "바닥", true, &[], &[]);
        }
        let table = [
            record(71, level + 1, b" lbt"),
            record(77, level + 2, &[0; 8]),
            record(72, level + 2, &[1, 0, 0, 0, 0, 0]),
            inside(level + 2, left - 1),
        ]
        .concat();
        cell_paragraph(level, "", true, &table, &control(11, b"tbl "))
    }
    inside(0, depth)
}

/// 수백 겹의 표가 든 파일이 스택을 넘쳤다. 한도보다 깊은 것은 속을 모르는 것으로 두고 원본대로 저장한다.
#[test]
fn 너무_깊은_표가_스택을_넘치게_하지_않는다() {
    let small_stack = std::thread::Builder::new().stack_size(512 << 10);
    let run = small_stack.spawn(|| {
        let opened = open(&[deep_tables(400)]);
        assert_eq!(opened.document.every_paragraph().count(), 51);
        let (saved, report) = save(&opened, &opened.document, &SettledLayout::default());
        assert_eq!((section_of(&saved), report.lost), (deep_tables(400), vec![]));
    });
    run.unwrap().join().unwrap();
}

#[test]
fn 한도보다_깊이_넣은_문서는_저장하지_않는다() {
    let opened = open(&[deep_tables(30)]);
    let mut document = opened.document.clone();
    let whole = opened.document.sections[0].paragraphs[0].clone();
    edit(&mut document, 0, |p| {
        inside(p, &[(0, 0, 0); 30], &mut |own, _| own.push(whole.clone()))
    });
    let result = write(
        &document,
        &SettledLayout::default(),
        Some(&opened.source),
        Some(&opened.inventory),
    );
    assert!(matches!(result, Err(WriteError::TooDeep)));
}

#[test]
fn 칸의_글을_모두_비우면_잃었다고_말한다() {
    let cell = cell_paragraph(2, "하나", true, &[], &[]);
    let opened = open(&[nested(&[cell], "깊은 글")]);
    let mut document = opened.document.clone();
    edit(&mut document, 0, |p| inside(p, &[(0, 0, 0)], &mut |own, _| own.clear()));
    let (_, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(report.lost, ["구역 1 문단 1: 1번째 글을 비운 것"]);
}

/// 형광펜 가운데서 문단을 나누고 그 사이에 고치지 않은 문단을 두면, 사이의 문단은 원본을 복사하느라 형광펜을 잃었다.
#[test]
fn 영역이_지나가는_고치지_않은_문단에도_영역을_적는다() {
    let highlighted = marked(&ended("가나다라"), 0, &[[1, 3, PEN]]);
    let opened = open(&[highlighted, simple(&ended("사이"))]);
    let mut document = opened.document.clone();
    let own = paragraphs(&mut document);
    // 시작 표시가 한 자리를 차지한다: 가, 시작, 나 | 다, 끝, 라
    let tail = Arc::make_mut(&mut own[0]).split_off(3);
    own.push(Arc::new(tail));
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(report.lost, Vec::<String>::new());
    let again = read(&saved).unwrap().document;
    let marks = |index: usize| {
        paragraph(&again, index)
            .controls()
            .filter(|(_, c)| c.kind == ControlKind::Mark)
            .count()
    };
    assert_eq!([marks(0), marks(1), marks(2)], [2, 2, 2]);
}

/// `hwpx`의 같은 시험과 같은 표다. 자리는 명세의 표 75와 80이고, 목록 머리의 위쪽 비트와 영역의 순서는 두 형식으로 저장한 문서에서 확인한 것이다.
#[test]
fn 표의_틀을_읽는다() {
    let shorts = |values: &[u16]| units(values);
    let header = |list: u32, own: u16, cell: &[u8]| {
        let mut data = shorts(&[1]);
        data.extend(words(&[list]));
        data.extend(shorts(&[own]));
        data.extend(cell);
        record(72, 2, &data)
    };
    let cell = |at: [u16; 4], size: [u32; 2], padding: [u16; 4], border: u16| {
        [shorts(&at), words(&size), shorts(&padding), shorts(&[border])].concat()
    };
    let frame = [
        words(&[1 | 1 << 2 | 1 << 3]),
        shorts(&[3, 3, 7, 5, 6, 7, 8]),
        // 줄마다의 칸 수, 테두리, 영역 하나
        shorts(&[2, 0, 0, 2, 1]),
        shorts(&[1, 0, 2, 1, 9]),
    ]
    .concat();
    let empty = || cell_paragraph(2, "", true, &[], &[]);
    let table = [
        record(71, 1, b" lbt"),
        record(77, 2, &frame),
        header(
            2 << 16 | 1 << 19 | 2 << 21,
            0b1111,
            &cell([0, 0, 2, 3], [1000, 2000], [1, 2, 3, 4], 4),
        ),
        empty(),
        header(1 << 21, 0, &cell([2, 0, 1, 1], [500, 600], [0; 4], 0)),
        empty(),
    ]
    .concat();
    let opened = open(&[cell_paragraph(0, "뒤", true, &table, &control(11, b"tbl "))]);
    let (_, control) = paragraph(&opened.document, 0).controls().next().unwrap();
    assert_eq!(control.table.as_deref(), Some(&expected_table()));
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

/// 양쪽·짝수·홀수 쪽의 바탕쪽은 구역 정의 아래에, 마지막 쪽과 임의 쪽의 것은 메모와 함께 구역의 맨 끝에 있다.
#[test]
fn 바탕쪽을_읽고_고친다() {
    let list = |level: u32, length: usize, body: &str| {
        let mut head = vec![0; length];
        head[0] = 1;
        [record(72, level, &head), cell_paragraph(level, body, true, &[], &[])].concat()
    };
    let content = |even: &str, last: &str| {
        // 구역 정의의 30비트는 짝수 쪽의 바탕쪽이 있다는 표시다.
        let mut definition = b"dces".to_vec();
        definition.extend(words(&[1 << 30]));
        let settings = [record(71, 1, &definition), list(2, 34, even)].concat();
        let first = cell_paragraph(0, "본문", false, &settings, &control(2, b"secd"));
        let memo = [record(93, 1, &[0; 4]), list(1, 16, "메모")].concat();
        // 마지막 쪽의 바탕쪽에는 글상자가 있고 그 안에도 글이 있다.
        let shape = [record(71, 2, b" osg"), record(76, 3, &[1; 6]), list(4, 6, last)].concat();
        // 3은 마지막 쪽이고, 앞의 바탕쪽과 겹쳐 놓는다.
        let mut head = vec![0; 34];
        (head[0], head[18], head[22]) = (1, 3, 1);
        let boxed = cell_paragraph(1, "틀", true, &shape, &control(11, b"gso "));
        let tail = [record(72, 1, &head), boxed].concat();
        [first, cell_paragraph(0, "끝", true, &[], &[]), memo, tail].concat()
    };
    let opened = open(&[content("짝수 쪽", "마지막 쪽")]);
    let texts: Vec<_> = opened.document.every_paragraph().map(|(_, p)| p.plain_text()).collect();
    assert_eq!(texts, ["본문", "짝수 쪽", "틀", "마지막 쪽", "끝"]);
    // 바탕쪽은 모델에 있어 다른 형식으로도 옮긴다. 가리키는 필드가 없는 메모는 본문에 자리가 없어 잃는다고 말해야 한다.
    let left: Vec<String> = opened.inventory.left_behind().collect();
    assert_eq!(left, ["필드가 없는 메모 1개"]);
    let (_, settings) = paragraph(&opened.document, 0).controls().next().unwrap();
    let roles: Vec<ListRole> = settings.lists.iter().map(|list| list.role).collect();
    assert_eq!(roles, [ListRole::MasterPage; 2]);
    let even = MasterPage {
        pages: MasterPages::Even,
        ..MasterPage::default()
    };
    let last = MasterPage {
        pages: MasterPages::Last,
        overlaps: true,
        in_front: false,
    };
    assert_eq!(settings.setting, Some(Setting::MasterPages(vec![even, last])));

    let mut document = opened.document.clone();
    edit(&mut document, 0, |p| {
        for trail in [&[(0, 0, 0)][..], &[(0, 1, 0), (0, 0, 0)]] {
            inside(p, trail, &mut |own, at| {
                Arc::make_mut(&mut own[at]).insert_text(0, "!", None);
            });
        }
    });
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(report.lost, Vec::<String>::new());
    assert_eq!(section_of(&saved), content("!짝수 쪽", "!마지막 쪽"));
}

/// 채우기는 그림의 번호가 아니라 목록의 차례를 가리키고, 스트림의 이름은 레코드에 적힌 번호로 짓는다(명세 표 17~19).
#[test]
fn 그림을_목록의_차례로_찾는다() {
    let text = |text: &str| [units(&[text.encode_utf16().count() as u16]), units(&hangul(text))].concat();
    let embedded = |attributes: u16, id: u16, extension: &str| {
        record(18, 1, &[units(&[attributes, id]), text(extension)].concat())
    };
    let info = [
        doc_info(1),
        // 파일을 따름, 압축 안 함, 밖의 파일, OLE 저장소, 스트림이 없는 것
        embedded(1, 3, "png"),
        embedded(1 | 2 << 4, 1, "JPG"),
        record(18, 1, &[units(&[0]), text("C:\\a\\밖.bmp"), text("a\\밖.bmp")].concat()),
        embedded(2, 2, "OLE"),
        embedded(1, 9, "gif"),
    ];
    let file = package_with(1, info.concat(), &[deflate(&simple(&ended("글")))]);
    let mut file = cfb::CompoundFile::open(Cursor::new(file)).unwrap();
    file.create_storage("/BinData").unwrap();
    for (name, bytes) in [
        ("BIN0003.png", deflate(b"one")),
        ("BIN0001.jpg", b"two".to_vec()),
        ("BIN0002.OLE", deflate(b"four")),
    ] {
        let mut stream = file.create_stream(format!("/BinData/{name}")).unwrap();
        stream.write_all(&bytes).unwrap();
    }
    file.flush().unwrap();
    let opened = read(&file.into_inner().into_inner()).unwrap();
    let seen: Vec<_> = opened.document.resources.as_slice().iter().collect();
    let content = |at: usize| match &seen[at].data {
        ResourceData::Stored(token) => opened.source.resource(*token).unwrap(),
        other => panic!("{other:?}"),
    };
    assert_eq!([content(0), content(1), content(3)], [&b"one"[..], b"two", b"four"]);
    assert_eq!(seen[2].data, ResourceData::Linked("a\\밖.bmp".into()));
    assert_eq!(seen[4].data, ResourceData::Missing);
    let extensions: Vec<&str> = seen.iter().map(|own| &own.extension[..]).collect();
    assert_eq!(extensions, ["png", "jpg", "bmp", "ole", "gif"]);
}

/// 지운 글이 미리보기에 남으면 파일을 받은 사람이 읽을 수 있다. 본문이 그대로면 원본의 것을 둔다.
#[test]
fn 본문을_고치면_미리보기_글도_새로_적는다() {
    let opened = open(&[simple(&ended("비밀 계획")), simple(&ended("남는 글"))]);
    let mut document = opened.document.clone();
    edit(&mut document, 0, |p| p.remove(0..3));
    let preview = |document: &Document| {
        let (saved, _) = save(&opened, document, &SettledLayout::default());
        raw(&saved, "/PrvText")
    };
    let text: Vec<u16> = "계획\r\n남는 글\r\n".encode_utf16().collect();
    assert_eq!(preview(&document), units(&text));
    assert_eq!(preview(&opened.document), "미리보기".as_bytes());
}

/// 속성 모음 하나: 머리 48바이트, 길이와 개수, (번호, 자리)들, 값들. 한글이 저장한 684개 파일이 모두 이 꼴이다.
fn property_set(properties: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let format = [
        0x60, 0xB6, 0xA2, 0x9F, 0x61, 0x10, 0xD4, 0x11, 0xB4, 0xC6, 0, 0x60, 0x97, 0xC0, 0x9D, 0x8C,
    ];
    let mut out = [
        &[0xFE, 0xFF, 0, 0, 1, 2, 3, 4][..],
        &[5; 16],
        &words(&[1]),
        &format,
        &words(&[48]),
    ]
    .concat();
    let mut at = 8 + 8 * properties.len() as u32;
    let (mut table, mut values) = (vec![], vec![]);
    for (id, value) in properties {
        table.extend(words(&[*id, at]));
        values.extend(value);
        at += value.len() as u32;
    }
    out.extend([words(&[at, properties.len() as u32]), table, values].concat());
    out
}

fn property_text(text: &str) -> Vec<u8> {
    let own = [hangul(text), vec![0]].concat();
    let mut data = [words(&[0x1F, own.len() as u32]), units(&own)].concat();
    data.resize(data.len().next_multiple_of(4), 0);
    data
}

#[test]
fn 문서_정보를_읽고_바뀐_것만_새로_적는다() {
    // 2026-12-24T13:40:59.5Z. 1601년부터의 100나노초이고, 초보다 작은 값은 고치지 않는 한 남는다.
    let time = [words(&[0x40]), 134_425_932_595_000_000_i64.to_le_bytes().to_vec()].concat();
    let unknown = [words(&[0x3]), words(&[77])].concat();
    let set = |title: &str, author: &str| {
        property_set(&[
            (2, property_text(title)),
            (3, property_text("")),
            (4, property_text(author)),
            (20, property_text("2026년 12월 24일")),
            (5, property_text("하나, 둘")),
            (6, property_text("첫 줄\r\n둘째 줄")),
            (8, property_text("마지막")),
            (12, time.clone()),
            (13, [words(&[0x40]), vec![0; 8]].concat()),
            (14, unknown.clone()),
        ])
    };
    let mut file = cfb::CompoundFile::open(Cursor::new(package(&simple(&ended("글"))))).unwrap();
    let name = "/\u{5}HwpSummaryInformation";
    file.create_stream(name)
        .unwrap()
        .write_all(&set("제목", "성진"))
        .unwrap();
    file.flush().unwrap();
    let opened = read(&file.into_inner().into_inner()).unwrap();
    let expected = Information {
        title: "제목".into(),
        author: "성진".into(),
        date: "2026년 12월 24일".into(),
        keywords: "하나, 둘".into(),
        comments: "첫 줄\n둘째 줄".into(),
        last_saved_by: "마지막".into(),
        created: Some(Timestamp(1_798_119_659)),
        ..Information::default()
    };
    assert_eq!(*opened.document.information, expected);

    let mut document = opened.document.clone();
    Arc::make_mut(&mut document.information).title = "더 긴 새 제목".into();
    Arc::make_mut(&mut document.information).author = String::new();
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!((raw(&saved, name), report.lost), (set("더 긴 새 제목", ""), vec![]));
    assert_eq!(read(&saved).unwrap().document.information, document.information);
}

// 아래 세 값은 우리 코드가 아니라 파이썬 `cryptography`로 만들었다. 암호는 `abc123`이고, 앞의 둘은 한글 2024가 저장한 문서와 같은 꼴이다: 문서 속성 앞의 뜻 없는 256바이트, 내용 뒤의 CRC32와 길이, 암호문 뒤의 표시와 CRC32.
const LOCKED_INFO: &str = "192f7ff5dd90662f979bc3de66a3e8f52e518990a78cf269ea66f573402cbd995c3bc1a54f92c50529da8b7d7fce4528c835bf933cff8adbe025ea5e76353d4598bd676a1b375de76e193faaf513895192a9b721f50007de01878771c003e645185ad3dec9867affa96803a78eb03c765323948cd3bbcd595558eb9d170cd0e5b9d502413aef30de9e5fddfa9c234e038d620843e27c60270f6c9f023401348d4ad6845ae286ef4653f699c87a5f9a0a43a7d7af8317f945d98c5690fed9202c7c626ce189dff93bd0ffacb146cb112d522dc03f1235a8ce3aa3ebd3f774fe413d57ef5a92e1be92275d4d32006494d77401883d607af89dcbf71d75d917580f0b4fc5ebcfef0e964450221d56b78f1e8ac4fa426142eb44fd61a6b1b86104389d53526ea8ba0886c18be0ced25890576dcffff79191e671c33409bef2db014146a03883b6679f83774fa1757144cc5282d55349662c15f91268d1272e8c5072256ac13a83d3312820b36621bd7ae127325b5b8728561ea2637b48e63e9d1bfa884b7ecba08acd7205730f49197f0bb97bc6ca3c972e2bc3223a2ff72e03541afe7b81da43a3833512b5872cf83e8b73455fa54d2f96f21acb9cc2cc4efb381873a1b4ee753c187b97de7c2e9051c2ba15fe21c4b5c281f9e11f48b8caa4055a38a4ce596400e260";
const LOCKED_SECTION: &str = "58280946650dc01d75d00bc692328b45793ef680a06515c18d85b5ee385a5d13585815decf370f08a4cdf0d960053dabcbbfc435baec84c3a64810c2e37f035c882bf74c29745fa9f5453f2f296f17d938a4ce59bfea67cf";
/// 인쇄만 막은 배포용 문서의 본문. 명세 「배포용 문서」 2절대로 해시를 숨겼다.
const DISTRIBUTED_SECTION: &str = "1c0000107356341225252514216021182157668fcbb482b082c4822b1c5f1cd998ae98af98ab98a198a198ae98d0e2d7e2a37a4e7a497a4c7a42135213256b2a6b296b5e6b2f6b85b1f0b182b1f3b166276627112717271027142725272727f0f0f0f024242424242424249b9b9b9b9b9b9b9b9b9b9b18b4b4b4b4b4bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb5b5b5bcececececef0f0f0f0f0f0f0f0f0f0f0f0f0f0f05c5c5c5c5c5c5c5c5c5c5c5c5c5c7c7c7c7c7c7c7c7c40404040404040404040404d4d4d4d4d4d4d4d4d4d4d4d4de7e7e1e1e1e1e1e1e1575757570606060606060606060606067070707070707070707070707070703e3e7272727272686868689d23430785451168f4c9f8d02f46f37f3f07e82a79709593ba24c4b2072b5955e9f27c6072405d83df320ea4a54256d7";

fn from_hex(text: &str) -> Vec<u8> {
    let digit = |at: usize| u8::from_str_radix(&text[at..at + 2], 16).unwrap();
    (0..text.len()).step_by(2).map(digit).collect()
}

fn password(text: &str) -> Password {
    Password::new(text)
}

/// 스트림을 바이트 그대로 넣은 파일
fn file_of(flags: u32, method: u8, streams: &[(&str, &[u8])]) -> Vec<u8> {
    let mut header = b"HWP Document File".to_vec();
    header.resize(32, 0);
    header.extend(words(&[0x0501_0503, flags]));
    header.resize(44, 0);
    header.push(method);
    header.resize(256, 0);
    let mut file = cfb::CompoundFile::create(Cursor::new(vec![])).unwrap();
    for folder in ["/BodyText", "/ViewText", "/BinData"] {
        file.create_storage(folder).unwrap();
    }
    for (name, bytes) in [("/FileHeader", &header[..])].iter().chain(streams) {
        file.create_stream(name).unwrap().write_all(bytes).unwrap();
    }
    file.flush().unwrap();
    file.into_inner().into_inner()
}

fn locked_file() -> Vec<u8> {
    let (info, section) = (from_hex(LOCKED_INFO), from_hex(LOCKED_SECTION));
    file_of(0b011, 4, &[("/DocInfo", &info), ("/BodyText/Section0", &section)])
}

fn body(document: &Document) -> String {
    paragraph(document, 0).plain_text()
}

#[test]
fn 암호_문서를_열고_고쳐도_암호가_걸려_있다() {
    let file = locked_file();
    assert!(matches!(read(&file), Err(ReadError::Encrypted)));
    assert!(matches!(
        read_with(&file, Some(&password("abc124"))),
        Err(ReadError::WrongPassword)
    ));
    let opened = read_with(&file, Some(&password("abc123"))).unwrap();
    assert_eq!(body(&opened.document), "비밀 글");
    assert_eq!(opened.document.protection, Protection::Password(password("abc123")));
    assert_eq!(save(&opened, &opened.document, &SettledLayout::default()).0, file);

    let mut document = opened.document.clone();
    insert(&mut document, 0, 0, "더 ");
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(report.lost, Vec::<String>::new());
    assert!(matches!(read(&saved), Err(ReadError::Encrypted)));
    assert_eq!(
        raw(&saved, "/DocInfo"),
        from_hex(LOCKED_INFO),
        "고치지 않은 스트림은 그대로다"
    );
    let again = read_with(&saved, Some(&password("abc123"))).unwrap();
    assert_eq!(body(&again.document), "더 비밀 글");
}

#[test]
fn 모르는_암호_방식은_번호를_말한다() {
    let file = file_of(0b011, 2, &[("/DocInfo", &[0; 64])]);
    let error = read_with(&file, Some(&password("abc123"))).unwrap_err();
    assert!(
        matches!(&error, ReadError::UnknownEncryption(method) if method.contains('2')),
        "{error}"
    );
}

/// 암호를 건 파일은 스트림만 잠기는 것이 아니라 어느 바이트에도 옛 내용이 남지 않는다. 옛 파일 위에 덮어쓰면 지운 스트림과 줄어든 스트림의 자리가 읽히는 채로 남는다.
#[test]
fn 암호를_건_파일의_빈_자리에도_옛_내용이_없다() {
    let section = simple(&ended("비밀 글"));
    let picture: Vec<u8> = b"0123456789 picture ".repeat(500);
    let preview: Vec<u8> = b"first page image ".repeat(500);
    let text = units(&hangul("미리 보이는 글"));
    let info = doc_info(1);
    let streams: [(&str, &[u8]); 5] = [
        ("/DocInfo", &info),
        ("/BodyText/Section0", &section),
        ("/BinData/BIN0001.png", &picture),
        ("/PrvImage", &preview),
        ("/PrvText", &text),
    ];
    let opened = read(&file_of(0, 4, &streams)).unwrap();
    let document = Document {
        protection: Protection::Password(password("one")),
        ..opened.document.clone()
    };
    let (locked, _) = save(&opened, &document, &SettledLayout::default());
    let secret = units(&hangul("비밀 글"));
    for part in [&picture[..19], &preview[..17], &text, &secret] {
        assert!(!locked.windows(part.len()).any(|bytes| bytes == part), "{part:?}");
    }
    // 섹터의 크기가 다른 판의 복합 파일은 한글이 쓰지 않는다.
    assert_eq!(locked[26..28], [3, 0]);
}

/// 암호 `one`으로 잠긴 스트림을 우리 코드 없이 푼다. 한 비트씩 되먹이는 AES-128이고 열쇠는 앞 글자와 짝지은 SHA-1이다.
fn unlock_one(data: &[u8]) -> Vec<u8> {
    use aes::cipher::{Array, BlockCipherEncrypt, KeyInit};
    use sha1::Digest;
    let mixed = [
        0xECu8.rotate_left(1),
        b'o',
        b'o'.rotate_left(1),
        b'n',
        b'n'.rotate_left(1),
        b'e',
    ];
    let hash = sha1::Sha1::digest(mixed);
    let key = aes::Aes128::new(&Array::try_from(&hash[..16]).unwrap());
    let mut register = 0u128;
    let mut plain = vec![];
    for byte in data {
        let mut out = 0;
        for bit in (0..8).rev() {
            let mut block = Array(register.to_be_bytes());
            key.encrypt_block(&mut block);
            let own = byte >> bit & 1;
            out = out << 1 | (own ^ block[0] >> 7);
            register = register << 1 | u128::from(own);
        }
        plain.push(out);
    }
    plain
}

/// 한컴은 암호 문서의 문서 속성 앞 256바이트를 언제나 건너뛴다. 그 바이트가 없는 파일은 암호를 받아들이고도 빈 문서로 연다. 한글이 저장한 문서에 있는 것은 난수뿐이다.
#[test]
fn 암호를_걸면_문서_속성_앞에_난수를_둔다() {
    let opened = open(&[simple(&ended("글"))]);
    let locked = || {
        let document = Document {
            protection: Protection::Password(password("one")),
            ..opened.document.clone()
        };
        let (locked, _) = save(&opened, &document, &SettledLayout::default());
        let plain = unlock_one(&raw(&locked, "/DocInfo"));
        let mut info = vec![];
        flate2::read::DeflateDecoder::new(&plain[..])
            .read_to_end(&mut info)
            .unwrap();
        info
    };
    let (info, again) = (locked(), locked());
    let original = doc_info(1);
    assert_eq!(info[..4], ((282u32 << 20) | 16).to_le_bytes());
    assert_eq!(info[260..], original[4..], "난수 뒤는 그대로다");
    assert_ne!(info[4..260], again[4..260], "저장할 때마다 다르다");
}

/// 압축하는 파일에도 압축하지 않은 스트림이 있다. 다른 프로그램이 넣은 것과, 압축했다고 잘못 적힌 그림이다.
#[test]
fn 뜻을_모르는_스트림도_잠그고_풀면_그대로다() {
    let mut file = cfb::CompoundFile::open(Cursor::new(package(&simple(&ended("글"))))).unwrap();
    let foreign = b"not compressed".repeat(3);
    file.create_storage("/ViewText").unwrap();
    for name in ["/OtherProgram", "/ViewText/Section0"] {
        file.create_stream(name).unwrap().write_all(&foreign).unwrap();
    }
    file.flush().unwrap();
    let opened = read(&file.into_inner().into_inner()).unwrap();
    let with = |opened: &Opened, protection: Protection| {
        let document = Document {
            protection,
            ..opened.document.clone()
        };
        save(opened, &document, &SettledLayout::default()).0
    };
    let locked = with(&opened, Protection::Password(password("one")));
    assert_ne!(raw(&locked, "/OtherProgram"), foreign);
    let plain = with(&read_with(&locked, Some(&password("one"))).unwrap(), Protection::None);
    assert_eq!(raw(&plain, "/OtherProgram"), foreign);
    assert_eq!(raw(&plain, "/ViewText/Section0"), foreign);
}

/// 암호가 맞는데 내용이 깨졌으면 암호를 다시 묻지 않고 깨졌다고 말한다.
#[test]
fn 깨진_암호_문서는_암호가_틀렸다고_하지_않는다() {
    let opened = open(&[simple(&ended("글"))]);
    let document = Document {
        protection: Protection::Password(password("abc123")),
        ..opened.document.clone()
    };
    let (locked, _) = save(&opened, &document, &SettledLayout::default());
    let mut file = cfb::CompoundFile::open(Cursor::new(locked)).unwrap();
    file.create_stream("/DocInfo").unwrap().write_all(&[1; 5]).unwrap();
    file.flush().unwrap();
    let error = read_with(&file.into_inner().into_inner(), Some(&password("abc123"))).unwrap_err();
    assert!(matches!(error, ReadError::Damaged(_)), "{error}");
}

/// 암호를 걸면 미리보기까지 읽히지 않아야 하고, 풀면 암호를 모르는 프로그램도 읽는 보통 문서가 된다.
#[test]
fn 암호를_걸고_바꾸고_푼다() {
    let opened = open(&[simple(&ended("비밀 글"))]);
    let with = |opened: &Opened, protection: Protection| {
        let document = Document {
            protection,
            ..opened.document.clone()
        };
        let (saved, report) = save(opened, &document, &SettledLayout::default());
        assert_eq!(report.lost, Vec::<String>::new());
        saved
    };
    let locked = with(&opened, Protection::Password(password("one")));
    let names = |file: &[u8]| {
        let file = cfb::CompoundFile::open(Cursor::new(file.to_vec())).unwrap();
        let streams = file.walk().filter(cfb::Entry::is_stream);
        streams
            .map(|entry| entry.path().display().to_string())
            .collect::<Vec<_>>()
    };
    assert!(!names(&locked).contains(&"/PrvText".to_owned()));
    let readable = units(&hangul("비밀"));
    assert!(!locked.windows(readable.len()).any(|bytes| bytes == readable));

    let opened = read_with(&locked, Some(&password("one"))).unwrap();
    let changed = with(&opened, Protection::Password(password("two")));
    assert!(matches!(
        read_with(&changed, Some(&password("one"))),
        Err(ReadError::WrongPassword)
    ));
    let opened = read_with(&changed, Some(&password("two"))).unwrap();
    let plain = with(&opened, Protection::None);
    assert_eq!(section_of(&plain), simple(&ended("비밀 글")));
    assert_eq!(
        raw(&plain, "/PrvText"),
        units(&[hangul("비밀 글"), vec![13, 10]].concat())
    );

    // 한글 2024의 문서를 풀 때는 문서 속성 앞의 뜻 없는 바이트도 뺀다.
    let hancom = read_with(&locked_file(), Some(&password("abc123"))).unwrap();
    let plain = with(&hancom, Protection::None);
    let mut info = vec![];
    let packed = raw(&plain, "/DocInfo");
    flate2::read::DeflateDecoder::new(&packed[..])
        .read_to_end(&mut info)
        .unwrap();
    assert_eq!(info, doc_info(1));

    // 암호를 풀면서 모양 표도 함께 고친 저장에서도 그 바이트가 되살아나지 않는다.
    let mut document = hancom.document.clone();
    document.protection = Protection::None;
    let mut shape = document.styles.char_shapes[0].clone();
    shape.size = HwpUnit(4321);
    Arc::make_mut(&mut document.styles).char_shapes.push(shape);
    let (plain, _) = save(&hancom, &document, &SettledLayout::default());
    let mut info = vec![];
    let packed = raw(&plain, "/DocInfo");
    flate2::read::DeflateDecoder::new(&packed[..])
        .read_to_end(&mut info)
        .unwrap();
    let first = u32::from_le_bytes(info[..4].try_into().unwrap());
    assert_eq!(first >> 20, 26, "문서 속성의 길이");
}

#[test]
fn 배포용_문서는_읽기만_한다() {
    let section = from_hex(DISTRIBUTED_SECTION);
    let notice = deflate(&simple(&ended("상위 버전에서 만든 배포용 문서입니다")));
    let streams: [(&str, &[u8]); 3] = [
        ("/DocInfo", &deflate(&doc_info(1))),
        ("/BodyText/Section0", &notice),
        ("/ViewText/Section0", &section),
    ];
    let file = file_of(0b101, 4, &streams);
    // 화면 시험이 여는 배포용 문서는 이것을 파일로 둔 것이다. 달라지면 `DOOCOM_WRITE_FIXTURES=1`로 다시 쓴다.
    let fixture = "../../tests/fixtures/distributed.hwp";
    if std::env::var_os("DOOCOM_WRITE_FIXTURES").is_some() {
        std::fs::write(fixture, &file).unwrap();
    }
    let opened = read(&file).unwrap();
    // 만든 시각이 적혀 바이트는 매번 다르다.
    let shown = read(&std::fs::read(fixture).unwrap()).unwrap().document;
    assert_eq!(
        (body(&shown), shown.protection),
        (body(&opened.document), opened.document.protection.clone())
    );
    assert_eq!(body(&opened.document), "비밀 글");
    let protection = Protection::Distribution {
        no_copy: false,
        no_print: true,
    };
    assert_eq!(opened.document.protection, protection);
    let none = SettledLayout::default();
    assert_eq!(save(&opened, &opened.document, &none).0, file);

    let mut edited = opened.document.clone();
    insert(&mut edited, 0, 0, "!");
    let plain = Document {
        protection: Protection::None,
        ..opened.document.clone()
    };
    for (document, source) in [
        (&edited, Some(&opened.source)),
        (&plain, Some(&opened.source)),
        (&edited, None),
    ] {
        assert!(matches!(
            write(document, &none, source, None),
            Err(WriteError::Distribution)
        ));
    }
}

/// 읽을 일이 없는 스트림의 시작 자리가 엉뚱한 파일은 열리지만, 고쳐 쓰려고 옛 자리를 비울 때 `cfb`가 패닉한다. 앱이 죽지 않고 저장하지 못한 이유를 말해야 한다.
#[test]
fn 뼈대가_깨진_파일에_쓰다가_죽지_않는다() {
    let mut file = package(&simple(&ended("글")));
    let name = units(&"PrvText".encode_utf16().collect::<Vec<_>>());
    let entry = file.windows(name.len()).position(|bytes| bytes == name).unwrap();
    // 디렉터리 항목의 116번째 바이트가 시작 섹터다.
    file[entry + 116..entry + 120].copy_from_slice(&60_000u32.to_le_bytes());
    let opened = read(&file).unwrap();
    let mut document = opened.document.clone();
    insert(&mut document, 0, 0, "새 ");
    let result = write(&document, &SettledLayout::default(), Some(&opened.source), None);
    assert!(matches!(result, Err(WriteError::Package(_))));
}

/// 컨트롤 하나만 든 문단에서 읽은 그 컨트롤
fn only_control(code: u16, id: &[u8; 4], records: &[u8]) -> Arc<Control> {
    let opened = open(&[cell_paragraph(0, "글", true, records, &control(code, id))]);
    let (_, control) = paragraph(&opened.document, 0).controls().next().unwrap();
    control.clone()
}

fn setting(code: u16, id: &[u8; 4], rest: &[u8]) -> Setting {
    let control = only_control(code, id, &control_header(id, rest));
    control.setting.clone().unwrap()
}

/// 개체 공통 속성(명세 표 69): 속성, 세로·가로 거리, 너비, 높이, 쌓이는 차례, 바깥 여백 넷, 고유 번호, 쪽 나눔 방지, 설명의 길이
fn object(attributes: u32, places: [i32; 5], margin: [i16; 4], hold: u32) -> Vec<u8> {
    let mut out = words(&[attributes]);
    out.extend(places.iter().flat_map(|value| value.to_le_bytes()));
    out.extend(margin.iter().flat_map(|value| value.to_le_bytes()));
    out.extend(words(&[0x1234, hold]));
    out.extend([0, 0]);
    out
}

#[test]
fn 개체의_크기와_자리와_캡션을_읽는다() {
    // 가로: 쪽 기준 오른쪽. 세로: 종이 기준 가운데. 너비는 단의 50%, 높이는 길이. 글 앞으로, 왼쪽에만 글, 겹침 허용, 수식으로 번호를 셈.
    let attributes = 1 << 5 | 1 << 8 | 2 << 10 | 1 << 14 | 2 << 15 | 2 << 18 | 3 << 21 | 1 << 24 | 3 << 26;
    let header = object(attributes, [-300, 700, 5000, 1200, -7], [1, 2, 3, -4], 1);
    // 캡션(명세 표 72): 오른쪽, 바깥 여백까지, 너비 8504, 간격 850. 속성의 위쪽에는 뜻 없는 값이 있다.
    let mut caption = vec![1, 0, 0, 0, 0, 0, 0, 0];
    caption.extend(words(&[0xB428_0000 | 1 | 1 << 2, 8504]));
    caption.extend(units(&[850]));
    caption.extend(words(&[42520]));
    let records = [
        control_header(b"gso ", &header),
        record(72, 2, &caption),
        cell_paragraph(2, "캡션", true, &[], &[]),
    ]
    .concat();
    let control = only_control(11, b"gso ", &records);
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
            bottom: length(-4),
        },
        as_character: false,
        affects_line_spacing: false,
        wrap: TextWrap::InFrontOfText,
        flow: TextFlow::Left,
        horizontal: Position {
            area: Area::Page,
            align: Align::End,
            offset: length(700),
        },
        vertical: Position {
            area: Area::Paper,
            align: Align::Center,
            offset: length(-300),
        },
        keep_in_page: false,
        allow_overlap: true,
        keep_with_anchor: true,
        z_order: -7,
        numbering: Some(NumberKind::Equation),
        caption: Some(Caption {
            side: CaptionSide::Right,
            width: length(8504),
            gap: length(850),
            over_margin: true,
            vertical_alignment: CellAlignment::Top,
        }),
        description: String::new(),
        fixed_size: false,
        locked: false,
    };
    assert_eq!(control.frame.as_deref(), Some(&expected));
}

/// 옛 문서에는 쪽 나눔 방지부터 없는 머리가 흔하다. 크기도 없는 것은 읽지 않는다.
#[test]
fn 뒤가_없는_개체_머리는_기본값으로_읽는다() {
    // 글자처럼, 줄 간격에 영향, 문단 기준, 길이로 적은 크기, 자리 차지, 쪽 안으로
    let attributes = 1 | 1 << 2 | 2 << 3 | 3 << 8 | 1 << 13 | 4 << 15 | 2 << 18 | 1 << 21;
    let whole = object(attributes, [0, 0, 600, 900, 3], [56, 56, 0, 0], 1);
    let frame = |length: usize| {
        let control = only_control(11, b"eqed", &control_header(b"eqed", &whole[..length]));
        assert_eq!(control.kind, ControlKind::Equation);
        control.frame.as_deref().cloned()
    };
    let full = frame(whole.len()).unwrap();
    assert!(full.as_character && full.affects_line_spacing && full.keep_in_page && full.keep_with_anchor);
    assert_eq!((full.wrap, full.z_order), (TextWrap::TopAndBottom, 3));
    assert_eq!(
        (full.width, full.height),
        (Extent::Length(HwpUnit(600)), Extent::Length(HwpUnit(900)))
    );
    let shorter = Frame {
        keep_with_anchor: false,
        ..full.clone()
    };
    assert_eq!(frame(36), Some(shorter.clone()));
    let shortest = Frame {
        margin: Sides::default(),
        z_order: 0,
        ..shorter
    };
    assert_eq!(frame(20), Some(shortest));
    assert_eq!(frame(19), None);
}

/// 크기의 기준을 비워 둔(0, 종이) 채 길이를 적은 문서가 있다. 글자처럼 취급하는 것만 그렇고, 나머지는 정말 종이에 대한 비율이다.
#[test]
fn 기준을_비운_글자처럼_취급하는_개체의_크기는_길이다() {
    let frame = |attributes: u32| {
        let header = object(attributes, [0, 0, 9000, 7668, 0], [0; 4], 0);
        only_control(11, b"gso ", &control_header(b"gso ", &header))
            .frame
            .as_deref()
            .cloned()
            .unwrap()
    };
    assert_eq!(frame(1).width, Extent::Length(HwpUnit(9000)));
    let share = |share| Extent::Share {
        area: Area::Paper,
        share,
    };
    let floating = frame(0);
    assert_eq!((floating.width, floating.height), (share(9000), share(7668)));
}

#[test]
fn 단_설정을_읽는다() {
    // 배분, 2단, 맞쪽, 같은 너비, 간격 850, 구분선은 점선 0.12mm
    let attributes: u16 = 1 | 2 << 2 | 2 << 10 | 1 << 12;
    let mut equal = units(&[attributes, 850, 0]);
    equal.extend([2, 1, 0x10, 0x20, 0x30, 0]);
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
    assert_eq!(setting(2, b"cold", &equal), Setting::Columns(expected));

    // `basic/KTX-003.hwp`의 값. 너비 13722, 간격 590, 너비 18456을 더하면 32768이다.
    let mut own = units(&[2 << 2, 1417, 13722, 590, 18456, 0]);
    own.extend([1, 0, 0, 0, 0, 0]);
    let Setting::Columns(columns) = setting(2, b"cold", &own) else {
        panic!()
    };
    let width = |width, gap| ColumnWidth { width, gap };
    assert_eq!(
        columns.widths,
        ColumnWidths::Each(vec![width(13722, 590), width(18456, 0)])
    );
    assert_eq!(columns.line.unwrap().kind, LineKind::Solid);

    // 속성만 있는 머리
    assert_eq!(setting(2, b"cold", &[4, 0]), Setting::Columns(Columns::default()));
    let Setting::Columns(cut) = setting(2, b"cold", &units(&[3 << 2, 0, 100])) else {
        panic!()
    };
    assert_eq!(
        cut.widths,
        ColumnWidths::Each(vec![width(100, 0), width(0, 0), width(0, 0)])
    );
    // 몫의 합이 0이면 나눌 수 없다.
    let Setting::Columns(empty) = setting(2, b"cold", &units(&[2 << 2, 0])) else {
        panic!()
    };
    assert_eq!(empty.widths, ColumnWidths::Equal { gap: HwpUnit::ZERO });
}

#[test]
fn 번호와_감추기와_머리말을_읽는다() {
    // 표 번호, 가나다 꼴, 위 첨자, 7번, 앞뒤 장식 글자
    let mut number = words(&[4 | 8 << 4 | 1 << 12]);
    number.extend(units(&[7, 0, '<' as u16, '>' as u16]));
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
    assert_eq!(setting(18, b"atno", &number), Setting::AutoNumber(expected));

    let new = [words(&[2]), units(&[23])].concat();
    let expected = NewNumber {
        kind: NumberKind::Endnote,
        number: 23,
    };
    assert_eq!(setting(21, b"nwno", &new), Setting::NewNumber(expected));

    // 자리 8은 바깥쪽 아래, 꼴 3은 작은 로마 숫자, 마지막 글자가 줄표다.
    let place = [words(&[3 | 8 << 8]), units(&[0, 0, 0, '-' as u16])].concat();
    let expected = PageNumber {
        place: Some(PageNumberPlace {
            edge: PageEdge::Bottom,
            align: Align::Outside,
        }),
        number_kind: 3,
        dash: Some('-'),
    };
    assert_eq!(setting(21, b"pgnp", &place), Setting::PageNumber(expected));
    assert_eq!(
        setting(21, b"pgnp", &[]),
        Setting::PageNumber(PageNumber::default()),
        "자리 0은 번호를 놓지 않는 것이다"
    );

    let expected = Hidden {
        footer: true,
        page_number: true,
        ..Hidden::default()
    };
    assert_eq!(
        setting(21, b"pghd", &words(&[1 << 1 | 1 << 5])),
        Setting::Hidden(expected)
    );

    let running = |edge, pages| {
        Setting::HeaderFooter(HeaderFooter {
            edge,
            pages,
            vertical_alignment: CellAlignment::Top,
        })
    };
    // 위쪽 비트의 값은 뜻이 없다.
    let header = setting(16, b"head", &words(&[0x0029_0034 | 1]));
    assert_eq!(header, running(PageEdge::Top, Pages::Even));
    assert_eq!(
        setting(16, b"foot", &words(&[2])),
        running(PageEdge::Bottom, Pages::Odd)
    );
    assert_eq!(setting(17, b"fn  ", &[0; 8]), Setting::Note(NoteKind::Footnote));
    assert_eq!(setting(17, b"en  ", &[0; 8]), Setting::Note(NoteKind::Endnote));
}

/// 구역 정의(명세 표 129)와 그 하위 레코드만 든 문서
fn section_with(definition: &[u8], below: &[Vec<u8>]) -> Vec<u8> {
    let records = [control_header(b"secd", definition), below.concat()].concat();
    cell_paragraph(0, "글", true, &records, &control(2, b"secd"))
}

/// 각주 모양: 속성, 사용자 기호, 앞뒤 장식, 시작 번호, 구분선 길이(4바이트), 위·아래·사이 여백, 선의 종류와 굵기와 색
fn note(attributes: u32, texts: [u16; 4], length: i32, spaces: [u16; 3], line: [u8; 6]) -> Vec<u8> {
    let own = [
        words(&[attributes]),
        units(&texts),
        length.to_le_bytes().to_vec(),
        units(&spaces),
        line.to_vec(),
    ];
    record(74, 2, &own.concat())
}

fn page_border(attributes: u32, values: [u16; 5]) -> Vec<u8> {
    record(75, 2, &[words(&[attributes]), units(&values)].concat())
}

#[test]
fn 쪽의_시작_번호는_직접_정한_것일_때만_쓴다() {
    let start = |kind: u32, rest: usize| {
        let mut definition = words(&[kind << 20]);
        definition.extend(units(&[0, 0, 0]));
        definition.extend(words(&[8000]));
        definition.extend(units(&[0, 188, 0, 0, 0]));
        definition.extend(vec![0; rest]);
        let opened = open(&[section_with(&definition, &[])]);
        opened.document.sections[0].setup.start_numbers.page
    };
    // 한글이 만든 문서에서 본 것: 47바이트 레코드는 갈래가 3일 때만, 38바이트 레코드는 갈래가 0이어도 쓴다.
    assert_eq!((start(0, 19), start(3, 19), start(0, 10)), (None, Some(188), Some(188)));
}

#[test]
fn 구역_설정과_주석_모양과_쪽_테두리를_읽는다() {
    // 첫 쪽에서 머리말·바탕쪽·쪽 번호와 배경을 감추고, 테두리는 첫 쪽에만. 세로쓰기, 빈 줄 감춤, 홀수 쪽에서 시작
    let attributes = 1 | 1 << 2 | 1 << 4 | 1 << 5 | 1 << 8 | 1 << 16 | 1 << 19 | 2 << 20;
    let mut definition = words(&[attributes]);
    // 단 사이, 줄과 글자 격자
    definition.extend(units(&[1200, 500, 0]));
    // 기본 탭은 두 배로 적는다.
    definition.extend(words(&[8000]));
    // 개요 번호, 쪽·그림·표·수식의 시작 번호
    definition.extend(units(&[3, 11, 0, 5, 6]));
    definition.extend([0; 19]);
    let page = [59528, 84186, 1, 2, 3, 4, 5, 6, 7, 1 | 1 << 1];
    let below = [
        record(73, 2, &words(&page)),
        // 오른쪽 단에 배열, 쪽마다 새로, 위 첨자, 글 바로 아래. 꼴 0x81은 사용자 기호
        note(
            0x81 | 2 << 8 | 2 << 10 | 1 << 12 | 1 << 13,
            ['*' as u16, 0, ')' as u16, 4],
            -1,
            [850, 567, 283],
            [1, 1, 0, 0, 0, 0],
        ),
        note(1 << 8 | 1 << 10, [0, '[' as u16, ']' as u16, 1], -4, [1, 2, 3], [0; 6]),
        page_border(1, [1417, 1418, 1419, 1420, 2]),
        page_border(1 << 1 | 1 << 3, [0; 5]),
        // 위쪽 비트의 값은 뜻이 없다.
        page_border(0x0978_F940 | 1 << 2 | 2 << 3, [0; 5]),
    ];
    let opened = open(&[section_with(&definition, &below)]);
    let section = &opened.document.sections[0];
    assert_eq!((section.page.width.0, section.page.height.0), (84186, 59528));
    assert_eq!(section.outline.unwrap().0, 3);
    let setup = &section.setup;
    assert!(setup.landscape && setup.hide_empty_lines);
    assert_eq!((setup.binding, setup.starts_on), (Binding::Facing, Pages::Odd));
    let numbers = StartNumbers {
        // 홀수에 맞추는 구역이고 옛 판의 짧은 레코드가 아니라서 적힌 11은 쓰이지 않는다.
        page: None,
        figure: None,
        table: Some(5),
        equation: Some(6),
    };
    assert_eq!(setup.start_numbers, numbers);
    let first_page = FirstPage {
        hide_header: true,
        hide_footer: false,
        hide_master_page: true,
        hide_page_number: true,
        border: Shown::OnlyFirst,
        background: Shown::ExceptFirst,
    };
    assert_eq!(setup.first_page, first_page);
    assert_eq!((setup.line_grid, setup.character_grid), (Some(HwpUnit(500)), None));
    assert_eq!(setup.column_gap, HwpUnit(1200));
    assert_eq!(setup.default_tab, Measure::Length(HwpUnit(4000)));
    assert_eq!(setup.direction, TextDirection::Vertical);

    let format = NumberFormat {
        number_kind: 0x81,
        symbol: Some('*'),
        prefix: None,
        suffix: Some(')'),
        superscript: true,
    };
    let line = Border {
        kind: LineKind::Solid,
        width: 1,
        color: Color::BLACK,
    };
    let footnotes = NoteShape {
        format,
        line: Some(line),
        line_length: NoteLineLength::Length(HwpUnit(14173)),
        above_line: HwpUnit(850),
        below_line: HwpUnit(567),
        between_notes: HwpUnit(283),
        numbering: NoteNumbering::EachPage,
        start: 4,
        place: NotePlace::RightmostColumn,
        beneath_text: true,
    };
    assert_eq!(setup.footnotes, footnotes);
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
    assert_eq!(setup.endnotes, endnotes);

    let PageBorders { every, even, odd } = setup.borders;
    let margin = Sides {
        left: HwpUnit(1417),
        right: HwpUnit(1418),
        top: HwpUnit(1419),
        bottom: HwpUnit(1420),
    };
    let expected = PageBorder {
        border_fill: Some(BorderFillId(2)),
        // 비트가 켜지면 종이가 아니라 본문이 기준이다.
        from: BorderBase::Body,
        margin,
        ..PageBorder::default()
    };
    assert_eq!(every, Some(expected));
    let paper = PageBorder {
        from: BorderBase::Paper,
        ..PageBorder::default()
    };
    let expected = PageBorder {
        around_header: true,
        background: BackgroundArea::Page,
        ..paper
    };
    assert_eq!(even, Some(expected));
    let expected = PageBorder {
        around_footer: true,
        background: BackgroundArea::Border,
        ..paper
    };
    assert_eq!(odd, Some(expected));
}

/// 옛 문서와 배포본에는 뒤가 없는 레코드가 흔하다. 어디서 잘려도 문서는 열리고, 고치지 않으면 그대로 저장된다.
#[test]
fn 잘린_구역_레코드는_기본값으로_읽는다() {
    let empty = open(&[section_with(&[], &[])]);
    assert_eq!(empty.document.sections[0].setup, SectionSetup::default());
    let notes = note(0, [0; 4], 0, [0; 3], [1; 6]);
    let border = page_border(1, [0; 5]);
    for length in 0..30 {
        let cut = |bytes: &[u8], tag: u32| record(tag, 2, &bytes[4..][..length.min(bytes.len() - 4)]);
        let below = [
            record(73, 2, &[1; 40][..length]),
            cut(&notes, 74),
            cut(&notes, 74),
            cut(&border, 75),
        ];
        let original = section_with(&[1; 30][..length], &below);
        let opened = open(std::slice::from_ref(&original));
        let (saved, report) = save(&opened, &opened.document, &SettledLayout::default());
        assert_eq!((section_of(&saved), report.lost), (original, vec![]));
    }
}

/// 틀과 설정은 읽기만 하고 아직 쓰지 못한다. 바꾼 채 저장하면 잃었다고 말해야 한다.
/// 명세(표 83, 84, 85)의 개체 요소. `matrices`는 옮기기 다음에 늘이기와 돌리기가 짝으로 이어지고, 행렬마다 윗줄 셋과 아랫줄 셋이다.
struct Component {
    id: [u8; 4],
    original: [i32; 2],
    current: [i32; 2],
    flags: u32,
    angle: i16,
    center: [i32; 2],
    matrices: Vec<[f64; 6]>,
}

const STILL: [f64; 6] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0];

impl Component {
    fn new(id: &[u8; 4]) -> Self {
        Component {
            id: *id,
            original: [400, 300],
            current: [400, 300],
            flags: 0,
            angle: 0,
            center: [200, 150],
            matrices: vec![STILL; 3],
        }
    }

    /// 맨 바깥 개체만 이름을 두 번 적는다.
    fn record(&self, level: u32, rest: &[u8]) -> Vec<u8> {
        let mut out: Vec<u8> = self.id.iter().rev().copied().collect();
        if level == 2 {
            out.extend(out.clone());
        }
        out.extend(ints(&[0, 0]));
        out.extend(units(&[level as u16 - 2, 1]));
        out.extend(ints(&[self.original, self.current].concat()));
        out.extend(words(&[self.flags]));
        out.extend(self.angle.to_le_bytes());
        out.extend(ints(&self.center));
        out.extend(units(&[self.matrices.len() as u16 / 2]));
        out.extend(self.matrices.iter().flatten().flat_map(|value| value.to_le_bytes()));
        out.extend(rest);
        record(76, level, &out)
    }
}

fn ints(values: &[i32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

/// 색, 굵기, 속성, 윤곽에서의 자리
fn stroke(color: u32, width: i32, attributes: u32, outline: u8) -> Vec<u8> {
    let mut out = words(&[color]);
    out.extend(ints(&[width]));
    out.extend(words(&[attributes]));
    out.push(outline);
    out
}

/// 채우지 않음: 종류 0과 덧붙은 것의 길이 0
const NO_FILL: [u8; 8] = [0; 8];

/// 개체 하나만 든 문단에서 읽은 그 개체
fn drawn(records: &[Vec<u8>]) -> Option<Object> {
    let header = control_header(b"gso ", &object(0, [0, 0, 400, 300, 0], [0; 4], 0));
    let control = only_control(11, b"gso ", &[&[header], records].concat().concat());
    control.object.as_deref().cloned()
}

fn shape(records: &[Vec<u8>]) -> Shape {
    match drawn(records) {
        Some(Object::Shape(shape)) => shape,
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

#[test]
fn 선과_채우기와_그림자와_행렬을_읽는다() {
    // 긴 점선이 아니라 점선(3), 둥근 끝, 시작은 채우지 않은 다이아몬드(4)에 작은 폭과 큰 길이(2), 끝은 채운 오목한 화살(3)에 큰 폭과 중간 길이(7)
    let attributes = 3 | 4 << 10 | 3 << 16 | 2 << 22 | 7 << 26 | 1 << 31;
    let mut rest = stroke(0x0020_10FF, 113, attributes, 2);
    // 노란 단색, 무늬 없음, 투명도 9
    rest.extend(words(&[1, 0x0000_FFFF, 0, u32::MAX, 0]));
    rest.push(9);
    // 그림자: 오른쪽 아래로 옮긴 것, 빨강, -283과 283. 고유 번호 뒤에 선의 투명도가 있다.
    rest.extend(words(&[4, 0x0020_10FF]));
    rest.extend(ints(&[-283, 283]));
    rest.extend(words(&[77]));
    rest.extend([127, 0]);
    let component = Component {
        original: [100, 100],
        current: [250, 40],
        flags: 1,
        angle: 90,
        center: [125, 20],
        // 옮기기, 바깥 묶음의 늘이기와 돌리기, 안의 늘이기와 돌리기
        matrices: vec![
            [1.0, 0.0, 10.0, 0.0, 1.0, 20.0],
            [2.0, 0.0, 0.0, 0.0, 3.0, 0.0],
            [0.0, -1.0, 100.0, 1.0, 0.0, 0.0],
            [1.0, 0.0, 5.0, 0.0, 1.0, 0.0],
            STILL,
        ],
        ..Component::new(b"$lin")
    };
    let mut line = ints(&[1, 2, 100, 50]);
    line.extend(words(&[1]));
    let read = shape(&[component.record(2, &rest), record(78, 3, &line)]);
    assert_eq!(
        read.kind,
        ShapeKind::Line {
            start: point(1, 2),
            end: point(100, 50),
            reversed: true,
        }
    );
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
    assert_eq!((solid.color, solid.hatch, solid.alpha), (Some(yellow), None, 9));
    let expected = Shadow {
        kind: ShadowKind::Parallel(Corner::RightBottom),
        color: RED,
        x: HwpUnit(-283),
        y: HwpUnit(283),
        alpha: 0,
    };
    assert_eq!(read.shadow, Some(expected));
    assert_eq!((read.original, read.current), (size(100, 100), size(250, 40)));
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
    let plain = [stroke(0, 33, 1 | 1 << 6, 0), NO_FILL.to_vec()].concat();
    let kind = |id: &[u8; 4], tag: u32, own: &[u8]| {
        let read = shape(&[Component::new(id).record(2, &plain), record(tag, 3, own)]);
        assert_eq!(read.line.unwrap().cap, LineCap::Flat);
        read.kind
    };
    // 명세(표 94)는 x 넷 다음에 y 넷이라 하지만 파일에는 점마다 이어져 있다.
    let corners = ints(&[0, 0, 400, 0, 400, 300, 0, 300]);
    let rectangle = ShapeKind::Rectangle {
        corners: [point(0, 0), point(400, 0), point(400, 300), point(0, 300)],
        roundness: 20,
    };
    assert_eq!(kind(b"$rec", 79, &[&[20][..], &corners].concat()), rectangle);

    let oval = [200, 150, 400, 150, 200, 0, 400, 150, 200, 300, 7, 7, 8, 8];
    let ellipse = |attributes: u32| kind(b"$ell", 80, &[words(&[attributes]), ints(&oval)].concat());
    let whole = |arc| ShapeKind::Ellipse {
        center: point(200, 150),
        axes: [point(400, 150), point(200, 0)],
        arc,
    };
    assert_eq!(ellipse(1), whole(None));
    let range = ArcRange {
        kind: ArcKind::Pie,
        start: point(400, 150),
        end: point(200, 300),
    };
    assert_eq!(ellipse(1 << 1 | 1 << 2), whole(Some(range)));

    // 명세의 표(28바이트)와 달리 종류가 1바이트다. 태그 목록의 25바이트가 맞다.
    let arc = [&[2][..], &ints(&[0, 0, 0, 300, 400, 0])].concat();
    let expected = ShapeKind::Arc {
        kind: ArcKind::Chord,
        center: point(0, 0),
        axes: [point(0, 300), point(400, 0)],
    };
    assert_eq!(kind(b"$arc", 81, &arc), expected);

    let polygon = ints(&[3, 0, 300, 200, 0, 400, 300, 0]);
    let expected = ShapeKind::Polygon(vec![point(0, 300), point(200, 0), point(400, 300)]);
    assert_eq!(kind(b"$pol", 82, &polygon), expected);

    let curve = [ints(&[3, 0, 300, 200, 0, 400, 300]), vec![1, 0], ints(&[0])].concat();
    let segment = |to, curved| Segment { to, curved };
    let expected = ShapeKind::Curve {
        start: point(0, 300),
        segments: vec![segment(point(200, 0), true), segment(point(400, 300), false)],
    };
    assert_eq!(kind(b"$cur", 83, &curve), expected);

    // 두 끝, 종류(4는 화살표 하나인 꺾은선), 이어진 개체와 그 자리 둘, 점의 수와 점들
    let mut connector = ints(&[0, 0, 400, 300, 4, 11, 1, 12, 3, 3]);
    for (x, y, kind) in [(0, 0, 3), (200, 0, 2), (400, 300, 26)] {
        connector.extend(ints(&[x, y]));
        connector.extend(units(&[kind]));
    }
    connector.extend([0; 4]);
    let expected = ShapeKind::Connector {
        start: joint(point(0, 0), 11, 1),
        end: joint(point(400, 300), 12, 3),
        route: Route::Bent,
        points: vec![passing(0, 0, 3), passing(200, 0, 2), passing(400, 300, 26)],
    };
    assert_eq!(kind(b"$col", 78, &connector), expected);
}

/// 그림 레코드(명세 표 107, 116). 효과가 없으면 효과 정보는 0 하나다.
fn picture(effects: &[u8]) -> Vec<u8> {
    let mut out = words(&[0x0020_10FF]);
    out.extend(ints(&[28]));
    out.extend(words(&[1]));
    out.extend(ints(&[0, 0, 400, 0, 400, 300, 0, 300]));
    out.extend(ints(&[75, 150, 7500, 6000]));
    out.extend(units(&[1, 2, 3, 4]));
    // 명세와 달리 명암이 밝기보다 먼저다. 회색조, 1번 그림, 테두리의 투명도
    out.extend([-50i8 as u8, 70, 1, 1, 0, 5]);
    out.extend(words(&[99]));
    out.extend(effects);
    out.extend(ints(&[15000, 12000]));
    out.push(127);
    out
}

#[test]
fn 그림을_읽는다() {
    let read = |effects: &[u8]| shape(&[Component::new(b"$pic").record(2, &[]), record(85, 3, &picture(effects))]);
    let whole = read(&words(&[0]));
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

    // 효과 정보가 있으면 원본의 크기는 그만큼 뒤에 있다. 그림자는 값 11개와 색(종류, RGB, 효과 수 1과 그 효과 8바이트), 부드러운 가장자리는 값 하나다.
    let mut effects = words(&[1 | 4]);
    effects.extend([7; 44]);
    effects.extend(words(&[0, 0, 1, 0, 0, 9]));
    let with_effects = read(&effects);
    let ShapeKind::Picture(mut own) = with_effects.kind.clone() else {
        panic!()
    };
    // 효과의 내용은 읽지 않지만 있다는 것은 안다.
    assert!(std::mem::take(&mut own.has_effects));
    assert_eq!(ShapeKind::Picture(own), whole.kind);
    assert_eq!((with_effects.id, whole.id), (99, 99));

    // 옛 문서는 테두리의 투명도부터 없다.
    let old = shape(&[
        Component::new(b"$pic").record(2, &[]),
        record(85, 3, &picture(&[])[..73]),
    ]);
    let ShapeKind::Picture(old) = old.kind else { panic!() };
    assert_eq!((old.source, old.alpha), (None, 0));
}

#[test]
fn ole_개체를_읽는다() {
    // 아이콘으로 보이는 이어진 개체, 기준선 79%, 옛 수식 편집기
    let attributes = 4 | 1 << 8 | 80 << 9 | 4 << 16;
    let mut ole = words(&[attributes]);
    ole.extend(ints(&[22799, 51299]));
    ole.extend(units(&[3]));
    ole.extend([0; 16]);
    let records = |own: &[u8]| [Component::new(b"$ole").record(2, &[]), record(84, 3, own)];
    let expected = Embedded {
        resource: Some(ResourceId(3)),
        chart: None,
        extent: size(22799, 51299),
        kind: EmbeddedKind::Equation,
        aspect: Aspect::Icon,
        linked: true,
        baseline: Some(79),
    };
    let read = shape(&records(&ole));
    assert_eq!(read.kind, ShapeKind::Embedded(Box::new(expected)));
    assert_eq!(read.line, None);
}

#[test]
fn 글상자의_틀이_글의_목록을_가리킨다() {
    let plain = [stroke(0, 0, 0, 0), NO_FILL.to_vec()].concat();
    // 가운데 정렬, 세로 쓰기(영문도 세움), 한 줄로 줄임
    let mut text = units(&[1]);
    text.extend(words(&[2 << 16 | 1 << 19 | 1 << 21]));
    text.extend([0, 0]);
    text.extend(units(&[1, 2, 3, 4]));
    text.extend(ints(&[380]));
    let child = |level, text: &[u8], own: &str| {
        [
            Component::new(b"$rec").record(level, &plain),
            record(72, level + 1, text),
            cell_paragraph(level + 1, own, true, &[], &[]),
            record(79, level + 1, &[0; 33]),
        ]
        .concat()
    };
    let caption = [
        record(72, 2, &[1, 0, 0, 0, 0, 0, 0, 0]),
        cell_paragraph(2, "캡션", true, &[], &[]),
    ]
    .concat();
    let group = [
        caption,
        Component::new(b"$con").record(2, &[]),
        child(3, &text, "첫째"),
        // 여백부터 잘린 목록 머리
        child(3, &text[..8], "둘째"),
    ];
    let header = control_header(b"gso ", &object(0, [0, 0, 400, 300, 0], [0; 4], 0));
    let control = only_control(11, b"gso ", &[&[header], &group[..]].concat().concat());
    let Some(Object::Shape(read)) = control.object.as_deref() else {
        panic!()
    };
    let ShapeKind::Group(children) = &read.kind else {
        panic!()
    };
    let boxes: Vec<TextBox> = children.iter().map(|child| child.text.unwrap()).collect();
    let texts = boxes
        .iter()
        .map(|own| control.lists[own.list.unwrap()].paragraphs[0].plain_text());
    assert_eq!(texts.collect::<Vec<_>>(), ["첫째", "둘째"]);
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
    assert_eq!((boxes[1].margin, boxes[1].width), (TextBox::MARGIN, HwpUnit::ZERO));
}

#[test]
fn 수식을_읽는다() {
    let mut own = words(&[1]);
    let string = |text: &str| {
        let text = hangul(text);
        [units(&[text.len() as u16]), units(&text)].concat()
    };
    own.extend(string("a over b\r\n+가"));
    own.extend(ints(&[1100]));
    own.extend(words(&[0x0020_10FF]));
    own.extend(units(&[71, 0]));
    let head = own.len();
    own.extend(string("Equation Version 60"));
    own.extend(string("HYhwpEQ"));
    let read = |own: &[u8]| {
        let header = control_header(b"eqed", &object(1, [0, 0, 600, 900, 0], [0; 4], 0));
        let control = only_control(11, b"eqed", &[header, record(88, 2, own)].concat());
        control.object.as_deref().cloned()
    };
    let expected = Equation {
        script: "a over b\n+가".into(),
        size: HwpUnit(1100),
        color: RED,
        baseline: 71,
        whole_line: true,
        version: "Equation Version 60".into(),
        font: "HYhwpEQ".into(),
    };
    assert_eq!(read(&own), Some(Object::Equation(expected.clone())));
    let nameless = Equation {
        version: String::new(),
        font: String::new(),
        ..expected
    };
    assert_eq!(read(&own[..head]), Some(Object::Equation(nameless)));
    // 스크립트의 길이가 레코드를 넘는다.
    assert_eq!(read(&own[..10]), None);
}

#[test]
fn 깨진_개체는_모르는_것이나_기본값이_된다() {
    let plain = [stroke(0, 33, 63 | 63 << 10, 9), NO_FILL.to_vec()].concat();
    let kind =
        |id: &[u8; 4], tag: u32, own: &[u8]| shape(&[Component::new(id).record(2, &plain), record(tag, 3, own)]).kind;
    assert_eq!(kind(b"$xyz", 78, &[0; 40]), ShapeKind::Unknown);
    assert_eq!(kind(b"$rec", 79, &[0; 32]), ShapeKind::Unknown);
    // 점의 수가 레코드보다 크거나 음수다. 있는 점까지만 읽는다.
    assert_eq!(
        kind(b"$pol", 82, &ints(&[i32::MAX, 1, 2, 3])),
        ShapeKind::Polygon(vec![point(1, 2)])
    );
    assert_eq!(kind(b"$pol", 82, &ints(&[-1])), ShapeKind::Polygon(vec![]));
    let short = [ints(&[1000, 1, 2, 3, 4, 5, 6]), vec![1]].concat();
    let ShapeKind::Curve { start, segments } = kind(b"$cur", 83, &short) else {
        panic!()
    };
    assert_eq!((start, segments.len()), (point(1, 2), 2));

    // 요소의 앞부분도 없으면 내용을 모른다. 행렬의 수가 넘치거나 수가 아닌 값이 있으면 행렬이 없는 것이다.
    assert_eq!(drawn(&[record(76, 2, &[0; 40])]), None);
    assert_eq!(drawn(&[]), None);
    let strange = Component {
        matrices: vec![[f64::NAN; 6], STILL, STILL],
        ..Component::new(b"$rec")
    };
    assert_eq!(shape(&[strange.record(2, &plain)]).placing, Placing::default());
    let mut cut = Component::new(b"$rec").record(2, &[]);
    // 레코드 머리 4바이트, 이름 둘 뒤의 42바이트째
    cut[4 + 8 + 42..][..2].copy_from_slice(&[0xFF, 0xFF]);
    let cut = shape(&[cut]);
    assert_eq!((cut.placing, cut.line, cut.text), (Placing::default(), None, None));

    // 아주 깊은 묶음. 한도를 넘는 안쪽은 모르는 것이다.
    let deep: Vec<Vec<u8>> = (0..900)
        .map(|depth| Component::new(b"$con").record(depth + 2, &[]))
        .collect();
    let mut inner = &shape(&deep);
    let mut depth = 0;
    while let ShapeKind::Group(children) = &inner.kind {
        inner = &children[0];
        depth += 1;
    }
    assert_eq!((depth, &inner.kind), (DEEPEST, &ShapeKind::Unknown));
}

/// 어디서 잘렸든, 어떤 값이 들었든 패닉하지 않는다.
#[test]
fn 어디서_잘린_개체도_읽다가_죽지_않는다() {
    let ids: [(&[u8; 4], u32); 9] = [
        (b"$lin", 78),
        (b"$col", 78),
        (b"$rec", 79),
        (b"$ell", 80),
        (b"$arc", 81),
        (b"$pol", 82),
        (b"$cur", 83),
        (b"$ole", 84),
        (b"$pic", 85),
    ];
    let mut paragraphs = vec![];
    for byte in [0u8, 1, 0x7F, 0xFF] {
        for length in 0..150 {
            let own = vec![byte; length];
            for (id, tag) in ids {
                let records = [
                    control_header(b"gso ", &object(0, [0; 5], [0; 4], 0)),
                    Component::new(id).record(2, &own),
                    record(72, 3, &own),
                    record(tag, 3, &own),
                ];
                paragraphs.push(cell_paragraph(0, "글", false, &records.concat(), &control(11, b"gso ")));
            }
            let equation = [control_header(b"eqed", &[]), record(88, 2, &own)].concat();
            paragraphs.push(cell_paragraph(0, "글", false, &equation, &control(11, b"eqed")));
        }
    }
    paragraphs.push(cell_paragraph(0, "끝", true, &[], &[]));
    let opened = open(&paragraphs);
    assert_eq!(opened.document.sections[0].paragraphs.len(), 4 * 150 * 10 + 1);
}

/// 변경 추적 문서는 지운 글까지 든 본문을 `/ViewText`에 따로 두고 파일 머리의 14번 비트를 켠다. 개발용 hwp 1,742개에서 둘은 늘 함께 있다. 한컴 뷰어는 그 비트가 켜져 있으면 `/BodyText`를 보지 않으므로, 본문만 고치면 고친 글이 보이지 않는다.
#[test]
fn 변경_추적_문서를_고치면_옛_본문의_사본을_빼고_알린다() {
    const TRACKED: u32 = 1 << 14;
    let file = |flags: u32| {
        let file = package_with(flags, doc_info(1), &[deflate(&simple(&ended("남은 글")))]);
        let mut file = cfb::CompoundFile::open(Cursor::new(file)).unwrap();
        file.create_storage("/ViewText").unwrap();
        let review = deflate(&simple(&ended("지운 글과 남은 글")));
        file.create_stream("/ViewText/Section0")
            .unwrap()
            .write_all(&review)
            .unwrap();
        file.flush().unwrap();
        file.into_inner().into_inner()
    };
    let original = file(1 | TRACKED);
    let opened = read(&original).unwrap();
    let flags = |file: &[u8]| u32::from_le_bytes(raw(file, "/FileHeader")[36..40].try_into().unwrap());

    let (same, report) = save(&opened, &opened.document, &SettledLayout::default());
    assert_eq!((same == original, report.lost), (true, vec![]));

    let mut document = opened.document.clone();
    insert(&mut document, 0, 0, "고친 ");
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!(report.lost, ["변경 추적에서 지운 글의 기록"]);
    assert_eq!(flags(&saved), 1);
    let package = cfb::CompoundFile::open(Cursor::new(&saved[..])).unwrap();
    assert!(!package.exists("/ViewText"));
    // 다음에 저장할 때는 더 잃을 것이 없다.
    let again = read(&saved).unwrap();
    let mut document = again.document.clone();
    insert(&mut document, 0, 0, "또 ");
    let (saved, report) = save(&again, &document, &SettledLayout::default());
    assert!(report.lost.is_empty(), "{report:?}");
    assert_eq!(
        paragraph(&read(&saved).unwrap().document, 0).plain_text(),
        "또 고친 남은 글"
    );

    // 비트가 꺼져 있으면 한글도 `/BodyText`를 읽는다. 뜻을 모르는 스트림이니 그대로 둔다.
    let opened = read(&file(1)).unwrap();
    let mut document = opened.document.clone();
    insert(&mut document, 0, 0, "고친 ");
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    assert!(report.lost.is_empty(), "{report:?}");
    assert!(
        cfb::CompoundFile::open(Cursor::new(&saved[..]))
            .unwrap()
            .exists("/ViewText/Section0")
    );
}

/// 쓰이지 않는 섹터를 비었다고 적지 않은 파일. `mix-shape-01.hwp`는 0으로, `issue-10379/nested-rowspan-restart.hwp`는 파일 밖의 섹터를 사슬의 끝으로 적었고, 한컴 뷰어는 둘 다 연다.
#[test]
fn 빈_섹터의_표시가_틀린_파일도_열고_고쳐_저장한다() {
    let mut whole = cfb::CompoundFile::open(Cursor::new(package(&simple(&ended("멀쩡한 글"))))).unwrap();
    // 스트림을 지우면 그 섹터들이 파일의 가운데에 비어 남는다.
    whole.remove_stream("/\u{5}HwpSummaryInformation").unwrap();
    whole.remove_stream("/PrvText").unwrap();
    whole.flush().unwrap();
    let whole = whole.into_inner().into_inner();
    // 할당표는 머리의 76바이트째에 적힌 섹터에 있다.
    let first = u32::from_le_bytes(whole[76..80].try_into().unwrap()) as usize;
    let size = 1 << whole[30];
    let table = (first + 1) * size..(first + 2) * size;
    for wrong in [0_u32, 0xFFFF_FFFE] {
        let mut file = whole.clone();
        let entries = file[table.clone()].as_chunks_mut::<4>().0.iter_mut();
        let free = entries.filter(|own| **own == [0xFF; 4]);
        assert!(free.map(|own| own.copy_from_slice(&wrong.to_le_bytes())).count() > 1);
        // 작은 섹터의 표에서도 같다.
        let small = u32::from_le_bytes(whole[60..64].try_into().unwrap()) as usize;
        let entries = file[(small + 1) * size..(small + 2) * size]
            .as_chunks_mut::<4>()
            .0
            .iter_mut();
        let free = entries.filter(|own| **own == [0xFF; 4]);
        assert!(free.map(|own| own.copy_from_slice(&wrong.to_le_bytes())).count() > 1);
        assert!(cfb::CompoundFile::open(Cursor::new(&file[..])).is_err());

        let opened = read(&file).unwrap();
        let mut document = opened.document.clone();
        insert(&mut document, 0, 0, "아주 ");
        let (saved, report) = save(&opened, &document, &SettledLayout::default());
        assert!(report.lost.is_empty(), "{report:?}");
        cfb::CompoundFile::open(Cursor::new(&saved[..])).unwrap();
        assert_eq!(
            paragraph(&read(&saved).unwrap().document, 0).plain_text(),
            "아주 멀쩡한 글"
        );
    }
    // 쓰이는 사슬이 자기를 다시 가리키면 무엇이 맞는지 알 수 없다.
    let mut file = whole.clone();
    let directory = u32::from_le_bytes(whole[48..52].try_into().unwrap());
    let at = table.start + directory as usize * 4;
    file[at..at + 4].copy_from_slice(&directory.to_le_bytes());
    assert!(read(&file).is_err());
}

/// 문서 정보의 끝에 레코드가 아닌 바이트가 남은 파일. `issue9029/seal_registration_docinfo_tail.hwp`에서 떼어 온 끝이고, 한컴 뷰어는 연다.
#[test]
fn 문서_정보의_끝에_남은_찌꺼기는_읽지_않는다() {
    let tail = [
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x1E, 0, 0x40, 0, 0, 0, 0, 0, 0x1F, 4, 0x40, 1, 0,
    ];
    let info = [doc_info(1), tail.to_vec()].concat();
    let file = package_with(1, info, &[deflate(&simple(&ended("글")))]);
    let opened = read(&file).unwrap();
    assert_eq!(paragraph(&opened.document, 0).plain_text(), "글");
    // 레코드가 한가운데서 잘린 것은 여전히 깨진 것이다.
    let mut cut = doc_info(1);
    cut.truncate(cut.len() - 3);
    assert!(read(&package_with(1, cut, &[deflate(&simple(&ended("글")))])).is_err());
}

/// 문서 속성의 시작 번호 여섯(명세 표 14)과, 모양 표 뒤에 다른 설정이 있는 문서
fn with_settings(first_numbers: [u16; 6], settings: &[(u32, u32, Vec<u8>)]) -> Vec<u8> {
    let mut info = doc_info(1);
    info[6..18].copy_from_slice(&units(&first_numbers));
    settings
        .iter()
        .for_each(|(tag, level, data)| info.extend(record(*tag, *level, data)));
    package_with(1, info, &[deflate(&simple(&ended("글")))])
}

/// 시작 번호의 차례는 명세 표 14, 대상 프로그램의 번호는 표 55의 것이다. 금칙 글자는 네 목록의 글자 수 뒤에 글자들이 이어진다. 명세에는 없고 `674.hwp`와 `saved_bounds_cumulative_vpos.hwp`의 HWPX 짝에서 확인했다.
#[test]
fn 문서_전체의_설정을_읽는다() {
    let forbidden = [words(&[0, 0, 2, 1]), units(&hangul("!)("))].concat();
    let settings = [(94, 0, forbidden), (30, 0, words(&[2])), (31, 1, words(&[0; 5]))];
    let opened = read(&with_settings([2, 3, 4, 5, 6, 7], &settings)).unwrap();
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
    // 0은 정하지 않은 것이다. 그런 문서의 hwpx 짝에는 1이 적혀 있다(`stroke.hwp`).
    let settings = [(94, 0, words(&[0; 4])), (30, 0, words(&[0]))];
    let opened = read(&with_settings([0; 6], &settings)).unwrap();
    assert_eq!(opened.document.setup, DocumentSetup::default());
}

/// 옮길 곳을 모르는 설정은 다른 형식으로 바꿀 때 잃었다고 말한다.
#[test]
fn 옮길_수_없는_문서_설정을_말한다() {
    let left = |settings: &[(u32, u32, Vec<u8>)]| -> Vec<String> {
        let opened = read(&with_settings([1; 6], settings)).unwrap();
        // 고쳐 저장하면 레코드가 그대로라 잃는 것이 없다.
        let mut document = opened.document.clone();
        insert(&mut document, 0, 0, "새 ");
        let (_, report) = save(&opened, &document, &SettledLayout::default());
        assert_eq!(report.lost, [""; 0]);
        opened.inventory.left_behind().collect()
    };
    assert_eq!(left(&[(30, 0, words(&[2])), (31, 1, words(&[0; 5]))]), [""; 0]);
    // `word_hcr_p100_hwp5_lcp_b4.hwp`에 적힌 값이다.
    assert_eq!(left(&[(31, 1, words(&[0, 16, 0, 0, 0]))]), ["레이아웃 호환성 설정 1개"]);
    assert_eq!(left(&[(30, 0, words(&[9]))]), ["모르는 프로그램에 맞춘 호환 문서 1개"]);
    // 적힌 글자 수가 내용과 맞지 않는다.
    assert_eq!(left(&[(94, 0, words(&[0, 0, 5, 0]))]), ["금칙 글자 1개"]);
    let lone = [words(&[0, 0, 1, 0]), units(&[0xD800])].concat();
    assert_eq!(left(&[(94, 0, lone)]), ["금칙 글자 1개"]);
}

/// U+FFFE와 U+FFFF도 XML과 모델의 글에 담을 수 없다. 빠지면서 뒤의 자리가 밀리면 유니코드로 적힌 묶음 빈칸의 자리가 글을 넘는다.
#[test]
fn 글자가_아닌_단위가_있어도_자리가_어긋나지_않고_잃으면_말한다() {
    for lone in [0xFFFE, 0xFFFF, 0xFFFC, 0xD800, 0xDC00, 25] {
        let own = |tail: &str| {
            let text = [
                &[0xAC00, lone, lone][..],
                &hangul("나다"),
                &[0xA0],
                &hangul(tail),
                &[13],
            ]
            .concat();
            let mask = if lone < 32 { 1 << lone } else { 0 };
            marked(&text, mask, &[])
        };
        let opened = open(&[own("")]);
        assert_eq!(paragraph(&opened.document, 0).plain_text(), "가나다\u{a0}", "{lone:x}");
        let mut document = opened.document.clone();
        let end = paragraph(&document, 0).len();
        insert(&mut document, 0, end, "라");
        let (saved, report) = save(&opened, &document, &SettledLayout::default());
        assert_eq!((section_of(&saved), report.lost), (own("라"), vec![]), "{lone:x}");
        // 원본이 없으면 두 자리를 모두 잃었다고 말한다.
        let (saved, report) = write(&document, &SettledLayout::default(), None, Some(&opened.inventory)).unwrap();
        let told = [1, 2].map(|nth| format!("구역 1 문단 1의 {nth}번째 컨트롤: 원본이 없는 컨트롤 Other"));
        assert_eq!(report.lost, told, "{lone:x}");
        assert_eq!(
            paragraph(&read(&saved).unwrap().document, 0).plain_text(),
            "가나다\u{a0}라"
        );
    }
}

/// 줄이 시작하는 자리도 글자가 아닌 단위까지 센 것이다.
#[test]
fn 글자가_아닌_단위_뒤의_줄은_제_글자에서_시작한다() {
    let units = [&[0xFFFF][..], &hangul("가나"), &[13]].concat();
    let head = Head {
        count: units.len() as u32 | LAST,
        counts: [1, 0, 2],
        ..PLAIN
    };
    let line = |start: u32| [start, 0, 1000, 1000, 850, 600, 0, 42520, 393216];
    let own = [
        header(&head, &TAIL),
        text(&[&units]),
        shapes(&[[0, 0]]),
        lines(&[line(0), line(2)]),
    ]
    .concat();
    let opened = open(&[own]);
    let paragraph = paragraph(&opened.document, 0);
    let lines = &opened.stored_layout.lines[&paragraph.source.unwrap()];
    assert_eq!(paragraph.units()[lines[1].start], '나' as u16);
}

/// 명세 표 3: 파일 속성의 4번 비트는 DRM 보안 문서, 8번은 공인 인증서 암호화, 10번은 공인 인증서 DRM 보안 문서다. 내용은 잠겨 있어 압축도 풀리지 않는다.
#[test]
fn 풀_수_없는_보안_문서는_손상됐다고_하지_않는다() {
    let sealed = [0x5A; 64];
    let streams: [(&str, &[u8]); 2] = [("/DocInfo", &sealed), ("/BodyText/Section0", &sealed)];
    for (bit, name) in [
        (4, "DRM 보안 문서"),
        (8, "공인 인증서로 암호화한 문서"),
        (10, "공인 인증서 DRM 보안 문서"),
    ] {
        let error = read(&file_of(1 | 1 << bit, 4, &streams)).unwrap_err();
        assert!(
            matches!(&error, ReadError::UnknownEncryption(own) if own == name),
            "{error}"
        );
        // 표시만 있고 잠기지 않은 문서는 연다.
        let plain = package_with(1 | 1 << bit, doc_info(1), &[deflate(&simple(&ended("글")))]);
        assert_eq!(paragraph(&read(&plain).unwrap().document, 0).plain_text(), "글");
    }
    assert!(matches!(read(&file_of(1, 4, &streams)), Err(ReadError::Damaged(_))));
}

/// 첫 쪽의 그림은 새로 그리지 못한다. 옛것을 두면 지운 내용이 그림으로 남는다. 그 그림이 없는 문서도 한글이 연다: 한글의 PDF가 있는 개발용 hwp 819개 가운데 20개에 없다.
#[test]
fn 고친_문서에는_옛_첫_쪽의_그림이_남지_않는다() {
    let info = doc_info(1);
    let section = simple(&ended("지울 글"));
    let page: Vec<u8> = b"first page image ".repeat(500);
    let streams: [(&str, &[u8]); 3] = [
        ("/DocInfo", &info),
        ("/BodyText/Section0", &section),
        ("/PrvImage", &page),
    ];
    let original = file_of(0, 4, &streams);
    let opened = read(&original).unwrap();
    let has = |file: &[u8]| cfb::CompoundFile::open(Cursor::new(file)).unwrap().exists("/PrvImage");
    let (same, _) = save(&opened, &opened.document, &SettledLayout::default());
    assert!(same == original && has(&same));
    let mut document = opened.document.clone();
    Arc::make_mut(&mut document.information).title = "제목".into();
    let (titled, _) = save(&opened, &document, &SettledLayout::default());
    assert!(has(&titled));
    let mut document = opened.document.clone();
    edit(&mut document, 0, |own| own.remove(0..2));
    let (saved, report) = save(&opened, &document, &SettledLayout::default());
    assert_eq!((has(&saved), report.lost), (false, vec![]));
    assert_eq!(body(&read(&saved).unwrap().document), " 글");
    // 스트림의 이름만 지우면 내용은 빈 섹터에 남는다.
    assert!(!saved.windows(17).any(|bytes| bytes == &page[..17]));
    // 암호를 함께 걸면 이미 빠져 있다.
    document.protection = Protection::Password(password("one"));
    let (locked, _) = save(&opened, &document, &SettledLayout::default());
    assert!(!has(&locked));
}

/// 복합 파일은 줄어든 스트림의 섹터를 비었다고만 적는다. 덮지 않으면 지운 글을 파일에서 꺼낼 수 있다. 4,096바이트보다 작은 스트림은 작은 섹터에 있어 길이 둘을 본다.
#[test]
fn 지운_글이_저장한_파일의_빈_자리에_남지_않는다() {
    for count in [40, 600] {
        let secret = "지운비밀".repeat(count);
        let file = package_with(0, doc_info(1), &[simple(&ended(&format!("남는 글{secret}")))]);
        let bytes: Vec<u8> = "지운비밀".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let holds = |file: &[u8]| file.windows(bytes.len()).any(|own| own == bytes);
        assert!(holds(&file));
        let opened = read(&file).unwrap();
        let mut document = opened.document.clone();
        let (start, end) = (
            paragraph(&document, 0).len() - secret.chars().count(),
            paragraph(&document, 0).len(),
        );
        edit(&mut document, 0, |own| own.remove(start..end));
        let (saved, _) = save(&opened, &document, &SettledLayout::default());
        assert_eq!(paragraph(&read(&saved).unwrap().document, 0).plain_text(), "남는 글");
        assert!(!holds(&saved), "{count}");
    }
}

/// 복합 파일의 할당표와 목록을 손으로 고쳐 만든, 깨졌거나 나쁜 뜻으로 만든 파일들
mod broken_package {
    use super::*;

    /// 머리에 적힌 첫 할당표의 자리와 섹터의 크기
    fn table(file: &[u8]) -> (usize, usize) {
        let size = 1 << file[30];
        let first = u32::from_le_bytes(file[76..80].try_into().unwrap()) as usize;
        ((first + 1) * size, size)
    }

    /// 목록에서 `name`의 항목이 있는 자리
    fn entry(file: &[u8], name: &str) -> usize {
        let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).chain([0, 0]).collect();
        let found = file
            .windows(name.len())
            .enumerate()
            .find(|(at, own)| at % 128 == 0 && *own == name);
        found.unwrap().0
    }

    fn with_streams(streams: &[(&str, &[u8])]) -> Vec<u8> {
        let mut file = cfb::CompoundFile::open(Cursor::new(package(&simple(&ended("글"))))).unwrap();
        for (name, content) in streams {
            file.create_stream(name).unwrap().write_all(content).unwrap();
        }
        file.flush().unwrap();
        file.into_inner().into_inner()
    }

    fn saved(file: &[u8]) -> Vec<u8> {
        let opened = read(file).unwrap();
        let mut document = opened.document.clone();
        insert(&mut document, 0, 0, "새 ");
        save(&opened, &document, &SettledLayout::default()).0
    }

    #[test]
    fn 할당표를_되풀이해_적은_파일을_열다가_메모리를_다_쓰지_않는다() {
        let mut file = package(&simple(&ended("글")));
        let (table, size) = table(&file);
        // 할당표가 수없이 많다고 하고, 목록의 섹터 하나에 같은 섹터를 채운다.
        file[44..48].copy_from_slice(&50_000_000_u32.to_le_bytes());
        let list = (file.len() / size - 1) as u32;
        file[68..72].copy_from_slice(&list.to_le_bytes());
        file.extend(vec![0; size]);
        file[table..table + 4].copy_from_slice(&[0; 4]);
        assert!(read(&file).is_err());
    }

    /// 한 섹터를 두 스트림이 함께 가리켜도 `cfb`는 연다. 하나를 고치면서 다른 것을 지우면 안 된다.
    #[test]
    fn 섹터를_나누어_쓰는_스트림도_고친_뒤에_남는다() {
        let content = vec![0x5A; 9000];
        let mut file = with_streams(&[("/PrvImage", &content), ("/Shared", &content)]);
        let (own, other) = (entry(&file, "PrvImage"), entry(&file, "Shared"));
        let first: Vec<u8> = file[other + 116..other + 120].to_vec();
        file[own + 116..own + 120].copy_from_slice(&first);
        // 고쳐 저장하면 첫 쪽의 그림(`/PrvImage`)을 0으로 덮고 뺀다.
        assert_eq!(raw(&saved(&file), "/Shared"), content);
    }

    #[test]
    fn 길이를_거짓으로_적은_스트림이_있어도_저장하다_죽지_않는다() {
        let mut file = with_streams(&[("/PrvImage", &[1; 9000])]);
        let own = entry(&file, "PrvImage");
        file[own + 120..own + 124].copy_from_slice(&0xFFFF_FF00_u32.to_le_bytes());
        let Ok(opened) = read(&file) else { return };
        let mut document = opened.document.clone();
        insert(&mut document, 0, 0, "새 ");
        // 온전히 옮길 수 없으면 까닭을 말하고 멈춘다.
        let result = doocom_hwp5::write(&document, &SettledLayout::default(), Some(&opened.source), None);
        assert!(result.is_err());
    }
}
