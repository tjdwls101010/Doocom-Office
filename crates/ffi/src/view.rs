use crate::{
    boundary::{give, guard},
    session::DoocomSession,
};
use doocom_engine::{CellRange, ObjectAddress, Selected, Session};
use doocom_model::position::Position;
use objc2_core_graphics::CGContext;
use std::{ffi::c_char, ops::Range};

/// HWPUNIT에서 포인트로
pub(crate) const POINTS: f64 = 0.01;

/// 쪽의 왼쪽 위에서 잰 네모(포인트)
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct DoocomRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct DoocomPlace {
    /// 0부터 센 쪽
    pub page: usize,
    pub rect: DoocomRect,
}

/// 문단 안의 범위(UTF-16 단위)
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct DoocomRange {
    pub start: usize,
    pub end: usize,
}

#[unsafe(no_mangle)]
pub extern "C" fn doocom_page_count(session: &mut DoocomSession) -> usize {
    guard(0, || session.session.pages().iter().len())
}

/// 쪽의 크기. 없는 쪽이면 모두 0이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_page_size(session: &mut DoocomSession, page: usize) -> DoocomRect {
    guard(DoocomRect::default(), || size_of(session.session.pages(), page))
}

pub(crate) fn size_of(pages: &doocom_layout::Pages, page: usize) -> DoocomRect {
    let setup = pages.iter().nth(page).map(|page| *page.setup());
    let size = |setup: doocom_model::document::PageSetup| DoocomRect {
        width: f64::from(setup.width.0) * POINTS,
        height: f64::from(setup.height.0) * POINTS,
        ..DoocomRect::default()
    };
    setup.map(size).unwrap_or_default()
}

/// 화면에 보일 쪽의 내용을 그린다. 인쇄에는 `doocom_printed`를 쓴다. 그림판의 원점은 쪽의 왼쪽 위여야 하고 y는 아래로, 단위는 포인트여야 한다.
///
/// # Safety
/// `context`는 살아 있는 `CGContextRef`여야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_draw_page(session: &mut DoocomSession, page: usize, context: *const std::ffi::c_void) {
    // SAFETY: 부르는 쪽의 약속이다. null이면 아무것도 그리지 않는다.
    let Some(context) = (unsafe { context.cast::<CGContext>().as_ref() }) else {
        return;
    };
    guard((), || {
        let page = session.session.pages().iter().nth(page).cloned();
        if let Some(page) = page {
            session.painter.draw(context, &page, &session.session);
        }
    });
}

/// 머리말·꼬리말·바탕쪽을 고치는 중이면, 그 글만 `page`쪽의 제자리에 그린다. 옅게 한 본문 위에 다시 그리는 것이다. 그런 글이 없으면 아무것도 그리지 않는다.
///
/// # Safety
/// `context`는 살아 있는 `CGContextRef`여야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_draw_repeated(
    session: &mut DoocomSession,
    page: usize,
    context: *const std::ffi::c_void,
) {
    // SAFETY: 부르는 쪽의 약속이다. null이면 아무것도 그리지 않는다.
    let Some(context) = (unsafe { context.cast::<CGContext>().as_ref() }) else {
        return;
    };
    guard((), || {
        if let Some(page) = session.session.repeated_page(page) {
            session.painter.draw(context, &page, &session.session);
        }
    });
}

/// 커서를 그릴 자리. 조합 중이면 조합 중인 글자의 뒤다. 폭은 0이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_caret(session: &mut DoocomSession) -> DoocomPlace {
    guard(DoocomPlace::default(), || {
        let place = |caret: doocom_layout::Caret| DoocomPlace {
            page: caret.page,
            rect: DoocomRect {
                x: caret.x * POINTS,
                y: caret.top * POINTS,
                width: 0.0,
                height: caret.height * POINTS,
            },
        };
        session.session.caret_place().map(place).unwrap_or_default()
    })
}

/// 고른 글이나 칸이 있는가. 고른 개체는 세지 않는다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_has_selection(session: &DoocomSession) -> bool {
    let session = &session.session;
    matches!(session.selected(), Selected::Cells { .. }) || session.selection().is_some()
}

/// `first_page`부터 `page_count`쪽에서, 고른 글이나 칸(`composing`이면 조합 중인 글자)을 덮는 네모들을 `out`에 `capacity`개까지 쓰고, 모두 몇 개인지 준다.
///
/// # Safety
/// `out`은 `capacity`개를 쓸 수 있는 자리여야 한다. `capacity`가 0이면 null이어도 된다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_selection_rects(
    session: &mut DoocomSession,
    composing: bool,
    first_page: usize,
    page_count: usize,
    out: *mut DoocomPlace,
    capacity: usize,
) -> usize {
    let places = guard(vec![], || {
        let session = &mut session.session;
        let pages = first_page..first_page.saturating_add(page_count);
        if let (false, Selected::Cells { table, cells, .. }) = (composing, session.selected()) {
            return cell_areas(session, &table, cells, pages);
        }
        let range = if composing {
            let length = session.composing().map_or(0, |text| text.encode_utf16().count());
            let start = session.caret().clone();
            let mut end = start.clone();
            end.offset += length;
            (length > 0).then_some(start..end)
        } else {
            session.selection()
        };
        let Some(range) = range else { return vec![] };
        let areas = session.active_pages().areas_on(&range, pages.clone());
        let place = |area: &doocom_layout::Area| DoocomPlace {
            page: area.page,
            rect: DoocomRect {
                x: area.x * POINTS,
                y: area.top * POINTS,
                width: area.width * POINTS,
                height: area.height * POINTS,
            },
        };
        let mut out: Vec<_> = areas.iter().map(place).collect();
        if !composing {
            out.extend(floating_areas(session, &range, pages));
        }
        out
    });
    for (index, place) in places.iter().take(capacity).enumerate() {
        // SAFETY: `capacity`개까지 쓸 수 있다는 것이 부르는 쪽의 약속이다.
        unsafe { out.add(index).write(*place) };
    }
    places.len()
}

/// 고른 글 사이에 놓인, 글자처럼 취급하지 않는 개체의 네모. 줄에는 자리가 없어 따로 보이지 않으면 모르고 함께 지운다.
fn floating_areas(session: &mut Session, range: &Range<Position>, pages: Range<usize>) -> Vec<DoocomPlace> {
    let mut out = vec![];
    for (page, own) in session
        .active_pages()
        .iter()
        .enumerate()
        .take(pages.end)
        .skip(pages.start)
    {
        let floats = |own: &&doocom_layout::PageObject| {
            range.contains(&own.owner) && own.control.frame.as_ref().is_some_and(|frame| !frame.as_character)
        };
        out.extend(own.objects().iter().filter(floats).map(|own| DoocomPlace {
            page,
            rect: rect_of(own.area),
        }));
    }
    out
}

fn rect_of(area: doocom_layout::Frame) -> DoocomRect {
    let points = |own: i32| f64::from(own) * POINTS;
    DoocomRect {
        x: points(area.left.0),
        y: points(area.top.0),
        width: points(area.width.0),
        height: points(area.height.0),
    }
}

/// 고른 칸들의 네모. 쪽에서 나뉜 표면 쪽마다의 조각이다.
fn cell_areas(session: &mut Session, table: &ObjectAddress, cells: CellRange, pages: Range<usize>) -> Vec<DoocomPlace> {
    let Ok(owner) = table.resolve(session.document()) else {
        return vec![];
    };
    let mut out = vec![];
    for (page, own) in session
        .active_pages()
        .iter()
        .enumerate()
        .take(pages.end)
        .skip(pages.start)
    {
        for object in own.objects().iter().filter(|own| own.owner == owner) {
            let Some(table) = object.control.table.as_deref() else {
                continue;
            };
            for (cell, area) in &object.cells {
                let chosen = table.cells.get(*cell);
                let chosen = chosen.is_some_and(|own| cells.holds(own.row.into(), own.column.into()));
                if chosen {
                    out.push(DoocomPlace {
                        page,
                        rect: rect_of(*area),
                    });
                }
            }
        }
    }
    out
}

/// 커서가 있는 문단의 글. 컨트롤은 U+FFFC 한 글자라 자리가 어긋나지 않는다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_paragraph_text(session: &mut DoocomSession) -> *mut c_char {
    give(guard(String::new(), || {
        let path = session.session.caret().path.clone();
        let paragraph = session.session.document().paragraph(&path);
        paragraph
            .map(|paragraph| String::from_utf16_lossy(paragraph.units()))
            .unwrap_or_default()
    }))
}

/// 커서가 있는 문단의 글에서 낱말을 찾을 때 쓰는 꼴. 자리는 그대로고, 보이지 않는 것(책갈피, 형광펜의 끝, 감춘 글)만 낱말을 끊지 않는 U+2060이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_paragraph_words(session: &mut DoocomSession) -> *mut c_char {
    give(guard(String::new(), || {
        String::from_utf16_lossy(&session.session.words_at_caret())
    }))
}

/// 커서가 있는 문단에서 커서의 자리(UTF-16 단위). 고른 것이 있으면 그 두 끝 가운데 움직이는 쪽이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_caret_offset(session: &DoocomSession) -> usize {
    guard(0, || session.session.caret().offset)
}

/// 커서가 있는 문단에서 고른 범위. 선택이 다른 문단까지 이어지면 이 문단 안의 부분만이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_paragraph_selection(session: &mut DoocomSession) -> DoocomRange {
    guard(DoocomRange::default(), || {
        let session = &session.session;
        let caret = session.caret();
        let Some(selection) = session.selection() else {
            return DoocomRange {
                start: caret.offset,
                end: caret.offset,
            };
        };
        let length = session
            .document()
            .paragraph(&caret.path)
            .map_or(0, |paragraph| paragraph.len());
        DoocomRange {
            start: if selection.start.path == caret.path {
                selection.start.offset
            } else {
                0
            },
            end: if selection.end.path == caret.path {
                selection.end.offset
            } else {
                length
            },
        }
    })
}
