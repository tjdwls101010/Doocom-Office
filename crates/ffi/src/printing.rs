//! 인쇄하거나 그림으로 내보낼 쪽들. 화면의 쪽(`doocom_page_count`, `doocom_draw_page`)과 줄과 쪽수가 다를 수 있어 섞어 쓰지 않는다.

use crate::{
    boundary::{error_text, guard, take},
    session::DoocomSession,
    view::{DoocomRect, size_of},
};
use doocom_engine::Printed;
use doocom_paint::Painter;
use objc2_core_graphics::CGContext;
use std::{ffi::c_char, path::Path};

/// 인쇄할 쪽들. PDF로 내보낸 것과 같은 쪽이고, 채우지 않은 누름틀의 안내문처럼 화면에만 보이는 것이 없다. 떼어 낸 뒤에 문서를 고치거나 세션을 닫아도 그대로다. 한 번에 한 스레드만 쓴다. `doocom_printed_free`로 돌려준다.
pub struct DoocomPrinted {
    printed: Printed,
    painter: Painter,
}

/// 지금 문서를 인쇄할 쪽들을 떼어 낸다. 세션의 스레드에서 부른다. 조합 중인 글자는 확정된다. 내부 오류가 나면 null이다. 받은 것은 `doocom_printed_free`로 돌려준다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_printed(session: &mut DoocomSession) -> *mut DoocomPrinted {
    guard(std::ptr::null_mut(), || {
        let printed = session.session.printed();
        let painter = Painter::new(session.session.fonts());
        Box::into_raw(Box::new(DoocomPrinted { printed, painter }))
    })
}

/// 세션보다 먼저 돌려주든 나중에 돌려주든 된다. 다른 스레드가 쓰고 있지 않을 때 부른다.
///
/// # Safety
/// `printed`는 `doocom_printed`가 준 것이거나 null이어야 하고, 이 뒤로 쓰면 안 된다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_printed_free(printed: *mut DoocomPrinted) {
    if !printed.is_null() {
        // SAFETY: `doocom_printed`가 `Box::into_raw`로 내보낸 포인터다.
        drop(unsafe { Box::from_raw(printed) });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn doocom_printed_count(printed: &DoocomPrinted) -> usize {
    guard(0, || printed.printed.pages().iter().len())
}

/// 쪽(0부터)의 크기. 없는 쪽이면 모두 0이다.
#[unsafe(no_mangle)]
pub extern "C" fn doocom_printed_size(printed: &DoocomPrinted, page: usize) -> DoocomRect {
    guard(DoocomRect::default(), || size_of(printed.printed.pages(), page))
}

/// 쪽(0부터)의 내용을 그린다. 그림판의 약속은 `doocom_draw_page`와 같다.
///
/// # Safety
/// `context`는 살아 있는 `CGContextRef`여야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_printed_draw(
    printed: &mut DoocomPrinted,
    page: usize,
    context: *const std::ffi::c_void,
) {
    // SAFETY: 부르는 쪽의 약속이다. null이면 아무것도 그리지 않는다.
    let Some(context) = (unsafe { context.cast::<CGContext>().as_ref() }) else {
        return;
    };
    guard((), || {
        let DoocomPrinted { printed, painter } = printed;
        if let Some(page) = printed.pages().iter().nth(page) {
            painter.draw(context, page, printed);
        }
    });
}

/// 쪽 하나(0부터)를 PNG로 `path`에 내보낸다. `dpi`는 1인치의 점 수다. 있던 파일은 덮는다. 성공이면 null, 실패면 이유
///
/// # Safety
/// `path`는 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_printed_png(
    printed: &mut DoocomPrinted,
    page: usize,
    dpi: f64,
    path: *const c_char,
) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let path = unsafe { take(path) };
    error_text(guard(Err("내부 오류가 발생했다".into()), || {
        let path = path?.ok_or("내보낼 곳을 말하지 않았다")?;
        let DoocomPrinted { printed, painter } = printed;
        let result = printed.render_page(painter, page + 1, dpi, Path::new(path), true);
        result.map_err(|error| error.to_string())
    }))
}

/// 진행을 받는 함수: 그린 수, 모든 수, 부를 때 준 `user`. 거짓을 주면 그만둔다. PDF를 만드는 스레드에서 불린다.
pub type DoocomProgress = extern "C" fn(usize, usize, *mut std::ffi::c_void) -> bool;

/// 모든 쪽을 PDF 하나로 `path`에 내보낸다. 있던 파일은 덮는다. 성공이면 null, 실패하거나 그만두었으면 이유. 그만두면 파일을 만들지 않는다.
///
/// # Safety
/// `path`는 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_printed_pdf(
    printed: &mut DoocomPrinted,
    path: *const c_char,
    progress: DoocomProgress,
    user: *mut std::ffi::c_void,
) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let path = unsafe { take(path) };
    error_text(guard(Err("내부 오류가 발생했다".into()), || {
        let path = path?.ok_or("내보낼 곳을 말하지 않았다")?;
        let DoocomPrinted { printed, painter } = printed;
        let result = printed.export_pdf(painter, Path::new(path), true, |done, count| {
            progress(done, count, user)
        });
        result.map_err(|error| error.to_string())
    }))
}
