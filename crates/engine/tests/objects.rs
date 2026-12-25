//! 그림, 도형, 캡션, 각주

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{ObjectAddress, Session};
use doocom_geom::unit::HwpUnit;
use doocom_model::{frame::*, number::*, object::*, paragraph::*, position::*, resource::ResourceData};
use serde_json::{Value, json};
use std::sync::Arc;

fn run(session: &mut Session, id: &str, params: Value) -> doocom_engine::Outcome {
    session
        .run(id, params.clone())
        .unwrap_or_else(|error| panic!("{id} {params}: {error}"))
}

fn object(session: &Session, address: &str) -> Arc<Control> {
    let at = ObjectAddress::try_from(address.to_owned())
        .unwrap()
        .resolve(session.document())
        .unwrap();
    let own = session.document().paragraph(&at.path).unwrap();
    own.controls()
        .find(|(offset, _)| *offset == at.offset)
        .unwrap()
        .1
        .clone()
}

fn shape(control: &Control) -> &Shape {
    match control.object.as_deref() {
        Some(Object::Shape(own)) => own,
        other => panic!("{other:?}"),
    }
}

fn size(control: &Control) -> (i32, i32) {
    let frame = control.frame.as_ref().unwrap();
    match (frame.width, frame.height) {
        (Extent::Length(width), Extent::Length(height)) => (width.0, height.0),
        other => panic!("{other:?}"),
    }
}

/// 200×100 화소인 BMP의 머리. 크기를 읽는 데는 머리만 있으면 된다.
fn bitmap() -> Vec<u8> {
    let mut own = b"BM".to_vec();
    own.extend([0; 12]);
    own.extend(40_u32.to_le_bytes());
    own.extend(200_i32.to_le_bytes());
    own.extend(100_i32.to_le_bytes());
    own.extend([1, 0, 24, 0]);
    own.extend([0; 24]);
    own
}

#[test]
fn 그림은_화소마다_75로_놓이고_넘치면_글의_너비에_맞춘다() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("그림.bmp");
    std::fs::write(&file, bitmap()).unwrap();
    let mut session = workshop();
    let before = session.document().resources.as_slice().len();
    run(&mut session, "picture.insert", json!({ "at": "s1/p2@0", "file": file }));
    let own = object(&session, "s1/p2/o1");
    // 200×75 = 15,000이 본문 10,000을 넘으므로 줄인다. 높이는 7,500의 3분의 2다.
    assert_eq!(size(&own), (10_000, 5_000));
    let ShapeKind::Picture(picture) = &shape(&own).kind else {
        panic!("그림이 아니다")
    };
    assert_eq!(
        picture.source,
        Some(Size {
            width: HwpUnit(15_000),
            height: HwpUnit(7_500)
        })
    );
    run(
        &mut session,
        "picture.insert",
        json!({ "at": "s1/p3", "file": file, "height": "20pt" }),
    );
    assert_eq!(size(&object(&session, "s1/p3/o1")), (4_000, 2_000));
    // 같은 그림은 한 번만 담는다.
    let resources = session.document().resources.as_slice();
    assert_eq!(resources.len(), before + 1);
    assert!(matches!(&resources[before].data, ResourceData::New(own) if **own == *bitmap()));
    assert_eq!(resources[before].extension, "bmp");
    session.undo();
    session.undo();
    assert_eq!(session.document().resources.as_slice().len(), before);
    for (params, expected) in [
        (
            json!({ "at": "s1/p2", "file": folder.path().join("없다.png") }),
            "없다.png",
        ),
        (json!({ "at": "s1/p2", "data": "aGVsbG8=" }), "PNG"),
        (json!({ "at": "s1/p2", "data": "???" }), "base64"),
        (json!({ "at": "s1/p2" }), "하나만"),
    ] {
        let error = session.run("picture.insert", params).unwrap_err().to_string();
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn 자른_그림은_보이는_만큼_작아지고_되살릴_수_있다() {
    let mut session = workshop();
    // 원래 크기와 놓인 크기가 모두 3000×1500이다.
    run(
        &mut session,
        "picture.crop",
        json!({ "object": "s1/p5/o1", "left": "6pt", "bottom": "5pt" }),
    );
    let own = object(&session, "s1/p5/o1");
    let ShapeKind::Picture(picture) = &shape(&own).kind else {
        panic!("그림이 아니다")
    };
    let crop = |left, top, right, bottom| Crop::new(HwpUnit(left), HwpUnit(top), HwpUnit(right), HwpUnit(bottom));
    assert_eq!((picture.crop, size(&own)), (crop(600, 0, 3000, 1000), (2400, 1000)));
    let formats = session
        .object_formats(&"s1/p5/o1".to_owned().try_into().unwrap())
        .unwrap();
    assert_eq!(
        formats["picture"]["crop"],
        json!({ "left": "6pt", "right": "0pt", "top": "0pt", "bottom": "5pt" })
    );
    run(
        &mut session,
        "picture.crop",
        json!({ "object": "s1/p5/o1", "left": "0pt", "bottom": "0pt" }),
    );
    assert_eq!(size(&object(&session, "s1/p5/o1")), (3000, 1500));
    let error = session
        .run("picture.crop", json!({ "object": "s1/p5/o1", "left": "30pt" }))
        .unwrap_err()
        .to_string();
    assert!(error.contains("30pt × 15pt"), "{error}");
}

#[test]
fn 크기를_하나만_적으면_비율을_지키고_글상자의_글이_놓이는_너비도_따라간다() {
    let mut session = workshop();
    run(
        &mut session,
        "object.resize",
        json!({ "object": "s1/p5/o2", "width": "60pt" }),
    );
    let own = object(&session, "s1/p5/o2");
    assert_eq!((size(&own), shape(&own).current.width), ((6000, 3000), HwpUnit(6000)));
    let error = session
        .run("object.resize", json!({ "object": "s1/p4/t1", "width": "60pt" }))
        .unwrap_err()
        .to_string();
    assert!(error.contains("table.resize"), "{error}");
}

#[test]
fn 묶음을_늘이면_안의_도형도_같은_자리에서_늘어난다() {
    // 행렬이 있는 도형: 만들 때 100×100이고, 두 배로 늘려 (10, 20)에 놓였다.
    use doocom_geom::drawing::Transform;
    let matrix = |a: f64, d: f64, tx: f64, ty: f64| {
        Matrix::new(Transform {
            a,
            b: 0.0,
            c: 0.0,
            d,
            tx,
            ty,
        })
        .unwrap()
    };
    let step = |scale| Step {
        scale,
        turn: Matrix::default(),
    };
    let child = Shape {
        placing: Placing::new(matrix(1.0, 1.0, 10.0, 20.0), vec![step(matrix(2.0, 2.0, 0.0, 0.0))]).unwrap(),
        ..Shape::default()
    };
    let group = Shape {
        kind: ShapeKind::Group(vec![child]),
        ..Shape::default()
    };
    let own = group.stretched(3.0, 0.5).unwrap();
    let ShapeKind::Group(children) = &own.kind else {
        panic!("묶음이 아니다")
    };
    assert_eq!(
        children[0].placing.whole().transform(),
        Transform {
            a: 6.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            tx: 30.0,
            ty: 10.0
        }
    );
    // 90도 돌린 것은 비율을 지킬 때만 늘일 수 있다.
    let turn = Matrix::new(Transform {
        a: 0.0,
        b: 1.0,
        c: -1.0,
        d: 0.0,
        tx: 100.0,
        ty: 0.0,
    })
    .unwrap();
    let turned = Shape {
        placing: Placing::new(
            Matrix::default(),
            vec![Step {
                scale: Matrix::default(),
                turn,
            }],
        )
        .unwrap(),
        ..Shape::default()
    };
    assert!(turned.stretched(2.0, 1.0).is_none());
    assert_eq!(
        turned.stretched(2.0, 2.0).unwrap().placing.whole().transform(),
        Transform {
            a: 0.0,
            b: 2.0,
            c: -2.0,
            d: 0.0,
            tx: 200.0,
            ty: 0.0
        }
    );
}

#[test]
fn 배치를_바꾸면_적지_않은_것은_남는다() {
    let mut session = workshop();
    let set = json!({ "as_character": false, "wrap": "square", "horizontal": { "from": "page", "align": "end" }, "margin": { "left": "3pt" }, "z_order": 7 });
    run(
        &mut session,
        "object.format",
        json!({ "object": "s1/p5/o1", "set": set }),
    );
    let own = object(&session, "s1/p5/o1");
    let frame = own.frame.as_ref().unwrap();
    assert_eq!(
        (frame.as_character, frame.wrap, frame.z_order),
        (false, TextWrap::Square, 7)
    );
    assert_eq!(
        frame.horizontal,
        doocom_model::frame::Position {
            area: Area::Page,
            align: Align::End,
            offset: HwpUnit::ZERO
        }
    );
    assert_eq!(
        (frame.margin.left, frame.margin.right, frame.vertical.area),
        (HwpUnit(300), HwpUnit::ZERO, Area::Paragraph)
    );
    session.pages();
    let error = session
        .run(
            "object.format",
            json!({ "object": "s1/p5/o1", "set": { "vertical": { "from": "column" } } }),
        )
        .unwrap_err();
    assert!(error.to_string().contains("paragraph"), "{error}");
}

#[test]
fn 글상자와_도형을_넣고_지운다() {
    let mut session = workshop();
    let outcome = run(
        &mut session,
        "shape.insert",
        json!({ "at": "s1/p2@2", "kind": "text_box", "width": "50pt", "height": "30pt", "text": "가\n나" }),
    );
    assert_eq!(outcome.caret, address("s1/p2/o1/p1@0"));
    run(&mut session, "text.insert", json!({ "at": "s1/p2/o1/p2", "text": "!" }));
    let own = object(&session, "s1/p2/o1");
    assert_eq!(own.lists[0].paragraphs[1].plain_text(), "나!");
    let own = shape(&own);
    // 50pt에서 1mm(283)씩 뺀 것이 글의 너비다.
    assert_eq!((own.text.unwrap().width, own.id), (HwpUnit(5000 - 566), own.id.max(1)));
    assert_eq!(texts(&session)[1], "바사 아자차");
    for kind in ["rectangle", "ellipse", "line", "arc"] {
        run(
            &mut session,
            "shape.insert",
            json!({ "at": "s1/p7", "kind": kind, "width": "30pt", "height": "10pt" }),
        );
    }
    session.pages();
    let mut ids: Vec<u32> = (1..=4)
        .map(|at| shape(&object(&session, &format!("s1/p7/o{at}"))).id)
        .collect();
    ids.dedup();
    assert_eq!(ids.len(), 4, "도형마다 번호가 다르다");
    run(&mut session, "object.delete", json!({ "object": "s1/p2/o1" }));
    let own = session.document().paragraph(&ParagraphPath::body(0, 1)).unwrap();
    assert_eq!(
        (own.controls().count(), texts(&session)[1].as_str()),
        (0, "바사 아자차")
    );
    let error = session
        .run(
            "shape.insert",
            json!({ "at": "s1/p7", "kind": "line", "width": "0pt", "height": "0pt" }),
        )
        .unwrap_err();
    assert!(error.to_string().contains("너무 작다"), "{error}");
}

#[test]
fn 새_캡션은_번호로_시작하고_번호는_저절로_매겨진다() {
    let mut session = workshop();
    let outcome = run(
        &mut session,
        "object.caption",
        json!({ "object": "s1/p5/o1", "caption": {}, "text": "매출" }),
    );
    assert_eq!(outcome.caret, address("s1/p5/o1/caption/p1@7"));
    let own = object(&session, "s1/p5/o1");
    let caption = &own.lists.last().unwrap().paragraphs[0];
    assert_eq!(caption.plain_text(), "그림  매출");
    let number = caption.controls().next().unwrap().1.setting.clone();
    assert!(matches!(
        number,
        Some(Setting::AutoNumber(AutoNumber {
            kind: NumberKind::Figure,
            ..
        }))
    ));
    assert_eq!(
        own.frame.as_ref().unwrap().caption.map(|own| (own.side, own.gap)),
        Some((CaptionSide::Bottom, HwpUnit(850)))
    );
    // 있던 캡션은 틀만 바꾸면 글이 남는다.
    run(
        &mut session,
        "object.caption",
        json!({ "object": "s1/p4/t1", "caption": { "side": "top" } }),
    );
    let own = object(&session, "s1/p4/t1");
    assert_eq!(own.lists.last().unwrap().paragraphs[0].plain_text(), "표 이름");
    assert_eq!(
        own.frame.as_ref().unwrap().caption.map(|own| own.side),
        Some(CaptionSide::Top)
    );
    run(
        &mut session,
        "object.caption",
        json!({ "object": "s1/p4/t1", "caption": "none" }),
    );
    let own = object(&session, "s1/p4/t1");
    assert!(own.frame.as_ref().unwrap().caption.is_none() && own.lists.iter().all(|list| list.role == ListRole::Cell));
}

#[test]
fn 각주는_번호와_빈칸으로_시작하고_주석_안에는_달_수_없다() {
    let mut session = workshop();
    let outcome = run(
        &mut session,
        "note.insert",
        json!({ "at": "s1/p2@2", "kind": "footnote", "text": "기준" }),
    );
    assert_eq!(outcome.caret, address("s1/p2/n1/p1@4"));
    let own = object(&session, "s1/p2/n1");
    let note = &own.lists[0].paragraphs[0];
    assert_eq!(
        (note.plain_text().as_str(), own.setting.clone()),
        (" 기준", Some(Setting::Note(NoteKind::Footnote)))
    );
    let number = note.controls().next().unwrap().1.setting.clone();
    assert!(matches!(
        number,
        Some(Setting::AutoNumber(AutoNumber {
            kind: NumberKind::Footnote,
            ..
        }))
    ));
    let error = session
        .run("note.insert", json!({ "at": "s1/p2/n1/p1", "kind": "endnote" }))
        .unwrap_err();
    assert!(error.to_string().contains("안에는"), "{error}");
    // 글과 함께 고른 각주는 지우라고 할 때만 지워진다.
    run(
        &mut session,
        "text.delete",
        json!({ "from": "s1/p2@1", "to": "s1/p2@4" }),
    );
    assert_eq!(
        session
            .document()
            .paragraph(&ParagraphPath::body(0, 1))
            .unwrap()
            .controls()
            .count(),
        1
    );
    session.undo();
    run(
        &mut session,
        "text.delete",
        json!({ "from": "s1/p2@1", "to": "s1/p2@4", "objects": true }),
    );
    assert_eq!(
        session
            .document()
            .paragraph(&ParagraphPath::body(0, 1))
            .unwrap()
            .controls()
            .count(),
        0
    );
}

#[test]
fn 길이가_0인_축만_바꾸면_그_축만_바뀐다() {
    let mut session = doocom_engine::Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    run(
        &mut session,
        "shape.insert",
        json!({ "at": "s1/p1", "kind": "line", "width": "0pt", "height": "50pt" }),
    );
    run(
        &mut session,
        "object.resize",
        json!({ "object": "s1/p1/o1", "width": "10pt" }),
    );
    let frame = object(&session, "s1/p1/o1").frame.clone().unwrap();
    assert_eq!(
        (frame.width, frame.height),
        (Extent::Length(HwpUnit(1000)), Extent::Length(HwpUnit(5000)))
    );

    // 가로 직선(높이 0)에서 높이만 바꿀 때도 같다.
    run(
        &mut session,
        "shape.insert",
        json!({ "at": "s1/p1", "kind": "line", "width": "40pt", "height": "0pt" }),
    );
    run(
        &mut session,
        "object.resize",
        json!({ "object": "s1/p1/o2", "height": "15pt" }),
    );
    let frame = object(&session, "s1/p1/o2").frame.clone().unwrap();
    assert_eq!(
        (frame.width, frame.height),
        (Extent::Length(HwpUnit(4000)), Extent::Length(HwpUnit(1500)))
    );
}
