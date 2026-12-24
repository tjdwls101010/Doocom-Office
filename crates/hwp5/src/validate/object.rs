//! 그리기 개체: 개체 요소와 그 아래의 개체 레코드

use super::body::{Checking, name_at, short};
use crate::record::{LIST_HEADER, u32_at};

const SHAPE_COMPONENT: u16 = 76;
const OLE: u16 = 84;
const PICTURE: u16 = 85;
/// 개체 요소의 이름과, 바로 아래에 하나 있는 그 개체의 레코드. 묶음(`$con`)은 옛 문서에 자기 레코드가 없어 뺀다.
const COMPONENTS: [(&[u8; 4], u16); 10] = [
    (b"$lin", 78),
    (b"$col", 78),
    (b"$rec", 79),
    (b"$ell", 80),
    (b"$arc", 81),
    (b"$pol", 82),
    (b"$cur", 83),
    (b"$ole", OLE),
    (b"$pic", PICTURE),
    (b"$tat", 90),
];

impl Checking<'_> {
    /// `depth`는 이 요소를 품은 묶음의 수다.
    pub fn component(&mut self, at: usize, depth: usize) {
        let data = self.nodes[at].data;
        let children = self.nodes[at].children.clone();
        self.report(data.len() >= 196, "레코드의 길이", at, || {
            format!("개체 요소가 {}바이트", data.len())
        });
        let name = name_at(data, 0);
        let expected = COMPONENTS.iter().find(|(own, _)| **own == name);
        if let Some((_, expected)) = expected {
            let known = |tag: &u16| COMPONENTS.iter().any(|(_, own)| own == tag);
            let tags: Vec<u16> = self.tags(&children).into_iter().filter(known).collect();
            self.report(tags == [*expected], "개체 요소의 레코드", at, || {
                format!("{}의 하위 레코드 {tags:?}", String::from_utf8_lossy(&name))
            });
        }
        // 짧은 것은 위에서 이미 말했다.
        if data.len() < 196 {
            return;
        }
        // 맨 바깥 요소만 이름을 두 번 적는다.
        let own = data.get(if depth == 0 { 8 } else { 4 }..).unwrap_or_default();
        let twice = depth > 0 || data.get(..4) == data.get(4..8);
        let pairs = short(own, 42);
        let written = short(own, 8);
        self.report(
            twice && written == depth && pairs > depth,
            "개체 요소의 깊이",
            at,
            || format!("{depth}겹 안에 있는데 {written}겹이라 적혀 있고 행렬은 {pairs}짝이다"),
        );
        let rest = own.get(44 + 48 * (1 + 2 * pairs)..);
        self.report(rest.is_some(), "레코드의 길이", at, || {
            format!("행렬 {pairs}짝이 {}바이트에 들어가지 않는다", data.len())
        });
        if &name == b"$con" {
            self.group(at, rest.unwrap_or_default(), &children);
        }
        let texts = self.tags(&children).iter().filter(|tag| **tag == LIST_HEADER).count();
        let is_drawn = matches!(
            &name,
            b"$lin" | b"$col" | b"$rec" | b"$ell" | b"$arc" | b"$pol" | b"$cur"
        );
        let marked = usize::from(u32_at(own, 28).unwrap_or(0) >> 24 & 1 != 0);
        self.report(!is_drawn || marked == texts, "글상자의 표시", at, || {
            format!("표시는 {marked}이고 글은 {texts}개다")
        });
        for child in children {
            if expected.is_some_and(|(_, tag)| *tag == self.nodes[child].tag) {
                self.detail(child, &name);
            }
        }
    }

    /// 안의 개체의 수, 파일에 적힌 차례의 이름들, 있으면 고유 번호
    fn group(&mut self, at: usize, rest: &[u8], children: &[usize]) {
        let own = children.iter().filter(|at| self.nodes[**at].tag == SHAPE_COMPONENT);
        let names: Vec<[u8; 4]> = own.map(|at| name_at(self.nodes[*at].data, 0)).collect();
        let count = short(rest, 0);
        let written: Vec<[u8; 4]> = (0..count).map(|index| name_at(rest, 2 + index * 4)).collect();
        let whole = [2, 6].contains(&(rest.len() as isize - count as isize * 4));
        self.report(whole && written == names, "묶음의 목록", at, || {
            format!("{count}개라 적혀 있고 안의 개체는 {}개다", names.len())
        });
    }

    fn detail(&mut self, at: usize, parent: &[u8; 4]) {
        let data = self.nodes[at].data;
        let count = |at: usize| u32_at(data, at).unwrap_or(0) as usize;
        let expected = match self.nodes[at].tag {
            78 if parent == b"$lin" => 20,
            78 => count(36).saturating_mul(10).saturating_add(44),
            79 => 33,
            80 => 60,
            81 => 25,
            82 => count(0).saturating_mul(8).saturating_add(8),
            83 => count(0).saturating_mul(9).saturating_add(7),
            _ => data.len(),
        };
        self.report(data.len() == expected, "레코드의 길이", at, || {
            format!("도형이 {}바이트인데 {expected}바이트여야 한다", data.len())
        });
        let place = match self.nodes[at].tag {
            PICTURE => 71,
            OLE => 12,
            _ => return,
        };
        if self.report(data.len() >= place + 2, "레코드의 길이", at, || {
            format!("{}바이트", data.len())
        }) {
            let binaries = self.tables.binaries;
            self.one_based("개체가 가리키는 그림", at, short(data, place), binaries);
        }
    }
}
