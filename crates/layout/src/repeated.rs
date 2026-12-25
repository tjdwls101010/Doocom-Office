//! 쪽마다 되풀이하는 글(머리말, 꼬리말, 바탕쪽)의 안에 커서를 두기. 본문을 보는 쪽은 이 글을 모른 채로 두고, 고치는 동안에만 그 글 하나만 놓인 쪽들을 따로 내준다.

use crate::pages::{Frame, Page, PageLine, Pages};
use doocom_geom::unit::HwpUnit;
use doocom_model::{position::ParagraphPath, stored_layout::SettledLayout};
use std::sync::Arc;

impl Page {
    /// 이 쪽에 되풀이된 글들. 본문보다 앞에 그리는 것이 뒤에 온다.
    pub fn repeated(&self) -> impl DoubleEndedIterator<Item = &Arc<Page>> {
        self.running().iter().chain(self.overlays())
    }

    /// 이 쪽이 되풀이하는 글 하나만 놓인 것이면 그 글의 첫 문단. 본문이거나 쪽 번호면 `None`이다.
    pub fn repeats(&self) -> Option<ParagraphPath> {
        let first = self.lines().iter().find(|line| line.frame == 0)?;
        (!first.path.is_body()).then(|| first.path.with_index(0))
    }

    /// 되풀이한 글이 차지한 자리. 적힌 높이보다 글이 길면 글까지다.
    pub fn extent(&self) -> Frame {
        let mut out = self.frames().first().copied().unwrap_or_default();
        let bottom = |own: &Frame| own.top + own.height;
        let lines = self.lines().iter().map(|line| Frame {
            top: self.frame_of(line).top + line.line.top,
            height: line.line.height,
            ..out
        });
        let (top, end) = lines.fold((out.top, bottom(&out)), |(top, end), own| {
            (top.min(own.top), end.max(bottom(&own)))
        });
        (out.top, out.height) = (top, (end - top).max(HwpUnit::ZERO));
        out
    }
}

impl Pages {
    /// 되풀이하는 글 `list`가 놓인 쪽 가운데 `near`에서 가장 가까운 쪽
    pub fn repeats_near(&self, list: &ParagraphPath, near: usize) -> Option<usize> {
        let shown = self
            .iter()
            .enumerate()
            .filter(|(_, page)| page.repeated_text(list).is_some());
        shown.map(|(page, _)| page).min_by_key(|page| page.abs_diff(near))
    }

    /// 아무것도 놓이지 않은 같은 수의 쪽
    pub fn emptied(&self) -> Pages {
        let blank = self.iter().map(|page| Arc::new(page.blank()));
        Pages::new(blank.collect(), SettledLayout::default())
    }

    /// `page`쪽에는 되풀이하는 글 `list`만 있고 다른 쪽은 빈 것. 쪽의 번호는 그대로다. 그 쪽에 그 글이 없으면 `None`이다.
    pub fn repeated_on(&self, page: usize, list: &ParagraphPath) -> Option<Pages> {
        let own = self.iter().nth(page)?.repeated_text(list)?.clone();
        let blank = Arc::new(own.blank());
        let mut pages = vec![blank; self.iter().len()];
        pages[page] = own;
        Some(Pages::new(pages, SettledLayout::default()))
    }
}

impl Page {
    /// 이 점에 글이나 개체가 있는가. 쪽마다 되풀이하는 것은 세지 않는다.
    pub fn is_filled_at(&self, x: f64, y: f64) -> bool {
        let within = |at: f64, from: f64, to: f64| at >= from && at <= to;
        let in_text = |line: &PageLine| {
            let top = self.top_of(line);
            within(y, top, top + f64::from(line.line.height.0)) && {
                let edges = self.boundaries(line, None);
                edges
                    .first()
                    .zip(edges.last())
                    .is_some_and(|(from, to)| within(x, *from, *to))
            }
        };
        let on_object = |area: &Frame| {
            let (left, top) = (f64::from(area.left.0), f64::from(area.top.0));
            within(x, left, left + f64::from(area.width.0)) && within(y, top, top + f64::from(area.height.0))
        };
        self.objects().iter().any(|own| on_object(&own.area)) || self.lines().iter().any(in_text)
    }

    /// 이 쪽에 놓인, `list`에서 시작하는 되풀이하는 글
    pub fn repeated_text(&self, list: &ParagraphPath) -> Option<&Arc<Page>> {
        self.repeated().find(|own| own.repeats().as_ref() == Some(list))
    }
}
