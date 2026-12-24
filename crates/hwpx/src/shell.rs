//! 원본 없이 모델만으로 적는 조각. 종류마다의 `write`가 여기에 적고, 안의 글은 자리만 남겨 두면 `write`가 채운다.

use crate::{
    header::{ResourceNames, name},
    merge::{LIST, PLACE},
    sub_list::{self, TextFrame},
    xml::{Attributes, Writer},
};
use doocom_model::{
    document::PageSetup,
    paragraph::{List, ListRole},
    style::{BorderFillId, ResourceId},
};
use std::fmt::Display;

pub struct Shell<'a> {
    pub writer: Writer,
    pub names: &'a ResourceNames,
    /// 컨트롤 안의 글 목록들
    pub lists: &'a [List],
    /// 개체의 `id`로 쓸, 문서에서 겹치지 않는 번호
    pub id: u32,
    /// 이 컨트롤이 든 구역의 용지. 머리말의 너비를 정한다.
    pub page: PageSetup,
    /// 테두리가 없을 때 가리킬, 보이지 않는 테두리. 이 형식은 0번을 쓰지 않는다.
    pub no_border: BorderFillId,
    pub uses_no_border: bool,
    /// 이 형식에 담지 못한 것
    pub lost: Vec<&'static str>,
}

/// 이름과 값. 종류에 따라 속성이 늘어나는 요소에 쓴다.
pub type Pairs = Vec<(&'static str, String)>;

impl Shell<'_> {
    pub fn leaf(&mut self, tag: &str, attributes: Attributes<'_>) {
        self.writer.leaf(tag, attributes);
    }

    pub fn element(&mut self, tag: &str, attributes: Attributes<'_>, content: impl FnOnce(&mut Self)) {
        self.writer.open(tag, attributes);
        content(self);
        self.writer.close(tag);
    }

    pub fn element_of(&mut self, tag: &str, attributes: &Pairs, content: impl FnOnce(&mut Self)) {
        let own = attributes.iter().map(|(name, value)| (*name, value as &dyn Display));
        self.element(tag, &own.collect::<Vec<_>>(), content);
    }

    pub fn border(&mut self, border: Option<BorderFillId>) -> u32 {
        self.uses_no_border |= border.is_none();
        border.unwrap_or(self.no_border).0
    }

    /// 그림이나 OLE 개체의 이름. 가리킬 것이 없으면 한글처럼 비워 둔다.
    pub fn resource(&mut self, id: Option<ResourceId>) -> String {
        let Some(id) = id else { return String::new() };
        let own = self.names.listed(id);
        if own.is_none() {
            self.lost.push("목록에 없는 그림");
        }
        own.unwrap_or_default().to_owned()
    }

    /// 이 구실을 하는 `nth`번째 글 목록의 순번
    pub fn list_of(&self, role: ListRole, nth: usize) -> Option<usize> {
        let own = self.lists.iter().enumerate().filter(|(_, list)| list.role == role);
        own.map(|(at, _)| at).nth(nth)
    }

    /// 글 목록의 틀과 자리. 목록이 없으면 빈 문단이 놓인다.
    pub fn list(&mut self, frame: TextFrame, list: Option<usize>) {
        self.element_of("hp:subList", &sub_list::attributes(frame), |shell| {
            match list {
                Some(list) => shell.leaf(PLACE, &[(LIST, &list)]),
                None => shell.leaf(PLACE, &[(LIST, &"")]),
            };
        });
    }
}

/// 값의 이름. 이 형식에 없는 값이면 `usual`을 적는다. 적은 것을 다시 읽어 견주는 쪽이 달라진 것을 알린다.
pub fn named<T: PartialEq>(names: &crate::header::Names<T>, value: &T, usual: &'static str) -> &'static str {
    name(names, value).unwrap_or(usual)
}
