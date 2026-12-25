//! 표·개체·설정·구역을 모델로 쓰는 일. 기대하는 바이트는 명세의 표와 한글이 저장한 문서에서 센 값을 보고 손으로 적은 것이다.

#![allow(clippy::unwrap_used)]

use doocom_geom::{color::Color, unit::HwpUnit};
use doocom_hwp5::{Opened, read, validate, write};
use doocom_model::{
    document::{Document, PageSetup, Section},
    field::{Field, FieldKind},
    frame::{Area, Caption, CaptionSide, Extent, Frame, Position, TextFlow, TextWrap},
    number::{HeaderFooter, MasterPage, MasterPages, PageEdge, Pages},
    object::{
        Arrow, ArrowKind, ArrowSize, Embedded, Flip, Line, LineAlignment, LineCap, Object, Picture, Placing, Point,
        Rotation, Shape, ShapeKind, Size,
    },
    paragraph::{Control, ControlKind, Inline, List, ListRole, NoteKind, Paragraph, Setting},
    position::ParagraphPath,
    resource::{Resource, ResourceData},
    save::SaveReport,
    section_setup::SectionSetup,
    stored_layout::{self, SettledLayout},
    style::{
        BorderFill, BorderFillId, CharShape, FontFace, FontKind, Image, ImageEffect, LineKind, NamedStyle, ParaShape,
        ResourceId, Styles, TabStops, Wrap,
    },
    table::{Cell, CellAlignment, Sides, Table, TableBreak, TextDirection},
};
use std::{
    io::{Cursor, Read, Write},
    sync::Arc,
};

const LAST: u32 = 0x8000_0000;
const PARA_HEADER: u32 = 66;
const PARA_TEXT: u32 = 67;
const PARA_SHAPES: u32 = 68;
const CONTROL: u32 = 71;
const LIST: u32 = 72;
const COMPONENT: u32 = 76;

/// 태그, 수준, 내용
type Record = (u32, u32, Vec<u8>);

fn ints(values: &[i32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn shorts(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn doubles(values: &[f64]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

/// 파일에는 네 글자의 이름이 거꾸로 적혀 있다.
fn name(id: &[u8; 4]) -> Vec<u8> {
    id.iter().rev().copied().collect()
}

fn bytes(records: &[Record]) -> Vec<u8> {
    let own = records.iter().flat_map(|(tag, level, data)| {
        assert!(data.len() < 4095);
        let head = tag | level << 10 | (data.len() as u32) << 20;
        [head.to_le_bytes().to_vec(), data.clone()].concat()
    });
    own.collect()
}

fn records(data: &[u8]) -> Vec<Record> {
    let mut out = vec![];
    let mut at = 0;
    while at < data.len() {
        let word = u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
        let size = (word >> 20) as usize;
        assert_ne!(size, 0xFFF);
        out.push((word & 0x3FF, word >> 10 & 0x3FF, data[at + 4..at + 4 + size].to_vec()));
        at += 4 + size;
    }
    out
}

fn stream(file: &[u8], name: &str) -> Option<Vec<u8>> {
    let mut file = cfb::CompoundFile::open(Cursor::new(file)).unwrap();
    let mut data = vec![];
    file.open_stream(name).ok()?.read_to_end(&mut data).unwrap();
    let mut plain = vec![];
    flate2::read::DeflateDecoder::new(&data[..])
        .read_to_end(&mut plain)
        .unwrap();
    Some(plain)
}

fn section(file: &[u8], index: usize) -> Vec<Record> {
    records(&stream(file, &format!("/BodyText/Section{index}")).unwrap())
}

/// 이 태그의 `nth`번째 레코드의 내용
fn nth(records: &[Record], tag: u32, nth: usize) -> &[u8] {
    &records.iter().filter(|own| own.0 == tag).nth(nth).unwrap().2
}

fn deflate(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

fn paragraph(text: &str) -> Paragraph {
    let mut own = Paragraph::new(Default::default(), Default::default(), Default::default());
    own.insert_text(0, text, None);
    own
}

fn holding(text: &str, controls: Vec<Control>) -> Paragraph {
    let mut own = paragraph(text);
    for control in controls.into_iter().rev() {
        own.insert_inline(0, Inline::Control(Arc::new(control)), None);
    }
    own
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

fn list(role: ListRole, text: &str) -> List {
    List {
        role,
        paragraphs: vec![Arc::new(paragraph(text))],
    }
}

const PAGE: PageSetup = PageSetup {
    width: HwpUnit(59528),
    height: HwpUnit(84188),
    left: HwpUnit(8504),
    right: HwpUnit(8504),
    top: HwpUnit(5668),
    bottom: HwpUnit(4252),
    header: HwpUnit(4252),
    footer: HwpUnit(4200),
    gutter: HwpUnit(0),
};

fn document(sections: Vec<Vec<Paragraph>>) -> Document {
    let mut styles = Styles::default();
    for fonts in &mut styles.fonts.0 {
        fonts.push(FontFace {
            name: "바탕".into(),
            kind: FontKind::TrueType,
            substitute: None,
        });
    }
    styles.char_shapes.push(CharShape::default());
    styles.para_shapes.push(ParaShape::default());
    styles.tab_stops.push(TabStops::default());
    styles.named.push(NamedStyle::default());
    (0..3).for_each(|_| {
        styles.border_fills.push(BorderFill::default());
    });
    let section = |paragraphs: Vec<Paragraph>| {
        Arc::new(Section {
            page: PAGE,
            outline: None,
            setup: SectionSetup::default(),
            paragraphs: paragraphs.into_iter().map(Arc::new).collect(),
            source: None,
        })
    };
    Document {
        sections: sections.into_iter().map(section).collect(),
        styles: Arc::new(styles),
        ..Document::default()
    }
}

/// 원본 없이 새로 쓴 파일. 한글의 구조 규칙을 지켜야 한다.
fn fresh(document: &Document) -> (Vec<u8>, SaveReport) {
    let (file, report) = write(document, &SettledLayout::default(), None, None).unwrap();
    assert_eq!(validate(&file, None).unwrap(), []);
    (file, report)
}

fn save(opened: &Opened, document: &Document) -> (Vec<u8>, SaveReport) {
    write(
        document,
        &SettledLayout::default(),
        Some(&opened.source),
        Some(&opened.inventory),
    )
    .unwrap()
}

/// 손으로 적은 첫 구역으로 바꾼 파일
fn with_section(records: &[Record]) -> Vec<u8> {
    let (file, _) = fresh(&document(vec![vec![paragraph("")]]));
    let mut file = cfb::CompoundFile::open(Cursor::new(file)).unwrap();
    let mut own = file.create_stream("/BodyText/Section0").unwrap();
    own.write_all(&deflate(&bytes(records))).unwrap();
    own.flush().unwrap();
    drop(own);
    file.into_inner().into_inner()
}

/// 컨트롤 하나만 든 문단의 레코드. `code`는 글 속의 제어 문자다.
fn host(code: u16, id: &[u8; 4], last: bool, below: Vec<Record>) -> Vec<Record> {
    let id = [u16::from_be_bytes([id[2], id[3]]), u16::from_be_bytes([id[0], id[1]])];
    let mut head = ints(&[9 | if last { LAST.cast_signed() } else { 0 }, 1 << code]);
    head.extend(shorts(&[0, 0, 1, 0, 0]));
    head.resize(24, 0);
    let mut out = vec![
        (PARA_HEADER, 0, head),
        (PARA_TEXT, 1, shorts(&[code, id[0], id[1], 0, 0, 0, 0, code, 13])),
        (PARA_SHAPES, 1, ints(&[0, 0])),
    ];
    out.extend(below);
    out
}

/// 안의 문단 하나. `count`는 글자 수(문단 끝 포함)다.
fn inner(level: u32, text: &str) -> Vec<Record> {
    let units: Vec<u16> = text.encode_utf16().chain([13]).collect();
    let mut head = ints(&[units.len() as i32 | LAST.cast_signed(), 0]);
    head.extend(shorts(&[0, 0, 1, 0, 0]));
    head.resize(24, 0);
    vec![
        (PARA_HEADER, level, head),
        (PARA_TEXT, level + 1, shorts(&units)),
        (PARA_SHAPES, level + 1, ints(&[0, 0])),
    ]
}

/// 구역 정의만 든 첫 문단
fn opening() -> Vec<Record> {
    let mut definition = name(b"secd");
    definition.extend(ints(&[0]));
    definition.extend(shorts(&[1134, 0, 0]));
    definition.extend(ints(&[8000]));
    definition.resize(47, 0);
    let page = ints(&[59528, 84188, 8504, 8504, 5668, 4252, 4252, 4200, 0, 0]);
    let note = |between: u16| {
        let mut own = ints(&[0]);
        own.extend(shorts(&[0, 0, 0x29, 1, 0xFFFF, 0xFFFF, 850, 567, between]));
        own.extend([1, 1, 0, 0, 0, 0]);
        own
    };
    let border = [ints(&[1]), shorts(&[1417, 1417, 1417, 1417, 0])].concat();
    let below = vec![
        (CONTROL, 1, definition),
        (73, 2, page),
        (74, 2, note(283)),
        (74, 2, note(0)),
        (75, 2, border.clone()),
        (75, 2, border.clone()),
        (75, 2, border),
    ];
    host(2, b"secd", false, below)
}

/// 모든 이름표를 뗀 문서. 저장하는 쪽은 모두 새로 만든 것으로 본다.
fn stripped(document: &Document) -> Document {
    fn strip(paragraph: &mut Arc<Paragraph>) {
        let own = Arc::make_mut(paragraph);
        own.source = None;
        let places: Vec<usize> = own.controls().map(|(at, _)| at).collect();
        for at in places {
            let control = own.control_mut(at).unwrap();
            control.source = None;
            let inside = control.lists.iter_mut().flat_map(|list| &mut list.paragraphs);
            inside.for_each(strip);
        }
    }
    let mut document = document.clone();
    for section in &mut document.sections {
        Arc::make_mut(section).paragraphs.iter_mut().for_each(strip);
    }
    document
}

/// 손으로 적은 컨트롤을 읽고, 이름표를 떼어 새로 써도 레코드가 바이트까지 같다. 표와 수식의 고유 번호는 모델에 없어 새로 짓는다. 읽은 컨트롤을 돌려준다.
fn rewritten_alike(code: u16, id: &[u8; 4], below: Vec<Record>) -> Control {
    let mut own = [opening(), host(code, id, true, below)].concat();
    let opened = read(&with_section(&own)).unwrap();
    if matches!(id, b"tbl " | b"eqed") {
        let header = own.iter_mut().filter(|own| own.0 == CONTROL).nth(1).unwrap();
        header.2[36..40].copy_from_slice(&FIRST_OBJECT_ID.to_le_bytes());
    }
    let (file, report) = save(&opened, &stripped(&opened.document));
    assert_eq!(report.lost, [""; 0]);
    let written = section(&file, 0);
    for (index, (written, own)) in written.iter().zip(&own).enumerate() {
        assert_eq!(written, own, "{index}번째 레코드");
    }
    assert_eq!(written.len(), own.len());
    let (_, control) = opened.document.sections[0].paragraphs[1].controls().next().unwrap();
    Control::clone(control)
}

/// 개체의 머리: 속성, 세로·가로 위치, 너비, 높이, 겹치는 차례, 여백 넷, 고유 번호, 쪽 나눔 방지, 설명문의 길이
fn object(id: &[u8; 4], attributes: i32, places: [i32; 5], margin: [u16; 4], number: i32) -> Vec<u8> {
    let mut out = name(id);
    out.extend(ints(&[attributes]));
    out.extend(ints(&places));
    out.extend(shorts(&margin));
    out.extend(ints(&[number, 0]));
    out.extend([0, 0]);
    out
}

/// 새로 지은 첫 번호를 개체 컨트롤에 적은 것: 요소의 번호 0x10000000에 0x3FFFFFFF를 더한다.
const FIRST_ID: i32 = 0x1000_0000;
const FIRST_OBJECT_ID: i32 = 0x4FFF_FFFF;

/// 두 줄 두 칸에 첫 줄을 합친 표. 자리는 명세의 표 69, 70, 75, 80이다.
#[test]
fn 표를_명세의_자리에_적는다() {
    // 세로 문단(2), 가로 단(2), 겹침 허용 14, 너비 길이(4), 높이 길이(2), 자리 차지(1), 번호 갈래 표(2), 캡션 있음(29)
    let attributes = 2 << 3 | 2 << 8 | 1 << 14 | 4 << 15 | 2 << 18 | 1 << 21 | 2 << 26 | 1 << 29;
    let cell = |place: [u16; 4], width: i32, own: u16, list: i32, border: u16| {
        let mut out = shorts(&[1]);
        out.extend(ints(&[list]));
        out.extend(shorts(&[own]));
        out.extend(shorts(&place));
        out.extend(ints(&[width, 1000]));
        out.extend(shorts(&[510, 510, 141, 141, border]));
        out.extend(ints(&[width]));
        out.extend([0; 9]);
        out
    };
    let mut table = ints(&[2 | 1 << 2]);
    table.extend(shorts(&[2, 2, 0, 510, 510, 141, 141]));
    // 줄마다의 칸 수, 테두리, 영역 하나(첫 줄, 첫 열, 끝 줄, 끝 열, 테두리)
    table.extend(shorts(&[1, 2, 1, 1, 0, 0, 1, 0, 2]));
    let mut caption = shorts(&[1, 0, 0, 0]);
    caption.extend(ints(&[3, 8504]));
    caption.extend(shorts(&[850]));
    caption.extend(ints(&[6000]));
    caption.extend([0; 8]);
    let mut below = vec![(
        CONTROL,
        1,
        object(b"tbl ", attributes, [10, 20, 6000, 2000, 7], [283; 4], 77),
    )];
    below.push((LIST, 2, caption));
    below.extend(inner(2, "표 1"));
    below.push((77, 2, table));
    for (own, text) in [
        // 세로로 가운데(21번 비트), 제목 칸(2번 비트)
        (cell([0, 0, 2, 1], 6000, 1 << 2, 1 << 21, 2), "합친 칸"),
        (cell([0, 1, 1, 1], 2000, 1, 0, 1), "가"),
        // 세로쓰기(16번 비트), 한 줄로(19번 비트), 보이지 않는 테두리(1)
        (cell([1, 1, 1, 1], 4000, 1 << 1 | 1 << 3, 1 << 16 | 1 << 19, 1), "나"),
    ] {
        below.push((LIST, 2, own));
        below.extend(inner(2, text));
    }
    let read = rewritten_alike(11, b"tbl ", below);
    let table = read.table.unwrap();
    assert_eq!((table.rows, table.columns, table.cells.len()), (2, 2, 3));
    assert!(table.repeat_header && table.cells[0].header && table.cells[1].own_padding);
    assert_eq!(
        (table.cells[2].direction, table.cells[2].wrap),
        (TextDirection::Vertical, Wrap::Squeeze)
    );
}

/// 개체 요소: 이름 둘, 옮긴 거리, 겹, 판, 만들 때와 지금의 크기, 속성, 돌린 각도와 중심, 행렬
fn component(id: &[u8; 4], depth: u16, flags: u32, sizes: [i32; 4], steps: &[[f64; 6]]) -> Vec<u8> {
    let mut out = name(id);
    if depth == 0 {
        out.extend(name(id));
    }
    out.extend(ints(&[0, 0]));
    out.extend(shorts(&[depth, 1]));
    out.extend(ints(&sizes));
    out.extend(flags.to_le_bytes());
    out.extend(shorts(&[0]));
    out.extend(ints(&[sizes[2] / 2, sizes[3] / 2]));
    out.extend(shorts(&[steps.len() as u16 / 2]));
    out.extend(doubles(&steps.concat()));
    out
}

const STILL: [f64; 6] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
/// 세로로 문단(2)의 위, 가로로 종이의 가운데(1), 길이로 적은 크기, 글 앞으로(3), 번호 갈래 그림(1)
const GRAPHIC: i32 = 2 << 3 | 1 << 10 | 4 << 15 | 2 << 18 | 3 << 21 | 1 << 26;
/// 화살표가 없는 선에 한글이 적는 비트들: 끝은 평면(1), 가운데 크기(4)와 채움
const NO_ARROWS: u32 = 1 << 6 | 4 << 22 | 4 << 26 | 1 << 30 | 1 << 31;

/// 선(색, 굵기, 속성, 놓이는 쪽), 채우기 없음, 그림자, 고유 번호, 투명도 둘
fn looks(attributes: u32, fill: &[u8], shadow: [i32; 4], id: i32) -> Vec<u8> {
    let mut out = ints(&[0x0000_00FF, 56]);
    out.extend(attributes.to_le_bytes());
    out.push(1);
    out.extend(fill);
    out.extend(ints(&shadow));
    out.extend(ints(&[id]));
    out.extend([0, 0]);
    out
}

/// 묶음 안의 글상자와 선. 자리는 명세의 표 83~96과, 짝에서 확인한 `docs/layout-rules.md`의 것이다.
#[test]
fn 묶음과_글상자를_명세의_자리에_적는다() {
    let twice = [2.0, 0.0, 0.0, 0.0, 3.0, 0.0];
    let mut group = component(b"$con", 0, 1 << 16 | 1 << 19, [1000, 900, 1000, 900], &[STILL; 3]);
    group.extend(shorts(&[2]));
    group.extend([name(b"$rec"), name(b"$lin")].concat());
    group.extend(ints(&[11]));
    let mut boxed = component(
        b"$rec",
        1,
        1 << 19 | 1 << 24,
        [500, 300, 1000, 900],
        &[STILL, STILL, STILL, twice, STILL],
    );
    // 단색으로 채우고(1) 무늬가 없다. 끝의 1바이트가 채우기의 투명도다.
    let fill = [ints(&[1, 0x00CC_BBAA, -1, -1, 0]), vec![7]].concat();
    boxed.extend(looks(NO_ARROWS | 1, &fill, [4, 0x00B2_B2B2, 283, -283], 12));
    let mut text = shorts(&[1]);
    text.extend(ints(&[1 << 21]));
    text.extend(shorts(&[0, 283, 284, 285, 286]));
    text.extend(ints(&[934]));
    text.extend([0; 13]);
    let rectangle = [vec![20], ints(&[0, 0, 500, 0, 500, 300, 0, 300])].concat();
    let mut line = component(b"$lin", 1, 1 << 19, [100, 100, 100, 100], &[STILL; 5]);
    // 화살표(1)에서 시작해 원(5)으로 끝난다. 시작은 작고 길게(0×3+2), 끝은 크고 짧게(2×3+0)이고 비어 있다.
    let arrows = 1 << 6 | 1 << 10 | 5 << 16 | 2 << 22 | 6 << 26 | 1 << 30;
    line.extend(looks(arrows | 3, &ints(&[0, 0]), [0; 4], 13));
    let ends = [ints(&[0, 0, 100, 100]), shorts(&[1, 0])].concat();
    let mut below = vec![
        (
            CONTROL,
            1,
            object(b"gso ", GRAPHIC, [0, 0, 1000, 900, 0], [0; 4], 11 + 0x3FFF_FFFF),
        ),
        (COMPONENT, 2, group),
        (COMPONENT, 3, boxed),
        (LIST, 4, text),
    ];
    below.extend(inner(4, "글상자"));
    below.extend([(79, 4, rectangle), (COMPONENT, 3, line), (78, 4, ends)]);
    let read = rewritten_alike(11, b"gso ", below);
    let Some(Object::Shape(Shape {
        kind: ShapeKind::Group(children),
        id: 11,
        ..
    })) = read.object.as_deref()
    else {
        panic!("{:?}", read.object)
    };
    assert_eq!([children[0].id, children[1].id], [12, 13]);
    assert_eq!(children[0].text.unwrap().list, Some(0));
}

/// 자리는 명세의 표 94~103과, 파일에서 확인한 것(점마다 x와 y가 이어지고, 점의 수는 4바이트이며, 끝에 4바이트가 더 있다)이다.
#[test]
fn 도형마다의_좌표를_적는다() {
    // 두 끝, 종류(꺾은선 3에 화살표 하나 1), 이어진 도형과 접점 둘, 점의 수, 점과 종류
    let mut connector = ints(&[0, 0, 400, 300, 4, 11, 1, 0, 0, 2, 0, 0]);
    connector.extend(shorts(&[3]));
    connector.extend(ints(&[400, 300]));
    connector.extend(shorts(&[26]));
    connector.extend([0; 4]);
    let points = [0, 0, 10, 20, 30, 40];
    let arc = ints(&[1 << 1 | 2 << 2, 50, 50, 100, 50, 50, 100, 1, 2, 3, 4, 1, 2, 3, 4]);
    let details = [
        (b"$col", 78, connector),
        (b"$ell", 80, arc),
        (b"$arc", 81, [vec![1], ints(&points)].concat()),
        (b"$pol", 82, [ints(&[3]), ints(&points), vec![0; 4]].concat()),
        // 첫 조각은 곧고 둘째는 굽었다.
        (
            b"$cur",
            83,
            [ints(&[3]), ints(&points), vec![0, 1], vec![0; 4]].concat(),
        ),
    ];
    for (id, tag, detail) in details {
        let mut shape = component(id, 0, 1 << 19, [400, 300, 400, 300], &[STILL; 3]);
        // 연결선은 화살표(1)로 끝난다.
        let end = if id == b"$col" { 1 << 16 } else { 0 };
        shape.extend(looks(NO_ARROWS | end | 1, &ints(&[0, 0]), [0; 4], 21));
        let header = object(b"gso ", GRAPHIC, [0, 0, 400, 300, 0], [0; 4], 21 + 0x3FFF_FFFF);
        rewritten_alike(
            11,
            b"gso ",
            vec![(CONTROL, 1, header), (COMPONENT, 2, shape), (tag, 3, detail)],
        );
    }
}

fn picture(resource: u32) -> Shape {
    let size = Size {
        width: HwpUnit(750),
        height: HwpUnit(1500),
    };
    let point = |x: i32, y: i32| Point {
        x: HwpUnit(x),
        y: HwpUnit(y),
    };
    Shape {
        kind: ShapeKind::Picture(Box::new(Picture {
            image: Some(Image {
                resource: ResourceId(resource),
                brightness: -5,
                contrast: 10,
                effect: ImageEffect::Grayscale,
            }),
            corners: [point(0, 0), point(750, 0), point(750, 1500), point(0, 1500)],
            source: Some(size),
            alpha: 9,
            ..Picture::default()
        })),
        original: size,
        current: size,
        ..Shape::default()
    }
}

fn frame(width: i32, height: i32) -> Frame {
    Frame {
        width: Extent::Length(HwpUnit(width)),
        height: Extent::Length(HwpUnit(height)),
        margin: Sides::default(),
        as_character: true,
        affects_line_spacing: false,
        wrap: TextWrap::Square,
        flow: TextFlow::Both,
        horizontal: Position::default(),
        vertical: Position::default(),
        keep_in_page: false,
        allow_overlap: false,
        keep_with_anchor: false,
        numbering: None,
        z_order: 0,
        caption: None,
        description: String::new(),
        fixed_size: false,
        locked: false,
    }
}

fn drawn(shape: Shape) -> Control {
    let (width, height) = (shape.current.width.0, shape.current.height.0);
    Control {
        frame: Some(Box::new(frame(width, height))),
        object: Some(Box::new(Object::Shape(shape))),
        ..control(ControlKind::Shape)
    }
}

/// 열려 있는 문서에 그림을 더하면 새 스트림이 생기고, 그림 레코드(명세 표 107)의 71바이트째가 그 차례를 가리킨다.
#[test]
fn 새_그림을_파일에_담고_가리킨다() {
    let (file, _) = fresh(&document(vec![vec![paragraph("글")]]));
    let opened = read(&file).unwrap();
    let mut changed = opened.document.clone();
    let resources = Arc::make_mut(&mut changed.resources);
    for (extension, content) in [("jpg", &b"other"[..]), ("png", b"image")] {
        resources.push(Resource {
            extension: extension.into(),
            data: ResourceData::New(content.into()),
        });
    }
    let pictures = vec![drawn(picture(2)), drawn(picture(1))];
    let section_now = Arc::make_mut(&mut changed.sections[0]);
    section_now.paragraphs.push(Arc::new(holding("", pictures)));
    let (file, report) = save(&opened, &changed);
    assert_eq!(report.lost, [""; 0]);
    assert_eq!(validate(&file, None).unwrap(), []);
    assert_eq!(stream(&file, "/BinData/BIN0002.png").unwrap(), b"image");
    assert_eq!(stream(&file, "/BinData/BIN0001.jpg").unwrap(), b"other");
    let own = section(&file, 0);
    let mut expected = vec![0; 12];
    expected.extend(ints(&[0, 0, 750, 0, 750, 1500, 0, 1500]));
    // 자르지 않은 그림에는 원본 전체를 적는다.
    expected.extend(ints(&[0, 0, 750, 1500]));
    expected.extend(shorts(&[0; 4]));
    // 명암, 밝기, 회색조(1), 그림의 번호, 테두리의 투명도, 고유 번호
    expected.extend([10, 0xFB, 1, 2, 0, 0]);
    expected.extend(ints(&[FIRST_ID, 0, 750, 1500]));
    expected.push(9);
    assert_eq!(nth(&own, 85, 0), expected);
    // 짝이 없던 행렬에는 한글처럼 항등인 짝 하나를 적는다.
    let shape = component(
        b"$pic",
        0,
        1 << 19 | 1 << 26 | 1 << 29,
        [750, 1500, 750, 1500],
        &[STILL; 3],
    );
    let mut shape = shape;
    // 돌리기의 중심은 모델의 값(0, 0)이다.
    shape[8 + 34..8 + 42].fill(0);
    assert_eq!(nth(&own, COMPONENT, 0), shape);
    let ids: Vec<i32> = (0..2)
        .map(|index| i32::from_le_bytes(nth(&own, 85, index)[74..78].try_into().unwrap()))
        .collect();
    assert_eq!(ids, [FIRST_ID, FIRST_ID + 1]);
}

/// 한글이 저장한 개발용 문서에 늘 있는 것들. 값은 거기서 가장 흔한, 아무것도 정하지 않은 문서의 것이다.
#[test]
fn 새_파일에_한글이_늘_적는_뼈대가_있다() {
    let (file, _) = fresh(&document(vec![vec![paragraph("글")]]));
    let info = records(&stream(&file, "/DocInfo").unwrap());
    let (_, level, tracking) = info.iter().find(|own| own.0 == 32).unwrap();
    assert_eq!((*level, tracking.len(), tracking[0]), (1, 1032, 0x38));
    assert_eq!(
        stream(&file, "/Scripts/JScriptVersion").unwrap(),
        [1, 0, 0, 0, 0, 0, 0, 0]
    );
    let script = [vec![0; 16], vec![0xFF; 4]].concat();
    assert_eq!(stream(&file, "/Scripts/DefaultJScript").unwrap(), script);
    // 빈 뼈대는 다른 형식으로 바꿀 때 잃을 것이 아니다.
    let left: Vec<String> = read(&file).unwrap().inventory.left_behind().collect();
    assert_eq!(left, [""; 0]);
}

/// 본문이 가리키는 그림은 형식을 바꾸는 저장에서도 따라가고, 가리키지 않는 것은 빠진다.
#[test]
fn 본문의_그림을_새_문서로_옮긴다() {
    let mut original = document(vec![vec![holding("", vec![drawn(picture(2))])]]);
    let resources = Arc::make_mut(&mut original.resources);
    for content in [&b"unused"[..], b"used"] {
        resources.push(Resource {
            extension: "png".into(),
            data: ResourceData::New(content.into()),
        });
    }
    let (file, report) = fresh(&original);
    assert_eq!(report.lost, [""; 0]);
    assert_eq!(stream(&file, "/BinData/BIN0001.png").unwrap(), b"used");
    assert_eq!(nth(&section(&file, 0), 85, 0)[71..73], [1, 0]);
}

/// 저장소 밖의 차트는 OLE 저장소의 `OOXMLChartContents`로 들어간다. 저장소 앞의 4바이트는 그 길이다.
#[test]
fn 따로_둔_차트를_저장소에_넣는다() {
    let mut storage = cfb::CompoundFile::create(Cursor::new(vec![])).unwrap();
    storage.create_stream("/Contents").unwrap().write_all(b"old").unwrap();
    let storage = storage.into_inner().into_inner();
    let with_length = [&(storage.len() as u32).to_le_bytes()[..], &storage].concat();
    let shape = |resource| Shape {
        kind: ShapeKind::Embedded(Box::new(Embedded {
            resource,
            chart: Some(ResourceId(2)),
            ..Embedded::default()
        })),
        ..Shape::default()
    };
    let saved = |resource| {
        let mut original = document(vec![vec![holding("", vec![drawn(shape(resource))])]]);
        let resources = Arc::make_mut(&mut original.resources);
        for (extension, content) in [("ole", &with_length[..]), ("xml", b"<chart/>")] {
            resources.push(Resource {
                extension: extension.into(),
                data: ResourceData::New(content.into()),
            });
        }
        fresh(&original)
    };
    let (file, report) = saved(Some(ResourceId(1)));
    assert_eq!(report.lost, [""; 0]);
    let own = stream(&file, "/BinData/BIN0001.ole").unwrap();
    assert_eq!(own[..4], (own.len() as u32 - 4).to_le_bytes());
    let mut inside = cfb::CompoundFile::open(Cursor::new(&own[4..])).unwrap();
    for (name, expected) in [("/Contents", &b"old"[..]), ("/OOXMLChartContents", b"<chart/>")] {
        let mut data = vec![];
        inside.open_stream(name).unwrap().read_to_end(&mut data).unwrap();
        assert_eq!(data, expected);
    }
    let (_, report) = saved(None);
    assert!(report.lost.iter().any(|lost| lost.contains("차트")), "{report:?}");
}

/// 한글이 저장한 개발용 문서의 머리말 230개와 꼬리말 98개, 주석 2,531개의 꼴이다.
#[test]
fn 머리말과_주석과_번호와_단을_적는다() {
    // 짝수 쪽(1)의 꼬리말. 목록 머리에는 본문의 너비와 꼬리말의 높이가 있고 글이 아래(2)에 붙는다.
    let mut area = shorts(&[1]);
    area.extend(ints(&[2 << 21]));
    area.extend(shorts(&[0]));
    area.extend(ints(&[59528 - 8504 * 2, 4200]));
    area.resize(34, 0);
    let mut below = vec![(CONTROL, 1, [name(b"foot"), ints(&[1, 0])].concat()), (LIST, 2, area)];
    below.extend(inner(2, "꼬리"));
    let read = rewritten_alike(16, b"foot", below);
    let expected = HeaderFooter {
        edge: PageEdge::Bottom,
        pages: Pages::Even,
        vertical_alignment: CellAlignment::Bottom,
    };
    assert_eq!(read.setting, Some(Setting::HeaderFooter(expected)));

    // 주석의 머리에는 그 글에 든 자동 번호(종류 1, 로마 숫자, 위 첨자)의 번호와 장식이 다시 적힌다.
    let number = [
        name(b"atno"),
        ints(&[1 | 2 << 4 | 1 << 12]),
        shorts(&[7, 0x2A, 0x28, 0x29]),
    ]
    .concat();
    let mut head = ints(&[9 | LAST.cast_signed(), 1 << 18]);
    head.extend(shorts(&[0, 0, 1, 0, 0]));
    head.resize(24, 0);
    let id = [u16::from_be_bytes(*b"no"), u16::from_be_bytes(*b"at")];
    let note = [
        name(b"fn  "),
        ints(&[7]),
        shorts(&[0x28, 0x29, 0, 0]),
        ints(&[FIRST_ID]),
    ]
    .concat();
    let below = vec![
        (CONTROL, 1, note),
        (LIST, 2, [shorts(&[1]), vec![0; 14]].concat()),
        (PARA_HEADER, 2, head),
        (PARA_TEXT, 3, shorts(&[18, id[0], id[1], 0, 0, 0, 0, 18, 13])),
        (PARA_SHAPES, 3, ints(&[0, 0])),
        (CONTROL, 3, number),
    ];
    let read = rewritten_alike(17, b"fn  ", below);
    assert_eq!(read.setting, Some(Setting::Note(NoteKind::Footnote)));

    // 그림(3)의 번호를 5로, 쪽 아래 가운데(5)에 로마 숫자(2)로 줄표를 붙여서, 머리말·배경·쪽 번호를 감추기
    rewritten_alike(
        21,
        b"nwno",
        vec![(CONTROL, 1, [name(b"nwno"), ints(&[3]), shorts(&[5])].concat())],
    );
    let place = [name(b"pgnp"), ints(&[2 | 5 << 8]), shorts(&[0, 0, 0, 0x2D])].concat();
    rewritten_alike(21, b"pgnp", vec![(CONTROL, 1, place)]);
    rewritten_alike(
        21,
        b"pghd",
        vec![(CONTROL, 1, [name(b"pghd"), ints(&[1 | 1 << 4 | 1 << 5])].concat())],
    );

    // 배분(1) 두 단, 맞쪽(2), 같은 너비(12번 비트), 간격 850, 실선 0.12mm
    let equal = [
        shorts(&[1 | 2 << 2 | 2 << 10 | 1 << 12, 850, 0]),
        vec![1, 1, 0xFF, 0, 0, 0],
    ]
    .concat();
    rewritten_alike(2, b"cold", vec![(CONTROL, 1, [name(b"cold"), equal].concat())]);
    // 너비가 저마다인 두 단: 너비, 간격, 너비의 몫. `KTX-003.hwp`의 것이다.
    let each = [shorts(&[2 << 2, 0, 13722, 590, 18456, 0]), vec![0; 6]].concat();
    rewritten_alike(2, b"cold", vec![(CONTROL, 1, [name(b"cold"), each].concat())]);
}

/// 자리는 명세의 표 105와, 짝에서 확인한 것(기준선 뒤의 2바이트, 두 이름)이다. 여러 줄은 `\r\n`으로 나뉜다.
#[test]
fn 수식을_적는다() {
    let string = |text: &str| {
        let units: Vec<u16> = text.encode_utf16().collect();
        [shorts(&[units.len() as u16]), shorts(&units)].concat()
    };
    let attributes = 1 | 2 << 3 | 3 << 8 | 4 << 15 | 2 << 18 | 1 << 21 | 3 << 26;
    let mut equation = ints(&[1]);
    equation.extend(string("a over b\r\nc"));
    equation.extend(ints(&[1000, 0x0000_FF00]));
    equation.extend(shorts(&[86, 0]));
    equation.extend(string("Equation Version 60"));
    equation.extend(string("HYhwpEQ"));
    let read = rewritten_alike(
        11,
        b"eqed",
        vec![
            (
                CONTROL,
                1,
                object(b"eqed", attributes, [0, 0, 3000, 1200, 0], [56, 56, 0, 0], 77),
            ),
            (88, 2, equation),
        ],
    );
    let Some(Object::Equation(own)) = read.object.as_deref() else {
        panic!()
    };
    assert_eq!((own.script.as_str(), own.baseline), ("a over b\nc", 86));
}

/// 뜻을 모르는 비트와 바이트를 채운 원본에서 값 하나만 바꾸면, 그 값의 비트만 달라진다.
#[test]
fn 값_하나를_바꾸면_그_값만_바뀌고_모르는_값은_남는다() {
    let mut header = object(
        b"gso ",
        1 << 28 | 1 << 1 | GRAPHIC,
        [5, 6, 400, 300, 3],
        [1, 2, 3, 4],
        77,
    );
    header.truncate(44);
    header.extend(shorts(&[2, 0xAC00, 0xB098, 0xEEEE]));
    let mut shape = component(b"$rec", 0, 0xF << 16, [400, 300, 400, 300], &[STILL; 3]);
    shape.extend(looks(1 | 1 << 6, &ints(&[0, 0]), [0, 0x00C0_C0C0, 0, 0], 99));
    let extra = (87, 2, b"parameter".to_vec());
    let corners = [vec![0], ints(&[0, 0, 400, 0, 400, 300, 0, 300])].concat();
    let below = vec![
        (CONTROL, 1, header),
        extra,
        (COMPONENT, 2, shape),
        (87, 3, b"inside".to_vec()),
        (79, 3, corners),
    ];
    let own = [opening(), host(11, b"gso ", true, below)].concat();
    let opened = read(&with_section(&own)).unwrap();
    let changed = |change: &dyn Fn(&mut Control)| {
        let mut document = opened.document.clone();
        let paragraphs = &mut Arc::make_mut(&mut document.sections[0]).paragraphs;
        change(Arc::make_mut(&mut paragraphs[1]).control_mut(0).unwrap());
        let (file, report) = save(&opened, &document);
        assert_eq!(report.lost, [""; 0]);
        let written = section(&file, 0);
        assert_eq!(written.len(), own.len());
        let differs = |index: &usize| written[*index] != own[*index];
        let at: Vec<usize> = (0..own.len()).filter(differs).collect();
        let [at] = at[..] else { panic!("{at:?}") };
        let (new, old) = (&written[at].2, &own[at].2);
        assert_eq!(new.len(), old.len());
        let places = (0..old.len()).filter(|place| new[*place] != old[*place]);
        (own[at].0, places.map(|place| (place, new[place])).collect::<Vec<_>>())
    };
    // 어울림(0)에서 자리 차지(1)로: 21번 비트부터
    let wrap = changed(&|control| control.frame.as_mut().unwrap().wrap = TextWrap::TopAndBottom);
    let attributes = 1 << 28 | 1 << 1 | GRAPHIC;
    let expected = (attributes & !(7 << 21) | 1 << 21).to_le_bytes();
    assert_eq!(wrap, (CONTROL, vec![(6, expected[2])]));
    fn shape_of(control: &mut Control) -> &mut Shape {
        match control.object.as_deref_mut() {
            Some(Object::Shape(shape)) => shape,
            _ => panic!(),
        }
    }
    // 글자처럼 취급(0번 비트)과 같은 바이트에 모르는 비트(1번)가 있다.
    let inline = changed(&|control| control.frame.as_mut().unwrap().as_character = true);
    assert_eq!(inline, (CONTROL, vec![(4, attributes.to_le_bytes()[0] | 1)]));
    // 요소의 앞부분: 이름 둘 뒤 28바이트째의 뒤집기
    let flipped = changed(&|control| {
        shape_of(control).flip = Flip {
            horizontal: true,
            vertical: false,
        };
    });
    assert_eq!(flipped, (COMPONENT, vec![(8 + 28, 1)]));
    // 선의 굵기: 행렬 뒤 4바이트째
    let thick = changed(&|control| shape_of(control).line.as_mut().unwrap().width = HwpUnit(57));
    assert_eq!(thick, (COMPONENT, vec![(8 + 44 + 48 * 3 + 4, 57)]));
    let round = changed(&|control| {
        let ShapeKind::Rectangle { roundness, .. } = &mut shape_of(control).kind else {
            panic!()
        };
        *roundness = 50;
    });
    assert_eq!(round, (79, vec![(0, 50)]));
}

/// 줄을 더하고 칸을 지운 표에서, 남은 칸은 저마다의 모르는 값을 지닌 채 새 자리로 간다.
#[test]
fn 줄을_더하고_지운_표를_적는다() {
    let cell = |row: u16, unknown: u8| {
        let mut out = shorts(&[1, 0, 0, 0x0500, 0, row, 1, 1]);
        out.extend(ints(&[4000, 1000]));
        out.extend(shorts(&[0, 0, 0, 0, 1]));
        out.extend(ints(&[4000]));
        out.extend([unknown; 9]);
        out
    };
    let mut table = ints(&[1 << 26 | 2]);
    table.extend(shorts(&[2, 1, 0, 0, 0, 0, 0, 1, 1, 1, 0]));
    let attributes = 1 | 3 << 8 | 4 << 15 | 2 << 18 | 2 << 26;
    let header = object(b"tbl ", attributes, [0, 0, 4000, 2000, 0], [0; 4], 5);
    let mut below = vec![(CONTROL, 1, header), (77, 2, table), (LIST, 2, cell(0, 0xA0))];
    below.extend(inner(2, "첫 줄"));
    below.push((LIST, 2, cell(1, 0xB0)));
    below.extend(inner(2, "둘째 줄"));
    let own = [opening(), host(11, b"tbl ", true, below)].concat();
    let opened = read(&with_section(&own)).unwrap();
    let changed = |change: &dyn Fn(&mut Table, &mut Vec<List>)| {
        let mut document = opened.document.clone();
        let paragraphs = &mut Arc::make_mut(&mut document.sections[0]).paragraphs;
        let control = Arc::make_mut(&mut paragraphs[1]).control_mut(0).unwrap();
        change(control.table.as_deref_mut().unwrap(), &mut control.lists);
        let (file, report) = save(&opened, &document);
        assert_eq!(report.lost, [""; 0]);
        assert_eq!(validate(&file, None).unwrap(), []);
        section(&file, 0)
    };
    // 맨 앞에 줄을 하나 넣는다.
    let added = changed(&|table, lists| {
        table.rows = 3;
        table.cells.iter_mut().for_each(|cell| cell.row += 1);
        let first = Cell {
            row: 0,
            border_fill: Some(BorderFillId(3)),
            protected: true,
            ..table.cells[0].clone()
        };
        table.cells.insert(0, first);
        lists.insert(0, list(ListRole::Cell, "새 줄"));
    });
    let mut expected = ints(&[1 << 26 | 2]);
    expected.extend(shorts(&[3, 1, 0, 0, 0, 0, 0, 1, 1, 1, 1, 0]));
    assert_eq!(nth(&added, 77, 0), expected);
    let mut new = shorts(&[1, 0, 0, 2, 0, 0, 1, 1]);
    new.extend(ints(&[4000, 1000]));
    new.extend(shorts(&[0, 0, 0, 0, 3]));
    new.extend(ints(&[4000]));
    new.resize(47, 0);
    assert_eq!(nth(&added, LIST, 0), new);
    assert_eq!(nth(&added, LIST, 1), cell(1, 0xA0));
    assert_eq!(nth(&added, LIST, 2), cell(2, 0xB0));

    // 열을 더하면서 둘째 줄의 글을 통째로 바꾼다. 글까지 새것인 칸은 새 칸이라 모르는 값을 물려받지 않는다.
    let widened = changed(&|table, lists| {
        table.columns = 2;
        for at in [1, 3] {
            let beside = Cell {
                column: 1,
                row: at as u16 / 2,
                ..table.cells[0].clone()
            };
            table.cells.insert(at, beside);
            lists.insert(at, list(ListRole::Cell, "새 칸"));
        }
        lists[2] = list(ListRole::Cell, "바꾼 글");
    });
    assert_eq!(nth(&widened, LIST, 2)[7], 0);
    assert_eq!(&nth(&widened, LIST, 2)[38..], [0; 9]);

    // 첫 줄을 지운다. 둘째 줄이 첫 줄의 모르는 값을 물려받지 않는다.
    let removed = changed(&|table, lists| {
        table.rows = 1;
        table.cells.remove(0);
        table.cells[0].row = 0;
        lists.remove(0);
    });
    assert_eq!(nth(&removed, LIST, 0), cell(0, 0xB0));
    assert_eq!(removed.len(), own.len() - 4);
}

/// 라벨 용지는 표 레코드가 아니라 `CTRL_DATA`에 있다. 라벨이 있는 표를 고쳐도 표 레코드의 모르는 비트는 남는다.
#[test]
fn 라벨이_있는_표를_고쳐도_모르는_비트가_남는다() {
    let mut table = ints(&[1 << 26 | 2]);
    table.extend(shorts(&[1, 1, 0, 0, 0, 0, 0, 1, 1, 0]));
    let mut cell = shorts(&[1, 0, 0, 0, 0, 0, 1, 1]);
    cell.extend(ints(&[4000, 1000]));
    cell.extend(shorts(&[0, 0, 0, 0, 1]));
    cell.extend(ints(&[4000]));
    cell.resize(47, 0);
    // 맨 바깥 묶음 0x21B 안의 0x242에, 0x4000부터 부호 있는 수(4) 열하나
    let mut label = shorts(&[0x21B, 1, 0, 0x242, 0x8000, 0x242, 11, 0]);
    for (id, value) in (0x4000..).zip([3826, 1048, 28346, 8475, 708, 0, 2, 9, 0, 59528, 84188]) {
        label.extend(shorts(&[id, 4]));
        label.extend(ints(&[value]));
    }
    let header = object(
        b"tbl ",
        1 | 3 << 8 | 4 << 15 | 2 << 18 | 2 << 26,
        [0, 0, 4000, 1000, 0],
        [0; 4],
        5,
    );
    let mut below = vec![
        (CONTROL, 1, header),
        (87, 2, label.clone()),
        (77, 2, table),
        (LIST, 2, cell),
    ];
    below.extend(inner(2, "칸"));
    let own = [opening(), host(11, b"tbl ", true, below)].concat();
    let opened = read(&with_section(&own)).unwrap();
    let mut document = opened.document.clone();
    let paragraphs = &mut Arc::make_mut(&mut document.sections[0]).paragraphs;
    let control = Arc::make_mut(&mut paragraphs[1]).control_mut(0).unwrap();
    let table = control.table.as_deref_mut().unwrap();
    assert_eq!(table.label.map(|own| (own.columns, own.rows)), Some((2, 9)));
    table.rows = 2;
    let second = Cell {
        row: 1,
        ..table.cells[0].clone()
    };
    table.cells.push(second);
    control.lists.push(list(ListRole::Cell, "새 줄"));
    let (file, report) = save(&opened, &document);
    assert_eq!(report.lost, [""; 0]);
    let written = section(&file, 0);
    let mut expected = ints(&[1 << 26 | 2]);
    expected.extend(shorts(&[2, 1, 0, 0, 0, 0, 0, 1, 1, 1, 0]));
    assert_eq!(nth(&written, 77, 0), expected);
    assert_eq!(nth(&written, 87, 0), label);
}

/// 종류가 0이면 선이 없다. 그때 남아 있는 굵기와 색은 보이지 않으므로, 선을 그으면서 덮어도 잃은 것이 아니다.
#[test]
fn 없던_구분선을_그으면서_남은_굵기를_잃었다고_하지_않는다() {
    let mut own = [
        opening(),
        host(
            21,
            b"pghd",
            true,
            vec![(CONTROL, 1, [name(b"pghd"), ints(&[1])].concat())],
        ),
    ]
    .concat();
    // 미주 모양: 구분선의 종류, 굵기, 색
    let note = own.iter_mut().filter(|own| own.0 == 74).nth(1).unwrap();
    note.2[22..28].copy_from_slice(&[0, 6, 1, 2, 3, 0]);
    let opened = read(&with_section(&own)).unwrap();
    let mut document = opened.document.clone();
    let setup = &mut Arc::make_mut(&mut document.sections[0]).setup;
    assert_eq!(setup.endnotes.line, None);
    setup.endnotes.line = setup.footnotes.line;
    let (file, report) = save(&opened, &document);
    assert_eq!(report.lost, [""; 0]);
    // 각주의 구분선과 같다.
    assert_eq!(nth(&section(&file, 0), 74, 1)[22..], [1, 1, 0, 0, 0, 0]);
}

/// 그림의 테두리도 종류가 0이면 없는 것이다. 남아 있던 굵기를 덮으면서 테두리를 긋는다.
#[test]
fn 없던_그림_테두리를_그으면서_잃었다고_하지_않는다() {
    const PICTURE: u32 = 85;
    let mut original = document(vec![vec![paragraph(""), holding("", vec![drawn(picture(1))])]]);
    let own = Resource {
        extension: "png".into(),
        data: ResourceData::New(b"png"[..].into()),
    };
    original.resources = Arc::new(vec![own].into());
    let set = |document: &mut Document, line: Option<Line>| {
        let paragraphs = &mut Arc::make_mut(&mut document.sections[0]).paragraphs;
        let control = Arc::make_mut(&mut paragraphs[1]).control_mut(0).unwrap();
        match control.object.as_deref_mut() {
            Some(Object::Shape(shape)) => shape.line = line,
            _ => panic!(),
        }
    };
    set(&mut original, None);
    let (file, _) = fresh(&original);
    let mut records = section(&file, 0);
    // 색, 굵기, 속성의 차례다. 굵기 57과 끝 화살표가 남아 있다.
    let left = [ints(&[0x00FF_0000, 57]), (1u32 << 16 | 8 << 26).to_le_bytes().to_vec()].concat();
    let record = records.iter_mut().find(|own| own.0 == PICTURE).unwrap();
    record.2[..12].copy_from_slice(&left);
    let mut file = cfb::CompoundFile::open(Cursor::new(file)).unwrap();
    let mut own = file.create_stream("/BodyText/Section0").unwrap();
    own.write_all(&deflate(&bytes(&records))).unwrap();
    own.flush().unwrap();
    drop(own);
    let opened = read(&file.into_inner().into_inner()).unwrap();
    let mut document = opened.document.clone();
    let line = Line {
        kind: LineKind::Solid,
        width: HwpUnit(33),
        color: Color::BLACK,
        cap: LineCap::Flat,
        alignment: LineAlignment::Center,
        start: None,
        end: None,
        alpha: 0,
    };
    set(&mut document, Some(line));
    let (file, report) = save(&opened, &document);
    assert_eq!(report.lost, [""; 0]);
    let expected = [ints(&[0, 33]), (1 | NO_ARROWS).to_le_bytes().to_vec()].concat();
    assert_eq!(nth(&section(&file, 0), PICTURE, 0)[..12], expected);
}

/// 직접 정한 갈래가 아니면 한글은 적힌 쪽 번호를 쓰지 않는다. 그렇게 남아 있던 번호를 덮는 것은 잃는 것이 아니다.
#[test]
fn 쓰지_않던_쪽_번호를_덮으면서_잃었다고_하지_않는다() {
    let mut own = [
        opening(),
        host(
            21,
            b"pghd",
            true,
            vec![(CONTROL, 1, [name(b"pghd"), ints(&[1])].concat())],
        ),
    ]
    .concat();
    own[3].2[20..22].copy_from_slice(&[0x34, 0x12]);
    let opened = read(&with_section(&own)).unwrap();
    let mut document = opened.document.clone();
    let setup = &mut Arc::make_mut(&mut document.sections[0]).setup;
    assert_eq!(setup.start_numbers.page, None);
    setup.start_numbers.page = Some(5);
    let (file, report) = save(&opened, &document);
    assert_eq!(report.lost, [""; 0]);
    let mut expected = own.clone();
    expected[3].2[6] = 3 << 4;
    expected[3].2[20..22].copy_from_slice(&[5, 0]);
    assert_eq!(section(&file, 0), expected);

    // 거꾸로, 직접 정한다는 갈래(3)만 있고 번호가 0이면 정한 것이 없다. 홀수 쪽(2, docs/layout-rules.md의 「구역의 시작 쪽」)에서 시작하게 바꿔도 잃는 것이 없다.
    own[3].2[6] = 3 << 4;
    own[3].2[20..22].copy_from_slice(&[0, 0]);
    let opened = read(&with_section(&own)).unwrap();
    let mut document = opened.document.clone();
    let setup = &mut Arc::make_mut(&mut document.sections[0]).setup;
    assert_eq!((setup.start_numbers.page, setup.starts_on), (None, Pages::Every));
    setup.starts_on = Pages::Odd;
    let (file, report) = save(&opened, &document);
    assert_eq!(report.lost, [""; 0]);
    own[3].2[6] = 2 << 4;
    assert_eq!(section(&file, 0), own);
}

/// 종류가 0인 선과 화살표에 남아 있던 값, 글자처럼 취급한 개체의 비어 있는 크기 기준은 뜻이 없다. 선을 긋거나 개체를 떼어 놓으면서 덮어도 잃은 것이 아니고, 옆의 모르는 비트는 남는다.
#[test]
fn 뜻_없이_남은_값을_덮으면서_잃었다고_하지_않는다() {
    // 너비와 높이의 기준(15~19번 비트)이 비었고, 1번 비트는 뜻을 모른다.
    let attributes = 1 | 1 << 1 | 2 << 3 | 1 << 10 | 1 << 26;
    let header = object(b"gso ", attributes, [0, 0, 400, 300, 3], [0; 4], 77);
    let below = |line: u32| {
        let mut shape = component(b"$rec", 0, 0, [400, 300, 400, 300], &[STILL; 3]);
        shape.extend(looks(line, &ints(&[0, 0]), [0; 4], 99));
        let corners = [vec![0], ints(&[0, 0, 400, 0, 400, 300, 0, 300])].concat();
        let below = vec![(CONTROL, 1, header.clone()), (COMPONENT, 2, shape), (79, 3, corners)];
        [opening(), host(11, b"gso ", true, below)].concat()
    };
    let saved = |own: &[Record], change: &dyn Fn(&mut Control)| {
        let opened = read(&with_section(own)).unwrap();
        let mut document = opened.document.clone();
        let paragraphs = &mut Arc::make_mut(&mut document.sections[0]).paragraphs;
        change(Arc::make_mut(&mut paragraphs[1]).control_mut(0).unwrap());
        let (file, report) = save(&opened, &document);
        assert_eq!(report.lost, [""; 0]);
        let again = read(&file).unwrap().document;
        assert_eq!(
            again.sections[0].paragraphs[1].controls().next().unwrap().1.frame,
            document.sections[0].paragraphs[1].controls().next().unwrap().1.frame
        );
        section(&file, 0)
    };
    fn line_of(control: &mut Control) -> &mut Option<Line> {
        match control.object.as_deref_mut() {
            Some(Object::Shape(shape)) => &mut shape.line,
            _ => panic!(),
        }
    }
    let attributes_at = 8 + 44 + 48 * 3 + 8;
    let written = |records: &[Record]| {
        let own = nth(records, COMPONENT, 0);
        u32::from_le_bytes(own[attributes_at..attributes_at + 4].try_into().unwrap())
    };
    // 선은 없고(0) 끝 화살표의 갈래(16번 비트부터)와 큰 크기(26번 비트부터)가 남아 있다.
    let plain = Line {
        kind: LineKind::Solid,
        width: HwpUnit(33),
        color: Color::BLACK,
        cap: LineCap::Flat,
        alignment: LineAlignment::Center,
        start: None,
        end: None,
        alpha: 0,
    };
    let drawn = saved(&below(1 << 16 | 8 << 26), &|own| {
        assert_eq!(*line_of(own), None);
        *line_of(own) = Some(plain);
    });
    assert_eq!(written(&drawn), 1 | NO_ARROWS);
    // 화살표가 없는 선에 크기만 작게(0) 남아 있다.
    let arrow = Arrow {
        kind: ArrowKind::Arrow,
        filled: false,
        width: ArrowSize::Large,
        length: ArrowSize::Large,
    };
    let pointed = saved(&below(1 | 1 << 6), &|own| {
        line_of(own).as_mut().unwrap().end = Some(arrow)
    });
    assert_eq!(written(&pointed), 1 | 1 << 6 | 1 << 16 | 8 << 26);
    // 글자처럼 취급하지 않으면 길이라고 적어야 한다: 너비 4, 높이 2
    let own = below(1 | NO_ARROWS);
    let free = saved(&own, &|own| own.frame.as_mut().unwrap().as_character = false);
    let expected = attributes & !1 | 4 << 15 | 2 << 18;
    assert_eq!(nth(&free, CONTROL, 1)[4..8], expected.to_le_bytes());
}

/// 한글은 이름이 없는 누름틀에도 빈 이름을 적는다(`BlogForm_BookReview.hwp`의 누름틀 12개). 이름을 붙이면서 덮어도 잃은 것이 아니다.
#[test]
fn 이름_없는_누름틀에_이름을_붙인다() {
    let empty_name = shorts(&[0x21B, 1, 0, 0x4000, 1, 0]);
    let field = Field {
        kind: FieldKind::ClickHere,
        ..Field::default()
    };
    let mut own = paragraph("가");
    let [begin, end] = Control::new_pair(Setting::Field(field));
    own.insert_inline(1, Inline::Control(Arc::new(end)), None);
    own.insert_inline(0, Inline::Control(Arc::new(begin)), None);
    let (file, _) = fresh(&document(vec![vec![paragraph(""), own]]));
    let mut own = section(&file, 0);
    let at = own
        .iter()
        .position(|own| own.0 == CONTROL && own.2.starts_with(b"klc%"))
        .unwrap();
    own.insert(at + 1, (87, own[at].1 + 1, empty_name));
    let opened = read(&with_section(&own)).unwrap();
    let mut document = opened.document.clone();
    let paragraphs = &mut Arc::make_mut(&mut document.sections[0]).paragraphs;
    match &mut Arc::make_mut(&mut paragraphs[1]).control_mut(0).unwrap().setting {
        Some(Setting::Field(own)) => own.name = "성명".into(),
        own => panic!("{own:?}"),
    }
    let (file, report) = save(&opened, &document);
    assert_eq!(report.lost, [""; 0]);
    assert_eq!(
        nth(&section(&file, 0), 87, 0),
        shorts(&[0x21B, 1, 0, 0x4000, 1, 2, 0xC131, 0xBA85])
    );
}

/// 자리는 명세의 표 129~134와, 파일에서 확인한 것(주석의 구분선 길이는 4바이트)이다.
#[test]
fn 바뀐_구역_설정은_그_자리에만_적는다() {
    let own = [
        opening(),
        host(
            21,
            b"pghd",
            true,
            vec![(CONTROL, 1, [name(b"pghd"), ints(&[1])].concat())],
        ),
    ]
    .concat();
    let opened = read(&with_section(&own)).unwrap();
    let mut document = opened.document.clone();
    let changed = Arc::make_mut(&mut document.sections[0]);
    changed.page.left = HwpUnit(1000);
    // 넓게 쓰는 용지는 돌리기 전의 크기로 적힌다.
    (changed.page.width, changed.page.height) = (changed.page.height, changed.page.width);
    changed.setup.landscape = true;
    changed.setup.first_page.hide_header = true;
    changed.setup.start_numbers.page = Some(9);
    changed.setup.footnotes.beneath_text = true;
    changed.setup.borders.odd.as_mut().unwrap().border_fill = Some(BorderFillId(2));
    let (file, report) = save(&opened, &document);
    assert_eq!(report.lost, [""; 0]);
    let mut expected = own.clone();
    let mut set =
        |index: usize, at: usize, value: &[u8]| expected[index].2[at..at + value.len()].copy_from_slice(value);
    // 문단 머리, 글, 글자 모양 다음의 구역 정의부터
    set(3, 4, &[1]);
    // 번호를 직접 정한 갈래(3)는 속성의 20번 비트부터다. 이것이 아니면 한글은 적힌 번호를 쓰지 않는다.
    set(3, 6, &[3 << 4]);
    set(3, 20, &[9]);
    set(4, 8, &1000i32.to_le_bytes());
    set(4, 36, &[1]);
    set(5, 1, &[1 << 5]);
    set(9, 12, &[2]);
    assert_eq!(section(&file, 0), expected);
}

fn texts(document: &Document) -> Vec<Vec<String>> {
    let own = |section: &Arc<Section>| section.paragraphs.iter().map(|own| own.plain_text()).collect();
    document.sections.iter().map(own).collect()
}

/// 구역 수는 문서 속성(명세 표 14)의 첫 2바이트다.
#[test]
fn 구역을_더하고_지우고_옮긴다() {
    let sections = ["하나", "둘", "셋"].map(|text| vec![paragraph(text)]);
    let (file, _) = fresh(&document(sections.to_vec()));
    let opened = read(&file).unwrap();
    let count = |file: &[u8]| records(&stream(file, "/DocInfo").unwrap())[0].2[..2].to_vec();
    assert_eq!(count(&file), [3, 0]);
    let saved = |change: &dyn Fn(&mut Vec<Arc<Section>>)| {
        let mut document = opened.document.clone();
        change(&mut document.sections);
        let (file, report) = save(&opened, &document);
        assert_eq!(report.lost, [""; 0]);
        assert_eq!(validate(&file, None).unwrap(), []);
        file
    };
    let fewer = saved(&|sections| {
        sections.remove(1);
    });
    assert_eq!(count(&fewer), [2, 0]);
    assert!(stream(&fewer, "/BodyText/Section2").is_none());
    assert_eq!(texts(&read(&fewer).unwrap().document), [["하나"], ["셋"]]);
    // 옮기기만 한 구역의 내용은 그대로다.
    assert_eq!(section(&fewer, 1), section(&file, 2));

    let turned = saved(&|sections| sections.swap(0, 2));
    assert_eq!(texts(&read(&turned).unwrap().document), [["셋"], ["둘"], ["하나"]]);
    assert_eq!(section(&turned, 1), section(&file, 1));

    // 새 구역에는 구역 정의가 없어도 생기고, 편집 용지가 함께 적힌다.
    let more = saved(&|sections| {
        let mut own = Section::clone(&document(vec![vec![paragraph("새것")]]).sections[0]);
        own.page.left = HwpUnit(4321);
        sections.insert(1, Arc::new(own));
    });
    assert_eq!(count(&more), [4, 0]);
    assert_eq!(
        texts(&read(&more).unwrap().document),
        [["하나"], ["새것"], ["둘"], ["셋"]]
    );
    assert_eq!(nth(&section(&more, 1), 73, 0)[8..12], 4321i32.to_le_bytes());
    // 구역과 단을 나눈다는 표시
    assert_eq!(nth(&section(&more, 1), PARA_HEADER, 0)[11], 3);
}

fn masters(kinds: &[MasterPage]) -> Control {
    let texts = kinds
        .iter()
        .map(|kind| list(ListRole::MasterPage, &format!("{:?}", kind.pages)));
    Control {
        lists: texts.collect(),
        setting: Some(Setting::MasterPages(kinds.to_vec())),
        ..control(ControlKind::SectionStart)
    }
}

/// 표시(29~31번 비트)는 바탕쪽이 있는 한글 문서의 구역 80개, 구역 끝의 번호(3은 마지막 쪽, 4부터 1쪽)는 `exam_science`와 `exam_kor`, 겹침(22바이트째)은 `two-sections-2020`에서 확인했다.
#[test]
fn 바탕쪽을_쓰이는_쪽과_함께_적는다() {
    let of = |pages: MasterPages| MasterPage {
        pages,
        ..MasterPage::default()
    };
    let last = MasterPage {
        overlaps: true,
        ..of(MasterPages::Last)
    };
    // 파일에 적는 차례와 다르게 준다.
    let own = [
        of(MasterPages::At(2)),
        of(MasterPages::Odd),
        last,
        of(MasterPages::Even),
    ];
    let (file, report) = fresh(&document(vec![vec![
        holding("본문", vec![masters(&own)]),
        paragraph("끝"),
    ]]));
    assert_eq!(report.lost, [""; 0]);
    let written = section(&file, 0);
    assert_eq!(nth(&written, CONTROL, 0)[4..8], (1u32 << 30 | 1 << 31).to_le_bytes());
    let area = |code: u16, overlaps: u16| {
        let mut out = shorts(&[1, 0, 0, 0]);
        // 용지에서 네 여백과 머리말·꼬리말을 뺀 크기
        out.extend(ints(&[59528 - 8504 * 2, 84188 - 5668 - 4252 - 4252 - 4200]));
        out.extend(shorts(&[0, code, 0, overlaps]));
        out.resize(34, 0);
        out
    };
    let lists: Vec<(u32, Vec<u8>)> = written
        .iter()
        .filter(|own| own.0 == LIST)
        .map(|own| (own.1, own.2.clone()))
        .collect();
    assert_eq!(
        lists,
        [(2, area(0, 0)), (2, area(0, 0)), (1, area(3, 1)), (1, area(5, 0))]
    );
    let read = read(&file).unwrap().document;
    let (_, control) = read.sections[0].paragraphs[0].controls().next().unwrap();
    let expected = [
        of(MasterPages::Even),
        of(MasterPages::Odd),
        last,
        of(MasterPages::At(2)),
    ];
    assert_eq!(control.setting, Some(Setting::MasterPages(expected.to_vec())));
    // 하나뿐이면 그 표시만 켠다.
    let marks = |pages| {
        let (file, _) = fresh(&document(vec![vec![holding("본문", vec![masters(&[of(pages)])])]]));
        nth(&section(&file, 0), CONTROL, 0)[7]
    };
    let alone = [MasterPages::Every, MasterPages::Even, MasterPages::Odd].map(marks);
    assert_eq!(alone, [1 << 5, 1 << 6, 1 << 7]);
    let text: Vec<String> = control
        .lists
        .iter()
        .map(|list| list.paragraphs[0].plain_text())
        .collect();
    assert_eq!(text, ["Even", "Odd", "Last", "At(2)"]);
}

/// 메모는 문서의 마지막 구역 끝에 모여 있고(명세 3.2.3), 메모 필드의 머리 끝 4바이트가 그 번호다.
#[test]
fn 구역이_바뀌어도_메모는_마지막_구역에_있다() {
    let field = |number: i32| {
        let head = [name(b"%unk"), vec![0; 5], shorts(&[0]), ints(&[1, number])].concat();
        host(3, b"%%me", true, vec![(CONTROL, 1, head)])
    };
    let memo = |number: i32, text: &str| {
        let list = (LIST, 1, [shorts(&[1]), vec![0; 14]].concat());
        [vec![(93, 1, ints(&[number])), list], inner(1, text)].concat()
    };
    let (file, _) = fresh(&document(["하나", "둘"].map(|text| vec![paragraph(text)]).to_vec()));
    let mut package = cfb::CompoundFile::open(Cursor::new(file)).unwrap();
    let first = [opening(), field(1)].concat();
    let second = [opening(), field(2), memo(1, "첫 메모"), memo(2, "둘째 메모")].concat();
    for (index, own) in [first, second].iter().enumerate() {
        let mut stream = package.create_stream(format!("/BodyText/Section{index}")).unwrap();
        stream.write_all(&deflate(&bytes(own))).unwrap();
    }
    let opened = read(&package.into_inner().into_inner()).unwrap();
    let numbers = |file: &[u8], index: usize| -> Vec<Vec<u8>> {
        let own = section(file, index).into_iter().filter(|own| own.0 == 93);
        own.map(|own| own.2).collect()
    };
    let mut turned = opened.document.clone();
    turned.sections.swap(0, 1);
    let (file, report) = save(&opened, &turned);
    assert_eq!((report.lost, validate(&file, None).unwrap()), (vec![], vec![]));
    assert_eq!(
        (numbers(&file, 0), numbers(&file, 1)),
        (vec![], vec![ints(&[1]), ints(&[2])])
    );

    // 마지막 구역을 지우면 거기 달린 메모만 없어진다.
    let mut fewer = opened.document.clone();
    fewer.sections.pop();
    let (file, report) = save(&opened, &fewer);
    assert_eq!((report.lost, validate(&file, None).unwrap()), (vec![], vec![]));
    assert_eq!(numbers(&file, 0), [ints(&[1])]);
}

/// 이 형식에 자리가 없는 값은 가까운 값으로 적고, 그 값을 잃었다고 말한다.
#[test]
fn 담지_못하는_값은_잃었다고_말한다() {
    let lost = |control: Control| {
        let (_, report) = fresh(&document(vec![vec![holding("", vec![control])]]));
        report.lost
    };
    let table = |change: &dyn Fn(&mut Control)| {
        let mut own = Control {
            lists: vec![list(ListRole::Cell, "칸")],
            table: Some(Box::new(Table {
                rows: 1,
                columns: 1,
                cells: vec![Cell {
                    row_span: 1,
                    column_span: 1,
                    ..Cell::default()
                }],
                spacing: HwpUnit(0),
                padding: Sides::default(),
                border_fill: Some(BorderFillId(1)),
                zones: vec![],
                page_break: TableBreak::None,
                repeat_header: false,
                fixed: false,
                label: None,
            })),
            frame: Some(Box::new(frame(1000, 1000))),
            ..control(ControlKind::Table)
        };
        change(&mut own);
        lost(own)
    };
    assert_eq!(table(&|_| {}), [""; 0]);
    let wide = table(&|own| own.table.as_mut().unwrap().padding.left = HwpUnit(40000));
    assert_eq!(wide, ["구역 1 문단 1: 이 형식에 담기지 않는 표의 틀"]);
    let column = table(&|own| own.frame.as_mut().unwrap().vertical.area = Area::Column);
    assert_eq!(column, ["구역 1 문단 1: 이 형식에 담기지 않는 개체의 크기와 자리"]);
    // 글만 있고 틀이 없는 캡션, 틀만 있고 글이 없는 캡션
    let stray = table(&|own| own.lists.push(list(ListRole::Caption, "캡션")));
    assert_eq!(stray, ["구역 1 문단 1: 2번째 글을 놓을 자리"]);
    let silent = table(&|own| {
        own.frame.as_mut().unwrap().caption = Some(Caption {
            side: CaptionSide::Top,
            ..Caption::default()
        });
    });
    assert!(silent[0].contains("글이 없는 캡션"), "{silent:?}");
    // 칸의 수와 글의 수가 다른 표는 적을 수 없다.
    let broken = table(&|own| own.lists.clear());
    assert_eq!(broken, ["구역 1 문단 1: 원본이 없는 컨트롤 Table"]);

    let mut effects = picture(1);
    let ShapeKind::Picture(own) = &mut effects.kind else {
        panic!()
    };
    (own.has_effects, own.image) = (true, None);
    assert_eq!(lost(drawn(effects)), ["구역 1 문단 1: 그림의 효과"]);
    let front = MasterPage {
        in_front: true,
        ..MasterPage::default()
    };
    assert_eq!(
        lost(masters(&[front])),
        ["구역 1 문단 1: 본문의 글보다 앞에 놓는 바탕쪽"]
    );
}

/// 설명문과 칸의 이름은 원본 없이도 옮긴다. 모델에 없는 매개변수는 잃었다고 말한다.
#[test]
fn 설명문과_칸의_이름을_옮기고_모르는_매개변수는_말한다() {
    let opened = |text: &str| {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut header = object(b"gso ", GRAPHIC, [0, 0, 400, 300, 0], [0; 4], 9);
        header.truncate(44);
        header.extend(shorts(&[units.len() as u16]));
        header.extend(shorts(&units));
        let mut shape = component(b"$rec", 0, 1 << 19, [400, 300, 400, 300], &[STILL; 3]);
        shape.extend(looks(NO_ARROWS | 1, &ints(&[0, 0]), [0; 4], 9));
        let below = vec![(CONTROL, 1, header), (COMPONENT, 2, shape), (79, 3, vec![0; 33])];
        read(&with_section(&[opening(), host(11, b"gso ", true, below)].concat())).unwrap()
    };
    let own = opened("매출 그래프");
    let moved = |own: &Opened| {
        let document = &own.document;
        let (file, report) = write(document, &SettledLayout::default(), None, Some(&own.inventory)).unwrap();
        (read(&file).unwrap(), report.lost)
    };
    let (again, lost) = moved(&own);
    assert_eq!(lost, [""; 0]);
    let described = |own: &Opened| {
        let (_, control) = own.document.sections[0].paragraphs[1].controls().next().unwrap();
        control.frame.as_deref().unwrap().description.clone()
    };
    assert_eq!([described(&own), described(&again)], ["매출 그래프"; 2]);
    assert_eq!(save(&own, &own.document).1.lost, [""; 0]);
    // 필드 이름이 붙은 칸. 목록 머리 뒤에 표시 한 바이트와 이름을 담은 매개변수 묶음이 있다. 개발용 문서의 칸 4,935개가 그렇다.
    let mut header = shorts(&[1, 0, 0, 0, 0, 0, 1, 1]);
    header.extend(ints(&[4000, 1000]));
    header.extend(shorts(&[0, 0, 0, 0, 1]));
    header.extend(ints(&[4000]));
    header.extend([0xFF, 0x1B, 2, 1, 0, 0, 0, 0, 0x40, 1, 0]);
    header.extend(shorts(&[2, 0xC774, 0xB984]));
    header.resize(61, 0);
    let mut table = ints(&[0]);
    table.extend(shorts(&[1, 1, 0, 0, 0, 0, 0, 1, 1, 0]));
    let frame = object(b"tbl ", 1 | 4 << 15 | 2 << 18, [0, 0, 4000, 1000, 0], [0; 4], 5);
    // 매개변수 묶음 0x3003 안의 0x7001. 뜻을 모른다.
    let mut unknown = shorts(&[0x21B, 1, 0, 0x3003, 0x8000, 0x3003, 1, 0, 0x7001, 9]);
    unknown.extend(ints(&[1]));
    let mut below = vec![(CONTROL, 1, frame), (87, 2, unknown), (77, 2, table), (LIST, 2, header)];
    below.extend(inner(2, "칸"));
    let named = read(&with_section(&[opening(), host(11, b"tbl ", true, below)].concat())).unwrap();
    let (again, lost) = moved(&named);
    assert_eq!(lost, ["개체에 덧붙은 자료 1개"]);
    let cell = |own: &Opened| {
        let (_, control) = own.document.sections[0].paragraphs[1].controls().next().unwrap();
        control.table.as_deref().unwrap().cells[0].name.clone()
    };
    assert_eq!([cell(&named), cell(&again)], ["이름"; 2]);
    assert_eq!(save(&named, &named.document).1.lost, [""; 0]);
    // 개체를 지우면 설명문도 지운 것이다.
    let mut without = own.document.clone();
    Arc::make_mut(&mut without.sections[0]).paragraphs[1] = Arc::new(paragraph("지움"));
    assert_eq!(save(&own, &without).1.lost, [""; 0]);
}

/// 캡션 안에 든 표의 레코드를 바깥 표의 것으로 읽으면 표의 크기가 뒤바뀐다.
#[test]
fn 캡션에_든_표를_바깥_표로_읽지_않는다() {
    let cell = |text: &str| list(ListRole::Cell, text);
    let table = |rows: u16| {
        let row = |row| Cell {
            row,
            row_span: 1,
            column_span: 1,
            ..Cell::default()
        };
        Control {
            lists: (0..rows).map(|own| cell(&own.to_string())).collect(),
            table: Some(Box::new(Table {
                rows,
                columns: 1,
                cells: (0..rows).map(row).collect(),
                spacing: HwpUnit(0),
                padding: Sides::default(),
                border_fill: Some(BorderFillId(1)),
                zones: vec![],
                page_break: TableBreak::None,
                repeat_header: false,
                fixed: false,
                label: None,
            })),
            frame: Some(Box::new(frame(1000, 1000))),
            ..control(ControlKind::Table)
        }
    };
    let mut outer = table(2);
    outer.frame.as_mut().unwrap().caption = Some(Caption::default());
    outer.lists.push(List {
        role: ListRole::Caption,
        paragraphs: vec![Arc::new(holding("", vec![table(3)]))],
    });
    let (file, report) = fresh(&document(vec![vec![holding("", vec![outer])]]));
    assert_eq!(report.lost, [""; 0]);
    let read = read(&file).unwrap().document;
    let mut controls = read.sections[0].paragraphs[0].controls();
    let own = controls.find(|(_, own)| own.kind == ControlKind::Table).unwrap().1;
    assert_eq!(own.table.as_ref().unwrap().rows, 2);
}

/// 선의 놓이는 쪽은 도형에만 있다. 묶음을 돌린 각도와 가운데는 요소의 앞부분(32, 34바이트째)에 있다.
#[test]
fn 돌린_그림과_테두리를_적는다() {
    let mut own = picture(1);
    let ShapeKind::Picture(inside) = &mut own.kind else {
        panic!()
    };
    inside.image = None;
    own.rotation = Rotation {
        degrees: -30,
        center: Point {
            x: HwpUnit(375),
            y: HwpUnit(750),
        },
        turns_image: true,
    };
    own.placing = Placing::default();
    let line = |alignment| Line {
        kind: LineKind::Dash,
        width: HwpUnit(100),
        color: Color {
            red: 1,
            green: 2,
            blue: 3,
        },
        cap: LineCap::Round,
        alignment,
        start: None,
        end: None,
        alpha: 40,
    };
    own.line = Some(line(LineAlignment::Center));
    let (file, report) = fresh(&document(vec![vec![holding("", vec![drawn(own.clone())])]]));
    assert_eq!(report.lost, [""; 0]);
    let written = section(&file, 0);
    assert_eq!(
        nth(&written, COMPONENT, 0)[8 + 32..8 + 42],
        [shorts(&[0xFFE2]), ints(&[375, 750])].concat()
    );
    let data = nth(&written, 85, 0);
    assert_eq!(data[..8], [1, 2, 3, 0, 100, 0, 0, 0]);
    // 파선은 3이다. 명세는 2를 점선이라 하지만 한글은 HWPX에 `DOT`을 2, `DASH`를 3으로 적는다.
    assert_eq!((data[8], data[73]), (3, 40));
    own.line = Some(line(LineAlignment::Outside));
    let (_, report) = fresh(&document(vec![vec![holding("", vec![drawn(own)])]]));
    assert_eq!(report.lost, ["구역 1 문단 1: 이 형식에 담기지 않는 개체의 내용"]);
}

/// 깨진 파일에서 읽은 것을 고치거나 새로 써도 죽지 않는다. 바이트를 바꾸고 자르는 차례는 늘 같다.
#[test]
fn 망가진_개체를_고쳐_써도_패닉하지_않는다() {
    let shape = |id: &[u8; 4], depth: u16, detail: (u32, Vec<u8>)| {
        let mut own = component(
            id,
            depth,
            1 << 19,
            [400, 300, 400, 300],
            &vec![STILL; 3 + 2 * usize::from(depth)],
        );
        own.extend(looks(NO_ARROWS | 1, &ints(&[0, 0]), [0; 4], 21));
        let level = 2 + u32::from(depth);
        vec![(COMPONENT, level, own), (detail.0, level + 1, detail.1)]
    };
    let mut group = component(b"$con", 0, 1 << 16, [400, 300, 400, 300], &[STILL; 3]);
    group.extend(shorts(&[2]));
    group.extend([name(b"$cur"), name(b"$col")].concat());
    group.extend(ints(&[20]));
    let curve = [ints(&[3, 0, 0, 10, 20, 30, 40]), vec![0, 1], vec![0; 4]].concat();
    let connector = [ints(&[0, 0, 4, 3, 1, 0, 0, 0, 0, 1, 0, 0]), shorts(&[3]), vec![0; 4]].concat();
    let header = object(b"gso ", GRAPHIC, [0, 0, 400, 300, 0], [0; 4], 9);
    let mut grouped = vec![(CONTROL, 1, header.clone()), (COMPONENT, 2, group)];
    grouped.extend(shape(b"$cur", 1, (83, curve)));
    grouped.extend(shape(b"$col", 1, (78, connector)));
    let mut drawn = vec![(CONTROL, 1, header)];
    let pictured = component(b"$pic", 0, 1 << 19, [400, 300, 400, 300], &[STILL; 3]);
    drawn.extend([(COMPONENT, 2, pictured), (85, 3, vec![1; 91])]);
    let mut table = ints(&[1 << 26 | 2]);
    table.extend(shorts(&[1, 1, 0, 0, 0, 0, 0, 1, 1, 0]));
    let mut cell = shorts(&[1, 0, 0, 0, 0, 0, 1, 1]);
    cell.extend([1; 31]);
    let frame = object(b"tbl ", 1 | 4 << 15 | 2 << 18, [0, 0, 4000, 1000, 0], [0; 4], 5);
    let mut tabled = vec![(CONTROL, 1, frame), (77, 2, table), (LIST, 2, cell)];
    tabled.extend(inner(2, "칸"));
    let whole = [
        opening(),
        host(11, b"gso ", false, grouped),
        host(11, b"gso ", false, drawn),
        host(11, b"tbl ", true, tabled),
    ]
    .concat();
    // xorshift. 씨앗이 같으므로 실패하면 언제나 다시 난다.
    let mut seed = 0x2545_F491u32;
    let mut random = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % below.max(1)
    };
    let base = read(&with_section(&whole)).unwrap();
    assert_eq!(base.document.sections[0].paragraphs.len(), 4);
    let mut opened_count = 0;
    for _ in 0..1500 {
        let mut broken = whole.clone();
        for _ in 0..=random(3) {
            let at = random(broken.len());
            let data = &mut broken[at].2;
            match random(3) {
                0 => data.truncate(random(data.len() + 1)),
                _ if !data.is_empty() => {
                    let place = random(data.len());
                    data[place] = [0, 1, 0x7F, 0x80, 0xFF][random(5)];
                }
                _ => {}
            }
        }
        let Ok(opened) = read(&with_section(&broken)) else {
            continue;
        };
        opened_count += 1;
        let mut changed = opened.document.clone();
        let own = Arc::make_mut(&mut changed.sections[0]);
        own.page.left.0 ^= 1;
        for paragraph in &mut own.paragraphs {
            let paragraph = Arc::make_mut(paragraph);
            let places: Vec<usize> = paragraph.controls().map(|(at, _)| at).collect();
            for at in places {
                let control = paragraph.control_mut(at).unwrap();
                if let Some(frame) = &mut control.frame {
                    frame.z_order ^= 1;
                }
                if let Some(table) = &mut control.table {
                    table.fixed ^= true;
                    table.cells.iter_mut().for_each(|cell| cell.protected ^= true);
                }
                if let Some(Object::Shape(shape)) = control.object.as_deref_mut() {
                    shape.flip.vertical ^= true;
                    shape.placing = Placing::default();
                    match &mut shape.kind {
                        ShapeKind::Group(children) => {
                            children.reverse();
                            for child in children {
                                child.fill = Default::default();
                                match &mut child.kind {
                                    ShapeKind::Curve { segments, .. } => segments.clear(),
                                    ShapeKind::Connector { points, .. } => points.clear(),
                                    // 읽지 못한 것이 새 도형이 된다.
                                    kind => *kind = ShapeKind::Polygon(vec![Point::default()]),
                                }
                            }
                        }
                        ShapeKind::Picture(picture) => picture.alpha ^= 1,
                        _ => {}
                    }
                }
            }
        }
        for document in [&changed, &stripped(&opened.document)] {
            let written = write(document, &SettledLayout::default(), Some(&opened.source), None);
            // 쓴 것은 다시 열린다.
            read(&written.unwrap().0).unwrap();
        }
    }
    assert!(opened_count > 500, "{opened_count}");
}

#[test]
fn 캡션이_있는_개체는_29번_비트를_켜고_더하거나_빼면_따라간다() {
    let caption = Caption {
        side: CaptionSide::Bottom,
        width: HwpUnit(4000),
        gap: HwpUnit(850),
        over_margin: false,
        vertical_alignment: CellAlignment::Top,
    };
    let table_control = |with_caption: bool| Control {
        lists: if with_caption {
            vec![
                List {
                    role: ListRole::Cell,
                    paragraphs: vec![Arc::new(paragraph("칸"))],
                },
                List {
                    role: ListRole::Caption,
                    paragraphs: vec![Arc::new(paragraph("캡션"))],
                },
            ]
        } else {
            vec![List {
                role: ListRole::Cell,
                paragraphs: vec![Arc::new(paragraph("칸"))],
            }]
        },
        table: Some(Box::new(Table {
            rows: 1,
            columns: 1,
            cells: vec![Cell {
                row_span: 1,
                column_span: 1,
                width: HwpUnit(4000),
                height: HwpUnit(1000),
                border_fill: Some(BorderFillId(1)),
                ..Cell::default()
            }],
            spacing: HwpUnit::ZERO,
            padding: Sides::default(),
            border_fill: Some(BorderFillId(1)),
            zones: vec![],
            page_break: TableBreak::None,
            repeat_header: false,
            fixed: false,
            label: None,
        })),
        frame: Some(Box::new(Frame {
            width: Extent::Length(HwpUnit(4000)),
            height: Extent::Length(HwpUnit(1000)),
            caption: with_caption.then_some(caption),
            ..Frame::default()
        })),
        ..control(ControlKind::Table)
    };
    let bit29 = |bytes: &[u8]| {
        let recs = section(bytes, 0);
        let head = recs
            .iter()
            .find(|own| own.0 == CONTROL && own.2.starts_with(&name(b"tbl ")))
            .unwrap();
        u32::from_le_bytes(head.2[4..8].try_into().unwrap()) >> 29 & 1 == 1
    };

    // 새 표: 캡션이 있으면 29번 비트가 켜지고, 없으면 꺼진다.
    let with_doc = document(vec![vec![holding("", vec![table_control(true)])]]);
    let (bytes, report) = write(&with_doc, &SettledLayout::default(), None, None).unwrap();
    assert!(report.lost.is_empty(), "{:?}", report.lost);
    assert!(bit29(&bytes), "캡션이 있는 새 표에 29번 비트가 꺼져 있다");
    assert!(validate(&bytes, None).unwrap().is_empty());

    let without_doc = document(vec![vec![holding("", vec![table_control(false)])]]);
    let (bytes, report) = write(&without_doc, &SettledLayout::default(), None, None).unwrap();
    assert!(report.lost.is_empty(), "{:?}", report.lost);
    assert!(!bit29(&bytes), "캡션이 없는 새 표에 29번 비트가 켜져 있다");
    assert!(validate(&bytes, None).unwrap().is_empty());

    // 원본이 있는 표에 캡션을 더하면 29번 비트가 켜진다.
    let mut opened = read(&bytes).unwrap();
    let p = Arc::make_mut(&mut Arc::make_mut(&mut opened.document.sections[0]).paragraphs[0]);
    let at = p.controls().find(|(_, own)| own.kind == ControlKind::Table).unwrap().0;
    let tbl = p.control_mut(at).unwrap();
    tbl.frame.as_deref_mut().unwrap().caption = Some(caption);
    tbl.lists.push(List {
        role: ListRole::Caption,
        paragraphs: vec![Arc::new(paragraph("새 캡션"))],
    });
    let (added, report) = write(&opened.document, &SettledLayout::default(), Some(&opened.source), None).unwrap();
    assert!(report.lost.is_empty(), "{:?}", report.lost);
    assert!(bit29(&added), "캡션을 더한 표에 29번 비트가 꺼져 있다");
    assert!(validate(&added, None).unwrap().is_empty());

    // 원본이 있는 표에서 캡션을 빼면 29번 비트가 꺼진다.
    let mut opened = read(&added).unwrap();
    let p = Arc::make_mut(&mut Arc::make_mut(&mut opened.document.sections[0]).paragraphs[0]);
    let at = p.controls().find(|(_, own)| own.kind == ControlKind::Table).unwrap().0;
    let tbl = p.control_mut(at).unwrap();
    tbl.frame.as_deref_mut().unwrap().caption = None;
    tbl.lists.retain(|list| list.role != ListRole::Caption);
    let (removed, report) = write(&opened.document, &SettledLayout::default(), Some(&opened.source), None).unwrap();
    assert!(report.lost.is_empty(), "{:?}", report.lost);
    assert!(!bit29(&removed), "캡션을 뺀 표에 29번 비트가 켜져 있다");
    assert!(validate(&removed, None).unwrap().is_empty());
}

#[test]
fn 한_단에_각각_너비를_주어도_구분선이_밀리지_않는다() {
    let line = doocom_model::style::Border {
        kind: LineKind::Solid,
        width: 3,
        color: Color::BLACK,
    };
    let columns = Control {
        setting: Some(Setting::Columns(doocom_model::columns::Columns {
            kind: doocom_model::columns::ColumnKind::Normal,
            count: 1,
            widths: doocom_model::columns::ColumnWidths::each(vec![doocom_model::columns::ColumnWidth {
                width: 32768,
                gap: 0,
            }]),
            order: doocom_model::columns::ColumnOrder::FromLeft,
            line: Some(line),
        })),
        ..control(ControlKind::Columns)
    };
    let doc = document(vec![vec![holding("", vec![columns])]]);
    let (bytes, _) = write(&doc, &SettledLayout::default(), None, None).unwrap();
    let again = read(&bytes).unwrap();
    let found = again.document.sections[0].paragraphs[0]
        .controls()
        .find_map(|(_, own)| match &own.setting {
            Some(Setting::Columns(own)) => Some(own.line),
            _ => None,
        });
    assert_eq!(found, Some(Some(line)));
}

#[test]
fn 표_영역이_65535를_넘으면_잘라_적고_잃었다고_말한다() {
    let zone = doocom_model::table::Zone {
        first_row: 0,
        first_column: 0,
        last_row: 0,
        last_column: 0,
        border_fill: Some(BorderFillId(1)),
    };
    let table_ctrl = Control {
        lists: vec![list(ListRole::Cell, "칸")],
        table: Some(Box::new(Table {
            rows: 1,
            columns: 1,
            cells: vec![Cell {
                row_span: 1,
                column_span: 1,
                width: HwpUnit(3000),
                height: HwpUnit(1000),
                border_fill: Some(BorderFillId(1)),
                ..Cell::default()
            }],
            spacing: HwpUnit::ZERO,
            padding: Sides::default(),
            border_fill: Some(BorderFillId(1)),
            zones: vec![zone; usize::from(u16::MAX) + 1],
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
        ..control(ControlKind::Table)
    };
    let doc = document(vec![vec![holding("", vec![table_ctrl])]]);
    let (bytes, report) = write(&doc, &SettledLayout::default(), None, None).unwrap();
    assert!(
        report.lost.iter().any(|item| item.contains("표의 틀")),
        "{:?}",
        report.lost
    );
    assert!(validate(&bytes, None).unwrap().is_empty());
}

#[test]
fn 타원의_호는_둘째_시작과_끝도_같게_적는다() {
    let start = Point {
        x: HwpUnit(100),
        y: HwpUnit(200),
    };
    let end = Point {
        x: HwpUnit(300),
        y: HwpUnit(400),
    };
    let ellipse = Control {
        frame: Some(Box::new(Frame {
            width: Extent::Length(HwpUnit(2000)),
            height: Extent::Length(HwpUnit(1000)),
            ..Frame::default()
        })),
        object: Some(Box::new(Object::Shape(Shape {
            kind: ShapeKind::Ellipse {
                center: Point {
                    x: HwpUnit(500),
                    y: HwpUnit(500),
                },
                axes: [
                    Point {
                        x: HwpUnit(1000),
                        y: HwpUnit(500),
                    },
                    Point {
                        x: HwpUnit(500),
                        y: HwpUnit(1000),
                    },
                ],
                arc: Some(doocom_model::object::ArcRange {
                    kind: doocom_model::object::ArcKind::Pie,
                    start,
                    end,
                }),
            },
            original: Size {
                width: HwpUnit(2000),
                height: HwpUnit(1000),
            },
            current: Size {
                width: HwpUnit(2000),
                height: HwpUnit(1000),
            },
            ..Shape::default()
        }))),
        ..control(ControlKind::Shape)
    };
    let doc = document(vec![vec![holding("", vec![ellipse])]]);
    let (bytes, report) = write(&doc, &SettledLayout::default(), None, None).unwrap();
    assert!(report.lost.is_empty(), "{:?}", report.lost);
    let recs = section(&bytes, 0);
    let data = nth(&recs, 80, 0);
    assert_eq!(&data[44..52], &data[28..36]);
    assert_eq!(&data[52..60], &data[36..44]);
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
    let ctrl = Control {
        frame: Some(Box::new(Frame {
            width: Extent::Length(HwpUnit(1000)),
            height: Extent::Length(HwpUnit(1000)),
            ..Frame::default()
        })),
        object: Some(Box::new(Object::Shape(shape))),
        ..control(ControlKind::Shape)
    };
    let doc = document(vec![vec![holding("", vec![ctrl])]]);
    assert!(matches!(
        write(&doc, &SettledLayout::default(), None, None),
        Err(doocom_hwp5::WriteError::TooDeep)
    ));
}

#[test]
fn 테두리가_없는_표는_보이지_않는_테두리를_가리킨다() {
    let tbl = Control {
        lists: vec![list(ListRole::Cell, "칸")],
        table: Some(Box::new(Table {
            rows: 1,
            columns: 1,
            cells: vec![Cell {
                row_span: 1,
                column_span: 1,
                width: HwpUnit(3000),
                height: HwpUnit(1000),
                border_fill: None,
                ..Cell::default()
            }],
            spacing: HwpUnit::ZERO,
            padding: Sides::default(),
            border_fill: None,
            zones: vec![doocom_model::table::Zone {
                first_row: 0,
                first_column: 0,
                last_row: 0,
                last_column: 0,
                border_fill: None,
            }],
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
        ..control(ControlKind::Table)
    };
    let mut doc = document(vec![vec![holding("", vec![tbl])]]);
    // 보이지 않는 테두리가 모양 표에 없어도 새로 더해 가리켜야 한다.
    Arc::make_mut(&mut doc.styles).border_fills = vec![BorderFill {
        left: Some(doocom_model::style::Border {
            kind: LineKind::Solid,
            width: 1,
            color: Color::BLACK,
        }),
        ..BorderFill::default()
    }]
    .into();
    let (bytes, report) = write(&doc, &SettledLayout::default(), None, None).unwrap();
    assert!(report.lost.is_empty(), "{:?}", report.lost);
    assert_eq!(validate(&bytes, None).unwrap(), []);
}

#[test]
fn 표의_새_칸은_지운_칸의_비트를_물려받지_않는다() {
    let cell = |row| Cell {
        row,
        column: 0,
        row_span: 1,
        column_span: 1,
        width: HwpUnit(3000),
        height: HwpUnit(1000),
        border_fill: Some(BorderFillId(1)),
        ..Cell::default()
    };
    let tbl = Control {
        lists: vec![list(ListRole::Cell, "첫줄"), list(ListRole::Cell, "둘째줄")],
        table: Some(Box::new(Table {
            rows: 2,
            columns: 1,
            cells: vec![cell(0), cell(1)],
            spacing: HwpUnit::ZERO,
            padding: Sides::default(),
            border_fill: Some(BorderFillId(1)),
            zones: vec![],
            page_break: TableBreak::None,
            repeat_header: false,
            fixed: false,
            label: None,
        })),
        frame: Some(Box::new(Frame {
            width: Extent::Length(HwpUnit(3000)),
            height: Extent::Length(HwpUnit(2000)),
            ..Frame::default()
        })),
        ..control(ControlKind::Table)
    };
    let doc = document(vec![vec![holding("", vec![tbl])]]);
    let (mut file, _) = fresh(&doc);
    // 첫 칸의 목록 머리에 모르는 비트(7바이트째 0x80)를 켠다.
    let mut recs = section(&file, 0);
    recs.iter_mut().find(|own| own.0 == LIST).unwrap().2[7] |= 0x80;
    {
        let mut cfb = cfb::CompoundFile::open(Cursor::new(&mut file)).unwrap();
        let mut s = cfb.create_stream("/BodyText/Section0").unwrap();
        s.write_all(&deflate(&bytes(&recs))).unwrap();
        s.flush().unwrap();
    }
    let mut opened = read(&file).unwrap();
    let p = Arc::make_mut(&mut Arc::make_mut(&mut opened.document.sections[0]).paragraphs[0]);
    let at = p.controls().find(|(_, own)| own.kind == ControlKind::Table).unwrap().0;
    let tbl = p.control_mut(at).unwrap();
    // 첫 줄을 지우고 같은 자리에 새 칸을 넣으며 셋째 줄도 더한다.
    tbl.lists[0] = list(ListRole::Cell, "새칸");
    tbl.lists.push(list(ListRole::Cell, "셋째줄"));
    let t = tbl.table.as_deref_mut().unwrap();
    t.rows = 3;
    t.cells.push(cell(2));
    let (saved, report) = save(&opened, &opened.document);
    assert!(report.lost.is_empty(), "{:?}", report.lost);
    let recs = section(&saved, 0);
    let first_cell = recs.iter().find(|own| own.0 == LIST).unwrap();
    assert_eq!(first_cell.2[7] & 0x80, 0, "새 칸이 지운 칸의 모르는 비트를 물려받았다");
}

#[test]
fn 복사한_도형과_연결선은_새_번호를_받고_서로_가리킨다() {
    use doocom_model::object::{Joint, Link, Route};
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
        ..control(ControlKind::Shape)
    };
    let doc = document(vec![vec![holding("", vec![group])]]);
    let (file, _) = fresh(&doc);
    let mut opened = read(&file).unwrap();
    let copy = opened.document.sections[0].paragraphs[0]
        .controls()
        .find(|(_, own)| own.kind == ControlKind::Shape)
        .unwrap()
        .1
        .clone();
    let mut second = paragraph("");
    second.insert_inline(0, Inline::Control(copy), None);
    Arc::make_mut(&mut opened.document.sections[0])
        .paragraphs
        .push(Arc::new(second));
    let (saved, report) = save(&opened, &opened.document);
    assert!(report.lost.is_empty(), "{:?}", report.lost);
    assert_eq!(validate(&saved, None).unwrap(), []);
    let again = read(&saved).unwrap();
    let shapes: Vec<&Shape> = again.document.sections[0]
        .paragraphs
        .iter()
        .map(|p| {
            let (_, own) = p.controls().find(|(_, own)| own.kind == ControlKind::Shape).unwrap();
            match own.object.as_deref() {
                Some(Object::Shape(own)) => own,
                _ => panic!("도형이 없다"),
            }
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
    // 컨트롤 머리의 고유 번호도 겹치지 않는다.
    let recs = section(&saved, 0);
    let ctrl_ids: Vec<u32> = recs
        .iter()
        .filter(|own| own.0 == CONTROL && own.2.starts_with(&name(b"gso ")))
        .map(|own| u32::from_le_bytes(own.2[36..40].try_into().unwrap()))
        .collect();
    assert_eq!(ctrl_ids.len(), 2);
    assert_ne!(ctrl_ids[0], ctrl_ids[1]);
}

#[test]
fn 글이_없는_글상자에는_글상자_표시를_켜지_않는다() {
    let shape = Control {
        frame: Some(Box::new(Frame {
            width: Extent::Length(HwpUnit(1000)),
            height: Extent::Length(HwpUnit(1000)),
            ..Frame::default()
        })),
        object: Some(Box::new(Object::Shape(Shape {
            kind: ShapeKind::Rectangle {
                corners: Default::default(),
                roundness: 0,
            },
            text: Some(doocom_model::object::TextBox {
                list: None,
                margin: Sides::default(),
                width: HwpUnit(1000),
                vertical_alignment: CellAlignment::Top,
                direction: TextDirection::Horizontal,
                wrap: Wrap::Break,
            }),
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
        ..control(ControlKind::Shape)
    };
    let doc = document(vec![vec![holding("", vec![shape])]]);
    let (bytes, report) = write(&doc, &SettledLayout::default(), None, None).unwrap();
    assert!(
        report.lost.iter().any(|item| item.contains("글을 읽지 못한 글상자")),
        "{:?}",
        report.lost
    );
    assert_eq!(validate(&bytes, None).unwrap(), []);
}

/// 줄 정보가 없던 문단에서 컨트롤을 고치면, 새 줄 정보를 끼울 자리와 컨트롤을 바꿀 자리가 같은 바이트에서 시작한다.
#[test]
fn 줄이_없던_문단의_그림을_고치고_줄도_적는다() {
    let (file, _) = fresh(&document(vec![vec![
        paragraph("앞"),
        holding("글", vec![drawn(picture(0))]),
    ]]));
    let opened = read(&file).unwrap();
    assert!(opened.stored_layout.lines.is_empty());
    let mut document = opened.document.clone();
    let own = Arc::make_mut(&mut Arc::make_mut(&mut document.sections[0]).paragraphs[1]);
    let at = own.controls().find(|(_, own)| own.object.is_some()).unwrap().0;
    own.control_mut(at).unwrap().frame.as_deref_mut().unwrap().z_order = 7;
    let line = stored_layout::Line {
        start: 0,
        top: HwpUnit::ZERO,
        height: HwpUnit(1000),
        text_height: HwpUnit(1000),
        baseline: HwpUnit(850),
        spacing: HwpUnit(600),
        left: HwpUnit::ZERO,
        width: HwpUnit(10000),
        flags: 0,
    };
    let settled = SettledLayout {
        lines: [(ParagraphPath::body(0, 1), Arc::from([line]))].into(),
    };
    let (saved, report) = write(&document, &settled, Some(&opened.source), Some(&opened.inventory)).unwrap();
    assert_eq!(report.lost, [""; 0]);
    let again = read(&saved).unwrap();
    let own = &again.document.sections[0].paragraphs[1];
    let (_, drawn) = own.controls().find(|(_, own)| own.object.is_some()).unwrap();
    assert_eq!(drawn.frame.as_deref().unwrap().z_order, 7);
    assert_eq!(again.stored_layout.lines[&own.source.unwrap()][0].height, HwpUnit(1000));
}

/// 캡션의 목록 머리에서도 세로 정렬은 칸과 같은 21번 비트부터다.
#[test]
fn 캡션의_세로_정렬을_읽고_적는다() {
    let cell = |place: [u16; 4], width: i32, own: u16, list: i32, border: u16| {
        let mut out = shorts(&[1]);
        out.extend(ints(&[list]));
        out.extend(shorts(&[own]));
        out.extend(shorts(&place));
        out.extend(ints(&[width, 1000]));
        out.extend(shorts(&[510, 510, 141, 141, border]));
        out.extend(ints(&[width]));
        out.extend([0; 9]);
        out
    };
    let attributes = 2 << 3 | 4 << 15 | 2 << 18 | 1 << 26 | 1 << 29;
    let mut table = ints(&[2]);
    table.extend(shorts(&[1, 1, 0, 0, 0, 0, 0, 1, 1, 0]));
    let mut caption = shorts(&[1, 0, 1 << 5, 0]);
    caption.extend(ints(&[0, 8504]));
    caption.extend(shorts(&[850]));
    caption.extend(ints(&[1000]));
    caption.extend([0; 8]);
    let mut below = vec![(
        CONTROL,
        1,
        object(b"tbl ", attributes, [0, 0, 1000, 500, 0], [0; 4], 77),
    )];
    below.push((LIST, 2, caption));
    below.extend(inner(2, "표"));
    below.push((77, 2, table));
    below.push((LIST, 2, cell([0, 0, 1, 1], 1000, 0, 0, 1)));
    below.extend(inner(2, "칸"));
    let read = rewritten_alike(11, b"tbl ", below);
    let caption = read.frame.unwrap().caption.unwrap();
    assert_eq!(
        (caption.side, caption.vertical_alignment),
        (CaptionSide::Left, CellAlignment::Center)
    );
}

/// 속성의 19번 비트. 두 형식의 짝에서 돌린 개체 29개가 모두 HWPX의 `rotateimage`와 같다.
#[test]
fn 그림도_함께_돌리는지를_읽고_적는다() {
    for turns_image in [false, true] {
        let mut own = picture(1);
        let ShapeKind::Picture(inside) = &mut own.kind else {
            panic!()
        };
        inside.image = None;
        own.rotation = Rotation {
            degrees: 30,
            turns_image,
            ..Rotation::default()
        };
        let (file, report) = fresh(&document(vec![vec![holding("", vec![drawn(own)])]]));
        assert_eq!(report.lost, [""; 0]);
        let written = section(&file, 0);
        let flags = u32::from_le_bytes(nth(&written, COMPONENT, 0)[8 + 28..8 + 32].try_into().unwrap());
        assert_eq!(flags >> 19 & 1 == 1, turns_image);
        let read = read(&file).unwrap().document;
        let (_, control) = read.sections[0].paragraphs[0].controls().last().unwrap();
        let Some(Object::Shape(shape)) = control.object.as_deref() else {
            panic!()
        };
        assert_eq!(shape.rotation.turns_image, turns_image);
    }
}
