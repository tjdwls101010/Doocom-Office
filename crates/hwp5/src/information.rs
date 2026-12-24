//! 문서 요약 정보 스트림. OLE 속성 모음이고, 한글은 표준 속성에 날짜 글과 문단 수를 더해 쓴다.

use crate::record::u32_at;
use doocom_model::information::{Information, Timestamp};

/// 속성 모음의 머리: 바이트 순서, 운영체제, 만든 프로그램, 구역 하나, 구역의 종류와 자리
const HEADER_LENGTH: usize = 48;
const FORMAT_ID: [u8; 16] = [
    0x60, 0xB6, 0xA2, 0x9F, 0x61, 0x10, 0xD4, 0x11, 0xB4, 0xC6, 0x00, 0x60, 0x97, 0xC0, 0x9D, 0x8C,
];
const TEXT: u32 = 0x1F;
const TIME: u32 = 0x40;
// 속성의 번호
const TITLE: u32 = 2;
const SUBJECT: u32 = 3;
const AUTHOR: u32 = 4;
const KEYWORDS: u32 = 5;
const COMMENTS: u32 = 6;
const LAST_SAVED_BY: u32 = 8;
const CREATED: u32 = 12;
const MODIFIED: u32 = 13;
const DATE: u32 = 20;
/// 1601년 1월 1일에서 1970년 1월 1일까지의 초. 파일에는 1601년부터의 100나노초를 적는다.
const EPOCH: i64 = 11_644_473_600;
const TICKS: i64 = 10_000_000;

/// 속성마다의 번호와, 자료형부터의 바이트
type Properties = Vec<(u32, Vec<u8>)>;

/// 깨진 것은 없는 것으로 본다. 원본 스트림은 정보를 고치지 않는 한 그대로 남는다.
pub fn read(bytes: &[u8]) -> Information {
    let properties = properties(bytes).unwrap_or_default();
    let own = |id: u32, kind: u32| {
        let (_, data) = properties.iter().find(|(known, _)| *known == id)?;
        (u32_at(data, 0) == Some(kind)).then(|| &data[4..])
    };
    let text = |id: u32| {
        let own = own(id, TEXT).and_then(|data| {
            let length = u32_at(data, 0)? as usize;
            let units = data.get(4..)?.as_chunks::<2>().0.iter().take(length);
            let units: Vec<u16> = units
                .map(|unit| u16::from_le_bytes(*unit))
                .take_while(|unit| *unit != 0)
                .collect();
            Some(String::from_utf16_lossy(&units).replace("\r\n", "\n"))
        });
        own.unwrap_or_default()
    };
    let time = |id: u32| {
        let ticks = own(id, TIME)?.get(..8)?.try_into().map(i64::from_le_bytes).ok()?;
        // 0은 적지 않은 시각이다.
        (ticks > 0).then(|| Timestamp(ticks / TICKS - EPOCH))
    };
    Information {
        title: text(TITLE),
        subject: text(SUBJECT),
        author: text(AUTHOR),
        date: text(DATE),
        keywords: text(KEYWORDS),
        comments: text(COMMENTS),
        last_saved_by: text(LAST_SAVED_BY),
        created: time(CREATED),
        modified: time(MODIFIED),
    }
}

/// 바뀐 속성만 새로 적은 스트림. 우리가 모르는 속성은 그대로 둔다. 원본을 알아볼 수 없으면 새로 만든다.
pub fn rewrite(original: &[u8], information: &Information) -> Vec<u8> {
    let old = read(original);
    let known = properties(original);
    let head = known
        .as_ref()
        .and_then(|_| original.get(..HEADER_LENGTH))
        .map(<[u8]>::to_vec);
    let mut properties = known.unwrap_or_default();
    let texts = [
        (TITLE, &old.title, &information.title),
        (SUBJECT, &old.subject, &information.subject),
        (AUTHOR, &old.author, &information.author),
        (DATE, &old.date, &information.date),
        (KEYWORDS, &old.keywords, &information.keywords),
        (COMMENTS, &old.comments, &information.comments),
        (LAST_SAVED_BY, &old.last_saved_by, &information.last_saved_by),
    ];
    let times = [
        (CREATED, old.created, information.created),
        (MODIFIED, old.modified, information.modified),
    ];
    let mut set = |id: u32, same: bool, data: Vec<u8>| match properties.iter_mut().find(|(known, _)| *known == id) {
        Some(_) if same => {}
        Some((_, own)) => *own = data,
        None => properties.push((id, data)),
    };
    for (id, old, new) in texts {
        set(id, old == new, text_data(new));
    }
    for (id, old, new) in times {
        let ticks = new.map_or(0, |time| time.0.saturating_add(EPOCH).saturating_mul(TICKS).max(0));
        set(id, old == new, [&TIME.to_le_bytes()[..], &ticks.to_le_bytes()].concat());
    }

    let mut out = head.unwrap_or_else(|| {
        let mut head = vec![0xFE, 0xFF];
        head.resize(24, 0);
        head.extend(1u32.to_le_bytes());
        head.extend(FORMAT_ID);
        head.extend((HEADER_LENGTH as u32).to_le_bytes());
        head
    });
    let mut at = 8 + 8 * properties.len();
    let size = at + properties.iter().map(|(_, data)| data.len()).sum::<usize>();
    out.extend((size as u32).to_le_bytes());
    out.extend((properties.len() as u32).to_le_bytes());
    for (id, data) in &properties {
        out.extend(id.to_le_bytes());
        out.extend((at as u32).to_le_bytes());
        at += data.len();
    }
    out.extend(properties.iter().flat_map(|(_, data)| data));
    out
}

fn text_data(text: &str) -> Vec<u8> {
    let units: Vec<u16> = text.replace('\n', "\r\n").encode_utf16().chain([0]).collect();
    let mut data = Vec::from(TEXT.to_le_bytes());
    data.extend((units.len() as u32).to_le_bytes());
    data.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
    data.resize(data.len().next_multiple_of(4), 0);
    data
}

/// 한글이 적는 꼴(구역 하나가 머리 바로 뒤에 있는 것)이 아니면 `None`이다. 값의 끝은 다음 값의 처음이다.
fn properties(bytes: &[u8]) -> Option<Properties> {
    let word = |at: usize| Some(u32_at(bytes, at)? as usize);
    if !bytes.starts_with(&[0xFE, 0xFF]) || word(24)? != 1 || word(44)? != HEADER_LENGTH {
        return None;
    }
    let section = bytes.get(HEADER_LENGTH..HEADER_LENGTH.checked_add(word(HEADER_LENGTH)?)?)?;
    let count = u32_at(section, 4)? as usize;
    let entries = section.get(8..8usize.checked_add(count.checked_mul(8)?)?)?;
    let entries: Vec<(u32, usize)> = entries
        .as_chunks::<8>()
        .0
        .iter()
        .filter_map(|entry| Some((u32_at(entry, 0)?, u32_at(entry, 4)? as usize)))
        .collect();
    let mut starts: Vec<usize> = entries.iter().map(|(_, at)| *at).chain([section.len()]).collect();
    starts.sort_unstable();
    let own = |(id, at): (u32, usize)| {
        let end = starts.get(starts.partition_point(|start| *start <= at))?;
        section
            .get(at..*end)
            .filter(|data| data.len() >= 4)
            .map(|data| (id, data.to_vec()))
    };
    entries.into_iter().map(own).collect()
}
