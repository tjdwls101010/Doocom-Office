//! 문서를 바꾸는 가장 작은 걸음과, 바뀐 뒤의 자리 찾기
//!
//! 모든 명령은 이 걸음들로 문서를 바꾼다. 걸음을 기록해 두면 커서, 스크립트의 주소, 결과 보고가 모두 같은 방법으로 새 자리를 찾는다.

use crate::position::{ParagraphPath, Position};
use std::cmp::Ordering;

/// 걸음의 `path`는 그 걸음을 밟기 전 문서에서의 길이다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// 한 문단 안에서 `at`부터 `removed`만큼을 `inserted`만큼으로 바꿨다.
    Text {
        path: ParagraphPath,
        at: usize,
        removed: usize,
        inserted: usize,
    },
    /// 문단을 `at`에서 둘로 나눴다.
    Split { path: ParagraphPath, at: usize },
    /// `path`의 다음 문단을 `path`의 끝(`at`)에 이었다.
    Join { path: ParagraphPath, at: usize },
    /// 문단을 통째로 지웠다.
    Remove { path: ParagraphPath },
    /// 새 문단 `count`개를 `path`의 앞에 끼웠다.
    Insert { path: ParagraphPath, count: usize },
    /// `from`부터 문단 `count`개를 통째로 들어내 `to`의 앞에 놓았다. `to`는 들어낸 뒤의 자리다. 안에 든 것도 함께 간다.
    Move {
        from: ParagraphPath,
        count: usize,
        to: ParagraphPath,
    },
    /// 글은 그대로고 모양이나 안에 든 개체의 설정만 바꿨다.
    Format { path: ParagraphPath },
    /// 컨트롤 하나의 목록들을 다시 놓았다. 표에 줄을 끼우거나 칸을 합치면 칸의 순번이 달라진다.
    Lists { owner: Position, places: Vec<ListPlace> },
    /// 있던 컨트롤에 새 목록이 생겼다. 표에 끼운 칸이나 새 캡션이다. 목록마다의 순번과 문단 수이고, 있던 자리는 바뀌지 않는다.
    NewLists {
        owner: Position,
        lists: Vec<(usize, usize)>,
    },
    /// 본문의 이 문단부터를 새 구역으로 떼어 냈다.
    SplitSection { path: ParagraphPath },
    /// 다음 구역의 문단들을 이 구역의 끝에 이었다. `path`는 이은 문단이 처음 놓인 자리다.
    JoinSection { path: ParagraphPath },
}

/// 옛 목록이 간 곳
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListPlace {
    /// `list`번째 목록이 됐고, 그 앞에 다른 목록의 문단 `after`개가 있다.
    At {
        list: usize,
        after: usize,
    },
    /// 합쳐서 사라진 빈 목록이 남은 목록의 글 끝으로 갔다.
    End {
        list: usize,
        index: usize,
        offset: usize,
    },
    Gone,
}

/// 바뀐 문서에서의 자리
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Moved {
    To(Position),
    /// 가리키던 글이 지워졌다. 지워진 곳의 자리를 준다.
    Deleted(Position),
}

/// 자리에 글이 끼어들 때 앞에 남을지 뒤로 밀릴지
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Before,
    After,
}

impl Step {
    pub fn path(&self) -> &ParagraphPath {
        match self {
            Step::Text { path, .. }
            | Step::Split { path, .. }
            | Step::Join { path, .. }
            | Step::Remove { path }
            | Step::Insert { path, .. }
            | Step::Move { from: path, .. }
            | Step::Format { path }
            | Step::SplitSection { path }
            | Step::JoinSection { path } => path,
            Step::Lists { owner, .. } | Step::NewLists { owner, .. } => &owner.path,
        }
    }

    pub fn map(&self, position: &Position, side: Side) -> Moved {
        if let Step::SplitSection { path } = self {
            return Moved::To(Position {
                path: after_section_split(path, &position.path),
                offset: position.offset,
            });
        }
        if let Step::JoinSection { path } = self {
            return Moved::To(Position {
                path: after_section_join(path, &position.path),
                offset: position.offset,
            });
        }
        if let Step::Move { from, count, to } = self {
            return Moved::To(Position {
                path: after_move(&position.path, from, *count, to),
                offset: position.offset,
            });
        }
        if self.path().same_list(&position.path) {
            return self.map_in_list(position, side);
        }
        // 다른 목록에서 일어난 일은 이 목록이 든 컨트롤의 자리만 바꾼다.
        let Some((owner, list)) = position.path.owner() else {
            return Moved::To(position.clone());
        };
        let (list, index, offset) = match self {
            Step::Lists { owner: own, places } if *own == owner => match places.get(list) {
                Some(ListPlace::At { list, after }) => (*list, position.path.index() + *after, position.offset),
                Some(ListPlace::End { list, index, offset }) => (*list, *index, *offset),
                _ => return Moved::Deleted(owner),
            },
            _ => (list, position.path.index(), position.offset),
        };
        match self.map_character(&owner) {
            Moved::To(owner) => {
                let path = ParagraphPath::inside(&owner, list, index);
                Moved::To(Position { path, offset })
            }
            deleted => deleted,
        }
    }

    /// 글자 하나나 거기 놓인 컨트롤의 새 자리. 글자 사이가 아니라 글자를 따라가므로, 그 글자가 지워졌으면 지워진 것이다.
    pub fn map_character(&self, at_character: &Position) -> Moved {
        if let Step::Text { path, at, removed, .. } = self
            && *path == at_character.path
            && (*at..at + removed).contains(&at_character.offset)
        {
            return Moved::Deleted(Position {
                path: path.clone(),
                offset: *at,
            });
        }
        self.map(at_character, Side::After)
    }

    fn map_in_list(&self, position: &Position, side: Side) -> Moved {
        let Position { path, offset } = position.clone();
        let index = path.index();
        let to = |index: usize, offset| {
            Moved::To(Position {
                path: position.path.with_index(index),
                offset,
            })
        };
        let order = index.cmp(&self.path().index());
        match self {
            Step::Text {
                at, removed, inserted, ..
            } => {
                if order != Ordering::Equal || offset < *at || (offset == *at && (side == Side::Before || *removed > 0))
                {
                    to(index, offset)
                } else if offset >= at + removed {
                    to(index, offset - removed + inserted)
                } else {
                    Moved::Deleted(Position { path, offset: *at })
                }
            }
            Step::Split { at, .. } => {
                let after = offset > *at || (offset == *at && side == Side::After);
                match order {
                    Ordering::Less => to(index, offset),
                    Ordering::Equal if after => to(index + 1, offset - at),
                    Ordering::Equal => to(index, offset),
                    Ordering::Greater => to(index + 1, offset),
                }
            }
            Step::Join { path: above, at } => match order {
                Ordering::Greater if index == above.index() + 1 => to(above.index(), at + offset),
                Ordering::Greater => to(index - 1, offset),
                _ => to(index, offset),
            },
            Step::Remove { .. } => match order {
                Ordering::Less => to(index, offset),
                // 뒤 문단이 그 자리로 올라온다.
                Ordering::Equal => Moved::Deleted(Position { path, offset: 0 }),
                Ordering::Greater => to(index - 1, offset),
            },
            Step::Insert { count, .. } => match order {
                Ordering::Less => to(index, offset),
                _ => to(index + count, offset),
            },
            Step::Move { .. }
            | Step::Format { .. }
            | Step::Lists { .. }
            | Step::NewLists { .. }
            | Step::SplitSection { .. }
            | Step::JoinSection { .. } => to(index, offset),
        }
    }
}

/// 문단들을 옮긴 뒤의 길. 옮긴 문단의 안에 있었으면 함께 따라간다.
fn after_move(path: &ParagraphPath, from: &ParagraphPath, count: usize, to: &ParagraphPath) -> ParagraphPath {
    let index = path.index();
    if path.same_list(from) && (from.index()..from.index() + count).contains(&index) {
        return to.with_index(to.index() + index - from.index());
    }
    let inside = path.owner().map(|(owner, list)| {
        let owner = Position {
            path: after_move(&owner.path, from, count, to),
            offset: owner.offset,
        };
        ParagraphPath::inside(&owner, list, index)
    });
    // 들어낸 자리를 메우고, 놓은 자리를 벌린다. 바깥의 문단이 밀렸으면 이 목록을 부르는 길도 달라져 있다.
    let mut out = inside.unwrap_or_else(|| path.clone());
    if path.same_list(from) && index > from.index() {
        out = out.with_index(index - count);
    }
    if out.same_list(to) && out.index() >= to.index() {
        out = out.with_index(out.index() + count);
    }
    out
}

fn after_section_split(first: &ParagraphPath, path: &ParagraphPath) -> ParagraphPath {
    let (section, body) = (path.section(), path.body_index());
    match section.cmp(&first.section()) {
        Ordering::Less => path.clone(),
        Ordering::Equal if body < first.body_index() => path.clone(),
        Ordering::Equal => path.with_body(section + 1, body - first.body_index()),
        Ordering::Greater => path.with_body(section + 1, body),
    }
}

fn after_section_join(first: &ParagraphPath, path: &ParagraphPath) -> ParagraphPath {
    let (section, body) = (path.section(), path.body_index());
    match section.cmp(&(first.section() + 1)) {
        Ordering::Less => path.clone(),
        Ordering::Equal => path.with_body(first.section(), first.body_index() + body),
        Ordering::Greater => path.with_body(section - 1, body),
    }
}

/// 여러 걸음을 차례로 따라간다. 한 번 지워진 자리는 계속 지워진 자리다.
pub fn map_through(steps: &[Step], position: &Position, side: Side) -> Moved {
    follow(steps, position, |step, at| step.map(at, side))
}

/// 글자 자리 `position`에 놓인 컨트롤을 따라간다.
pub fn map_object_through(steps: &[Step], position: &Position) -> Moved {
    follow(steps, position, Step::map_character)
}

fn follow(steps: &[Step], position: &Position, map: impl Fn(&Step, &Position) -> Moved) -> Moved {
    let mut deleted = false;
    let mut at = position.clone();
    for step in steps {
        match map(step, &at) {
            Moved::To(moved) => at = moved,
            Moved::Deleted(moved) => {
                deleted = true;
                at = moved;
            }
        }
    }
    if deleted { Moved::Deleted(at) } else { Moved::To(at) }
}
