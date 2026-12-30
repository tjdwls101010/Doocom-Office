//! 화면이 문서에게 묻는 것. 문서를 바꾸지 않는다.

use crate::view::POINTS;
use crate::{
    boundary::{error_text, give, guard, take},
    session::{DoocomSaved, DoocomSession, saved},
};
use doocom_engine::{Address, ObjectAddress, Password, Selected, Session, commands};
use doocom_fonts::Request;
use doocom_model::position::Position;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{ffi::c_char, path::Path};

/// 등록된 모든 명령: `[{"id", "title", "description", "example", "schema"}]`
#[unsafe(no_mangle)]
pub extern "C" fn doocom_commands() -> *mut c_char {
    let list = guard(vec![], || {
        let own = |command: &doocom_engine::CommandInfo| {
            json!({
                "id": command.id,
                "title": command.title,
                "description": command.description,
                "example": command.example,
                "schema": command.schema(),
            })
        };
        commands().iter().map(own).collect()
    });
    give(Value::Array(list).to_string())
}

/// 문서에게 묻는다. `params`는 JSON이거나 null이다. 결과도 JSON이고, 실패하면 `{"error": "이유"}`다. 물음의 이름과 답의 꼴은 `Session::query`에 있고, 화면만 묻는 것들을 여기서 더한다.
///
/// - `formats`: 고른 곳의 글자·문단 모양, 스타일, 문단 머리(`Session::selected_formats`)
/// - `place`: 커서가 있는 구역·줄·칸과 고른 범위의 주소. 줄은 본문이면 `line_numbers`의 번호이고, 표의 칸이나 각주나 머리말 안이면 그 글의 몇 번째 줄인가다
/// - `line_numbers` `{"page"}`(0부터): 그 쪽의 본문 줄마다 `[{"number", "left", "room", "baseline"}]`(포인트). `left`는 단의 왼쪽 끝이고, `room`은 거기서 앞 단이나 종이의 끝까지 빈 폭이다
/// - `paper` `{"page"}`: 쪽의 용지와 여백(포인트). `body`는 본문이 실제로 놓인 네모이고, `mirrored`는 맞쪽 편집이라 왼쪽과 오른쪽 여백이 바뀐 쪽이다
/// - `pictures_in` `{"object"}`: 이 개체에서 꺼낼 수 있는 그림의 수와, 하나도 꺼낼 수 없는 까닭 `{"count", "reason"}`. 그림이 없는 개체면 0과 null이다
/// - `column`: 커서가 든 단이나 칸의 왼쪽 끝과 너비(포인트)
/// - `areas` `{"from", "to"}`: 범위를 덮는 네모들(포인트)
/// - `comparison`: 견주고 있는 때와 달라진 곳들. `review`와 같은 꼴에 `skipped`(파일끼리 견주며 뺀, 보이지 않는 차이의 수)와 `is_unrelated`(같은 글이 거의 없는가)가 더 있다. 달라진 것이 없으면 `spots`가 비어 있고, 견주지 않으면 null이다. `comparison_marks`는 `review_marks`와 같은 꼴로 그 자리를 준다
/// - `review_marks` `{"pages": [처음, 끝]}`(0부터): 그 쪽들에 보이는 AI의 고침 `[{"id", "number", "kind", "line", "inside", "starts", "written", "words", "cut", "lines", "rows", "gone", "changes"}]`. `words`는 새로 쓴 글이 든 낱말의 전체다. `rows`는 바뀐 글이 놓인 줄마다 `{"at", "inside", "written", "changes"}`로, `at`은 줄의 전체 폭이고 `inside`는 칸이나 글상자처럼 본문이 아닌 데 있는가이고 `written`이 거짓이면 글이 빠지기만 했다. `gone`은 문단이 통째로 빠진 자리마다 `{"at", "inside", "above", "changes"}`로, 남은 이웃 문단의 줄과 그 위인가다. 둘의 `changes`는 토막의 순번이고, 그 토막들은 `changes` `[{"index", "change"}]`에 있다. `line`은 처음 고친 자리가 있는 줄 전체이고(없으면 null), `inside`는 표의 칸처럼 본문이 아닌 데 있는가이고, `starts`는 문단의 처음부터 새로 썼는가이고, 자리는 저마다 `[쪽, x, y, 너비, 높이]`(포인트)다
/// - `repeated` `{"page"}`: 머리말·꼬리말·바탕쪽을 고치는 중이면 그 글이 이 쪽에서 차지한 네모 `{"kind", "at", "has_caret", "x", "y", "width", "height"}`(포인트). 그 글이 어느 쪽에도 보이지 않으면 `{"hidden": true}`, 본문을 고치는 중이거나 이 쪽에만 없으면 null이다.
/// - `text_on` `{"pages": [처음, 끝]}`: 그 쪽들에 줄이 놓인 문단 `[{"at", "page", "text"}]`. 문서에 나오는 차례고, `page`는 1부터 센다. 고치는 중인 머리말의 문단도 든다. 문서가 길어도 그 쪽들만 본다.
/// - `drawn_font` `{"name", "text", "bold"?}`: 문서의 글꼴 `name`으로 적힌 `text`의 첫 글자를 이 Mac에서 그리는 글꼴. `name`은 PostScript 이름이고, `heavy`면 이미 굵은 글꼴이다. 그릴 글꼴이 없으면 null이다.
///
/// # Safety
/// `name`은 0으로 끝나는 문자열, `params`는 0으로 끝나는 문자열이거나 null이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_query(
    session: &mut DoocomSession,
    name: *const c_char,
    params: *const c_char,
) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let (name, params) = unsafe { (take(name), take(params)) };
    let answer = guard(json!({ "error": "내부 오류가 발생했다" }), || {
        let run = || {
            let params = params?.map_or(Ok(json!({})), serde_json::from_str);
            let params = params.map_err(|error| error.to_string())?;
            ask(&mut session.session, name?.unwrap_or_default(), params)
        };
        run().unwrap_or_else(|error| json!({ "error": error }))
    });
    give(answer.to_string())
}

fn ask(session: &mut Session, name: &str, params: Value) -> Result<Value, String> {
    match name {
        "place" => Ok(place(session)),
        "formats" => Ok(json!(session.selected_formats())),
        "paper" => paper(session, &read(params)?),
        "pictures_in" => {
            let object = read::<Picked>(params)?.object;
            let (count, reason) = session.pictures_in(&object);
            Ok(json!({ "count": count, "reason": reason }))
        }
        "line_numbers" => {
            let page = read::<Paper>(params)?.page;
            let lines = session.pages().iter().nth(page).map(|own| own.numbered_lines());
            let told = |own: doocom_layout::NumberedLine| {
                json!({ "number": own.number, "left": own.left * POINTS, "room": own.room * POINTS, "baseline": own.baseline * POINTS })
            };
            Ok(json!(lines.unwrap_or_default().into_iter().map(told).collect::<Vec<_>>()))
        }
        "column" => Ok(session.caret_place().map_or(Value::Null, |own| {
            json!({ "left": f64::from(own.column.left.0) / 100.0, "width": f64::from(own.column.width.0) / 100.0 })
        })),
        "text_on" => Ok(json!(session.text_on(read::<Shown>(params)?.pages))),
        "areas" => areas(session, &read(params)?),
        "comparison" => Ok(json!(session.comparison())),
        "review_marks" | "comparison_marks" => {
            let (first, last) = read::<Shown>(params)?.pages;
            let rects = |own: &[doocom_layout::Area]| -> Vec<Value> {
                let told = |own: &doocom_layout::Area| json!([own.page, own.x * POINTS, own.top * POINTS, own.width * POINTS, own.height * POINTS]);
                own.iter().map(told).collect()
            };
            let on = first..last.saturating_add(1);
            let marks = match name {
                "review_marks" => session.review_marks(on),
                _ => session.comparison_marks(on),
            };
            let marks: Vec<Value> = marks
                .into_iter()
                .map(|own| {
                    let rows: Vec<Value> = own.rows.iter().map(|row| json!({ "at": rects(&[row.area])[0], "inside": row.is_inside, "written": row.is_written, "changes": row.changes })).collect();
                    let gone: Vec<Value> = own.gone.iter().map(|gap| json!({ "at": rects(&[gap.area])[0], "inside": gap.is_inside, "above": gap.is_above, "changes": gap.changes })).collect();
                    let changes: Vec<Value> = own.changes.iter().map(|(index, own)| json!({ "index": index, "change": own })).collect();
                    json!({ "rows": rows, "gone": gone, "changes": changes, "id": own.id, "number": own.number, "kind": own.kind, "line": rects(own.line.as_slice()).pop(), "inside": own.inside, "starts": own.starts, "written": rects(&own.written), "words": rects(&own.words), "cut": rects(&own.cut), "lines": rects(&own.lines) })
                })
                .collect();
            Ok(json!(marks))
        }
        "text_over" => {
            let own: Over = read(params)?;
            Ok(json!(session.is_text_over(
                &own.object,
                own.page,
                own.x * 100.0,
                own.y * 100.0
            )))
        }
        "pickable" => {
            let own: Spot = read(params)?;
            Ok(json!(session.pickable_at(own.page, own.x * 100.0, own.y * 100.0)))
        }
        "gap" => {
            let own: Spot = read(params)?;
            Ok(gap(session, &own))
        }
        "outside" => {
            let own: Outside = read(params)?;
            let place = |own: &Address| position(session, own);
            let (at, from, to) = (place(&own.at)?, place(&own.from)?, place(&own.to)?);
            // 두 끝에 놓으면 제자리라 안으로 본다. 범위 안의 표에 든 자리도 안이다.
            Ok(json!(at < from || at > to))
        }
        "under" => {
            let own: Spot = read(params)?;
            Ok(json!(session.under(own.page, own.x * 100.0, own.y * 100.0)))
        }
        "touched" => {
            let (from, to) = read::<Shown>(params)?.pages;
            Ok(session
                .touched_areas(from..to.saturating_add(1))
                .iter()
                .map(area)
                .collect())
        }
        "repeated" => Ok(repeated(session, &read(params)?)),
        "drawn_font" => Ok(drawn_font(session, &read(params)?)),
        _ => session.query(name, params).map_err(|error| error.to_string()),
    }
}

fn read<T: for<'a> Deserialize<'a>>(params: Value) -> Result<T, String> {
    serde_json::from_value(params).map_err(|error| format!("인자가 틀렸다: {error}"))
}

fn place(session: &mut Session) -> Value {
    let caret = session.caret().clone();
    let (mut line, mut column) = (1, caret.offset + 1);
    let pages = session.active_pages();
    if let Some(shown) = session.caret_place()
        && let Some(page) = pages.iter().nth(shown.page)
    {
        // 줄의 끝과 다음 줄의 처음은 글자 자리가 같다. 커서를 그리는 높이가 어느 줄인지 말해 준다.
        let here = |own: &doocom_layout::PageLine| own.path == caret.path && page.top_of(own) == shown.top;
        if let Some(index) = page.lines().iter().position(here) {
            let own = &page.lines()[index];
            line = pages.line_number(shown.page, index);
            let start = if own.first {
                own.paragraph.text_start()
            } else {
                own.line.start
            };
            column = caret.offset.saturating_sub(start) + 1;
        }
    }
    let here = Address::at(session.document(), &caret);
    let own = here.clone();
    let (from, to) = match session.selected() {
        Selected::Text { from, to } | Selected::Cells { from, to, .. } => (from, to),
        Selected::Caret { at } => (at.clone(), at),
        Selected::Object { .. } => (here.clone(), here),
    };
    json!({
        "section": caret.path.section() + 1,
        "line": line,
        "column": column,
        "from": from,
        "to": to,
        "caret": own,
    })
}

#[derive(Deserialize)]
struct Lettering {
    name: String,
    text: String,
    #[serde(default)]
    bold: bool,
}

fn drawn_font(session: &Session, params: &Lettering) -> Value {
    let fonts = session.fonts();
    let face = fonts.face(Request {
        name: &params.name,
        bold: params.bold,
        ..Request::default()
    });
    let drawing = params.text.chars().next().and_then(|own| fonts.drawing(face, own));
    drawing.map_or(
        Value::Null,
        |own| json!({ "name": fonts.file(own.file).name(), "heavy": own.bold }),
    )
}

#[derive(Deserialize)]
struct Paper {
    page: usize,
}

#[derive(Deserialize)]
struct Picked {
    object: ObjectAddress,
}

/// 쪽 위의 한 점(포인트)
#[derive(Deserialize)]
struct Spot {
    page: usize,
    x: f64,
    y: f64,
}

/// 쪽 위의 한 점과 거기 있는 개체
#[derive(Deserialize)]
struct Over {
    object: ObjectAddress,
    page: usize,
    x: f64,
    y: f64,
}

/// 한 자리와 범위
#[derive(Deserialize)]
struct Outside {
    at: Address,
    from: Address,
    to: Address,
}

#[derive(Deserialize)]
struct Shown {
    pages: (usize, usize),
}

fn paper(session: &mut Session, params: &Paper) -> Result<Value, String> {
    let page = session.pages().iter().nth(params.page);
    let (setup, body, mirrored) = page
        .map(|page| (*page.setup(), page.body(), page.is_mirrored()))
        .ok_or("없는 쪽이다")?;
    // 제본 여백이 옆에 있으면 본문이 그만큼 좁다.
    let beside = setup.width - setup.left - setup.right - body.width;
    let points = |value: i32| f64::from(value) / 100.0;
    Ok(json!({
        "width": points(setup.width.0), "height": points(setup.height.0),
        "left": points(setup.left.0), "right": points(setup.right.0),
        "top": points(setup.top.0), "bottom": points(setup.bottom.0),
        "header": points(setup.header.0), "footer": points(setup.footer.0),
        "body": {
            "x": points(body.left.0), "y": points(body.top.0),
            "width": points(body.width.0), "height": points(body.height.0),
        },
        "gutter": points(beside.0), "mirrored": mirrored,
    }))
}

/// 점에서 가장 가까운 글자 사이. 커서는 옮기지 않는다.
fn gap(session: &mut Session, own: &Spot) -> Value {
    let pages = session.active_pages();
    let Some(spot) = pages.hit(own.page, own.x * 100.0, own.y * 100.0) else {
        return Value::Null;
    };
    let Some(caret) = pages.caret(&spot) else {
        return Value::Null;
    };
    json!({
        "at": Address::at(session.document(), &spot.position), "page": caret.page,
        "x": caret.x / 100.0, "y": caret.top / 100.0, "height": caret.height / 100.0,
    })
}

fn repeated(session: &mut Session, params: &Paper) -> Value {
    let Some(own) = session.repeated_on(params.page) else {
        // 머리말을 고치고 있는데 보이지 않는 것과, 본문을 고치는 것은 다르다.
        return match session.is_out_of_sight() {
            true => json!({ "hidden": true }),
            false => Value::Null,
        };
    };
    let points = |value: i32| f64::from(value) / 100.0;
    json!({
        "kind": own.kind, "at": Address::of(session.document(), &own.list), "has_caret": own.has_caret,
        "x": points(own.area.left.0), "y": points(own.area.top.0),
        "width": points(own.area.width.0), "height": points(own.area.height.0),
    })
}

#[derive(Deserialize)]
struct Between {
    from: Address,
    to: Address,
}

fn position(session: &Session, address: &Address) -> Result<Position, String> {
    let path = address.resolve(session.document())?;
    let paragraph = session.document().paragraph(&path);
    let start = paragraph.map_or(0, |paragraph| paragraph.text_start());
    Ok(Position {
        path,
        offset: address.offset.unwrap_or(0).max(start),
    })
}

fn areas(session: &mut Session, params: &Between) -> Result<Value, String> {
    let range = position(session, &params.from)?..position(session, &params.to)?;
    let mut found = session.pages().areas(&range);
    if found.is_empty() {
        // 고치는 중인 머리말의 줄은 본문의 배치에 없다.
        found = session.active_pages().areas(&range);
    }
    Ok(found.iter().map(area).collect())
}

fn area(own: &doocom_layout::Area) -> Value {
    json!({
        "page": own.page,
        "x": own.x / 100.0, "y": own.top / 100.0,
        "width": own.width / 100.0, "height": own.height / 100.0,
    })
}

/// 주소로 고른다. 커서는 `to`에 선다. 성공이면 null, 실패면 이유
///
/// # Safety
/// `from`과 `to`는 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_select(
    session: &mut DoocomSession,
    from: *const c_char,
    to: *const c_char,
) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let (from, to) = unsafe { (take(from), take(to)) };
    error_text(guard(Err("내부 오류가 발생했다".into()), || {
        let session = &mut session.session;
        let find = |text: Option<&str>| -> Result<Position, String> {
            let address: Address = text.unwrap_or_default().parse().map_err(|error| format!("{error}"))?;
            position(session, &address)
        };
        let (from, to) = (find(from?)?, find(to?)?);
        session.select(from, to);
        Ok(())
    }))
}

/// 두 범위(`first`에서 `first_to`, `now`에서 `now_to`)를 함께 덮게 고른다. 낱말이나 문단 단위로 끌 때 쓴다. 커서는 `now`의 바깥쪽 끝에 있다. 성공이면 null, 실패면 이유
///
/// # Safety
/// 넷 모두 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_select_both(
    session: &mut DoocomSession,
    first: *const c_char,
    first_to: *const c_char,
    now: *const c_char,
    now_to: *const c_char,
) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let given = unsafe { [take(first), take(first_to), take(now), take(now_to)] };
    error_text(guard(Err("내부 오류가 발생했다".into()), || {
        let session = &mut session.session;
        let mut found = vec![];
        for text in given {
            let address: Address = text?.unwrap_or_default().parse().map_err(|error| format!("{error}"))?;
            found.push(position(session, &address)?);
        }
        if let [first, first_to, now, now_to] = &found[..] {
            session.select_both(first.clone()..first_to.clone(), now.clone()..now_to.clone());
        }
        Ok(())
    }))
}

/// 커서 다음(`backward`면 앞)에서 처음 맞는 곳을 고른다. 끝까지 없으면 처음부터 다시 찾는다. `query`는 `text.replace`의 `find`와 같은 JSON이고, 찾았는지를 `found`에 넣는다. 성공이면 null, 물음이 틀렸으면 이유
///
/// # Safety
/// `query`는 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_find_next(
    session: &mut DoocomSession,
    query: *const c_char,
    backward: bool,
    found: &mut bool,
) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let query = unsafe { take(query) };
    error_text(guard(Err("내부 오류가 발생했다".into()), || {
        let query = serde_json::from_str(query?.unwrap_or_default()).map_err(|error| error.to_string())?;
        let own = session.session.find_next(&query, backward);
        *found = own.map_err(|error| error.to_string())?;
        Ok(())
    }))
}

/// 저장할 때 걸 암호를 바꾼다. null이면 푼다. 성공이면 null, 실패면 이유
///
/// # Safety
/// `password`는 0으로 끝나는 문자열이거나 null이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_set_password(session: &mut DoocomSession, password: *const c_char) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let password = unsafe { take(password) };
    error_text(guard(Err("내부 오류가 발생했다".into()), || {
        let password = password?.map(Password::new);
        session
            .session
            .set_password(password)
            .map_err(|error| error.to_string())
    }))
}

/// 모든 쪽을 PDF 하나로 내보낸다. 덮어쓸지는 저장 창이 이미 물었다. 성공이면 null, 실패면 이유
///
/// # Safety
/// `path`는 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_export_pdf(session: &mut DoocomSession, path: *const c_char) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let path = unsafe { take(path) };
    error_text(guard(Err("내부 오류가 발생했다".into()), || {
        let path = path?.ok_or("내보낼 곳을 말하지 않았다")?;
        session
            .session
            .export_pdf(Path::new(path), true)
            .map_err(|error| error.to_string())
    }))
}

/// 글만 텍스트나 Markdown으로 내보낸다. 담지 못하는 것이 있으면 `allow_loss`가 아닌 한 만들지 않고 `WouldLose`와 함께 `reason`에 무엇이 빠지는지 넣는다. 덮어쓸지는 저장 창이 이미 물었다.
///
/// # Safety
/// `path`는 0으로 끝나는 문자열, `reason`은 null이거나 쓸 수 있는 자리여야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_export_text(
    session: &mut DoocomSession,
    path: *const c_char,
    markdown: bool,
    allow_loss: bool,
    reason: *mut *mut c_char,
) -> DoocomSaved {
    // SAFETY: 부르는 쪽의 약속이다.
    let path = unsafe { take(path) };
    let result = guard(
        Err((DoocomSaved::Failed, "내부 오류가 발생했다".into())),
        || {
            let path = path.map_err(|reason| (DoocomSaved::Failed, reason))?;
            let path = path.ok_or((DoocomSaved::Failed, "내보낼 곳을 말하지 않았다".into()))?;
            let result = session.session.export_text(Path::new(path), markdown, true, allow_loss);
            saved(&mut session.session, result)
        },
    );
    // SAFETY: 부르는 쪽의 약속이다.
    unsafe { crate::session::report(result, reason) }
}
