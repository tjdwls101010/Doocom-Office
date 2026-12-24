use crate::{
    boundary::{give, guard},
    session::DoocomSession,
};
use objc2_core_graphics::CGContext;
use std::ffi::c_char;

/// HWPUNIT에서 포인트로
const POINTS: f64 = 0.01;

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
    guard(DoocomRect::default(), || {
        let setup = session.session.pages().iter().nth(page).map(|page| *page.setup());
        let size = |setup: doocom_model::document::PageSetup| DoocomRect {
            width: f64::from(setup.width.0) * POINTS,
            height: f64::from(setup.height.0) * POINTS,
            ..DoocomRect::default()
        };
        setup.map(size).unwrap_or_default()
    })
}

/// 쪽의 내용을 그린다. 그림판의 원점은 쪽의 왼쪽 위여야 하고 y는 아래로, 단위는 포인트여야 한다.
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
        if let Some(page) = session.session.pages().iter().nth(page).cloned() {
            session.painter.draw(context, &page);
        }
    });
}

/// 커서를 그릴 자리. 조합 중이면 조합 중인 글자의 뒤다. 폭은 0이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_caret(session: &mut DoocomSession) -> DoocomPlace {
    guard(DoocomPlace::default(), || {
        let mut at = session.session.caret().clone();
        at.offset += session
            .session
            .composing()
            .map_or(0, |text| text.encode_utf16().count());
        let caret = session.session.pages().caret(&at);
        let place = |caret: doocom_layout::Caret| DoocomPlace {
            page: caret.page,
            rect: DoocomRect {
                x: caret.x * POINTS,
                y: caret.top * POINTS,
                width: 0.0,
                height: caret.height * POINTS,
            },
        };
        caret.map(place).unwrap_or_default()
    })
}

/// 선택(`composing`이면 조합 중인 글자)을 덮는 네모들을 `out`에 `capacity`개까지 쓰고, 모두 몇 개인지 준다.
///
/// # Safety
/// `out`은 `capacity`개를 쓸 수 있는 자리여야 한다. `capacity`가 0이면 null이어도 된다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_selection_rects(
    session: &mut DoocomSession,
    composing: bool,
    out: *mut DoocomPlace,
    capacity: usize,
) -> usize {
    let places = guard(vec![], || {
        let session = &mut session.session;
        let range = if composing {
            let length = session.composing().map_or(0, |text| text.encode_utf16().count());
            let start = session.caret().clone();
            let mut end = start.clone();
            end.offset += length;
            (length > 0).then_some(start..end)
        } else {
            session.selection()
        };
        let areas = range.map(|range| session.pages().areas(&range)).unwrap_or_default();
        let place = |area: &doocom_layout::Area| DoocomPlace {
            page: area.page,
            rect: DoocomRect {
                x: area.x * POINTS,
                y: area.top * POINTS,
                width: area.width * POINTS,
                height: area.height * POINTS,
            },
        };
        areas.iter().map(place).collect::<Vec<_>>()
    });
    for (index, place) in places.iter().take(capacity).enumerate() {
        // SAFETY: `capacity`개까지 쓸 수 있다는 것이 부르는 쪽의 약속이다.
        unsafe { out.add(index).write(*place) };
    }
    places.len()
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
