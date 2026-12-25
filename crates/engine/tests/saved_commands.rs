//! 명령으로 고친 문서를 저장하고 다시 열어도 같은 문서인가. 두 형식에서 본다.

#![allow(clippy::unwrap_used)]

mod common;

use common::{arguments::*, *};
use doocom_engine::{CommandInfo, Session, commands};
use doocom_model::{
    document::Document,
    object::{Object, ShapeKind},
    paragraph::{Control, Inline, Paragraph},
    save,
    stored_layout::SettledLayout,
    style::{ImageEffect, LineKind, UnderlinePlace},
};
use serde_json::Value;

/// 작업대 문서를 hwp로 바꾼 것
fn workshop_as_hwp() -> Session {
    let opened = doocom_hwpx::read(&workshop_bytes(&[FIELDS.0, FIELDS.1])).unwrap();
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
            (own.para_shape, own.style, breaks, own.shapes().to_vec())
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
