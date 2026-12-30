//! 글 속의 숫자들. AI가 문장을 다듬으며 원래 있던 숫자를 바꾸었는지 센다. 계산하는 것은 `figures`가 한다.

use crate::differ::common;
use std::ops::Range;

/// 숫자 뒤에 붙어 뜻을 정하는 말. 긴 것부터 맞춘다. "120억"과 "12억", "3시간"과 "3시"는 다른 숫자다. 여기 없는 말은 조사일 수 있어 숫자에 넣지 않는다("20명이", "20명은").
const UNITS: [&str; 70] = [
    "퍼센트",
    "개소",
    "개월",
    "개년",
    "시간",
    "분기",
    "학년",
    "학기",
    "차례",
    "명분",
    "인분",
    "달러",
    "세대",
    "가구",
    "제곱",
    "조",
    "억",
    "만",
    "천",
    "백",
    "십",
    "원",
    "명",
    "인",
    "개",
    "건",
    "년",
    "월",
    "일",
    "시",
    "분",
    "초",
    "회",
    "쪽",
    "장",
    "조",
    "항",
    "호",
    "절",
    "권",
    "부",
    "대",
    "세",
    "종",
    "위",
    "점",
    "배",
    "도",
    "층",
    "동",
    "번",
    "차",
    "주",
    "할",
    "푼",
    "평",
    "%p",
    "%",
    "％",
    "‰",
    "㎡",
    "㎢",
    "㎞",
    "㎝",
    "㎜",
    "㎏",
    "㎎",
    "㎾",
    "℃",
    "ℓ",
];
/// 뒤에 다른 단위가 이어질 수 있는 큰 수의 말
const LARGE: [&str; 6] = ["조", "억", "만", "천", "백", "십"];
/// 앞에 붙는 돈의 표시
const MONEY: &str = "$€£¥￦₩";
/// 띄어 쓴 영문은 이것만 단위로 본다. 나머지는 다른 낱말일 때가 많다("3 KTX").
const SPACED_LETTERS: [&str; 16] = [
    "km", "m", "cm", "mm", "kg", "g", "mg", "t", "ha", "L", "ml", "kW", "MW", "GB", "MB", "TB",
];
/// 단위 뒤에 올 수 있는 조사의 첫 글자. 띄어 쓴 말이 이것이나 글의 끝으로 이어지면 단위이고("5 명이"), 아니면 다른 낱말의 처음이다("3 시작").
const PARTICLES: &str = "은는이가을를의에도만과와로으까부씩당쯤입임";
/// 숫자 앞의 말에서 떼고 견줄 조사. "서울 30건"과 "서울은 30건"은 같은 것의 수다.
const JOSA: [&str; 14] = [
    "에서", "까지", "부터", "에는", "은", "는", "이", "가", "을", "를", "의", "에", "도", "와",
];
/// 숫자 뒤에 오는 영문 단위는 이만큼까지만 단위로 본다. "3GPP"는 이름이다.
const LETTERS: usize = 3;
/// 견줄 숫자가 이보다 많으면 차례를 보지 않고 수만 센다. 걸리는 시간이 두 수의 곱이다.
const MOST: usize = 2_000;

/// 글에 나오는 숫자 하나
#[derive(Clone, Debug, PartialEq, Eq)]
struct Quantity {
    /// 부호, 돈의 표시, 단위까지. 빈칸은 없애고 전각 숫자는 반각으로 적는다.
    text: String,
    /// 바로 앞의 말. 같은 말에 붙은 숫자인지 가리는 데 쓴다.
    before: String,
    /// 글에서의 자리(글자의 순번)
    at: Range<usize>,
}

/// 글에 나오는 숫자들의 자리. 부호와 단위까지다("3억 원").
pub(crate) fn places(text: &[u16]) -> Vec<Range<usize>> {
    let (mut own, mut starts, mut at) = (String::new(), vec![], 0);
    for unit in char::decode_utf16(text.iter().copied()) {
        let unit = unit.unwrap_or(char::REPLACEMENT_CHARACTER);
        own.push(unit);
        starts.push(at);
        at += unit.len_utf16();
    }
    starts.push(at);
    let all = quantities(&own).into_iter();
    all.map(|own| starts[own.at.start]..starts[own.at.end]).collect()
}

fn quantities(text: &str) -> Vec<Quantity> {
    // 전각 숫자와 부호를 반각으로
    let own = text.chars().map(|own| match own {
        '０'..='９' | '，' | '．' => char::from_u32(own as u32 - 0xFEE0).unwrap_or(own),
        own => own,
    });
    let own: Vec<char> = own.collect();
    let digit = |at: usize| own.get(at).is_some_and(char::is_ascii_digit);
    // 쉼표는 뒤에 숫자가 셋일 때만 자리를 나누는 것이다. "1,3,5"는 숫자 셋이라, "1, 3, 5"로 띄어 써도 바뀐 것이 없다.
    let joins = |at: usize| match own.get(at) {
        Some(',') => (1..=3).all(|next| digit(at + next)) && !digit(at + 4),
        Some('.') => digit(at + 1),
        _ => false,
    };
    let (mut at, mut out) = (0, vec![]);
    while at < own.len() {
        if !digit(at) {
            at += 1;
            continue;
        }
        let mut start = at;
        start -= usize::from(start > 0 && MONEY.contains(own[start - 1]));
        // 날짜의 이음표("12-25")와 이름("A-1")이 아니라 음수의 표시일 때만 앞에 붙인다.
        let is_sign = |sign: usize| match own[sign] {
            '△' | '▲' | '−' => true,
            '-' => !sign
                .checked_sub(1)
                .is_some_and(|before| own[before].is_ascii_alphanumeric()),
            _ => false,
        };
        start -= usize::from(start > 0 && is_sign(start - 1));
        while digit(at) || joins(at) {
            at += 1;
        }
        let mut told: String = own[start..at].iter().collect();
        // "10여만 명"의 '여'
        if own.get(at) == Some(&'여') && unit(&own, at + 1, None).is_some_and(|(unit, _)| rank(&unit).is_some()) {
            told.push('여');
            at += 1;
        }
        let mut large: Option<usize> = None;
        // "120 억 원"처럼 띄어 쓴 단위도 있다.
        while let Some((unit, next)) = unit(&own, at, large) {
            told += &unit;
            at = next;
            // 단위가 이어지는 것은 큰 수 뒤("120만 원", "3억 명")뿐이다. 다른 단위 뒤의 말은 조사다("3일만에", "5명도").
            large = rank(&unit);
            let Some(scale) = large else { break };
            // "3만 5천 명"은 한 숫자다. "3억 4억"은 둘이다.
            let from = at + usize::from(own.get(at) == Some(&' '));
            let to = (from..own.len())
                .find(|at| !digit(*at) && !(*at > from && joins(*at)))
                .unwrap_or(own.len());
            let is_smaller = self::unit(&own, to, None)
                .and_then(|(unit, _)| rank(&unit))
                .is_none_or(|own| own > scale);
            if to > from && is_smaller {
                told.extend(&own[from..to]);
                at = to;
            }
        }
        let word = own[..start].iter().rev().skip_while(|own| !own.is_alphanumeric());
        let word: Vec<char> = word.take_while(|own| own.is_alphanumeric()).copied().collect();
        let before = word.into_iter().rev().collect();
        out.push(Quantity {
            text: told,
            before,
            at: start..at,
        });
    }
    out
}

/// 큰 수의 말이면 그 차례. 클수록 작은 수다.
fn rank(unit: &str) -> Option<usize> {
    LARGE.iter().position(|own| *own == unit)
}

/// `at`에서 시작하는 단위와 그 뒤의 자리. `large`는 바로 앞이 큰 수의 말이면 그 차례다.
fn unit(own: &[char], at: usize, large: Option<usize>) -> Option<(String, usize)> {
    let spaced = own.get(at) == Some(&' ');
    let from = at + usize::from(spaced);
    let rest: String = own[from.min(own.len())..].iter().take(4).collect();
    // 띄어 쓴 말은 그것으로 낱말이 끝나거나, 큰 수의 말 뒤에 다른 단위가 이어질 때만 단위다("3 시작", "3 조직").
    let ends = |unit: &str| {
        let next = own.get(from + unit.chars().count());
        let after = &rest[unit.len()..];
        next.is_none_or(|own| !own.is_alphanumeric() || PARTICLES.contains(*own))
            || rank(unit).is_some() && UNITS.iter().any(|own| after.starts_with(own))
    };
    let known = UNITS
        .iter()
        .filter(|unit| rest.starts_with(**unit) && !(**unit == "부" && rest.starts_with("부터")))
        // "100만도"의 '도'는 조사다. 큰 수의 말 뒤에 온도나 각도는 오지 않는다.
        .filter(|unit| !(large.is_some() && **unit == "도"))
        .filter(|unit| !spaced || ends(unit))
        .max_by_key(|unit| unit.chars().count());
    if let Some(unit) = known {
        return Some(((*unit).to_owned(), from + unit.chars().count()));
    }
    let letters: Vec<char> = own
        .get(from..)?
        .iter()
        .take_while(|own| own.is_ascii_alphabetic())
        .copied()
        .collect();
    let count = letters.len();
    let letters: String = letters.into_iter().collect();
    let is_unit = if spaced {
        SPACED_LETTERS.contains(&&letters[..])
    } else {
        (1..=LETTERS).contains(&count)
    };
    is_unit.then(|| (letters, from + count))
}

/// 숫자 앞의 말에서 조사를 뗀 것. 한 글자만 남으면 떼지 않는다.
fn label(word: &str) -> &str {
    let bare = JOSA.iter().find_map(|own| word.strip_suffix(own));
    bare.filter(|own| own.chars().count() > 1).unwrap_or(word)
}

/// 앞의 글에 있던 숫자 가운데 달라진 것과, 그 자리에 온 것. 없어졌으면 `None`이다. 새로 쓴 숫자는 들지 않는다.
pub(crate) fn changed(before: &str, after: &str) -> Vec<(String, Option<String>)> {
    let (old, new) = (quantities(before), quantities(after));
    let count = |all: &[Quantity], own: &Quantity| all.iter().filter(|other| other.text == own.text).count();
    let same = |a: &Quantity, b: &Quantity| a.text == b.text;
    let head = old.iter().zip(&new).take_while(|(a, b)| same(a, b)).count();
    let rest = old.len().min(new.len()) - head;
    let tail = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take(rest)
        .take_while(|(a, b)| same(a, b))
        .count();
    let (a, b) = (&old[head..old.len() - tail], &new[head..new.len() - tail]);
    if a.len() > MOST || b.len() > MOST {
        return lost(before, after).into_iter().map(|own| (own, None)).collect();
    }
    let (mut i, mut j, mut out) = (0, 0, vec![]);
    for (next_i, next_j) in common(a, b, same).into_iter().chain([(a.len(), b.len())]) {
        let mut replaced = b[j..next_j].iter();
        for own in &a[i..next_i] {
            let there = replaced.next();
            if count(&new, own) < count(&old, own) {
                out.push((own.text.clone(), there.map(|own| own.text.clone())));
            }
        }
        (i, j) = (next_i + 1, next_j + 1);
    }
    // 같은 말에 붙은 숫자가 하나씩인데 값이 다르면 바뀐 것이다. 두 값을 서로 바꾸면 모두의 수는 그대로다.
    let labeled = |all: &[Quantity], label: &str| -> Option<Quantity> {
        let mut found = all
            .iter()
            // 늘어놓은 수("1,3,5")에서는 앞의 수가 앞말로 잡힌다. 그것은 이름이 아니다.
            .filter(|other| label.contains(char::is_alphabetic) && self::label(&other.before) == label);
        found.next().filter(|_| found.next().is_none()).cloned()
    };
    // 값들의 차례가 그대로여도 이름이 자리를 바꿨을 수 있다("서울 30건, 부산 40건"과 "부산은 30건, 서울은 40건"). 온 글에서 본다.
    let (a, b) = if old.len() > MOST || new.len() > MOST {
        (a, b)
    } else {
        (&old[..], &new[..])
    };
    for own in a.iter().filter(|own| count(&new, own) >= count(&old, own)) {
        let name = label(&own.before);
        let now = labeled(a, name).and(labeled(b, name));
        out.extend(
            now.filter(|now| now.text != own.text)
                .map(|now| (own.text.clone(), Some(now.text))),
        );
    }
    out
}

/// 앞의 글에 있던 숫자 가운데 뒤의 글 어디에도 없는 것. 두 번 있던 것이 한 번 남았으면 하나가 든다.
pub(crate) fn lost(before: &str, after: &str) -> Vec<String> {
    let mut left = std::collections::HashMap::new();
    for own in quantities(after) {
        *left.entry(own.text).or_insert(0usize) += 1;
    }
    let own = quantities(before)
        .into_iter()
        .filter(|own| match left.get_mut(&own.text) {
            Some(count) if *count > 0 => {
                *count -= 1;
                false
            }
            _ => true,
        });
    own.map(|own| own.text).collect()
}
