//! 쪽마다 되풀이하는 것: 쪽 번호의 값, 어느 쪽에 어느 머리말과 꼬리말이 오는지, 감추기, 구분선. 규칙은 `docs/layout-rules.md`의 「쪽마다 되풀이하는 것」에 있다.

use crate::{content::Sheet, decor::line, labels::formatted, pages::Frame};
use doocom_geom::{
    drawing::{Item, Point},
    unit::HwpUnit,
};
use doocom_model::{
    document::Section,
    number::{HeaderFooter, Hidden, NumberFormat, NumberKind, PageEdge, PageNumber, Pages},
    paragraph::{Control, Setting},
    position::Position,
    section_setup::{NoteLineLength, NoteShape},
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
}

/// 쪽 하나에 놓일 것
#[derive(Default)]
pub(crate) struct Face {
    pub number: u32,
    pub header: Option<Placed>,
    pub footer: Option<Placed>,
    pub page_number: Option<PageNumber>,
}

impl Face {
    pub fn is_even(&self) -> bool {
        self.number.is_multiple_of(2)
    }
}

impl Running {
    /// 다음 쪽으로 간다. `first`는 구역의 첫 쪽인지, `controls`는 이 쪽의 본문에 있는 컨트롤들이다.
    pub fn turn(&mut self, section: &Section, first: bool, controls: &[Placed]) -> Face {
        let setup = &section.setup;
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
            hidden.header = setup.first_page.hide_header;
            hidden.footer = setup.first_page.hide_footer;
            hidden.page_number = setup.first_page.hide_page_number;
        }
        for (at, control) in controls {
            match &control.setting {
                Some(Setting::NewNumber(own)) if own.kind == NumberKind::Page => self.number = own.number.into(),
                Some(Setting::PageNumber(own)) => self.page_number = Some(*own),
                Some(Setting::Hidden(own)) => {
                    hidden.header |= own.header;
                    hidden.footer |= own.footer;
                    hidden.page_number |= own.page_number;
                }
                Some(Setting::HeaderFooter(own)) => self.replace(own, (at.clone(), control.clone())),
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
        }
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

/// 쪽 번호의 글. 줄표가 있으면 번호의 양옆에 한 칸씩 띄어 붙인다.
pub(crate) fn page_number_text(own: &PageNumber, number: u32) -> String {
    let format = NumberFormat {
        number_kind: own.number_kind,
        ..NumberFormat::default()
    };
    let text = formatted(&format, number);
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

/// 단들 사이의 선. 단 묶음마다 이웃한 두 단의 가운데에, 단의 위 끝에서 `bottom`까지 긋는다.
pub(crate) fn column_lines(sheet: &Sheet, page: usize, body: Frame) -> Vec<Item> {
    let columns: Vec<_> = sheet.columns.iter().filter(|column| column.page == page).collect();
    let mut out = vec![];
    for (index, pair) in columns.windows(2).enumerate() {
        let [left, right] = pair else { continue };
        let Some(border) = &left.setting.line else { continue };
        if left.block != right.block {
            continue;
        }
        // 묶음의 아래 끝은 다음 묶음의 위 끝이고, 마지막 묶음이면 본문의 끝이다.
        let next = columns[index..].iter().find(|column| column.block != left.block);
        let bottom = next.map_or(body.height, |column| column.top);
        let middle = (left.left + left.width + right.left).0 as f64 / 2.0 + f64::from(body.left.0);
        let at = |y: HwpUnit| Point {
            x: middle,
            y: f64::from((body.top + y).0),
        };
        out.extend(ruled(border, at(left.top), at(bottom)));
    }
    out
}

fn ruled(border: &Border, from: Point, to: Point) -> Vec<Item> {
    let across = if from.x == to.x {
        Point { x: 1.0, y: 0.0 }
    } else {
        Point { x: 0.0, y: 1.0 }
    };
    line(border.kind, border.color, crate::decor::dots(border), from, to, across).collect()
}
