//! 왕복 검사가 문서 둘을 견주는 법을 손으로 만든 문서로 본다. 견주는 것이 무뎌지면 말없이 잃는 저장이 통과한다.

#![allow(clippy::unwrap_used)]

#[path = "../src/roundtrip/model.rs"]
mod model;

use doocom_geom::unit::HwpUnit;
use doocom_model::{
    columns::Columns,
    document::{Document, PageSetup, Section},
    frame::Frame,
    number::{AutoNumber, MasterPage, MasterPages},
    object::{Crop, Embedded, Equation, Object, Picture, Placing, Shape, ShapeKind, Size, Step},
    paragraph::{Control, ControlKind, Inline, List, ListRole, Paragraph, Setting, Tab},
    resource::{Resource, ResourceData},
    section_setup::PageBorder,
    source_token::SourceTokens,
    style::{Border, BorderFill, BorderFillId, Image, ImageEffect, LineKind, ResourceId, StyleId, Styles},
    table::{Cell, Table},
};
use model::{Changed, Difference, differences, explain, with_other_values, without_tokens};
use std::{io::Write, sync::Arc};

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

fn paragraph(text: &str, controls: Vec<Control>) -> Arc<Paragraph> {
    let mut own = Paragraph::new(Default::default(), Default::default(), Default::default());
    own.insert_text(0, text, None);
    for control in controls.into_iter().rev() {
        own.insert_inline(0, Inline::Control(Arc::new(control)), None);
    }
    Arc::new(own)
}

fn list(role: ListRole, text: &str) -> List {
    List {
        role,
        paragraphs: vec![paragraph(text, vec![])],
    }
}

fn drawn(kind: ShapeKind) -> Control {
    let size = Size {
        width: HwpUnit(100),
        height: HwpUnit(50),
    };
    let shape = Shape {
        kind,
        id: 7,
        original: size,
        ..Shape::default()
    };
    Control {
        frame: Some(Box::default()),
        object: Some(Box::new(Object::Shape(shape))),
        ..control(ControlKind::Shape)
    }
}

fn picture(resource: u32) -> ShapeKind {
    let image = Image {
        resource: ResourceId(resource),
        brightness: 0,
        contrast: 0,
        effect: ImageEffect::Original,
    };
    ShapeKind::Picture(Box::new(Picture {
        image: Some(image),
        ..Picture::default()
    }))
}

fn resource(bytes: &[u8]) -> Resource {
    Resource {
        extension: "bin".into(),
        data: ResourceData::New(bytes.into()),
    }
}

/// 한 문단에 구역 정의, 단, 표(칸 둘), 그림, 수식, 자동 번호가 차례로 있다.
fn sample() -> Document {
    let start = Control {
        lists: vec![list(ListRole::MasterPage, "바탕")],
        setting: Some(Setting::MasterPages(vec![MasterPage::default()])),
        ..control(ControlKind::SectionStart)
    };
    let columns = Control {
        setting: Some(Setting::Columns(Columns::default())),
        ..control(ControlKind::Columns)
    };
    let table = Control {
        lists: vec![list(ListRole::Cell, "하나"), list(ListRole::Cell, "둘")],
        table: Some(Box::new(Table {
            rows: 1,
            columns: 2,
            cells: vec![Cell::default(); 2],
            spacing: HwpUnit::ZERO,
            padding: Default::default(),
            border_fill: None,
            zones: vec![],
            page_break: Default::default(),
            repeat_header: false,
            fixed: false,
            label: None,
        })),
        frame: Some(Box::default()),
        ..control(ControlKind::Table)
    };
    let equation = Equation {
        script: "a over b".into(),
        size: HwpUnit(1000),
        color: Default::default(),
        baseline: 85,
        whole_line: false,
        version: String::new(),
        font: String::new(),
    };
    let equation = Control {
        frame: Some(Box::default()),
        object: Some(Box::new(Object::Equation(equation))),
        ..control(ControlKind::Equation)
    };
    let number = Control {
        setting: Some(Setting::AutoNumber(AutoNumber::default())),
        ..control(ControlKind::Number)
    };
    let line = Border {
        kind: LineKind::Solid,
        width: 1,
        color: Default::default(),
    };
    let seen = BorderFill {
        left: Some(line),
        ..BorderFill::default()
    };
    let section = Section {
        page: PageSetup::A4,
        outline: None,
        setup: Default::default(),
        paragraphs: vec![paragraph(
            "글",
            vec![start, columns, table, drawn(picture(1)), equation, number],
        )],
        source: None,
    };
    Document {
        sections: vec![Arc::new(section)],
        styles: Arc::new(Styles {
            border_fills: vec![BorderFill::default(), seen].into(),
            ..Styles::default()
        }),
        resources: Arc::new(vec![resource(b"one"), resource(b"two")].into()),
        ..Document::default()
    }
}

fn section(document: &mut Document) -> &mut Section {
    Arc::make_mut(&mut document.sections[0])
}

fn first(document: &mut Document) -> &mut Paragraph {
    Arc::make_mut(&mut section(document).paragraphs[0])
}

fn at(document: &mut Document, kind: ControlKind) -> &mut Control {
    let place = first(document).controls().find(|(_, own)| own.kind == kind).unwrap().0;
    first(document).control_mut(place).unwrap()
}

fn table(document: &mut Document) -> &mut Table {
    at(document, ControlKind::Table).table.as_deref_mut().unwrap()
}

fn frame(document: &mut Document) -> &mut Frame {
    at(document, ControlKind::Shape).frame.as_deref_mut().unwrap()
}

fn shape(document: &mut Document) -> &mut Shape {
    match at(document, ControlKind::Shape).object.as_deref_mut() {
        Some(Object::Shape(own)) => own,
        _ => panic!(),
    }
}

fn picture_of(document: &mut Document) -> &mut Picture {
    match &mut shape(document).kind {
        ShapeKind::Picture(own) => own,
        _ => panic!(),
    }
}

fn changed(change: impl Fn(&mut Document)) -> Document {
    let mut own = sample();
    change(&mut own);
    own
}

fn names(found: &[Difference]) -> Vec<(&str, &str)> {
    found.iter().map(|own| (&own.place[..], &own.what[..])).collect()
}

type Change = fn(&mut Document);

#[test]
fn 값_하나가_달라도_무엇이_달라졌는지_말한다() {
    let body = "구역 1 문단 1";
    let first_ctrl = "구역 1 문단 1의 1번째 컨트롤";
    let second_ctrl = "구역 1 문단 1의 2번째 컨트롤";
    let third_ctrl = "구역 1 문단 1의 3번째 컨트롤";
    let fourth_ctrl = "구역 1 문단 1의 4번째 컨트롤";
    let cases: [(&str, &str, Change); 21] = [
        ("구역 1", "편집 용지", |own| section(own).page.left.0 += 1),
        ("구역 1", "구역 설정", |own| {
            section(own).setup.hide_empty_lines = true
        }),
        ("구역 1", "쪽 테두리", |own| {
            let border = Some(BorderFillId(2));
            section(own).setup.borders.odd = Some(PageBorder {
                border_fill: border,
                ..PageBorder::default()
            });
        }),
        ("구역 1", "문단의 수", |own| {
            section(own).paragraphs.push(paragraph("", vec![]))
        }),
        (body, "글", |own| {
            first(own).insert_text(7, "씨", None);
        }),
        (body, "문단 모양", |own| first(own).style = StyleId(1)),
        (body, "나누기", |own| first(own).breaks.page = true),
        (first_ctrl, "표의 틀", |own| table(own).cells[1].height.0 += 1),
        (first_ctrl, "표의 틀", |own| {
            table(own).cells[1].border_fill = Some(BorderFillId(2))
        }),
        // 목록에 없는 테두리를 가리키는 것은 테두리가 없는 것과 다르다.
        (first_ctrl, "표의 틀", |own| {
            table(own).border_fill = Some(BorderFillId(9))
        }),
        (second_ctrl, "개체의 크기와 자리", |own| frame(own).z_order = 1),
        (second_ctrl, "개체의 크기와 자리", |own| {
            frame(own).numbering = Some(Default::default())
        }),
        (second_ctrl, "개체의 내용", |own| shape(own).flip.vertical = true),
        (second_ctrl, "개체의 내용", |own| picture_of(own).alpha = 1),
        (second_ctrl, "그림의 효과", |own| {
            picture_of(own).has_effects = true
        }),
        (second_ctrl, "가리키는 그림의 내용", |own| {
            picture_of(own).image.as_mut().unwrap().resource = ResourceId(2)
        }),
        (body, "번호나 단의 설정", |own| {
            let Some(Setting::MasterPages(pages)) = &mut at(own, ControlKind::SectionStart).setting else {
                panic!()
            };
            pages[0].pages = MasterPages::Last;
        }),
        (fourth_ctrl, "번호나 단의 설정", |own| {
            let Some(Setting::AutoNumber(number)) = &mut at(own, ControlKind::Number).setting else {
                panic!()
            };
            number.number = 3;
        }),
        (first_ctrl, "안의 글", |own| {
            at(own, ControlKind::Table).lists[1]
                .paragraphs
                .push(paragraph("", vec![]))
        }),
        (third_ctrl, "빠진 컨트롤 Equation", |own| first(own).remove(4..5)),
        (
            "구역 1 문단 1의 3번째 글자 안의 2번째 글 문단 1",
            "글",
            |own| {
                Arc::make_mut(&mut at(own, ControlKind::Table).lists[1].paragraphs[0]).insert_text(0, "가", None);
            },
        ),
    ];
    for (place, what, change) in cases {
        for converted in [false, true] {
            let found = differences(&sample(), &changed(change), converted);
            assert_eq!(names(&found), [(place, what)], "{converted}");
        }
    }
    assert_eq!(differences(&sample(), &sample(), false), []);
}

/// 두 형식이 같은 뜻을 다르게 적는 것들
#[test]
fn 뜻이_같은_것은_다르다고_하지_않는다() {
    let cases: [Change; 6] = [
        // 1번은 보이지 않는 테두리다.
        |own| table(own).border_fill = Some(BorderFillId(1)),
        |own| {
            section(own).setup.borders.every = Some(PageBorder {
                border_fill: Some(BorderFillId(1)),
                ..PageBorder::default()
            })
        },
        |own| shape(own).id = 0,
        |own| shape(own).placing = Placing::new(Default::default(), vec![Step::default()]).unwrap(),
        // 그림의 원래 크기 전체다.
        |own| picture_of(own).crop = Crop::new(HwpUnit(0), HwpUnit(0), HwpUnit(100), HwpUnit(50)),
        // 번호만 다르고 내용이 같은 그림
        |own| {
            own.resources = Arc::new(vec![resource(b"two"), resource(b"one")].into());
            picture_of(own).image.as_mut().unwrap().resource = ResourceId(2);
        },
    ];
    for (index, change) in cases.into_iter().enumerate() {
        assert_eq!(differences(&sample(), &changed(change), false), [], "{index}");
    }
}

#[test]
fn 형식을_바꾼_문서에는_기본값의_정의가_생길_수_있다() {
    let without = changed(|own| first(own).remove(0..2));
    let plain = changed(|own| {
        let start = at(own, ControlKind::SectionStart);
        (start.lists, start.setting) = (vec![], None);
    });
    assert_eq!(differences(&without, &plain, true), []);
    assert_ne!(differences(&without, &plain, false), []);
    let two = changed(|own| {
        let two = Columns {
            count: 2,
            ..Columns::default()
        };
        at(own, ControlKind::Columns).setting = Some(Setting::Columns(two));
    });
    assert_ne!(differences(&without, &two, true), []);
}

#[test]
fn 형식을_바꾸면_모양_표와_문서_정보도_견준다() {
    let styled = changed(|own| Arc::make_mut(&mut own.styles).border_fills.get_mut(2).unwrap().shadow = true);
    assert_eq!(
        names(&differences(&sample(), &styled, true)),
        [("문서", "테두리와 배경")]
    );
    let added = changed(|own| {
        Arc::make_mut(&mut own.styles).border_fills.push(BorderFill::default());
    });
    assert_eq!(differences(&sample(), &added, true), []);
    let titled = changed(|own| Arc::make_mut(&mut own.information).title = "제목".into());
    assert_eq!(names(&differences(&sample(), &titled, true)), [("문서", "문서 정보")]);
}

fn storage(streams: &[(&str, &[u8])]) -> Vec<u8> {
    let mut file = cfb::CompoundFile::create(std::io::Cursor::new(vec![])).unwrap();
    for (name, bytes) in streams {
        file.create_stream(name).unwrap().write_all(bytes).unwrap();
    }
    let bytes = file.into_inner().into_inner();
    [(bytes.len() as u32).to_le_bytes().to_vec(), bytes].concat()
}

#[test]
fn 차트의_자료는_저장소_안에_그대로_들어갔을_때만_같다() {
    let with = |chart: Option<u32>, streams: &[(&str, &[u8])]| {
        let mut own = sample();
        shape(&mut own).kind = ShapeKind::Embedded(Box::new(Embedded {
            resource: Some(ResourceId(1)),
            chart: chart.map(ResourceId),
            ..Embedded::default()
        }));
        own.resources = Arc::new(vec![resource(&storage(streams)), resource(b"chart")].into());
        own
    };
    let old = with(Some(2), &[("/Contents", b"old")]);
    let count = |streams: &[(&str, &[u8])]| differences(&old, &with(None, streams), true).len();
    assert_eq!(count(&[("/Contents", b"old"), ("/OOXMLChartContents", b"chart")]), 0);
    assert_ne!(count(&[("/Contents", b"old"), ("/OOXMLChartContents", b"other")]), 0);
    assert_ne!(count(&[("/Contents", b"new"), ("/OOXMLChartContents", b"chart")]), 0);
    assert_ne!(count(&[("/Contents", b"old")]), 0);
}

#[test]
fn 자리와_무엇이_모두_맞는_보고만_까닭이_된다() {
    let own = |place: &str, what: &str| Difference {
        place: place.into(),
        what: what.into(),
        example: String::new(),
    };
    let is_told = |place, what, lost: &str| explain(&[own(place, what)], &[lost.to_owned()])[0].is_some();
    let object = "구역 1 문단 2: 이 형식에 담지 못한 개체의 내용";
    assert!(is_told("구역 1 문단 2", "개체의 내용", object));
    assert!(!is_told("구역 1 문단 2", "표의 틀", object));
    assert!(!is_told("구역 1 문단 21", "개체의 내용", object));
    assert!(!is_told(
        "구역 1 문단 2의 1번째 글자 안의 1번째 글 문단 1",
        "개체의 내용",
        object
    ));
    let setup = "구역 1 문단 1: 담지 못한 구역 설정";
    assert!(is_told("구역 1", "구역 설정", setup));
    assert!(!is_told("구역 1", "편집 용지", setup));
    assert!(!is_told("구역 1", "구역 설정", "구역 11 문단 1: 담지 못한 구역 설정"));
    let gone = "구역 1 문단 1: 원본이 없는 컨트롤 Mark";
    assert!(is_told("구역 1 문단 1", "빠진 컨트롤 Mark", gone));
    assert!(!is_told("구역 1 문단 1", "빠진 컨트롤 Form", gone));
    assert!(!is_told("구역 1 문단 1", "글", gone));
    let images = "내용을 모르는 그림과 OLE 개체 3개";
    assert!(is_told("구역 1 문단 1", "가리키는 그림의 내용", images));
    assert!(!is_told("구역 1 문단 1", "개체의 내용", images));
    assert!(is_told("문서", "스타일", "옮기지 못한 스타일"));
    assert!(!is_told("문서", "탭", "옮기지 못한 스타일"));
}

/// 뗀 이름표를 빼면 같은 문서이고, 뜻이 모델에 없는 컨트롤만 이름표가 남는다.
#[test]
fn 이름표는_안쪽의_글까지_모두_뗀다() {
    let mut tokens = SourceTokens::new();
    let mut own = sample();
    let mut mark = control(ControlKind::Bookmark);
    mark.source = Some(tokens.issue());
    first(&mut own).insert_inline(6, Inline::Control(Arc::new(mark)), None);
    let tab = Tab {
        width: HwpUnit(5),
        source: Some(tokens.issue()),
        ..Tab::default()
    };
    let cell = at(&mut own, ControlKind::Table);
    cell.source = Some(tokens.issue());
    let inside = Arc::make_mut(&mut cell.lists[0].paragraphs[0]);
    inside.source = Some(tokens.issue());
    inside.insert_inline(1, Inline::Tab(tab), None);

    let bare = without_tokens(&own);
    assert_eq!(differences(&own, &bare, false), []);
    let mut left = vec![];
    for (_, paragraph) in bare.every_paragraph() {
        assert_eq!(paragraph.source, None);
        for inline in paragraph.inlines() {
            match inline {
                Inline::Tab(tab) => assert_eq!(tab.source, None),
                Inline::Control(own) => left.extend(own.source.map(|_| own.kind)),
            }
        }
    }
    assert_eq!(left, [ControlKind::Bookmark]);
}

/// 단, 표, 그림, 수식, 번호에서 하나씩과 구역의 값 둘. 개체마다 이미 하나씩 바꿨으므로 겹치는 차례는 따로 바꾼다.
#[test]
fn 바꾼_값의_수만큼_달라진다() {
    let counts = |document: &Document| -> Vec<(usize, usize)> {
        let all = with_other_values(document).into_iter();
        all.map(|Changed { document: own, places }| (places, differences(document, &own, false).len()))
            .collect()
    };
    assert_eq!(counts(&sample()), [(7, 7), (1, 1)]);
    // 바꾸지 않은 그림이 하나 더 있으면 한 번에 바꾼다.
    let two = changed(|own| {
        first(own).insert_inline(4, Inline::Control(Arc::new(drawn(picture(2)))), None);
    });
    assert_eq!(counts(&two), [(8, 8)]);
}

#[test]
fn 하나가_빠져도_남은_같은_종류_컨트롤은_서로_견주고_빠진_수만큼_센다() {
    let shape_with_id = |id: u32| {
        let mut own = drawn(ShapeKind::Rectangle {
            corners: Default::default(),
            roundness: id as u8,
        });
        if let Some(Object::Shape(shape)) = own.object.as_deref_mut() {
            shape.id = id;
        }
        own
    };
    let make = |shapes: Vec<Control>| {
        let mut doc = sample();
        let p = first(&mut doc);
        p.remove(0..p.len());
        for own in shapes.into_iter().rev() {
            p.insert_inline(0, Inline::Control(Arc::new(own)), None);
        }
        doc
    };
    let before = make(vec![shape_with_id(1), shape_with_id(2), shape_with_id(3)]);
    let mut modified_mid = shape_with_id(2);
    if let Some(Object::Shape(shape)) = modified_mid.object.as_deref_mut() {
        shape.kind = ShapeKind::Rectangle {
            corners: Default::default(),
            roundness: 99,
        };
    }
    let after = make(vec![modified_mid]);
    let found = differences(&before, &after, false);
    let missing_count = found.iter().filter(|own| own.what == "빠진 컨트롤 Shape").count();
    let content_diff = found.iter().any(|own| own.what == "개체의 내용");
    assert_eq!(missing_count, 2, "{found:?}");
    assert!(content_diff, "남은 컨트롤을 견주지 않았다: {found:?}");
}

#[test]
fn 개수가_모자라거나_다른_컨트롤의_보고는_까닭이_되지_않는다() {
    let own = |place: &str, what: &str| Difference {
        place: place.into(),
        what: what.into(),
        example: String::new(),
    };
    let found = vec![
        own("구역 1 문단 1의 1번째 컨트롤", "가리키는 그림의 내용"),
        own("구역 1 문단 1의 2번째 컨트롤", "가리키는 그림의 내용"),
    ];
    let lost = vec!["내용을 모르는 그림과 OLE 개체 1개".into()];
    let matched = model::explain(&found, &lost);
    assert!(matched[0].is_some());
    assert!(matched[1].is_none(), "1개 보고로 2곳을 가렸다: {matched:?}");

    let found = vec![
        own("구역 1 문단 1의 1번째 컨트롤", "개체의 내용"),
        own("구역 1 문단 1의 2번째 컨트롤", "개체의 내용"),
    ];
    let lost = vec!["구역 1 문단 1의 1번째 컨트롤: 이 형식에 담지 못한 개체의 내용".into()];
    let matched = model::explain(&found, &lost);
    assert!(matched[0].is_some());
    assert!(matched[1].is_none(), "1번째 컨트롤 보고로 2번째를 가렸다: {matched:?}");
}
