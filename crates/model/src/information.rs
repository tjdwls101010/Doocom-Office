//! 문서 정보. 본문이 아니라 문서를 설명하는 글과 시각이다.

use std::{fmt, str::FromStr};

/// 줄바꿈은 `\n`이다. 적지 않은 것은 빈 글이다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Information {
    pub title: String,
    pub subject: String,
    pub author: String,
    /// 사람이 읽는 꼴로 적은 날짜. 한글이 새 문서를 만들 때 적고, 사용자가 고칠 수 있다.
    pub date: String,
    pub keywords: String,
    pub comments: String,
    pub last_saved_by: String,
    pub created: Option<Timestamp>,
    pub modified: Option<Timestamp>,
}

/// 1970년 1월 1일 0시(UTC)부터의 초. 글로는 `2026-12-24T13:40:59Z`다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Timestamp(pub i64);

const DAY: i64 = 86_400;
/// 그레고리력은 400년마다 같은 날수가 되풀이된다.
const DAYS_IN_CYCLE: i64 = 146_097;
/// 3월 1일에 시작하는 0년에서 1970년 1월 1일까지의 날수. 해를 3월에 시작하면 윤날이 해의 끝에 온다.
const EPOCH: i64 = 719_468;

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (days, seconds) = (self.0.div_euclid(DAY) + EPOCH, self.0.rem_euclid(DAY));
        let (cycle, day) = (days.div_euclid(DAYS_IN_CYCLE), days.rem_euclid(DAYS_IN_CYCLE));
        let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
        let day = day - (365 * year + year / 4 - year / 100);
        let month = (5 * day + 2) / 153;
        let date = day - (153 * month + 2) / 5 + 1;
        let month = if month < 10 { month + 3 } else { month - 9 };
        let year = year + cycle * 400 + i64::from(month <= 2);
        let (hour, minute, second) = (seconds / 3_600, seconds / 60 % 60, seconds % 60);
        write!(f, "{year:04}-{month:02}-{date:02}T{hour:02}:{minute:02}:{second:02}Z")
    }
}

/// 이 꼴의 시각이 아니다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotTimestamp;

impl FromStr for Timestamp {
    type Err = NotTimestamp;

    fn from_str(text: &str) -> Result<Timestamp, NotTimestamp> {
        let parse = || {
            let (date, time) = text.strip_suffix('Z')?.split_once('T')?;
            let three = |text: &str, by: char| {
                let mut parts = text.split(by).map(|part| part.parse::<u32>().ok().map(i64::from));
                let own = [parts.next()??, parts.next()??, parts.next()??];
                parts.next().is_none().then_some(own)
            };
            let ([year, month, day], [hour, minute, second]) = (three(date, '-')?, three(time, ':')?);
            let valid = year <= 9_999 && (1..=12).contains(&month) && (1..=31).contains(&day);
            if !valid || hour > 23 || minute > 59 || second > 60 {
                return None;
            }
            let year = year - i64::from(month <= 2);
            let (cycle, year) = (year.div_euclid(400), year.rem_euclid(400));
            let month = if month > 2 { month - 3 } else { month + 9 };
            let days = 365 * year + year / 4 - year / 100 + (153 * month + 2) / 5 + day - 1;
            let days = cycle * DAYS_IN_CYCLE + days - EPOCH;
            Some(Timestamp(days * DAY + hour * 3_600 + minute * 60 + second))
        };
        parse().ok_or(NotTimestamp)
    }
}
