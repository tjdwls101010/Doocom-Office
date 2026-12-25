//! 그림, 도형, 캡션, 각주

#![allow(clippy::unwrap_used)]

mod common;

use base64::{Engine as _, engine::general_purpose::STANDARD};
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

/// 사진기가 적는 방향(EXIF)만 있는 JPEG의 머리. 내용은 없지만 크기를 알 수 있다. 가로 400, 세로 300화소다.
fn photo(orientation: u8, little: bool) -> Vec<u8> {
    let short = |own: u16| if little { own.to_le_bytes() } else { own.to_be_bytes() };
    let long = |own: u32| if little { own.to_le_bytes() } else { own.to_be_bytes() };
    let mut tiff = if little { b"II".to_vec() } else { b"MM".to_vec() };
    tiff.extend([&short(42)[..], &long(8), &short(1), &short(0x0112), &short(3), &long(1)].concat());
    tiff.extend([&short(orientation.into())[..], &[0, 0], &long(0)].concat());
    let exif = [b"Exif\0\0", &tiff[..]].concat();
    let segment = |mark: u8, own: &[u8]| [&[0xFF, mark], &(own.len() as u16 + 2).to_be_bytes()[..], own].concat();
    let frame = [8, 1, 44, 1, 144, 1, 1, 0x11, 0];
    [
        &[0xFF, 0xD8][..],
        &segment(0xE0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0"),
        &segment(0xE1, &exif),
        &segment(0xC0, &frame),
        &[0xFF, 0xD9],
    ]
    .concat()
}

/// 휴대전화는 세워 찍은 사진을 누인 채로 두고 방향을 6으로 적는다. 한컴 뷰어는 그 방향을 보지 않아, 그대로 넣으면 누워 보인다.
#[test]
fn 돌려_찍은_사진은_바로_세워_넣는다() {
    for (orientation, degrees, mirrored) in [
        (1, 0, false),
        (3, 180, false),
        (6, 90, false),
        (8, 270, false),
        (5, 270, true),
    ] {
        for little in [true, false] {
            let mut session = workshop();
            let data = STANDARD.encode(photo(orientation, little));
            let params = json!({ "at": "s1/p2@0", "data": data, "width": "30pt" });
            run(&mut session, "picture.insert", params);
            let own = object(&session, "s1/p2/o1");
            // 적은 너비는 바로 선 사진의 너비다.
            let expected = if degrees % 180 == 0 {
                (3_000, 2_250)
            } else {
                (3_000, 4_000)
            };
            assert_eq!(size(&own), expected, "{orientation}");
            let shape = shape(&own);
            assert_eq!(
                (shape.rotation.degrees, shape.flip.horizontal),
                (degrees, mirrored),
                "{orientation}"
            );
        }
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

/// 문단마다 한 쪽씩인 세 쪽짜리 문서. 둘째 쪽에는 문단이 둘이다.
fn pages() -> Session {
    let mut session = Session::from_bytes(
        &hwpx(&[
            ("<hp:t>하나</hp:t>", &[]),
            ("<hp:t>둘</hp:t>", &[]),
            ("<hp:t>둘째</hp:t>", &[]),
            ("<hp:t>셋</hp:t>", &[]),
        ]),
        fonts(),
    )
    .unwrap();
    for at in ["s1/p2", "s1/p4"] {
        run(&mut session, "page.break", json!({ "at": at }));
    }
    session
}

#[test]
fn 떠_있는_개체를_다른_쪽의_자리로_옮긴다() {
    let mut session = pages();
    assert_eq!(session.statistics().pages, 3);
    // 문단에서, 종이에서, 오른쪽 아래에서 잰 것 모두 놓은 곳에 있다.
    for place in [
        json!({}),
        json!({ "horizontal": { "from": "paper", "align": "start", "offset": "0pt" }, "vertical": { "from": "paper", "align": "start", "offset": "0pt" } }),
        json!({ "horizontal": { "from": "page", "align": "end", "offset": "0pt" }, "vertical": { "from": "paper", "align": "end", "offset": "0pt" } }),
    ] {
        let mut session = pages();
        run(
            &mut session,
            "shape.insert",
            json!({ "at": "s1/p1", "kind": "rectangle", "width": "20pt", "height": "10pt", "as_character": false }),
        );
        run(
            &mut session,
            "object.format",
            json!({ "object": "s1/p1/o1", "set": place }),
        );
        let before = session.document().clone();
        let own = json!({ "object": "s1/p1/o1", "page": 2, "x": "30pt", "y": "45pt" });
        run(&mut session, "object.move", own);
        let own = session.geometry(1).objects;
        assert_eq!(own.len(), 1, "{place}");
        assert!(
            (own[0].x - 30.0).abs() < 0.6 && (own[0].y - 45.0).abs() < 0.6,
            "{place} {own:?}"
        );
        assert!(session.geometry(0).objects.is_empty());
        let at = own[0].object.to_string();
        assert!(at == "s1/p2/o1" || at == "s1/p3/o1", "{at}");
        assert_eq!(texts(&session), ["하나", "둘", "둘째", "셋"]);
        assert!(session.undo());
        assert!(*session.document() == before);
    }
    // 글자처럼 취급하던 것도 옮기면 떠 있는 것이 된다.
    let mut session = pages();
    let own = json!({ "at": "s1/p1", "kind": "rectangle", "width": "20pt", "height": "10pt", "as_character": true });
    run(&mut session, "shape.insert", own);
    run(
        &mut session,
        "object.move",
        json!({ "object": "s1/p1/o1", "page": 3, "x": "10pt", "y": "60pt" }),
    );
    let own = session.geometry(2).objects;
    assert!(
        (own[0].x - 10.0).abs() < 0.6 && (own[0].y - 60.0).abs() < 0.6,
        "{own:?}"
    );
    let error = session.run(
        "object.move",
        json!({ "object": own[0].object, "page": 9, "x": "0pt", "y": "0pt" }),
    );
    assert!(error.unwrap_err().to_string().contains("9쪽이 없다. 이 문서는 3쪽이다"));
}

#[test]
fn 옮긴_개체는_링크를_데려가고_달린_문단의_모양을_바꾸지_않는다() {
    let mut session = Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p1", "text": "하나\n둘\n" }),
    );
    run(
        &mut session,
        "para.format",
        json!({ "from": "s1/p1", "to": "s1/p1", "set": { "alignment": "center" } }),
    );
    run(&mut session, "page.break", json!({ "at": "s1/p3" }));
    let own = json!({ "at": "s1/p1", "kind": "rectangle", "width": "20pt", "height": "10pt" });
    run(&mut session, "shape.insert", own);
    let at = session.geometry(0).objects[0].object.to_string();
    let host = at.rsplit_once('/').unwrap().0.to_owned();
    // 도형 하나만 감싼다.
    let shape = {
        let path = &session.document().paragraphs().next().unwrap().1;
        path.controls().find(|(_, own)| own.object.is_some()).unwrap().0
    };
    run(
        &mut session,
        "field.hyperlink",
        json!({ "kind": "web", "from": format!("{host}@{shape}"), "to": format!("{host}@{}", shape + 1), "target": "https://example.com" }),
    );
    let object = session.geometry(0).objects[0].object.clone();
    let shape_of = |session: &Session| session.document().paragraphs().last().unwrap().1.para_shape;
    let before = shape_of(&session);
    run(
        &mut session,
        "object.move",
        json!({ "object": object, "page": 2, "x": "40pt", "y": "60pt" }),
    );
    assert_eq!(session.geometry(1).objects.len(), 1);
    assert_eq!(shape_of(&session), before, "빈 문단이 가운데로 옮겨졌다");
    let links = |own: &std::sync::Arc<doocom_model::paragraph::Paragraph>| {
        own.controls().filter(|(_, own)| own.field().is_some()).count()
    };
    let counts: Vec<_> = session.document().paragraphs().map(|(_, own)| links(own)).collect();
    assert_eq!(counts, [0, 0, 1]);
}

#[test]
fn 옮기면_문서가_짧아지는_큰_표는_놓으려던_쪽의_글을_따라간다() {
    let mut session = pages();
    // 한 쪽을 거의 다 차지한다.
    let height = {
        let page = session.pages().iter().next().unwrap().body().height;
        format!("{}pt", f64::from(page.0) / 100.0 - 5.0)
    };
    run(
        &mut session,
        "shape.insert",
        json!({ "at": "s1/p1", "kind": "rectangle", "width": "20pt", "height": height, "as_character": false }),
    );
    run(
        &mut session,
        "object.format",
        json!({ "object": "s1/p1/o1", "set": { "wrap": "top_and_bottom" } }),
    );
    let count = session.statistics().pages;
    assert!(count > 3, "{count}");
    run(
        &mut session,
        "object.move",
        json!({ "object": "s1/p1/o1", "page": count, "x": "10pt", "y": "20pt" }),
    );
    let last = session.statistics().pages;
    let shown: Vec<_> = (0..last).map(|page| session.geometry(page).objects.len()).collect();
    assert_eq!(shown.iter().sum::<usize>(), 1);
    assert!(shown[0] == 0, "{shown:?}");
}
