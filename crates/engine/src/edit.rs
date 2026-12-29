//! 명령이 문서에 만드는 변화

use doocom_model::{
    document::{Document, Section},
    number::NumberKind,
    paragraph::{Breaks, Control, ControlKind, DEEPEST, Inline, Paragraph, Setting, has_inline},
    position::{ParagraphPath, Position},
    shown::{Blank, blanks},
    step::{ListPlace, Moved, Side, Step, map_through},
    style::{CharShape, CharShapeId, ParaShape, ParaShapeId, Styles},
    table_edit::{TableEdit, TableError},
};
use std::{
    collections::{HashMap, hash_map::Entry},
    ops::Range,
    sync::Arc,
};

/// 한 문단에서 모양을 바꿀 곳
#[derive(Clone, Debug)]
pub struct Part {
    pub path: ParagraphPath,
    pub range: Range<usize>,
    /// 문단 끝 표시까지 든다. 끝 표시의 모양이 빈 문단의 높이와 이어 쓸 글의 모양을 정한다.
    pub to_end: bool,
}

/// 명령 하나가 만드는 변화. 끝까지 성공해야 문서에 반영되므로 도중에 실패해도 문서는 그대로다.
#[derive(Clone)]
pub struct Draft {
    pub document: Document,
    pub steps: Vec<Step>,
    /// 명령들이 사람에게 할 말. 한 차례다.
    pub said: Vec<String>,
}

impl Draft {
    pub fn new(document: &Document) -> Self {
        Draft {
            document: document.clone(),
            steps: vec![],
            said: vec![],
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

    /// 글자 자리에 놓인 컨트롤
    pub fn control(&self, at: &Position) -> Option<&Arc<Control>> {
        let paragraph = self.paragraph(&at.path)?;
        paragraph
            .controls()
            .find(|(own, _)| *own == at.offset)
            .map(|(_, control)| control)
    }

    /// 컨트롤 하나의 설정을 바꾼다. 안의 글과 목록의 차례는 바꾸지 않는다.
    pub fn edit_control(&mut self, at: &Position, change: impl FnOnce(&mut Control)) {
        let mut before = 0;
        self.format(&at.path, |paragraph| {
            if let Some(control) = paragraph.control_mut(at.offset) {
                before = control.lists.len();
                change(control);
            }
        });
        self.tell_new_lists(at, |list| list >= before);
    }

    /// `is_new`인 목록이 있으면 그렇다고 남긴다.
    fn tell_new_lists(&mut self, at: &Position, is_new: impl Fn(usize) -> bool) {
        let lists = self.control(at).map_or(&[][..], |own| &own.lists);
        let lists = lists.iter().enumerate().filter(|(list, _)| is_new(*list));
        let lists: Vec<_> = lists.map(|(list, own)| (list, own.paragraphs.len())).collect();
        if !lists.is_empty() {
            let owner = at.clone();
            self.steps.push(Step::NewLists { owner, lists });
        }
    }

    /// 표의 줄과 칸을 고친다. 실패하면 표는 그대로다.
    pub fn edit_table(
        &mut self,
        at: &Position,
        change: impl FnOnce(&mut TableEdit) -> Result<(), String>,
    ) -> Result<(), TableError> {
        let mut control = Control::clone(self.control(at).ok_or_else(|| "표가 없다".to_owned())?);
        let places = control.edit_table(change)?;
        self.rearrange(at, |own| {
            *own = control;
            places
        });
        Ok(())
    }

    /// 컨트롤의 목록을 다시 놓는다. `change`는 옛 목록이 간 곳들을 돌려준다.
    pub fn rearrange(&mut self, at: &Position, change: impl FnOnce(&mut Control) -> Vec<ListPlace>) {
        let Some(list) = self.list(&at.path) else { return };
        let paragraph = Arc::make_mut(&mut list[at.path.index()]);
        if let Some(control) = paragraph.control_mut(at.offset) {
            let places = change(control);
            let known = |list: usize| {
                let mut places = places.iter();
                places.any(|own| matches!(own, ListPlace::At { list: own, .. } | ListPlace::End { list: own, .. } if *own == list))
            };
            let known: Vec<bool> = (0..control.lists.len()).map(known).collect();
            self.steps.push(Step::Lists {
                owner: at.clone(),
                places,
            });
            self.tell_new_lists(at, |list| !known[list]);
        }
    }

    /// 글자 자리 하나를 차지하는 것을 끼운다. 문단의 모양은 그대로다.
    pub fn insert_inline(&mut self, path: &ParagraphPath, at: usize, inline: Inline) {
        let Some(list) = self.list(path) else { return };
        let paragraph = Arc::make_mut(&mut list[path.index()]);
        let shape = paragraph.shape_at(at);
        paragraph.insert_inline(at, inline, Some(shape));
        self.steps.push(Step::Text {
            path: path.clone(),
            at,
            removed: 0,
            inserted: 1,
        });
    }

    /// 문단에서 이런 조판 부호를 모두 없앤다.
    pub fn remove_settings(&mut self, path: &ParagraphPath, chosen: impl Fn(&Setting) -> bool) {
        let Some(own) = self.paragraph(path) else { return };
        let places = own
            .controls()
            .filter(|(_, own)| own.setting.as_ref().is_some_and(&chosen));
        let places: Vec<usize> = places.map(|(at, _)| at).collect();
        for at in places.into_iter().rev() {
            self.replace(path, at..at + 1, "", None);
        }
    }

    /// 글자 하나처럼 컨트롤을 끼우고 그 뒤를 돌려준다.
    pub fn insert_control(&mut self, at: &Position, control: Control) -> Result<Position, String> {
        let host = self.paragraph(&at.path).ok_or("없는 문단이다")?;
        let mut own = Paragraph::new(host.para_shape, host.style, host.shape_at(at.offset));
        own.insert_inline(0, Inline::Control(Arc::new(control)), None);
        self.insert_paragraphs(at, vec![own])
    }

    /// 문단들을 글처럼 끼운다. 채우지 않은 누름틀 안이면 안내문을 대신한다. 첫 문단은 앞의 글에, 마지막 문단은 뒤의 글에 이어진다. 이어진 곳에서는 원래 있던 문단의 모양이 남고, 그 문단이 비어 있으면 끼운 것의 모양을 따른다. 끼운 것의 끝을 돌려준다.
    pub fn insert_paragraphs(&mut self, at: &Position, mut own: Vec<Paragraph>) -> Result<Position, String> {
        let deep = own.iter().map(Paragraph::nesting).max().unwrap_or(0);
        if depth(&at.path) + deep > DEEPEST {
            return Err(format!("표와 글상자를 {DEEPEST}겹보다 깊이 넣을 수 없다"));
        }
        if own.is_empty() {
            return Ok(at.clone());
        }
        let at = &self.open(at.clone());
        let last = (own.len() > 1).then(|| own.pop()).flatten();
        let first = own.remove(0);
        let end = self.insert_inside(at, &first, true);
        let Some(last) = last else { return Ok(end) };
        let tail = self.split(&end);
        let count = own.len();
        self.insert_whole(&tail.path, own.into_iter().map(Arc::new).collect());
        let tail = Position {
            path: tail.path.with_index(tail.path.index() + count),
            offset: 0,
        };
        Ok(self.insert_inside(&tail, &last, false))
    }

    /// 문단들을 `path` 앞에 통째로 끼운다. `path`는 목록의 끝일 수도 있다.
    pub fn insert_whole(&mut self, path: &ParagraphPath, own: Vec<Arc<Paragraph>>) {
        let (count, index) = (own.len(), path.index());
        let list = self.document.list_mut(path).filter(|list| index <= list.len());
        if let Some(list) = list.filter(|_| count > 0) {
            list.splice(index..index, own);
            self.steps.push(Step::Insert {
                path: path.clone(),
                count,
            });
        }
    }

    /// 문단 하나의 글을 다른 문단 안에 끼운다. `starts`면 끼우는 것들의 첫 문단이다. 여러 문단을 끼울 때 마지막 것이 비어 있으면 뒤에 오던 글이 그대로 다음 문단이 된다.
    fn insert_inside(&mut self, at: &Position, own: &Paragraph, starts: bool) -> Position {
        let end = Position {
            path: at.path.clone(),
            offset: at.offset + own.len(),
        };
        let Some(list) = self.list(&at.path) else { return end };
        let paragraph = Arc::make_mut(&mut list[at.path.index()]);
        let blank = paragraph.len() == paragraph.text_start() && (!own.is_empty() || !starts);
        if blank {
            (paragraph.para_shape, paragraph.style) = (own.para_shape, own.style);
        }
        paragraph.insert_paragraph(at.offset, own);
        if !own.is_empty() {
            self.steps.push(Step::Text {
                path: at.path.clone(),
                at: at.offset,
                removed: 0,
                inserted: own.len(),
            });
        } else if blank {
            self.steps.push(Step::Format { path: at.path.clone() });
        }
        end
    }

    /// 글은 그대로 두고 문단의 모양을 바꾼다. 바뀐 것이 없으면 문단을 그대로 나누어 갖는다.
    pub fn format(&mut self, path: &ParagraphPath, change: impl FnOnce(&mut Paragraph)) {
        let Some(before) = self.paragraph(path) else { return };
        let mut after = Paragraph::clone(before);
        change(&mut after);
        if after == **before {
            return;
        }
        if let Some(list) = self.list(path) {
            list[path.index()] = Arc::new(after);
            self.steps.push(Step::Format { path: path.clone() });
        }
    }

    /// 모양 표에 더한다. 더한 것이 없으면 표를 그대로 나누어 갖는다. 표가 새것이면 배치가 기억해 둔 것을 모두 버린다.
    pub fn with_styles<T>(&mut self, change: impl FnOnce(&mut Styles) -> T) -> T {
        let mut styles = Styles::clone(&self.document.styles);
        let out = change(&mut styles);
        if styles != *self.document.styles {
            self.document.styles = Arc::new(styles);
        }
        out
    }

    /// 범위의 글자 모양마다 `change`한 것으로 바꾼다.
    pub fn reshape_chars(
        &mut self,
        parts: &[Part],
        change: impl Fn(&CharShape, &mut Styles) -> Result<CharShape, String>,
    ) -> Result<(), String> {
        let mut ids = vec![];
        for part in parts {
            let Some(paragraph) = self.paragraph(&part.path) else {
                continue;
            };
            ids.extend(paragraph.shapes_in(part.range.clone()).map(|(_, id)| id));
            ids.extend(part.to_end.then(|| paragraph.shape_at(paragraph.len())));
        }
        let map = self.reshaped(ids, |id, styles| {
            let own = styles.char_shape(id).cloned().unwrap_or_default();
            let new = change(&own, styles)?;
            Ok(if new == own { id } else { styles.intern_char_shape(new) })
        })?;
        for part in parts {
            self.format(&part.path, |paragraph| {
                paragraph.map_shapes(part.range.clone(), |id| map[&id]);
                if part.to_end {
                    paragraph.set_end_shape(map[&paragraph.shape_at(paragraph.len())]);
                }
            });
        }
        Ok(())
    }

    /// 문단들의 문단 모양을 저마다 `change`한 것으로 바꾼다.
    pub fn reshape_paras(
        &mut self,
        paths: &[ParagraphPath],
        change: impl Fn(&ParaShape, &mut Styles) -> Result<ParaShape, String>,
    ) -> Result<(), String> {
        let ids = paths.iter().filter_map(|path| Some(self.paragraph(path)?.para_shape));
        let map = self.reshaped(ids.collect(), |id: ParaShapeId, styles| {
            let own = styles.para_shape(id).cloned().unwrap_or_default();
            let new = change(&own, styles)?;
            Ok(if new == own { id } else { styles.intern_para_shape(new) })
        })?;
        for path in paths {
            self.format(path, |paragraph| paragraph.para_shape = map[&paragraph.para_shape]);
        }
        Ok(())
    }

    /// 모양 번호마다 바뀐 번호. 같은 모양은 한 번만 셈한다.
    fn reshaped<Id: Copy + Eq + std::hash::Hash>(
        &mut self,
        ids: Vec<Id>,
        change: impl Fn(Id, &mut Styles) -> Result<Id, String>,
    ) -> Result<HashMap<Id, Id>, String> {
        self.with_styles(|styles| {
            let mut map = HashMap::new();
            for id in ids {
                if let Entry::Vacant(place) = map.entry(id) {
                    place.insert(change(id, styles)?);
                }
            }
            Ok(map)
        })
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
    /// 짝을 이루는 표시(형광펜, 누름틀)는 양쪽이 다 지우는 범위에 있을 때만 지운다. 한쪽만 지우면 어디까지인지 알 수 없는 영역이 된다. 책갈피처럼 화면에 보이지 않는 것도 남긴다. 사용자는 거기 그것이 있는 줄 모르고 지운다. 표, 그림, 각주처럼 보이는 것은 `objects`일 때만 지운다.
    ///
    /// 지운 자리에 새 글을 넣을 곳을 돌려준다. 형광펜이 시작하자마자 지웠으면 남긴 시작 표시의 뒤다. 그래야 바꿔 친 글도 형광펜 안에 있다.
    pub fn delete(&mut self, from: &Position, to: &Position, objects: bool) -> Position {
        let kept = self.controls_to_keep(from, to, |own| objects && is_visible(own));
        self.delete_between(from, to, &kept)
    }

    /// `delete`와 같되, 글자처럼 놓이지 않은 표와 그림은 남긴다. 낱말이나 줄을 지울 때 멀리 보이는 것이 함께 사라지지 않게 한다.
    pub fn delete_text(&mut self, from: &Position, to: &Position) -> Position {
        let kept = self.controls_to_keep(from, to, |own| is_visible(own) && !floats(own));
        self.delete_between(from, to, &kept)
    }

    fn delete_between(&mut self, from: &Position, to: &Position, kept: &[(Position, Inline)]) -> Position {
        let begins = self.begins_at(from);
        let inside = kept.iter().take_while(|(_, inline)| begins.contains(inline)).count();
        let (first, last) = (from.path.index(), to.path.index());
        let mut below = 0;
        // 남길 것은 제자리에 두고 그 사이의 글만 지운다. 통째로 지우고 다시 넣으면 그 안의 글을 가리키던 주소가 지워진 것이 된다.
        for index in (first..=last).rev() {
            let path = from.path.with_index(index);
            let own = kept.iter().filter(|(at, _)| at.path == path);
            let own: Vec<usize> = own.map(|(at, _)| at.offset).collect();
            if index != first && index != last && own.is_empty() {
                self.remove(&path);
                continue;
            }
            let start = if index == first { from.offset } else { 0 };
            let length = self.paragraph(&path).map_or(0, |paragraph| paragraph.len());
            let mut stop = if index == last { to.offset } else { length };
            for at in own.into_iter().rev() {
                self.replace(&path, at + 1..stop, "", None);
                stop = at;
            }
            self.replace(&path, start..stop, "", None);
            below += usize::from(index != first);
        }
        (0..below).for_each(|_| self.join_next(&from.path));
        Position {
            path: from.path.clone(),
            offset: from.offset + inside,
        }
    }

    /// 문단을 옛것으로 바꾼다. `whole`이 아니면 안에 든 표의 칸과 글상자의 글은 지금 것을 둔다. `borrowed`는 지금 문단에 있는, 다른 문단에서 넘어온 것이라 남기고, 옛 문단에 있었지만 지금은 다른 문단에 있는 설정은 거기 둔다.
    ///
    /// `takes_marks`면 다른 문단에 간 책갈피와 필드의 짝을 돌려받는다. 글에 달린 것이라, 문단을 나눈 것을 한 조각만 되돌릴 때 거기 두면 옆 문단의 것이 된다.
    pub fn put_back(
        &mut self,
        path: &ParagraphPath,
        mut own: Paragraph,
        whole: bool,
        borrowed: &[Arc<Control>],
        takes_marks: bool,
    ) {
        if takes_marks {
            for (place, control) in self.unseen_elsewhere(&own, path, Some(path)) {
                if !belongs_to_place(&control) {
                    self.take_away(&place, &control);
                }
            }
        }
        let Some(now) = self.paragraph(path).cloned() else {
            return;
        };
        // 견준 것에서는 단의 설정이 따로 한 곳이다. 첫 문단의 글을 되돌렸다고 함께 돌아가지 않는다.
        if takes_marks && path.is_body() && path.body_index() == 0 {
            for (at, _) in lead_columns(&own).into_iter().rev() {
                own.remove(at..at + 1);
            }
            let (start, shape) = (own.text_start(), own.shape_at(0));
            // 넘어온 것(`borrowed`)은 아래에서 넣는다.
            let is_lent = |own: &Arc<Control>| borrowed.iter().any(|other| Arc::ptr_eq(own, other));
            let columns = lead_columns(&now).into_iter().filter(|(_, own)| !is_lent(own));
            for (nth, (_, column)) in columns.enumerate() {
                own.insert_inline(start + nth, Inline::Control(column), Some(shape));
            }
            own.breaks.columns = now.breaks.columns;
            // 그때는 구역의 첫 문단이 아니었다. 글을 되돌렸다고 나눈 구역이 설정을 잃지 않는다.
            let begins = |own: &Paragraph| own.controls().any(|(_, own)| own.kind == ControlKind::SectionStart);
            if !begins(&own) {
                let all = now
                    .controls()
                    .filter(|(_, own)| own.kind == ControlKind::SectionStart && !is_lent(own));
                for (nth, (_, setup)) in all.enumerate() {
                    own.insert_inline(nth, Inline::Control(setup.clone()), Some(shape));
                }
                own.breaks.section = now.breaks.section;
            }
        }
        let is_in = |all: &[Arc<Control>], own: &Arc<Control>| all.iter().any(|other| Arc::ptr_eq(own, other));
        let elsewhere: Vec<_> = self
            .unseen_elsewhere(&own, path, Some(path))
            .into_iter()
            .map(|(_, own)| own)
            .collect();
        let moved_setting = |own: &Arc<Control>| matches!(own.kind, ControlKind::SectionStart | ControlKind::Columns);
        if elsewhere.iter().chain(borrowed).any(moved_setting) {
            (own.breaks.section, own.breaks.columns) = (now.breaks.section, now.breaks.columns);
        }
        let taken: Vec<usize> = own
            .controls()
            .filter(|(_, own)| is_in(&elsewhere, own))
            .map(|(at, _)| at)
            .collect();
        for at in taken.into_iter().rev() {
            own.remove(at..at + 1);
        }
        let boxes = |own: &Paragraph, skip: &[Arc<Control>]| -> Vec<(usize, Arc<Control>)> {
            let own = own
                .controls()
                .filter(|(_, own)| !own.lists.is_empty() && !is_in(skip, own));
            own.map(|(at, own)| (at, own.clone())).collect()
        };
        // 안의 글은 틀이 같으므로 차례대로 지금 것을 넣는다.
        if !whole {
            for ((at, _), (_, now)) in boxes(&own, &[]).into_iter().zip(boxes(&now, borrowed)) {
                if let Some(own) = own.control_mut(at) {
                    own.lists.clone_from(&now.lists);
                }
            }
        }
        // 넘어온 것은 글의 앞이나 뒤 가운데 지금 있는 쪽에 둔다.
        let letters = |own: &Paragraph| {
            (0..own.len()).find(|at| !own.controls().any(|(own, control)| own == *at && !is_visible(control)))
        };
        let first = letters(&now).unwrap_or(now.len());
        let kept: Vec<(usize, Arc<Control>)> = now
            .controls()
            .filter(|(_, own)| is_in(borrowed, own))
            .map(|(at, own)| (at, own.clone()))
            .collect();
        let (ahead, behind): (Vec<_>, Vec<_>) = kept.into_iter().partition(|(at, _)| *at <= first);
        let shape = own.shape_at(0);
        for (at, (_, control)) in ahead.into_iter().enumerate() {
            own.insert_inline(at, Inline::Control(control), Some(shape));
        }
        for (_, control) in behind {
            let end = own.len();
            own.insert_inline(end, Inline::Control(control), None);
        }
        if !whole && own.units() == now.units() {
            self.format(path, |now| *now = own);
            return;
        }
        // 표와 글상자를 사이에 두고 앞뒤의 글이 저마다 바뀐 것으로 남긴다. 한 번에 바뀐 것으로 하면 그 안을 가리키던 자리가 지워진 것이 된다. 틀이 달라졌으면 어차피 안의 자리를 따라갈 수 없다.
        let places = |own: &Paragraph| boxes(own, &[]).into_iter().map(|(at, _)| at).collect::<Vec<_>>();
        let (mut old, mut new) = (places(&now), places(&own));
        if whole || old.len() != new.len() {
            (old, new) = (vec![], vec![]);
        }
        let bounds = |own: &[usize], length: usize| -> Vec<Range<usize>> {
            let starts = std::iter::once(0).chain(own.iter().map(|at| at + 1));
            starts
                .zip(own.iter().copied().chain([length]))
                .map(|(start, end)| start..end)
                .collect()
        };
        for (old, new) in bounds(&old, now.len()).into_iter().zip(bounds(&new, own.len())).rev() {
            let (a, b) = (&now.units()[old.clone()], &own.units()[new]);
            let head = a.iter().zip(b).take_while(|(a, b)| a == b).count();
            let rest = a.len().min(b.len()) - head;
            let tail = a
                .iter()
                .rev()
                .zip(b.iter().rev())
                .take(rest)
                .take_while(|(a, b)| a == b)
                .count();
            let (head, tail) = if whole { (0, 0) } else { (head, tail) };
            let (removed, inserted) = (a.len() - head - tail, b.len() - head - tail);
            if removed + inserted > 0 {
                self.steps.push(Step::Text {
                    path: path.clone(),
                    at: old.start + head,
                    removed,
                    inserted,
                });
            }
        }
        if let Some(list) = self.list(path) {
            list[path.index()] = Arc::new(own);
        }
    }

    /// 더했던 문단을 없앤다. `borrowed`는 옆 문단으로 돌아가고, 함께 만들어진 책갈피나 머리말은 같이 없어진다.
    pub fn remove_added(&mut self, path: &ParagraphPath, borrowed: &[Arc<Control>]) {
        let own = self
            .paragraph(path)
            .map(|own| own.controls().map(|(at, own)| (at, own.clone())).collect::<Vec<_>>());
        for (at, control) in own.into_iter().flatten().rev() {
            if !is_visible(&control) && !borrowed.iter().any(|own| Arc::ptr_eq(own, &control)) {
                self.replace(path, at..at + 1, "", None);
            }
        }
        self.delete_whole(path, 1);
    }

    /// 없앴던 문단들을 `path` 앞에 되살린다. 그때 이웃 문단으로 넘긴 구역 설정과 머리말은 돌려받는다. 앞에 다른 문단이 있으면 구역의 설정은 거기 둔다.
    pub fn bring_back(&mut self, path: &ParagraphPath, mut own: Vec<Paragraph>) {
        for (nth, own) in own.iter_mut().enumerate() {
            let leads: Vec<usize> = leads(own).map(|(at, _)| at).collect();
            if leads.is_empty() || path.index() + nth == 0 {
                continue;
            }
            leads.iter().rev().for_each(|at| own.remove(*at..at + 1));
            (own.breaks.section, own.breaks.columns) = (false, false);
        }
        for own in &own {
            for (place, control) in self.unseen_elsewhere(own, path, None) {
                self.take_away(&place, &control);
                self.format(&place, |place| {
                    place.breaks.section &= control.kind != ControlKind::SectionStart || !own.breaks.section;
                    place.breaks.columns &= control.kind != ControlKind::Columns || !own.breaks.columns;
                });
            }
        }
        let count = own.len();
        self.insert_whole(path, own.into_iter().map(Arc::new).collect());
        // 구역의 첫 문단으로 돌아왔으면 구역의 설정을 갖는다.
        let begins = |own: &Paragraph| own.controls().any(|(_, own)| own.kind == ControlKind::SectionStart);
        let below = path.with_index(count);
        if path.index() == 0 && self.paragraph(&below).is_some_and(|own| begins(own)) {
            self.take_lead(&below, path);
        }
    }

    /// 이 문단에서 이것을 뺀다.
    fn take_away(&mut self, place: &ParagraphPath, control: &Arc<Control>) {
        // 앞의 것을 빼면서 밀렸을 수 있다.
        let own = self.paragraph(place);
        let at = own.and_then(|own| {
            own.controls()
                .find(|(_, own)| Arc::ptr_eq(own, control))
                .map(|(at, _)| at)
        });
        if let Some(at) = at {
            self.replace(place, at..at + 1, "", None);
        }
    }

    /// `own`에 든 보이지 않는 것 가운데 `path`가 든 목록의 다른 문단에 있는 것과 그 문단. 이웃 문단으로만 넘어가므로 그 목록에서만 찾는다. `here`에도 있으면 넘어간 것이 아니다.
    fn unseen_elsewhere(
        &self,
        own: &Paragraph,
        path: &ParagraphPath,
        here: Option<&ParagraphPath>,
    ) -> Vec<(ParagraphPath, Arc<Control>)> {
        let unseen = own.controls().map(|(_, own)| own);
        let unseen: Vec<_> = unseen.filter(|own| !is_visible(own) && !is_character(own)).collect();
        if unseen.is_empty() {
            return vec![];
        }
        let holds = |place: &ParagraphPath, control: &Arc<Control>| {
            let own = self.paragraph(place);
            own.is_some_and(|own| own.controls().any(|(_, own)| Arc::ptr_eq(own, control)))
        };
        let places: Vec<ParagraphPath> = (0..self.count_beside(path))
            .map(|index| path.with_index(index))
            .collect();
        let left = unseen
            .into_iter()
            .filter(|control| !here.is_some_and(|here| holds(here, control)));
        let found =
            left.filter_map(|control| Some((places.iter().find(|own| holds(own, control))?.clone(), control.clone())));
        found.collect()
    }

    /// `path`가 든 목록에 문단이 몇 개인가
    pub fn count_beside(&self, path: &ParagraphPath) -> usize {
        match path.owner() {
            None => self
                .document
                .sections
                .get(path.section())
                .map_or(0, |own| own.paragraphs.len()),
            Some((owner, list)) => {
                let own = self.control(&owner).and_then(|own| own.lists.get(list));
                own.map_or(0, |own| own.paragraphs.len())
            }
        }
    }

    /// 문단들을 통째로 없앤다. 그 자리의 구역 설정과 머리말처럼 보이지 않는 것은 다음 문단의 앞으로, 다음이 없으면 앞 문단의 뒤로 옮긴다. 다른 문단이 없으면 글을 비운 문단 하나를 남긴다. 커서가 있을 자리를 돌려준다.
    pub fn delete_whole(&mut self, first: &ParagraphPath, count: usize) -> Position {
        let last = first.with_index(first.index() + count - 1);
        let number = self.note_number(first);
        let from = Position {
            path: first.clone(),
            offset: self
                .paragraph(first)
                .map_or(0, |own| own.text_start())
                .max(number.map_or(0, |at| at + 1)),
        };
        let to = Position {
            offset: self.paragraph(&last).map_or(0, |own| own.len()),
            path: last.clone(),
        };
        let below = last.index() + 1 < self.count_beside(first);
        if !below && first.index() == 0 {
            return self.delete(&from, &to, true);
        }
        let from = Position { offset: 0, ..from };
        let kept = self.controls_to_keep(&from, &to, is_visible);
        let number = number.and_then(|offset| {
            self.control(&Position {
                path: first.clone(),
                offset,
            })
            .cloned()
        });
        let kept = kept.into_iter().filter_map(|(_, own)| match own {
            Inline::Control(own) => Some(own),
            Inline::Tab(_) => None,
        });
        let kept: Vec<Arc<Control>> = number.into_iter().chain(kept).collect();
        let paths: Vec<_> = (first.index()..=last.index())
            .map(|index| first.with_index(index))
            .collect();
        self.settle(&paths, kept);
        for path in paths.iter().rev() {
            self.remove(path);
        }
        let path = if below {
            first.clone()
        } else {
            first.with_index(first.index() - 1)
        };
        let offset = self
            .paragraph(&path)
            .map_or(0, |own| if below { own.text_start() } else { own.len() });
        Position { path, offset }
    }

    /// 문단들을 통째로 `to`의 앞으로 옮긴다. `to`는 목록의 끝일 수도 있고, 옮길 문단들 가운데가 아니어야 한다. 구역과 단 설정, 머리말, 쪽 번호는 문단이 아니라 자리의 것이라 두고 간다. `leads`면 `to`의 문단이 갖고 있던 설정을 이어받아 그 구역과 단의 첫 문단이 된다. 옮긴 첫 문단을 돌려준다.
    pub fn move_whole(
        &mut self,
        first: &ParagraphPath,
        count: usize,
        to: &ParagraphPath,
        leads: bool,
    ) -> Option<ParagraphPath> {
        let before = self.steps.len();
        let length = self.count_beside(first);
        let last = first.index() + count - 1;
        if first.index() == 0 && count == length {
            let blank = Arc::new(self.paragraph(first)?.blank_like());
            self.insert_whole(&first.with_index(length), vec![blank]);
        }
        // 자리의 설정은 그 자리에 새로 올 문단이 이어받는다.
        let number = self.note_number(first);
        let paths: Vec<_> = (first.index()..=last).map(|index| first.with_index(index)).collect();
        let mut kept = vec![];
        for path in &paths {
            let own = self.paragraph(path)?;
            let stays: Vec<_> = own
                .controls()
                .filter(|(at, own)| belongs_to_place(own) || number == Some(*at) && path == first)
                .map(|(at, own)| (at, own.clone()))
                .collect();
            for (at, _) in stays.iter().rev() {
                self.replace(path, *at..at + 1, "", None);
            }
            kept.extend(stays.into_iter().map(|(_, own)| own));
        }
        self.settle(&paths, kept);
        for path in &paths {
            self.format(path, |own| (own.breaks.section, own.breaks.columns) = (false, false));
        }
        // 들어낸 뒤에 `to`가 있는 곳. 설정을 옮기면서 그 안의 표가 밀렸을 수도 있다.
        let mut steps = self.steps[before..].to_vec();
        steps.extend(vec![Step::Remove { path: first.clone() }; count]);
        let at = Position {
            path: to.clone(),
            offset: 0,
        };
        let to = match map_through(&steps, &at, Side::Before) {
            Moved::To(at) | Moved::Deleted(at) => at.path,
        };
        let list = self.document.list_mut(first)?;
        let own: Vec<_> = list.drain(first.index()..=last).collect();
        let index = to.index();
        self.document.list_mut(&to)?.splice(index..index, own);
        self.steps.push(Step::Move {
            from: first.clone(),
            count,
            to: to.clone(),
        });
        let below = to.with_index(index + count);
        // 구역의 첫 문단이 된 것은 늘 그 구역의 설정을 갖는다.
        if (leads || index == 0) && below.index() < self.count_beside(&to) {
            self.take_lead(&below, &to);
        }
        Some(to)
    }

    /// 각주와 미주의 첫 문단이면, 그 번호가 놓인 자리. 번호는 글이 아니라 각주의 것이라 첫 문단이 바뀌어도 남아야 한다.
    fn note_number(&self, path: &ParagraphPath) -> Option<usize> {
        let (owner, _) = path.owner().filter(|_| path.index() == 0)?;
        self.control(&owner).filter(|own| own.kind == ControlKind::Note)?;
        let is_number = |own: &Control| matches!(own.setting, Some(Setting::AutoNumber(_)));
        self.paragraph(path)?
            .controls()
            .find(|(_, own)| is_number(own))
            .map(|(at, _)| at)
    }

    /// 떠나는 문단들(`paths`)이 두고 가는 것을 다음 문단의 앞에, 다음이 없으면 앞 문단의 뒤에 놓는다. 다음이 없으면 단 설정은 버린다. 그 단에 놓일 글이 없고, 앞 문단의 뒤에 붙이면 앞 문단의 단이 된다.
    fn settle(&mut self, paths: &[ParagraphPath], kept: Vec<Arc<Control>>) {
        let (Some(first), Some(last)) = (paths.first(), paths.last()) else {
            return;
        };
        let next = last.with_index(last.index() + 1);
        let is_columns = |own: &Control| own.kind == ControlKind::Columns;
        let Some(below) = self.paragraph(&next).cloned() else {
            let Some(above) = first.index().checked_sub(1).map(|index| first.with_index(index)) else {
                return;
            };
            for own in kept.into_iter().filter(|own| !is_columns(own)) {
                let end = self.paragraph(&above).map_or(0, |own| own.len());
                self.insert_inline(&above, end, Inline::Control(own));
            }
            return;
        };
        // 단 설정은 마지막 것이 이긴다. 다음 문단이 제 것을 갖고 있으면 떠나는 것의 단은 거기서 끝난다.
        let has_columns = below.controls().any(|(_, own)| is_columns(own));
        let columns = kept.iter().rposition(|own| is_columns(own)).filter(|_| !has_columns);
        let is_lead = |own: &Control| {
            matches!(own.kind, ControlKind::SectionStart | ControlKind::Columns)
                || matches!(own.setting, Some(Setting::AutoNumber(_)))
        };
        let kept = kept.into_iter().enumerate();
        let kept = kept
            .filter(|(at, own)| !is_columns(own) || Some(*at) == columns)
            .map(|(_, own)| own);
        let (leads, others): (Vec<_>, Vec<_>) = kept.partition(|own| is_lead(own));
        for (at, own) in leads.into_iter().enumerate() {
            self.insert_inline(&next, at, Inline::Control(own));
        }
        let start = self.paragraph(&next).map_or(0, |own| own.text_start());
        for (at, own) in (start..).zip(others) {
            self.insert_inline(&next, at, Inline::Control(own));
        }
        let breaks = paths.iter().filter_map(|own| Some(self.paragraph(own)?.breaks));
        let breaks: Vec<Breaks> = breaks.collect();
        self.format(&next, |next| {
            if let Some(own) = breaks.iter().find(|own| own.section) {
                next.breaks = *own;
            }
            next.breaks.columns |= columns.is_some();
        });
    }

    /// 구역의 바탕쪽들을 `old` 구역의 것으로 바꾼다.
    pub fn set_masters(&mut self, first: &ParagraphPath, old: &Section) {
        let start = |own: &Paragraph| {
            let mut all = own.controls().filter(|(_, own)| own.kind == ControlKind::SectionStart);
            all.next().map(|(at, own)| (at, own.clone()))
        };
        let old = old.paragraphs.first().and_then(|own| start(own));
        let at = self.paragraph(first).and_then(|own| start(own));
        if let Some(((_, old), (at, _))) = old.zip(at) {
            self.format(first, |own| {
                if let Some(own) = own.control_mut(at) {
                    (own.lists, own.setting) = (old.lists.clone(), old.setting.clone());
                }
            });
        }
    }

    /// 구역의 첫 문단 앞에 놓인 단 설정을 `old` 구역의 것으로 바꾼다.
    pub fn set_lead_columns(&mut self, first: &ParagraphPath, old: &Section) {
        let Some(now) = self.paragraph(first) else { return };
        for (at, _) in lead_columns(now).into_iter().rev() {
            self.replace(first, at..at + 1, "", None);
        }
        let start = self.paragraph(first).map_or(0, |own| own.text_start());
        let old = old.paragraphs.first().map_or(vec![], |own| lead_columns(own));
        for (nth, (_, own)) in old.into_iter().enumerate() {
            self.insert_inline(first, start + nth, Inline::Control(own));
        }
    }

    /// 구역과 단의 첫 문단이 바뀌었다. 그 설정을 새 첫 문단이 갖는다.
    fn take_lead(&mut self, from: &ParagraphPath, to: &ParagraphPath) {
        let Some(own) = self.paragraph(from) else { return };
        let is_setting = |own: &Control| matches!(own.kind, ControlKind::SectionStart | ControlKind::Columns);
        let start = own.text_start();
        let stays: Vec<_> = own
            .controls()
            .filter(|(at, own)| *at < start && is_setting(own))
            .map(|(at, own)| (at, own.clone()))
            .collect();
        let breaks = own.breaks;
        for (at, _) in stays.iter().rev() {
            self.replace(from, *at..at + 1, "", None);
        }
        for (at, (_, own)) in stays.into_iter().enumerate() {
            self.insert_inline(to, at, Inline::Control(own));
        }
        if breaks.section || breaks.columns {
            self.format(to, |to| match breaks.section {
                true => to.breaks = breaks,
                false => to.breaks.columns = true,
            });
            self.format(from, |from| match breaks.section {
                true => from.breaks = Breaks::default(),
                false => from.breaks.columns = false,
            });
        }
    }

    /// 문단을 통째로 없앤다. 목록에 다른 문단이 남아 있어야 한다.
    pub fn remove(&mut self, path: &ParagraphPath) {
        if let Some(list) = self.list(path) {
            list.remove(path.index());
            self.steps.push(Step::Remove { path: path.clone() });
        }
    }

    /// 이 자리를 품은, 채우지 않은 누름틀
    pub fn blank_at(&self, at: &Position) -> Option<Blank> {
        let own = blanks(self.paragraph(&at.path)?);
        own.into_iter().find(|own| own.holds(at.offset))
    }

    /// 여기에 내용을 넣으려 한다. 채우지 않은 누름틀 안이면 안내문을 치우고 채운 것으로 바꾼다. 넣을 자리를 돌려준다.
    pub fn open(&mut self, at: Position) -> Position {
        let Some(blank) = self.blank_at(&at) else { return at };
        let begin = Position {
            path: at.path,
            offset: blank.begin,
        };
        self.edit_control(&begin, |own| {
            if let Some(Setting::Field(own)) = &mut own.setting {
                own.modified = true;
            }
        });
        self.replace(&begin.path, blank.begin + 1..blank.end, "", None)
    }

    /// 누름틀의 내용이 되지 않는 것을 놓거나 문단을 나눌 자리. 안내문 속이면 누름틀의 앞이다. 안내문이 갈라지거나 다른 것과 섞이면 채운 내용이 된다.
    pub fn outside_guide(&self, mut at: Position) -> Position {
        if let Some(blank) = self.blank_at(&at) {
            at.offset = blank.begin;
        }
        at
    }

    /// 글을 비웠거나 안내문만 든 누름틀을 `guide`가 보이는 처음 상태로 만들고, 안내문이 시작하는 자리를 돌려준다. `begin`은 누름틀이 시작하는 컨트롤의 자리다.
    ///
    /// 안내문만 있어야 안내문으로 읽힌다. 글을 지우고도 안에 남은 책갈피, 각주, 형광펜의 한쪽은 차례대로 누름틀의 앞으로 옮긴다.
    ///
    /// 성진: 옮긴 것을 같은 스크립트의 뒤 명령이 부르면 지워졌다고 답한다. 그런 스크립트를 만나면 자리를 옮기는 `Step`을 더한다.
    pub fn show_guide(&mut self, begin: &Position, guide: &str, shape: Option<CharShapeId>) -> Position {
        let mut at = begin.clone();
        let Some(paragraph) = self.paragraph(&at.path) else {
            return at;
        };
        let pair = self.control(begin).and_then(|own| own.pair);
        let inside = paragraph.controls().filter(|(own, _)| *own > begin.offset);
        let inside = inside.take_while(|(_, own)| own.pair != pair);
        let left: Vec<_> = inside.map(|(own, control)| (own, control.clone())).collect();
        for (own, _) in left.iter().rev() {
            self.replace(&at.path, *own..own + 1, "", None);
        }
        for (_, control) in left {
            self.insert_inline(&at.path, at.offset, Inline::Control(control));
            at.offset += 1;
        }
        self.edit_control(&at, |own| {
            if let Some(Setting::Field(own)) = &mut own.setting {
                own.modified = false;
            }
        });
        let end = self.paragraph(&at.path).and_then(|own| {
            let mut later = own.controls().filter(|(own, _)| *own > at.offset);
            later.next().map(|(own, _)| own)
        });
        at.offset += 1;
        self.replace(&at.path, at.offset..end.unwrap_or(at.offset), guide, shape);
        at
    }

    /// 바로 이 자리에 잇달아 놓인, 짝의 시작 표시들
    fn begins_at(&self, at: &Position) -> Vec<Inline> {
        let Some(paragraph) = self.paragraph(&at.path) else {
            return vec![];
        };
        let units = paragraph.units()[at.offset..].iter();
        let count = units.take_while(|unit| has_inline(**unit)).count();
        let begins = |inline: &&Inline| matches!(inline, Inline::Control(c) if c.begins_pair());
        let inlines = paragraph.inlines()[paragraph.inline_index(at.offset)..].iter();
        inlines.take(count).take_while(begins).cloned().collect()
    }

    fn controls_to_keep(
        &self,
        from: &Position,
        to: &Position,
        goes: impl Fn(&Control) -> bool,
    ) -> Vec<(Position, Inline)> {
        let mut inside = vec![];
        for index in from.path.index()..=to.path.index() {
            let path = from.path.with_index(index);
            let Some(paragraph) = self.paragraph(&path) else {
                continue;
            };
            let start = if path == from.path { from.offset } else { 0 };
            let end = if path == to.path { to.offset } else { paragraph.len() };
            let own = paragraph.controls().filter(|(at, _)| (start..end).contains(at));
            inside.extend(own.map(|(offset, control)| {
                let at = Position {
                    path: path.clone(),
                    offset,
                };
                (at, control.clone())
            }));
        }
        let is_whole = |control: &Control| {
            control.pair.is_some() && inside.iter().filter(|(_, other)| other.pair == control.pair).count() == 2
        };
        let removed = |control: &Control| is_whole(control) || is_character(control) || goes(control);
        let kept = inside.iter().filter(|(_, control)| !removed(control));
        kept.map(|(at, control)| (at.clone(), Inline::Control(control.clone())))
            .collect()
    }
}

/// 몇 겹 안의 문단인가. 본문이면 0이다.
fn depth(path: &ParagraphPath) -> usize {
    std::iter::successors(path.owner(), |(owner, _)| owner.path.owner()).count()
}

fn lead_columns(own: &Paragraph) -> Vec<(usize, Arc<Control>)> {
    let own = leads(own).filter(|(_, own)| own.kind == ControlKind::Columns);
    own.map(|(at, own)| (at, own.clone())).collect()
}

/// 구역의 첫 문단이면 그 앞에 놓인 구역과 단의 설정
pub(crate) fn leads(own: &Paragraph) -> impl Iterator<Item = (usize, &Arc<Control>)> {
    let begins = own.controls().any(|(_, own)| own.kind == ControlKind::SectionStart);
    let start = if begins { own.text_start() } else { 0 };
    let is_setting = |own: &Control| matches!(own.kind, ControlKind::SectionStart | ControlKind::Columns);
    own.controls().filter(move |(at, own)| *at < start && is_setting(own))
}

/// 문단이 아니라 그 자리에 매인 것인가. 책갈피나 필드의 짝은 글의 것이다.
pub(crate) fn belongs_to_place(control: &Control) -> bool {
    let setting = match &control.setting {
        Some(Setting::NewNumber(own)) => own.kind == NumberKind::Page,
        Some(Setting::HeaderFooter(_) | Setting::PageNumber(_) | Setting::PageParity(_) | Setting::Hidden(_)) => true,
        _ => false,
    };
    setting || matches!(control.kind, ControlKind::SectionStart | ControlKind::Columns)
}

/// 글자처럼 쓰는 컨트롤인가. 겹친 글자와 덧말은 표나 그림과 달리 글의 일부라, 글을 지우면 함께 지워진다.
pub fn is_character(control: &Control) -> bool {
    matches!(control.kind, ControlKind::Overlap | ControlKind::Ruby)
}

/// 글자처럼 놓이지 않아 보이는 곳이 커서에서 멀 수 있는 표나 그림인가
pub fn floats(control: &Control) -> bool {
    control.kind.is_object() && control.frame.as_deref().is_some_and(|own| !own.as_character)
}

/// 화면에 보이는 컨트롤인가. 커서가 글자처럼 하나씩 지나가고, 고른 글과 함께 지워진다.
pub fn is_visible(control: &Control) -> bool {
    let number = matches!(control.setting, Some(Setting::AutoNumber(_)));
    control.kind.is_object() || control.kind == ControlKind::Note || number
}
