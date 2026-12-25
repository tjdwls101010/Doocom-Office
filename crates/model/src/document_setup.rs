//! 구역이 아니라 문서 전체에 하나뿐인 설정

use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocumentSetup {
    pub first_numbers: FirstNumbers,
    pub compatibility: Compatibility,
    /// 사용자가 정한 금칙 글자. 없으면 한글의 기본 목록을 쓴다.
    ///
    /// 성진: 두 형식 사이에서 옮기기만 하고 줄 나눔은 이것을 보지 않는다. 목록이 다른 문서에서 줄이 어긋나는 것이 드러나면 줄 나눔이 읽게 한다.
    pub forbidden: Option<Arc<ForbiddenCharacters>>,
}

/// 문서의 처음에 쓰는 번호. 구역이 시작 번호를 따로 정하면 그것이 앞선다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirstNumbers {
    pub page: u16,
    pub footnote: u16,
    pub endnote: u16,
    pub figure: u16,
    pub table: u16,
    pub equation: u16,
}

impl Default for FirstNumbers {
    fn default() -> Self {
        FirstNumbers {
            page: 1,
            footnote: 1,
            endnote: 1,
            figure: 1,
            table: 1,
            equation: 1,
        }
    }
}

/// 어느 프로그램의 조판에 맞춘 문서인가
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Compatibility {
    /// 지금의 한글
    #[default]
    Current,
    Hangul2007,
    Word,
}

/// 파일에 적힌 차례대로의 네 목록. 셋째는 줄의 처음에, 넷째는 줄의 끝에 오지 못하는 글자들이다. 앞의 둘은 뜻을 모르고, 글자가 든 문서도 보지 못했다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ForbiddenCharacters(pub [String; 4]);
