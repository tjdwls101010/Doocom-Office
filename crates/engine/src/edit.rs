//! 명령이 문서에 만드는 변화

use doocom_model::{
    document::Document,
    paragraph::{Inline, Paragraph, has_inline},
    position::{ParagraphPath, Position},
    step::Step,
    style::CharShapeId,
};
use std::{ops::Range, sync::Arc};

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

    /// `path`가 든 목록. 그 문단이 없으면 `None`이다.
    fn list(&mut self, path: &ParagraphPath) -> Option<&mut Vec<Arc<Paragraph>>> {
        self.document.paragraph(path)?;
        self.document.list_mut(path)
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
        let Some(list) = self.list(path) else { return end };
        let paragraph = Arc::make_mut(&mut list[path.index()]);
        // 바꾼 글은 지운 글의 첫 글자를 따른다.
        let shape = shape.or_else(|| (!range.is_empty()).then(|| paragraph.shape_at(range.start)));
        paragraph.remove(range.clone());
        let inserted = paragraph.insert_text(range.start, text, shape);
        end.offset += inserted;
        if range.is_empty() && inserted == 0 {
            return end;
        }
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
        if let Some(list) = self.list(&at.path) {
            let index = at.path.index();
            let tail = Arc::make_mut(&mut list[index]).split_off(at.offset);
            list.insert(index + 1, Arc::new(tail));
            self.steps.push(Step::Split {
                path: at.path.clone(),
                at: at.offset,
            });
        }
        Position {
            path: at.path.with_index(at.path.index() + 1),
            offset: 0,
        }
    }

    /// 다음 문단을 이어 붙인다. 다음 문단이 없으면 아무 일도 없다.
    pub fn join_next(&mut self, path: &ParagraphPath) {
        let Some(list) = self.list(path) else { return };
        if path.index() + 1 >= list.len() {
            return;
        }
        let below = list.remove(path.index() + 1);
        let paragraph = Arc::make_mut(&mut list[path.index()]);
        let at = paragraph.len();
        paragraph.append(&below);
        self.steps.push(Step::Join { path: path.clone(), at });
    }

    /// 두 자리 사이를 지운다. 같은 목록 안이어야 한다.
    ///
    /// 짝을 이루는 표시(형광펜, 누름틀)는 양쪽이 다 지우는 범위에 있을 때만 지운다. 한쪽만 지우면 어디까지인지 알 수 없는 영역이 된다. 책갈피와 각주처럼 화면에 보이지 않는 것도 남긴다. 사용자는 거기 그것이 있는 줄 모르고 지운다.
    ///
    /// 지운 자리에 새 글을 넣을 곳을 돌려준다. 형광펜이 시작하자마자 지웠으면 남긴 시작 표시의 뒤다. 그래야 바꿔 친 글도 형광펜 안에 있다.
    pub fn delete(&mut self, from: &Position, to: &Position) -> Position {
        let kept = self.controls_to_keep(from, to);
        let begins = self.begins_at(from);
        let inside = kept.iter().take_while(|inline| begins.contains(inline)).count();
        self.delete_all(from, to);
        if let Some(list) = self.list(&from.path)
            && !kept.is_empty()
        {
            let paragraph = Arc::make_mut(&mut list[from.path.index()]);
            let inserted = kept.len();
            for (at, inline) in (from.offset..).zip(kept) {
                paragraph.insert_inline(at, inline, None);
            }
            self.steps.push(Step::Text {
                path: from.path.clone(),
                at: from.offset,
                removed: 0,
                inserted,
            });
        }
        Position {
            path: from.path.clone(),
            offset: from.offset + inside,
        }
    }

    /// 바로 이 자리에 잇달아 놓인, 짝의 시작 표시들
    fn begins_at(&self, at: &Position) -> Vec<Inline> {
        let Some(paragraph) = self.paragraph(&at.path) else {
            return vec![];
        };
        let units = paragraph.units()[at.offset..].iter();
        let count = units.take_while(|unit| has_inline(**unit)).count();
        let begins = |inline: &&Inline| matches!(inline, Inline::Control(c) if c.pair.is_some() && c.pair == c.source);
        let inlines = paragraph.inlines()[paragraph.inline_index(at.offset)..].iter();
        inlines.take(count).take_while(begins).cloned().collect()
    }

    fn controls_to_keep(&self, from: &Position, to: &Position) -> Vec<Inline> {
        let mut inside = vec![];
        for index in from.path.index()..=to.path.index() {
            let path = from.path.with_index(index);
            let Some(paragraph) = self.paragraph(&path) else {
                continue;
            };
            let start = if path == from.path { from.offset } else { 0 };
            let end = if path == to.path { to.offset } else { paragraph.len() };
            let own = &paragraph.inlines()[paragraph.inline_index(start)..paragraph.inline_index(end)];
            inside.extend(
                own.iter()
                    .filter(|inline| matches!(inline, Inline::Control(_)))
                    .cloned(),
            );
        }
        let pair = |inline: &Inline| match inline {
            Inline::Control(control) => control.pair,
            Inline::Tab(_) => None,
        };
        let is_whole = |inline: &&Inline| {
            pair(inline).is_some_and(|own| inside.iter().filter(|other| pair(other) == Some(own)).count() == 2)
        };
        inside.iter().filter(|inline| !is_whole(inline)).cloned().collect()
    }

    fn delete_all(&mut self, from: &Position, to: &Position) {
        if from.path == to.path {
            self.replace(&from.path, from.offset..to.offset, "", None);
            return;
        }
        let length = |draft: &Draft, path: &ParagraphPath| draft.paragraph(path).map_or(0, |p| p.len());
        self.replace(&from.path, from.offset..length(self, &from.path), "", None);
        let below = from.path.with_index(from.path.index() + 1);
        for _ in below.index()..to.path.index() {
            if let Some(list) = self.list(&below) {
                list.remove(below.index());
                self.steps.push(Step::Remove { path: below.clone() });
            }
        }
        self.replace(&below, 0..to.offset, "", None);
        self.join_next(&from.path);
    }
}

/// 글을 고치지 못하게 하는 문단인가
///
/// 성진: 표·그림의 배치를 모르는 동안에는 개체가 든 본문 문단을 막는다. 고치면 개체가 차지하던 높이를 잃은 줄이 저장된다. M4에서 푼다. 표 칸과 글상자 안의 문단은 막지 않는다. 고친 문단을 줄 정보 없이 저장하면 한글이 열 때 그 칸과 바깥을 다시 배치한다.
pub fn is_locked(path: &ParagraphPath, paragraph: &Paragraph) -> bool {
    path.is_body() && has_objects(paragraph.inlines())
}

/// 줄에서 자리를 차지하는 개체가 있는가
pub fn has_objects(inlines: &[Inline]) -> bool {
    let is_object = |inline: &Inline| matches!(inline, Inline::Control(control) if control.kind.is_object());
    inlines.iter().any(is_object)
}
