//! 문서의 칸에 적힌 수를 읽고 같은 꼴로 적는다. 돈을 더하는 일이라 소수를 어림하지 않고 정수로 센다.

/// 칸에 적힌 수 하나
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Figure {
    /// 소수점을 뗀 값. `-1,234.5`면 -12345다.
    units: i128,
    /// 소수점 아래의 자릿수
    decimals: u32,
    commas: bool,
    minus: Minus,
    suffix: Option<char>,
}

/// 음수를 적은 꼴
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Minus {
    None,
    Sign,
    /// 예산표의 △
    Triangle,
    /// 회계의 (1,234)
    Brackets,
}

/// 수 뒤에 붙는 단위. 다른 말이 붙은 것은 수로 보지 않는다: "3월"을 더하면 안 된다.
const SUFFIXES: [char; 2] = ['원', '%'];
/// 이보다 긴 것은 수로 보지 않는다. 계좌나 관리 번호다.
const LONGEST: usize = 24;

impl Figure {
    pub fn read(text: &str) -> Option<Figure> {
        let mut text = text.trim();
        let mut minus = Minus::None;
        if let Some(inside) = text.strip_prefix('(').and_then(|own| own.strip_suffix(')')) {
            (minus, text) = (Minus::Brackets, inside.trim());
        }
        let suffix = text.chars().last().filter(|own| SUFFIXES.contains(own));
        text = suffix.and_then(|own| text.strip_suffix(own)).unwrap_or(text).trim_end();
        if minus == Minus::None {
            let signs = [('-', Minus::Sign), ('−', Minus::Sign), ('△', Minus::Triangle)];
            if let Some((sign, own)) = signs.into_iter().find(|(sign, _)| text.starts_with(*sign)) {
                (minus, text) = (own, text[sign.len_utf8()..].trim_start());
            } else if let Some(own) = text.strip_prefix('+') {
                // 증감표는 늘어난 것에 +를 붙인다.
                text = own.trim_start();
            }
        }
        let (whole, part) = text
            .split_once('.')
            .map_or((text, None), |(whole, part)| (whole, Some(part)));
        let is_digits = |own: &str| !own.is_empty() && own.bytes().all(|own| own.is_ascii_digit());
        let commas = whole.contains(',');
        let mut groups = whole.split(',');
        let first = groups.next()?;
        let grouped = !commas || first.len() <= 3 && groups.clone().all(|own| own.len() == 3);
        if !grouped || !is_digits(first) || !groups.all(is_digits) || !part.is_none_or(is_digits) {
            return None;
        }
        let part = part.unwrap_or("");
        let digits: String = whole.chars().filter(|own| *own != ',').chain(part.chars()).collect();
        if digits.len() > LONGEST {
            return None;
        }
        let units: i128 = digits.parse().ok()?;
        Some(Figure {
            units: if minus == Minus::None { units } else { -units },
            decimals: part.len() as u32,
            commas,
            minus,
            suffix,
        })
    }

    pub fn is_bracketed(self) -> bool {
        self.minus == Minus::Brackets
    }

    /// 소수 자리를 `decimals`까지 늘린 값. 넘치면 없다.
    fn scaled(self, decimals: u32) -> Option<i128> {
        self.units.checked_mul(10_i128.checked_pow(decimals - self.decimals)?)
    }
}

/// 수들의 합. 셀 수 없이 길면 없다. 적는 꼴은 더한 수들을 따른다: 하나라도 쉼표가 있으면 쉼표를 찍고, 소수는 가장 긴 것에, 단위는 모두 같을 때 맞춘다.
pub fn sum(own: &[Figure]) -> Option<Figure> {
    let decimals = own.iter().map(|own| own.decimals).max()?;
    let first = own.first()?;
    let minus = own.iter().map(|own| own.minus).find(|own| *own != Minus::None);
    Some(Figure {
        units: own
            .iter()
            .try_fold(0_i128, |sum, own| sum.checked_add(own.scaled(decimals)?))?,
        decimals,
        commas: own.iter().any(|own| own.commas),
        minus: minus.unwrap_or(Minus::Sign),
        suffix: first
            .suffix
            .filter(|suffix| own.iter().all(|own| own.suffix == Some(*suffix))),
    })
}

/// 수들의 평균. 나누어떨어지지 않으면 소수 한 자리까지는 보인다.
pub fn average(own: &[Figure]) -> Option<Figure> {
    let total = sum(own)?;
    let count = own.len() as i128;
    if total.units % count == 0 {
        return Some(Figure {
            units: total.units / count,
            ..total
        });
    }
    let decimals = total.decimals.max(1);
    let units = total.scaled(decimals)?;
    // 반올림한다. 음수는 0에서 먼 쪽이다.
    let units = units.checked_mul(2)?.checked_add(count * units.signum())? / (count * 2);
    Some(Figure {
        units,
        decimals,
        ..total
    })
}

impl std::fmt::Display for Figure {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let digits = self.units.unsigned_abs().to_string();
        let part = self.decimals as usize;
        let digits = format!("{digits:0>width$}", width = part + 1);
        let (whole, part) = digits.split_at(digits.len() - part);
        let mut text = String::new();
        for (index, own) in whole.chars().enumerate() {
            if self.commas && index > 0 && (whole.len() - index).is_multiple_of(3) {
                text.push(',');
            }
            text.push(own);
        }
        if !part.is_empty() {
            text = format!("{text}.{part}");
        }
        text.extend(self.suffix);
        match self.minus {
            _ if self.units >= 0 => write!(out, "{text}"),
            Minus::Triangle => write!(out, "△{text}"),
            Minus::Brackets => write!(out, "({text})"),
            Minus::None | Minus::Sign => write!(out, "-{text}"),
        }
    }
}
