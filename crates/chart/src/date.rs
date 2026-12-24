//! 날짜와 시각의 표시 형식(ECMA-376 Part 1의 18.8.31)과 1900년 체계의 일련번호(18.17.4.1)

pub enum Part {
    Literal(String),
    /// 같은 글자가 이어진 것(`yyyy`, `mm`)
    Field(char, usize),
    /// 오전과 오후로 적는 두 글
    Noon(&'static str, &'static str),
}

/// 날짜와 시각의 형식이면 그 조각들이다. 날짜이지만 다루지 않는 것(흐른 시간, 소수로 적는 초)이면 안쪽이 `None`이다.
pub fn parts(section: &str) -> Option<Option<Vec<Part>>> {
    const NOONS: [(&str, &str, &str); 3] = [("AM/PM", "AM", "PM"), ("A/P", "A", "P"), ("오전/오후", "오전", "오후")];
    let mut parts: Vec<Part> = Vec::new();
    let (mut dated, mut elapsed) = (false, false);
    let mut rest = section;
    while let Some(c) = rest.chars().next() {
        let noon = NOONS.iter().find(|(token, ..)| rest.starts_with(token));
        if let Some((token, before, after)) = noon {
            parts.push(Part::Noon(before, after));
            rest = &rest[token.len()..];
            continue;
        }
        let field = c.to_ascii_lowercase();
        if matches!(field, 'y' | 'm' | 'd' | 'h' | 's' | 'a') {
            let tail = rest.trim_start_matches([field, field.to_ascii_uppercase()]);
            parts.push(Part::Field(field, rest.len() - tail.len()));
            dated |= field != 'a';
            rest = tail;
            continue;
        }
        rest = &rest[c.len_utf8()..];
        let next = rest.chars().next().map_or(0, char::len_utf8);
        match c {
            '"' => {
                let (literal, tail) = rest.split_once('"').unwrap_or((rest, ""));
                parts.push(Part::Literal(literal.to_owned()));
                rest = tail;
            }
            '\\' => {
                parts.push(Part::Literal(rest[..next].to_owned()));
                rest = &rest[next..];
            }
            '_' | '*' => rest = &rest[next..],
            '[' => {
                let (inside, tail) = rest.split_once(']').unwrap_or((rest, ""));
                let time = |c: char| matches!(c, 'h' | 'H' | 'm' | 'M' | 's' | 'S');
                elapsed |= !inside.is_empty() && inside.chars().all(time);
                rest = tail;
            }
            '0' | '#' | '?' | 'G' | 'E' | 'e' | '%' | '@' => return (dated || elapsed).then_some(None),
            _ => parts.push(Part::Literal(c.to_string())),
        }
    }
    if elapsed {
        return Some(None);
    }
    dated.then_some(Some(parts))
}

pub fn write(value: f64, parts: &[Part]) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    const DAYS: [(&str, &str); 7] = [
        ("Sunday", "일"),
        ("Monday", "월"),
        ("Tuesday", "화"),
        ("Wednesday", "수"),
        ("Thursday", "목"),
        ("Friday", "금"),
        ("Saturday", "토"),
    ];
    // 9999년 12월 31일까지
    if !(0.0..2_958_466.0).contains(&value) {
        return None;
    }
    let seconds = (value.fract() * 86_400.0).round() as u32;
    let serial = value as i64 + i64::from(seconds / 86_400);
    let seconds = seconds % 86_400;
    let (year, month, day) = match serial {
        0 => (1900, 1, 0),
        // 1900년을 윤년으로 센 옛 표 계산 프로그램을 따라 60은 있지도 않은 날이다.
        60 => (1900, 2, 29),
        _ => civil(serial - 25_569 + i64::from(serial < 60)),
    };
    let weekday = DAYS[(serial + 6).rem_euclid(7) as usize];
    let month_name = MONTHS[month as usize - 1];
    let (hour, minute, second) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    let halved = parts.iter().any(|part| matches!(part, Part::Noon(..)));
    let shown_hour = if halved { (hour + 11) % 12 + 1 } else { hour };
    let fields: Vec<char> = parts
        .iter()
        .filter_map(|part| match part {
            Part::Field(field, _) => Some(*field),
            _ => None,
        })
        .collect();
    let mut out = String::new();
    let mut number = 0;
    for part in parts {
        let (field, length) = match part {
            Part::Literal(text) => {
                out.push_str(text);
                continue;
            }
            Part::Noon(before, after) => {
                out.push_str(if hour < 12 { before } else { after });
                continue;
            }
            Part::Field(field, length) => (*field, *length),
        };
        // 시 바로 뒤나 초 바로 앞의 m은 달이 아니라 분이다.
        let minutes = (number > 0 && fields[number - 1] == 'h') || fields.get(number + 1) == Some(&'s');
        number += 1;
        let padded = |value: u32| {
            if length == 1 {
                value.to_string()
            } else {
                format!("{value:02}")
            }
        };
        let text = match (field, length) {
            ('y', 1 | 2) => format!("{:02}", year % 100),
            ('y', _) => format!("{year:04}"),
            ('m', 1 | 2) if minutes => padded(minute),
            ('m', 1 | 2) => padded(month),
            ('m', 3) => month_name[..3].to_owned(),
            ('m', 4) => month_name.to_owned(),
            ('m', _) => month_name[..1].to_owned(),
            ('d', 1 | 2) => padded(day),
            ('d', 3) => weekday.0[..3].to_owned(),
            ('d', _) => weekday.0.to_owned(),
            ('h', _) => padded(shown_hour),
            ('s', _) => padded(second),
            ('a', 3) => weekday.1.to_owned(),
            ('a', 4) => format!("{}요일", weekday.1),
            _ => return None,
        };
        out.push_str(&text);
    }
    Some(out)
}

/// 1970년 1월 1일부터 센 날을 그레고리력으로. 400년(146,097일)을 한 바퀴로 보고, 3월을 첫 달로 세어 윤일을 해의 끝에 둔다.
fn civil(days: i64) -> (i64, u32, u32) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month as u32, day as u32)
}
