//! 우리 엔진을 채점기의 엔진 규약(corpus/README.md)에 맞춰 부른다. 사용자와 같은 `Session`을 거친다.

use doocom_engine::{Address, Session};
use doocom_fonts::Fonts;
use doocom_layout::{Page, Pages};
use doocom_model::{
    paragraph::{Inline, Paragraph},
    position::ParagraphPath,
};
use serde_json::{Value, json};
use std::{path::Path, sync::Arc, time::Instant};

pub fn run(mode: &str, file: &Path) {
    let answer = open(file).and_then(|(session, open_ms)| match mode {
        "layout" => Ok(layout(session, open_ms)),
        "edit" => edit(session, file),
        _ => Err(format!("모르는 방식 {mode}")),
    });
    println!("{}", answer.unwrap_or_else(|error| json!({ "error": error })));
}

fn open(file: &Path) -> Result<(Session, f64), String> {
    let fonts = Fonts::installed().map_err(|error| error.to_string())?;
    let start = Instant::now();
    let mut session = Session::open(file, None, fonts).map_err(|error| error.to_string())?;
    session.pages();
    Ok((session, milliseconds(start)))
}

fn milliseconds(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1e3
}

/// 쪽마다의 글자. 한글의 PDF에는 수식과 그림의 글자도 있으므로 그리는 코드가 그린 것을 받는다.
#[cfg(target_os = "macos")]
fn letters(session: &Session, pages: &Pages) -> Vec<Value> {
    let mut painter = doocom_paint::Painter::new(session.fonts());
    let of_page = |page: &Arc<Page>| -> Value {
        painter
            .letters(page, session)
            .iter()
            .map(|own| json!([own.x, own.y, own.size, own.character.to_string(), own.in_picture]))
            .collect()
    };
    pages.iter().map(of_page).collect()
}

/// 그리는 코드는 macOS에만 있다. 다른 곳에서는 수식과 그림의 글자가 빠진다.
#[cfg(not(target_os = "macos"))]
fn letters(_: &Session, pages: &Pages) -> Vec<Value> {
    let of_page = |page: &Arc<Page>| -> Value {
        page.glyphs()
            .iter()
            .map(|g| json!([g.x, g.y, g.size, g.character.to_string()]))
            .collect()
    };
    pages.iter().map(of_page).collect()
}

/// 정답이 한글이 뽑은 PDF이므로 인쇄할 쪽으로 견준다. 화면에는 누름틀의 안내문이 더 있다.
fn layout(mut session: Session, open_ms: f64) -> Value {
    let pages = session.printed_pages();
    json!({ "open_ms": open_ms, "pages": letters(&session, &pages) })
}

/// 고치지 않은 문서를 저장하면 파일이 원본과 같아야 한다. 다르면 우리가 줄의 자리를 멋대로 옮긴 것이다.
fn check_untouched(session: &mut Session, file: &Path) -> Result<(), String> {
    let (bytes, _) = session.to_bytes().map_err(|error| error.to_string())?;
    let original = std::fs::read(file).map_err(|error| error.to_string())?;
    if bytes == original {
        Ok(())
    } else {
        Err("고치지 않고 저장했는데 파일이 원본과 다르다".into())
    }
}

fn edit(mut session: Session, file: &Path) -> Result<Value, String> {
    check_untouched(&mut session, file)?;
    let before = places(session.pages());
    let pages = session.pages().iter().len();
    let candidates: Vec<(ParagraphPath, usize)> = session
        .document()
        .paragraphs()
        .filter(|(path, paragraph)| line_count(&before, path) >= 2 && has_no_controls(paragraph))
        // 세 글자 뒤. 그 자리가 이모지의 가운데면 한 칸 앞이다.
        .map(|(path, paragraph)| {
            (
                path,
                if paragraph.is_boundary(3) {
                    3
                } else {
                    2.min(paragraph.len())
                },
            )
        })
        .collect();
    let (mut tested, mut lines_same, mut pages_changed) = (0, 0, 0);
    let mut insert_ms = vec![];
    for (path, inside) in candidates.iter().step_by((candidates.len() / 25).max(1)) {
        for offset in [0, *inside] {
            // 안에 글을 품지 않은 본문 문단이라 고치는 동안 주소가 바뀌지 않는다.
            let start = Address::of(session.document(), path);
            let at = |offset| {
                let mut at = start.clone();
                at.offset = Some(offset);
                at
            };
            let start = Instant::now();
            let inserted = session.run("text.insert", json!({ "at": at(offset), "text": "가" }));
            session.pages();
            insert_ms.push(milliseconds(start));
            inserted.map_err(|error| error.to_string())?;
            let removed = session.run("text.delete", json!({ "from": at(offset), "to": at(offset + 1) }));
            removed.map_err(|error| error.to_string())?;
            tested += 1;
            lines_same += usize::from(places(session.pages()) == before);
            pages_changed += usize::from(session.pages().iter().len() != pages);
        }
    }
    let save = save(&mut session).unwrap_or_else(|error| json!({ "error": error }));
    Ok(
        json!({ "tested": tested, "lines_same": lines_same, "pages_changed": pages_changed, "insert_ms": insert_ms, "save": save }),
    )
}

fn save(session: &mut Session) -> Result<Value, String> {
    let (bytes, report) = session.to_bytes().map_err(|error| error.to_string())?;
    let fonts = Fonts::installed().map_err(|error| error.to_string())?;
    let mut again = Session::from_bytes(&bytes, fonts).map_err(|error| format!("다시 열지 못함: {error}"))?;
    Ok(json!({
        "pages_before": session.pages().iter().len(),
        "pages_after": again.pages().iter().len(),
        // 변경 추적 문서를 고치면 따로 둔 옛 본문을 빼고 그렇게 말한다. 말없이 달라진 것만 센다.
        "content_same": report.lost.iter().all(|own| own == "변경 추적에서 지운 글의 기록") && census(session) == census(&again)
    }))
}

type Place = (usize, ParagraphPath, usize, i32);

/// 줄마다의 (쪽, 문단, 시작 자리, 세로 위치)
fn places(pages: &Pages) -> Vec<Place> {
    let of_page = |(number, page): (usize, &Arc<Page>)| -> Vec<Place> {
        page.lines()
            .iter()
            .map(|l| (number, l.path.clone(), l.line.start, l.line.top.0))
            .collect()
    };
    pages.iter().enumerate().flat_map(of_page).collect()
}

fn line_count(places: &[Place], path: &ParagraphPath) -> usize {
    // 줄은 문서 순서로 놓여 있다.
    let start = places.partition_point(|(_, other, _, _)| other < path);
    places[start..]
        .iter()
        .take_while(|(_, other, _, _)| other == path)
        .count()
}

fn has_no_controls(paragraph: &Paragraph) -> bool {
    !paragraph
        .inlines()
        .iter()
        .any(|inline| matches!(inline, Inline::Control(_)))
}

fn census(session: &Session) -> Vec<(usize, usize)> {
    session
        .document()
        .paragraphs()
        .map(|(_, p)| (p.len(), p.inlines().len()))
        .collect()
}
