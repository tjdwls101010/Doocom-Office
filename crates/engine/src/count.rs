//! 글자를 센다. 화면이 칠 때와 끌어 고를 때마다 물으므로, 글을 만들지 않고 문단의 단위를 바로 센다.

use crate::{picked::Picked, session::Session};
use doocom_model::{
    document::Document,
    paragraph::{Control, ControlKind, Inline, List, ListRole, OBJECT, Paragraph},
    position::ParagraphPath,
};
use serde::Serialize;
use std::{ops::Range, sync::Arc};

/// 글자의 수. 문서 정보(`Statistics`)와 같은 셈이다: 이모지도 한 글자이고, 문단을 나누는 것은 글자가 아니다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Count {
    /// 빈칸까지
    pub characters: usize,
    pub characters_without_spaces: usize,
}

impl Count {
    /// `range` 안의 글과, `counts`가 참인 목록에 든 글까지
    fn add(&mut self, paragraph: &Paragraph, range: Range<usize>, counts: &impl Fn(&Control, &List) -> bool) {
        let units = paragraph.units()[range.clone()].iter().copied();
        for own in char::decode_utf16(units.filter(|unit| *unit != OBJECT)) {
            self.characters += 1;
            self.characters_without_spaces += usize::from(!own.is_ok_and(char::is_whitespace));
        }
        if range == (0..paragraph.len()) {
            // 자리를 찾지 않아도 되는 때가 대부분이다.
            for inline in paragraph.inlines() {
                if let Inline::Control(control) = inline {
                    self.add_inside(control, counts);
                }
            }
        } else {
            let held = paragraph.controls().filter(|(at, _)| range.contains(at));
            held.for_each(|(_, control)| self.add_inside(control, counts));
        }
    }

    fn add_inside(&mut self, control: &Control, counts: &impl Fn(&Control, &List) -> bool) {
        for list in control.lists.iter().filter(|own| counts(control, own)) {
            self.add_all(&list.paragraphs, counts);
        }
    }

    fn add_all(&mut self, paragraphs: &[Arc<Paragraph>], counts: &impl Fn(&Control, &List) -> bool) {
        for own in paragraphs {
            self.add(own, 0..own.len(), counts);
        }
    }
}

/// 본문을 고르면 함께 골라지는 글인가. 머리말, 바탕쪽, 메모, 숨은 설명은 그 문단에 달려 있을 뿐 고른 자리에 보이지 않는다.
fn is_picked_along(control: &Control, list: &List) -> bool {
    control.kind != ControlKind::HiddenComment
        && !matches!(
            list.role,
            ListRole::HeaderFooter | ListRole::MasterPage | ListRole::Memo
        )
}

/// `path`의 문단이 든 목록. 문단마다 길을 따라 찾으면, 긴 문단에 붙은 표의 칸에서는 그때마다 그 문단을 처음부터 훑는다.
fn list_of<'a>(document: &'a Document, path: &ParagraphPath) -> Option<&'a [Arc<Paragraph>]> {
    let Some((owner, list)) = path.owner() else {
        return Some(&document.sections.get(path.section())?.paragraphs);
    };
    let paragraph = document.paragraph(&owner.path)?;
    let (_, control) = paragraph.controls().find(|(at, _)| *at == owner.offset)?;
    Some(&control.lists.get(list)?.paragraphs)
}

impl Session {
    /// 문서 전체의 글자 수. 표, 글상자, 주석, 머리말, 바탕쪽의 글까지다.
    pub fn count(&self) -> Count {
        let mut out = Count::default();
        for own in &self.document().sections {
            out.add_all(&own.paragraphs, &|_, _| true);
        }
        out
    }

    /// 고른 글의 글자 수. 고른 범위에 놓인 표와 글상자와 주석의 글까지 세고, 셀 블록이면 고른 칸들의 글이다. 글을 고르지 않았으면(커서, 개체) `None`이다.
    pub fn selection_count(&self) -> Option<Count> {
        let mut out = Count::default();
        match &self.picked {
            Some(Picked::Object(_)) => return None,
            Some(Picked::Cells { table, first, last }) => {
                let paragraph = self.document().paragraph(&table.path)?;
                let (_, control) = paragraph.controls().find(|(at, _)| *at == table.offset)?;
                let own = control.table.as_deref()?;
                for at in own.cells_in(own.block_of(*first, *last)?) {
                    out.add_all(&control.lists.get(at)?.paragraphs, &is_picked_along);
                }
            }
            None => {
                let Range { start, end } = self.selection()?;
                // 구역을 넘는 것은 본문뿐이다. 한 구역 안이면 칸이나 주석 안의 목록일 수도 있다.
                for section in start.path.section()..=end.path.section() {
                    let (is_first, is_last) = (section == start.path.section(), section == end.path.section());
                    let list = match (is_first, is_last) {
                        (true, _) => list_of(self.document(), &start.path)?,
                        (_, true) => list_of(self.document(), &end.path)?,
                        _ => &self.document().sections.get(section)?.paragraphs,
                    };
                    let from = if is_first { start.path.index() } else { 0 };
                    let to = if is_last { end.path.index() } else { usize::MAX };
                    for (index, own) in list.iter().enumerate().skip(from).take_while(|(index, _)| *index <= to) {
                        let left = if is_first && index == from { start.offset } else { 0 };
                        let right = if is_last && index == to { end.offset } else { own.len() };
                        out.add(own, left.min(right)..right, &is_picked_along);
                    }
                }
            }
        }
        Some(out)
    }
}
