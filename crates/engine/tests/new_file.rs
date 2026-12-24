//! 원본이 없는 문서를 두 형식으로 쓴다. 형식 crate는 서로를 부를 수 없어서 여기서 견준다.

#![allow(clippy::unwrap_used)]

use doocom_geom::{color::Color, unit::HwpUnit};
use doocom_model::{
    document::{Document, PageSetup, Section},
    paragraph::{Control, ControlKind, Inline, Paragraph, Tab},
    save::SaveReport,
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
            paragraphs,
            source: None,
        })
    };
    Document {
        sections: sections.into_iter().map(section).collect(),
        styles: Arc::new(styles()),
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
        assert_eq!(read.styles, original.styles);
        assert_eq!(read.sections.len(), 2);
        for (read, original) in read.sections.iter().zip(&original.sections) {
            assert_eq!(read.page, original.page);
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
    assert_eq!(text.matches(r#"borderFillIDRef="0""#).count(), 3);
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
            "구역 1: 편집 용지 밖의 구역 설정",
            "구역 1: 단 설정",
            "스트림 /BinData/BIN0001.png 1개",
            "구역 1 문단 1: 원본이 없는 컨트롤 Table",
        ]
    );
    let read = doocom_hwpx::read(&bytes).unwrap().document;
    assert_eq!(read.sections[0].paragraphs[0].plain_text(), "가나");
}
