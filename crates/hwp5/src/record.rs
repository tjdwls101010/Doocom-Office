use crate::ReadError;
use std::ops::Range;

pub const DOCUMENT_PROPERTIES: u16 = 16;
pub const ID_MAPPINGS: u16 = 17;
pub const BIN_DATA: u16 = 18;
pub const FACE_NAME: u16 = 19;
pub const DISTRIBUTE_DOC_DATA: u16 = 28;
pub const BORDER_FILL: u16 = 20;
pub const CHAR_SHAPE: u16 = 21;
pub const TAB_DEF: u16 = 22;
pub const NUMBERING: u16 = 23;
pub const BULLET: u16 = 24;
pub const PARA_SHAPE: u16 = 25;
pub const STYLE: u16 = 26;
pub const COMPATIBLE_DOCUMENT: u16 = 30;
pub const LAYOUT_COMPATIBILITY: u16 = 31;
pub const TRACKCHANGE: u16 = 32;
pub const PARA_HEADER: u16 = 66;
pub const PARA_TEXT: u16 = 67;
pub const PARA_CHAR_SHAPE: u16 = 68;
pub const PARA_LINE_SEG: u16 = 69;
pub const PARA_RANGE_TAG: u16 = 70;
pub const CTRL_HEADER: u16 = 71;
pub const LIST_HEADER: u16 = 72;
pub const MEMO_SHAPE: u16 = 92;
pub const FORBIDDEN_CHAR: u16 = 94;
pub const TRACK_CHANGE: u16 = 96;
pub const TRACK_CHANGE_AUTHOR: u16 = 97;
/// 양식 개체의 내용
pub const FORM_OBJECT: u16 = 91;
pub const PAGE_DEF: u16 = 73;
pub const FOOTNOTE_SHAPE: u16 = 74;
pub const PAGE_BORDER_FILL: u16 = 75;
pub const SHAPE_COMPONENT: u16 = 76;
pub const TABLE: u16 = 77;
/// 선과 연결선
pub const SHAPE_LINE: u16 = 78;
pub const SHAPE_RECTANGLE: u16 = 79;
pub const SHAPE_ELLIPSE: u16 = 80;
pub const SHAPE_ARC: u16 = 81;
pub const SHAPE_POLYGON: u16 = 82;
pub const SHAPE_CURVE: u16 = 83;
pub const SHAPE_OLE: u16 = 84;
pub const SHAPE_PICTURE: u16 = 85;
/// 컨트롤에 덧붙은 매개변수
pub const CTRL_DATA: u16 = 87;
pub const EQEDIT: u16 = 88;
pub const MEMO_LIST: u16 = 93;

/// 레코드 머리의 길이 칸이 이 값이면 진짜 길이가 뒤에 4바이트로 온다.
const LONG: usize = 0xFFF;

/// 스트림 안에서의 레코드 하나의 자리
#[derive(Clone, Debug)]
pub struct Record {
    pub tag: u16,
    pub level: u16,
    /// 머리까지 포함한 시작
    pub start: usize,
    pub data: Range<usize>,
}

/// `limit`은 문서 전체에서 앞으로 더 만들 수 있는 조각의 수다. 작은 파일이 메모리를 다 쓰지 못하게 한다.
pub fn parse(name: &str, bytes: &[u8], limit: &mut usize) -> Result<Vec<Record>, ReadError> {
    let damaged = |what: &str| ReadError::Damaged(format!("{name}: {what}"));
    let mut records = vec![];
    let mut at = 0;
    while at < bytes.len() {
        spend(limit, 1)?;
        let start = at;
        let word = u32_at(bytes, at).ok_or_else(|| damaged("레코드 머리가 잘렸다"))?;
        at += 4;
        let mut size = (word >> 20) as usize;
        if size == LONG {
            size = u32_at(bytes, at).ok_or_else(|| damaged("레코드 머리가 잘렸다"))? as usize;
            at += 4;
        }
        let end = at.checked_add(size).filter(|end| *end <= bytes.len());
        let end = end.ok_or_else(|| damaged("레코드가 스트림 끝을 넘는다"))?;
        records.push(Record {
            tag: (word & 0x3FF) as u16,
            level: (word >> 10 & 0x3FF) as u16,
            start,
            data: at..end,
        });
        at = end;
    }
    Ok(records)
}

/// 문서 정보의 레코드들. 한글의 태그는 16부터다. 그보다 작은 태그가 나오면 거기서부터는 스트림의 크기를 채운 찌꺼기로, 한글은 읽지 않는다.
pub fn parse_info(name: &str, bytes: &[u8], limit: &mut usize) -> Result<Vec<Record>, ReadError> {
    let mut end = 0;
    while let Some(word) = u32_at(bytes, end).filter(|word| word & 0x3FF >= DOCUMENT_PROPERTIES.into()) {
        let (head, size) = match (word >> 20) as usize {
            LONG => (8, u32_at(bytes, end + 4).unwrap_or(0) as usize),
            size => (4, size),
        };
        end = match end.checked_add(head + size) {
            Some(next) if next < bytes.len() => next,
            _ => bytes.len(),
        };
    }
    // 찌꺼기 앞에 아무것도 없으면 깨진 것이다.
    let end = if end == 0 { bytes.len() } else { end };
    parse(name, &bytes[..end], limit)
}

/// 이미 한 번 나눈 스트림의 한 부분. 자리는 스트림에서 센다.
pub fn part(stream: &[u8], range: Range<usize>) -> Vec<Record> {
    let start = range.start;
    let mut records = parse("", &stream[range], &mut usize::MAX.clone()).unwrap_or_default();
    for record in &mut records {
        record.start += start;
        record.data = record.data.start + start..record.data.end + start;
    }
    records
}

pub fn spend(limit: &mut usize, count: usize) -> Result<(), ReadError> {
    // 한도를 넘은 뒤에는 아무것도 더 읽지 못한다. 깨진 표를 건너뛰는 쪽도 이것으로 한도를 넘은 것을 안다.
    let left = limit.checked_sub(count);
    *limit = left.unwrap_or(0);
    left.map(|_| ())
        .ok_or_else(|| ReadError::Damaged("내용이 너무 많다".into()))
}

/// 레코드들의 수준을 `delta`만큼 옮겨 적는다. 표 안에 있던 조각을 표 밖으로 옮기면 수준이 달라진다.
pub fn put_moved(out: &mut Vec<u8>, records: &[u8], delta: i32) {
    const LEVELS: u32 = 0x3FF;
    if delta == 0 {
        return out.extend(records);
    }
    let start = out.len();
    out.extend(records);
    let mut at = start;
    while let Some(word) = u32_at(out, at) {
        let level = (word >> 10 & LEVELS) as i32 + delta;
        let moved = word & !(LEVELS << 10) | (level.clamp(0, LEVELS as i32) as u32) << 10;
        out[at..at + 4].copy_from_slice(&moved.to_le_bytes());
        let size = (word >> 20) as usize;
        let (head, size) = if size == LONG {
            (8, u32_at(out, at + 4).unwrap_or(0) as usize)
        } else {
            (4, size)
        };
        at += head + size;
    }
}

pub fn put(out: &mut Vec<u8>, tag: u16, level: u16, data: &[u8]) {
    let head = u32::from(tag) | u32::from(level) << 10;
    if data.len() < LONG {
        out.extend((head | (data.len() as u32) << 20).to_le_bytes());
    } else {
        out.extend((head | (LONG as u32) << 20).to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
    }
    out.extend(data);
}

pub fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

pub fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

pub fn i32_at(bytes: &[u8], at: usize) -> Option<i32> {
    u32_at(bytes, at).map(u32::cast_signed)
}

/// 4바이트 수의 배열. 나머지 바이트는 버린다.
pub fn words(bytes: &[u8]) -> Vec<u32> {
    let (words, _) = bytes.as_chunks::<4>();
    words.iter().map(|word| u32::from_le_bytes(*word)).collect()
}

pub fn units(bytes: &[u8]) -> Vec<u16> {
    let (units, _) = bytes.as_chunks::<2>();
    units.iter().map(|unit| u16::from_le_bytes(*unit)).collect()
}
