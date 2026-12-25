//! 명령으로 고친 문서를 저장하고 다시 열어도 같은 문서인가. 두 형식에서 본다.

#![allow(clippy::unwrap_used)]

mod common;

use common::{arguments::*, *};
use doocom_engine::{CommandInfo, FileFormat, Session, commands};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    columns::Columns,
    document::Document,
    frame::Extent,
    number::MasterPages,
    object::{Object, ShapeKind},
    paragraph::{Breaks, Control, ControlKind, Inline, Paragraph, Setting},
    position::{ParagraphPath, Position},
    resource::{Resource, ResourceData},
    save,
    stored_layout::SettledLayout,
    style::{BorderFill, Fill, Image, ImageEffect, ImageFill, LineKind, ResourceId, UnderlinePlace},
};
use serde_json::{Value, json};
use std::{
    io::{Cursor, Read, Write},
    sync::Arc,
};

/// 작업대 문서를 hwp로 바꾼 것
fn workshop_as_hwp() -> Session {
    as_hwp(&workshop_bytes(&[FIELDS.0, FIELDS.1]))
}

fn as_hwp(hwpx: &[u8]) -> Session {
    let opened = doocom_hwpx::read(hwpx).unwrap();
    let document = save::with_contents(&opened.document, |token| opened.source.resource(token));
    let (bytes, _) = doocom_hwp5::write(&document, &SettledLayout::default(), None, None).unwrap();
    Session::from_bytes(&bytes, fonts()).unwrap()
}

/// 처음으로 다른 곳. 이름표(`source`, `pair`)는 읽을 때마다 새로 붙으므로 견주지 않는다.
fn difference(before: &Document, after: &Document) -> Option<String> {
    if before.sections.len() != after.sections.len() {
        return Some("구역의 수".into());
    }
    for (a, b) in before.sections.iter().zip(&after.sections) {
        let mut setup = b.setup;
        // 정하지 않은 쪽 테두리는 한글처럼 "테두리 없음"으로 적힌다.
        let borders = [
            (&a.setup.borders.every, &mut setup.borders.every),
            (&a.setup.borders.even, &mut setup.borders.even),
            (&a.setup.borders.odd, &mut setup.borders.odd),
        ];
        for (before, after) in borders {
            *after = after.filter(|_| before.is_some());
        }
        if (a.page, a.setup, a.outline, a.paragraphs.len()) != (b.page, setup, b.outline, b.paragraphs.len()) {
            return Some(format!("구역: {:?} → {setup:?}", a.setup));
        }
    }
    let bare = |control: &Control| {
        let lists: Vec<_> = control
            .lists
            .iter()
            .map(|list| (list.role, list.paragraphs.len()))
            .collect();
        let Control {
            kind,
            table,
            frame,
            object,
            setting,
            ..
        } = control.clone();
        (kind, lists, table, frame, object, setting)
    };
    let (mut old, mut new) = (before.every_paragraph(), after.every_paragraph());
    loop {
        let ((path, a), (_, b)) = match (old.next(), new.next()) {
            (None, None) => return None,
            (Some(a), Some(b)) => (a, b),
            _ => return Some("문단의 수".into()),
        };
        let shapes = |own: &Paragraph| {
            // 구역과 단이 바뀐다는 표시는 hwp에만 따로 있다. hwpx는 구역 정의와 단 설정이 그 뜻이다.
            let breaks = (own.breaks.page, own.breaks.column);
            // hwp에는 형광펜처럼 폭 없는 표시의 글자 모양을 적을 자리가 없다. 보이지 않으므로 그 자리의 모양은 견주지 않는다.
            let marks: Vec<usize> = own
                .controls()
                .filter(|(_, own)| own.kind == ControlKind::Mark)
                .map(|(at, _)| at)
                .collect();
            let seen = (0..own.len()).filter(|at| !marks.contains(at));
            let looks: Vec<_> = seen.map(|at| own.shape_at(at)).collect();
            (own.para_shape, own.style, breaks, looks)
        };
        if a.units() != b.units() || shapes(a) != shapes(b) {
            return Some(format!(
                "{path:?}의 글이나 모양: {:?} {:?} → {:?} {:?}",
                a.units(),
                shapes(a),
                b.units(),
                shapes(b)
            ));
        }
        for (a, b) in a.inlines().iter().zip(b.inlines()) {
            if let (Inline::Control(a), Inline::Control(b)) = (a, b)
                && bare(a) != bare(b)
            {
                return Some(format!("{path:?}: {:?} → {:?}", bare(a), bare(b)));
            }
        }
    }
}

/// 저장할 형식에 자리가 없는 값과, 그때 잃었다고 말해야 하는 것. 이런 값은 말만 하면 된다.
fn untold_values(document: &Document) -> Vec<&'static str> {
    let mut out = vec![];
    // 한컴이 공개한 OWPML 모델에 쪽 번호를 직접 정하는 갈래와 무늬 효과의 이름이 없다.
    if document
        .sections
        .iter()
        .any(|own| own.setup.start_numbers.page.is_some())
    {
        out.push("담지 못한 구역 설정");
    }
    let patterned = document.every_paragraph().any(|(_, own)| {
        own.controls().any(|(_, own)| match own.object.as_deref() {
            Some(Object::Shape(own)) => {
                matches!(&own.kind, ShapeKind::Picture(own) if own.image.is_some_and(|own| own.effect == ImageEffect::Pattern))
            }
            _ => false,
        })
    });
    if patterned {
        out.push("담지 못한 개체의 내용");
    }
    // hwp는 밑줄의 선을 4비트로 적어 열일곱째 종류를 담지 못하고, 취소선을 가운데 밑줄에도 적어 둘을 가르지 못한다.
    let unlined = document.styles.char_shapes.iter().any(|own| {
        own.underline
            .is_some_and(|line| line.kind == LineKind::Thin3dReversed || line.place == UnderlinePlace::Center)
    });
    if unlined {
        out.push("바뀐 글자 모양");
    }
    out
}

/// 한 문단에서 끝나지 않는 형광펜이 있는가
fn has_long_highlight(document: &Document) -> bool {
    document.every_paragraph().any(|(_, own)| {
        let marks = own.controls().filter(|(_, own)| own.kind == ControlKind::Mark);
        let pairs: Vec<_> = marks.map(|(_, own)| own.pair).collect();
        pairs
            .iter()
            .any(|own| pairs.iter().filter(|other| *other == own).count() != 2)
    })
}

/// 저장하면서 잃거나 달라진 것. 저장할 때 스스로 하는 확인까지 거친다.
fn harm(session: &mut Session) -> Option<String> {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("저장");
    let report = match session.save_as(&path, true, true) {
        Ok(own) => own,
        Err(error) => return Some(error.to_string()),
    };
    let bytes = std::fs::read(&path).unwrap();
    let untold = untold_values(session.document());
    if report
        .lost
        .iter()
        .any(|own| !untold.iter().any(|known| own.ends_with(known)))
    {
        return Some(format!("잃음 {:?}", report.lost));
    }
    if !report.lost.is_empty() {
        return None;
    }
    let again = Session::from_bytes(&bytes, fonts()).unwrap();
    // hwp는 형광펜을 문단마다 적는다. 문단에 걸친 것은 문단마다의 것으로 나뉘어 돌아오고, 보이는 것은 같다.
    if session.format() == FileFormat::Hwp && has_long_highlight(session.document()) {
        return None;
    }
    difference(session.document(), again.document())
}

#[test]
fn 명령마다_고친_문서가_저장해도_같다() {
    let mut wrong = vec![];
    for (format, open) in [
        ("hwpx", workshop_with_fields as fn() -> Session),
        ("hwp", workshop_as_hwp),
    ] {
        wrong.extend(harm(&mut open()).map(|own| format!("{format}: {own}")));
        for command in commands() {
            let example: Value = serde_json::from_str(command.example).unwrap();
            let mut session = open();
            prepare(&mut session, command.id);
            if let Err(error) = session.run(command.id, example) {
                wrong.push(format!("{format} {}: {error}", command.id));
                continue;
            }
            wrong.extend(harm(&mut session).map(|own| format!("{format} {}: {own}", command.id)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn 무작위_명령을_이어_부른_문서도_저장해도_같다() {
    let schemas: Vec<(&CommandInfo, Value)> = commands().iter().map(|own| (own, own.schema())).collect();
    let mut wrong = vec![];
    for (format, open) in [
        ("hwpx", workshop_with_fields as fn() -> Session),
        ("hwp", workshop_as_hwp),
    ] {
        for seed in 1..=24_u64 {
            let (mut session, mut dice) = (open(), Dice(seed * 0x9E37_79B9));
            for step in 0..40 {
                let (command, schema) = dice.pick(&schemas);
                let params = arguments(&session, &Places::of(&session), schema, &mut dice);
                if session.run(command.id, params.clone()).is_err() {
                    continue;
                }
                if let Some(own) = harm(&mut session) {
                    wrong.push(format!("{format} {seed}의 {step}번째 {} {params}: {own}", command.id));
                    break;
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// 저장하고 다시 연 것. 잃은 것이 없어야 한다.
fn saved(session: &mut Session) -> Session {
    let (bytes, report) = session.to_bytes().unwrap();
    assert_eq!(report.lost, [""; 0]);
    Session::from_bytes(&bytes, fonts()).unwrap()
}

/// 글자 스타일이 두른 구간마다 그 스타일의 이름
fn styled(session: &Session) -> Vec<String> {
    let document = session.document();
    let controls = document.every_paragraph().flat_map(|(_, own)| own.controls());
    let names = controls.filter_map(|(_, own)| match own.setting {
        Some(Setting::CharStyle(id)) => Some(document.styles.named[id.0 as usize].name.clone()),
        _ => None,
    });
    names.collect()
}

/// 앞의 스타일을 지우면 뒤의 스타일은 번호가 당겨진다. 문단은 바탕글이라 문단에서 바뀌는 것은 표시뿐이다.
#[test]
fn 앞의_스타일을_지워도_글자_스타일은_같은_스타일을_가리킨다() {
    let more = r#"<hp:t>가</hp:t><hp:t charStyleIDRef="2">나다</hp:t><hp:t>라</hp:t>"#;
    let with_style = |own: String| {
        own.replace(r#"<hh:styles itemCnt="2">"#, r#"<hh:styles itemCnt="3">"#).replace(
            "</hh:styles>",
            r#"<hh:style id="2" type="CHAR" name="강조" engName="Strong" paraPrIDRef="0" charPrIDRef="1" nextStyleIDRef="2" langID="1042" lockForm="0"/></hh:styles>"#,
        )
    };
    let bytes = patched(&workshop_bytes(&[more]), with_style, &[]);
    for mut session in [Session::from_bytes(&bytes, fonts()).unwrap(), as_hwp(&bytes)] {
        assert_eq!(styled(&session), ["강조"]);
        session.run("style.delete", json!({ "style": "제목" })).unwrap();
        assert_eq!(styled(&session), ["강조"]);
        assert_eq!(styled(&saved(&mut session)), ["강조"], "{:?}", session.format());
        // 문단까지 새로 적을 때도 같다.
        session
            .run("text.insert", json!({ "at": "s1/p8@0", "text": "새" }))
            .unwrap();
        assert_eq!(styled(&saved(&mut session)), ["강조"], "{:?}", session.format());
    }
}

/// 다른 프로그램이 만든 파일은 목차에 없는 그림을 가리키기도 한다. 새 그림이 그 이름을 받으면 배경이 없던 곳에 새 그림이 나타난다.
#[test]
fn 새_그림은_없는_그림을_가리키던_이름을_받지_않는다() {
    let image = |name: &str| {
        format!(r#"<hc:img binaryItemIDRef="{name}" bright="0" contrast="0" effect="REAL_PIC" alpha="0"/>"#)
    };
    let fill = format!(
        r#"<hh:borderFill id="2"><hc:fillBrush><hc:imgBrush mode="TILE">{}</hc:imgBrush></hc:fillBrush></hh:borderFill></hh:borderFills>"#,
        image("image2")
    );
    let dangling = |own: String| {
        let own = own.replace("</hh:borderFills>", &fill);
        // 본문의 그림도 하나는 없는 것을 가리킨다.
        own.replacen(
            r#"binaryItemIDRef="image1" bright"#,
            r#"binaryItemIDRef="image3" bright"#,
            1,
        )
    };
    let bytes = patched(&workshop_bytes(&[]), dangling, &[]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    let shown = |session: &Session| {
        let document = session.document();
        let fills = document.styles.border_fills.as_slice().iter();
        let controls = document.every_paragraph().flat_map(|(_, own)| own.controls());
        let pictures = controls.filter(|(_, own)| match own.object.as_deref() {
            Some(Object::Shape(own)) => matches!(&own.kind, ShapeKind::Picture(own) if own.image.is_some()),
            _ => false,
        });
        (fills.filter(|own| own.fill.image.is_some()).count(), pictures.count())
    };
    assert_eq!(shown(&session), (0, 0));
    for paragraph in ["s1/p1", "s1/p2"] {
        let picture = json!({ "at": paragraph, "data": PNG_TEXT });
        session.run("picture.insert", picture).unwrap();
    }
    assert_eq!(shown(&session), (0, 2));
    assert_eq!(shown(&saved(&mut session)), (0, 2));
}

#[test]
fn 구역을_나눠도_바탕쪽이_쓰이는_쪽을_물려받는다() {
    let page = |id: &str, kind: &str| {
        let body =
            r#"<hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>바탕</hp:t></hp:run></hp:p>"#;
        format!(r#"<masterPage {HP} id="{id}" type="{kind}"><hp:subList>{body}</hp:subList></masterPage>"#)
    };
    let link = |own: String| {
        let own = own.replace(
            "</hp:pagePr>",
            r#"</hp:pagePr><hp:masterPage idRef="masterpage0"/><hp:masterPage idRef="masterpage1"/>"#,
        );
        let item = |id: &str| format!(r#"<opf:item id="{id}" href="Contents/{id}.xml" media-type="application/xml"/>"#);
        let items = item("masterpage0") + &item("masterpage1") + "</opf:manifest>";
        own.replace("</opf:manifest>", &items)
    };
    let (even, odd) = (page("masterpage0", "EVEN"), page("masterpage1", "ODD"));
    let parts = [
        ("Contents/masterpage0.xml", &even[..]),
        ("Contents/masterpage1.xml", &odd[..]),
    ];
    let bytes = patched(&workshop_bytes(&[]), link, &parts);
    let kinds = |session: &Session| -> Vec<Vec<MasterPages>> {
        let first = session.document().sections.iter().map(|own| own.paragraphs[0].clone());
        let kinds = first.map(|own| {
            let found = own.controls().find_map(|(_, own)| match &own.setting {
                Some(Setting::MasterPages(own)) => Some(own.iter().map(|own| own.pages).collect()),
                _ => None,
            });
            found.unwrap_or_default()
        });
        kinds.collect()
    };
    let both = || vec![MasterPages::Even, MasterPages::Odd];
    for mut session in [Session::from_bytes(&bytes, fonts()).unwrap(), as_hwp(&bytes)] {
        assert_eq!(kinds(&session), [both()]);
        session.run("section.split", json!({ "at": "s1/p2" })).unwrap();
        assert_eq!(kinds(&saved(&mut session)), [both(), both()], "{:?}", session.format());
    }
}

/// 크기의 기준을 종이로 적은, 글자처럼 취급한 개체는 크기가 길이다. 글자처럼 취급하지 않게 되면 같은 수가 종이의 비율이 된다.
#[test]
fn 글자처럼_취급하던_개체를_떼어_놓아도_크기가_같다() {
    let paper = |own: String| {
        own.replace(
            r#"<hp:sz width="9000" widthRelTo="ABSOLUTE" height="3900" heightRelTo="ABSOLUTE""#,
            r#"<hp:sz width="9000" widthRelTo="PAPER" height="3900" heightRelTo="PAPER""#,
        )
    };
    let bytes = patched(&workshop_bytes(&[]), paper, &[]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    let size = |session: &Session| {
        let own = &session.document().sections[0].paragraphs[3];
        let table = own.controls().find_map(|(_, own)| own.frame.clone()).unwrap();
        (table.width, table.height)
    };
    let expected = (Extent::Length(HwpUnit(9000)), Extent::Length(HwpUnit(3900)));
    assert_eq!(size(&session), expected);
    let free = json!({ "object": "s1/p4/t1", "set": { "as_character": false } });
    session.run("object.format", free).unwrap();
    assert_eq!(size(&saved(&mut session)), expected);
}

/// 다른 프로그램은 모양 표의 번호를 건너뛰기도 한다. 읽을 때 채운 빈 자리를 명령이 쓰면 파일에도 그 항목이 있어야 한다.
#[test]
fn 번호를_건너뛴_모양_표에_없는_항목을_가리키지_않는다() {
    let line = r##"type="SOLID" width="0.4 mm" color="#FF0000""##;
    let fifth = format!(r#"<hh:borderFill id="5"><hh:leftBorder {line}/></hh:borderFill></hh:borderFills>"#);
    let gapped = |own: String| own.replace("</hh:borderFills>", &fifth);
    let bytes = patched(&workshop_bytes(&[]), gapped, &[]);
    let dangling = |bytes: &[u8]| -> Vec<String> {
        let found = doocom_hwpx::validate(bytes, None).unwrap().into_iter();
        found
            .filter(|own| own.rule == "가리키는 테두리" && own.detail.contains("을 가리킨다"))
            .map(|own| own.detail)
            .collect()
    };
    let before = dangling(&bytes);
    let clear = json!({ "table": "s1/p4/t1", "edges": ["all"], "line": "none" });
    // 칸만 바꾼 것과, 모양 표까지 함께 바꾼 것
    let color = json!({ "from": "s1/p1", "to": "s1/p1", "set": { "color": "#00FF00" } });
    for more in [None, Some(color)] {
        let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
        session.run("cell.border", clear.clone()).unwrap();
        if let Some(more) = more {
            session.run("char.format", more).unwrap();
        }
        let (written, report) = session.to_bytes().unwrap();
        assert_eq!(report.lost, [""; 0]);
        assert_eq!(dangling(&written), before);
        assert_eq!(
            difference(
                session.document(),
                Session::from_bytes(&written, fonts()).unwrap().document()
            ),
            None
        );
    }
}

/// 한글은 그림을 고르지 않은 그림 채우기도 적는다. 옮길 그림이 없으니 형식을 바꿔도 잃는 것이 없다.
#[test]
fn 그림을_고르지_않은_그림_채우기는_잃었다고_하지_않는다() {
    let opened = doocom_hwpx::read(&workshop_bytes(&[])).unwrap();
    let mut document = save::with_contents(&opened.document, |token| opened.source.resource(token));
    let empty = ImageFill {
        image: Image {
            resource: ResourceId(0),
            brightness: 0,
            contrast: 0,
            effect: ImageEffect::Original,
        },
        alpha: 0,
        mode: 0,
    };
    let fill = BorderFill {
        fill: Fill {
            image: Some(empty),
            ..Fill::default()
        },
        ..BorderFill::default()
    };
    Arc::make_mut(&mut document.styles).border_fills.push(fill);
    let settled = SettledLayout::default();
    let (_, hwp) = doocom_hwp5::write(&document, &settled, None, None).unwrap();
    let (_, hwpx) = doocom_hwpx::write(&document, &settled, None, None).unwrap();
    assert_eq!((hwp.lost, hwpx.lost), (vec![], vec![]));
}

/// 단 설정이 든 칸을 비우면 그 설정과 함께 "다단 나누기"라는 표시도 없어진다.
#[test]
fn 비운_칸에는_나누는_표시가_남지_않는다() {
    let mut document = as_hwp(&workshop_bytes(&[])).document().clone();
    let at = ParagraphPath::body(0, 3);
    let owner = document.paragraph(&at).unwrap().controls().next().unwrap().0;
    let cell = ParagraphPath::inside(
        &Position {
            path: at,
            offset: owner,
        },
        0,
        0,
    );
    let first = Arc::make_mut(&mut document.list_mut(&cell).unwrap()[0]);
    let columns = Control::of(ControlKind::Columns, Some(Setting::Columns(Columns::default())));
    first.insert_inline(0, Inline::Control(Arc::new(columns)), None);
    first.breaks.columns = true;
    let (bytes, _) = doocom_hwp5::write(&document, &SettledLayout::default(), None, None).unwrap();
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    assert!(session.document().paragraph(&cell).unwrap().breaks.columns);
    session
        .run("cell.clear", json!({ "table": "s1/p4/t1", "cells": "r1c1" }))
        .unwrap();
    assert_eq!(session.document().paragraph(&cell).unwrap().breaks, Breaks::default());
    let (_, report) = session.to_bytes_as(FileFormat::Hwpx).unwrap();
    assert!(
        !report.lost.iter().any(|own| own.ends_with("다단 나누기")),
        "{:?}",
        report.lost
    );
}

/// 한글이 저장한 파일에도 없는 모양을 가리키는 스타일이 있다(`mogef-2025-work-plan.hwpx`). 그 스타일을 써도 본문은 있는 모양만 가리킨다.
#[test]
fn 없는_모양을_가리키는_스타일을_입혀도_본문은_있는_모양을_쓴다() {
    let with_style = |own: String| {
        own.replace(r#"<hh:styles itemCnt="2">"#, r#"<hh:styles itemCnt="3">"#).replace(
            "</hh:styles>",
            r#"<hh:style id="2" type="PARA" name="캡션" engName="Caption" paraPrIDRef="8" charPrIDRef="9" nextStyleIDRef="2" langID="1042" lockForm="0"/></hh:styles>"#,
        )
    };
    let bytes = patched(&workshop_bytes(&[]), with_style, &[]);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    let before = rules::broken(session.document());
    session
        .run(
            "style.apply",
            json!({ "from": "s1/p2", "to": "s1/p2", "style": "캡션" }),
        )
        .unwrap();
    session
        .run("object.caption", json!({ "object": "s1/p5/o1", "caption": {} }))
        .unwrap();
    assert_eq!(rules::broken(session.document()), before);
    let own = &session.document().sections[0].paragraphs[1];
    assert_eq!(session.document().styles.named[own.style.0 as usize].name, "캡션");
}

/// 그림 목록에 없는 1번을 가리키는 채우기가 있는 hwp. `old-transparent.hwp`가 그렇다.
fn hwp_with_a_missing_picture() -> Vec<u8> {
    const ID_MAPPINGS: u32 = 17;
    const BIN_DATA: u32 = 18;
    let mut document = as_hwp(&sample_bytes()).document().clone();
    let picture = Resource {
        extension: "png".into(),
        data: ResourceData::New(PNG[..].into()),
    };
    document.resources = Arc::new(vec![picture].into());
    let image = Image {
        resource: ResourceId(1),
        brightness: 0,
        contrast: 0,
        effect: ImageEffect::Original,
    };
    let fill = Fill {
        image: Some(ImageFill {
            image,
            alpha: 0,
            mode: 0,
        }),
        ..Fill::default()
    };
    let fill = BorderFill {
        fill,
        ..BorderFill::default()
    };
    Arc::make_mut(&mut document.styles).border_fills.push(fill);
    let (bytes, _) = doocom_hwp5::write(&document, &SettledLayout::default(), None, None).unwrap();
    let mut file = cfb::CompoundFile::open(Cursor::new(bytes)).unwrap();
    let mut packed = vec![];
    file.open_stream("/DocInfo").unwrap().read_to_end(&mut packed).unwrap();
    let mut info = vec![];
    flate2::read::DeflateDecoder::new(&packed[..])
        .read_to_end(&mut info)
        .unwrap();
    // 목록에서 그림의 레코드를 빼고 그 수(첫 4바이트)를 0으로 적는다.
    let (mut out, mut at) = (vec![], 0);
    while at < info.len() {
        let head = u32::from_le_bytes(info[at..at + 4].try_into().unwrap());
        let (body, size) = match head >> 20 {
            0xFFF => (at + 8, u32::from_le_bytes(info[at + 4..at + 8].try_into().unwrap())),
            size => (at + 4, size),
        };
        let end = body + size as usize;
        if head & 0x3FF == ID_MAPPINGS {
            info[body..body + 4].fill(0);
        }
        if head & 0x3FF != BIN_DATA {
            out.extend(&info[at..end]);
        }
        at = end;
    }
    let mut encoder = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::default());
    encoder.write_all(&out).unwrap();
    let packed = encoder.finish().unwrap();
    file.create_stream("/DocInfo").unwrap().write_all(&packed).unwrap();
    file.into_inner().into_inner()
}

#[test]
fn 새_그림은_없는_그림을_가리키던_번호에_나타나지_않는다() {
    let shown = |session: &Session| -> Vec<bool> {
        let document = session.document();
        let fills = document.styles.border_fills.as_slice().iter();
        let images = fills.filter_map(|own| Some(own.fill.image?.image.resource));
        images.map(|own| document.resources.get(own.0).is_some()).collect()
    };
    let bytes = hwp_with_a_missing_picture();
    let picture = json!({ "at": "s1/p2", "data": PNG_TEXT });
    let html = json!({ "from": "s1/p2", "image": PNG_TEXT });
    for (id, params) in [("picture.insert", picture), ("text.paste", html)] {
        let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
        assert_eq!(shown(&session), [false]);
        session.run(id, params).unwrap();
        assert_eq!(session.document().resources.as_slice().len(), 1);
        assert!(!shown(&session).contains(&true), "{id}");
        assert!(!shown(&saved(&mut session)).contains(&true), "{id}");
        assert!(session.undo());
        assert_eq!(shown(&session), [false]);
    }
}
