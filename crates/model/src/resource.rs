//! 문서에 든 이진 자료. 그림과 OLE 개체가 `ResourceId`로 가리킨다.

use crate::source_token::SourceToken;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resource {
    /// 점 없는 소문자 확장자. 내용과 다르게 적힌 파일이 있어 형식은 내용으로 알아본다.
    pub extension: String,
    pub data: ResourceData,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResourceData {
    /// 원본에 있다. 큰 그림이 많은 문서가 있어 열 때 풀지 않고, 쓸 때 원본 저장소에서 읽는다.
    Stored(SourceToken),
    New(Arc<[u8]>),
    /// 문서에 넣지 않고 가리키기만 하는 파일의 경로
    Linked(String),
    /// 목록에는 있는데 문서에 내용이 없다.
    Missing,
}
