//! 글자 모양과 문단 모양, 문단 번호

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{ListFormat, Session};
use doocom_geom::unit::HwpUnit;
use doocom_model::{position::*, style::*};
use serde_json::{Value, json};

fn three() -> Session {
    let bytes = hwpx(&[
        ("<hp:t>가나다</hp:t>", &[]),
        ("<hp:t>라마바사</hp:t>", &[]),
        ("<hp:t>아자차</hp:t>", &[]),
    ]);
    Session::from_bytes(&bytes, fonts()).unwrap()
}

fn run(session: &mut Session, id: &str, params: Value) {
    session
        .run(id, params.clone())
        .unwrap_or_else(|error| panic!("{id} {params}: {error}"));
}

fn char_at(session: &Session, paragraph: usize, at: usize) -> CharShape {
    let own = session
        .document()
        .paragraph(&ParagraphPath::body(0, paragraph))
        .unwrap();
    session.document().styles.char_shape(own.shape_at(at)).unwrap().clone()
}

fn para_of(session: &Session, paragraph: usize) -> ParaShape {
    let own = session
        .document()
        .paragraph(&ParagraphPath::body(0, paragraph))
        .unwrap();
    session.document().styles.para_shape(own.para_shape).unwrap().clone()
}

/// 저장하고 다시 연 것
fn reopened(session: &mut Session) -> Session {
    let (bytes, report) = session.to_bytes().unwrap();
    assert_eq!(report.lost, Vec::<String>::new());
    Session::from_bytes(&bytes, fonts()).unwrap()
}

#[test]
fn 글자_모양은_범위의_글자만_바꾸고_저장해도_남는다() {
    let mut session = three();
    let set = json!({
        "font": { "hangul": "바탕", "latin": "Times New Roman" }, "size": "15.5pt", "ratio": 95, "spacing": { "hangul": -5 }, "offset": 10,
        "bold": true, "italic": true, "color": "#102030", "shade": "#FFFF00", "underline": { "kind": "double" }, "strike": { "color": "#FF0000" },
        "outline": "dot", "shadow": { "x": 20 }, "script": "superscript", "emphasis": 1, "kerning": true
    });
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p2@1", "to": "s1/p2@3", "set": set }),
    );
    for (session, name) in [
        (&session, "고친 것"),
        (&reopened(&mut three_with(&session)), "다시 연 것"),
    ] {
        let plain = char_at(session, 1, 0);
        assert_eq!((plain.size, plain.bold), (HwpUnit(1000), false), "{name}");
        assert_eq!(char_at(session, 1, 3), plain, "{name}");
        let own = char_at(session, 1, 1);
        assert_eq!(own, char_at(session, 1, 2));
        let color = |red, green, blue| doocom_geom::color::Color { red, green, blue };
        assert_eq!(
            (own.size, own.bold, own.italic, own.kerning, own.emphasis),
            (HwpUnit(1550), true, true, true, 1),
            "{name}"
        );
        assert_eq!((own.color, own.shade), (color(16, 32, 48), Some(color(255, 255, 0))));
        assert_eq!(own.ratio, PerScript([95; 7]));
        assert_eq!(own.spacing, PerScript([-5, 0, 0, 0, 0, 0, 0]));
        assert_eq!(own.offset, PerScript([10; 7]));
        // 따로 적지 않은 밑줄의 색은 글자 색이고 자리는 글자 아래다.
        assert_eq!(
            own.underline,
            Some(Underline {
                place: UnderlinePlace::Below,
                kind: LineKind::Double,
                color: color(16, 32, 48)
            })
        );
        assert_eq!(
            own.strike,
            Some(Strike {
                kind: LineKind::Solid,
                color: color(255, 0, 0)
            })
        );
        assert_eq!(
            (own.outline, own.script_position),
            (Some(Outline::Dot), Some(ScriptPosition::Superscript))
        );
        assert_eq!(own.shadow.map(|own| (own.x, own.y)), Some((20, 10)));
        let fonts = &session.document().styles.fonts;
        assert_eq!(
            fonts[Script::Hangul][usize::from(own.font[Script::Hangul])].name,
            "바탕"
        );
        assert_eq!(
            fonts[Script::Latin][usize::from(own.font[Script::Latin])].name,
            "Times New Roman"
        );
    }
}

/// `session`과 같은 문서로 시작하는 새 세션. 빌린 채로 저장하려고 쓴다.
fn three_with(session: &Session) -> Session {
    let mut own = three();
    let path = "s1/p2@1";
    let formats = session.formats(&address(path), &address("s1/p2@3")).unwrap();
    assert_eq!(formats.char_mixed, Vec::<String>::new());
    // 읽은 모양을 그대로 입히면 같은 모양이 된다.
    run(
        &mut own,
        "char.format",
        json!({ "from": path, "to": "s1/p2@3", "set": formats.char }),
    );
    own
}

#[test]
fn 섞인_값은_섞였다고_말하고_같은_값만_준다() {
    let mut session = three();
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p2@0", "to": "s1/p2@2", "set": { "bold": true, "font": { "latin": "Arial" }, "underline": {} } }),
    );
    run(
        &mut session,
        "para.format",
        json!({ "from": "s1/p3", "to": "s1/p3", "set": { "alignment": "right" } }),
    );
    let formats = session.formats(&address("s1/p2"), &address("s1/p3")).unwrap();
    assert_eq!(formats.char_mixed, ["bold", "font.latin", "underline"]);
    assert_eq!(
        (formats.char["size"].clone(), formats.char["italic"].clone()),
        (json!("10pt"), json!(false))
    );
    assert!(formats.char.get("bold").is_none());
    assert_eq!(formats.para_mixed, ["alignment"]);
    assert_eq!(formats.para["line_spacing"], json!({ "percent": 160 }));
    let one = session.formats(&address("s1/p2@0"), &address("s1/p2@2")).unwrap();
    assert_eq!((one.char["bold"].clone(), one.char_mixed.len()), (json!(true), 0));
}

#[test]
fn 글꼴_목록이_빈_문서에_글꼴을_넣어도_다른_글의_글꼴은_그대로다() {
    let mut session = three();
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p2", "to": "s1/p2", "set": { "font": "Arial" } }),
    );
    let font = |at| {
        let own = char_at(&session, at, 0);
        session.document().styles.fonts[Script::Latin][usize::from(own.font[Script::Latin])]
            .name
            .clone()
    };
    assert_eq!((font(1), font(0)), ("Arial".into(), "함초롬바탕".to_owned()));
}

#[test]
fn 이름이_같은_글꼴이_둘이면_쓰던_것을_둔다() {
    let font = |id: u32, kind: &str| format!(r#"<hh:font id="{id}" face="바탕" type="{kind}" isEmbedded="0"/>"#);
    let fonts_of = format!(
        r#"<hh:fontfaces itemCnt="1"><hh:fontface lang="HANGUL" fontCnt="2">{}{}</hh:fontface></hh:fontfaces>"#,
        font(0, "HFT"),
        font(1, "TTF")
    );
    let lists = format!(
        r#"<hh:refList>{fonts_of}<hh:charProperties itemCnt="1"><hh:charPr id="0" height="1000"><hh:fontRef hangul="1"/></hh:charPr></hh:charProperties><hh:paraProperties itemCnt="1"><hh:paraPr id="0"/></hh:paraProperties></hh:refList>"#
    );
    let section = hwpx_section(&[("<hp:t>가나다</hp:t>", &[])], |section| section);
    let mut session = Session::from_bytes(&package(&lists, &section), fonts()).unwrap();
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p1", "to": "s1/p1", "set": { "font": { "hangul": "바탕" }, "bold": true } }),
    );
    let own = char_at(&session, 0, 1);
    assert_eq!((own.bold, own.font[Script::Hangul]), (true, 1));
}

#[test]
fn 섞인_글에_더하고_빼면_저마다의_값에서_바뀐다() {
    let mut session = three();
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p2@0", "to": "s1/p2@2", "set": { "size": "20pt" } }),
    );
    run(
        &mut session,
        "char.adjust",
        json!({ "from": "s1/p2", "to": "s1/p2", "by": { "size": "2pt", "ratio": -60, "spacing": 3 } }),
    );
    assert_eq!(
        (char_at(&session, 1, 0).size, char_at(&session, 1, 2).size),
        (HwpUnit(2200), HwpUnit(1200))
    );
    // 장평은 50%에서 멈춘다.
    assert_eq!(
        (char_at(&session, 1, 0).ratio, char_at(&session, 1, 0).spacing),
        (PerScript([50; 7]), PerScript([3; 7]))
    );
}

#[test]
fn 문단_모양을_바꾸고_저장해도_남는다() {
    let mut session = three();
    let set = json!({
        "alignment": "distribute", "indent": "-10pt", "margin_left": "20pt", "space_after": "2ch", "line_spacing": { "fixed": "15pt" },
        "hangul_break": "character", "latin_break": "hyphen", "keep_lines": true, "widow_orphan": true,
        "tabs": { "stops": [{ "position": "30pt", "alignment": "right", "leader": "dot" }] },
        "border": { "top": { "width": "0.5mm" }, "fill": "#EEEEEE" }, "border_padding": { "left": "3pt" }
    });
    run(
        &mut session,
        "para.format",
        json!({ "from": "s1/p1", "to": "s1/p2", "set": set }),
    );
    let saved = reopened(&mut session);
    for session in [&session, &saved] {
        assert_eq!(para_of(session, 2).alignment, Alignment::Left);
        for at in [0, 1] {
            let own = para_of(session, at);
            assert_eq!(
                (own.alignment, own.keep_lines, own.widow_orphan),
                (Alignment::Distribute, true, true)
            );
            assert_eq!(
                (own.indent, own.margin_left),
                (HwpUnit(-1000).into(), HwpUnit(2000).into())
            );
            assert_eq!(
                (own.space_after, own.line_spacing),
                (Measure::Characters(200), LineSpacing::Fixed(HwpUnit(1500)))
            );
            assert_eq!(
                (own.hangul_break, own.latin_break),
                (BreakUnit::Character, LatinBreak::Hyphen)
            );
            let tabs = session.document().styles.tab_stops(own.tab_stops).unwrap();
            assert_eq!(
                tabs.stops,
                [TabStop {
                    position: HwpUnit(3000).into(),
                    alignment: TabAlignment::Right,
                    leader: Some(LineKind::Dot)
                }]
            );
            let border = session
                .document()
                .styles
                .border_fills
                .get(own.border.fill.unwrap().0)
                .unwrap();
            // 명세의 굵기 번호 7이 0.5mm다.
            assert_eq!((border.top.map(|top| top.width), border.bottom), (Some(7), None));
            assert_eq!(border.fill.solid.unwrap().color.unwrap().red, 0xEE);
            assert_eq!(own.border.left, HwpUnit(300));
        }
    }
    run(
        &mut session,
        "para.adjust",
        json!({ "from": "s1/p1", "to": "s1/p3", "by": { "margin_left": "-15pt", "line_spacing": 20 } }),
    );
    assert_eq!(para_of(&session, 0).margin_left, HwpUnit(500).into());
    assert_eq!(
        (para_of(&session, 2).margin_left, para_of(&session, 2).line_spacing),
        (Measure::ZERO, LineSpacing::Percent(180))
    );
}

#[test]
fn 모양_복사는_글자와_문단을_따로_고른다() {
    let mut session = three();
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p1@1", "to": "s1/p1@2", "set": { "bold": true } }),
    );
    run(
        &mut session,
        "para.format",
        json!({ "from": "s1/p1", "to": "s1/p1", "set": { "alignment": "center" } }),
    );
    run(
        &mut session,
        "format.copy",
        json!({ "like": "s1/p1", "from": "s1/p2@1", "to": "s1/p2@2" }),
    );
    let bold = |session: &Session| -> Vec<bool> { (0..4).map(|at| char_at(session, 1, at).bold).collect() };
    assert_eq!(
        (bold(&session), para_of(&session, 1).alignment),
        (vec![false, true, false, false], Alignment::Left)
    );
    run(
        &mut session,
        "format.copy",
        json!({ "like": "s1/p1", "from": "s1/p2", "to": "s1/p2", "char": false, "para": true }),
    );
    assert_eq!(
        (bold(&session), para_of(&session, 1).alignment),
        (vec![false, true, false, false], Alignment::Center)
    );
}

#[test]
fn 고른_글은_모양을_바꿔도_골라져_있다() {
    let mut session = three();
    let at = |offset| Position {
        path: ParagraphPath::body(0, 1),
        offset,
    };
    session.move_to(at(1), false);
    session.move_to(at(3), true);
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p2@1", "to": "s1/p2@3", "set": { "bold": true } }),
    );
    assert_eq!(session.selection(), Some(at(1)..at(3)));
    assert_eq!(session.selected_formats().char["bold"], json!(true));
    session.undo();
    assert_eq!(session.selection(), Some(at(1)..at(3)));
}

#[test]
fn 고른_글이_없으면_다음에_넣는_글의_모양만_바뀐다() {
    let mut session = three();
    let at = |offset| Position {
        path: ParagraphPath::body(0, 1),
        offset,
    };
    session.move_to(at(2), false);
    session.set_typing_format(json!({ "bold": true })).unwrap();
    assert!(!session.is_modified() && !session.can_undo());
    assert_eq!(session.selected_formats().char["bold"], json!(true));
    let second = std::time::Duration::from_secs(1);
    session.set_composing("하", second).unwrap();
    session.pages();
    session.type_text("한", second).unwrap();
    session.type_text("글", second).unwrap();
    let bold: Vec<bool> = (0..6).map(|at| char_at(&session, 1, at).bold).collect();
    assert_eq!(bold, [false, false, true, true, false, false]);
    session.undo();
    assert!(!session.is_modified());
    session.set_typing_format(json!({ "bold": true })).unwrap();
    session.move_to(at(1), false);
    session.type_text("가", second).unwrap();
    assert!(!char_at(&session, 1, 1).bold, "커서를 옮기면 잊는다");
}

#[test]
fn 번호는_이어_매기고_새로_시작하고_수준을_옮긴다() {
    let mut session = three();
    let list = |session: &Session, at: &str| session.formats(&address(at), &address(at)).unwrap().list.unwrap();
    run(&mut session, "list.number", json!({ "from": "s1/p1", "to": "s1/p2" }));
    let numbering = |session: &Session, at| match para_of(session, at).heading {
        Heading::Number { numbering, .. } => numbering,
        other => panic!("{other:?}"),
    };
    assert_eq!(numbering(&session, 0), numbering(&session, 1));
    run(&mut session, "list.number", json!({ "from": "s1/p3", "to": "s1/p3" }));
    assert_eq!(numbering(&session, 0), numbering(&session, 2), "앞 문단에 이어진다");
    run(
        &mut session,
        "list.number",
        json!({ "from": "s1/p3", "to": "s1/p3", "start": 5, "levels": [{ "format": "제^1조", "number": "hangul_syllable" }] }),
    );
    assert_ne!(numbering(&session, 0), numbering(&session, 2));
    let own = session
        .document()
        .styles
        .numberings
        .get(numbering(&session, 2).0)
        .unwrap();
    assert_eq!(
        (
            &own.levels[0].format[..],
            own.levels[0].head.number_kind,
            own.levels[0].start
        ),
        ("제^1조", 8, 5)
    );
    run(
        &mut session,
        "list.level",
        json!({ "from": "s1/p2", "to": "s1/p2", "by": 1 }),
    );
    assert_eq!(list(&session, "s1/p2"), ListFormat::Number { level: 2 });
    run(
        &mut session,
        "list.level",
        json!({ "from": "s1/p2", "to": "s1/p2", "by": -9 }),
    );
    assert_eq!(list(&session, "s1/p2"), ListFormat::Number { level: 1 });
    run(
        &mut session,
        "list.bullet",
        json!({ "from": "s1/p2", "to": "s1/p2", "character": "■" }),
    );
    assert_eq!(
        list(&session, "s1/p2"),
        ListFormat::Bullet {
            level: 1,
            character: '■'
        }
    );
    run(
        &mut session,
        "list.outline",
        json!({ "from": "s1/p2", "to": "s1/p2", "level": 3 }),
    );
    assert_eq!(list(&session, "s1/p2"), ListFormat::Outline { level: 3 });
    assert!(
        session.document().sections[0].outline.is_some(),
        "개요 번호가 없던 구역에는 기본 모양이 생긴다"
    );
    let all = session.formats(&address("s1/p1"), &address("s1/p2")).unwrap();
    assert!(all.list.is_none() && all.list_mixed);
    run(&mut session, "list.remove", json!({ "from": "s1/p1", "to": "s1/p3" }));
    assert_eq!(list(&session, "s1/p1"), ListFormat::None);
}

#[test]
fn 스타일을_만들고_입힌다() {
    let mut session = three();
    run(
        &mut session,
        "style.create",
        json!({ "name": "제목", "char": { "size": "20pt" }, "para": { "alignment": "center" }, "next": "바탕글" }),
    );
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p2@1", "to": "s1/p2@2", "set": { "bold": true } }),
    );
    run(
        &mut session,
        "style.apply",
        json!({ "from": "s1/p2", "to": "s1/p2", "style": "제목" }),
    );
    let saved = reopened(&mut session);
    for session in [&session, &saved] {
        assert_eq!(
            (para_of(session, 1).alignment, para_of(session, 0).alignment),
            (Alignment::Center, Alignment::Left)
        );
        assert_eq!(
            (char_at(session, 1, 1).size, char_at(session, 1, 1).bold),
            (HwpUnit(2000), false)
        );
        let formats = session.formats(&address("s1/p2"), &address("s1/p2")).unwrap();
        assert_eq!(formats.style.as_deref(), Some("제목"));
        let named = &session.document().styles.named;
        assert_eq!(
            (named.len(), &named[0].name[..], named[1].next),
            (2, "바탕글", StyleId(0))
        );
    }
    for (params, expected) in [
        (json!({ "name": "제목" }), "이미 있다"),
        (json!({ "name": " 제목" }), "빈칸"),
        (
            json!({ "name": "가", "base": "없는 것" }),
            "있는 스타일: `바탕글`, `제목`",
        ),
    ] {
        let error = session.run("style.create", params).unwrap_err().to_string();
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn 되돌리기_기록은_천_번까지다() {
    let mut session = three();
    for _ in 0..1005 {
        run(&mut session, "text.insert", json!({ "at": "s1/p2", "text": "가" }));
    }
    let mut count = 0;
    while session.undo() {
        count += 1;
    }
    assert_eq!((count, texts(&session)[1].chars().count()), (1000, 4 + 5));
}

#[test]
fn start나_levels를_적으면_같은_모양이어도_새_번호_목록을_시작한다() {
    let numbering = |session: &Session, at| match para_of(session, at).heading {
        Heading::Number { numbering, .. } => numbering,
        other => panic!("{other:?}"),
    };
    let screen = |session: &mut Session| -> String {
        session
            .pages()
            .iter()
            .flat_map(|page| page.glyphs())
            .map(|glyph| glyph.character)
            .collect()
    };

    let mut session = Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p1", "text": "하나\n둘\n셋\n넷\n다섯" }),
    );
    run(&mut session, "list.number", json!({ "from": "s1/p1", "to": "s1/p5" }));
    let first = numbering(&session, 0);
    assert_eq!(numbering(&session, 3), first);

    // 1) start: 1을 적으면 같은 시작 번호와 모양이어도 새 번호 목록이다.
    run(
        &mut session,
        "list.number",
        json!({ "from": "s1/p4", "to": "s1/p5", "start": 1 }),
    );
    assert_ne!(numbering(&session, 3), first);
    assert_eq!(numbering(&session, 3), numbering(&session, 4));
    let shown = screen(&mut session);
    assert!(shown.contains("1.넷") && shown.contains("2.다섯"), "{shown}");

    // 2) levels만 적어도 같은 모양이어도 새 번호 목록이다.
    session.undo();
    assert_eq!(numbering(&session, 3), first);
    run(
        &mut session,
        "list.number",
        json!({ "from": "s1/p4", "to": "s1/p5", "levels": [{ "format": "^1." }] }),
    );
    assert_ne!(numbering(&session, 3), first);
    assert_eq!(numbering(&session, 3), numbering(&session, 4));

    // 3) properties의 답을 그대로 다시 부르면 첫 문단·가운데 문단·수준이 2개인 문서 모두 바뀌지 않는다.
    session.undo();
    for index in [0, 1] {
        session.move_to(
            Position {
                path: ParagraphPath::body(0, index),
                offset: 0,
            },
            false,
        );
        let before = session.document().clone();
        let params = session.properties("list.number").unwrap().params;
        run(&mut session, "list.number", params.clone());
        assert!(*session.document() == before, "문단 {}: {params}", index + 1);
    }
    let mut own = workshop();
    own.move_to(
        Position {
            path: ParagraphPath::body(0, 2),
            offset: 0,
        },
        false,
    );
    let before = own.document().clone();
    let params = own.properties("list.number").unwrap().params;
    run(&mut own, "list.number", params.clone());
    assert!(*own.document() == before, "workshop s1/p3: {params}");

    // 4) restart: false와 다른 start를 함께 적으면 여전히 거절한다.
    assert!(
        session
            .run(
                "list.number",
                json!({ "from": "s1/p4", "to": "s1/p5", "restart": false, "start": 5 })
            )
            .is_err()
    );
}
