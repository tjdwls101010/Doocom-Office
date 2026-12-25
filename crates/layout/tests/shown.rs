//! 글에 있지만 그대로 보이지 않는 것: 누름틀의 안내문, 변경 추적, 겹친 글자, 덧말, 양식 개체, 메모. 기대값은 한글이 만든 PDF에서 잰 `docs/layout-rules.md`의 규칙으로 손으로 셈한 것이다. 본문은 (1000, 2000)에서 시작하고, 한글은 글자마다 1000이며, 기준선은 줄의 위에서 850 아래다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_geom::{
    color::Color,
    drawing::{Fill, Item, Segment},
    unit::HwpUnit,
};
use doocom_layout::{Glyph, Mark, Pages};
use doocom_model::{
    field::{ClickHere, Field, FieldKind},
    form::{Button, ButtonState, Form, FormKind},
    frame::{Extent, Frame, TextWrap},
    mark::{ChangeKind, Overlap, OverlapOutline, Ruby, RubyPlace, TrackedChange},
    object::Object,
    paragraph::{Control, ControlKind, Inline, Paragraph, Setting},
    style::CharShapeId,
};
use std::{ops::Range, sync::Arc};

const RED: Color = Color {
    red: 255,
    green: 0,
    blue: 0,
};

fn wrap(own: &mut Paragraph, range: Range<usize>, setting: Setting) {
    let [begin, end] = Control::new_pair(setting).map(|own| Inline::Control(Arc::new(own)));
    own.insert_inline(range.end, end, None);
    own.insert_inline(range.start, begin, None);
}

fn put(own: &mut Paragraph, at: usize, control: Control) {
    own.insert_inline(at, Inline::Control(Arc::new(control)), None);
}

fn click_here(guide: &str) -> Setting {
    let own = ClickHere {
        guide: guide.into(),
        memo: String::new(),
    };
    Setting::Field(Field::click_here("", &own, true))
}

fn change(kind: ChangeKind, hidden: bool) -> Setting {
    Setting::Tracked(TrackedChange {
        hidden,
        ..TrackedChange::unrecorded(kind)
    })
}

/// 화면에 보일 때와 인쇄할 때
fn both(sample: &Sample) -> [Pages; 2] {
    [sample.layout(), sample.layouter().print(&sample.document)]
}

fn glyphs(pages: &Pages) -> Vec<Glyph> {
    let marks = pages.iter().flat_map(|page| page.scene());
    let glyph = |mark| match mark {
        Mark::Glyph(own) => Some(own),
        _ => None,
    };
    marks.filter_map(glyph).collect()
}

/// 글자와 그 왼쪽 끝, 기준선
fn letters(pages: &Pages) -> Vec<(char, i32, i32)> {
    let own = glyphs(pages).into_iter();
    own.map(|own| (own.character, own.x.round() as i32, own.y.round() as i32))
        .collect()
}

/// 선이나 네모가 덮는 왼쪽 끝, 오른쪽 끝, 위 끝과 그 색
fn covers(own: &Item) -> (f64, f64, f64, Color) {
    let Item::Path(path) = own else { panic!("{own:?}") };
    let points = path.segments.iter().filter_map(|own| match own {
        Segment::Move(own) | Segment::Line(own) => Some(*own),
        _ => None,
    });
    let points: Vec<_> = points.collect();
    let least = |of: fn(&doocom_geom::drawing::Point) -> f64| points.iter().map(of).fold(f64::MAX, f64::min).round();
    let right = points.iter().map(|own| own.x).fold(f64::MIN, f64::max).round();
    let color = match (&path.fill, &path.stroke) {
        (Some(Fill::Solid(own)), _) => own.color,
        (_, Some(own)) => own.paint.color,
        _ => panic!("{path:?}"),
    };
    (least(|own| own.x), right, least(|own| own.y), color)
}

fn items(pages: &Pages) -> Vec<Item> {
    let marks = pages.iter().flat_map(|page| page.scene());
    let item = |mark| match mark {
        Mark::Item(own) => Some(own),
        _ => None,
    };
    marks.filter_map(item).collect()
}

#[test]
fn 안내문은_화면에만_빨간_기울임꼴로_보이고_인쇄하면_자리도_없다() {
    // 안내문까지 열한 글자라 화면에서는 두 줄, 인쇄하면 아홉 글자라 한 줄이다.
    let sample = Sample::new().paragraph_with(&HANGUL[..27], vec![], |own| {
        own.insert_text(1, "안내", None);
        wrap(own, 1..3, click_here("안내"));
    });
    let [screen, printed] = both(&sample);
    let own = glyphs(&screen);
    let guides: Vec<_> = own
        .iter()
        .filter(|own| own.italic)
        .map(|own| (own.character, own.color))
        .collect();
    assert_eq!(guides, [('안', RED), ('내', RED)]);
    assert_eq!(letters(&screen)[3], ('나', 4000, 2850));
    assert_eq!(letters(&screen)[10], ('자', 1000, 4450));
    let own = letters(&printed);
    assert_eq!((own.len(), own[1], own[8]), (9, ('나', 2000, 2850), ('자', 9000, 2850)));
}

#[test]
fn 채운_누름틀의_글은_어디서나_보통_글이다() {
    let sample = Sample::new().paragraph_with("가안내나", vec![], |own| {
        let mut setting = click_here("안내");
        if let Setting::Field(own) = &mut setting {
            own.modified = true;
        }
        wrap(own, 1..3, setting);
    });
    for pages in both(&sample) {
        assert!(glyphs(&pages).iter().all(|own| !own.italic));
        assert_eq!(letters(&pages).len(), 4);
    }
}

#[test]
fn 글이_없는_누름틀에도_화면에서는_안내문이_보인다() {
    let sample = Sample::new().paragraph_with("가나", vec![], |own| wrap(own, 1..1, click_here("안내")));
    let [screen, printed] = both(&sample);
    let own: Vec<_> = letters(&screen).iter().map(|own| own.0).collect();
    assert_eq!(own, ['가', '안', '내', '나']);
    assert_eq!(letters(&printed), [('가', 1000, 2850), ('나', 2000, 2850)]);
}

#[test]
fn 감춘_지운_글은_자리가_없고_감추지_않은_것은_취소선이_있다() {
    let deleted = |hidden| {
        Sample::new().paragraph_with("가나다라", vec![], |own| {
            wrap(own, 1..3, change(ChangeKind::Deleted, hidden));
        })
    };
    for pages in both(&deleted(true)) {
        assert_eq!(letters(&pages), [('가', 1000, 2850), ('라', 2000, 2850)]);
        assert!(items(&pages).is_empty());
    }
    for pages in both(&deleted(false)) {
        assert_eq!(letters(&pages).len(), 4);
        // 지운 두 글자(2000에서 4000)를 가로지르는 빨간 선 하나
        let [line] = &items(&pages)[..] else {
            panic!("선이 하나가 아니다")
        };
        let (left, right, top, color) = covers(line);
        assert_eq!((left, right, color), (2000.0, 4000.0, RED));
        assert!((2000.0..2850.0).contains(&top));
    }
}

#[test]
fn 넣은_글은_화면에서만_밑줄이_있다() {
    let sample = Sample::new().paragraph_with("가나다", vec![], |own| {
        wrap(own, 1..2, change(ChangeKind::Inserted, false));
    });
    let [screen, printed] = both(&sample);
    assert_eq!((items(&screen).len(), items(&printed).len()), (1, 0));
    assert_eq!(letters(&screen), letters(&printed));
}

#[test]
fn 앞_문단에_이어진_빈_문단에는_줄이_없다() {
    let sample = |merged| {
        let own = Sample::new().paragraph("가").paragraph_with("나", vec![], |own| {
            wrap(own, 0..1, change(ChangeKind::Deleted, true));
            own.merged = merged;
        });
        own.paragraph("다")
    };
    // 줄 하나는 1600이다. 이어진 문단이 아니면 빈 줄이 남는다.
    assert_eq!(letters(&sample(true).layout())[1], ('다', 1000, 2850 + 1600));
    assert_eq!(letters(&sample(false).layout())[1], ('다', 1000, 2850 + 3200));
}

fn overlap(text: &str, outline: OverlapOutline, size: i8, spread: bool) -> Sample {
    let own = Overlap {
        text: text.into(),
        outline,
        size,
        spread,
        shapes: vec![],
    };
    Sample::new().paragraph_with("다라", vec![], |paragraph| {
        put(
            paragraph,
            1,
            Control::of(ControlKind::Overlap, Some(Setting::Overlap(own))),
        );
    })
}

#[test]
fn 겹친_글자는_한_글자_자리에_놓인다() {
    let own = letters(&overlap("가나", OverlapOutline::None, 0, false).layout());
    assert_eq!(
        own,
        [
            ('다', 1000, 2850),
            ('가', 2000, 2850),
            ('나', 2000, 2850),
            ('라', 3000, 2850)
        ]
    );
    // 나란히 놓으면 자리의 0.8배 안에 좁혀 넣는다.
    let own = glyphs(&overlap("가나", OverlapOutline::None, 0, true).layout());
    let own: Vec<_> = own
        .iter()
        .map(|own| (own.character, own.x.round(), own.stretch))
        .collect();
    assert_eq!(own[1..3], [('가', 2100.0, 0.4), ('나', 2500.0, 0.4)]);
}

#[test]
fn 채운_도형_안의_글자는_희고_크기를_따로_갖는다() {
    let own = glyphs(&overlap("가", OverlapOutline::FilledCircle, -2, false).layout());
    let (shape, letter) = (own[1], own[2]);
    assert_eq!((shape.character, shape.size), ('●', 1000.0));
    let white = Color {
        red: 255,
        green: 255,
        blue: 255,
    };
    // 800짜리 글자를 1000의 가운데에 놓고, 가운데 높이를 맞추려 0.36 × 200만큼 올린다.
    assert_eq!(
        (
            letter.character,
            letter.size,
            letter.color,
            letter.x.round(),
            letter.y.round()
        ),
        ('가', 800.0, white, 2100.0, 2850.0 - 72.0)
    );
}

fn ruby(text: &str, above: &str, place: RubyPlace) -> Sample {
    let own = Ruby {
        text: text.into(),
        above: above.into(),
        place,
        ..Ruby::default()
    };
    let sample = Sample::new().paragraph_with("", vec![], |paragraph| {
        put(paragraph, 0, Control::of(ControlKind::Ruby, Some(Setting::Ruby(own))));
    });
    sample.paragraph("다")
}

#[test]
fn 덧말은_본말의_반_크기로_가운데에_놓이고_줄을_높인다() {
    // 위의 덧말은 줄을 500 높인다: 줄의 높이 1500, 기준선 1350, 간격 900. `hancom-mac-dutmal`에 저장된 비율이다.
    let own = glyphs(&ruby("가나", "마바", RubyPlace::Top).layout());
    let own: Vec<_> = own
        .iter()
        .map(|own| (own.character, own.size, own.x.round(), own.y.round()))
        .collect();
    let base = 2000.0 + 1350.0;
    let expected = [
        ('가', 1000.0, 1000.0, base),
        ('나', 1000.0, 2000.0, base),
        ('마', 500.0, 1500.0, base - 950.0),
        ('바', 500.0, 2000.0, base - 950.0),
        ('다', 1000.0, 1000.0, 2000.0 + 1500.0 + 900.0 + 850.0),
    ];
    let mut sorted = own.clone();
    sorted.sort_by_key(|own| expected.iter().position(|other| other.0 == own.0));
    assert_eq!(sorted, expected);
    // 아래의 덧말은 줄을 아래로 408 높인다. 간격은 늘어난 높이의 0.6배다.
    let own = letters(&ruby("가나", "마바", RubyPlace::Bottom).layout());
    let find = |wanted: char| own.iter().find(|own| own.0 == wanted).unwrap().2;
    assert_eq!((find('가'), find('마')), (2850, 2850 + 550));
    assert!((find('다') - (2850 + 1408 + 845)).abs() <= 1, "{}", find('다'));
}

#[test]
fn 선택_상자는_글과_켜진_표시를_그린다() {
    let sample = |state| {
        let form = Form {
            kind: FormKind::CheckBox(Button {
                state,
                ..Button::default()
            }),
            name: "동의".into(),
            group: String::new(),
            command: String::new(),
            text: "나다".into(),
            color: Color::default(),
            background: Color::default(),
            char_shape: CharShapeId(0),
            follows_context: false,
            auto_size: false,
            word_wrap: false,
            tab_stop: true,
            tab_order: 1,
            enabled: true,
            editable: true,
            printable: true,
            draws_frame: true,
            border: 0,
        };
        let frame = Frame {
            wrap: TextWrap::TopAndBottom,
            as_character: true,
            width: Extent::Length(HwpUnit(5000)),
            height: Extent::Length(HwpUnit(1000)),
            ..Frame::default()
        };
        let own = Control {
            object: Some(Box::new(Object::Form(form))),
            frame: Some(Box::new(frame)),
            ..Control::of(ControlKind::Form, None)
        };
        Sample::new().paragraph_with("가", vec![], |paragraph| put(paragraph, 1, own))
    };
    let (on, off) = (sample(ButtonState::On).layout(), sample(ButtonState::Off).layout());
    // 표시의 자리가 글자 크기의 0.96배, 글과의 사이가 0.25배다.
    assert!(letters(&on).contains(&('나', 2000 + 1210, 2850)));
    assert_eq!((items(&off).len(), items(&on).len()), (1, 3));
}

#[test]
fn 메모를_단_글은_화면에서만_칠한다() {
    let sample = Sample::new().paragraph_with("가나다", vec![], |own| {
        let field = Field {
            kind: FieldKind::Memo,
            number: 1,
            ..Field::default()
        };
        wrap(own, 1..2, Setting::Field(field));
    });
    let [screen, printed] = both(&sample);
    let (left, right, ..) = covers(&items(&screen)[0]);
    assert_eq!((left, right), (2000.0, 3000.0));
    assert!(items(&printed).is_empty());
}
