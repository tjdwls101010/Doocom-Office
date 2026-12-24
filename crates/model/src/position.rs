/// 본문이나 컨트롤 안의 문단 하나를 가리키는 길. 문서가 바뀌면 뜻도 바뀌므로 오래 들고 있지 않는다.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ParagraphPath {
    pub section: usize,
    /// 구역 본문에서 몇 번째 문단인가
    pub paragraph: usize,
}

/// 문단 안의 글자 사이 한 곳. `offset`은 UTF-16 단위이고, 컨트롤도 한 칸이다.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Position {
    pub path: ParagraphPath,
    pub offset: usize,
}
