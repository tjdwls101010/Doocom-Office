//! 필드의 시작 컨트롤 머리(명세 표 152~153)와 끝의 단위들

use crate::{
    codes::Bits,
    parameters::string,
    record::{u16_at, u32_at, units},
};
use doocom_model::field::{Field, FieldKind, Proofreading};

const EDITABLE: Bits = Bits::one(0);
const MODIFIED: Bits = Bits::one(15);
/// 상호 참조 34개에 늘 켜져 있다. 뜻은 명세에 없다.
const OF_REFERENCE: u32 = 1 << 1;
// 이름 뒤부터 센 자리
const PROPERTY_AT: usize = 4;
const COMMAND_AT: usize = 5;

/// 메모와 교정 부호는 컨트롤 머리에 이 이름이 적히고, 진짜 이름은 글 속에만 있다.
pub const UNKNOWN: &[u8; 4] = b"%unk";
pub const BEGIN_CODE: u16 = 3;
pub const END_CODE: u16 = 4;

/// 명세 표 128
const KINDS: [(&[u8; 4], FieldKind); 37] = {
    use FieldKind::*;
    [
        (UNKNOWN, Unknown),
        (b"%dte", Date),
        (b"%ddt", DocumentDate),
        (b"%pat", Path),
        (b"%bmk", Bookmark),
        (b"%mmg", MailMerge),
        (b"%xrf", CrossReference),
        (b"%fmu", Formula),
        (b"%clk", ClickHere),
        (b"%smr", Summary),
        (b"%usr", UserInformation),
        (b"%hlk", Hyperlink),
        (b"%sig", Proofreading(self::Proofreading::Sign)),
        (b"%%*d", Proofreading(self::Proofreading::Delete)),
        (b"%%*a", Proofreading(self::Proofreading::Attach)),
        (b"%%*C", Proofreading(self::Proofreading::Clipping)),
        (b"%%*S", Proofreading(self::Proofreading::Sawtooth)),
        (b"%%*T", Proofreading(self::Proofreading::Thinking)),
        (b"%%*P", Proofreading(self::Proofreading::Praise)),
        (b"%%*L", Proofreading(self::Proofreading::Line)),
        (b"%%*c", Proofreading(self::Proofreading::SimpleChange)),
        (b"%%*h", Proofreading(self::Proofreading::Hyperlink)),
        (b"%%*A", Proofreading(self::Proofreading::LineAttach)),
        (b"%%*i", Proofreading(self::Proofreading::LineLink)),
        (b"%%*t", Proofreading(self::Proofreading::LineTransfer)),
        (b"%%*r", Proofreading(self::Proofreading::RightMove)),
        (b"%%*l", Proofreading(self::Proofreading::LeftMove)),
        (b"%%*n", Proofreading(self::Proofreading::Transfer)),
        (b"%%*e", Proofreading(self::Proofreading::SimpleInsert)),
        (b"%spl", Proofreading(self::Proofreading::Split)),
        (b"%%mr", Proofreading(self::Proofreading::Change)),
        (b"%%me", Memo),
        (b"%cpr", PrivateInformation),
        (b"%toc", TableOfContents),
        // 뒤의 셋은 명세에 없다. HWPX에만 있는 갈래라 이름을 모르고, 다시 읽으면 달라진 것이 드러난다.
        (UNKNOWN, Citation),
        (UNKNOWN, Bibliography),
        (UNKNOWN, Metadata),
    ]
};

/// 글 속에 적는 이름
pub fn name(kind: FieldKind) -> &'static [u8; 4] {
    KINDS
        .iter()
        .find(|(_, own)| *own == kind)
        .map_or(UNKNOWN, |(name, _)| name)
}

/// 컨트롤 머리에 적는 이름
fn header_name(kind: FieldKind) -> &'static [u8; 4] {
    match kind {
        FieldKind::Memo | FieldKind::Proofreading(_) => UNKNOWN,
        kind => name(kind),
    }
}

/// `id`는 글 속의 이름이고 `data`는 컨트롤 머리의 내용이다. 누름틀과 책갈피의 이름은 `CTRL_DATA`에 있다.
pub fn read(id: &[u8; 4], data: &[u8], name: Option<String>) -> Option<Field> {
    let data = data.get(4..)?;
    let attributes = u32_at(data, 0)?;
    let end = end_of_command(data)?;
    Some(Field {
        kind: KINDS
            .iter()
            .find(|(own, _)| *own == id)
            .map_or(FieldKind::Unknown, |(_, kind)| *kind),
        name: name.unwrap_or_default(),
        command: String::from_utf16_lossy(&units(data.get(COMMAND_AT + 2..end)?)),
        form_editable: EDITABLE.is_set(attributes),
        modified: MODIFIED.is_set(attributes),
        // 옛 판에는 번호가 없다.
        number: u32_at(data, end + 4).unwrap_or(0),
    })
}

fn end_of_command(data: &[u8]) -> Option<usize> {
    Some(COMMAND_AT + 2 + 2 * usize::from(u16_at(data, COMMAND_AT)?))
}

/// 갈래마다 늘 같은 값인 "기타 속성". 글 속의 끝 표시에도 적힌다.
fn property(kind: FieldKind) -> u8 {
    match kind {
        FieldKind::ClickHere => 9,
        FieldKind::Formula | FieldKind::UserInformation => 8,
        FieldKind::Bookmark => 2,
        _ => 0,
    }
}

/// 컨트롤 머리. `old`는 원본의 것이고, 거기서 뜻을 모르는 비트와 고유 번호를 옮긴다. `id`가 0이 아니면 새 번호다.
pub fn write(own: &Field, old: Option<&[u8]>, id: u32) -> Vec<u8> {
    let old = old.and_then(|old| old.get(4..));
    let known = EDITABLE.put(own.form_editable) | MODIFIED.put(own.modified);
    let usual = match own.kind {
        FieldKind::CrossReference => OF_REFERENCE,
        _ => 0,
    };
    let rest = old
        .and_then(|old| u32_at(old, 0))
        .map_or(usual, |old| old & !(EDITABLE.put(true) | MODIFIED.put(true)));
    let old_id = old
        .and_then(|old| u32_at(old, end_of_command(old)?))
        .filter(|_| id == 0);
    let mut out: Vec<u8> = header_name(own.kind).iter().rev().copied().collect();
    out.extend((known | rest).to_le_bytes());
    out.push(
        old.and_then(|old| old.get(PROPERTY_AT))
            .copied()
            .unwrap_or(property(own.kind)),
    );
    out.extend(string(&own.command));
    out.extend(old_id.unwrap_or(id).to_le_bytes());
    out.extend(own.number.to_le_bytes());
    out
}

/// 필드의 끝을 나타내는 여덟 단위. 이름의 첫 글자 자리에 "기타 속성"이, 그 뒤에 양식 모드에서 고칠 수 있는지와 번호가 있다.
pub fn end_units(own: &Field) -> Vec<u16> {
    let [_, b, c, d] = *name(own.kind);
    let number = own.number;
    vec![
        END_CODE,
        u16::from_le_bytes([d, c]),
        u16::from_le_bytes([b, property(own.kind)]),
        own.form_editable.into(),
        0,
        number as u16,
        (number >> 16) as u16,
        END_CODE,
    ]
}
