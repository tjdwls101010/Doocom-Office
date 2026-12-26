//! 문서에서 볼 범위

use crate::{
    address::{Address, ObjectAddress},
    registry::CommandError,
};
use doocom_model::{
    document::Document,
    position::{ParagraphPath, Position},
};
use std::{collections::HashSet, str::FromStr};

/// 볼 범위와 거기 든 모든 것: 구역(`s1`), 문단(`s1/p12`), 표나 개체(`s1/p12/t1`), 표의 칸(`s1/p12/t1/r2c3`). `From<Vec<Address>>`로는 떨어진 문단 여럿이다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope(Kind);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Kind {
    Section(usize),
    Paragraph(Address),
    Object(ObjectAddress),
    /// 그 칸의 첫 문단
    List(Address),
    /// 이 문단들만. 안에 든 것은 빠진다.
    These(Vec<Address>),
}

/// 문서에서 찾은 범위
pub(super) enum Found {
    Everything,
    Section(usize),
    Paragraph(ParagraphPath),
    Object(Position),
    List(Position, usize),
    These(HashSet<ParagraphPath>),
}

impl From<Vec<Address>> for Scope {
    fn from(own: Vec<Address>) -> Scope {
        Scope(Kind::These(own))
    }
}

impl FromStr for Scope {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let section = text.strip_prefix('s').and_then(|own| own.parse::<usize>().ok());
        if let Some(index) = section.and_then(|own| own.checked_sub(1)) {
            return Ok(Scope(Kind::Section(index)));
        }
        let paragraph = text.parse().map(Kind::Paragraph).ok();
        let object = || ObjectAddress::try_from(text.to_owned()).map(Kind::Object).ok();
        let list = || format!("{text}/p1").parse().map(Kind::List).ok();
        paragraph.or_else(object).or_else(list).map(Scope).ok_or_else(|| {
            format!("주소 `{text}`의 꼴이 틀렸다. `s1`(첫 구역), `s1/p12`(그 구역의 12번째 문단), `s1/p12/t1`(그 문단에 든 첫 표), `s1/p12/t1/r2c3`(그 표의 2행 3열 칸)처럼 쓴다")
        })
    }
}

impl Scope {
    /// 이 문서에서 찾는다. 없으면 무엇이 있는지 말한다.
    pub(super) fn find(&self, document: &Document) -> Result<Found, CommandError> {
        let bad = |address: String, reason| CommandError::BadAddress { address, reason };
        let resolve = |own: &Address| own.resolve(document).map_err(|reason| bad(own.to_string(), reason));
        Ok(match &self.0 {
            Kind::Section(index) => {
                let count = document.sections.len();
                if *index >= count {
                    return Err(bad(format!("s{}", index + 1), format!("구역은 {count}개다")));
                }
                Found::Section(*index)
            }
            Kind::Paragraph(own) => Found::Paragraph(resolve(own)?),
            Kind::Object(own) => Found::Object(own.resolve(document).map_err(|reason| bad(own.to_string(), reason))?),
            Kind::List(own) => match resolve(own)?.owner() {
                Some((owner, list)) => Found::List(owner, list),
                None => Found::Everything,
            },
            Kind::These(own) => Found::These(own.iter().map(resolve).collect::<Result<_, _>>()?),
        })
    }
}

impl Found {
    pub(super) fn holds(&self, path: &ParagraphPath) -> bool {
        let mut around = std::iter::successors(path.owner(), |(owner, _)| owner.path.owner());
        match self {
            Found::Everything => true,
            Found::Section(index) => path.section() == *index,
            Found::These(own) => own.contains(path),
            Found::Paragraph(own) => path == own || around.any(|(owner, _)| owner.path == *own),
            Found::Object(own) => around.any(|(owner, _)| owner == *own),
            Found::List(own, list) => around.any(|around| around == (own.clone(), *list)),
        }
    }

    pub(super) fn holds_object(&self, at: &Position) -> bool {
        matches!(self, Found::Object(own) if own == at) || self.holds(&at.path)
    }
}
