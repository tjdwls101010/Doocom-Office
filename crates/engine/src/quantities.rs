//! 글 속의 숫자들. AI가 문장을 다듬으며 원래 있던 숫자를 바꾸었는지 센다. 계산하는 것은 `figures`가 한다.

use crate::differ::common;

/// 숫자 바로 뒤에 붙어 뜻을 정하는 글자들. "120억"과 "12억", "3월"과 "3일"은 다른 숫자다.
const UNITS: &str =
    "조억만천백십원%％‰명개건년월일시분초회쪽장조항호절권부세대종위점배도층동번차학㎡㎢㎞㎝㎜㎏㎎ℓ㎾℃$€£¥";
/// 단위는 이만큼까지만 본다. "1,200만 원"의 "만", "3시간"의 "시".
const LONGEST: usize = 2;

/// 글에 나오는 차례대로의 숫자들. 쉼표와 소수점, 앞의 △과 -, 뒤의 단위까지다.
pub(crate) fn quantities(text: &str) -> Vec<String> {
    let own: Vec<char> = text.chars().collect();
    let digit = |at: usize| own.get(at).is_some_and(char::is_ascii_digit);
    let (mut at, mut out) = (0, vec![]);
    while at < own.len() {
        if !digit(at) {
            at += 1;
            continue;
        }
        // 날짜의 이음표("12-25")가 아니라 음수의 표시일 때만 앞에 붙인다.
        let signed = at.checked_sub(1).is_some_and(|sign| {
            matches!(own[sign], '△' | '▲' | '-' | '−')
                && !sign.checked_sub(1).is_some_and(|before| own[before].is_alphanumeric())
        });
        let start = at - usize::from(signed);
        while digit(at) || matches!(own.get(at), Some(',' | '.')) && digit(at + 1) {
            at += 1;
        }
        let units = own[at..]
            .iter()
            .take(LONGEST)
            .take_while(|own| UNITS.contains(**own))
            .count();
        out.push(own[start..at + units].iter().collect());
        at += units;
    }
    out
}

/// 앞의 글에 있던 숫자 가운데 달라진 것과, 그 자리에 온 것. 없어졌으면 `None`이다. 새로 쓴 숫자는 들지 않는다.
pub(crate) fn changed(before: &str, after: &str) -> Vec<(String, Option<String>)> {
    let (old, new) = (quantities(before), quantities(after));
    let (mut a, mut b, mut out) = (0, 0, vec![]);
    let pairs = common(&old, &new, |a, b| a == b);
    for (next_a, next_b) in pairs.into_iter().chain([(old.len(), new.len())]) {
        let mut replaced = new[b..next_b].iter();
        out.extend(old[a..next_a].iter().map(|own| (own.clone(), replaced.next().cloned())));
        (a, b) = (next_a + 1, next_b + 1);
    }
    // 자리만 바뀐 숫자는 달라진 것이 아니다.
    let count = |all: &[String], own: &String| all.iter().filter(|other| *other == own).count();
    out.retain(|(own, _)| count(&new, own) < count(&old, own));
    out
}
