//! 형식을 바꿀 문서를 다듬는 `portable`과 빈 문서에 얹는 `adopt`. 기대값은 손으로 만든 문서에서 온다.

#![allow(clippy::unwrap_used)]

use doocom_geom::unit::HwpUnit;
use doocom_model::{
    columns::Columns,
    document::{Document, PageSetup, Section},
    number::{MasterPage, MasterPages},
    object::{Embedded, Object, Picture, Shape, ShapeKind},
    paragraph::{Control, ControlKind, Inline, List, ListRole, Paragraph, Setting},
    position::ParagraphPath,
    resource::{Resource, ResourceData},
    save::{adopt, is_idle_macro, portable, resources_in_body},
    source_token::{SourceToken, SourceTokens},
    stored_layout::{Line, SettledLayout},
    style::{Image, ImageEffect, ImageFill, ResourceId},
};
use std::sync::Arc;

fn control(kind: ControlKind, source: Option<SourceToken>) -> Control {
    Control {
        kind,
        pair: None,
        source,
        lists: vec![],
        table: None,
        frame: None,
        object: None,
        setting: None,
    }
}

fn paragraph(controls: Vec<Control>) -> Arc<Paragraph> {
    let mut own = Paragraph::new(Default::default(), Default::default(), Default::default());
    own.insert_text(0, "글", None);
    for control in controls.into_iter().rev() {
        own.insert_inline(0, Inline::Control(Arc::new(control)), None);
    }
    Arc::new(own)
}

fn document(paragraphs: Vec<Arc<Paragraph>>, source: Option<SourceToken>) -> Document {
    let section = Section {
        page: PageSetup::default(),
        outline: None,
        setup: Default::default(),
        paragraphs,
        source,
    };
    Document {
        sections: vec![Arc::new(section)],
        ..Document::default()
    }
}

fn image(id: u32) -> Image {
    Image {
        resource: ResourceId(id),
        brightness: 0,
        contrast: 0,
        effect: ImageEffect::Original,
    }
}

fn shape(kind: ShapeKind) -> Shape {
    Shape {
        kind,
        ..Shape::default()
    }
}

fn picture(id: u32) -> Shape {
    shape(ShapeKind::Picture(Box::new(Picture {
        image: Some(image(id)),
        ..Picture::default()
    })))
}

fn drawn(shape: Shape) -> Control {
    Control {
        object: Some(Box::new(Object::Shape(shape))),
        ..control(ControlKind::Shape, None)
    }
}

/// 묶음 안의 그림과 채우기, 칸 안의 차트까지 새 번호로 가리킨다. 아무도 가리키지 않는 것과 내용을 모르는 것은 남지 않는다.
#[test]
fn 본문이_가리키는_그림과_차트를_남긴다() {
    let mut filled = shape(ShapeKind::Unknown);
    filled.fill.image = Some(ImageFill {
        image: image(2),
        alpha: 0,
        mode: 0,
    });
    let group = shape(ShapeKind::Group(vec![picture(4), filled, picture(5)]));
    let chart = shape(ShapeKind::Embedded(Box::new(Embedded {
        resource: Some(ResourceId(3)),
        chart: Some(ResourceId(4)),
        ..Embedded::default()
    })));
    let table = Control {
        lists: vec![List {
            role: ListRole::Cell,
            paragraphs: vec![paragraph(vec![drawn(chart)])],
        }],
        ..control(ControlKind::Table, None)
    };
    let mut own = document(vec![paragraph(vec![drawn(group), table]), paragraph(vec![])], None);
    let new = |bytes: &[u8]| ResourceData::New(bytes.into());
    let data = [
        new(b"unused"),
        new(b"fill"),
        ResourceData::Linked("a.ole".into()),
        new(b"both"),
        ResourceData::Missing,
    ];
    let resources = data.map(|data| Resource {
        extension: "png".into(),
        data,
    });
    own.resources = Arc::new(resources.to_vec().into());

    let (moved, count) = portable(&own);
    assert_eq!(count, 2);
    // 내용을 모르는 5번 그림은 자리만 남고 가리키지 않는다.
    assert_eq!((resources_in_body(&own), resources_in_body(&moved)), (5, 4));
    let (_, group) = moved.sections[0].paragraphs[0].controls().next().unwrap();
    let Some(Object::Shape(Shape {
        kind: ShapeKind::Group(children),
        ..
    })) = group.object.as_deref()
    else {
        panic!()
    };
    assert!(matches!(&children[2].kind, ShapeKind::Picture(own) if own.image.is_none()));
    // 남은 것의 차례는 바뀌지 않는다.
    let kept: Vec<_> = moved.resources.as_slice().iter().map(|own| own.data.clone()).collect();
    assert_eq!(kept, [new(b"fill"), ResourceData::Linked("a.ole".into()), new(b"both")]);
    let content = |id: ResourceId| moved.resources.get(id.0).unwrap().data.clone();
    let ShapeKind::Picture(first) = &children[0].kind else {
        panic!()
    };
    assert_eq!(content(first.image.unwrap().resource), new(b"both"));
    assert_eq!(content(children[1].fill.image.unwrap().image.resource), new(b"fill"));
    let (_, table) = moved.sections[0].paragraphs[0].controls().nth(1).unwrap();
    let (_, chart) = table.lists[0].paragraphs[0].controls().next().unwrap();
    let Some(Object::Shape(Shape {
        kind: ShapeKind::Embedded(chart),
        ..
    })) = chart.object.as_deref()
    else {
        panic!()
    };
    let linked = ResourceData::Linked("a.ole".into());
    assert_eq!(
        [chart.resource, chart.chart].map(|id| content(id.unwrap())),
        [linked, new(b"both")]
    );
    // 가리키는 것이 없는 문단은 복사하지 않는다.
    assert!(Arc::ptr_eq(
        &moved.sections[0].paragraphs[1],
        &own.sections[0].paragraphs[1]
    ));
}

struct Blank {
    document: Document,
    start: SourceToken,
    columns: SourceToken,
    section: SourceToken,
}

fn blank() -> Blank {
    let mut tokens = SourceTokens::new();
    let (section, start, columns) = (tokens.issue(), tokens.issue(), tokens.issue());
    let plain = Control {
        setting: Some(Setting::Columns(Columns::default())),
        ..control(ControlKind::Columns, Some(columns))
    };
    let first = paragraph(vec![control(ControlKind::SectionStart, Some(start)), plain]);
    Blank {
        document: document(vec![first], Some(section)),
        start,
        columns,
        section,
    }
}

fn line_at(top: i32) -> Line {
    Line {
        start: 0,
        top: HwpUnit(top),
        height: HwpUnit(1000),
        text_height: HwpUnit(1000),
        baseline: HwpUnit(850),
        spacing: HwpUnit(600),
        left: HwpUnit::ZERO,
        width: HwpUnit(10_000),
        flags: 0,
    }
}

fn line() -> SettledLayout {
    let mut settled = SettledLayout::default();
    settled
        .lines
        .insert(ParagraphPath::body(0, 0), [Line::default()][..].into());
    settled
}

#[test]
fn 구역과_단의_값을_그대로_두고_빈_문서의_것을_원본으로_삼는다() {
    let blank = blank();
    let two = Setting::Columns(Columns {
        count: 2,
        ..Columns::default()
    });
    let masters = Setting::MasterPages(vec![MasterPage {
        pages: MasterPages::Last,
        ..MasterPage::default()
    }]);
    let list = List {
        role: ListRole::MasterPage,
        paragraphs: vec![paragraph(vec![])],
    };
    let start = Control {
        lists: vec![list],
        setting: Some(masters.clone()),
        ..control(ControlKind::SectionStart, None)
    };
    let columns = Control {
        setting: Some(two.clone()),
        ..control(ControlKind::Columns, None)
    };
    let mut own = document(vec![paragraph(vec![columns, start])], None);
    let section = Arc::make_mut(&mut own.sections[0]);
    section.setup.column_gap = HwpUnit(7);
    section.page.left = HwpUnit(8);

    let (adopted, settled, lost) = adopt(&own, &line(), &blank.document);
    assert_eq!(lost, Vec::<String>::new());
    let section = &adopted.sections[0];
    assert_eq!(section.source, Some(blank.section));
    assert_eq!((section.setup.column_gap, section.page.left), (HwpUnit(7), HwpUnit(8)));
    let controls: Vec<_> = section.paragraphs[0].controls().map(|(_, own)| own.clone()).collect();
    let found: Vec<_> = controls.iter().map(|own| (own.source, own.setting.clone())).collect();
    assert_eq!(
        found,
        [(Some(blank.columns), Some(two)), (Some(blank.start), Some(masters))]
    );
    // 글자의 자리가 그대로이므로 줄 배치도 남는다.
    assert_eq!(settled, line());
}

#[test]
fn 정의가_없는_구역에는_빈_문서의_것을_앞에_놓는다() {
    let mut blank = blank();
    Arc::make_mut(&mut blank.document.sections[0]).setup.column_gap = HwpUnit(9);
    let own = document(vec![paragraph(vec![])], None);
    let (adopted, settled, lost) = adopt(&own, &line(), &blank.document);
    assert_eq!(lost, Vec::<String>::new());
    let first = &adopted.sections[0].paragraphs[0];
    let kinds: Vec<_> = first.controls().map(|(at, own)| (at, own.kind)).collect();
    assert_eq!(kinds, [(0, ControlKind::SectionStart), (1, ControlKind::Columns)]);
    // 폭이 없는 것만 앞에 놓였으므로 첫 줄은 그대로다.
    assert_eq!(settled, line());
    // 아무것도 정하지 않았으므로 그 형식이 새 문서에 적는 값을 쓴다.
    assert_eq!(adopted.sections[0].setup.column_gap, HwpUnit(9));
}

/// 한글이 빈 문서에 적는 꼴과, 양식 개체를 쓰거나 일을 하는 꼴
#[test]
fn 사용자가_적은_일이_없는_매크로를_가른다() {
    let head = "var Documents = XHwpDocuments;\r\nvar Document = Documents.Active_XHwpDocument;\r\n";
    let empty = "function OnDocument_New()\r\n{\r\n\t//todo : \r\n}\r\n";
    for idle in ["", head, empty, &format!("{head}{empty}")] {
        assert!(is_idle_macro(idle), "{idle}");
    }
    for busy in [
        "var Button = Document.XHwpFormPushButtons.ItemFromName(\"이름\");\n",
        "function OnDocument_New()\n{\n\tDocument.Close();\n}\n",
        "function OnDocument_New() { Document.Close(); }\n",
        "function OnDocument_New(x = doWork())\n{\n}\n",
        "var x = 1; document.Title = 2;\n",
        "var password = \"적어 둔 값\";\n",
    ] {
        assert!(!is_idle_macro(busy), "{busy}");
    }
}

/// 첫 문단 앞에 정의를 끼우면 안의 글을 부르는 길이 밀린다. 줄도 함께 밀지 않으면 다른 칸의 줄이 된다.
#[test]
fn 정의를_끼운_문단_안의_줄은_제_칸을_따라간다() {
    let list = |text: &str| List {
        role: ListRole::Cell,
        paragraphs: vec![Arc::new({
            let mut own = Paragraph::new(Default::default(), Default::default(), Default::default());
            own.insert_text(0, text, None);
            own
        })],
    };
    let table = |text: &str| Control {
        lists: vec![list(text)],
        ..control(ControlKind::Table, None)
    };
    let own = document(vec![paragraph(vec![table("가"), table("나")]), paragraph(vec![])], None);
    let blank = document(
        vec![paragraph(vec![
            control(ControlKind::SectionStart, None),
            control(ControlKind::Columns, None),
        ])],
        None,
    );
    let paths: Vec<ParagraphPath> = own.every_paragraph().map(|(path, _)| path).collect();
    let marked = |top: usize| -> Arc<[Line]> { Arc::from([line_at(top as i32)]) };
    let settled = SettledLayout {
        lines: paths.iter().cloned().zip((0..).map(marked)).collect(),
    };
    let (made, settled, _) = adopt(&own, &settled, &blank);
    // 문단의 차례는 그대로이므로, 저마다 처음에 붙인 줄을 갖고 있어야 한다.
    let kept = made.every_paragraph().map(|(path, _)| settled.lines[&path][0].top.0);
    assert_eq!(kept.collect::<Vec<_>>(), [0, 1, 2, 3]);
}
