//! 저장한 것을 다시 읽은 문서와 저장하려던 문서를 견주기. 쓰는 쪽이 잘못 쓴 것처럼 한쪽만 손으로 바꾼다.

#![allow(clippy::unwrap_used)]

use doocom_model::{
    document::{Document, PageSetup, Section},
    object::{Embedded, Object, Picture, Shape, ShapeKind},
    paragraph::{Control, ControlKind, Inline, List, ListRole, Paragraph, Setting},
    resource::{Resource, ResourceData},
    save::SaveReport,
    saved::{Compared, compare_edited, compare_rewritten},
    style::{BorderFill, CharShapeId, Fill, Image, ImageEffect, ImageFill, ParaShapeId, ResourceId, StyleId},
};
use std::sync::Arc;

fn text(own: &str) -> Paragraph {
    let mut out = Paragraph::new(ParaShapeId(0), StyleId(0), CharShapeId(0));
    out.insert_text(0, own, None);
    out
}

fn control(kind: ControlKind, lists: Vec<(ListRole, Vec<Paragraph>)>, object: Option<Object>) -> Control {
    let lists = lists.into_iter().map(|(role, own)| List {
        role,
        paragraphs: own.into_iter().map(Arc::new).collect(),
    });
    Control {
        kind,
        pair: None,
        source: None,
        lists: lists.collect(),
        table: None,
        frame: None,
        object: object.map(Box::new),
        setting: None,
    }
}

fn holding(own: &str, controls: Vec<Control>) -> Paragraph {
    let mut out = text(own);
    for control in controls.into_iter().rev() {
        out.insert_inline(0, Inline::Control(Arc::new(control)), None);
    }
    out
}

fn image(id: u32) -> Image {
    Image {
        resource: ResourceId(id),
        brightness: 0,
        contrast: 0,
        effect: ImageEffect::Original,
    }
}

fn drawn(kind: ShapeKind) -> Control {
    let shape = Shape {
        kind,
        ..Shape::default()
    };
    control(ControlKind::Shape, vec![], Some(Object::Shape(shape)))
}

fn picture(id: u32) -> Control {
    drawn(ShapeKind::Picture(Box::new(Picture {
        image: Some(image(id)),
        ..Picture::default()
    })))
}

fn document(paragraphs: Vec<Paragraph>) -> Document {
    let section = Section {
        page: PageSetup::A4,
        outline: None,
        setup: Default::default(),
        paragraphs: paragraphs.into_iter().map(Arc::new).collect(),
        source: None,
    };
    let resource = |bytes: &[u8]| Resource {
        extension: "png".into(),
        data: ResourceData::New(bytes.into()),
    };
    Document {
        sections: vec![Arc::new(section)],
        resources: Arc::new(vec![resource(b"1"), resource(b"2")].into()),
        ..Document::default()
    }
}

/// 구역의 첫 문단, 표가 든 문단, 그림이 든 문단, 글만 있는 문단
fn sample() -> Document {
    let cell = |own: &str| (ListRole::Cell, vec![text(own), text("둘째")]);
    let table = control(ControlKind::Table, vec![cell("가"), cell("나")], None);
    document(vec![
        text("처음"),
        holding("표", vec![table]),
        holding("그림", vec![picture(1)]),
        text("끝"),
    ])
}

fn contents(own: &[&str]) -> Vec<Option<String>> {
    own.iter().map(|own| Some((*own).to_owned())).collect()
}

fn told(lost: &[&str]) -> SaveReport {
    SaveReport {
        lost: lost.iter().map(|own| (*own).to_owned()).collect(),
        ..SaveReport::default()
    }
}

fn edit(document: &mut Document, at: usize, change: impl FnOnce(&mut Paragraph)) {
    let section = Arc::make_mut(&mut document.sections[0]);
    change(Arc::make_mut(&mut section.paragraphs[at]));
}

/// 처음부터 새로 쓴 문서를 `change`로 망가뜨렸을 때의 답
fn rewritten(lost: &[&str], change: impl FnOnce(&mut Document)) -> Result<(), String> {
    let expected = sample();
    let mut saved = expected.clone();
    change(&mut saved);
    let compared = |document| Compared {
        document,
        contents: contents(&["a", "b"]),
    };
    compare_rewritten(&compared(&saved), &compared(&expected), &told(lost))
}

/// 형식을 바꾸면 대개 무엇인가를 잃는다. 그 하나 때문에 다른 문단이 사라져도 통과하면 안 된다.
#[test]
fn 잃는_것이_있어도_보고에_없는_문단은_견준다() {
    let lost = ["스트림 /Scripts/DefaultJScript 1개", "구역 1 문단 2: 표의 틀"];
    assert_eq!(rewritten(&lost, |_| {}), Ok(()));
    let wrong = |document: &mut Document| edit(document, 3, |own| own.remove(0..1));
    assert_eq!(rewritten(&lost, wrong), Err("구역 1 문단 4의 내용이 다르다".into()));
    let shaped = |document: &mut Document| edit(document, 3, |own| own.para_shape = ParaShapeId(1));
    assert_eq!(rewritten(&lost, shaped), Err("구역 1 문단 4의 내용이 다르다".into()));
    let gone = |document: &mut Document| {
        Arc::make_mut(&mut document.sections[0]).paragraphs.pop();
    };
    assert_eq!(rewritten(&lost, gone), Err("구역 1의 문단의 수가 다르다".into()));
    // 이름의 앞부분만 같은 자리는 다른 문단이다.
    assert!(rewritten(&["구역 1 문단 41: 표의 틀"], wrong).is_err());
}

#[test]
fn 보고에_나온_문단은_글만_견준다() {
    // 표가 빠졌다고 말했으면 그 자리와 안의 글이 없다.
    let missing = |document: &mut Document| edit(document, 1, |own| own.remove(0..1));
    assert_eq!(rewritten(&["구역 1 문단 2: 원본이 없는 컨트롤 Table"], missing), Ok(()));
    let nth = "구역 1 문단 2의 1번째 컨트롤: 원본이 없는 컨트롤 Table";
    assert_eq!(rewritten(&[nth], missing), Ok(()));
    assert!(rewritten(&["구역 1 문단 3: 그림의 효과"], missing).is_err());
    // 컨트롤을 잃었다고 했지 글을 잃었다고 하지는 않았다.
    let wrong = |document: &mut Document| edit(document, 1, |own| own.remove(1..2));
    assert!(rewritten(&[nth], wrong).is_err());
}

#[test]
fn 안쪽의_글도_자리를_맞추어_견준다() {
    let inside = |document: &mut Document, change: &dyn Fn(&mut Vec<Arc<Paragraph>>)| {
        edit(document, 1, |own| {
            change(&mut own.control_mut(0).unwrap().lists[1].paragraphs)
        });
    };
    let wrong = |document: &mut Document| {
        inside(document, &|own| {
            Arc::make_mut(&mut own[0]).insert_text(0, "!", None);
        });
    };
    let place = "구역 1 문단 2의 1번째 글자 안의 2번째 글 문단 1";
    let error = Err(format!("{place}의 내용이 다르다"));
    assert_eq!(rewritten(&["문서 정보의 rights 1개"], wrong), error);
    // 바깥 문단이 보고에 나와도 안쪽은 따로다.
    assert_eq!(rewritten(&["구역 1 문단 2: 표의 틀"], wrong), error);
    let gone = |document: &mut Document| {
        inside(document, &|own| {
            own.pop();
        });
    };
    assert_eq!(
        rewritten(&["구역 1 문단 1: 탭에 덧붙은 속성"], gone),
        Err("구역 1 문단 2 안의 2번째 글의 문단의 수가 다르다".into())
    );
}

/// 구역의 첫 문단에는 없던 구역 정의와 단 설정이 놓이고, 폭 없는 표시는 형식마다 다르게 나뉜다.
#[test]
fn 새로_쓰면서_놓은_것은_다른_것이_아니다() {
    let added = |document: &mut Document| {
        edit(document, 0, |own| {
            for kind in [ControlKind::Columns, ControlKind::SectionStart] {
                own.insert_inline(0, Inline::Control(Arc::new(control(kind, vec![], None))), None);
            }
        });
        edit(document, 3, |own| {
            let mark = Control::of(ControlKind::Mark, None::<Setting>);
            own.insert_inline(1, Inline::Control(Arc::new(mark)), None);
        });
    };
    assert_eq!(rewritten(&[], added), Ok(()));
}

/// 수가 같아도 다른 그림일 수 있다. 새 그림이 원래 있던 그림의 파일을 덮으면 그렇다.
#[test]
fn 그림은_수가_아니라_내용을_견준다() {
    let own = sample();
    let compared = |document, own: &[&str]| Compared {
        document,
        contents: contents(own),
    };
    let edited = |saved: &[&str], lost: &[&str]| {
        compare_edited(&compared(&own, saved), &compared(&own, &["a", "b"]), &told(lost), true)
    };
    assert_eq!(edited(&["a", "b"], &[]), Ok(()));
    assert_eq!(edited(&["a", "a"], &[]), Err("2번 그림의 내용이 다르다".into()));
    // 내용을 모르던 그림은 견줄 것이 없다.
    let unknown = Compared {
        document: &own,
        contents: vec![Some("a".into()), None],
    };
    assert_eq!(
        compare_edited(&compared(&own, &["a", "b"]), &unknown, &told(&[]), true),
        Ok(())
    );

    // 새로 쓰면 번호가 달라지므로 가리키는 자리마다 견준다.
    let mut moved = own.clone();
    edit(&mut moved, 2, |own| *own = holding("그림", vec![picture(2)]));
    let same = |contents: &[&str]| {
        compare_rewritten(
            &compared(&moved, contents),
            &compared(&own, &["a", "b"]),
            &told(&["파트 x 1개"]),
        )
    };
    assert_eq!(same(&["b", "a"]), Ok(()));
    assert_eq!(same(&["a", "b"]), Err("구역 1 문단 3의 그림이 다르다".into()));
}

#[test]
fn 묶음과_채우기와_개체의_그림도_견준다() {
    let fill = |id| Fill {
        image: Some(ImageFill {
            image: image(id),
            alpha: 0,
            mode: 0,
        }),
        ..Fill::default()
    };
    let embedded = |id, chart: Option<u32>| {
        ShapeKind::Embedded(Box::new(Embedded {
            resource: Some(ResourceId(id)),
            chart: chart.map(ResourceId),
            ..Embedded::default()
        }))
    };
    let filled = |id| Shape {
        fill: fill(id),
        ..Shape::default()
    };
    let check = |own: ShapeKind, other: ShapeKind| {
        let [expected, saved] = [own, other].map(|own| document(vec![text(""), holding("", vec![drawn(own)])]));
        let compared = |document| Compared {
            document,
            contents: contents(&["a", "b"]),
        };
        compare_rewritten(&compared(&saved), &compared(&expected), &told(&[])).is_ok()
    };
    assert!(check(
        ShapeKind::Group(vec![filled(1)]),
        ShapeKind::Group(vec![filled(1)])
    ));
    assert!(!check(
        ShapeKind::Group(vec![filled(1)]),
        ShapeKind::Group(vec![filled(2)])
    ));
    assert!(!check(embedded(1, None), embedded(2, None)));
    // hwp는 따로 둔 차트의 자료를 저장소 안에 넣어서 저장소의 내용이 달라진다.
    assert!(check(embedded(1, Some(2)), embedded(2, None)));

    let mut expected = document(vec![text("글")]);
    let styles = Arc::make_mut(&mut expected.styles);
    styles.border_fills.push(BorderFill {
        fill: fill(1),
        ..BorderFill::default()
    });
    let mut saved = expected.clone();
    Arc::make_mut(&mut saved.styles).border_fills.get_mut(1).unwrap().fill = fill(2);
    let compared = |document| Compared {
        document,
        contents: contents(&["a", "b"]),
    };
    let error = compare_rewritten(&compared(&saved), &compared(&expected), &told(&["파트 x 1개"]));
    assert_eq!(error, Err("채우기나 글머리표의 그림이 다르다".into()));
}

/// 구역 정의가 없는 문서를 새로 쓰면 첫 문단의 앞에 정의를 놓고, 보고에는 그만큼 밀린 자리가 적힌다. 말한 손실 때문에 저장이 멈추면 안 된다.
#[test]
fn 앞에_놓은_정의만큼_밀린_자리의_보고도_알아본다() {
    let boxed = |own: Paragraph| control(ControlKind::Shape, vec![(ListRole::TextBox, vec![own])], None);
    let expected = document(vec![holding("글", vec![boxed(text("속"))])]);
    let definition = |kind| control(kind, vec![], None);
    let mut inside = text("속");
    inside.para_shape = ParaShapeId(1);
    let own = vec![
        definition(ControlKind::SectionStart),
        definition(ControlKind::Columns),
        boxed(inside),
    ];
    let saved = document(vec![holding("글", own)]);
    let compare = |lost: &str| {
        let report = SaveReport {
            lost: vec![lost.into()],
            ..Default::default()
        };
        let of = |document| Compared {
            document,
            contents: vec![],
        };
        compare_rewritten(&of(&saved), &of(&expected), &report)
    };
    assert_eq!(
        compare("구역 1 문단 1의 3번째 글자 안의 1번째 글 문단 1: 문단 모양"),
        Ok(())
    );
    assert!(compare("구역 1 문단 1의 1번째 글자 안의 1번째 글 문단 1: 문단 모양").is_err());
}
