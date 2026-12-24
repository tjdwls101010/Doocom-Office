use doocom_model::position::{ParagraphPath, Position};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};
use thiserror::Error;

/// 문서의 한 곳을 가리키는 글. 모든 출력과 명령이 같은 꼴을 쓴다.
///
/// `s1/p12`는 첫 구역의 열두 번째 문단, `s1/p12@5`는 그 문단의 다섯 글자 뒤다. 구역과 문단은 1부터, 글자 자리는 0부터 센다.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String", extend("pattern" = r"^s[1-9][0-9]*/p[1-9][0-9]*(@[0-9]+)?$", "examples" = ["s1/p12", "s1/p12@5"]))]
pub struct Address {
    pub paragraph: ParagraphPath,
    /// 적지 않았으면 `None`이고, 뜻은 명령마다 정한다.
    pub offset: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("주소 `{0}`의 꼴이 틀렸다. `s1/p12`(첫 구역의 12번째 문단)나 `s1/p12@5`(그 문단의 다섯 글자 뒤)처럼 쓴다")]
pub struct AddressError(String);

// 성진: 본문의 문단만 적을 수 있다. 표 칸이나 각주의 문단을 명령이 가리키게 되면 `s1/p3/t1/r2c3/p1` 같은 꼴을 여기에 더한다.
impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "s{}/p{}", self.paragraph.section() + 1, self.paragraph.index() + 1)?;
        self.offset.map_or(Ok(()), |offset| write!(f, "@{offset}"))
    }
}

impl FromStr for Address {
    type Err = AddressError;

    fn from_str(text: &str) -> Result<Address, AddressError> {
        let parse = || {
            let (place, offset) = match text.split_once('@') {
                Some((place, offset)) => (place, Some(number(offset)?)),
                None => (text, None),
            };
            let (section, paragraph) = place.split_once('/')?;
            // 1부터 세므로 0은 틀린 주소다.
            let index = |part: &str, letter: char| number(part.strip_prefix(letter)?)?.checked_sub(1);
            let paragraph = ParagraphPath::body(index(section, 's')?, index(paragraph, 'p')?);
            Some(Address { paragraph, offset })
        };
        parse().ok_or_else(|| AddressError(text.to_owned()))
    }
}

fn number(text: &str) -> Option<usize> {
    // `parse`는 "+5"도 받는다.
    text.bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| text.parse().ok())
        .flatten()
}

impl From<ParagraphPath> for Address {
    fn from(paragraph: ParagraphPath) -> Self {
        Address {
            paragraph,
            offset: None,
        }
    }
}

impl From<Position> for Address {
    fn from(position: Position) -> Self {
        Address {
            paragraph: position.path,
            offset: Some(position.offset),
        }
    }
}

impl TryFrom<String> for Address {
    type Error = AddressError;
    fn try_from(text: String) -> Result<Self, AddressError> {
        text.parse()
    }
}

impl From<Address> for String {
    fn from(address: Address) -> String {
        address.to_string()
    }
}
