//! 원본이 없는 문서를 두 형식으로 쓴다. 형식 crate는 서로를 부를 수 없어서 여기서 견준다.

#![allow(clippy::unwrap_used)]

use doocom_geom::{color::Color, unit::HwpUnit};
use doocom_model::{
    columns::Columns,
    document::{Document, PageSetup, Section},
    document_setup::{Compatibility, DocumentSetup, FirstNumbers, ForbiddenCharacters},
    information::{Information, Timestamp},
    paragraph::{Control, ControlKind, Inline, Paragraph, Setting, Tab},
    resource::{Resource, ResourceData},
    save::{SaveReport, with_contents},
    section_setup::SectionSetup,
    stored_layout::SettledLayout,
    style::*,
};
use std::sync::Arc;

fn page() -> PageSetup {
    // A4, 한글이 새 문서에 주는 여백
    let [width, height, left, right, top, bottom, header, footer] =
        [59528, 84186, 8504, 8504, 5668, 4252, 4252, 4252].map(HwpUnit);
    PageSetup {
        width,
        height,
        left,
        right,
        top,
        bottom,
        header,
        footer,
        gutter: HwpUnit::ZERO,
    }
}

fn styles() -> Styles {
    let mut styles = Styles::default();
    for fonts in &mut styles.fonts.0 {
        fonts.push(FontFace {
            name: "함초롬바탕".into(),
            kind: FontKind::TrueType,
            substitute: None,
        });
    }
    styles.char_shapes.push(CharShape::default());
    styles.char_shapes.push(CharShape {
        size: HwpUnit(1600),
        bold: true,
        color: Color {
            red: 200,
            green: 0,
            blue: 0,
        },
        ..CharShape::default()
    });
    styles.para_shapes.push(ParaShape::default());
    styles.para_shapes.push(ParaShape {
        alignment: Alignment::Center,
        ..ParaShape::default()
    });
    styles.border_fills.push(BorderFill::default());
    styles.tab_stops.push(TabStops::default());
    styles.numberings.push(Numbering {
        start: 0,
        levels: vec![NumberingLevel::default(); 7],
    });
    styles.named.push(NamedStyle {
        name: "바탕글".into(),
        english_name: "Normal".into(),
        language: 1042,
        ..NamedStyle::default()
    });
    styles
}

fn paragraph(text: &str, para: u32, char: u32) -> Arc<Paragraph> {
    let mut paragraph = Paragraph::new(ParaShapeId(para), StyleId(0), CharShapeId(char));
    paragraph.insert_text(0, text, None);
    Arc::new(paragraph)
}

fn document(sections: Vec<Vec<Arc<Paragraph>>>) -> Document {
    let section = |paragraphs| {
        Arc::new(Section {
            page: page(),
            setup: SectionSetup::default(),
            outline: Some(NumberingId(1)),
            paragraphs,
            source: None,
        })
    };
    Document {
        sections: sections.into_iter().map(section).collect(),
        styles: Arc::new(styles()),
        ..Document::default()
    }
}

/// 두 형식으로 써서 다시 읽은 것
fn both(document: &Document, settled: &SettledLayout) -> [(Document, SaveReport); 2] {
    let (hwpx, one) = doocom_hwpx::write(document, settled, None, None).unwrap();
    let (hwp, two) = doocom_hwp5::write(document, settled, None, None).unwrap();
    [
        (doocom_hwpx::read(&hwpx).unwrap().document, one),
        (doocom_hwp5::read(&hwp).unwrap().document, two),
    ]
}

#[test]
fn 새_문서가_두_형식으로_저장되고_같은_뜻으로_열린다() {
    let mut second = Paragraph::clone(&paragraph("둘째\t문단", 0, 0));
    second.insert_inline(
        0,
        Inline::Tab(Tab {
            width: HwpUnit(4000),
            leader: 0,
            kind: 1,
            source: None,
        }),
        None,
    );
    let first = vec![paragraph("제목입니다 😀", 1, 1), Arc::new(second)];
    let original = document(vec![first, vec![paragraph("둘째 구역", 0, 0)]]);
    for (read, report) in both(&original, &SettledLayout::default()) {
        assert_eq!(report.lost, Vec::<String>::new());
        assert_eq!(read.styles.differences(&original.styles), Vec::<&str>::new());
        assert_eq!(read.sections.len(), 2);
        for (read, original) in read.sections.iter().zip(&original.sections) {
            assert_eq!((read.page, read.outline), (original.page, original.outline));
            let texts = |section: &Section| -> Vec<_> {
                let own = section.paragraphs.iter();
                own.map(|p| (p.plain_text(), p.para_shape, p.style, p.shape_at(p.len())))
                    .collect()
            };
            assert_eq!(texts(read), texts(original));
            // 첫 문단에는 한글이 꼭 있어야 여는 구역 설정과 단 설정이 생긴다.
            let kinds: Vec<_> = read.paragraphs[0].inlines().iter().take(2).collect();
            let is = |inline: &Inline, kind| matches!(inline, Inline::Control(c) if c.kind == kind);
            assert!(is(kinds[0], ControlKind::SectionStart) && is(kinds[1], ControlKind::Columns));
        }
    }
}

/// 1번 테두리에 선이 있는 문서를 바꾸니 원본에 없던 쪽 테두리가 생겼다(`2010-01-06.hwp`를 한컴 뷰어로 본 것).
#[test]
fn 새_문서의_쪽에는_테두리가_없다() {
    let (hwpx, _) = doocom_hwpx::write(
        &document(vec![vec![paragraph("가", 0, 0)]]),
        &SettledLayout::default(),
        None,
        None,
    )
    .unwrap();
    let mut text = String::new();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&hwpx)).unwrap();
    std::io::Read::read_to_string(&mut zip.by_name("Contents/section0.xml").unwrap(), &mut text).unwrap();
    assert_eq!(text.matches(r#"<hp:pageBorderFill"#).count(), 3);
    // 이 문서의 1번 테두리에는 선도 채움도 없다.
    assert_eq!(text.matches(r#"borderFillIDRef="1""#).count(), 3);
}

#[test]
fn 문단이_없는_구역에는_빈_문단이_생긴다() {
    for (read, _) in both(&document(vec![vec![]]), &SettledLayout::default()) {
        assert_eq!(read.sections[0].paragraphs.len(), 1);
    }
}

#[test]
fn 구역이_없는_문서는_거절한다() {
    let empty = document(vec![]);
    assert!(doocom_hwpx::write(&empty, &SettledLayout::default(), None, None).is_err());
    assert!(doocom_hwp5::write(&empty, &SettledLayout::default(), None, None).is_err());
}

#[test]
fn 형식을_바꾸면_옮기지_못한_것을_말한다() {
    let mut original = document(vec![vec![paragraph("가나", 0, 0)]]);
    // 실제로 연 문서가 되게 한 번 저장했다 읽는다.
    let (bytes, _) = doocom_hwp5::write(&original, &SettledLayout::default(), None, None).unwrap();
    let opened = doocom_hwp5::read(&bytes).unwrap();
    original = opened.document;
    let foreign = Inline::Control(Arc::new(Control {
        kind: ControlKind::Table,
        pair: None,
        source: original.sections[0].source,
        lists: vec![],
        table: None,
        frame: None,
        object: None,
        setting: None,
    }));
    let section = Arc::make_mut(&mut original.sections[0]);
    let mut body = Paragraph::clone(&section.paragraphs[0]);
    body.insert_inline(3, foreign, None);
    section.paragraphs[0] = Arc::new(body);
    let mut inventory = opened.inventory;
    inventory.add("스트림 /BinData/BIN0001.png");
    let (bytes, report) = doocom_hwpx::write(&original, &SettledLayout::default(), None, Some(&inventory)).unwrap();
    assert_eq!(
        report.lost,
        [
            "스트림 /BinData/BIN0001.png 1개",
            "구역 1 문단 1: 원본이 없는 컨트롤 Table",
        ]
    );
    let read = doocom_hwpx::read(&bytes).unwrap().document;
    assert_eq!(read.sections[0].paragraphs[0].plain_text(), "가나");
}

fn replace_part(bytes: &[u8], part: &str, edit: impl Fn(String) -> String) -> Vec<u8> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for index in 0..zip.len() {
        let mut file = zip.by_index(index).unwrap();
        let name = file.name().unwrap().into_owned();
        let mut data = vec![];
        std::io::Read::read_to_end(&mut file, &mut data).unwrap();
        if name == part {
            data = edit(String::from_utf8(data).unwrap()).into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut out, &data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

/// 이 문서를 HWPX로 쓰고 한 파트를 고친 것을 열어, HWP로 바꾼 결과와 잃은 것
fn convert_edited(document: &Document, part: &str, edit: impl Fn(String) -> String) -> (Document, Vec<String>) {
    let none = SettledLayout::default();
    let (bytes, _) = doocom_hwpx::write(document, &none, None, None).unwrap();
    let opened = doocom_hwpx::read(&replace_part(&bytes, part, edit)).unwrap();
    let (saved, report) = doocom_hwp5::write(&opened.document, &none, None, Some(&opened.inventory)).unwrap();
    (doocom_hwp5::read(&saved).unwrap().document, report.lost)
}

#[test]
fn 문서_정보를_두_형식으로_옮긴다() {
    let mut original = document(vec![vec![paragraph("A", 0, 0)]]);
    original.information = Arc::new(Information {
        title: "제목 <하나>".into(),
        subject: "주제".into(),
        author: "성진".into(),
        date: "2026년 12월 24일".into(),
        keywords: "하나, 둘".into(),
        comments: "첫 줄\n둘째 줄".into(),
        last_saved_by: "다른 사람".into(),
        created: Some(Timestamp(1_798_119_659)),
        modified: Some(Timestamp(-1)),
    });
    for (read, report) in both(&original, &SettledLayout::default()) {
        assert_eq!((&read.information, report.lost), (&original.information, vec![]));
    }
}

/// 단 설정을 두 번째 자리에 끼우면 이모지의 두 단위 사이에 들어가 글자가 깨졌다.
#[test]
fn 구역_설정이_맨_앞이_아니어도_글자가_깨지지_않는다() {
    let original = document(vec![vec![paragraph("뒤", 0, 0)]]);
    let (read, _) = convert_edited(&original, "Contents/section0.xml", |xml| {
        let start = xml.find("<hp:ctrl>").unwrap();
        let end = xml.find("</hp:ctrl>").unwrap() + "</hp:ctrl>".len();
        let without = format!("{}{}", &xml[..start], &xml[end..]);
        without.replacen("<hp:secPr", "<hp:t>😀</hp:t><hp:secPr", 1)
    });
    assert_eq!(read.sections[0].paragraphs[0].plain_text(), "😀뒤");
}

#[test]
fn 탭의_속성을_잃으면_말한다() {
    let original = document(vec![vec![paragraph("A\tB", 0, 0)]]);
    let (_, lost) = convert_edited(&original, "Contents/section0.xml", |xml| {
        xml.replace("<hp:tab ", r#"<hp:tab vendor="x" "#)
    });
    assert!(lost.iter().any(|what| what.contains("탭에 덧붙은 속성")), "{lost:?}");
}

fn picture_fill(resource: u32) -> BorderFill {
    let image = Image {
        resource: ResourceId(resource),
        brightness: 0,
        contrast: 0,
        effect: ImageEffect::Original,
    };
    let image = Some(ImageFill {
        image,
        alpha: 0,
        mode: 0,
    });
    BorderFill {
        fill: Fill {
            image,
            ..Fill::default()
        },
        ..BorderFill::default()
    }
}

fn picture(bytes: &[u8]) -> Resource {
    Resource {
        extension: "png".into(),
        data: ResourceData::New(bytes.into()),
    }
}

/// 테두리마다 그 채우기가 가리키는 그림의 내용
fn pictures(document: &Document) -> Vec<Option<Vec<u8>>> {
    let fills = document.styles.border_fills.as_slice().iter();
    let own = |fill: &BorderFill| match &document.resources.get(fill.fill.image?.image.resource.0)?.data {
        ResourceData::New(bytes) => Some(bytes.to_vec()),
        other => panic!("{other:?}"),
    };
    fills.map(own).collect()
}

fn read_hwp(bytes: &[u8]) -> Document {
    let opened = doocom_hwp5::read(bytes).unwrap();
    with_contents(&opened.document, |token| opened.source.resource(token))
}

fn read_hwpx(bytes: &[u8]) -> Document {
    let opened = doocom_hwpx::read(bytes).unwrap();
    with_contents(&opened.document, |token| opened.source.resource(token))
}

/// 쓰는 그림만 번호를 다시 매겨 옮긴다. 가리키는 번호만 남으면 없는 그림을 찾는 파일이 된다.
#[test]
fn 채우기의_그림을_두_형식으로_옮기고_없는_그림은_가리키지_않는다() {
    let mut original = document(vec![vec![paragraph("A", 0, 0)]]);
    let resources = vec![picture(b"unused"), picture(b"first"), picture(b"second")];
    original.resources = Arc::new(resources.into());
    let fills = &mut Arc::make_mut(&mut original.styles).border_fills;
    for resource in [3, 2, 3, 9] {
        fills.push(picture_fill(resource));
    }
    let none = SettledLayout::default();
    let (hwp, one) = doocom_hwp5::write(&original, &none, None, None).unwrap();
    let (hwpx, two) = doocom_hwpx::write(&original, &none, None, None).unwrap();
    let expected = [None, Some(&b"second"[..]), Some(b"first"), Some(b"second"), None];
    let expected = expected.map(|bytes| bytes.map(<[u8]>::to_vec));
    for (read, report) in [(read_hwp(&hwp), one), (read_hwpx(&hwpx), two)] {
        assert_eq!(report.lost, ["그림을 쓰는 채우기와 글머리표 1개"]);
        assert_eq!(
            (read.resources.as_slice().len(), pictures(&read)),
            (2, expected.to_vec())
        );
        // 다시 다른 형식으로 바꾸어도 같다.
        let (hwpx, _) = doocom_hwpx::write(&read, &none, None, None).unwrap();
        assert_eq!(pictures(&read_hwpx(&hwpx)), expected);
    }
}

#[test]
fn 연_문서에_그림을_더한다() {
    let mut original = document(vec![vec![paragraph("A", 0, 0)]]);
    original.resources = Arc::new(vec![picture(b"first")].into());
    Arc::make_mut(&mut original.styles).border_fills.push(picture_fill(1));
    let none = SettledLayout::default();
    let add = |document: &Document| {
        let mut document = document.clone();
        assert_eq!(Arc::make_mut(&mut document.resources).push(picture(b"second")), 2);
        Arc::make_mut(&mut document.styles).border_fills.push(picture_fill(2));
        document
    };
    let expected = [None, Some(b"first".to_vec()), Some(b"second".to_vec())];
    let (bytes, _) = doocom_hwp5::write(&original, &none, None, None).unwrap();
    let opened = doocom_hwp5::read(&bytes).unwrap();
    let edited = add(&opened.document);
    let (saved, report) = doocom_hwp5::write(&edited, &none, Some(&opened.source), Some(&opened.inventory)).unwrap();
    assert_eq!((pictures(&read_hwp(&saved)), report.lost), (expected.to_vec(), vec![]));
    let (bytes, _) = doocom_hwpx::write(&original, &none, None, None).unwrap();
    let opened = doocom_hwpx::read(&bytes).unwrap();
    let mut edited = add(&opened.document);
    let (saved, report) = doocom_hwpx::write(&edited, &none, Some(&opened.source), Some(&opened.inventory)).unwrap();
    assert_eq!((pictures(&read_hwpx(&saved)), report.lost), (expected.to_vec(), vec![]));

    // 있던 그림을 빼면 본문이 가리키던 번호가 어긋나므로 저장하지 못한다고 말한다.
    edited.resources = Arc::new(vec![picture(b"other")].into());
    let (_, report) = doocom_hwpx::write(&edited, &none, Some(&opened.source), Some(&opened.inventory)).unwrap();
    assert!(report.lost.contains(&"바뀐 그림 목록".to_owned()), "{:?}", report.lost);
}

/// 개요 번호를 쓰지 않는 구역에 번호가 생기지 않는다.
#[test]
fn 개요_번호가_없는_구역은_없는_채로_옮긴다() {
    let mut original = document(vec![vec![paragraph("A", 0, 0)]]);
    Arc::make_mut(&mut original.sections[0]).outline = None;
    for (read, _) in both(&original, &SettledLayout::default()) {
        assert_eq!(read.sections[0].outline, None);
    }
}

#[test]
fn 단_설정이_없는_다단_나누기를_잃으면_말한다() {
    let mut original = document(vec![vec![paragraph("A", 0, 0), paragraph("B", 0, 0)]]);
    let section = Arc::make_mut(&mut original.sections[0]);
    Arc::make_mut(&mut section.paragraphs[1]).breaks.columns = true;
    let [(_, hwpx), (hwp, _)] = both(&original, &SettledLayout::default());
    assert_eq!(hwpx.lost, ["구역 1 문단 2: 다단 나누기"]);
    assert!(hwp.sections[0].paragraphs[1].breaks.columns);
}

/// 빠진 컨트롤의 자리까지 센 줄 배치는 글과 어긋난다.
#[test]
fn 컨트롤이_빠진_문단에는_줄_배치를_적지_않는다() {
    use doocom_model::{position::ParagraphPath, stored_layout::Line};
    let mut body = Paragraph::clone(&paragraph("ABC", 0, 0));
    let table = Control {
        kind: ControlKind::Table,
        pair: None,
        source: None,
        lists: vec![],
        table: None,
        frame: None,
        object: None,
        setting: None,
    };
    body.insert_inline(1, Inline::Control(Arc::new(table)), None);
    let original = document(vec![vec![paragraph("가", 0, 0), Arc::new(body)]]);
    let mut settled = SettledLayout::default();
    let second = Line {
        start: 3,
        ..Line::default()
    };
    settled
        .lines
        .insert(ParagraphPath::body(0, 1), vec![Line::default(), second].into());
    let (bytes, _) = doocom_hwpx::write(&original, &settled, None, None).unwrap();
    let mut text = String::new();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    std::io::Read::read_to_string(&mut zip.by_name("Contents/section0.xml").unwrap(), &mut text).unwrap();
    assert!(!text.contains("lineseg"), "{text}");
}

/// 원본이 없는 문서에 정한 구역 설정은 두 형식이 모두 그대로 옮긴다.
#[test]
fn 새_문서에_정한_구역_설정을_말없이_버리지_않는다() {
    let mut original = document(vec![vec![paragraph("글", 0, 0)]]);
    Arc::make_mut(&mut original.sections[0]).setup.hide_empty_lines = true;
    let [hwpx, hwp] = both(&original, &SettledLayout::default());
    for (read, report) in [hwpx, hwp] {
        assert!(read.sections[0].setup.hide_empty_lines);
        assert_eq!(report.lost, [""; 0]);
    }
}

#[test]
fn 새_문서에_정한_단_설정을_말없이_버리지_않는다() {
    let with = |columns: Columns| {
        let mut first = Paragraph::clone(&paragraph("글", 0, 0));
        let control = Control {
            kind: ControlKind::Columns,
            pair: None,
            source: None,
            lists: vec![],
            table: None,
            frame: None,
            object: None,
            setting: Some(Setting::Columns(columns)),
        };
        first.insert_inline(0, Inline::Control(Arc::new(control)), None);
        both(&document(vec![vec![Arc::new(first)]]), &SettledLayout::default())
    };
    let two = Columns {
        count: 2,
        ..Columns::default()
    };
    for (read, report) in with(two.clone()) {
        assert_eq!(report.lost, [""; 0]);
        let mut controls = read.sections[0].paragraphs[0].controls();
        let kept = controls.find_map(|(_, own)| own.setting.clone());
        assert_eq!(kept, Some(Setting::Columns(two.clone())));
    }
    let lost = with(Columns::default()).map(|(_, report)| report.lost);
    assert_eq!(lost, [[""; 0], [""; 0]]);
}

/// 형식을 바꾸어도 문서 전체의 시작 번호, 맞춘 프로그램, 금칙 글자가 남는다.
#[test]
fn 문서_전체의_설정을_두_형식으로_옮긴다() {
    let mut original = document(vec![vec![paragraph("글", 0, 0)]]);
    original.setup = DocumentSetup {
        first_numbers: FirstNumbers {
            page: 2,
            footnote: 3,
            endnote: 4,
            figure: 5,
            table: 6,
            equation: 7,
        },
        compatibility: Compatibility::Word,
        forbidden: Some(Arc::new(ForbiddenCharacters(["", "", "!)", "(<"].map(str::to_owned)))),
    };
    for (read, report) in both(&original, &SettledLayout::default()) {
        assert_eq!((&read.setup, report.lost), (&original.setup, vec![]));
    }
    original.setup.compatibility = Compatibility::Hangul2007;
    for (read, report) in both(&original, &SettledLayout::default()) {
        assert_eq!((&read.setup, report.lost), (&original.setup, vec![]));
    }
}
