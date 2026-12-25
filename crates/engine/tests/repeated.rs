//! 쪽마다 되풀이하는 글(머리말, 꼬리말, 바탕쪽)의 안을 고치기. 용지는 12000×14000이고 본문은 (1000, 2000)에서 10000×10000이다. 머리말 영역은 그 위의 1500~2000, 꼬리말 영역은 12000~12500이다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{Motion, RepeatedKind, Session};
use doocom_model::position::Position;
use serde_json::{Value, json};
use std::time::Duration;

fn run(session: &mut Session, id: &str, params: Value) {
    session
        .run(id, params.clone())
        .unwrap_or_else(|error| panic!("{id} {params}: {error}"));
}

fn put(session: &mut Session, at: &str, extend: bool) {
    let (path, offset) = at.split_once('@').unwrap();
    let path = address(path).resolve(session.document()).unwrap();
    let offset = offset.parse().unwrap();
    session.move_to(Position { path, offset }, extend);
}

fn place(session: &Session) -> String {
    doocom_engine::Address::at(session.document(), session.caret()).to_string()
}

/// 세 쪽짜리 문서. 머리말 "머리", 꼬리말 "꼬리"가 모든 쪽에 있다.
fn three_pages() -> Session {
    let mut session = workshop();
    run(&mut session, "page.header", json!({ "at": "s1/p1", "text": "머리" }));
    run(&mut session, "page.footer", json!({ "at": "s1/p1", "text": "꼬리" }));
    assert_eq!(session.pages().iter().len(), 3);
    session
}

/// 바탕쪽에 "바탕"이 있는 문서
fn with_master() -> Session {
    let page = format!(
        r#"<masterPage {HP} id="masterpage0" type="BOTH"><hp:subList><hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>바탕</hp:t></hp:run></hp:p></hp:subList></masterPage>"#
    );
    let link = |own: String| {
        own.replace("</hp:pagePr>", r#"</hp:pagePr><hp:masterPage idRef="masterpage0"/>"#).replace(
            "</opf:manifest>",
            r#"<opf:item id="masterpage0" href="Contents/masterpage0.xml" media-type="application/xml"/></opf:manifest>"#,
        )
    };
    let bytes = patched(&workshop_bytes(&[]), link, &[("Contents/masterpage0.xml", &page)]);
    Session::from_bytes(&bytes, fonts()).unwrap()
}

/// 이 글이 든 되풀이하는 글의 주소
fn holding(session: &Session, text: &str) -> String {
    let mut every = session.document().every_paragraph();
    let (path, _) = every.find(|(_, own)| own.plain_text() == text).unwrap();
    doocom_engine::Address::of(session.document(), &path).to_string()
}

#[test]
fn 머리말과_꼬리말과_바탕쪽에서도_커서가_보인다() {
    for (mut session, text, top) in [
        (three_pages(), "머리", 1500.0..=2000.0),
        (three_pages(), "꼬리", 12000.0..=12500.0),
        (with_master(), "바탕", 2000.0..=2000.0),
    ] {
        let at = holding(&session, text);
        put(&mut session, &format!("{at}@0"), false);
        let start = session.caret_place().expect(text);
        assert!(start.height > 0.0 && top.contains(&start.top), "{text} {start:?}");
        assert_eq!(start.x, 1000.0, "{text}");
        session.move_caret(Motion::Right, false);
        // 10pt 한글 한 글자의 너비다.
        assert_eq!(session.caret_place().unwrap().x, 2000.0, "{text}");
        session.move_caret(Motion::LineEnd, false);
        assert_eq!(session.caret_place().unwrap().x, 3000.0, "{text}");
        session.move_caret(Motion::LineStart, false);
        assert_eq!(place(&session), format!("{at}@0"));
    }
}

/// 한 쪽에 보이는 글자들
fn letters(session: &mut Session, page: usize) -> String {
    let glyphs = session.pages().iter().nth(page).unwrap().glyphs();
    glyphs.iter().map(|own| own.character).collect()
}

#[test]
fn 두_번_눌러야_들어가고_다른_곳을_누르거나_나오라면_본문이다() {
    let mut session = three_pages();
    put(&mut session, "s1/p2@1", false);
    // 둘째 쪽 머리말의 첫 글자 오른쪽
    session.move_to_point(1, 1900.0, 1600.0, false);
    assert!(
        place(&session).matches('/').count() == 1,
        "한 번 눌러서는 본문이다: {}",
        place(&session)
    );
    put(&mut session, "s1/p2@1", false);
    assert!(session.enter_repeated(1, 1900.0, 1600.0));
    let header = holding(&session, "머리");
    assert_eq!(place(&session), format!("{header}@1"));
    assert_eq!(session.caret_place().unwrap().page, 1, "누른 쪽에 보인다");
    // 들어가 있는 동안에는 한 번 눌러도 그 안에서 옮겨 다니고, 다른 쪽의 같은 머리말로도 간다.
    session.move_to_point(2, 1100.0, 1600.0, false);
    assert_eq!(place(&session), format!("{header}@0"));
    assert_eq!(session.caret_place().unwrap().page, 2);
    // 나오면 있던 자리로 돌아간다.
    assert!(session.leave_repeated());
    assert_eq!(place(&session), "s1/p2@1");
    assert!(!session.leave_repeated(), "이미 본문이다");
    // 본문을 누르면 거기로 나온다.
    assert!(session.enter_repeated(0, 1100.0, 1600.0));
    session.move_to_point(0, 1100.0, 2200.0, false);
    assert!(place(&session).starts_with("s1/p1@"), "{}", place(&session));
    // 머리말의 자리가 아니면 두 번 눌러도 들어가지 않는다.
    assert!(!session.enter_repeated(0, 1100.0, 5000.0));
    assert!(session.enter_repeated(0, 1100.0, 12100.0));
    assert_eq!(place(&session).split('@').next(), Some(&holding(&session, "꼬리")[..]));
}

#[test]
fn 바탕쪽은_글을_눌러야_들어가고_본문의_글이_먼저다() {
    let mut session = with_master();
    // 바탕쪽의 글은 본문의 첫 줄과 겹쳐 있다. 첫 줄은 14pt 다섯 글자라 8000까지다.
    assert!(!session.enter_repeated(0, 1500.0, 2500.0), "본문의 글 위다");
    run(&mut session, "text.delete", json!({ "from": "s1/p1@0", "to": "s1/p1" }));
    assert!(!session.enter_repeated(0, 8000.0, 2500.0), "바탕쪽의 글이 없는 곳이다");
    assert!(session.enter_repeated(0, 1900.0, 2500.0));
    assert_eq!(place(&session), format!("{}@1", holding(&session, "바탕")));
}

#[test]
fn 고친_머리말은_모든_쪽에서_바뀌고_커서는_한_쪽에만_있다() {
    let mut session = three_pages();
    session.look_at(2);
    let header = holding(&session, "머리");
    put(&mut session, &format!("{header}@2"), false);
    assert_eq!(session.caret_place().unwrap().page, 2, "보던 쪽이다");
    session.look_at(0);
    session.type_text("말", Duration::ZERO).unwrap();
    for page in 0..3 {
        assert!(letters(&mut session, page).contains("머리말"), "{page}");
        let own = session.repeated_on(page).unwrap();
        assert_eq!(own.has_caret, page == 2, "치는 동안 다른 쪽으로 옮겨 가지 않는다");
        assert_eq!((own.area.left.0, own.area.top.0), (1000, 1500));
    }
    // 고른 것도 그 쪽에만 보인다.
    session.select_all();
    let range = session.selection().unwrap();
    let pages = session.active_pages();
    let areas = pages.areas(&range);
    assert_eq!(areas.len(), 1);
    assert_eq!((areas[0].page, areas[0].x, areas[0].width), (2, 1000.0, 3000.0));
    // 조합 중인 글자도 그 자리에 보인다.
    session.move_caret(Motion::Right, false);
    session.set_composing("가", Duration::ZERO).unwrap();
    assert_eq!(session.caret_place().unwrap().x, 5000.0);
    assert!(letters(&mut session, 0).contains("머리말가"));
    assert!(session.undo() && letters(&mut session, 0).contains("머리"));
}

#[test]
fn 머리말에서_모두_고르고_지워도_본문은_그대로다() {
    let mut session = three_pages();
    let body = texts(&session);
    let header = holding(&session, "머리");
    put(&mut session, &format!("{header}@0"), false);
    session.type_text("앞\n", Duration::ZERO).unwrap();
    session.move_caret(Motion::DocumentStart, false);
    assert_eq!(place(&session), format!("{header}@0"));
    session.move_caret(Motion::DocumentEnd, false);
    assert_eq!(session.caret().offset, 2);
    session.select_all();
    session.delete_backward().unwrap();
    assert_eq!(texts(&session), body);
    assert!(!letters(&mut session, 0).contains('앞'));
    assert!(session.caret_place().unwrap().height > 0.0, "비워도 커서가 보인다");
}

#[test]
fn 본문을_고치는_동안_머리말의_줄은_본문의_줄이_아니다() {
    let mut session = three_pages();
    let header = holding(&session, "머리");
    for at in ["s1/p2@1".to_owned(), format!("{header}@1")] {
        put(&mut session, &at, false);
        let lines: Vec<_> = session.pages().iter().flat_map(|page| page.lines().to_vec()).collect();
        assert!(lines.iter().all(|line| !place_of(&session, line).contains("/h")));
    }
}

fn place_of(session: &Session, line: &doocom_layout::PageLine) -> String {
    doocom_engine::Address::of(session.document(), &line.path).to_string()
}

/// 짝수 쪽에만 있는 머리말
#[test]
fn 보던_쪽에_없는_머리말은_가장_가까운_쪽에_커서가_보인다() {
    let mut session = workshop();
    run(
        &mut session,
        "page.header",
        json!({ "at": "s1/p1", "text": "짝수", "pages": "even" }),
    );
    assert_eq!(session.pages().iter().len(), 3);
    session.look_at(2);
    let header = holding(&session, "짝수");
    put(&mut session, &format!("{header}@0"), false);
    assert_eq!(session.caret_place().unwrap().page, 1);
    assert!(session.repeated_on(0).is_none() && session.repeated_on(1).is_some());
}

#[test]
fn 바탕쪽을_고치는_동안에는_본문과_겹쳐도_그_글이_눌린다() {
    let mut session = with_master();
    run(&mut session, "text.delete", json!({ "from": "s1/p1@0", "to": "s1/p1" }));
    assert!(session.enter_repeated(0, 1100.0, 2500.0));
    let master = holding(&session, "바탕");
    // 다시 본문의 글을 그 위에 놓는다. "바탕"은 1000부터 3000까지고 본문의 첫 줄은 그 위를 덮는다.
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p1", "text": "덮는 글이다" }),
    );
    put(&mut session, &format!("{master}@0"), false);
    session.move_to_point(0, 2900.0, 2500.0, false);
    assert_eq!(place(&session), format!("{master}@2"), "본문으로 튕겨 나갔다");
    // 바탕쪽의 줄에서 글이 없는 오른쪽은, 본문의 글도 없으면 그 줄의 끝이다.
    session.move_to_point(0, 10500.0, 2500.0, false);
    assert_eq!(place(&session), format!("{master}@2"));
    // 본문의 글이 있고 바탕쪽의 글이 없는 곳을 누르면 본문으로 나온다.
    session.move_to_point(0, 1100.0, 5000.0, false);
    assert!(!place(&session).starts_with(&master), "{}", place(&session));
}

#[test]
fn 본문까지_넘친_머리말도_고치는_동안에는_어디든_눌린다() {
    let mut session = three_pages();
    let header = holding(&session, "머리");
    put(&mut session, &format!("{header}@2"), false);
    // 머리말 영역은 한 줄 높이도 되지 않아 둘째 줄부터 본문의 첫 줄과 겹친다.
    session.type_text("\n둘째\n셋째", Duration::ZERO).unwrap();
    let third = format!("{}/p3", header.rsplit_once('/').unwrap().0);
    put(&mut session, &format!("{third}@0"), false);
    let own = session.caret_place().unwrap();
    assert!(own.top > 2000.0, "본문의 자리에 있다");
    session.move_to_point(own.page, 1900.0, own.top + 100.0, false);
    assert_eq!(place(&session), format!("{third}@1"));
}

#[test]
fn 어느_쪽에도_보이지_않는_머리말에_있으면_본문을_잡지_않고_그렇다고_말한다() {
    let mut session = workshop();
    run(
        &mut session,
        "page.header",
        json!({ "at": "s1/p1", "text": "감춘 머리말" }),
    );
    let header = holding(&session, "감춘 머리말");
    assert!(!session.is_out_of_sight());
    for index in 1..=7 {
        run(
            &mut session,
            "page.hide",
            json!({ "at": format!("s1/p{index}"), "header": true }),
        );
    }
    put(&mut session, &format!("{header}@1"), false);
    let count = session.pages().iter().len();
    let shown = (0..count).any(|page| session.repeated_on(page).is_some());
    assert!(!shown, "모든 쪽에서 감추었다");
    assert!(session.is_out_of_sight());
    let pages = session.active_pages();
    assert!(
        pages
            .iter()
            .all(|page| page.lines().is_empty() && page.objects().is_empty()),
        "본문이 잡힌다"
    );
    assert_eq!(pages.iter().len(), session.pages().iter().len());
    assert!(session.caret_place().is_none() && session.object_at(0, 1500.0, 6500.0).is_none());
    // 본문을 누르거나 나오면 본문이다.
    session.move_to_point(0, 1100.0, 2200.0, false);
    assert!(place(&session).starts_with("s1/p1@") && !session.is_out_of_sight());
}

#[test]
fn 머리말에서_다른_머리말로_바로_가면_보던_쪽의_것에_커서가_보인다() {
    let mut session = three_pages();
    let header = holding(&session, "머리");
    let footer = holding(&session, "꼬리");
    assert!(session.enter_repeated(0, 1100.0, 1600.0));
    assert_eq!(place(&session).split('@').next(), Some(&header[..]));
    assert_eq!(session.caret_place().unwrap().page, 0);
    session.look_at(2);
    let found = session.find_next(&serde_json::from_value(json!({ "text": "꼬리" })).unwrap(), false);
    assert!(found.unwrap());
    assert_eq!(place(&session).split('@').next(), Some(&footer[..]));
    assert_eq!(
        session.caret_place().unwrap().page,
        2,
        "앞의 머리말을 보이던 쪽이 아니다"
    );
}

// ---- 있는 머리말을 알아보고 지키기 ----
//
// 나중에 넣은 것이 문단의 앞에 놓이므로 `three_pages`의 꼬리말이 h1, 머리말이 h2다.

/// 머리말의 첫 문단과 첫 글자의 모양
fn look(session: &Session, at: &str) -> (doocom_model::style::ParaShape, doocom_model::style::CharShape) {
    let path = doocom_engine::Address::resolve(&address(at), session.document()).unwrap();
    let own = session.document().paragraph(&path).unwrap();
    let styles = &session.document().styles;
    let shape = own.shape_at(own.text_start());
    (
        styles.para_shape(own.para_shape).unwrap().clone(),
        styles.char_shape(shape).unwrap().clone(),
    )
}

#[test]
fn 그_쪽에_실제로_쓰이는_머리말을_달린_문단과_함께_찾는다() {
    let mut session = three_pages();
    for page in 0..3 {
        let own = session.running_on(page, None);
        assert_eq!(own.len(), 2, "{page}쪽");
        assert_eq!(own[0].object.to_string(), "s1/p1/h2");
        assert_eq!((own[0].kind, own[0].from_page), (RepeatedKind::Header, 1));
        assert_eq!(own[0].text.as_deref(), Some("머리"));
        assert_eq!(
            (own[1].object.to_string(), own[1].kind),
            ("s1/p1/h1".into(), RepeatedKind::Footer)
        );
    }
    // 마지막 쪽에서 새 머리말이 시작하면 그 쪽부터 그것이 쓰인다.
    let last = session.pages().iter().nth(2).unwrap().lines()[0].path.clone();
    let last = doocom_engine::Address::of(
        session.document(),
        &doocom_model::position::ParagraphPath::body(last.section(), last.body_index()),
    );
    run(
        &mut session,
        "page.header",
        json!({ "at": last, "text": "{page} / {pages}", "alignment": "right" }),
    );
    let own = session.running_on(2, None);
    assert_eq!(
        (own[0].from_page, own[0].text.as_deref()),
        (3, Some("{page} / {pages}"))
    );
    assert_eq!(json!(own[0].alignment), json!("right"));
    assert_eq!(session.running_on(0, None)[0].text.as_deref(), Some("머리"));
    assert!(session.running_on(99, None).is_empty());
}

#[test]
fn 여러_모양이나_표가_든_머리말의_글은_주지_않는다() {
    let mut session = three_pages();
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p1/h2/p1@0", "to": "s1/p1/h2/p1@1", "set": { "bold": true } }),
    );
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p1/h1/p1", "rows": 1, "columns": 2 }),
    );
    let own = session.running_on(0, None);
    assert_eq!((own.len(), &own[0].text, &own[1].text), (2, &None, &None));
}

#[test]
fn 머리말의_글을_바꿔도_모양과_정렬은_남는다() {
    let mut session = three_pages();
    let first = "s1/p1/h2/p1";
    run(
        &mut session,
        "char.format",
        json!({ "from": first, "to": first, "set": { "bold": true, "size": "14pt" } }),
    );
    run(
        &mut session,
        "para.format",
        json!({ "from": first, "to": first, "set": { "alignment": "center", "space_after": "3pt" } }),
    );
    let before = look(&session, first);
    run(
        &mut session,
        "page.header",
        json!({ "at": "s1/p1", "text": "새 머리 {page}\n둘째 줄" }),
    );
    assert_eq!(look(&session, first), before);
    assert_eq!(look(&session, "s1/p1/h2/p2"), before);
    let texts: Vec<_> = session
        .document()
        .every_paragraph()
        .map(|(_, own)| own.plain_text())
        .collect();
    assert!(
        texts.contains(&"새 머리 ".into()) && !texts.contains(&"머리".into()),
        "{texts:?}"
    );
    // 정렬을 적으면 정렬만 바뀐다.
    run(
        &mut session,
        "page.header",
        json!({ "at": "s1/p1", "text": "끝", "alignment": "right" }),
    );
    let after = look(&session, first);
    assert_eq!((after.1, after.0.space_after), (before.1, before.0.space_after));
    assert_ne!(after.0.alignment, before.0.alignment);
}

#[test]
fn 표나_그림이_든_머리말은_통째로_바꾸지_않고_까닭을_말한다() {
    let mut session = three_pages();
    run(
        &mut session,
        "table.create",
        json!({ "at": "s1/p1/h2/p1", "rows": 1, "columns": 2 }),
    );
    let before = session.document().clone();
    let told = session
        .run("page.header", json!({ "at": "s1/p1", "text": "덮는 글" }))
        .unwrap_err()
        .to_string();
    assert!(told.contains("표나 그림") && told.contains("object.delete"), "{told}");
    assert!(*session.document() == before);
    // 다른 쪽의 것은 따로 있는 머리말이라 새로 만든다.
    run(
        &mut session,
        "page.header",
        json!({ "at": "s1/p1", "text": "홀수", "pages": "odd" }),
    );
}

#[test]
fn 보이지_않아도_그_문단에_달린_머리말을_함께_준다() {
    let mut session = three_pages();
    run(&mut session, "page.hide", json!({ "at": "s1/p1", "header": true }));
    assert!(
        session
            .running_on(0, None)
            .iter()
            .all(|own| own.kind == RepeatedKind::Footer)
    );
    let own = session.running_on(0, Some(&address("s1/p1")));
    assert_eq!((own.len(), own[0].kind, own[0].shown), (2, RepeatedKind::Header, false));
    assert_eq!(own[0].text.as_deref(), Some("머리"));
    // 다음 쪽에서는 그대로 보인다.
    assert!(session.running_on(1, Some(&address("s1/p1")))[0].shown);
}

#[test]
fn 모든_쪽의_것이_있는_문단에_홀수_쪽을_새로_달아도_보인다() {
    let mut session = three_pages();
    run(
        &mut session,
        "page.header",
        json!({ "at": "s1/p1", "text": "홀수글", "pages": "odd" }),
    );
    assert!(!session.is_out_of_sight(), "커서가 보이지 않는 곳에 들어갔다");
    let mut shown = |page| session.running_on(page, None)[0].text.clone().unwrap();
    assert_eq!([shown(0), shown(1), shown(2)], ["홀수글", "머리", "홀수글"]);
}

#[test]
fn 같은_머리말이_둘이면_쓰이는_뒤의_것을_고친다() {
    let mut session = three_pages();
    // 둘째 문단에도 머리말을 달고 두 문단을 잇는다.
    run(&mut session, "page.header", json!({ "at": "s1/p2", "text": "뒷것" }));
    run(
        &mut session,
        "text.delete",
        json!({ "from": "s1/p1@7", "to": "s1/p2@0" }),
    );
    let used = session.running_on(0, None)[0].clone();
    assert_eq!(used.text.as_deref(), Some("뒷것"));
    run(&mut session, "page.header", json!({ "at": "s1/p1", "text": "고침" }));
    assert_eq!(session.running_on(0, None)[0].text.as_deref(), Some("고침"));
    let texts: Vec<_> = session
        .document()
        .every_paragraph()
        .map(|(_, own)| own.plain_text())
        .collect();
    assert!(
        texts.contains(&"머리".into()),
        "보이지 않는 앞의 것은 그대로다: {texts:?}"
    );
}

#[test]
fn 문단마다의_모양을_지키고_지키지_못한_것은_말한다() {
    let mut session = three_pages();
    run(
        &mut session,
        "page.header",
        json!({ "at": "s1/p1", "text": "첫줄\n둘째" }),
    );
    let second = "s1/p1/h2/p2";
    run(
        &mut session,
        "char.format",
        json!({ "from": second, "to": second, "set": { "bold": true, "size": "20pt" } }),
    );
    let before = look(&session, second);
    let outcome = session
        .run("page.header", json!({ "at": "s1/p1", "text": "첫줄 고침\n둘째\n셋째" }))
        .unwrap();
    assert_eq!(
        (look(&session, second), look(&session, "s1/p1/h2/p3")),
        (before.clone(), before)
    );
    assert!(outcome.said.is_empty());
    run(
        &mut session,
        "char.format",
        json!({ "from": "s1/p1/h2/p1@0", "to": "s1/p1/h2/p1@1", "set": { "bold": true } }),
    );
    let outcome = session
        .run("page.header", json!({ "at": "s1/p1", "text": "끝" }))
        .unwrap();
    assert!(outcome.said[0].contains("섞여 있던 글자 모양"), "{:?}", outcome.said);
}

#[test]
fn 줄바꿈이나_글자로_친_번호_표시가_든_머리말의_글은_주지_않는다() {
    let mut session = three_pages();
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p1/h1/p1@0", "text": "{page} " }),
    );
    assert_eq!(session.running_on(0, None)[1].text, None);
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p1/h2/p1@1", "text": "\u{2028}" }),
    );
    assert_eq!(session.running_on(0, None)[0].text, None);
}
