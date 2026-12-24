//! 저절로 매기는 번호와, 쪽마다 되풀이하는 것(쪽 번호, 머리말, 꼬리말)을 정하는 컨트롤

use crate::{frame::Align, table::CellAlignment};

/// 번호를 세는 갈래
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NumberKind {
    #[default]
    Page,
    Footnote,
    Endnote,
    Figure,
    Table,
    Equation,
    /// 문서의 전체 쪽수
    TotalPages,
}

/// 번호의 꼴
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NumberFormat {
    /// `ParaHead::number_kind`와 같은 번호다(0은 1, 2, 3).
    pub number_kind: u8,
    /// 꼴이 사용자 기호일 때 되풀이할 글자
    pub symbol: Option<char>,
    /// 번호 앞뒤의 장식 글자
    pub prefix: Option<char>,
    pub suffix: Option<char>,
    /// 각주 내용의 번호를 위 첨자로 쓴다.
    pub superscript: bool,
}

/// 글 속에서 번호가 나타나는 자리
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AutoNumber {
    pub kind: NumberKind,
    /// 저장할 때의 번호. 다시 매기면 바뀐다.
    pub number: u16,
    pub format: NumberFormat,
}

/// 여기서부터 이 갈래의 번호를 `number`로 다시 센다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NewNumber {
    pub kind: NumberKind,
    pub number: u16,
}

/// 쪽 번호를 쪽의 어디에 어떤 꼴로 놓는가
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageNumber {
    /// 없으면 쪽 번호를 놓지 않는다.
    pub place: Option<PageNumberPlace>,
    /// `NumberFormat::number_kind`와 같은 번호다.
    pub number_kind: u8,
    /// 번호의 양옆에 붙이는 줄표
    pub dash: Option<char>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageNumberPlace {
    pub edge: PageEdge,
    pub align: Align,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageEdge {
    Top,
    Bottom,
}

/// 이 컨트롤이 있는 쪽에서 감추는 것들
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hidden {
    pub header: bool,
    pub footer: bool,
    pub master_page: bool,
    pub border: bool,
    pub background: bool,
    pub page_number: bool,
}

/// 머리말이나 꼬리말이 쓰이는 곳. 글은 `ListRole::HeaderFooter`인 목록에 있다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeaderFooter {
    /// 위면 머리말, 아래면 꼬리말이다.
    pub edge: PageEdge,
    pub pages: Pages,
    /// 글이 머리말이나 꼬리말 영역의 어디에 붙는가
    pub vertical_alignment: CellAlignment,
}

/// 쪽 번호로 나눈 쪽의 갈래
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pages {
    /// 양쪽
    #[default]
    Every,
    Even,
    Odd,
}

/// 바탕쪽 하나가 쓰이는 곳. 글은 구역 정의의 `ListRole::MasterPage`인 목록에 있다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MasterPage {
    pub pages: MasterPages,
    /// 마지막 쪽이나 임의 쪽의 것을 그 쪽의 원래 바탕쪽과 겹쳐 놓는다. 아니면 대신한다.
    pub overlaps: bool,
    /// 본문의 글보다 앞에 놓는다.
    pub in_front: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MasterPages {
    #[default]
    Every,
    Even,
    Odd,
    /// 구역의 마지막 쪽
    Last,
    /// 구역에서 이 번째 쪽(임의 쪽)
    At(u16),
}

/// 번호 꼴 `kind`로 적은 `number`. 꼴에 없는 큰 수와 0은 아라비아 숫자로 적는다.
///
/// 사용자 기호(0x80, 0x81)는 글자를 따로 받아 되풀이해야 하므로 여기서 다루지 않는다.
pub fn number_text(kind: u8, number: u32) -> String {
    let from = |first: char, count: u32| -> Option<String> {
        let index = number.checked_sub(1).filter(|index| *index < count)?;
        char::from_u32(first as u32 + index).map(String::from)
    };
    let of = |letters: &str| -> Option<String> {
        let index = number.checked_sub(1)?;
        letters.chars().nth(index as usize).map(String::from)
    };
    let own = match kind {
        1 => from('①', 20)
            .or_else(|| {
                number
                    .checked_sub(20)
                    .filter(|n| (1..=15).contains(n))
                    .and_then(|n| char::from_u32('㉑' as u32 + n - 1))
                    .map(String::from)
            })
            .or_else(|| {
                number
                    .checked_sub(35)
                    .filter(|n| (1..=15).contains(n))
                    .and_then(|n| char::from_u32('㊱' as u32 + n - 1))
                    .map(String::from)
            }),
        2 => roman(number),
        3 => roman(number).map(|text| text.to_lowercase()),
        4 => letters(number, 'A'),
        5 => letters(number, 'a'),
        6 => from('Ⓐ', 26),
        7 => from('ⓐ', 26),
        8 => of(SYLLABLES),
        9 => from('㉮', 14),
        10 => of(JAMO),
        11 => from('㉠', 14),
        12 => counted(number, "일이삼사오육칠팔구", "십백천"),
        13 => counted(number, "一二三四五六七八九", "十百千"),
        14 => from('㊀', 10),
        15 => of("갑을병정무기경신임계"),
        16 => of("甲乙丙丁戊己庚辛壬癸"),
        0x84 => Some(format!("{number:02}")),
        _ => None,
    };
    own.unwrap_or_else(|| number.to_string())
}

const SYLLABLES: &str =
    "가나다라마바사아자차카타파하거너더러머버서어저처커터퍼허고노도로모보소오조초코토포호구누두루무부수우주추쿠투푸후";
const JAMO: &str = "ㄱㄴㄷㄹㅁㅂㅅㅇㅈㅊㅋㅌㅍㅎ";

/// A~Z 다음은 AA, AB로 잇는다.
fn letters(number: u32, first: char) -> Option<String> {
    let mut left = number;
    let mut out = vec![];
    while left > 0 {
        left -= 1;
        out.push(char::from_u32(first as u32 + left % 26)?);
        left /= 26;
    }
    (!out.is_empty()).then(|| out.into_iter().rev().collect())
}

fn roman(number: u32) -> Option<String> {
    const PARTS: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut left = Some(number).filter(|number| (1..4000).contains(number))?;
    let mut out = String::new();
    for (value, text) in PARTS {
        while left >= value {
            out.push_str(text);
            left -= value;
        }
    }
    Some(out)
}

/// 말로 읽는 수. `digits`는 1부터 9까지, `places`는 십, 백, 천이다.
fn counted(number: u32, digits: &str, places: &str) -> Option<String> {
    Some(number).filter(|number| (1..10_000).contains(number))?;
    let mut out = String::new();
    for place in (0..4).rev() {
        let digit = number / 10_u32.pow(place) % 10;
        if digit == 0 {
            continue;
        }
        // 십, 백, 천 앞의 일은 읽지 않는다.
        if digit > 1 || place == 0 {
            out.extend(digits.chars().nth(digit as usize - 1));
        }
        out.extend(
            place
                .checked_sub(1)
                .and_then(|place| places.chars().nth(place as usize)),
        );
    }
    Some(out)
}
