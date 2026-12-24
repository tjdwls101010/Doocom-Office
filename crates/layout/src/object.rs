//! 글 밖의 개체(표, 그림, 글상자, 수식)의 크기와, 글이 비켜 갈 자리

use crate::{
    content::{Block, Part, Remark},
    flow::Field,
    table::{Breaker, Fragment, Grid},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    frame::{Align, Area, CaptionSide, Extent, Frame, TextFlow, TextWrap},
    paragraph::Control,
};
use std::{ops::Range, sync::Arc};

/// 개체 옆에 글을 놓을 수 있는 가장 좁은 폭. 0.2인치다.
const LEAST_BESIDE: HwpUnit = HwpUnit(1440);

/// 안의 글까지 놓아 크기가 정해진 개체
#[derive(Debug)]
pub(crate) struct Object {
    pub control: Arc<Control>,
    pub frame: Frame,
    /// 캡션과 바깥 여백을 뺀 크기
    pub width: HwpUnit,
    pub height: HwpUnit,
    pub caption: Option<Arc<Block>>,
    pub inside: Inside,
}

#[derive(Debug)]
pub(crate) enum Inside {
    Table {
        grid: Arc<Grid>,
        cells: Vec<Arc<Block>>,
    },
    /// 글상자마다의 글. `Control::lists`의 순번과 짝이다.
    Texts(Vec<(usize, Arc<Block>)>),
}

/// 문단이 단에서 차지하는 좌우 끝
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Margins {
    pub left: HwpUnit,
    pub right: HwpUnit,
}

/// 가로 구간. 단의 왼쪽 끝에서 잰다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Span {
    pub left: HwpUnit,
    pub right: HwpUnit,
}

/// 개체가 막는 자리. 세로는 단의 위 끝에서 잰다.
#[derive(Clone, Debug)]
pub(crate) struct Zone {
    pub top: HwpUnit,
    pub bottom: HwpUnit,
    pub span: Span,
    /// 옆에 글을 두지 않는다.
    pub whole: bool,
    pub flow: TextFlow,
    /// 개체를 품은 문단(목록에서의 순번)과 그 안의 자리
    pub owner: (usize, usize),
}

impl Object {
    /// 글을 밀어내는, 줄에 들지 않은 개체인가
    pub fn pushes_text(&self) -> bool {
        !self.frame.as_character && !matches!(self.frame.wrap, TextWrap::BehindText | TextWrap::InFrontOfText)
    }

    /// 품은 칸을 키우는가. 글의 앞이나 뒤에 놓여 글을 밀지 않는 것도 키운다.
    pub fn fills_cell(&self) -> bool {
        !self.frame.as_character && !self.is_on_paper()
    }

    /// 규칙 "칸 밖의 개체": 칸 안에 달렸어도 자리의 기준이 쪽이나 종이이고 본문 안으로 제한하지 않은 개체는, 칸을 키우지 않고 종이 위 제자리에 놓인다.
    pub fn is_on_paper(&self) -> bool {
        self.is_fixed() && !self.frame.keep_in_page
    }

    /// 바깥 여백과 캡션까지 넣은 크기
    pub fn outer_width(&self) -> HwpUnit {
        let beside = self
            .frame
            .caption
            .filter(|own| matches!(own.side, CaptionSide::Left | CaptionSide::Right));
        let beside = beside.map_or(HwpUnit::ZERO, |own| own.width + own.gap);
        self.width + self.frame.margin.left + self.frame.margin.right + beside
    }

    pub fn outer_height(&self) -> HwpUnit {
        self.height + self.around()
    }

    /// 개체의 위아래로 더 차지하는 길이
    pub fn around(&self) -> HwpUnit {
        self.frame.margin.top + self.frame.margin.bottom + self.caption_height()
    }

    /// 위나 아래에 놓인 캡션과 그 간격
    pub fn caption_height(&self) -> HwpUnit {
        let own = self
            .frame
            .caption
            .filter(|own| matches!(own.side, CaptionSide::Top | CaptionSide::Bottom));
        match (own, &self.caption) {
            (Some(own), Some(text)) => text.height + own.gap,
            _ => HwpUnit::ZERO,
        }
    }

    /// 차지하는 자리의 위 끝에서 개체의 위 끝까지
    pub fn body_top(&self) -> HwpUnit {
        let above = self.frame.caption.is_some_and(|own| own.side == CaptionSide::Top);
        self.frame.margin.top + if above { self.caption_height() } else { HwpUnit::ZERO }
    }

    /// 단에서 차지하는 가로 구간
    pub fn span(&self, field: &Field, column: Span, margins: Margins) -> Span {
        let own = self.outer_width();
        let width = column.right - column.left;
        let (start, room) = match self.frame.horizontal.area {
            Area::Paragraph => (margins.left, width - margins.left - margins.right),
            Area::Column => (HwpUnit::ZERO, width),
            Area::Page => (-column.left, field.width),
            Area::Paper => (-column.left - field.paper_left, field.paper_width),
        };
        let offset = self.frame.horizontal.offset;
        let left = match self.frame.horizontal.align {
            // 성진: 안쪽과 바깥쪽을 홀수 쪽처럼 본다. 맞쪽 편집의 짝수 쪽을 뒤집게 되면 쪽 번호를 받아야 한다.
            Align::Start | Align::Inside => start + offset,
            Align::Center => start + HwpUnit((room - own).0.div_euclid(2)) + offset,
            Align::End | Align::Outside => start + room - own - offset,
        };
        Span {
            left,
            right: left + own,
        }
    }

    /// 차지하는 자리의 위 끝. `line`은 개체가 달린 줄의 위 끝, `column_top`은 단의 위 끝이고 본문의 위 끝에서 잰다.
    pub fn top(&self, field: &Field, line: HwpUnit, column_top: HwpUnit) -> HwpUnit {
        let vertical = self.frame.vertical;
        if field.endless && self.is_fixed() {
            // 칸 안에서는 쪽과 종이 대신 칸의 위 끝에서 잰다.
            return vertical.offset.max(HwpUnit::ZERO);
        }
        let own = self.outer_height();
        let (start, room) = match vertical.area {
            Area::Page => (HwpUnit::ZERO, field.height),
            Area::Paper => (-field.paper_top, field.paper_height),
            Area::Paragraph | Area::Column => {
                // 규칙 "쪽 영역 안으로 제한": 문단의 위로 나가지 않는다.
                let offset = match self.frame.keep_in_page {
                    true => vertical.offset.max(HwpUnit::ZERO),
                    false => vertical.offset,
                };
                return line + offset;
            }
        };
        let top = match vertical.align {
            Align::Start | Align::Inside => vertical.offset,
            Align::Center => HwpUnit((room - own).0.div_euclid(2)) + vertical.offset,
            Align::End | Align::Outside => room - own - vertical.offset,
        };
        start + top - column_top
    }

    /// 안의 글에 달린 각주. `fragment`가 있으면 거기에 놓인 줄의 것만이다. `offset`은 이 개체가 놓인 자리다.
    pub fn remarks(&self, offset: usize, fragment: Option<&Fragment>) -> Vec<Remark> {
        let mut out = vec![];
        let mut add = |list: usize, block: &Block, shown: &dyn Fn(usize) -> bool| {
            for (line, paragraph, remark) in block.remarks.iter().filter(|(line, ..)| shown(*line)) {
                let _ = line;
                let mut remark = remark.clone();
                remark.route.insert(0, (offset, list, *paragraph));
                out.push(remark);
            }
        };
        match &self.inside {
            Inside::Texts(texts) => texts.iter().for_each(|(list, block)| add(*list, block, &|_| true)),
            Inside::Table { cells, .. } => match fragment {
                None => cells
                    .iter()
                    .enumerate()
                    .for_each(|(list, block)| add(list, block, &|_| true)),
                Some(fragment) => {
                    for part in fragment.cells.iter().filter(|part| !part.repeated) {
                        let block = &cells[part.cell];
                        if block.remarks.is_empty() {
                            continue;
                        }
                        let pieces = &block.pieces;
                        let shown = &pieces[part.pieces.start.min(pieces.len())..part.pieces.end.min(pieces.len())];
                        let has = |line: usize| {
                            shown
                                .iter()
                                .any(|(_, own)| matches!(own, Part::Line(own) if *own == line))
                        };
                        add(part.cell, block, &has);
                    }
                }
            },
        }
        out
    }

    /// 칸 안에 든 표가 나뉠 수 있는 줄들의 묶음과, 표의 위 끝에서 잰 위아래 끝
    pub fn divisible_rows(&self) -> Vec<(Range<usize>, HwpUnit, HwpUnit)> {
        match &self.inside {
            Inside::Table { grid, .. } if !self.frame.as_character => grid.divisible_rows(),
            _ => vec![],
        }
    }

    /// 쪽에서 나뉘는 표면 앞에서부터 떼어 낼 준비
    pub fn breaker(&self) -> Option<Breaker> {
        match &self.inside {
            Inside::Table { grid, .. } => Some(Breaker::new(grid.clone())),
            Inside::Texts(_) => None,
        }
    }

    /// 자리가 문단이 아니라 쪽이나 종이로 정해지는가
    pub fn is_fixed(&self) -> bool {
        matches!(self.frame.vertical.area, Area::Page | Area::Paper)
    }
}

/// 개체에 적힌 크기
pub(crate) fn extent(extent: Extent, areas: impl Fn(Area) -> HwpUnit) -> HwpUnit {
    match extent {
        Extent::Length(length) => length,
        Extent::Share { area, share } => HwpUnit((i64::from(areas(area).0) * i64::from(share) / 10_000) as i32),
    }
}

impl Zone {
    /// 높이가 `height`인 줄을 `y`에 놓으면 이 개체에 닿는가
    fn meets(&self, y: HwpUnit, height: HwpUnit) -> bool {
        y < self.bottom && y + height > self.top
    }

    /// 개체의 양옆에서 글을 쓸 수 있는 구간
    fn beside(&self, free: Span) -> impl Iterator<Item = Span> {
        let left = Span {
            left: free.left,
            right: free.right.min(self.span.left),
        };
        let right = Span {
            left: free.left.max(self.span.right),
            right: free.right,
        };
        let (left_width, right_width) = (left.right - left.left, right.right - right.left);
        let (on_left, on_right) = match self.flow {
            TextFlow::Both => (true, true),
            TextFlow::Left => (true, false),
            TextFlow::Right => (false, true),
            TextFlow::Larger => (left_width >= right_width, left_width < right_width),
        };
        let left = (on_left && left_width >= LEAST_BESIDE).then_some(left);
        let right = (on_right && right_width >= LEAST_BESIDE).then_some(right);
        [left, right].into_iter().flatten()
    }

    /// 이 개체의 옆에는 줄을 놓을 수 없는가
    fn blocks(&self, column: Span) -> bool {
        let width = column.right - column.left;
        let outside = self.span.right <= HwpUnit::ZERO || self.span.left >= width;
        let whole = Span {
            left: HwpUnit::ZERO,
            right: width,
        };
        !outside && (self.whole || self.beside(whole).next().is_none())
    }
}

/// 높이가 `height`인 줄을 놓을 수 있는, `y`에서 가장 가까운 아래 자리
pub(crate) fn below<'a>(
    zones: impl Iterator<Item = &'a Zone> + Clone,
    column: Span,
    mut y: HwpUnit,
    height: HwpUnit,
) -> HwpUnit {
    loop {
        let mut met = zones
            .clone()
            .filter(|zone| zone.meets(y, height) && zone.blocks(column));
        match met.next() {
            // 아래로 가지 않는 구간은 없다: 닿는 구간의 바닥은 언제나 `y`보다 아래다.
            Some(zone) => y = zone.bottom,
            None => return y,
        }
    }
}

/// `y`에 높이 `height`인 줄을 놓을 때 글이 놓이는 가로 구간들
pub(crate) fn openings<'a>(
    zones: impl Iterator<Item = &'a Zone>,
    line: Span,
    y: HwpUnit,
    height: HwpUnit,
) -> Vec<Span> {
    let mut free = vec![line];
    for zone in zones.filter(|zone| !zone.whole && zone.meets(y, height)) {
        let around = |span: Span| {
            let apart = zone.span.right <= span.left || zone.span.left >= span.right;
            let kept = apart.then_some(span);
            let beside = (!apart).then(|| zone.beside(span)).into_iter().flatten();
            kept.into_iter().chain(beside)
        };
        free = free.into_iter().flat_map(around).collect();
    }
    free
}
