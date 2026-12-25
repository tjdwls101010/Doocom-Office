//! 쪽마다 되풀이하는 것: 쪽 번호의 값, 어느 쪽에 어느 머리말과 꼬리말이 오는지, 감추기, 구분선. 규칙은 `docs/layout-rules.md`의 「쪽마다 되풀이하는 것」에 있다.

use crate::{
    content::{Column, Sheet},
    decor::line,
    labels::formatted,
    pages::Frame,
};
use doocom_geom::{
    drawing::{Item, Point},
    unit::HwpUnit,
};
use doocom_model::{
    document::Section,
    number::{HeaderFooter, Hidden, MasterPage, MasterPages, NumberFormat, NumberKind, PageEdge, PageNumber, Pages},
    paragraph::{Control, Setting},
    position::Position,
    section_setup::{NoteLineLength, NoteShape, Shown},
    style::Border,
};
use std::sync::Arc;

/// 문단에 놓인 컨트롤과 그 자리
pub(crate) type Placed = (Position, Arc<Control>);

/// 앞 쪽에서 이어지는 것
#[derive(Default)]
pub(crate) struct Running {
    number: u32,
    /// 짝수 쪽과 홀수 쪽의 머리말
    headers: [Option<Placed>; 2],
    footers: [Option<Placed>; 2],
    page_number: Option<PageNumber>,
    /// 양쪽, 짝수 쪽, 홀수 쪽의 바탕쪽
    masters: [Option<Master>; 3],
    /// 이 구역의 마지막 쪽과 임의 쪽의 바탕쪽
    special: Vec<(MasterPage, Master)>,
}

/// 쪽에 놓을 바탕쪽 하나
#[derive(Clone)]
pub(crate) struct Master {
    /// 구역 정의
    pub placed: Placed,
    /// 그 바탕쪽 목록들 가운데 몇 번째인가
    pub list: usize,
    /// 본문보다 앞에 놓는다.
    pub in_front: bool,
}

/// 쪽 하나에 놓일 것
#[derive(Default)]
pub(crate) struct Face {
    pub number: u32,
    pub header: Option<Placed>,
    pub footer: Option<Placed>,
    pub page_number: Option<PageNumber>,
    /// 이 쪽의 바탕쪽들. 먼저 놓을 것부터다.
    pub masters: Vec<Master>,
    /// 쪽 테두리와 쪽 배경이 보이는가
    pub border: bool,
    pub background: bool,
}

impl Face {
    pub fn is_even(&self) -> bool {
        self.number.is_multiple_of(2)
    }
}

impl Running {
    /// `first`는 문서의 첫 쪽의 번호다.
    pub fn new(first: u16) -> Self {
        Running {
            number: u32::from(first).saturating_sub(1),
            ..Running::default()
        }
    }

    /// 다음 쪽으로 간다. `page`는 구역에서 몇 번째 쪽인지(0부터)와 구역의 쪽수, `controls`는 이 쪽의 본문에 있는 컨트롤들이다.
    pub fn turn(&mut self, section: &Section, page: (usize, usize), controls: &[Placed]) -> Face {
        let setup = &section.setup;
        let first = page.0 == 0;
        self.number = self.number.saturating_add(1);
        if first {
            if let Some(start) = setup.start_numbers.page {
                self.number = start.into();
            }
            // 규칙 "홀수 쪽에서 시작": 맞지 않으면 번호 하나를 건너뛴다. 빈 쪽을 넣지는 않는다.
            let fits = match setup.starts_on {
                Pages::Every => true,
                Pages::Even => self.number.is_multiple_of(2),
                Pages::Odd => !self.number.is_multiple_of(2),
            };
            self.number = self.number.saturating_add(u32::from(!fits));
        }
        let mut hidden = Hidden::default();
        if first {
            self.special.clear();
            hidden.header = setup.first_page.hide_header;
            hidden.footer = setup.first_page.hide_footer;
            hidden.page_number = setup.first_page.hide_page_number;
            hidden.master_page = setup.first_page.hide_master_page;
        }
        let hides = |shown: Shown| match shown {
            Shown::EveryPage => false,
            Shown::ExceptFirst => first,
            Shown::OnlyFirst => !first,
        };
        hidden.border = hides(setup.first_page.border);
        hidden.background = hides(setup.first_page.background);
        for (at, control) in controls {
            match &control.setting {
                Some(Setting::NewNumber(own)) if own.kind == NumberKind::Page => self.number = own.number.into(),
                Some(Setting::PageNumber(own)) => self.page_number = Some(*own),
                Some(Setting::Hidden(own)) => {
                    hidden.header |= own.header;
                    hidden.footer |= own.footer;
                    hidden.page_number |= own.page_number;
                    hidden.master_page |= own.master_page;
                    hidden.border |= own.border;
                    hidden.background |= own.background;
                }
                Some(Setting::HeaderFooter(own)) => self.replace(own, (at.clone(), control.clone())),
                Some(Setting::MasterPages(own)) => self.define_masters(own, &(at.clone(), control.clone())),
                _ => {}
            }
        }
        let side = usize::from(!self.number.is_multiple_of(2));
        let shown = |own: &[Option<Placed>; 2], hidden: bool| own[side].clone().filter(|_| !hidden);
        Face {
            number: self.number,
            header: shown(&self.headers, hidden.header),
            footer: shown(&self.footers, hidden.footer),
            page_number: self
                .page_number
                .filter(|own| own.place.is_some() && !hidden.page_number),
            masters: match hidden.master_page {
                true => vec![],
                false => self.masters_on(page),
            },
            border: !hidden.border,
            background: !hidden.background,
        }
    }

    /// 규칙 "이어지는 바탕쪽": 새 구역이 정한 갈래만 바뀌고 나머지는 앞 구역의 것이 이어진다. 홀수 쪽만 정한 구역의 짝수 쪽에는 앞 구역의 짝수 쪽 것이 온다. 양쪽을 정하면 모두 바뀐다.
    fn define_masters(&mut self, own: &[MasterPage], placed: &Placed) {
        let with = |list: usize, own: &MasterPage| Master {
            placed: placed.clone(),
            list,
            in_front: own.in_front,
        };
        if own.iter().any(|own| own.pages == MasterPages::Every) {
            self.masters = [None, None, None];
        }
        for (list, page) in own.iter().enumerate() {
            let master = with(list, page);
            match page.pages {
                MasterPages::Every => self.masters[0] = Some(master),
                MasterPages::Even => self.masters[1] = Some(master),
                MasterPages::Odd => self.masters[2] = Some(master),
                MasterPages::Last | MasterPages::At(_) => self.special.push((*page, master)),
            }
        }
    }

    /// 규칙 "바탕쪽의 우선순위": 임의 쪽과 마지막 쪽의 것이 짝수·홀수 쪽의 것을, 그것이 양쪽의 것을 대신한다. 적힌 차례와는 상관없다.
    fn masters_on(&self, (page, count): (usize, usize)) -> Vec<Master> {
        let is_at = |own: &MasterPage| matches!(own.pages, MasterPages::At(at) if usize::from(at) == page + 1);
        let is_last = |own: &MasterPage| own.pages == MasterPages::Last && page + 1 == count;
        let mut special = self.special.iter();
        let special = special
            .clone()
            .find(|own| is_at(&own.0))
            .or_else(|| special.find(|own| is_last(&own.0)));
        let side = if self.number.is_multiple_of(2) { 1 } else { 2 };
        let usual = self.masters[side].as_ref().or(self.masters[0].as_ref());
        let usual = usual.filter(|_| special.is_none_or(|(own, _)| own.overlaps));
        usual.into_iter().chain(special.map(|own| &own.1)).cloned().collect()
    }

    /// 규칙 "머리말의 자리": 이 컨트롤이 있는 쪽부터 같은 갈래의 앞엣것을 대신한다. 양쪽이면 짝수와 홀수를 모두 대신한다.
    fn replace(&mut self, own: &HeaderFooter, placed: Placed) {
        let sides = match own.edge {
            PageEdge::Top => &mut self.headers,
            PageEdge::Bottom => &mut self.footers,
        };
        if own.pages != Pages::Odd {
            sides[0] = Some(placed.clone());
        }
        if own.pages != Pages::Even {
            sides[1] = Some(placed);
        }
    }
}

/// 줄표를 뺀 쪽 번호의 글
pub(crate) fn plain_page_number(own: &PageNumber, number: u32) -> String {
    let format = NumberFormat {
        number_kind: own.number_kind,
        ..NumberFormat::default()
    };
    formatted(&format, number)
}

/// 쪽 번호의 글. 줄표가 있으면 번호의 양옆에 한 칸씩 띄어 붙인다.
pub(crate) fn page_number_text(own: &PageNumber, number: u32) -> String {
    let text = plain_page_number(own, number);
    match own.dash {
        Some(dash) => format!("{dash} {text} {dash}"),
        None => text,
    }
}

/// 각주 묶음의 위에 긋는 선. `top`은 첫 각주의 위 끝이다.
pub(crate) fn note_line(shape: &NoteShape, column: Frame, top: HwpUnit) -> Vec<Item> {
    let Some(border) = &shape.line else { return vec![] };
    let length = match shape.line_length {
        NoteLineLength::Length(length) => length.min(column.width),
        NoteLineLength::ThirdOfColumn => HwpUnit(column.width.0 / 3),
        NoteLineLength::Column => column.width,
    };
    let y = f64::from((top - shape.below_line).0);
    let (from, to) = (f64::from(column.left.0), f64::from((column.left + length).0));
    ruled(border, Point { x: from, y }, Point { x: to, y })
}

/// 단들 사이의 선. 단 묶음마다 이웃한 두 단의 가운데에, 단의 위 끝에서 그 묶음의 가장 긴 단이 끝나는 곳까지 긋는다.
pub(crate) fn column_lines(sheet: &Sheet, page: usize, body: Frame) -> Vec<Item> {
    let columns: Vec<_> = sheet.columns.iter().filter(|column| column.page == page).collect();
    let mut out = vec![];
    for pair in columns.windows(2) {
        let [left, right] = pair else { continue };
        let Some(border) = &left.setting.line else { continue };
        if left.block != right.block {
            continue;
        }
        let block = columns.iter().filter(|column| column.block == left.block);
        let bottom = block.map(|column| content_bottom(column)).fold(left.top, HwpUnit::max);
        let middle = (left.left + left.width + right.left).0 as f64 / 2.0 + f64::from(body.left.0);
        let at = |y: HwpUnit| Point {
            x: middle,
            y: f64::from((body.top + y).0),
        };
        out.extend(ruled(border, at(left.top), at(bottom)));
    }
    out
}

/// 단에 놓인 것이 끝나는 곳. 본문의 위 끝에서 잰다.
fn content_bottom(column: &Column) -> HwpUnit {
    let lines = column.lines.iter().map(|own| own.line.top + own.line.height);
    let objects = column.objects.iter().map(|own| {
        let height = own
            .fragment
            .as_ref()
            .map_or(own.object.height, |fragment| fragment.height);
        own.top + height
    });
    column.top + lines.chain(objects).fold(HwpUnit::ZERO, HwpUnit::max)
}

fn ruled(border: &Border, from: Point, to: Point) -> Vec<Item> {
    let across = if from.x == to.x {
        Point { x: 1.0, y: 0.0 }
    } else {
        Point { x: 0.0, y: 1.0 }
    };
    line(border.kind, border.color, crate::decor::dots(border), from, to, across).collect()
}
