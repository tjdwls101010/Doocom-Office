//! 컨트롤에 덧붙은 매개변수(`CTRL_DATA`, 명세 표 50~52)와, 거기에 적히는 이름·하이퍼링크·라벨 용지

use crate::record::{CTRL_DATA, Record, u16_at, u32_at, units};
use doocom_geom::unit::HwpUnit;
use doocom_model::table::Label;

/// 모든 `CTRL_DATA`의 맨 바깥 묶음
const ROOT: u16 = 0x21B;
/// 누름틀, 책갈피, 칸의 이름
const NAME: u16 = 0x4000;
/// 개체에 건 하이퍼링크의 묶음과 그 명령 글. HWPX에는 이 번호가 십진수로 적혀 있다(`parameterset name="539"` 안의 623과 613).
const OBJECT: u16 = 0x26F;
const LINK: u16 = 0x265;
const LABEL: u16 = 0x242;
const LABEL_FIRST: u16 = 0x4000;
/// 구역 정의에 붙는 프레젠테이션 설정의 묶음, 그 안의 화면 전환 효과와 저절로 넘기기
const PRESENTATION: u16 = 0x219;
const EFFECT: u16 = 0x4000;
const AUTOMATIC: u16 = 0x4003;
/// 매개변수 묶음이 겹칠 수 있는 깊이. 문서에서 본 가장 깊은 것은 셋이다.
const DEEPEST: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    Number {
        kind: u16,
        value: u32,
    },
    Set(Set),
    /// 수의 배열이나 그림의 번호. 뜻을 쓰지 않아 길이만 센다.
    Skipped,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Set {
    pub id: u16,
    pub items: Vec<(u16, Value)>,
}

impl Set {
    fn get(&self, id: u16) -> Option<&Value> {
        self.items.iter().find(|(own, _)| *own == id).map(|(_, value)| value)
    }

    fn text(&self, id: u16) -> Option<&str> {
        match self.get(id)? {
            Value::Text(own) => Some(own),
            _ => None,
        }
    }

    fn set(&self, id: u16) -> Option<&Set> {
        match self.get(id)? {
            Value::Set(own) => Some(own),
            _ => None,
        }
    }

    fn number(&self, id: u16) -> Option<i32> {
        match self.get(id)? {
            Value::Number { value, .. } => Some(value.cast_signed()),
            _ => None,
        }
    }
}

const TEXT: u16 = 1;
const SIGNED: u16 = 4;
const NESTED: u16 = 0x8000;
const ARRAY: u16 = 0x8001;
const BINARY: u16 = 0x8002;

/// 묶음과 그 뒤의 바이트
pub fn read(data: &[u8]) -> Option<(Set, &[u8])> {
    read_set(data, DEEPEST).filter(|(own, _)| own.id == ROOT)
}

fn read_set(data: &[u8], room: usize) -> Option<(Set, &[u8])> {
    let id = u16_at(data, 0)?;
    let count = u16_at(data, 2)?;
    // 명세에는 없지만 수 뒤에 늘 빈 2바이트가 있다.
    let mut rest = data.get(6..)?;
    let mut items = vec![];
    for _ in 0..count {
        let (item, kind) = (u16_at(rest, 0)?, u16_at(rest, 2)?);
        rest = &rest[4..];
        let value = match kind {
            TEXT => {
                let end = 2 + 2 * usize::from(u16_at(rest, 0)?);
                let text = String::from_utf16_lossy(&units(rest.get(2..end)?));
                rest = &rest[end..];
                Value::Text(text)
            }
            0 | 2..=9 => {
                let value = u32_at(rest, 0)?;
                rest = &rest[4..];
                Value::Number { kind, value }
            }
            // 명세와 달리 수의 배열이다. 수 뒤의 빈 2바이트 다음에 갈래와 값이 되풀이된다.
            ARRAY => {
                let length = 4 + 6 * usize::from(u16_at(rest, 0)?);
                rest = rest.get(length..)?;
                Value::Skipped
            }
            BINARY => {
                rest = rest.get(2..)?;
                Value::Skipped
            }
            NESTED if room > 0 => {
                let (own, after) = read_set(rest, room - 1)?;
                rest = after;
                Value::Set(own)
            }
            _ => return None,
        };
        items.push((item, value));
    }
    Some((Set { id, items }, rest))
}

pub fn write(set: &Set) -> Vec<u8> {
    let mut out = vec![];
    out.extend(set.id.to_le_bytes());
    out.extend((set.items.len() as u16).to_le_bytes());
    out.extend([0; 2]);
    for (id, value) in &set.items {
        out.extend(id.to_le_bytes());
        match value {
            Value::Text(text) => {
                out.extend(TEXT.to_le_bytes());
                out.extend(string(text));
            }
            Value::Number { kind, value } => {
                out.extend(kind.to_le_bytes());
                out.extend(value.to_le_bytes());
            }
            Value::Set(own) => {
                out.extend(NESTED.to_le_bytes());
                out.extend(write(own));
            }
            Value::Skipped => debug_assert!(false, "읽기만 하는 값"),
        }
    }
    out
}

/// 글자 수(2바이트)와 글. 셀 수 없이 긴 글은 글자의 경계에서 잘린다.
pub fn string(text: &str) -> Vec<u8> {
    let mut own: Vec<u16> = text.encode_utf16().collect();
    let is_cut = own.len() > u16::MAX.into();
    own.truncate(u16::MAX.into());
    // 두 단위로 적는 글자의 앞쪽만 남았다.
    own.pop_if(|last| is_cut && (0xD800..0xDC00).contains(last));
    let mut out = Vec::from((own.len() as u16).to_le_bytes());
    out.extend(own.iter().flat_map(|unit| unit.to_le_bytes()));
    out
}

fn root(id: u16, value: Value) -> Vec<u8> {
    write(&Set {
        id: ROOT,
        items: vec![(id, value)],
    })
}

/// 컨트롤 머리 바로 아래의 `CTRL_DATA`
pub fn below<'a>(stream: &'a [u8], records: &[Record]) -> Option<&'a [u8]> {
    let level = records.first()?.level + 1;
    let own = records.iter().find(|own| own.tag == CTRL_DATA && own.level == level)?;
    Some(&stream[own.data.clone()])
}

pub fn name(data: &[u8]) -> Option<String> {
    Some(read(data)?.0.text(NAME)?.to_owned())
}

pub fn name_bytes(name: &str) -> Vec<u8> {
    root(NAME, Value::Text(name.to_owned()))
}

pub fn link(data: &[u8]) -> Option<String> {
    let (own, _) = read(data)?;
    let link = own.set(OBJECT)?.text(LINK)?;
    (!link.is_empty()).then(|| link.to_owned())
}

pub fn link_bytes(link: &str) -> Vec<u8> {
    let own = Set {
        id: OBJECT,
        items: vec![(LINK, Value::Text(link.to_owned()))],
    };
    root(OBJECT, Value::Set(own))
}

pub fn label(data: &[u8]) -> Option<Label> {
    let (own, _) = read(data)?;
    let own = own.set(LABEL)?;
    let number = |at: u16| own.number(LABEL_FIRST + at);
    let length = |at: u16| number(at).map(HwpUnit);
    Some(Label {
        top: length(0)?,
        left: length(1)?,
        width: length(2)?,
        height: length(3)?,
        column_gap: length(4)?,
        row_gap: length(5)?,
        columns: number(6)?,
        rows: number(7)?,
        landscape: number(8)? != 0,
        page_width: length(9)?,
        page_height: length(10)?,
    })
}

pub fn label_bytes(label: &Label) -> Vec<u8> {
    let values = [
        label.top.0,
        label.left.0,
        label.width.0,
        label.height.0,
        label.column_gap.0,
        label.row_gap.0,
        label.columns,
        label.rows,
        label.landscape.into(),
        label.page_width.0,
        label.page_height.0,
    ];
    let items = values.iter().zip(LABEL_FIRST..);
    let items = items.map(|(value, id)| {
        let value = value.cast_unsigned();
        (id, Value::Number { kind: SIGNED, value })
    });
    let own = Set {
        id: LABEL,
        items: items.collect(),
    };
    root(LABEL, Value::Set(own))
}

/// 아는 것도 없고 내용도 없는가. 한글은 하이퍼링크를 지운 개체에 빈 묶음을, 이름이 없는 누름틀에 빈 이름을 남긴다.
pub fn is_empty(data: &[u8]) -> bool {
    fn hollow(own: &Set) -> bool {
        own.items.iter().all(|(_, value)| match value {
            Value::Set(own) => hollow(own),
            Value::Text(own) => own.is_empty(),
            _ => false,
        })
    }
    read(data).is_some_and(|(own, _)| hollow(&own))
}

/// 구역 정의에 붙은 프레젠테이션 설정인가. 그러면 사용자가 정한 것이 있는지를 준다. 한글은 쓰지 않는 문서에도 기본값을 적는다.
pub fn presentation(data: &[u8]) -> Option<bool> {
    let (own, _) = read(data)?;
    let own = own.set(PRESENTATION)?;
    Some([EFFECT, AUTOMATIC].iter().any(|id| own.number(*id).unwrap_or(0) != 0))
}
