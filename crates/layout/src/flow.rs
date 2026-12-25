//! 문단 목록 하나를 단에 위에서부터 놓는다. 본문은 쪽과 단을 넘어가고, 칸·글상자·각주·머리말은 끝이 없는 단 하나에 놓는다.
//!
//! 한글이 저장한 줄의 자리가 있으면, 연 순간에 같은 규칙으로 놓아 보며 "우리 예측과 저장값의 차이"를 줄마다 적어 둔다(배우기). 다시 놓을 때는 예측에 그 차이를 더한다. 그래서 고치지 않은 문서는 저장된 배치 그대로이고, 고치면 고친 만큼만 움직인다.

use crate::{
    content::{Column, Hung, Item, Known, Note, Placed, Sheet, Shift, Turn},
    line_break::Shaper,
    measure::Measure,
    object::{Margins, Object, Span, Zone, below, openings},
    reflow::around,
    stored_turn::{Follows, is_beside, turns_page},
    table::{Breaker, Fragment},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    columns::{ColumnKind, ColumnOrder, ColumnWidths, Columns},
    frame::{Align, TextWrap},
    section_setup::NoteShape,
    source_token::SourceToken,
    stored_layout::Line,
    style::Styles,
};
use std::{collections::HashMap, sync::Arc};

/// 다시 놓으며 쪽이 바뀌는 것을 되풀이해 맞추는 한도
///
/// 성진: 고정된 개체가 여럿이면 한도까지 두 답을 오가거나 시작한 쪽에 따라 다른 답으로 모이는 문서가 있어(`issue2019_floating_form_74312`, `page-anchored-band`), 고친 뒤와 다시 연 뒤의 쪽이 드물게 다르다. 실제 문서에서 되풀이되면 문단의 차례대로 한 번에 정하는 쪽으로 바꾼다.
const TURNS: usize = 8;
/// 배분 다단의 높이를 맞출 때 함께 보는 문단의 수
const BALANCED: usize = 600;
/// 다음 문단과 함께 묶인 문단들을 한 번에 보는 수. 한 쪽보다 긴 묶음은 어차피 옮기지 않는다.
const CHAINED: usize = 600;
/// 줄 하나가 잇달아 넘길 수 있는 단의 수. 제 표가 이보다 많은 쪽에 걸친 문서는 없다고 본다. 생각하지 못한 배치에서 앱이 끝없이 돌지 않게 한다.
const TURNS_A_LINE: usize = 5000;
/// 글이 끝난 뒤 넘긴 표를 놓느라 더 여는 쪽의 수
const MOST_PAGES: usize = 20_000;
/// 표와 이만큼까지 겹쳐 적힌 줄은 반올림으로 본다. 10pt 줄의 높이다.
const ROUNDED: HwpUnit = HwpUnit(1000);
/// 한 쪽에서 감추는 빈 줄의 수
const HIDDEN: u8 = 2;

/// 글이 흐르는 영역
#[derive(Clone, Copy, Debug)]
pub(crate) struct Field {
    pub width: HwpUnit,
    pub height: HwpUnit,
    pub paper_width: HwpUnit,
    pub paper_height: HwpUnit,
    /// 종이의 왼쪽 위에서 본문의 왼쪽 위까지
    pub paper_left: HwpUnit,
    pub paper_top: HwpUnit,
    /// 쪽이 없다: 칸, 글상자, 각주
    pub endless: bool,
    /// 쪽의 맨 위에 오는 빈 줄을 감춘다.
    pub hide_empty_lines: bool,
    /// 한 쪽에 있는 단 묶음 사이의 간격
    pub column_gap: HwpUnit,
    pub footnotes: NoteShape,
}

impl Field {
    pub fn endless(width: HwpUnit) -> Self {
        let height = HwpUnit(i32::MAX / 4);
        Field {
            width,
            height,
            paper_width: width,
            paper_height: height,
            paper_left: HwpUnit::ZERO,
            paper_top: HwpUnit::ZERO,
            endless: true,
            hide_empty_lines: false,
            column_gap: HwpUnit::ZERO,
            footnotes: NoteShape::FOOTNOTE,
        }
    }
}

/// 어디까지 놓았는가
#[derive(Clone, Debug)]
struct Cursor {
    page: usize,
    block: usize,
    column: usize,
    /// 새 단을 열 때마다 는다.
    serial: usize,
    /// 본문의 위 끝에서 단의 위 끝까지
    top: HwpUnit,
    /// 단의 위 끝에서 다음 줄까지
    y: HwpUnit,
    /// 이 단에 놓은 줄의 수
    placed: usize,
    /// 앞 단에서 넘어온 개체나 각주가 있다. 놓은 줄이 없어도 빈 단이 아니다.
    carried: bool,
    hidden: u8,
    /// 이 쪽에서 앞 단들이 내려온 가장 아래. 본문의 위 끝에서 잰다.
    low: HwpUnit,
    zones: Vec<Zone>,
    notes: Vec<HwpUnit>,
    /// 각주가 넘쳤으면, 그때 본문이 찬 자리. 그 밑에는 아무것도 더 놓지 않는다.
    full: Option<HwpUnit>,
    /// 다음 단의 맨 위로 넘긴 개체
    waiting: Vec<Waiting>,
    /// 다음 단으로 넘긴 각주
    notes_left: Vec<Note>,
    setting: Arc<Columns>,
    /// 배분 다단에서 맞춘 높이와, 그것을 정한 (쪽, 단 묶음)
    cap: Option<HwpUnit>,
    capped: Option<(usize, usize)>,
    /// 이 단에 마지막으로 놓은 줄
    last: Option<Last>,
    /// 앞 단들에 마지막으로 놓은 줄
    turned_from: Option<Last>,
    /// 저장된 자리에 더해야 이 단의 자리가 되는 값. 저장된 자리를 믿지 않고 다시 놓은 줄부터 0이 아니다.
    base: HwpUnit,
    /// 줄 정보가 없는 문단을 지났다. 쪽 나누기가 있을 때까지 뒤의 저장된 자리를 쓰지 않는다.
    unmoored: bool,
}

/// 저장된 줄을 읽을 때 문단마다 뒤에서 찾는 문단의 순번. 빈 문단이 수만 개 이어진 문서에서 문단마다 끝까지 훑지 않게 뒤에서부터 한 번에 적어 둔다.
#[derive(Clone, Copy, Debug)]
struct Ahead {
    /// 감추는 빈 줄이 아닌 것
    shown: usize,
    /// 이 문단과 같은 자리에 겹친 빈 문단이 아닌 것
    apart: usize,
    /// 글이 있거나 이 문단의 첫 줄보다 위에 적힌 것
    turned: usize,
}

/// 놓은 줄
#[derive(Clone, Copy, Debug)]
struct Last {
    line: Line,
    /// 파일에 적힌 자리. 배울 때 다시 놓은 줄에서만 `line.top`과 다르다.
    written: HwpUnit,
}

impl Last {
    fn as_written(&self) -> Line {
        Line {
            top: self.written,
            ..self.line
        }
    }
}

#[derive(Clone, Debug)]
struct Waiting {
    item: usize,
    offset: usize,
    object: Arc<Object>,
    margins: Margins,
    breaker: Option<Breaker>,
    continued: bool,
    /// 첫 조각을 놓은 단
    began: usize,
}

/// 개체가 달린 줄
struct Host {
    /// 위 간격을 넣기 전의 자리
    y: HwpUnit,
    before: HwpUnit,
    height: HwpUnit,
}

/// 쪽이나 종이에 자리를 정한 개체
#[derive(Clone, Debug)]
struct Fixed {
    item: usize,
    offset: usize,
    object: Arc<Object>,
    margins: Margins,
    column: usize,
    /// 제 문단은 뒤의 쪽에 있다.
    stays: bool,
}

/// 문단에 달린 고정된 개체와 그것이 놓인 쪽
#[derive(Clone, Debug)]
pub(crate) struct Pin {
    paragraph: SourceToken,
    offset: usize,
    page: usize,
    column: usize,
    stays: bool,
}

pub(crate) struct Flow<'a> {
    pub measure: &'a mut Measure,
    pub styles: &'a Arc<Styles>,
    pub field: Field,
    pub items: &'a [Item],
    /// 쪽마다, 자리가 정해진 개체. 같은 쪽의 앞선 줄에도 미치므로 미리 놓아 본 결과를 쓴다.
    fixed: HashMap<usize, Vec<Fixed>>,
    /// 배운 차이. `items`와 짝이다.
    pub learned: Vec<Arc<[Shift]>>,
    pub cuts: Vec<usize>,
    /// 저장된 줄을 읽는 본문이면 `items`와 짝이다.
    ahead: Vec<Ahead>,
    /// 뒤에 다른 구역이 이어진다.
    pub followed: bool,
    /// 문단마다, 저장된 자리가 우리 규칙의 자리와 모두 같은가
    agreed: Vec<bool>,
}

impl<'a> Flow<'a> {
    pub fn new(measure: &'a mut Measure, styles: &'a Arc<Styles>, field: Field, items: &'a [Item]) -> Self {
        Flow {
            measure,
            styles,
            field,
            items,
            fixed: HashMap::new(),
            learned: vec![],
            cuts: vec![],
            ahead: ahead(items, &field),
            followed: false,
            agreed: vec![],
        }
    }

    /// 쪽이나 종이에 자리를 정한 개체가 놓일 쪽을 미리 안다. 연 순간의 것에서 시작하면 되풀이가 같은 답으로 모인다.
    pub fn expect(&mut self, pins: &[Pin]) {
        if pins.is_empty() {
            return;
        }
        let items = self.items.iter().enumerate();
        let items: HashMap<_, _> = items.map(|(index, item)| (item.paragraph.source, index)).collect();
        for pin in pins {
            let Some(item) = items.get(&Some(pin.paragraph)).copied() else {
                continue;
            };
            let own = &self.items[item];
            let object = own.objects.iter().find(|(offset, _)| *offset == pin.offset);
            let Some((_, object)) = object.filter(|(_, object)| object.is_fixed() && object.pushes_text()) else {
                continue;
            };
            self.fixed.entry(pin.page).or_default().push(Fixed {
                item,
                offset: pin.offset,
                object: object.clone(),
                margins: own.rules.margins,
                column: pin.column,
                stays: pin.stays,
            });
        }
    }

    /// 놓은 뒤에, 쪽이나 종이에 자리를 정한 개체가 놓인 쪽
    pub fn pins(&self) -> Vec<Pin> {
        let own = self.fixed.iter();
        let own = own.flat_map(|(page, own)| own.iter().map(move |own| (*page, own)));
        own.filter_map(|(page, own)| {
            Some(Pin {
                paragraph: self.items[own.item].paragraph.source?,
                offset: own.offset,
                page,
                column: own.column,
                stays: own.stays,
            })
        })
        .collect()
    }

    /// 처음부터 끝까지 놓는다.
    ///
    /// 규칙 "고정된 개체의 쪽": 쪽이나 종이에 자리를 정한 개체는 제 문단이 처음 놓이는 쪽의 것이고 그 쪽의 글을 민다. 제 문단까지 다음 쪽으로 밀려나도 따라가지 않는다.
    pub fn run(&mut self) -> Sheet {
        let places = |fixed: &HashMap<usize, Vec<Fixed>>| {
            let own = fixed.iter();
            let own = own.flat_map(|(page, own)| own.iter().map(move |f| (f.item, f.offset, *page, f.column, f.stays)));
            let mut own: Vec<_> = own.collect();
            own.sort_unstable();
            own
        };
        // 처음에 아는 쪽은 고치기 전의 것이라, 달라졌어도 저에게 밀린 것인지 알 수 없다.
        let guessed = !self.fixed.is_empty();
        for turn in 1..TURNS {
            let sheet = self.run_once();
            if self.field.endless {
                return sheet;
            }
            let mut found = self.found(&sheet);
            let (before, after) = (places(&self.fixed), places(&found));
            if before == after {
                return sheet;
            }
            // 달라진 것 가운데 가장 앞의 개체는 저에게 밀린 것이다. 그 앞에서는 달라진 것이 없다.
            let was = before.iter().find(|own| !after.contains(own));
            let new = after.iter().find(|own| !before.contains(own));
            let along = |own: &(usize, usize, usize, usize, bool)| {
                let mut objects = self.items[own.0].objects.iter();
                objects.any(|(offset, object)| *offset == own.1 && goes_along(object))
            };
            if let (Some(was), Some(new)) = (was, new)
                && (was.0, was.1) == (new.0, new.1)
                && new.2 > was.2
                && !(guessed && turn == 1)
                // 저장된 줄이 있으면 어느 쪽의 것인지는 `stands_above`가 안다. 앞 쪽에 두고 놓은 두 쪽의 줄이 모두 적힌 자리에 있으면 우리 규칙대로다.
                && (!matches!(self.items[was.0].known, Known::Stored) || self.agrees_on(&sheet, [was.2, new.2]))
                && !along(new)
                && let Some(own) = found.get_mut(&new.2)
            {
                // 한 문단의 것들은 함께 남는다. 하나씩 남기면 남은 것이 다시 넘어간 것처럼 보인다.
                let remains = |own: &mut Fixed| {
                    let place = |own: &(usize, usize, usize, usize, bool)| (own.0, own.1, own.2);
                    let was = before
                        .iter()
                        .find(|before| place(before) == (own.item, own.offset, was.2));
                    let was = was.filter(|_| own.item == new.0 && !goes_along(&own.object));
                    was.map(|was| (own.column, own.stays) = (was.3, true)).is_some()
                };
                let kept: Vec<Fixed> = own.extract_if(.., remains).collect();
                found.entry(was.2).or_default().extend(kept);
            }
            self.fixed = found;
        }
        self.run_once()
    }

    /// 이 쪽들에 놓은, 저장된 줄이 있는 문단이 모두 우리 규칙의 자리와 같은가
    fn agrees_on(&self, sheet: &Sheet, pages: [usize; 2]) -> bool {
        let columns = sheet.columns.iter().filter(|column| pages.contains(&column.page));
        let mut lines = columns.flat_map(|column| &column.lines);
        lines.all(|own| self.agreed[own.item] || !matches!(self.items[own.item].known, Known::Stored))
    }

    /// 놓인 결과에서, 글을 미는 고정된 개체가 놓인 쪽
    fn found(&self, sheet: &Sheet) -> HashMap<usize, Vec<Fixed>> {
        let mut found: HashMap<usize, Vec<Fixed>> = HashMap::new();
        for column in &sheet.columns {
            let own = column.objects.iter();
            for hung in own.filter(|hung| hung.object.is_fixed() && hung.object.pushes_text()) {
                let above = self.stands_above(sheet, column, hung);
                // 앞 쪽에 남긴 개체도 제 글자가 든 줄이 바로 다음 쪽에 있을 때만 그대로 둔다. 고쳐서 줄이 멀어졌으면 줄의 쪽에서 다시 정한다. 문단의 첫 줄로 보면, 앞 쪽에서 시작해 이 줄만 넘어간 문단의 개체를 놓친다.
                let of_line = self.is_kept(column.page, hung).then(|| {
                    let holds = |own: &Placed| {
                        own.item == hung.item
                            && (own.first || own.line.start <= hung.offset)
                            && (own.last || hung.offset < own.end)
                    };
                    let mut columns = sheet.columns.iter();
                    let own = columns.find(|column| column.lines.iter().any(holds));
                    own.map_or(column.page, |column| column.page)
                });
                let (page, stays) = match of_line {
                    Some(page) if page == column.page + 1 => (column.page, true),
                    Some(page) => (page, false),
                    None if above => (column.page - 1, true),
                    None => (column.page, false),
                };
                found.entry(page).or_default().push(Fixed {
                    item: hung.item,
                    offset: hung.offset,
                    object: hung.object.clone(),
                    margins: self.items[hung.item].rules.margins,
                    column: self.index_of(column, sheet),
                    stays,
                });
            }
        }
        found
    }

    /// 저장된 줄로 보아 이 개체가 앞 쪽의 것인가. 앞 쪽의 줄이 이 개체의 아래 끝에 정확히 닿아 있거나, 이 쪽의 첫 줄이 앞 쪽에 들어가지 못한 까닭이 이 개체뿐이면 그렇다.
    fn stands_above(&self, sheet: &Sheet, column: &Column, hung: &Hung) -> bool {
        let stored = |item: usize| matches!(self.items[item].known, Known::Stored);
        if !stored(hung.item) || goes_along(&hung.object) {
            return false;
        }
        let before = |placed: &Placed| {
            if placed.first {
                self.items[placed.item].rules.before
            } else {
                HwpUnit::ZERO
            }
        };
        let previous = sheet.columns.iter().filter(|own| own.page + 1 == column.page);
        let zone_on = |own: &Column, object: &Object| {
            let top = object.top(&self.field, HwpUnit::ZERO, own.top);
            let span = Span {
                left: own.left,
                right: own.left + own.width,
            };
            self.zone(object, top, span, Margins::default(), (hung.item, hung.offset))
        };
        previous.into_iter().any(|own| {
            let zone = zone_on(own, &hung.object);
            let mut end = HwpUnit::ZERO;
            let touches = own.lines.iter().any(|placed| {
                let apart = end + before(placed) < placed.line.top;
                end = placed.line.top + placed.line.text_height + placed.line.spacing;
                // 놓은 자리는 이 개체를 앞 쪽에 있다고 보고 민 것일 수 있어, 파일에 적힌 자리로 본다.
                let mut written = self.items[placed.item].lines.iter();
                let written = written.any(|own| own.start == placed.line.start && own.top == zone.bottom);
                stored(placed.item) && apart && written
            });
            if touches {
                let mut others = own.objects.iter().filter(|other| other.object.is_fixed());
                return !others.any(|other| zone_on(own, &other.object).bottom == zone.bottom);
            }
            let Some(next) = column.lines.first().filter(|next| stored(next.item)) else {
                return false;
            };
            let rules = self.items[next.item].rules;
            let turns_itself = next.first && (rules.starts_page || rules.starts_column);
            let heights: Vec<HwpUnit> = own.notes.iter().map(|note| note.height).collect();
            let limit = self.field.height - own.top - self.notes_height(&heights);
            let fits = |top: HwpUnit| top + next.line.height.min(next.line.text_height) <= limit;
            let top = end + before(next);
            let span = Span {
                left: own.left,
                right: own.left + own.width,
            };
            let pushed = below([&zone].into_iter(), span, top, next.line.height);
            !turns_itself && fits(top) && !fits(pushed)
        })
    }

    /// 제 문단과 떨어뜨려 `page`에 남긴 개체인가
    fn is_kept(&self, page: usize, hung: &Hung) -> bool {
        let own = self.fixed.get(&page).into_iter().flatten();
        own.into_iter()
            .any(|own| own.stays && (own.item, own.offset) == (hung.item, hung.offset))
    }

    /// 한 단 묶음 안에서 몇 번째 단인가
    fn index_of(&self, column: &Column, sheet: &Sheet) -> usize {
        let same = sheet
            .columns
            .iter()
            .filter(|other| (other.page, other.block) == (column.page, column.block));
        same.take_while(|other| !std::ptr::eq(*other, column)).count()
    }

    fn run_once(&mut self) -> Sheet {
        let mut sheet = Sheet::default();
        self.learned.clear();
        self.cuts.clear();
        self.agreed = vec![false; self.items.len()];
        let setting = Arc::new(Columns::default());
        let mut cursor = Cursor {
            page: 0,
            block: 0,
            column: 0,
            serial: 0,
            top: HwpUnit::ZERO,
            y: HwpUnit::ZERO,
            placed: 0,
            carried: false,
            hidden: 0,
            low: HwpUnit::ZERO,
            zones: vec![],
            notes: vec![],
            full: None,
            waiting: vec![],
            notes_left: vec![],
            setting,
            cap: None,
            capped: None,
            last: None,
            turned_from: None,
            base: HwpUnit::ZERO,
            unmoored: false,
        };
        // 첫 단은 첫 문단의 단 설정을 읽고 연다.
        if let Some(first) = self.items.first().and_then(|item| item.columns.last()) {
            cursor.setting = first.clone();
        }
        self.open(&mut cursor, Some(&mut sheet));
        for index in 0..self.items.len() {
            self.paragraph(&mut cursor, index, &mut sheet);
        }
        // 넘긴 개체와 각주가 남았으면 쪽을 더 연다.
        while !cursor.waiting.is_empty() || !cursor.notes_left.is_empty() {
            let left = (cursor.waiting.len(), cursor.notes_left.len());
            self.turn(&mut cursor, false, Some(&mut sheet));
            let stuck = cursor.waiting.iter().all(|waiting| waiting.breaker.is_none())
                && left == (cursor.waiting.len(), cursor.notes_left.len())
                && cursor.notes_left.is_empty();
            // 성진: 본문이 표의 조각만큼 얇은 깨진 문서에서 표를 끝없이 나누지 않게 한다. 이보다 긴 문서를 만나면 늘린다.
            if stuck || cursor.page > MOST_PAGES {
                break;
            }
        }
        sheet
    }

    /// 단들의 가로 구간
    fn columns(&self, setting: &Columns) -> Vec<Span> {
        columns(setting, self.field.width)
    }

    fn column(&self, cursor: &Cursor) -> Span {
        let own = self.columns(&cursor.setting);
        own[cursor.column.min(own.len() - 1)]
    }

    /// 지금 자리에 새 단을 연다. 기다리던 개체와 각주를 먼저 놓는다.
    fn open(&mut self, cursor: &mut Cursor, mut sheet: Option<&mut Sheet>) {
        let span = self.column(cursor);
        if let Some(sheet) = sheet.as_deref_mut() {
            sheet.columns.push(Column {
                page: cursor.page,
                left: span.left,
                top: cursor.top,
                width: span.right - span.left,
                block: cursor.block,
                setting: cursor.setting.clone(),
                ..Column::default()
            });
        }
        cursor.serial += 1;
        cursor.y = HwpUnit::ZERO;
        cursor.placed = 0;
        cursor.carried = !(cursor.waiting.is_empty() && cursor.notes_left.is_empty());
        cursor.hidden = 0;
        cursor.full = None;
        cursor.turned_from = cursor.last.take().or(cursor.turned_from);
        cursor.base = HwpUnit::ZERO;
        cursor.zones.clear();
        let (mut top, mut used) = (HwpUnit::ZERO, HwpUnit::ZERO);
        let mut notes = std::mem::take(&mut cursor.notes_left);
        for waiting in std::mem::take(&mut cursor.waiting) {
            let filled;
            (top, filled) = self.hang_waiting(cursor, waiting, top, &mut notes, sheet.as_deref_mut());
            used = used.max(filled);
        }
        // 규칙 "표 안의 각주": 표가 시작한 쪽에서 조각의 밑에 남은 자리만큼 모두 놓고, 넘친 것은 다음 쪽에서 먼저 온다.
        for note in notes {
            self.add_note(cursor, note, used, sheet.as_deref_mut());
        }
        let fixed = self.fixed.get(&cursor.page).into_iter().flatten();
        let fixed = fixed.filter(|own| {
            let of_paper = matches!(
                own.object.frame.horizontal.area,
                doocom_model::frame::Area::Page | doocom_model::frame::Area::Paper
            );
            of_paper || own.column == cursor.column
        });
        for own in fixed {
            let top = own.object.top(&self.field, HwpUnit::ZERO, cursor.top);
            let zone = self.zone(&own.object, top, span, own.margins, (own.item, own.offset));
            let hung = Hung {
                item: own.item,
                offset: own.offset,
                left: zone.span.left + own.object.frame.margin.left,
                top: top + own.object.body_top(),
                object: own.object.clone(),
                fragment: None,
                continued: false,
                goes_on: false,
            };
            cursor.zones.push(zone);
            // 제 문단이 다음 쪽에 있는 개체는 여기서 놓는다. 한 쪽의 단마다 막지만 한 번만 놓는다.
            if own.stays
                && let Some(sheet) = sheet.as_deref_mut()
            {
                let mut placed = sheet.columns.iter().flat_map(|column| &column.objects);
                let again = placed.any(|other| (other.item, other.offset) == (own.item, own.offset));
                if !again && let Some(column) = sheet.columns.last_mut() {
                    column.objects.push(hung);
                }
            }
        }
    }

    /// 다음 단으로 간다. `page`면 다음 쪽의 첫 단이다.
    fn turn(&mut self, cursor: &mut Cursor, page: bool, sheet: Option<&mut Sheet>) {
        cursor.low = cursor.low.max(cursor.top + self.filled(cursor));
        let across = self.field.footnotes.place == doocom_model::section_setup::NotePlace::AcrossColumns;
        if page || cursor.column + 1 >= usize::from(cursor.setting.count) {
            cursor.page += 1;
            cursor.column = 0;
            cursor.top = HwpUnit::ZERO;
            cursor.low = HwpUnit::ZERO;
            cursor.notes.clear();
        } else {
            cursor.column += 1;
            if !across {
                cursor.notes.clear();
            }
        }
        self.open(cursor, sheet);
    }

    /// 규칙 "단 묶음": 한 쪽에서 단 설정이 바뀌면 앞 단들의 가장 아래에서 구역이 정한 간격만큼 내려와 새 단들이 시작한다.
    fn new_block(&mut self, cursor: &mut Cursor, setting: &Arc<Columns>, sheet: Option<&mut Sheet>) {
        cursor.top = cursor.low.max(cursor.top + self.filled(cursor)) + self.field.column_gap;
        cursor.low = cursor.top;
        cursor.block += 1;
        cursor.column = 0;
        cursor.setting = setting.clone();
        self.open(cursor, sheet);
        cursor.placed = 1;
    }

    /// 단에서 글과 줄을 따라다니는 자리 차지 개체가 찬 아래 끝. 마지막 줄의 줄 간격은 세지 않는다.
    fn filled(&self, cursor: &Cursor) -> HwpUnit {
        let spacing = cursor
            .last
            .map_or(HwpUnit::ZERO, |last| last.line.spacing.max(HwpUnit::ZERO));
        let zones = cursor.zones.iter().filter(|zone| zone.whole && !self.is_fixed(zone));
        zones.map(|zone| zone.bottom).fold(cursor.y - spacing, HwpUnit::max)
    }

    /// 쪽이나 종이에 자리를 정한 개체의 구간인가
    fn is_fixed(&self, zone: &Zone) -> bool {
        let mut objects = self.items[zone.owner.0].objects.iter();
        objects.any(|(offset, object)| *offset == zone.owner.1 && object.is_fixed())
    }

    /// 단에 글이 들어갈 수 있는 아래쪽 끝
    fn limit(&self, cursor: &Cursor) -> HwpUnit {
        if let Some(full) = cursor.full {
            return full;
        }
        cursor
            .cap
            .unwrap_or_else(|| self.field.height - cursor.top - self.notes_height(&cursor.notes))
    }

    /// 각주들과 구분선이 차지하는 높이
    fn notes_height(&self, notes: &[HwpUnit]) -> HwpUnit {
        let shape = &self.field.footnotes;
        let Some(between) = notes.len().checked_sub(1) else {
            return HwpUnit::ZERO;
        };
        let gaps: HwpUnit = std::iter::repeat_n(shape.between_notes, between).sum();
        shape.above_line + shape.below_line + notes.iter().copied().sum() + gaps
    }

    /// 본문이 `y`까지 찬 단에 각주를 놓는다. 다 들어가지 않으면 들어가는 줄까지만 놓고 나머지는 다음 단으로 넘긴다.
    fn add_note(&mut self, cursor: &mut Cursor, note: Note, y: HwpUnit, sheet: Option<&mut Sheet>) {
        let rows = note.remark.block.rows();
        let rows = &rows[note.lines.clone()];
        let Some(first) = rows.first().map(|row| row.0) else {
            return;
        };
        let mut heights = cursor.notes.clone();
        heights.push(HwpUnit::ZERO);
        let room = self.field.height - cursor.top - y - self.notes_height(&heights);
        // 비어 있는 단에도 들어가지 않는 줄은 그대로 놓는다. 아니면 끝없이 넘어간다.
        let empty = cursor.placed == 0 && cursor.notes.is_empty() && y <= HwpUnit::ZERO;
        let least = usize::from(empty && cursor.full.is_none());
        let fits = if cursor.full.is_some() {
            0
        } else {
            rows.iter().take_while(|row| row.1 - first <= room).count().max(least)
        };
        let split = note.lines.start + fits;
        if fits > 0 {
            let height = rows[fits - 1].1 - first;
            cursor.notes.push(height);
            if let Some(column) = sheet.and_then(|sheet| sheet.columns.last_mut()) {
                column.notes.push(Note {
                    lines: note.lines.start..split,
                    height,
                    ..note.clone()
                });
            }
        }
        if split < note.lines.end {
            cursor.full.get_or_insert(y);
            cursor.notes_left.push(Note {
                lines: split..note.lines.end,
                ..note
            });
        }
    }

    fn zone(&self, object: &Object, top: HwpUnit, column: Span, margins: Margins, owner: (usize, usize)) -> Zone {
        Zone {
            top,
            bottom: top + object.outer_height(),
            span: object.span(&self.field, column, margins),
            whole: object.frame.wrap == TextWrap::TopAndBottom,
            flow: object.frame.flow,
            owner,
        }
    }

    /// 표에서 `top`부터 지금 단에 들어가는 만큼 떼어 낸다.
    fn cut(
        &self,
        cursor: &Cursor,
        breaker: &mut Breaker,
        object: &Object,
        top: HwpUnit,
        at_top: bool,
    ) -> Option<Fragment> {
        let room = self.limit(cursor) - top - object.around();
        // 떼어 내지 못하면 다음 단에서 처음부터 다시 한다.
        let mut trial = breaker.clone();
        let fragment = trial.next(room, at_top)?;
        *breaker = trial;
        Some(fragment)
    }

    /// 앞 단에서 넘어온 개체를 `top`에 놓고, 그다음에 올 수 있는 자리와 실제로 찬 자리를 낸다. 안의 각주는 `notes`에 더한다.
    fn hang_waiting(
        &mut self,
        cursor: &mut Cursor,
        mut waiting: Waiting,
        top: HwpUnit,
        notes: &mut Vec<Note>,
        sheet: Option<&mut Sheet>,
    ) -> (HwpUnit, HwpUnit) {
        let span = self.column(cursor);
        let object = waiting.object.clone();
        // 규칙 "나뉜 표의 캡션": 위의 캡션은 첫 조각에만, 아래의 캡션은 마지막 조각에만 있다. 이어진 조각은 위의 캡션이 있던 자리부터 쓴다.
        let above = object.body_top() - object.frame.margin.top;
        let top = if waiting.continued { top - above } else { top };
        let mut zone = self.zone(&object, top, span, waiting.margins, (waiting.item, waiting.offset));
        let mut fragment = None;
        // 조각이 실제로 찬 아래 끝. 이어지는 조각의 구간은 단의 끝까지 막는다.
        let mut used = zone.bottom;
        // 규칙 "넘긴 표의 시작": 넘긴 표는 단의 맨 위에서만 나뉘기 시작한다. 앞 표의 나머지 밑에 통째로 들어가지 않으면 한 단 더 미루고, 이 단은 글로 채운다.
        let whole = !self.field.endless && zone.bottom <= self.limit(cursor);
        if waiting.breaker.is_some() && !waiting.continued && top > HwpUnit::ZERO && !whole {
            cursor.waiting.push(waiting);
            return (top, top);
        }
        if let Some(breaker) = &mut waiting.breaker {
            match self.cut(cursor, breaker, &object, top, top <= HwpUnit::ZERO) {
                Some(own) => {
                    zone.bottom = top + own.height + object.around();
                    used = top + own.height + object.around_part(breaker.finished());
                    fragment = Some(own);
                    if !breaker.finished() {
                        zone.bottom = zone.bottom.max(self.limit(cursor));
                    }
                }
                // 앞의 것들이 자리를 다 썼다. 다시 다음 단으로 간다.
                None => {
                    let used = if waiting.continued { top + above } else { top };
                    cursor.waiting.push(waiting);
                    return (used, used);
                }
            }
        }
        let filled = zone.bottom;
        let goes_on = waiting.breaker.as_ref().is_some_and(|breaker| !breaker.finished());
        if let Some(column) = sheet.and_then(|sheet| sheet.columns.last_mut()) {
            column.objects.push(Hung {
                item: waiting.item,
                offset: waiting.offset,
                left: zone.span.left + object.frame.margin.left,
                top: top + object.body_top(),
                object: object.clone(),
                fragment,
                continued: waiting.continued,
                goes_on,
            });
        }
        let pushes = object.pushes_text();
        if pushes {
            cursor.zones.push(zone);
        }
        if !waiting.continued {
            let remarks = object.remarks(waiting.offset).into_iter();
            notes.extend(remarks.map(|remark| Note::whole(waiting.item, remark)));
        }
        if goes_on {
            waiting.continued = true;
            cursor.waiting.push(waiting);
        }
        (if pushes { filled } else { top.max(HwpUnit::ZERO) }, used)
    }

    /// 문단 하나를 놓는다. 놓기 전에 단 설정과 쪽 나누기를 따른다.
    fn paragraph(&mut self, cursor: &mut Cursor, index: usize, sheet: &mut Sheet) {
        let items = self.items;
        let item = &items[index];
        let mut fresh = false;
        if !self.field.endless {
            let begun = |cursor: &Cursor| cursor.placed > 0 || cursor.carried;
            for setting in &item.columns {
                if begun(cursor) && !item.rules.starts_page {
                    self.new_block(cursor, setting, Some(sheet));
                    fresh = true;
                } else if !Arc::ptr_eq(&cursor.setting, setting) {
                    cursor.setting = setting.clone();
                    // 아직 아무것도 놓지 않은 단이라 너비만 고친다.
                    if !begun(cursor) && cursor.column == 0 {
                        let span = self.column(cursor);
                        if let Some(column) = sheet.columns.last_mut() {
                            (column.left, column.width) = (span.left, span.right - span.left);
                            column.setting = setting.clone();
                        }
                    }
                }
            }
            // 넘친 표의 나머지가 다음 쪽에 놓이면 그 쪽도 지나야 한다. 단 나누기는 그렇지 않다. 표가 넘어온 단이 이미 새 단이다.
            let breaks = item.rules.starts_column && !item.rules.starts_page && !fresh;
            while begun(cursor) && item.rules.starts_page || cursor.placed > 0 && breaks {
                self.turn(cursor, item.rules.starts_page, Some(sheet));
            }
            if !item.columns.is_empty() || cursor.capped != Some((cursor.page, cursor.block)) {
                cursor.cap = None;
                cursor.capped = Some((cursor.page, cursor.block));
                if cursor.setting.count > 1 && cursor.setting.kind == ColumnKind::Balanced {
                    cursor.cap = self.balance(cursor, index);
                }
            }
        }
        cursor.unmoored &= !item.rules.starts_page;
        cursor.y += item.gap;
        let shifts = self.place(cursor, index, Some(sheet));
        self.learned.push(shifts.into());
    }

    /// 배분 다단: 단 설정이 끝날 때까지의 글이 지금 쪽에 다 들어가면, 다 들어가는 가장 낮은 높이로 단을 맞춘다.
    fn balance(&mut self, cursor: &Cursor, index: usize) -> Option<HwpUnit> {
        let rest = self.items[index + 1..].iter();
        let run = rest
            .take_while(|item| item.columns.is_empty() && !item.rules.starts_page)
            .count();
        let run = index..index + 1 + run;
        if run.len() > BALANCED || self.items[run.clone()].iter().any(|item| item.rules.starts_column) {
            return None;
        }
        let height = self.field.height - cursor.top;
        // 첫 줄은 언제나 첫 단에 들어가야 한다.
        let first = &self.items[index];
        let line = first
            .lines
            .first()
            .map_or(HwpUnit::ZERO, |line| line.height.min(line.text_height));
        let least = first.rules.before + line;
        let mut fits = |cap: Option<HwpUnit>| {
            let mut trial = cursor.clone();
            trial.cap = cap;
            run.clone().all(|index| {
                self.place(&mut trial, index, None);
                trial.page == cursor.page
            })
        };
        if !fits(None) {
            return None;
        }
        let (mut low, mut high) = (least.max(HwpUnit::ZERO) - HwpUnit(1), height);
        while high - low > HwpUnit(4) {
            let middle = low + HwpUnit((high - low).0 / 2);
            if fits(Some(middle)) {
                high = middle;
            } else {
                low = middle;
            }
        }
        Some(high)
    }

    /// 문단 보호와 다음 문단과 함께: 지금 자리에 놓으면 갈라져서 통째로 다음 단으로 가야 하는가
    ///
    /// `stays`면 연 문서에서 갈라져 있던 묶음은 옮기지 않는다. 새 단에서도 갈라지는지 볼 때는 그것을 따지지 않는다.
    fn moves_whole(&mut self, cursor: &Cursor, index: usize, stays: bool) -> bool {
        let items = self.items;
        let here = cursor.serial;
        let mut trial = cursor.clone();
        // 묶인 문단들을 차례로 놓아 보며 처음으로 갈라지는 곳을 찾는다.
        for at in index..items.len().min(index + CHAINED) {
            let rules = items[at].rules;
            let (first, shifts) = self.place_lines(&mut trial, at, None);
            if trial.serial != here {
                // 연 문서도 같은 줄에서 갈라져 있었으면 한글이 옮기지 않은 묶음이다.
                let turned = shifts.iter().position(|shift| shift.turn.turns());
                let known = turned.and_then(|line| items[at].known.at(line));
                if stays && at > index && known.is_some_and(|known| known.turn.turns()) {
                    return false;
                }
                return if first != here { at > index } else { rules.keep_lines };
            }
            let follows = |next: &Item| next.columns.is_empty() && !next.rules.starts_page && !next.rules.starts_column;
            if !rules.keep_with_next || !items.get(at + 1).is_some_and(follows) {
                return false;
            }
        }
        false
    }

    fn place(&mut self, cursor: &mut Cursor, index: usize, mut sheet: Option<&mut Sheet>) -> Vec<Shift> {
        let item = &self.items[index];
        if cursor.placed > 0 && !self.field.endless && (item.rules.keep_lines || item.rules.keep_with_next) {
            let mut stored_first = match (&item.known, sheet.is_some() && !cursor.unmoored) {
                (Known::Stored, true) => Some(self.stored_turn(cursor, item, 0).is_some()),
                (known, _) => match known.at(0).map(|shift| shift.turn) {
                    Some(Turn::Stays(_)) => Some(false),
                    Some(Turn::Forced | Turn::Whole) => Some(true),
                    _ => None,
                },
            };
            // 묶음의 가운데에서 옮기면 앞 문단과 갈라진다. 새 단에서도 갈라지는 긴 묶음은 옮겨도 소용없다.
            let chained = index > 0 && self.items[index - 1].rules.keep_with_next && !item.rules.keep_lines;
            let ours = !chained && self.moves_whole(cursor, index, true) && {
                let mut fresh = cursor.clone();
                self.turn(&mut fresh, false, None);
                !self.moves_whole(&fresh, index, false)
            };
            // 우리 규칙으로 넘어갈 문단이고 넘어간 자리에 적혀 있으면 넘어간 것이다. 앞줄보다 아래의 자리라 줄만 보고는 모를 때가 있다.
            if ours && matches!(item.known, Known::Stored) && stored_first == Some(false) {
                stored_first = Some(self.agrees_on_next(cursor, index));
            }
            if ours && stored_first != Some(false) {
                self.turn(cursor, false, sheet.as_deref_mut());
            }
            let mut shifts = self.place_lines(cursor, index, sheet).1;
            if let Some(first) = shifts.first_mut() {
                match (ours, stored_first) {
                    (true, Some(true)) => first.turn = Turn::Here,
                    (true, Some(false)) => first.turn = Turn::Stays(first_top(item)),
                    _ => {}
                }
            }
            return shifts;
        }
        self.place_lines(cursor, index, sheet).1
    }

    /// 저장된 줄의 자리로 보아 `at`번째 줄에서 단이 바뀌는가. 바뀌면 그 줄의 저장된 위 끝이다.
    fn stored_turn(&self, cursor: &mut Cursor, item: &Item, at: usize) -> Option<HwpUnit> {
        let line = &item.lines[at];
        let last = cursor.last.as_ref()?;
        let follows = if at > 0 { Follows::Line } else { Follows::of(item) };
        let gap = last.line.text_height + last.line.spacing + if at > 0 { HwpUnit::ZERO } else { item.rules.before };
        let fits_after = !turns_page(&last.line, line, gap, follows);
        let turns = turns_page(&last.as_written(), line, gap, follows);
        // 다시 놓은 줄의 다음 줄은 파일의 자리가 앞줄을 놓은 자리와 이어지면 이 단에서 잰 것이다. 쪽을 나누지 않고 이어 적은 줄은 한 줄뿐일 때가 많다.
        if !self.field.endless && cursor.base != HwpUnit::ZERO && fits_after && (turns || cursor.base > HwpUnit::ZERO) {
            cursor.base = HwpUnit::ZERO;
            return None;
        }
        turns.then_some(line.top)
    }

    /// 문단의 저장된 자리가 앞 문단에 이어 놓은 자리나 다음 단의 맨 위와 같은가
    fn is_moored(&self, cursor: &Cursor, item: &Item) -> bool {
        let Some(line) = item.lines.first() else {
            return false;
        };
        let natural = cursor.y + item.rules.before;
        let natural = below(cursor.zones.iter(), self.column(cursor), natural, line.height);
        let fits = self.field.endless || natural + line.height.min(line.text_height) <= self.limit(cursor);
        line.top == if fits { natural } else { item.rules.before }
    }

    /// 문단의 줄과 거기 달린 개체를 놓는다. 첫 줄이 놓인 단과 줄마다의 차이를 낸다.
    fn place_lines(&mut self, cursor: &mut Cursor, index: usize, sheet: Option<&mut Sheet>) -> (usize, Vec<Shift>) {
        let items = self.items;
        let item = &items[index];
        let stored = matches!(item.known, Known::Stored);
        // 미주의 줄은 저장된 것을 쓰되 자리는 규칙으로 정한다. 미주의 간격만 바꾸고 다시 조판하지 않은 문서가 있다.
        let teaches = stored && sheet.is_some() && item.path.is_none();
        // 규칙 "우리 자리와 같은 자리": 우리 규칙으로 놓은 자리가 적힌 자리와 모두 같으면, 단이 어디서 바뀌었고 표가 어디서 시작했는지도 우리 규칙대로다. 자리만으로는 여러 가지로 읽히므로 이것을 먼저 본다.
        let agrees = teaches && self.agrees(cursor, index);
        if teaches {
            self.agreed[index] = agrees;
        }
        // 규칙 "줄 정보가 없는 문단의 뒤": 글이 바뀌어 줄 정보가 지워진 문단이 있으면 한글은 거기서부터 다시 조판한다. 그 뒤의 자리는 글이 바뀌기 전의 것이다. 이어 놓은 자리와 같으면 바뀐 뒤의 것이다.
        cursor.unmoored |= matches!(item.known, Known::Ours(_));
        if cursor.unmoored && stored {
            cursor.unmoored = !agrees && !self.is_moored(cursor, item);
        }
        if agrees {
            cursor.base = HwpUnit::ZERO;
        }
        let learning = teaches && !agrees && !cursor.unmoored;
        let turns = learning && self.agrees_when_turned(cursor, index);
        let (first, mut shifts) = self.lay(cursor, index, sheet, learning, turns);
        // 저장된 자리를 쓰지 않고 놓은 문단에는 배운 것이 없다. 다시 놓을 때도 우리 규칙만 따른다.
        if stored && !learning && !agrees {
            shifts.clear();
        }
        (first, shifts)
    }

    /// 우리 규칙으로만 놓아도 모든 줄이 적힌 자리에 오는가
    fn agrees(&mut self, cursor: &Cursor, index: usize) -> bool {
        let mut trial = Sheet {
            columns: vec![Column::default()],
        };
        self.lay(&mut cursor.clone(), index, Some(&mut trial), false, false);
        let placed = trial.columns.iter().flat_map(|column| &column.lines);
        let lines = self.items[index].lines.iter();
        placed.map(|own| own.line.top).eq(lines.map(|own| own.top))
    }

    /// 규칙 "좁히기 전의 줄": 어울림 개체는 줄을 좁히기 전에 그 글자가 들었던 줄에 달린다. 좁힌 뒤에 글자가 다음 줄로 밀려나도 따라가지 않는다. 저장된 줄에서는, 글자가 든 줄의 위로 이어지는 좁은 줄 가운데 첫 줄이다.
    fn narrowed_host(&self, cursor: &Cursor, item: &Item, pushing: &[(usize, Arc<Object>)]) -> Option<(usize, usize)> {
        let mut beside = pushing
            .iter()
            .filter(|(_, own)| own.pushes_text() && own.frame.wrap != TextWrap::TopAndBottom);
        // 좁아진 까닭이 이 개체뿐일 때만 안다.
        let (Some((offset, object)), None) = (beside.next(), beside.next()) else {
            return None;
        };
        // 위에서 이미 끝난 개체는 이 문단의 줄을 좁히지 않는다.
        let y = cursor.y + item.rules.before;
        if object.is_fixed() || cursor.zones.iter().any(|zone| !zone.whole && zone.bottom > y) {
            return None;
        }
        let lines = &item.lines;
        let holder = lines.iter().rposition(|line| line.start <= *offset)?;
        let line = &lines[holder];
        // 줄보다 깊이 놓인 개체는 달린 줄이 좁아지지 않는다.
        let down = object.frame.vertical.offset;
        if down < HwpUnit::ZERO || down >= line.text_height + line.spacing {
            return None;
        }
        let margins = item.rules.margins;
        let narrow = |line: &Line| {
            // 줄의 너비는 격자로 내린 것이라 조금 좁다.
            line.left > margins.left || line.left + line.width + margins.right + HwpUnit(8) < item.column
        };
        let above = lines[..holder].iter().rev().take_while(|line| narrow(line)).count();
        (above > 0).then_some((*offset, holder - above))
    }

    /// 규칙 "새 쪽의 표 밑": 표가 달린 줄이 앞줄보다 아래에 적혀 있어도, 새 단에서 시작하면 정확히 그 자리에 오면 새 단에서 잰 것이다. 앞 쪽이 짧게 끝나면 새 쪽의 표 밑이 앞줄보다 아래일 수 있다.
    fn agrees_when_turned(&mut self, cursor: &Cursor, index: usize) -> bool {
        let item = &self.items[index];
        let pushes = |(_, object): &(usize, Arc<Object>)| object.pushes_text() && !object.is_fixed();
        let hangs = cursor.last.is_some_and(|last| first_top(item) > last.written) && item.objects.iter().any(pushes);
        !self.field.endless && hangs && self.agrees_on_next(cursor, index)
    }

    /// 다음 단에서 시작하면 우리 규칙의 자리가 모두 적힌 자리와 같은가
    fn agrees_on_next(&mut self, cursor: &Cursor, index: usize) -> bool {
        let mut turned = cursor.clone();
        self.turn(&mut turned, false, None);
        self.agrees(&turned, index)
    }

    /// `learning`이면 저장된 자리를 읽어 놓으며 차이를 배운다. `turns_first`면 첫 줄이 새 단의 것임을 이미 안다. 아니면 우리 규칙과 이미 배운 차이로 놓는다.
    fn lay(
        &mut self,
        cursor: &mut Cursor,
        index: usize,
        mut sheet: Option<&mut Sheet>,
        learning: bool,
        turns_first: bool,
    ) -> (usize, Vec<Shift>) {
        let items = self.items;
        let item = &items[index];
        let rules = item.rules;
        let mut lines: Vec<Line> = item.lines.to_vec();
        let mut shifts = vec![Shift::default(); lines.len()];
        let mut shaper = None;
        // 글자처럼 취급한 개체는 줄과 함께 놓인다.
        let pushing = item.objects.iter().filter(|(_, object)| !object.frame.as_character);
        let pushing: Vec<(usize, Arc<Object>)> = pushing.cloned().collect();
        let mut floats = pushing.iter().filter(|(_, object)| object.pushes_text());
        let restless =
            pushing.len() > 1 || floats.any(|(_, object)| object.frame.allow_overlap && object.frame.keep_in_page);
        // 글이 없는 문단의 줄은 달린 개체가 하나면 거기 밀리지 않고 제자리에 남는다. 글의 앞이나 뒤에 놓인 것도 센다.
        let stays = rules.blank && !rules.yields && !restless;

        let mut y = cursor.y + rules.before;
        let mut at = 0;
        let mut first_serial = None;
        // 개체마다, 달아 둔 단. 그림 옆에서 줄을 다시 나누면 뒤의 줄에 있던 개체가 이 줄로 당겨지기도 한다.
        let mut hung: HashMap<usize, usize> = HashMap::new();
        // 저장된 배치에 따라 이미 단을 바꾼 줄
        let mut turned: Option<usize> = None;
        // 그 가운데 파일의 자리가 아니라 우리 규칙으로 바꾼 줄
        let mut own_turn: Option<usize> = None;
        // 놓은 줄이 없는 단에서 넘긴 줄. 다시 열 때 견줄 앞줄이 없다.
        let mut blind: Option<usize> = None;
        // 표의 나머지로 찬 단을 지나온 줄과, 마지막으로 지나온 단의 아래 끝
        let mut went_past: Option<(usize, HwpUnit)> = None;
        // 이 단에 놓은, 이 문단의 줄이 시작하는 순번들
        let mut here: Vec<usize> = vec![];
        // `at`번째 줄이 잇달아 단을 넘긴 횟수
        let mut turns = 0;
        // 글자의 자리가 아니라 따로 정해진 줄에 달린 개체: 개체의 자리와 줄의 순번
        let mut hosts: HashMap<usize, usize> = HashMap::new();
        if !matches!(item.known, Known::Ours(_)) {
            hosts.extend(self.narrowed_host(cursor, item, &pushing));
        }
        while at < lines.len() {
            let first = at == 0;
            let before = if first { rules.before } else { HwpUnit::ZERO };
            let column = self.column(cursor);
            // 어울림으로 놓인 개체의 옆이면 줄을 그 자리에서 다시 나눈다.
            let beside = cursor.zones.iter().any(|zone| !zone.whole);
            if beside && matches!(item.known, Known::Ours(_)) {
                let own = Span {
                    left: rules.margins.left,
                    right: column.right - column.left - rules.margins.right,
                };
                let open = |height| {
                    let top = below(cursor.zones.iter(), column, y, height);
                    openings(cursor.zones.iter(), own, top, height)
                };
                let shaper = shaper.get_or_insert_with(|| {
                    Shaper::new(self.measure, &item.paragraph, self.styles, &item.inlines, item.wrap)
                });
                around(
                    shaper,
                    self.measure,
                    &mut lines,
                    at,
                    own,
                    column.right - column.left,
                    open,
                );
                shifts.resize(lines.len(), Shift::default());
            }
            let group = group_at(&lines, at);
            let line = lines[at];
            let end = lines.get(group.end).map(|next| next.start);
            let holds = |offset: usize| (first || line.start <= offset) && end.is_none_or(|end| offset < end);
            let carries = |offset: usize| hosts.get(&offset).map_or_else(|| holds(offset), |host| *host == at);
            let mine: Vec<(usize, Arc<Object>)> =
                pushing.iter().filter(|(offset, _)| carries(*offset)).cloned().collect();
            let fit = line.height.min(line.text_height);

            let known = if learning { None } else { item.known.at(at) };
            let mut stored = if learning && turned != Some(at) {
                let told = (turns_first && first).then_some(line.top);
                told.or_else(|| self.stored_turn(cursor, item, at))
            } else {
                None
            };
            // 규칙 "채우지 않은 자리": 잇달아 0으로 적힌 줄이 한 쪽에 들어가면 쪽이 바뀐 것이 아니라 자리를 적지 않은 것이다. 다른 프로그램이 만든 문서가 그렇고, 한글은 다시 조판한다.
            // 쪽이나 종이에 놓인 개체만 든 빈 문단도 줄의 자리가 0으로 적히곤 한다.
            let only_fixed = rules.blank && !mine.is_empty() && mine.iter().all(|(_, object)| object.is_fixed());
            let zeros = line.top == HwpUnit::ZERO
                && (only_fixed
                    || cursor
                        .last
                        .is_some_and(|last| last.written == HwpUnit::ZERO || last.line.top == HwpUnit::ZERO));
            let room = self.limit(cursor);
            let fits_here = || self.field.endless || below(cursor.zones.iter(), column, y, line.height) + fit <= room;
            // 쪽의 아래에 붙은 제 개체와 겹치는 줄은 이 쪽에 들어가지 않는다.
            let over = cursor.placed > 0
                && !self.field.endless
                && mine.iter().any(|(offset, object)| {
                    let owner = (index, *offset);
                    let top = object.top(&self.field, HwpUnit::ZERO, cursor.top);
                    goes_along(object)
                        && y + line.text_height + line.spacing
                            > self.zone(object, top, column, rules.margins, owner).top
                });
            // 앞의 빈 문단과 같은 자리에 겹쳐 적힌, 쪽을 넘친 빈 문단이다. 위 간격이 달라 조금 위에 적혀도 새 쪽이 아니다.
            let piled = first && index > 0 && {
                let above = &items[index - 1];
                let place = |item: &Item| first_top(item) - item.rules.before;
                let empty = |item: &Item| item.rules.blank && item.objects.is_empty();
                empty(item)
                    && empty(above)
                    && place(item) == place(above)
                    && line.top + fit > self.field.height - cursor.top
            };
            if piled {
                stored = None;
            }
            let unfilled = stored.is_some() && zeros && !over && fits_here();
            if unfilled {
                stored = None;
            }
            // 규칙 "나누지 않은 자리": 본문의 아래 끝보다 아래에서 시작하는 줄과, 아래 끝을 넘고도 다음 줄이 그 밑에 이어지는 줄은 쪽을 나누지 않고 이어 적은 것이다.
            let bottom = self.field.height - cursor.top;
            let raw = line.top + cursor.base;
            // 아래의 셋은 저장된 줄을 읽을 때만 쓴다.
            let ahead = self.ahead.get(index).filter(|_| learning);
            let next = lines.get(group.end).map(|next| next.top);
            // 감추는 빈 줄은 쪽 끝을 지나 적히므로 이어 적었는지를 말해 주지 않는다.
            let next = next.or_else(|| items.get(ahead?.shown)?.lines.first().map(|next| next.top));
            let goes_on = raw + fit > bottom && next.is_some_and(|next| next > line.top);
            // 규칙 "쪽 끝의 빈 문단": 쪽을 넘친 빈 문단들은 같은 자리에 겹쳐 적힌 채 그 쪽에 남고, 다음 글이 새 쪽에서 시작한다. 구역이 그대로 끝나도 그렇다. 다만 "빈 줄 감추기"가 꺼져 있고, 본문의 아래 끝을 지나서 시작하는 문단이 문서의 마지막이면 새 쪽을 만든다.
            let ends_blank = ahead.is_some_and(|ahead| {
                let blank = rules.blank && item.objects.is_empty() && raw + fit > bottom;
                blank
                    && match items.get(ahead.apart) {
                        // 새 쪽의 글이 제 표의 밑에서 시작하면 맨 위에 있지 않다.
                        Some(next) => first_place(next) == HwpUnit::ZERO || first_top(next) < line.top,
                        None => self.followed || raw < bottom || self.field.hide_empty_lines,
                    }
            });
            // 다음 글이 쪽의 맨 위로 돌아가면 이 줄은 쪽 끝에서 넘친 채 앞 쪽에 남은 것이다. 그 사이의 빈 문단도 그렇다.
            let returns = || {
                if let Some(next) = lines.get(group.end) {
                    return next.top == HwpUnit::ZERO;
                }
                match items.get(turned_after(items, &self.ahead, index, line.top)) {
                    Some(next) => !next.lines.is_empty() && first_place(next) == HwpUnit::ZERO,
                    None => ends_blank,
                }
            };
            // 글이나 글자처럼 든 표가 있는 줄은 쪽 끝에서 넘친 채 남지 않는다.
            let beyond = ahead.is_some() && raw >= bottom && !(rules.blank && item.inlines.is_empty() && returns());
            // 앞 문단의 표가 다음 단으로 이어지고 있다. 이 단에 들어가지 않는 줄은 제 개체까지 데리고 그 나머지를 따라간다.
            let goes_past = cursor.waiting.iter().any(|own| own.continued && own.item != index);
            // 앞 문단의 표가 다음 단으로 이어지면, 이 단에 들어가지 않는 줄은 표를 따라가 나머지의 밑에 놓인 것이다. 적힌 자리가 이 단의 자리처럼 보여도 그렇다.
            let after_rest = goes_past && !fits_here();
            let undivided = learning && !self.field.endless && ((beyond || goes_on) && !ends_blank || after_rest);
            // 다시 놓은 앞줄보다 위에 적혔는데 새 쪽은 아니다.
            let behind = learning
                && stored.is_none()
                && cursor
                    .last
                    .is_some_and(|last| last.written != last.line.top && raw < last.line.top);
            let swallowed =
                |last: Option<Last>| last.is_some_and(|last| swallows(&last.line, &Line { top: raw, ..line }));
            // 우리 규칙으로 단을 바꾸었거나 적힌 자리로는 새 쪽인 줄 알 수 없다. 앞 단에서 이어 잰 자리다.
            let follows = if at > 0 { Follows::Line } else { Follows::of(item) };
            // 표의 나머지로 찬 단을 지나왔으면 마지막 두 단 가운데 적힌 자리에 가까운 쪽에서 잰 것이다. 한글의 표가 우리 것보다 짧아 그 앞 단에서 끝났을 수 있다.
            let past = went_past.is_some_and(|(line_at, bottom)| {
                let here = below(cursor.zones.iter(), column, y, line.height);
                line_at == at && (raw - here).0.unsigned_abs() > (bottom - raw).0.unsigned_abs()
            });
            let carried = learning
                && cursor.last.is_none()
                && !self.field.endless
                && !swallowed(cursor.turned_from)
                && (own_turn == Some(at)
                    || past
                    || cursor.zones.is_empty()
                        && raw > y
                        && cursor.turned_from.is_some_and(|last| {
                            !turns_page(&last.as_written(), &Line { top: raw, ..line }, HwpUnit(1), follows)
                        }));
            // 규칙 "겹치는 자리": 표나 그림이 막은 곳에 적힌 줄은 그 자리에 있을 수 없다. 표가 다음 쪽으로 이어질 때 그 뒤의 줄이 그렇고, 다음 단에서 잰 자리다.
            // 빈 문단은 제 개체와는 겹쳐 있어도 된다.
            let blocking = cursor.zones.iter().filter(|zone| !stays || zone.owner.0 != index);
            let blocked = below(blocking, column, raw, line.height) > raw;
            let collides = learning && (blocked || swallowed(cursor.last)) && !ends_blank;
            // 규칙 "앞 쪽에 남은 표": 새 쪽에 적힌 줄이 제 표를 그 쪽의 위 끝에 놓았을 때보다 위에 있으면, 표는 앞 쪽에서 시작해 나뉘었고 줄만 넘어온 것이다.
            let pushed = !stays
                && mine
                    .iter()
                    .any(|(_, object)| object.pushes_text() && !object.is_fixed());
            // 이 표들을 단의 위 끝에서 시작했을 때, 아래 끝이 `end`인 줄이 막힌 자리에 있는가
            let own = match learning && pushed {
                true => self.whole_zones(index, &mine, (HwpUnit::ZERO, HwpUnit::ZERO), column, vec![]),
                false => vec![],
            };
            let own: Vec<Zone> = own.into_iter().filter(|own| own.1).map(|own| own.0).collect();
            let covered = |end: HwpUnit| below(own.iter(), column, end, HwpUnit(1)) > end;
            // 반올림으로 조금 겹친 것은 표가 통째로 넘어온 것이다. 보통 줄의 높이만큼 내려가도 막힌 자리인지 본다. 큰 개체가 글자처럼 든 줄은 아래 끝이 표보다 훨씬 밑일 수 있다.
            let apart = learning && !self.field.endless && covered(line.top + fit.min(ROUNDED));
            // 줄이 `y`에서 `top`까지 내려오며 지나간 개체의 수
            let passed = |cursor: &Cursor, top: HwpUnit| {
                let zones = cursor.zones.iter();
                zones.filter(|zone| y < zone.bottom && zone.bottom <= top).count()
            };
            // 배운 차이를 `top`에서 잰 것. 줄을 막은 개체의 수가 달라졌으면 개체들의 밑에서 잰 차이는 뜻이 없다.
            let down_from = |cursor: &Cursor, known: Shift, top: HwpUnit| match known.unpushed {
                true => y + known.down - top,
                false if known.passed == passed(cursor, top) => known.down,
                false => HwpUnit::ZERO,
            };
            // 이 줄에서 시작하는 개체들이 통째로, 그리고 거기 밀린 줄까지 이 단에 들어가는가
            let whole = |flow: &Self, cursor: &Cursor| {
                let others = cursor.zones.iter();
                let others = others.filter(|zone| zone.owner.0 != index || !carries(zone.owner.1));
                let others: Vec<Zone> = others.cloned().collect();
                let free = below(others.iter(), column, y, line.height);
                let own = flow.whole_zones(index, &mine, (free - before, cursor.top), column, others);
                let pushing = own.iter().filter(|own| own.1 && !stays).map(|own| &own.0);
                let limit = flow.limit(cursor);
                below(pushing, column, free, line.height) + fit <= limit && own.iter().all(|own| own.0.bottom <= limit)
            };
            // 여기서 단을 바꾸는가. 우리 규칙의 답과 실제로 따를 답이다.
            let decide = |flow: &Self, cursor: &Cursor, top: HwpUnit, collides: bool| {
                // 이어지는 표가 이 단을 다 채웠으면 줄은 표가 끝나는 단까지 간다.
                // 쪽의 가운데에서 연 단은 비어 있어도 다음 쪽보다 좁고, 개체에 밀려 넘친 줄은 개체가 없는 쪽에 들어간다. 한글은 두 경우 모두 줄만 다음 쪽으로 보낸다.
                let elsewhere = cursor.top > HwpUnit::ZERO || top > y && y + fit <= flow.limit(cursor);
                let filled = cursor.placed == 0 && (cursor.carried || !cursor.waiting.is_empty() || elsewhere);
                let ours = (cursor.placed > 0 || filled) && !flow.field.endless && top + fit > flow.limit(cursor);
                // 줄 하나가 넘길 수 있는 만큼 넘겼으면 넘치더라도 놓는다.
                if turns >= TURNS_A_LINE {
                    return (false, false);
                }
                let follow = if learning && (cursor.last.is_some() || ends_blank && cursor.waiting.is_empty()) {
                    stored.is_some() || (undivided || collides || unfilled || behind) && ours && turned != Some(at)
                } else {
                    match known.map(|known| known.turn) {
                        Some(Turn::Forced) if turned == Some(at) => ours,
                        // 앞줄도 이 줄도 쪽의 맨 위면 다시 열 때 자리를 적지 않은 것으로 읽힌다.
                        Some(Turn::Forced) => {
                            let zeros = before == HwpUnit::ZERO
                                && cursor.last.is_some_and(|last| last.line.top == HwpUnit::ZERO);
                            cursor.placed > 0 && !(zeros && !ours)
                        }
                        Some(Turn::Whole) if turned != Some(at) => cursor.placed > 0 && (ours || !whole(flow, cursor)),
                        // 연 때 넘치고도 남아 있던 줄이라도, 표가 다음 단으로 이어지게 됐으면 표를 따라간다.
                        Some(Turn::Stays(until)) => {
                            let down = known.map_or(HwpUnit::ZERO, |known| down_from(cursor, known, top));
                            ours && (goes_past || top + down > until)
                        }
                        _ => ours,
                    }
                };
                (ours, follow)
            };
            // 앞 문단의 표가 다음 단으로 이어지면 빈 줄도 표를 따라간다.
            let hides = self.field.hide_empty_lines && rules.empty && !goes_past;

            // 이 단에 들어가지 않는 줄이 이 단에서 이어질 자리보다 위에 적혀 있으면 다음 단에서 잰 것이다.
            let next = stored.is_some() || raw < y && y + fit > room;
            let stays_apart = apart && next || known.is_some_and(|known| known.apart == Some(true)) && !goes_past;
            if !mine.is_empty()
                && !self.field.endless
                && !hides
                // 외톨이줄 보호는 데려갈 앞줄이 있는 줄에서만 다르다.
                && !(rules.widow_orphan && at > 0)
                && !stays_apart
                && !mine.iter().any(|(offset, _)| hung.get(offset) == Some(&cursor.serial))
            {
                let top = below(cursor.zones.iter(), column, y, line.height);
                let (ours, follow) = decide(self, cursor, top, collides);
                // 연 문서에서 겹친 채 남아 있던 줄은 그 자리까지는 그대로 둔다.
                let over = over
                    && match known.map(|known| known.turn) {
                        Some(Turn::Stays(until)) => y > until,
                        _ => !learning,
                    };
                if follow || over {
                    shifts[at].turn = match ours || over {
                        true => Turn::Here,
                        false if whole(self, cursor) => Turn::Forced,
                        false => Turn::Whole,
                    };
                    // 줄이 들어가지 않아 넘겼으면 개체는 따라간 것뿐이다.
                    shifts[at].apart = (!(ours || over)).then_some(false);
                    if turned != Some(at) {
                        own_turn = stored.is_none().then_some(at);
                        blind = cursor.last.is_none().then_some(at);
                    } else {
                        went_past = Some((at, self.limit(cursor)));
                    }
                    self.turn(cursor, false, sheet.as_deref_mut());
                    here.clear();
                    turned = Some(at);
                    turns += 1;
                    y = before;
                    continue;
                }
            }
            let new = mine
                .iter()
                .filter(|(offset, _)| hung.get(offset) != Some(&cursor.serial));
            let new: Vec<(usize, Arc<Object>)> = new.cloned().collect();
            if !new.is_empty() {
                hung.extend(new.iter().map(|(offset, _)| (*offset, cursor.serial)));
                self.hang(
                    cursor,
                    index,
                    &new,
                    Host {
                        y: y - before,
                        before,
                        height: line.height,
                    },
                    sheet.as_deref_mut(),
                );
                // 이 줄에 달린 그림 옆이면 이 줄부터 다시 나눈다.
                let beside = mine
                    .iter()
                    .any(|(_, object)| object.frame.wrap != TextWrap::TopAndBottom);
                if beside && matches!(item.known, Known::Ours(_)) {
                    // 좁힌 줄에 개체의 글자가 더는 들지 않아도 개체는 이 줄에 달려 있다.
                    hosts.extend(mine.iter().map(|(offset, _)| (*offset, at)));
                    continue;
                }
            }
            let is_mine = |zone: &&Zone| zone.owner.0 == index && carries(zone.owner.1);
            let column = self.column(cursor);
            let top = if stays {
                below(
                    cursor.zones.iter().filter(|zone| !is_mine(zone)),
                    column,
                    y,
                    line.height,
                )
            } else {
                below(cursor.zones.iter(), column, y, line.height)
            };
            // 제 표가 막은 곳에 적힌 줄도 표 밑으로 넘어간 것이다. 표가 없었으면 있을 자리에 적힌 줄은 거기 남은 것이다.
            let unpushed = below(
                cursor.zones.iter().filter(|zone| !is_mine(zone)),
                column,
                y,
                line.height,
            );
            let sunk = apart && raw != unpushed && below(cursor.zones.iter(), column, raw, line.height) > raw;
            let collides = collides || sunk;
            let (ours, follow) = decide(self, cursor, top, collides);
            if follow && self.field.endless {
                // 칸 안에서 저장된 줄의 자리가 위로 돌아가면 표가 거기서 쪽을 넘은 것이다.
                if let Some(stored) = stored {
                    self.cuts.push(
                        sheet
                            .as_deref()
                            .and_then(|sheet| sheet.columns.last())
                            .map_or(0, |own| own.lines.len()),
                    );
                    cursor.base = top - stored;
                    cursor.last = None;
                    turned = Some(at);
                }
            } else if follow {
                if hides && cursor.hidden < HIDDEN && !learning && known.is_none_or(|known| known.hidden != Some(false))
                {
                    shifts[at].hidden = Some(true);
                    // 감춘 줄은 자리를 차지하지 않는다.
                    cursor.hidden += 1;
                    self.emit(item, index, &lines, group.clone(), top, sheet.as_deref_mut());
                    first_serial.get_or_insert(cursor.serial);
                    at = group.end;
                    y = cursor.y - rules.after;
                    continue;
                }
                let mut back = at;
                // 데려갈 줄도 같은 자리에서 단을 바꾼 것으로 배웠으면 보호로 함께 넘어간 것이다.
                let with_back = |back: usize| item.known.at(back).is_some_and(|known| known.turn.turns());
                let bound = learning
                    || known.is_some_and(|known| known.turn.turns())
                        && !here.last().is_some_and(|back| with_back(*back));
                if rules.widow_orphan && !bound && lines.len() > group.len() && !here.is_empty() {
                    if group.end == lines.len() {
                        back = here[here.len() - 1];
                    }
                    if group_at(&lines, 0).end == back {
                        back = 0;
                    }
                    let whole = cursor.placed <= here.len();
                    if back < at && back == 0 && whole {
                        back = at;
                    }
                    // 데리고 넘어온 단에서도 넘쳤으면 다시 데리고 가도 넘친다. 쪽보다 큰 표가 든 문단에서 끝없이 넘기지 않게 한다.
                    if turned == Some(back) {
                        back = at;
                    }
                }
                // 줄만 보면 들어가는데 제 개체에 밀려 넘친 줄이면, 개체는 이 단에 남고 줄만 넘어간다.
                let free = below(
                    cursor.zones.iter().filter(|zone| !is_mine(zone)),
                    column,
                    y,
                    line.height,
                );
                let told = match known {
                    Some(known) if known.turn.turns() && pushed => known.apart,
                    None if learning && next && pushed => Some(apart),
                    _ => None,
                };
                // 빈 단에서도 넘친 줄이면 개체를 데리고 가도 다시 넘친다.
                let fits =
                    cursor.placed == 0 || told == Some(true) || free + fit <= self.limit(cursor) && told != Some(false);
                let along = told != Some(true) && mine.iter().any(|(_, object)| goes_along(object));
                let alone = back == at && !mine.is_empty() && fits && !along;
                let from = lines[back].start;
                let after = |offset: usize| hosts.get(&offset).map_or(offset >= from, |host| *host >= back);
                let retract = |offset: usize| (back == 0 || after(offset)) && !(alone && carries(offset));
                cursor
                    .zones
                    .retain(|zone| zone.owner.0 != index || !retract(zone.owner.1));
                // 이 단에서 시작한 표를 데려가면 그 나머지도 함께 처음부터 다시 놓는다.
                let serial = cursor.serial;
                cursor.waiting.retain(|waiting| {
                    waiting.item != index || !retract(waiting.offset) || waiting.continued && waiting.began != serial
                });
                // 데려가는 개체의 각주도 여기 두지 않는다.
                let leaves = |note: &Note| {
                    let inside = note.remark.route.first();
                    note.item == index && inside.is_some_and(|(offset, ..)| retract(*offset))
                };
                cursor.notes_left.retain(|note| !leaves(note));
                if let Some(own) = sheet.as_deref_mut().and_then(|sheet| sheet.columns.last_mut()) {
                    own.notes.retain(|note| !leaves(note));
                    // 단을 열 때 이 쪽에 남겨 둔 고정된 개체는 줄과 함께 가지 않는다. 지우면 `hang`이 이미 놓인 줄 알고 건너뛰어 어디에도 없게 된다.
                    let page = own.page;
                    own.objects.retain(|own| {
                        own.item != index || own.continued || !retract(own.offset) || self.is_kept(page, own)
                    });
                    own.lines.retain(|own| own.item != index || own.line.start < from);
                }
                hung.retain(|offset, _| !retract(*offset));
                if back == 0 {
                    first_serial = None;
                }
                // 왜 넘겼는지와 표가 함께 갔는지는 처음 넘길 때 정해진다. 그 뒤로는 표의 나머지가 찬 단을 지나갈 뿐이다.
                if turned != Some(back) {
                    shifts[back].turn = if ours || back < at { Turn::Here } else { Turn::Forced };
                    shifts[back].apart = Some(alone);
                    own_turn = stored.is_none().then_some(back);
                    blind = cursor.last.is_none().then_some(back);
                } else {
                    went_past = Some((back, self.limit(cursor)));
                }
                self.turn(cursor, false, sheet.as_deref_mut());
                here.clear();
                turned = Some(back);
                turns += 1;
                if alone {
                    hung.extend(mine.iter().map(|(offset, _)| (*offset, cursor.serial)));
                }
                at = back;
                y = if back == 0 { rules.before } else { HwpUnit::ZERO };
                continue;
            } else if ours || over && learning {
                shifts[at].turn = Turn::Stays(if learning { line.top + cursor.base } else { top });
            }

            // 앞 문단의 개체가 막은 곳에 적혔는데 우리 규칙으로는 이 단에 들어간다. 적힌 자리를 믿지 않는다. 제 개체와 겹치면 틀린 것은 우리가 놓은 개체의 자리다. 제 개체를 거느리고 제자리에 남는 빈 줄도 그렇다.
            let others = cursor.zones.iter().filter(|zone| zone.owner.0 != index);
            let inside_others = |top: HwpUnit| {
                (!stays || self.field.endless && mine.is_empty())
                    && below(others.clone(), column, top, line.height) > top
            };
            let misplaced = collides && inside_others(raw);
            if undivided || misplaced || behind || carried || unfilled && !only_fixed {
                cursor.base = top - line.top;
            }
            let final_top = if learning {
                let stored = if unfilled { top } else { line.top + cursor.base };
                let redone = stored != line.top || cursor.last.is_some_and(|last| last.written != last.line.top);
                let stored = match redone && !self.field.endless {
                    true => self.readable(cursor, (index, at), top, stored - top, &line, turned == Some(at)),
                    false => stored,
                };
                shifts[at].unpushed = stays && (stored - y).0.unsigned_abs() < (stored - top).0.unsigned_abs();
                shifts[at].down = stored - if shifts[at].unpushed { y } else { top };
                shifts[at].opens = cursor.last.is_none();
                shifts[at].hidden = hides.then_some(false);
                shifts[at].passed = passed(cursor, top);
                // 적힌 자리를 믿지 않고 다시 놓았으면 그 자리까지가 남아 있던 자리다.
                if let Turn::Stays(until) = &mut shifts[at].turn {
                    *until = (*until).max(stored);
                }
                stored
            } else {
                // 새 단의 위 끝에서 잰 차이는 앞줄 밑에 놓이게 됐으면 뜻이 없고, 앞줄에서 잰 차이는 단의 맨 앞에 오면 뜻이 없다.
                let known = known.filter(|known| known.opens == cursor.last.is_none());
                let down = known.map_or(HwpUnit::ZERO, |known| down_from(cursor, known, top));
                // 앞 문단의 개체가 막은 곳으로는 옮기지 않는다. 다시 열면 거기 적힌 자리를 믿지 않는다. 줄이 없는 단에서 넘긴 줄도 그렇다.
                let down = match inside_others(top + down) || blind == Some(at) {
                    true => HwpUnit::ZERO,
                    false => down,
                };
                // 이 단에 들어가는 줄을 본문의 아래 끝 너머로 밀지 않는다. 거기 적으면 다시 열 때 나누지 않은 자리로 읽힌다.
                let beyond = !self.field.endless && top + fit <= self.limit(cursor) && top + down >= bottom;
                let down = if beyond { HwpUnit::ZERO } else { down };
                // 앞의 넘친 빈 문단이 아직 제자리에 있으면 이 빈 문단도 거기 겹쳐 둔다.
                let above = cursor
                    .last
                    .map(|last| last.line.top - items[index.max(1) - 1].rules.before);
                match piled && above == Some(top + down - rules.before) {
                    true => top + down,
                    false => self.readable(cursor, (index, at), top, down, &line, turned == Some(at)),
                }
            };
            // 제 개체도 줄과 함께 움직인다. 표에 밀리지 않고 제자리에 남은 줄이면 표를 놓기 전의 자리에서, 밀린 줄이면 표의 바로 밑에서 잰다.
            let pushed_down = below(cursor.zones.iter(), column, y, line.height);
            let by = [final_top - top, final_top - unpushed, final_top - pushed_down]
                .into_iter()
                .min_by_key(|by| by.0.unsigned_abs())
                .unwrap_or_default();
            if by != HwpUnit::ZERO && first {
                self.shift_own(cursor, index, &mine, by, sheet.as_deref_mut());
            }
            first_serial.get_or_insert(cursor.serial);
            self.emit(item, index, &lines, group.clone(), final_top, sheet.as_deref_mut());
            here.push(at);
            turns = 0;
            cursor.placed += 1;
            cursor.last = Some(Last {
                line: Line {
                    top: final_top,
                    ..lines[group.end - 1]
                },
                written: if learning { line.top } else { final_top },
            });
            for (_, remark) in item.footnotes.iter().filter(|(offset, _)| holds(*offset)) {
                let note = Note::whole(index, remark.clone());
                self.add_note(cursor, note, final_top + line.text_height, sheet.as_deref_mut());
            }
            y = final_top + line.text_height + line.spacing;
            at = group.end;
        }
        cursor.y = y + rules.after;
        (first_serial.unwrap_or(cursor.serial), shifts)
    }

    /// 저장한 뒤 다시 읽을 때 새 쪽으로 읽히지 않는 자리로 고친다. `turned`면 이 줄에서 단이 바뀌었다.
    fn readable(
        &self,
        cursor: &Cursor,
        (index, at): (usize, usize),
        top: HwpUnit,
        down: HwpUnit,
        line: &Line,
        turned: bool,
    ) -> HwpUnit {
        let item = &self.items[index];
        let follows = if at > 0 { Follows::Line } else { Follows::of(item) };
        let moved = top + down;
        let Some(Last { line: last, .. }) = &cursor.last else {
            // 단의 맨 앞에서 우리 계산과 다른 자리는 앞 단의 마지막 줄보다 위일 때만 이 단에서 잰 것으로 읽힌다. 아니면 앞 단에서 이어 잰 자리로 읽혀 버려진다.
            let from = cursor.turned_from.map(|last| last.line);
            let reads = from.is_none_or(|last| {
                let line = Line { top: moved, ..*line };
                swallows(&last, &line) || turns_page(&last, &line, HwpUnit(1), follows)
            });
            // 이 줄을 놓기 전부터 단을 막은 것(앞 쪽에서 이어진 표, 고정된 개체)이 있으면, 이 줄에서 넘긴 것이 아닌 한 적힌 자리를 믿는다.
            let mut zones = cursor.zones.iter();
            let continued = zones.any(|zone| zone.owner.0 != index || self.is_fixed(zone));
            let reads = reads || !turned && (continued || down <= HwpUnit::ZERO);
            return if reads { moved } else { top }.max(HwpUnit::ZERO);
        };
        let gap = last.text_height + last.spacing + if at > 0 { HwpUnit::ZERO } else { item.rules.before };
        let top = moved.max(last.top);
        if turns_page(last, &Line { top, ..*line }, gap, follows) {
            return last.top + HwpUnit(1);
        }
        top
    }

    fn emit(
        &self,
        item: &Item,
        index: usize,
        lines: &[Line],
        group: std::ops::Range<usize>,
        top: HwpUnit,
        sheet: Option<&mut Sheet>,
    ) {
        let Some(column) = sheet.and_then(|sheet| sheet.columns.last_mut()) else {
            return;
        };
        for at in group {
            column.lines.push(Placed {
                item: index,
                line: Line { top, ..lines[at] },
                end: lines.get(at + 1).map_or(item.paragraph.len(), |next| next.start),
                first: at == 0,
                last: at + 1 == lines.len(),
            });
        }
    }

    fn shift_own(
        &self,
        cursor: &mut Cursor,
        index: usize,
        mine: &[(usize, Arc<Object>)],
        by: HwpUnit,
        sheet: Option<&mut Sheet>,
    ) {
        let moves = |owner: (usize, usize)| {
            owner.0 == index
                && mine
                    .iter()
                    .any(|(offset, object)| *offset == owner.1 && !object.is_fixed())
        };
        for zone in cursor.zones.iter_mut().filter(|zone| moves(zone.owner)) {
            zone.top += by;
            zone.bottom += by;
        }
        if let Some(column) = sheet.and_then(|sheet| sheet.columns.last_mut()) {
            for hung in column
                .objects
                .iter_mut()
                .filter(|hung| moves((hung.item, hung.offset)) && !hung.continued)
            {
                hung.top += by;
            }
        }
    }

    /// 규칙 "한 문단의 자리 차지 개체": 가로로 겹치면 서로 겹치지 않게 아래로 쌓인다. `zones`는 이미 놓은 것들이다.
    fn stacked(&self, object: &Object, mut zone: Zone, column: Span, zones: &[Zone]) -> Zone {
        while zone.blocks(column) {
            let met = zones.iter().find(|other| {
                (other.owner.0 == zone.owner.0
                    || !self.field.endless && !object.frame.allow_overlap && other.owner.0 < zone.owner.0)
                    && other.blocks(column)
                    && zone.top < other.bottom
                    && zone.bottom > other.top
                    && zone.span.left < other.span.right
                    && zone.span.right > other.span.left
            });
            let by = met.map_or(HwpUnit::ZERO, |met| met.bottom - zone.top);
            if by <= HwpUnit::ZERO {
                break;
            }
            zone.top += by;
            zone.bottom += by;
        }
        zone
    }

    /// 줄을 따라다니는 개체들을 나누지 않고 `line`에 달았을 때의 구간들과, 저마다 글을 미는가. `zones`는 이미 놓은 것들이고 단의 위 끝은 `top`이다.
    fn whole_zones(
        &self,
        index: usize,
        objects: &[(usize, Arc<Object>)],
        (line, top): (HwpUnit, HwpUnit),
        column: Span,
        mut zones: Vec<Zone>,
    ) -> Vec<(Zone, bool)> {
        let mut out = vec![];
        for (offset, object) in objects.iter().filter(|(_, object)| !object.is_fixed()) {
            let place = object.top(&self.field, line, top);
            let margins = self.items[index].rules.margins;
            let mut zone = self.zone(object, place, column, margins, (index, *offset));
            if object.pushes_text() {
                zone = self.stacked(object, zone, column, &zones);
                zones.push(zone.clone());
            }
            out.push((zone, object.pushes_text()));
        }
        out
    }

    /// 한 줄에 달린 개체들을 단에 놓는다.
    fn hang(
        &mut self,
        cursor: &mut Cursor,
        index: usize,
        objects: &[(usize, Arc<Object>)],
        Host { y, before, height }: Host,
        mut sheet: Option<&mut Sheet>,
    ) {
        if objects.is_empty() {
            return;
        }
        let column = self.column(cursor);
        let margins = self.items[index].rules.margins;
        // 줄이 앞 개체에 밀려 내려가면 개체도 밀린 자리에서 잰다. 밀린 자리에서도 기준은 위 간격을 넣기 전이다.
        let line = below(cursor.zones.iter(), column, y + before, height) - before;
        for (offset, object) in objects {
            let owner = (index, *offset);
            let fixed = object.is_fixed();
            let kept = |own: &Fixed| own.stays && (own.item, own.offset) == owner;
            if fixed && self.fixed.values().flatten().any(kept) {
                continue;
            }
            let top = object.top(&self.field, line, cursor.top);
            let mut zone = self.zone(object, top, column, margins, owner);
            let pushes = object.pushes_text() && !(self.field.endless && object.is_on_paper());
            // 칸 안에서는 겹침을 허용한 개체는 쌓지 않는다.
            let stacks = !self.field.endless || !object.frame.allow_overlap;
            if pushes && !fixed && stacks {
                zone = self.stacked(object, zone, column, &cursor.zones);
            }
            let (mut fragment, mut goes_on) = (None, false);
            let limit = self.limit(cursor);
            let remarks = if self.field.endless {
                vec![]
            } else {
                object.remarks(*offset)
            };
            let mut used = zone.bottom;
            // 글의 앞이나 뒤에 놓인 것도 쪽에 들어가지 않으면 나뉘거나 다음 쪽으로 간다.
            if !fixed && !self.field.endless && zone.bottom > limit {
                let mut waiting = Waiting {
                    item: index,
                    offset: *offset,
                    object: object.clone(),
                    margins,
                    breaker: object.breaker(),
                    continued: false,
                    began: cursor.serial,
                };
                let at_top = cursor.placed == 0 && zone.top <= HwpUnit::ZERO;
                if let Some(breaker) = &mut waiting.breaker {
                    match self.cut(cursor, breaker, object, zone.top, at_top) {
                        Some(own) => {
                            zone.bottom = zone.top + own.height + object.around();
                            used = zone.top + own.height + object.around_part(breaker.finished());
                            fragment = Some(own);
                            if !breaker.finished() {
                                zone.bottom = zone.bottom.max(limit);
                                waiting.continued = true;
                                goes_on = true;
                                cursor.waiting.push(waiting);
                            }
                        }
                        None => {
                            cursor.waiting.push(waiting);
                            continue;
                        }
                    }
                } else if object.frame.keep_in_page && !at_top && zone.bottom > limit {
                    // 규칙 "나뉘지 않는 개체": 쪽에 다 들어가지 않으면 개체만 다음 단의 맨 위로 가고 글은 이어진다.
                    cursor.waiting.push(waiting);
                    continue;
                }
            }
            if let Some(own) = sheet.as_deref_mut().and_then(|sheet| sheet.columns.last_mut()) {
                own.objects.push(Hung {
                    item: index,
                    offset: *offset,
                    object: object.clone(),
                    left: zone.span.left + object.frame.margin.left,
                    top: zone.top + object.body_top(),
                    fragment,
                    continued: false,
                    goes_on,
                });
            }
            for remark in remarks {
                self.add_note(
                    cursor,
                    Note::whole(index, remark),
                    used.min(limit),
                    sheet.as_deref_mut(),
                );
            }
            // 쪽과 종이에 놓인 개체의 자리는 단을 열 때 이미 막아 두었다.
            let known = self.fixed.get(&cursor.page).into_iter().flatten();
            let known = known.clone().any(|own| (own.item, own.offset) == (index, *offset));
            if pushes && !(fixed && known) {
                cursor.zones.push(zone);
            }
        }
    }
}

/// 쪽의 아래에 붙인 개체인가. 달린 줄이 저와 겹치면 앞 쪽에 남지 않고 줄과 함께 다음 쪽으로 간다.
fn goes_along(object: &Object) -> bool {
    object.is_fixed() && object.frame.keep_in_page && object.frame.vertical.align == Align::End
}

/// 앞줄의 상자 안에 통째로 드는 자리에 적힌 줄인가. 큰 표가 글자처럼 든 줄의 다음 줄이 그렇고, 다음 단에서 잰 것이다.
fn swallows(above: &Line, line: &Line) -> bool {
    line.top > above.top && line.top + line.height.min(line.text_height) <= above.top + above.text_height
}

fn first_top(item: &Item) -> HwpUnit {
    item.lines.first().map_or(HwpUnit::ZERO, |line| line.top)
}

/// 첫 줄이 적힌 자리에서 위 간격을 뺀 것
fn first_place(item: &Item) -> HwpUnit {
    first_top(item) - item.rules.before
}

/// `index`의 뒤에서, 글이 있거나 `top`보다 위에 적힌 첫 문단. `ahead`는 `index`의 뒤만 있으면 된다.
fn turned_after(items: &[Item], ahead: &[Ahead], index: usize, top: HwpUnit) -> usize {
    let goes_down = |item: &Item| item.rules.blank && item.lines.first().is_some_and(|own| own.top >= top);
    let mut at = index + 1;
    while items.get(at).is_some_and(goes_down) {
        at = ahead[at].turned;
    }
    at
}

fn ahead(items: &[Item], field: &Field) -> Vec<Ahead> {
    if field.endless || !items.iter().any(|item| matches!(item.known, Known::Stored)) {
        return vec![];
    }
    let end = Ahead {
        shown: items.len(),
        apart: items.len(),
        turned: items.len(),
    };
    let mut out = vec![end; items.len()];
    for index in (0..items.len().saturating_sub(1)).rev() {
        let (item, next, after) = (&items[index], &items[index + 1], out[index + 1]);
        let hides = field.hide_empty_lines && next.rules.empty;
        let piles = next.rules.blank && next.objects.is_empty() && first_place(next) == first_place(item);
        out[index] = Ahead {
            shown: if hides { after.shown } else { index + 1 },
            apart: if piles { after.apart } else { index + 1 },
            turned: turned_after(items, &out, index, first_top(item)),
        };
    }
    out
}

/// 같은 높이에 나란히 놓인 줄들. 개체의 양옆으로 나뉜 줄이다.
fn group_at(lines: &[Line], at: usize) -> std::ops::Range<usize> {
    let beside = lines[at..].windows(2);
    let beside = beside.take_while(|pair| {
        pair[1].top == pair[0].top && is_beside(&pair[0], &pair[1]) && pair[1].width > HwpUnit::ZERO
    });
    at..at + 1 + beside.count()
}

/// 단들의 가로 구간. 글이 채우는 차례다.
pub(crate) fn columns(setting: &Columns, width: HwpUnit) -> Vec<Span> {
    let count = i32::from(setting.count.max(1));
    let mut out: Vec<Span> = match &setting.widths {
        ColumnWidths::Equal { gap } => {
            let gaps = HwpUnit(gap.0.saturating_mul(count - 1));
            let own = HwpUnit((width - gaps).0.div_euclid(count));
            let spans = (0..count).map(|index| {
                let left = HwpUnit((own + *gap).0.saturating_mul(index));
                Span {
                    left,
                    right: left + own,
                }
            });
            spans.collect()
        }
        ColumnWidths::Each(shares) => {
            let whole: u64 = shares.iter().map(|own| u64::from(own.width) + u64::from(own.gap)).sum();
            let scaled = |share: u64| HwpUnit((share as f64 * f64::from(width.0) / whole.max(1) as f64).round() as i32);
            let mut at = 0u64;
            let spans = shares.iter().map(|own| {
                let left = scaled(at);
                at += u64::from(own.width);
                let right = scaled(at);
                at += u64::from(own.gap);
                Span { left, right }
            });
            spans.collect()
        }
    };
    // 성진: 맞쪽을 홀수 쪽처럼 본다. 짝수 쪽을 뒤집으려면 쪽 번호가 필요하다.
    if setting.order == ColumnOrder::FromRight {
        out.reverse();
    }
    out
}
