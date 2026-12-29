//! 대화가 지금까지 붙인 자료를 쥐는 곳. 붙인 뒤로 그 대화가 끝날 때까지 AI가 이름으로 부를 수 있다. 메모리에만 있다.

use crate::attachment::Attachment;

/// 오래 붙인 것부터다. 이름이 같은 것은 하나뿐이다.
#[derive(Clone, Default)]
pub(crate) struct Shelf(Vec<Attachment>);

impl Shelf {
    pub fn all(&self) -> &[Attachment] {
        &self.0
    }

    /// 이번에 붙인 것들을 더한다. 이름이 같으면 뒤의 것이 갈음한다. 합쳐 `limit`바이트를 넘으면 앞에서 붙인 것만 오래된 차례로 버리고 그 이름을 준다.
    pub fn add(&mut self, new: &[Attachment], limit: u64) -> Vec<String> {
        self.0.retain(|own| !new.iter().any(|new| new.name == own.name));
        let mut total: u64 = self.0.iter().chain(new).map(|own| own.size).sum();
        let mut shed = vec![];
        while total > limit && !self.0.is_empty() {
            let old = self.0.remove(0);
            total -= old.size;
            shed.push(old.name);
        }
        self.0.extend_from_slice(new);
        shed
    }

    /// 이 자료를 뺀다. 이름이 아니라 붙인 그것을 본다: 이름이 같은 새것이 갈음했으면 뺄 것이 없다.
    pub fn remove(&mut self, own: &Attachment) -> bool {
        let count = self.0.len();
        self.0.retain(|kept| !kept.is_same(own));
        self.0.len() < count
    }
}
