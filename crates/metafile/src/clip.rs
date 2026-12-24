//! 자르기 영역 스택(`ClipStack`)과 같은 자르기 상태의 이웃 항목을 한 묶음(`Group`)으로 합치는 `ClipEmitter`.
//!
//! 겹친 `Group`의 자르기는 서로 교집합이므로, 여러 교집합(`Include`)과 제외(`Exclude`)를
//! 각각 별도의 중첩 `Group`으로 감싸면 겹친 제외 사각형이 다시 열리는 문제 없이 진짜 교집합·차집합을 표현한다.

use crate::error::Error;
use crate::gdi::{intersect_rect, rect_segments};
use crate::limits::{MAX_CLIP_LAYERS, MAX_OUTPUT_ITEMS, MAX_TOTAL_CLIP_SEGMENTS};
use doocom_geom::drawing::{FillRule, Group, Item, Rect, Segment, Transform};
use std::sync::Arc;

#[derive(Clone)]
pub(crate) enum ClipLayer {
    Include(Arc<Vec<Segment>>, FillRule),
    Exclude(Rect),
}

/// 현재 DC의 자르기 상태. `Clone` 시 `Arc`만 복사해 `SaveDC`/`RestoreDC`가 가볍다.
#[derive(Clone, Default)]
pub(crate) struct ClipStack {
    pub(crate) layers: Vec<ClipLayer>,
    /// 빈 경로·빈 교집합 등으로 아무것도 그려지지 않아야 하는 상태.
    pub(crate) empty: bool,
    pub(crate) id: u64,
}

impl ClipStack {
    pub(crate) fn reset(&mut self, next_id: &mut u64) {
        if !self.layers.is_empty() || self.empty {
            self.layers.clear();
            self.empty = false;
            *next_id += 1;
            self.id = *next_id;
        }
    }

    pub(crate) fn replace_include(&mut self, segs: Vec<Segment>, rule: FillRule, next_id: &mut u64) {
        self.layers.clear();
        if segs.is_empty() {
            self.empty = true;
        } else {
            self.empty = false;
            self.layers.push(ClipLayer::Include(Arc::new(segs), rule));
        }
        *next_id += 1;
        self.id = *next_id;
    }

    pub(crate) fn push_include(&mut self, segs: Vec<Segment>, rule: FillRule, next_id: &mut u64) {
        if self.empty {
            return;
        }
        if segs.is_empty() {
            self.empty = true;
            self.layers.clear();
        } else if self.layers.len() < MAX_CLIP_LAYERS {
            self.layers.push(ClipLayer::Include(Arc::new(segs), rule));
        }
        *next_id += 1;
        self.id = *next_id;
    }

    pub(crate) fn push_include_rect(&mut self, rect: Rect, next_id: &mut u64) {
        if self.empty {
            return;
        }
        if rect.width <= 0.0 || rect.height <= 0.0 {
            self.empty = true;
            self.layers.clear();
            *next_id += 1;
            self.id = *next_id;
            return;
        }
        self.push_include(rect_segments(rect), FillRule::NonZero, next_id);
    }

    pub(crate) fn push_exclude_rect(&mut self, rect: Rect, next_id: &mut u64) {
        if self.empty || rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        if self.layers.len() < MAX_CLIP_LAYERS {
            self.layers.push(ClipLayer::Exclude(rect));
            *next_id += 1;
            self.id = *next_id;
        }
    }
}

/// 자르기가 같은 이웃 항목을 한 `Group` 묶음에 모아 경로 복사 폭주를 막는 출력기.
pub(crate) struct ClipEmitter {
    canvas: Rect,
    items: Vec<Item>,
    batch_clip_id: u64,
    batch_layers: Vec<ClipLayer>,
    batch: Vec<Item>,
    total_items: usize,
    total_clip_segments: usize,
}

impl ClipEmitter {
    pub(crate) fn new(canvas: Rect) -> Self {
        Self {
            canvas,
            items: Vec::new(),
            batch_clip_id: 0,
            batch_layers: Vec::new(),
            batch: Vec::new(),
            total_items: 0,
            total_clip_segments: 0,
        }
    }

    pub(crate) fn push(&mut self, clip: &ClipStack, item: Item) -> Result<(), Error> {
        if clip.empty {
            return Ok(());
        }
        self.total_items += 1;
        if self.total_items > MAX_OUTPUT_ITEMS {
            return Err(Error::LimitExceeded("출력 항목 수 상한 초과"));
        }
        if !self.batch.is_empty() && clip.id != self.batch_clip_id {
            self.flush()?;
        }
        if self.batch.is_empty() {
            self.batch_clip_id = clip.id;
            self.batch_layers = clip.layers.clone();
        }
        self.batch.push(item);
        Ok(())
    }

    /// 임시 추가 사각형 자르기(`ETO_CLIPPED` 등)가 붙은 단일 항목을 출력한다.
    pub(crate) fn push_with_extra_rect(
        &mut self,
        clip: &ClipStack,
        extra: Rect,
        item: Item,
        next_id: &mut u64,
    ) -> Result<(), Error> {
        let mut temp = clip.clone();
        temp.push_include_rect(extra, next_id);
        self.push(&temp, item)
    }

    pub(crate) fn flush(&mut self) -> Result<(), Error> {
        if self.batch.is_empty() {
            return Ok(());
        }
        let batch = std::mem::take(&mut self.batch);
        let layers = std::mem::take(&mut self.batch_layers);
        if layers.is_empty() {
            self.items.extend(batch);
            return Ok(());
        }
        let mut current = batch;
        // 안쪽 레이어부터 바깥쪽 레이어 순으로 중첩 Group을 감싼다.
        for layer in layers.into_iter().rev() {
            let (segs, rule) = match layer {
                ClipLayer::Include(segs, rule) => ((*segs).clone(), rule),
                ClipLayer::Exclude(ex) => {
                    // 바깥 테두리를 캔버스 영역으로 두고, 뺄 사각형을 캔버스 안으로 잘라
                    // 바깥쪽이 EvenOdd로 도로 열리지 않게 한다.
                    let clamped = intersect_rect(self.canvas, ex);
                    if clamped.width <= 0.0 || clamped.height <= 0.0 {
                        continue;
                    }
                    let mut segs = rect_segments(self.canvas);
                    segs.extend(rect_segments(clamped));
                    (segs, FillRule::EvenOdd)
                }
            };
            self.total_clip_segments = self.total_clip_segments.saturating_add(segs.len());
            if self.total_clip_segments > MAX_TOTAL_CLIP_SEGMENTS {
                return Err(Error::LimitExceeded("자르기 경로 누적 세그먼트 상한 초과"));
            }
            current = vec![Item::Group(Group {
                transform: Transform::IDENTITY,
                clip: Some((segs, rule)),
                items: current,
            })];
        }
        self.items.extend(current);
        Ok(())
    }

    pub(crate) fn finish(mut self) -> Result<Vec<Item>, Error> {
        self.flush()?;
        Ok(self.items)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.items.is_empty() && self.batch.is_empty()
    }
}
