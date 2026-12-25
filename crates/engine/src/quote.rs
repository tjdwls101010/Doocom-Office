//! 오류 문장에 끼우는 남의 글(이름, 찾는 말, 경로)

use std::fmt::Display;

/// 백틱 안에 그대로 둔다. 안에 백틱이 있으면 CommonMark의 코드 조각처럼 더 긴 울타리를 두르고, 끝이 백틱이면 한 칸 띄운다.
///
/// 화면은 백틱 안을 건드리지 않고 나머지만 화면의 말로 바꾸므로, 우리가 쓴 글이 아닌 것은 모두 이것으로 끼운다.
pub(crate) fn quoted(text: impl Display) -> String {
    let text = text.to_string();
    let longest = text.split(|own| own != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest + 1);
    let space = if text.starts_with('`') || text.ends_with('`') {
        " "
    } else {
        ""
    };
    format!("{fence}{space}{text}{space}{fence}")
}

/// 있는 이름들을 알려 줄 때
pub(crate) fn quoted_all<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    names.into_iter().map(quoted).collect::<Vec<_>>().join(", ")
}
