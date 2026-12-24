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
            Step::Text { path, .. } | Step::Split { path, .. } | Step::Join { path, .. } | Step::Remove { path } => {
                path
            }
        }
    }

    pub fn map(&self, position: &Position, side: Side) -> Moved {
        if self.path().same_list(&position.path) {
            return self.map_in_list(position, side);
        }
        // 다른 목록에서 일어난 일은 이 목록이 든 컨트롤의 자리만 바꾼다.
        let Some((owner, list)) = position.path.owner() else {
            return Moved::To(position.clone());
        };
        match self.map_character(&owner) {
            Moved::To(owner) => {
                let path = ParagraphPath::inside(&owner, list, position.path.index());
                Moved::To(Position {
                    path,
                    offset: position.offset,
                })
            }
            deleted => deleted,
        }
    }

    /// 글자 하나의 새 자리. 글자 사이가 아니라 글자를 따라가므로, 그 글자가 지워졌으면 지워진 것이다.
    fn map_character(&self, at_character: &Position) -> Moved {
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
        }
    }
}

/// 여러 걸음을 차례로 따라간다. 한 번 지워진 자리는 계속 지워진 자리다.
pub fn map_through(steps: &[Step], position: &Position, side: Side) -> Moved {
    let mut deleted = false;
    let mut at = position.clone();
    for step in steps {
        match step.map(&at, side) {
            Moved::To(moved) => at = moved,
            Moved::Deleted(moved) => {
                deleted = true;
                at = moved;
            }
        }
    }
    if deleted { Moved::Deleted(at) } else { Moved::To(at) }
}
