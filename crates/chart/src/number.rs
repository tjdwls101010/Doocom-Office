//! 수의 읽기와 표시 형식(ECMA-376 Part 1의 18.8.31).

use crate::date;

/// 셈에 쓰는 값의 상한. 이보다 크면 더하고 나누는 사이에 무한이 된다.
pub const LARGEST: f64 = 1e150;

/// 저장된 값. 실제 문서에는 `" 254,267,546"`처럼 천 단위 쉼표와 빈칸이 든 값이 있다.
pub fn parse(text: &str) -> Option<f64> {
    let digits: String = text.chars().filter(|c| !c.is_whitespace() && *c != ',').collect();
    digits.parse::<f64>().ok().filter(|value| value.abs() <= LARGEST)
}

/// 수로 적혀 있으나 너무 커서 [`parse`]가 읽지 않은 값인가
pub fn too_large(text: &str) -> bool {
    parse(text).is_none() && text.trim().parse::<f64>().is_ok_and(|value| !value.is_nan())
}

/// 형식을 정하지 않고 데이터나 기본에 맡긴 것인가
pub fn is_general(code: &str) -> bool {
    code.trim().is_empty() || code.trim().eq_ignore_ascii_case("general")
}

/// 표시 형식대로 적는다. 다루지 않는 형식(지수·분수·흐른 시간)이거나 맞는 구역이 없으면 `None`이다.
pub fn format(value: f64, code: &str) -> Option<String> {
    let sections = split_sections(code);
    let negative = value < 0.0;
    let conditions: Vec<Option<Condition>> = sections.iter().map(|section| condition(section)).collect();
    let (section, signed) = if conditions.iter().any(Option::is_some) {
        // 조건이 있으면 양수·음수·0의 갈래 대신 조건에 처음 맞는 구역을 쓴다. 조건이 없는 구역은 나머지를 모두 받는다.
        let chosen = conditions
            .iter()
            .position(|condition| condition.as_ref().is_none_or(|condition| condition.holds(value)))?;
        let only_negative = conditions[chosen].as_ref().is_some_and(Condition::only_negative);
        (sections[chosen].as_str(), negative && !only_negative)
    } else {
        match sections.len() {
            0 | 1 => (sections.first().map_or("", String::as_str), negative),
            2 if negative => (sections[1].as_str(), false),
            2 => (sections[0].as_str(), false),
            _ if negative => (sections[1].as_str(), false),
            _ if value == 0.0 => (sections[2].as_str(), false),
            _ => (sections[0].as_str(), false),
        }
    };
    if let Some(parts) = date::parts(section) {
        return date::write(value, &parts?);
    }
    let body = format_section(value.abs(), section)?;
    Some(if signed && body.chars().any(|c| matches!(c, '1'..='9')) {
        format!("-{body}")
    } else {
        body
    })
}

struct Condition {
    sign: String,
    than: f64,
}

impl Condition {
    fn holds(&self, value: f64) -> bool {
        match self.sign.as_str() {
            "<" => value < self.than,
            "<=" => value <= self.than,
            ">" => value > self.than,
            ">=" => value >= self.than,
            "<>" => value != self.than,
            _ => value == self.than,
        }
    }

    /// 음수만 받는 구역은 부호를 스스로 나타낸다.
    fn only_negative(&self) -> bool {
        (self.sign == "<" && self.than <= 0.0) || (matches!(self.sign.as_str(), "<=" | "=") && self.than < 0.0)
    }
}

/// `[>=1000]`처럼 대괄호에 적은 조건
fn condition(section: &str) -> Option<Condition> {
    section.split('[').skip(1).find_map(|part| {
        let inside = part.split(']').next()?;
        let digits = inside.trim_start_matches(['<', '>', '=']);
        let sign = &inside[..inside.len() - digits.len()];
        let than = parse(digits)?;
        (!sign.is_empty()).then(|| Condition {
            sign: sign.to_owned(),
            than,
        })
    })
}

/// 형식이 없는 수. 이진 소수의 찌꺼기(0.30000000000000004)가 보이지 않게 유효 숫자 열 자리에서 끊는다.
pub fn general(value: f64) -> String {
    if value == 0.0 || !value.is_finite() {
        return "0".into();
    }
    let exponent = value.abs().log10().floor() as i32;
    if !(-9..15).contains(&exponent) {
        let text = format!("{value:.4e}");
        let (mantissa, power) = text.split_once('e').unwrap_or((&text, "0"));
        let power: i32 = power.parse().unwrap_or(0);
        return format!("{}E{power:+03}", trim_zeros(mantissa));
    }
    let decimals = (9 - exponent).clamp(0, 18) as usize;
    let text = trim_zeros(&format!("{value:.decimals$}")).to_owned();
    if text == "-0" { "0".into() } else { text }
}

fn trim_zeros(text: &str) -> &str {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        text
    }
}

fn split_sections(code: &str) -> Vec<String> {
    let mut sections = vec![String::new()];
    let (mut quoted, mut escaped) = (false, false);
    for c in code.chars() {
        if c == ';' && !quoted && !escaped {
            sections.push(String::new());
            continue;
        }
        escaped = !escaped && c == '\\';
        if c == '"' {
            quoted = !quoted;
        }
        if let Some(last) = sections.last_mut() {
            last.push(c);
        }
    }
    sections
}

/// 음수가 아닌 값을 한 구역의 형식으로 적는다.
fn format_section(value: f64, section: &str) -> Option<String> {
    if section.is_empty() {
        return Some(String::new());
    }
    let (mut before, mut after) = (String::new(), String::new());
    let (mut whole, mut optional, mut decimals, mut optional_decimals) = (0usize, 0usize, 0usize, 0usize);
    let (mut digits_seen, mut point, mut grouping, mut commas) = (false, false, false, 0);
    // 자리의 끝이나 소수점 바로 앞에 놓인 쉼표의 수
    let mut thousands = 0;
    let mut percent = 0;
    let mut as_general = false;
    let mut chars = section.chars().peekable();
    while let Some(c) = chars.next() {
        let literal = match c {
            '0' | '#' | '?' => {
                grouping |= commas > 0 && !point;
                commas = 0;
                digits_seen = true;
                match (point, c) {
                    (false, '0') => whole += 1,
                    (false, _) => optional += 1,
                    (true, '0') => decimals += 1,
                    (true, _) => optional_decimals += 1,
                }
                continue;
            }
            '.' if !point => {
                point = true;
                thousands += std::mem::take(&mut commas);
                continue;
            }
            ',' if digits_seen => {
                commas += 1;
                continue;
            }
            '%' => {
                percent += 1;
                "%".to_owned()
            }
            '"' => chars.by_ref().take_while(|c| *c != '"').collect(),
            '\\' => chars.next().map(String::from).unwrap_or_default(),
            // 다음 글자의 폭만큼 비우거나 채우라는 표시. 글로는 남지 않는다.
            '_' | '*' => {
                chars.next();
                continue;
            }
            '[' => {
                let inside: String = chars.by_ref().take_while(|c| *c != ']').collect();
                match inside.strip_prefix('$') {
                    Some(currency) => currency.split('-').next().unwrap_or("").to_owned(),
                    // 색 이름과 조건. 색은 이름표의 색을 바꾸지만 음수 구역에서만 쓰인다.
                    None => continue,
                }
            }
            'G' if chars.clone().collect::<String>().starts_with("eneral") => {
                for _ in 0.."eneral".len() {
                    chars.next();
                }
                as_general = true;
                digits_seen = true;
                continue;
            }
            '@' => return None,
            'E' | 'e' | 'y' | 'Y' | 'm' | 'M' | 'd' | 'D' | 'h' | 'H' | 's' | 'S' | '/' => return None,
            other => other.to_string(),
        };
        if digits_seen { &mut after } else { &mut before }.push_str(&literal);
    }
    if !digits_seen {
        return Some(before + &after);
    }
    let scaled = value * 100f64.powi(percent.min(4)) / 1000f64.powi((thousands + commas).min(8));
    if as_general {
        return Some(before + &general(scaled) + &after);
    }
    let places = (decimals + optional_decimals).min(30);
    let text = format!("{scaled:.places$}");
    let (integer, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let mut fraction = fraction.to_owned();
    while fraction.len() > decimals && fraction.ends_with('0') {
        fraction.pop();
    }
    let mut integer = integer.to_owned();
    if whole == 0 && integer == "0" && (optional > 0 || point) {
        integer.clear();
    }
    while integer.len() < whole.min(64) {
        integer.insert(0, '0');
    }
    if grouping {
        integer = group(&integer);
    }
    let dot = if fraction.is_empty() { "" } else { "." };
    Some(format!("{before}{integer}{dot}{fraction}{after}"))
}

fn group(digits: &str) -> String {
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}
