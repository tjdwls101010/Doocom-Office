use doocom_model::{
    document::Document,
    paragraph::{Control, ControlKind, ListRole, Paragraph},
    position::{ParagraphPath, Position},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr, sync::Arc};
use thiserror::Error;

/// 문서의 한 곳을 가리키는 글. 모든 출력과 명령이 같은 꼴을 쓴다.
///
/// `s1/p12`는 첫 구역의 열두 번째 문단, `s1/p12@5`는 그 문단의 다섯 글자 뒤, `s1/p12/t1/r2c3/p1`은 그 문단에 든 첫 표의 2행 3열 칸의 첫 문단이다. 글자 자리만 0부터 세고 나머지는 1부터 센다. 구역의 첫 문단은 앞에 용지와 단의 설정이 U+FFFC로 들어 있어 글이 `@0`이 아니라 그 뒤에서 시작한다. `@`를 적지 않은 처음은 늘 글의 처음이다.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String", extend("pattern" = r"^s[1-9][0-9]*/p[1-9][0-9]*(/[toenhmx][1-9][0-9]*(/(r[1-9][0-9]*c[1-9][0-9]*|b[1-9][0-9]*|caption))?/p[1-9][0-9]*)*(@[0-9]+)?$", "examples" = ["s1/p12", "s1/p12@5", "s1/p12/t1/r2c3/p1"]))]
pub struct Address {
    section: usize,
    paragraph: usize,
    inside: Vec<Inside>,
    /// 적지 않았으면 `None`이고, 뜻은 명령마다 정한다.
    pub offset: Option<usize>,
}

/// 문단에 놓인 컨트롤 하나로 들어가 그 안의 문단까지. 순번은 모두 0부터다.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Inside {
    letter: char,
    /// 이 문단의 같은 종류 가운데 몇 번째인가
    number: usize,
    place: Option<Place>,
    paragraph: usize,
}

/// 컨트롤 안의 어느 글인가. 글이 하나뿐인 것(글상자, 각주)은 적지 않는다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Place {
    /// 화면에 보이는 행과 열
    Cell(usize, usize),
    /// 묶인 도형의 글상자처럼 글이 여럿일 때
    List(usize),
    Caption,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error(
    "주소 `{0}`의 꼴이 틀렸다. `s1/p12`(첫 구역의 12번째 문단), `s1/p12@5`(그 문단의 다섯 글자 뒤), `s1/p12/t1/r2c3/p1`(그 문단에 든 첫 표의 2행 3열 칸의 첫 문단)처럼 쓴다"
)]
pub struct AddressError(String);

impl Address {
    /// 이 문서에서 `path`를 가리키는 주소
    pub fn of(document: &Document, path: &ParagraphPath) -> Address {
        let Some((owner, list)) = path.owner() else {
            return Address {
                section: path.section(),
                paragraph: path.index(),
                inside: vec![],
                offset: None,
            };
        };
        let mut address = Address::of(document, &owner.path);
        let outer = document.paragraph(&owner.path);
        let control = outer.and_then(|outer| outer.controls().find(|(at, _)| *at == owner.offset));
        let letter = control.map_or(OTHER, |(_, control)| letter(control.kind));
        let before = outer.map_or(0, |outer| {
            numbered(outer, letter).take_while(|(at, _)| *at < owner.offset).count()
        });
        address.inside.push(Inside {
            letter,
            number: before,
            place: control.map_or(Some(Place::List(list)), |(_, control)| place_of(control, list)),
            paragraph: path.index(),
        });
        address
    }

    pub fn at(document: &Document, position: &Position) -> Address {
        Address {
            offset: Some(position.offset),
            ..Address::of(document, &position.path)
        }
    }

    /// 이 문서에서 주소가 가리키는 문단. 없으면 무엇이 있는지 말한다.
    pub fn resolve(&self, document: &Document) -> Result<ParagraphPath, String> {
        let sections = &document.sections;
        let section = sections
            .get(self.section)
            .ok_or_else(|| format!("구역은 {}개다", sections.len()))?;
        let mut path = ParagraphPath::body(self.section, self.paragraph);
        let mut paragraph = pick(&section.paragraphs, self.paragraph)?;
        for step in &self.inside {
            let Some((offset, control)) = numbered(paragraph, step.letter).nth(step.number) else {
                let count = numbered(paragraph, step.letter).count();
                return Err(format!(
                    "{}에 든 것: {} {count}개",
                    Address::of(document, &path),
                    name(step.letter)
                ));
            };
            let list = step.find(control)?;
            path = ParagraphPath::inside(&Position { path, offset }, list, step.paragraph);
            paragraph = pick(&control.lists[list].paragraphs, step.paragraph)?;
        }
        Ok(path)
    }
}

fn pick(paragraphs: &[Arc<Paragraph>], index: usize) -> Result<&Arc<Paragraph>, String> {
    paragraphs
        .get(index)
        .ok_or_else(|| format!("여기의 문단은 {}개다", paragraphs.len()))
}

impl Inside {
    /// 가리키는 글이 컨트롤의 몇 번째 목록인가
    fn find(&self, control: &Control) -> Result<usize, String> {
        let table = control.table.as_deref();
        let size = table.map(|table| format!("이 표는 {}행 {}열이다", table.rows, table.columns));
        let count = control.lists.len();
        match self.place {
            Some(Place::Cell(row, column)) => {
                let table = table.ok_or_else(|| match control.kind {
                    ControlKind::Table => format!("칸의 자리를 읽지 못한 표다. b1에서 b{count}까지로 가리킨다"),
                    _ => "표가 아니다".into(),
                })?;
                let cell = u16::try_from(row).ok().zip(u16::try_from(column).ok());
                cell.and_then(|(row, column)| table.cell_at(row, column))
                    .filter(|list| *list < count)
                    .ok_or_else(|| size.unwrap_or_default())
            }
            Some(Place::List(list)) if list < count => Ok(list),
            Some(Place::Caption) => first_caption(control).ok_or_else(|| "캡션이 없다".into()),
            None if count > 0 && place_of(control, 0).is_none() => Ok(0),
            None if size.is_some() => Err(format!("표의 칸을 r2c3처럼 적는다. {}", size.unwrap_or_default())),
            _ => {
                let caption = first_caption(control).map_or("", |_| ". 캡션은 `caption`으로 부른다");
                Err(format!("그 안의 글은 {count}개다{caption}"))
            }
        }
    }
}

/// `list`번째 목록을 부르는 말. `Inside::find`가 같은 목록으로 되돌린다.
fn place_of(control: &Control, list: usize) -> Option<Place> {
    if control.lists.get(list).is_some_and(|own| own.role == ListRole::Caption) {
        // 캡션이 여럿인 개체도 있다.
        let first = first_caption(control) == Some(list);
        return Some(if first { Place::Caption } else { Place::List(list) });
    }
    if let Some(table) = &control.table {
        // 깨진 표에서는 두 칸이 한 자리를 덮기도 한다.
        let own = table.cells.get(list);
        let own = own.filter(|cell| table.cell_at(cell.row, cell.column) == Some(list));
        return Some(own.map_or(Place::List(list), |cell| {
            Place::Cell(cell.row.into(), cell.column.into())
        }));
    }
    (list > 0 || control.kind == ControlKind::Table).then_some(Place::List(list))
}

fn first_caption(control: &Control) -> Option<usize> {
    control.lists.iter().position(|list| list.role == ListRole::Caption)
}

const OTHER: char = 'x';

fn letter(kind: ControlKind) -> char {
    match kind {
        ControlKind::Table => 't',
        ControlKind::Shape => 'o',
        ControlKind::Equation => 'e',
        ControlKind::Note => 'n',
        ControlKind::HeaderFooter => 'h',
        ControlKind::SectionStart => 'm',
        _ => OTHER,
    }
}

fn name(letter: char) -> &'static str {
    match letter {
        't' => "표",
        'o' => "그림·도형",
        'e' => "수식",
        'n' => "각주·미주",
        'h' => "머리말·꼬리말",
        'm' => "바탕쪽",
        _ => "글을 품은 다른 것",
    }
}

/// 문단에 놓인 것 가운데 `letter`로 세는 것들. 그 밖의 것은 책갈피처럼 글이 없는 것이 섞여 있고 구역 정의는 바탕쪽이 없을 때가 많아, 글을 품은 것만 센다.
fn numbered(paragraph: &Paragraph, letter: char) -> impl Iterator<Item = (usize, &Arc<Control>)> {
    let counts = move |control: &Control| ![OTHER, 'm'].contains(&letter) || !control.lists.is_empty();
    paragraph
        .controls()
        .filter(move |(_, control)| self::letter(control.kind) == letter && counts(control))
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "s{}/p{}", self.section + 1, self.paragraph + 1)?;
        for step in &self.inside {
            write!(f, "/{}{}", step.letter, step.number + 1)?;
            match step.place {
                Some(Place::Cell(row, column)) => write!(f, "/r{}c{}", row + 1, column + 1)?,
                Some(Place::List(list)) => write!(f, "/b{}", list + 1)?,
                Some(Place::Caption) => write!(f, "/caption")?,
                None => {}
            }
            write!(f, "/p{}", step.paragraph + 1)?;
        }
        self.offset.map_or(Ok(()), |offset| write!(f, "@{offset}"))
    }
}

impl FromStr for Address {
    type Err = AddressError;

    fn from_str(text: &str) -> Result<Address, AddressError> {
        parse(text).ok_or_else(|| AddressError(text.to_owned()))
    }
}

fn parse(text: &str) -> Option<Address> {
    let (place, offset) = match text.split_once('@') {
        Some((place, offset)) => (place, Some(number(offset)?)),
        None => (text, None),
    };
    let mut parts = place.split('/');
    let mut address = Address {
        section: ordinal(parts.next()?, 's')?,
        paragraph: ordinal(parts.next()?, 'p')?,
        inside: vec![],
        offset,
    };
    while let Some(part) = parts.next() {
        let letter = part.chars().next().filter(|letter| "toenhmx".contains(*letter))?;
        let mut next = parts.next()?;
        let place = parse_place(next);
        if place.is_some() {
            next = parts.next()?;
        }
        address.inside.push(Inside {
            letter,
            number: ordinal(part, letter)?,
            place,
            paragraph: ordinal(next, 'p')?,
        });
    }
    Some(address)
}

fn parse_place(part: &str) -> Option<Place> {
    if part == "caption" {
        return Some(Place::Caption);
    }
    if let Some(list) = ordinal(part, 'b') {
        return Some(Place::List(list));
    }
    let column = part.find('c')?;
    Some(Place::Cell(
        ordinal(&part[..column], 'r')?,
        ordinal(&part[column..], 'c')?,
    ))
}

/// `p12`에서 11. 1부터 세므로 0은 틀린 주소다.
fn ordinal(part: &str, letter: char) -> Option<usize> {
    number(part.strip_prefix(letter)?)?.checked_sub(1)
}

/// `parse`는 "+5"와 "05"도 받는다. 한 곳을 부르는 글이 여럿이 되지 않게 우리가 적는 꼴만 받는다.
fn number(text: &str) -> Option<usize> {
    let number: usize = text.parse().ok()?;
    (number.to_string() == text).then_some(number)
}

/// 문단에 놓인 개체 하나를 가리키는 글: `s1/p12/t1`(그 문단의 첫 표), `s1/p12/o2`(둘째 그림·도형), `s1/p12/n1`(첫 각주)
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String", extend("pattern" = r"^s[1-9][0-9]*/p[1-9][0-9]*(/[toenhmx][1-9][0-9]*(/(r[1-9][0-9]*c[1-9][0-9]*|b[1-9][0-9]*|caption))?/p[1-9][0-9]*)*/[toenhmx][1-9][0-9]*$", "examples" = ["s1/p12/t1", "s1/p12/o1"]))]
pub struct ObjectAddress {
    paragraph: Address,
    letter: char,
    number: usize,
}

impl ObjectAddress {
    /// 이 문서에서 글자 자리 `at`에 놓인 것의 주소. 거기 개체가 없으면 `None`이다.
    pub fn of(document: &Document, at: &Position) -> Option<ObjectAddress> {
        let paragraph = document.paragraph(&at.path)?;
        let (_, control) = paragraph.controls().find(|(own, _)| *own == at.offset)?;
        let letter = letter(control.kind);
        let number = numbered(paragraph, letter).position(|(own, _)| own == at.offset)?;
        Some(ObjectAddress {
            paragraph: Address::of(document, &at.path),
            letter,
            number,
        })
    }

    /// 개체가 놓인 글자 자리. 없으면 무엇이 있는지 말한다.
    pub fn resolve(&self, document: &Document) -> Result<Position, String> {
        let path = self.paragraph.resolve(document)?;
        let paragraph = document.paragraph(&path).ok_or("없는 문단이다")?;
        let found = numbered(paragraph, self.letter).nth(self.number);
        let (offset, _) = found.ok_or_else(|| {
            let count = numbered(paragraph, self.letter).count();
            format!("{}에 든 것: {} {count}개", self.paragraph, name(self.letter))
        })?;
        Ok(Position { path, offset })
    }
}

impl fmt::Display for ObjectAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}{}", self.paragraph, self.letter, self.number + 1)
    }
}

impl TryFrom<String> for ObjectAddress {
    type Error = String;
    fn try_from(text: String) -> Result<Self, String> {
        let parse = || {
            let (paragraph, last) = text.rsplit_once('/')?;
            let letter = last.chars().next().filter(|letter| "toenhmx".contains(*letter))?;
            let paragraph: Address = paragraph.parse().ok()?;
            paragraph.offset.is_none().then_some(ObjectAddress {
                paragraph,
                letter,
                number: ordinal(last, letter)?,
            })
        };
        parse().ok_or_else(|| {
            format!("개체의 주소 `{text}`의 꼴이 틀렸다. `s1/p12/t1`(그 문단에 든 첫 표), `s1/p12/o1`(첫 그림·도형), `s1/p12/e1`(첫 수식), `s1/p12/n1`(첫 각주·미주)처럼 쓴다")
        })
    }
}

impl From<ObjectAddress> for String {
    fn from(address: ObjectAddress) -> String {
        address.to_string()
    }
}

/// 표의 칸들: `r2c3`(2행 3열), `r1c1:r2c3`(두 칸을 모서리로 하는 네모)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String", extend("pattern" = r"^r[1-9][0-9]*c[1-9][0-9]*(:r[1-9][0-9]*c[1-9][0-9]*)?$", "examples" = ["r2c3", "r1c1:r2c3"]))]
pub struct CellRange {
    /// 줄과 칸. 0부터다.
    pub(crate) first: (usize, usize),
    pub(crate) last: (usize, usize),
}

impl CellRange {
    /// 0부터 센 줄과 칸에서 시작하는 칸이 이 범위에 드는가
    pub fn holds(&self, row: usize, column: usize) -> bool {
        (self.first.0..=self.last.0).contains(&row) && (self.first.1..=self.last.1).contains(&column)
    }
}

impl TryFrom<String> for CellRange {
    type Error = String;
    fn try_from(text: String) -> Result<Self, String> {
        let cell = |part: &str| match parse_place(part)? {
            Place::Cell(row, column) => Some((row, column)),
            _ => None,
        };
        let (first, last) = text.split_once(':').unwrap_or((&text, &text));
        let range = cell(first)
            .zip(cell(last))
            .map(|(first, last)| CellRange { first, last });
        range.ok_or_else(|| {
            format!("칸의 범위 `{text}`의 꼴이 틀렸다. `r2c3`(2행 3열), `r1c1:r2c3`(1행 1열에서 2행 3열까지)처럼 쓴다")
        })
    }
}

impl From<CellRange> for String {
    fn from(CellRange { first, last }: CellRange) -> String {
        let cell = |(row, column): (usize, usize)| format!("r{}c{}", row + 1, column + 1);
        match first == last {
            true => cell(first),
            false => format!("{}:{}", cell(first), cell(last)),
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
