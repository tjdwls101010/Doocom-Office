use std::cmp::Ordering;

/// 문단 하나를 가리키는 길. 문서가 바뀌면 뜻도 바뀌므로 오래 들고 있지 않는다.
///
/// 문단은 목록에 차례로 놓인다. 구역의 본문이 목록 하나이고, 본문 속 컨트롤도 자기 목록을 갖는다(표의 칸마다 하나, 글상자, 각주). 길은 본문에서 시작해 컨트롤이 놓인 글자 자리를 거쳐 들어간다.
///
/// 크기 비교는 문서에 나오는 순서다.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ParagraphPath {
    section: usize,
    /// 구역 본문에서 몇 번째 문단인가
    body: usize,
    inside: Vec<Slot>,
}

/// 문단 속 컨트롤의 목록 하나와 그 안의 문단
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Slot {
    /// 바깥 문단에서 컨트롤이 놓인 글자 자리
    offset: usize,
    /// 컨트롤의 몇 번째 목록인가
    list: usize,
    index: usize,
}

/// 문단 안의 글자 사이 한 곳. `offset`은 UTF-16 단위이고, 컨트롤도 한 칸이다.
///
/// 크기 비교는 문서에 나오는 순서다. 표 안의 자리는 표가 놓인 글자의 바로 뒤, 그 표 다음 글자의 앞이다.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Position {
    pub path: ParagraphPath,
    pub offset: usize,
}

impl ParagraphPath {
    /// 구역 본문의 문단. 모두 0부터 센다.
    pub fn body(section: usize, index: usize) -> Self {
        ParagraphPath {
            section,
            body: index,
            inside: vec![],
        }
    }

    /// `owner`에 놓인 컨트롤의 `list`번째 목록에 있는 문단
    pub fn inside(owner: &Position, list: usize, index: usize) -> Self {
        let mut path = owner.path.clone();
        path.inside.push(Slot {
            offset: owner.offset,
            list,
            index,
        });
        path
    }

    pub fn section(&self) -> usize {
        self.section
    }

    /// 자기 목록에서 몇 번째 문단인가
    pub fn index(&self) -> usize {
        self.inside.last().map_or(self.body, |slot| slot.index)
    }

    /// 같은 목록의 다른 문단
    pub fn with_index(&self, index: usize) -> Self {
        let mut path = self.clone();
        match path.inside.last_mut() {
            Some(slot) => slot.index = index,
            None => path.body = index,
        }
        path
    }

    /// 같은 곳인데 바깥의 본문 문단만 다른 것
    pub fn with_body(&self, section: usize, index: usize) -> Self {
        ParagraphPath {
            section,
            body: index,
            inside: self.inside.clone(),
        }
    }

    /// 바깥에 있는 본문 문단이 구역에서 몇 번째인가
    pub fn body_index(&self) -> usize {
        self.body
    }

    pub fn same_list(&self, other: &ParagraphPath) -> bool {
        // 마지막 순번만 다르면 같은 목록이다.
        self.inside.len() == other.inside.len() && self.with_index(0) == other.with_index(0)
    }

    pub fn is_body(&self) -> bool {
        self.inside.is_empty()
    }

    /// 이 문단이 든 컨트롤의 자리와, 그 컨트롤의 몇 번째 목록인지. 본문의 문단이면 `None`이다.
    pub fn owner(&self) -> Option<(Position, usize)> {
        let mut path = self.clone();
        let slot = path.inside.pop()?;
        Some((
            Position {
                path,
                offset: slot.offset,
            },
            slot.list,
        ))
    }
}

impl Position {
    /// 바깥에서 안으로 들어가며 만나는 순번들. 이 차례로 비교하면 문서에 나오는 순서가 된다.
    fn steps(&self) -> impl Iterator<Item = usize> + '_ {
        let inside = self
            .path
            .inside
            .iter()
            .flat_map(|slot| [slot.offset, slot.list, slot.index]);
        [self.path.section, self.path.body]
            .into_iter()
            .chain(inside)
            .chain([self.offset])
    }
}

impl Ord for Position {
    fn cmp(&self, other: &Self) -> Ordering {
        self.steps().cmp(other.steps())
    }
}

impl PartialOrd for Position {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
