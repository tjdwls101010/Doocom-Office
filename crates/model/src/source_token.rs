use std::sync::atomic::{AtomicU32, Ordering};

/// 이 노드가 온 원본 조각의 이름표. 어떤 조각인지는 그 문서를 읽은 형식 crate만 안다.
///
/// 같은 원본에서는 먼저 발급한 것이 작다. 원본 저장소마다 번호가 달라서, 다른 문서에서 붙여 넣은 문단의 이름표를 엉뚱한 조각으로 푸는 일이 없다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SourceToken {
    store: u32,
    index: u32,
}

/// 문서 하나의 이름표를 차례로 발급한다. 형식 crate가 문서를 읽을 때 하나씩 만든다.
#[derive(Debug)]
pub struct SourceTokens {
    store: u32,
    next: u32,
}

impl SourceTokens {
    pub fn new() -> Self {
        static STORES: AtomicU32 = AtomicU32::new(0);
        SourceTokens {
            store: STORES.fetch_add(1, Ordering::Relaxed),
            next: 0,
        }
    }

    pub fn issue(&mut self) -> SourceToken {
        let token = SourceToken {
            store: self.store,
            index: self.next,
        };
        self.next += 1;
        token
    }

    /// `first`와 그 뒤에 발급한 이름표들
    pub fn since(&self, first: SourceToken) -> impl Iterator<Item = SourceToken> + use<> {
        let store = self.store;
        (first.index..self.next).map(move |index| SourceToken { store, index })
    }
}

impl Default for SourceTokens {
    fn default() -> Self {
        Self::new()
    }
}
