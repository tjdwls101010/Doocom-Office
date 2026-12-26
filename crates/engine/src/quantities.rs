//! 글 속의 숫자들. AI가 문장을 다듬으며 원래 있던 숫자를 바꾸었는지 센다. 계산하는 것은 `figures`가 한다.

use crate::differ::common;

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
}

fn quantities(text: &str) -> Vec<Quantity> {
    // 전각 숫자와 부호를 반각으로
    let own = text.chars().map(|own| match own {
        '０'..='９' | '，' | '．' => char::from_u32(own as u32 - 0xFEE0).unwrap_or(own),
        own => own,
    });
    let own: Vec<char> = own.collect();
    let digit = |at: usize| own.get(at).is_some_and(char::is_ascii_digit);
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
        while digit(at) || matches!(own.get(at), Some(',' | '.')) && digit(at + 1) {
            at += 1;
        }
        let mut told: String = own[start..at].iter().collect();
        // "120 억 원"처럼 띄어 쓴 단위도 있다.
        while let Some((unit, next)) = unit(&own, at) {
            told += &unit;
            at = next;
            // 단위가 이어지는 것은 큰 수 뒤("120만 원", "3억 명")뿐이다. 다른 단위 뒤의 말은 조사다("3일만에", "5명도").
            if !LARGE.contains(&&unit[..]) {
                break;
            }
        }
        let word = own[..start].iter().rev().skip_while(|own| !own.is_alphanumeric());
        let word: Vec<char> = word.take_while(|own| own.is_alphanumeric()).copied().collect();
        let before = word.into_iter().rev().collect();
        out.push(Quantity { text: told, before });
    }
    out
}

/// `at`에서 시작하는 단위와 그 뒤의 자리
fn unit(own: &[char], at: usize) -> Option<(String, usize)> {
    let spaced = own.get(at) == Some(&' ');
    let from = at + usize::from(spaced);
    let rest: String = own[from.min(own.len())..].iter().take(4).collect();
    // 띄어 쓴 뒤의 한 글자는 다른 낱말의 처음일 때가 많다("3 시작"). 큰 수의 단위와 돈만 본다.
    let fits = |unit: &&&str| !spaced || ["조", "억", "만", "천", "백", "원", "달러", "퍼센트", "%"].contains(*unit);
    let known = UNITS
        .iter()
        .filter(|unit| rest.starts_with(**unit) && !(**unit == "부" && rest.starts_with("부터")))
        .filter(fits)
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
    ((1..=LETTERS).contains(&count) && !spaced).then(|| (letters.into_iter().collect(), from + count))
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
        let mut found = all.iter().filter(|other| !label.is_empty() && other.before == label);
        found.next().filter(|_| found.next().is_none()).cloned()
    };
    for own in a.iter().filter(|own| count(&new, own) >= count(&old, own)) {
        let now = labeled(a, &own.before).and(labeled(b, &own.before));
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
