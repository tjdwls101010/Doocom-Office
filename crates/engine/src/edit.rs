//! 문서를 바꾸는 가장 작은 걸음과, 바뀐 뒤의 자리 찾기
//!
//! 모든 명령은 이 걸음들로 문서를 바꾼다. 걸음을 기록해 두면 커서, 스크립트의 주소, 결과 보고가 모두 같은 방법으로 새 자리를 찾는다.

use doocom_model::{
    document::{Document, Section},
    paragraph::{ControlKind, Inline, Paragraph},
    position::{ParagraphPath, Position},
    style::CharShapeId,
};
use std::{ops::Range, sync::Arc};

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
    pub fn map(&self, position: &Position, side: Side) -> Moved {
        let Position { path, offset } = position.clone();
        let to = |path, offset| Moved::To(Position { path, offset });
        match self {
            Step::Text {
                path: changed,
                at,
                removed,
                inserted,
            } if *changed == path => {
                if offset < *at || (offset == *at && (side == Side::Before || *removed > 0)) {
                    to(path, offset)
                } else if offset >= at + removed {
                    to(path, offset - removed + inserted)
                } else {
                    Moved::Deleted(Position { path, offset: *at })
                }
            }
            Step::Split { path: changed, at } if changed.section == path.section => {
                let after = offset > *at || (offset == *at && side == Side::After);
                match path.paragraph.cmp(&changed.paragraph) {
                    std::cmp::Ordering::Less => to(path, offset),
                    std::cmp::Ordering::Equal if after => to(next(&path), offset - at),
                    std::cmp::Ordering::Equal => to(path, offset),
                    std::cmp::Ordering::Greater => to(next(&path), offset),
                }
            }
            Step::Join { path: changed, at } if changed.section == path.section => {
                if path.paragraph == changed.paragraph + 1 {
                    to(changed.clone(), at + offset)
                } else if path.paragraph > changed.paragraph {
                    to(
                        ParagraphPath {
                            paragraph: path.paragraph - 1,
                            ..path
                        },
                        offset,
                    )
                } else {
                    to(path, offset)
                }
            }
            Step::Remove { path: gone } if gone.section == path.section => match path.paragraph.cmp(&gone.paragraph) {
                std::cmp::Ordering::Less => to(path, offset),
                // 뒤 문단이 그 자리로 올라온다.
                std::cmp::Ordering::Equal => Moved::Deleted(Position { path, offset: 0 }),
                std::cmp::Ordering::Greater => to(
                    ParagraphPath {
                        paragraph: path.paragraph - 1,
                        ..path
                    },
                    offset,
                ),
            },
            _ => to(path, offset),
        }
    }
}

fn next(path: &ParagraphPath) -> ParagraphPath {
    ParagraphPath {
        section: path.section,
        paragraph: path.paragraph + 1,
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

/// 명령 하나가 만드는 변화. 끝까지 성공해야 문서에 반영되므로 도중에 실패해도 문서는 그대로다.
pub struct Draft {
    pub document: Document,
    pub steps: Vec<Step>,
}

impl Draft {
    pub fn new(document: &Document) -> Self {
        Draft {
            document: document.clone(),
            steps: vec![],
        }
    }

    fn section(&mut self, path: &ParagraphPath) -> Option<&mut Section> {
        let section = self.document.sections.get_mut(path.section)?;
        (path.paragraph < section.paragraphs.len()).then(|| Arc::make_mut(section))
    }

    pub fn paragraph(&self, path: &ParagraphPath) -> Option<&Arc<Paragraph>> {
        self.document.paragraph(path)
    }

    /// 범위를 지우고 그 자리에 글을 넣는다. 넣은 글의 끝을 돌려준다.
    pub fn replace(
        &mut self,
        path: &ParagraphPath,
        range: Range<usize>,
        text: &str,
        shape: Option<CharShapeId>,
    ) -> Position {
        let mut end = Position {
            path: path.clone(),
            offset: range.start,
        };
        let Some(section) = self.section(path) else { return end };
        let paragraph = Arc::make_mut(&mut section.paragraphs[path.paragraph]);
        // 바꾼 글은 지운 글의 첫 글자를 따른다.
        let shape = shape.or_else(|| (!range.is_empty()).then(|| paragraph.shape_at(range.start)));
        paragraph.remove(range.clone());
        let inserted = paragraph.insert_text(range.start, text, shape);
        end.offset += inserted;
        self.steps.push(Step::Text {
            path: path.clone(),
            at: range.start,
            removed: range.len(),
            inserted,
        });
        end
    }

    /// 문단을 나누고 뒷문단의 처음을 돌려준다.
    pub fn split(&mut self, at: &Position) -> Position {
        if let Some(section) = self.section(&at.path) {
            let index = at.path.paragraph;
            let tail = Arc::make_mut(&mut section.paragraphs[index]).split_off(at.offset);
            section.paragraphs.insert(index + 1, Arc::new(tail));
            self.steps.push(Step::Split {
                path: at.path.clone(),
                at: at.offset,
            });
        }
        Position {
            path: next(&at.path),
            offset: 0,
        }
    }

    /// 다음 문단을 이어 붙인다. 다음 문단이 없으면 아무 일도 없다.
    pub fn join_next(&mut self, path: &ParagraphPath) {
        let Some(section) = self.section(path) else { return };
        if path.paragraph + 1 >= section.paragraphs.len() {
            return;
        }
        let below = section.paragraphs.remove(path.paragraph + 1);
        let paragraph = Arc::make_mut(&mut section.paragraphs[path.paragraph]);
        let at = paragraph.len();
        paragraph.append(&below);
        self.steps.push(Step::Join { path: path.clone(), at });
    }

    /// 두 자리 사이를 지운다. 같은 구역 안이어야 한다.
    pub fn delete(&mut self, from: &Position, to: &Position) {
        if from.path == to.path {
            self.replace(&from.path, from.offset..to.offset, "", None);
            return;
        }
        let length = |draft: &Draft, path: &ParagraphPath| draft.paragraph(path).map_or(0, |p| p.len());
        self.replace(&from.path, from.offset..length(self, &from.path), "", None);
        let below = next(&from.path);
        for _ in below.paragraph..to.path.paragraph {
            if let Some(section) = self.section(&below) {
                section.paragraphs.remove(below.paragraph);
                self.steps.push(Step::Remove { path: below.clone() });
            }
        }
        self.replace(&below, 0..to.offset, "", None);
        self.join_next(&from.path);
    }
}

/// 줄에서 자리를 차지하는 개체가 든 문단인가
///
/// 성진: 표·그림의 배치를 모르는 동안에는 이런 문단의 글을 고치지 못하게 한다. 고치면 개체가 차지하던 높이를 잃은 줄이 저장된다. M4에서 푼다.
pub fn has_objects(paragraph: &Paragraph) -> bool {
    paragraph.inlines().iter().any(|inline| match inline {
        Inline::Control(control) => {
            matches!(
                control.kind,
                ControlKind::Table
                    | ControlKind::Shape
                    | ControlKind::Equation
                    | ControlKind::Form
                    | ControlKind::Other
            )
        }
        Inline::Tab(_) => false,
    })
}
