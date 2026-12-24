//! 저절로 매기는 번호와, 쪽마다 되풀이하는 것(쪽 번호, 머리말, 꼬리말)을 정하는 컨트롤

use crate::frame::Align;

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
