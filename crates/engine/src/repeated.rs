//! 쪽마다 되풀이하는 글(머리말, 꼬리말, 바탕쪽)을 고치기. 본문을 고치는 동안에는 눌러도 들어가지 않고, 들어가 있는 동안에는 눌리고 보이는 것이 그 글뿐이다.

use crate::{
    address::{Address, ObjectAddress},
    cmd::page::plain_text,
    format::names::{Alignment, Pages as Shown},
    session::Session,
};
use doocom_layout::{Frame, Page, Pages};
use doocom_model::{
    number::PageEdge,
    paragraph::{Control, ControlKind, ListRole, Setting},
    position::{ParagraphPath, Position},
    protection::Protection,
};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatedKind {
    Header,
    Footer,
    MasterPage,
}

/// 지금 고치는, 쪽마다 되풀이하는 글이 한 쪽에서 차지한 자리
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepeatedText {
    pub kind: RepeatedKind,
    /// 그 글의 첫 문단. 같은 갈래의 다른 글과 가른다.
    pub list: ParagraphPath,
    pub area: Frame,
    /// 커서가 보이는 쪽인가. 같은 글이 다른 쪽에도 보인다.
    pub has_caret: bool,
}

/// 한 쪽에 쓰이거나 그 쪽의 문단에 달린 머리말이나 꼬리말
#[derive(Clone, Debug, Serialize)]
pub struct Running {
    /// 이 쪽에 실제로 보이는가. 문단에 달려 있어도 감추었거나 다른 쪽의 것이면 보이지 않는다. 거기에 새로 달면 그것을 바꾸게 된다.
    pub shown: bool,
    pub kind: RepeatedKind,
    /// 놓일 쪽. 이름은 `page.header`의 `pages`다.
    pub pages: Shown,
    pub object: ObjectAddress,
    /// 이것을 달아 둔 문단이 놓인 쪽(1부터). 여기서부터 쓰인다.
    pub from_page: usize,
    /// 글만 한 문단이고 모양이 하나면 그 글. 번호는 `{page}`와 `{pages}`다. `page.header`에 도로 주어도 잃는 것이 없을 때만 있다.
    pub text: Option<String>,
    /// 첫 문단의 정렬
    pub alignment: Option<Alignment>,
}

/// 되풀이하는 글을 드나들 때 기억할 것
#[derive(Clone, Default)]
pub(crate) struct Whereabouts {
    /// 화면에 보이는 쪽
    viewed: Option<usize>,
    /// 고치는 글과, 커서를 보일 쪽
    pinned: Option<(ParagraphPath, usize)>,
    /// 본문에 마지막으로 있던 자리. 나올 때 돌아간다.
    body: Option<Position>,
}

impl Whereabouts {
    /// 붙들었던 때로 돌아간다. 그사이 스크롤해서 보고 있는 쪽은 그대로다.
    pub fn go_back(&mut self, held: Whereabouts) {
        (self.pinned, self.body) = (held.pinned, held.body);
    }

    /// 문서가 바뀌어 기억하던 곳들이 옮겨 갔다. 갈 곳이 없어진 것은 잊는다.
    pub fn follow(
        &mut self,
        path: impl Fn(&ParagraphPath) -> Option<ParagraphPath>,
        at: impl Fn(&Position) -> Option<Position>,
    ) {
        self.pinned = self.pinned.take().and_then(|(own, page)| Some((path(&own)?, page)));
        self.body = self.body.take().and_then(|own| at(&own));
    }
}

fn kind_of(control: &Control, list: usize) -> Option<RepeatedKind> {
    match (&control.setting, control.lists.get(list)?.role) {
        (Some(Setting::HeaderFooter(own)), _) => Some(match own.edge {
            PageEdge::Top => RepeatedKind::Header,
            PageEdge::Bottom => RepeatedKind::Footer,
        }),
        (_, ListRole::MasterPage) if control.kind == ControlKind::SectionStart => Some(RepeatedKind::MasterPage),
        _ => None,
    }
}

impl Session {
    /// 이 자리를 품은 되풀이하는 글의 첫 문단과 그 갈래. 본문이면 `None`이다.
    pub(crate) fn repeated_around(&self, at: &Position) -> Option<(ParagraphPath, RepeatedKind)> {
        let mut around = std::iter::successors(at.path.owner(), |(own, _)| own.path.owner());
        around.find_map(|(owner, list)| {
            let paragraph = self.document().paragraph(&owner.path)?;
            let (_, control) = paragraph.controls().find(|(at, _)| *at == owner.offset)?;
            Some((ParagraphPath::inside(&owner, list, 0), kind_of(control, list)?))
        })
    }

    /// 커서가 든 되풀이하는 글의 첫 문단
    pub(crate) fn repeated_text(&self) -> Option<ParagraphPath> {
        Some(self.repeated_around(self.caret())?.0)
    }

    /// 화면에 보이는 쪽을 알린다. 되풀이하는 글에 들어갈 때 여기서 가장 가까운 쪽에 커서를 보인다.
    pub fn look_at(&mut self, page: usize) {
        self.whereabouts.viewed = Some(page);
    }

    /// 커서와 고른 것을 찾을 쪽들. 되풀이하는 글을 고치는 중이면 한 쪽에 그 글만 있고(보이지 않으면 아무것도 없고), 아니면 문서의 배치 그대로다.
    pub fn active_pages(&mut self) -> Pages {
        let list = self.repeated_text();
        let pages = self.pages().clone();
        let Some(list) = list else {
            self.whereabouts.pinned = None;
            return pages;
        };
        let near = match &self.whereabouts.pinned {
            Some((own, page)) if *own == list => *page,
            _ => self
                .whereabouts
                .viewed
                .unwrap_or_else(|| self.page_defining(&pages, &list)),
        };
        // 감추었거나 다른 머리말로 바뀌어 어느 쪽에도 보이지 않을 수 있다. 본문의 쪽을 주면 고치는 것과 다른 것이 잡힌다.
        let Some(page) = pages.repeats_near(&list, near) else {
            self.whereabouts.pinned = None;
            return pages.emptied();
        };
        self.whereabouts.pinned = Some((list.clone(), page));
        pages.repeated_on(page, &list).unwrap_or(pages)
    }

    /// 커서가 되풀이하는 글에 있는데 그 글이 지금 어느 쪽에도 보이지 않는가. 감추었거나, 놓일 쪽이 없어졌거나, 찾기로 들어갔을 때다.
    pub fn is_out_of_sight(&mut self) -> bool {
        let Some(list) = self.repeated_text() else { return false };
        self.pages().repeats_near(&list, 0).is_none()
    }

    /// 되풀이하는 글을 적어 둔 본문 문단이 놓인 쪽
    fn page_defining(&self, pages: &Pages, list: &ParagraphPath) -> usize {
        let holds = |page: &Page| {
            let mut lines = page.lines().iter();
            lines.any(|line| line.path == ParagraphPath::body(list.section(), list.body_index()))
        };
        pages.iter().position(|page| holds(page)).unwrap_or(0)
    }

    /// 본문에 있을 때의 자리를 기억한다. 커서를 옮긴 뒤마다 부른다.
    pub(crate) fn remember_body(&mut self) {
        if self.repeated_text().is_none() {
            self.whereabouts.body = Some(self.caret().clone());
        }
    }

    /// 두 번 누른 자리에 되풀이하는 글이 있으면 그 안에 커서를 두고 참을 준다. 본문의 글과 겹치면 본문이 먼저다. 배포용 문서는 고칠 수 없으므로 들어가지 않는다.
    pub fn enter_repeated(&mut self, page: usize, x: f64, y: f64) -> bool {
        if matches!(self.document().protection, Protection::Distribution { .. }) {
            return false;
        }
        self.commit_composing();
        let pages = self.pages().clone();
        let Some(own) = pages.iter().nth(page) else {
            return false;
        };
        // 앞에 보이는 것부터 본다.
        let found = own.repeated().rev().find_map(|text| {
            let list = text.repeats()?;
            let first = Position {
                path: list.clone(),
                offset: 0,
            };
            let (_, kind) = self.repeated_around(&first)?;
            is_pressed(text, kind, own, (x, y)).then_some(list)
        });
        let Some(list) = found else { return false };
        self.put_in_repeated(&pages, page, list, (x, y))
    }

    fn put_in_repeated(&mut self, pages: &Pages, page: usize, list: ParagraphPath, (x, y): (f64, f64)) -> bool {
        let Some(spot) = pages.repeated_on(page, &list).and_then(|own| own.hit(page, x, y)) else {
            return false;
        };
        // 어느 쪽의 것을 눌렀는지를 먼저 적어야 그 쪽의 자리로 커서를 고친다.
        self.whereabouts.pinned = Some((list, page));
        self.move_to(spot.position.clone(), false);
        self.move_beside_letter(spot, x, false);
        true
    }

    /// 되풀이하는 글을 고치는 중에 한 번 눌렀을 때. 그 글을 눌렀으면 거기로 옮기고 참을 준다. 다른 곳이면 거짓이고, 본문으로 나가야 한다.
    pub(crate) fn press_in_repeated(&mut self, page: usize, x: f64, y: f64) -> bool {
        let Some((list, kind)) = self.repeated_around(&self.caret().clone()) else {
            return false;
        };
        let pages = self.pages().clone();
        let own = pages.iter().nth(page);
        let text = own.and_then(|own| Some((own, own.repeated_text(&list)?)));
        text.is_some_and(|(own, text)| is_pressed_inside(text, kind, own, (x, y)))
            && self.put_in_repeated(&pages, page, list, (x, y))
    }

    /// 되풀이하는 글에서 본문으로 나온다. 본문에 있었으면 거짓이다.
    pub fn leave_repeated(&mut self) -> bool {
        let Some(list) = self.repeated_text() else { return false };
        let body = self.whereabouts.body.clone().unwrap_or(Position {
            path: ParagraphPath::body(list.section(), list.body_index()),
            offset: 0,
        });
        self.move_to(body, false);
        true
    }

    /// 이 쪽에 실제로 쓰이는 머리말과 꼬리말. 앞쪽의 문단에 달린 것도 찾는다. `at`을 주면 그 본문 문단에 달렸지만 이 쪽에 보이지 않는 것도 뒤에 준다.
    pub fn running_on(&mut self, page: usize, at: Option<&Address>) -> Vec<Running> {
        let pages = self.pages().clone();
        let Some(own) = pages.iter().nth(page) else {
            return vec![];
        };
        let shown = own.repeated().filter_map(|own| Some(own.repeats()?.owner()?.0));
        let shown: Vec<Position> = shown.collect();
        let document = self.document();
        let here = at
            .and_then(|own| own.resolve(document).ok())
            .filter(ParagraphPath::is_body);
        let mut hidden: Vec<Position> = vec![];
        if let Some((path, paragraph)) = here.and_then(|path| Some((path.clone(), document.paragraph(&path)?))) {
            let owners = paragraph.controls().map(|(offset, _)| Position {
                path: path.clone(),
                offset,
            });
            hidden.extend(owners.filter(|own| !shown.contains(own)));
            // 한 문단에 같은 것이 둘이면 뒤의 것이 쓰인다.
            hidden.reverse();
        }
        let tell = |owner: &Position, is_shown: bool| {
            let paragraph = document.paragraph(&owner.path)?;
            let (_, control) = paragraph.controls().find(|(at, _)| *at == owner.offset)?;
            let Some(Setting::HeaderFooter(own)) = &control.setting else {
                return None;
            };
            let list = ParagraphPath::inside(owner, 0, 0);
            let shape = document.styles.para_shape(document.paragraph(&list)?.para_shape);
            Some(Running {
                shown: is_shown,
                kind: kind_of(control, 0)?,
                pages: own.pages.into(),
                object: ObjectAddress::of(document, owner)?,
                from_page: self.page_defining(&pages, &list) + 1,
                // 표의 칸에 달린 것은 `page.header`로 고칠 수 없다.
                text: plain_text(control).filter(|_| owner.path.is_body()),
                alignment: shape.map(|own| own.alignment.into()),
            })
        };
        let shown = shown.iter().filter_map(|own| tell(own, true));
        let mut found: Vec<Running> = shown.chain(hidden.iter().filter_map(|own| tell(own, false))).collect();
        found.sort_by_key(|own| own.kind != RepeatedKind::Header);
        found
    }

    /// 되풀이하는 글을 고치는 중이면, 그 글이 `page`쪽에서 차지한 자리. 그 쪽에 그 글이 없으면 `None`이다.
    pub fn repeated_on(&mut self, page: usize) -> Option<RepeatedText> {
        let (list, kind) = self.repeated_around(&self.caret().clone())?;
        self.active_pages();
        let pinned = self.whereabouts.pinned.as_ref().map(|(_, page)| *page);
        let area = self.pages().iter().nth(page)?.repeated_text(&list)?.extent();
        Some(RepeatedText {
            kind,
            list,
            area,
            has_caret: pinned == Some(page),
        })
    }

    /// 되풀이하는 글을 고치는 중이면, 그 글만 놓인 `page`쪽. 본문을 옅게 그린 위에 다시 그린다.
    pub fn repeated_page(&mut self, page: usize) -> Option<std::sync::Arc<Page>> {
        let list = self.repeated_text()?;
        self.pages().iter().nth(page)?.repeated_text(&list).cloned()
    }
}

/// 머리말과 꼬리말은 그 자리의 어디를 눌러도 되고, 거기서 본문으로 넘친 글이나 본문과 겹치는 바탕쪽은 본문의 글이 없는 곳에서만 눌린다.
fn is_pressed(text: &Page, kind: RepeatedKind, page: &Page, (x, y): (f64, f64)) -> bool {
    match kind {
        RepeatedKind::Header | RepeatedKind::Footer => {
            let own = text.frames().first();
            own.is_some_and(|own| holds(own, x, y)) || holds(&text.extent(), x, y) && !page.is_filled_at(x, y)
        }
        RepeatedKind::MasterPage => text.is_filled_at(x, y) && !page.is_filled_at(x, y),
    }
}

/// 이미 고치고 있는 글이 눌렸는가. 들어갈 때와 달리 본문과 겹쳐도 그 글이 먼저다.
fn is_pressed_inside(text: &Page, kind: RepeatedKind, page: &Page, (x, y): (f64, f64)) -> bool {
    let filled = text.is_filled_at(x, y);
    let beside = || {
        text.lines().iter().find(|line| {
            let top = text.top_of(line);
            y >= top && y <= top + f64::from(line.line.height.0)
        })
    };
    match kind {
        // 영역에 걸친 줄은 영역 안에서 누를 수 있으므로, 거기서 본문으로 삐져나온 끝은 본문이다. 온전히 넘친 줄은 거기서만 누를 수 있다.
        RepeatedKind::Header | RepeatedKind::Footer => {
            let reaches = |own: &Frame, top: f64, height: i32| {
                let (start, end) = (f64::from(own.top.0), f64::from((own.top + own.height).0));
                top < end && top + f64::from(height) > start
            };
            let within = beside().is_some_and(|line| {
                let area = text.frames().first();
                area.is_some_and(|own| reaches(own, text.top_of(line), line.line.height.0))
            });
            is_pressed(text, kind, page, (x, y)) || filled && !within
        }
        // 바탕쪽의 틀은 쪽 전체다. 글이 없는 곳은 그 줄의 옆이면서 본문도 비어 있을 때만 그 글로 본다.
        RepeatedKind::MasterPage => {
            filled
                || !page.is_filled_at(x, y)
                    && beside().is_some_and(|line| {
                        let frame = text.frames().get(line.frame);
                        frame.is_some_and(|own| x >= f64::from(own.left.0) && x <= f64::from((own.left + own.width).0))
                    })
        }
    }
}

fn holds(area: &Frame, x: f64, y: f64) -> bool {
    let inside = |at: f64, from: i32, size: i32| at >= f64::from(from) && at <= f64::from(from.saturating_add(size));
    inside(x, area.left.0, area.width.0) && inside(y, area.top.0, area.height.0)
}
