//! 파일을 열고 저장할 때 형식 crate와 `engine`이 주고받는, 파일 형식에 매이지 않는 말들

use std::collections::BTreeMap;

/// 읽을 때 원본에 있던 것의 목록. 저장할 때 하나씩 대조해, 읽으면서 놓친 것이 "손실 0"으로 보이지 않게 한다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inventory {
    pub items: BTreeMap<String, usize>,
}

impl Inventory {
    pub fn add(&mut self, name: impl Into<String>) {
        *self.items.entry(name.into()).or_default() += 1;
    }
}

/// 저장하면서 원본의 것들이 어떻게 됐는지
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveReport {
    /// 원본 바이트 그대로 둔 것의 수
    pub preserved: usize,
    /// 뜻을 지키며 새로 쓴 것
    pub rewritten: Vec<String>,
    /// 사용자가 지워서 없어진 것
    pub removed: Vec<String>,
    /// 담지 못해 없어진 것. 비어 있지 않으면 사용자에게 알리고 허락을 받아야 한다.
    pub lost: Vec<String>,
}
