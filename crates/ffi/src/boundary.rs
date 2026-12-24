//! C와 Rust 사이에서 값을 안전하게 옮긴다.

use std::{
    ffi::{CStr, CString, c_char},
    panic::{AssertUnwindSafe, catch_unwind},
};

/// 패닉이 C 쪽으로 넘어가면 앱이 통째로 죽는다. 여기서 막고 `fallback`을 준다.
pub fn guard<T>(fallback: T, work: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(fallback)
}

/// 부르는 쪽이 `doocom_string_free`로 돌려줘야 하는 문자열
pub fn give(text: String) -> *mut c_char {
    // 문서의 글에 0이 들어 있으면 거기서 잘리지 않게 뺀다.
    CString::new(text.replace('\0', "")).map_or(std::ptr::null_mut(), CString::into_raw)
}

/// null이면 `None`, UTF-8이 아니면 이유. 깨진 글을 null로 보면 "연 파일에 저장"처럼 다른 뜻이 된다.
///
/// # Safety
/// `text`는 null이거나 0으로 끝나는 문자열을 가리켜야 하고, 돌려준 값을 쓰는 동안 살아 있어야 한다.
pub unsafe fn take<'a>(text: *const c_char) -> Result<Option<&'a str>, String> {
    if text.is_null() {
        return Ok(None);
    }
    // SAFETY: 부르는 쪽이 0으로 끝나는 문자열임을 보장한다.
    let text = unsafe { CStr::from_ptr(text) }.to_str();
    text.map(Some).map_err(|_| "앱이 넘긴 글이 UTF-8이 아니다".into())
}

/// 성공이면 null, 실패면 사용자에게 보여 줄 이유
pub fn error_text(result: Result<(), String>) -> *mut c_char {
    result.err().map_or(std::ptr::null_mut(), give)
}
