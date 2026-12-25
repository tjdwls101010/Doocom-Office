//! 문서 둘의 모델을 글만이 아니라 표와 개체와 설정까지 견주고, 견줄 문서를 마련한다.
//!
//! 원본의 이름표는 읽을 때마다 새로 붙으므로 견주지 않는다. 그 밖에 같다고 보는 것은 두 형식이 같은 뜻을 다르게 적는 것뿐이고, 그 까닭은 `Pair`의 함수마다 있다.

use doocom_geom::unit::HwpUnit;
use doocom_model::{
    columns::{ColumnKind, Columns},
    document::{Document, Section},
    number::Pages,
    object::{Crop, Embedded, Object, Shape, ShapeKind},
    paragraph::{Breaks, Control, ControlKind, Inline, OBJECT, Paragraph, Setting, Tab, has_inline},
    position::{ParagraphPath, Position},
    resource::ResourceData,
    save,
    section_setup::{PageBorder, PageBorders},
    source_token::SourceToken,
    style::{BorderFillId, Image, ResourceId, Styles},
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fmt::Debug,
    io::{Cursor, Read},
    sync::Arc,
};

/// 다른 것 하나
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    /// 저장 보고가 부르는 이름과 같은 자리. "구역 1"이거나 "구역 1 문단 2"다.
    pub place: String,
    pub what: String,
    /// 처음 달라지는 곳의 앞뒤
    pub example: String,
}

const WHOLE: &str = "문서";
const BORDERS: &str = "쪽 테두리";
const EFFECTS: &str = "그림의 효과";
const IMAGE: &str = "가리키는 그림의 내용";
const MISSING: &str = "빠진 컨트롤";

/// 차이마다 저장 보고의 한 건과 하나씩 짝짓는다. 자리와 종류와 개수가 모두 맞아야 설명된 것이다.
pub fn explain<'a>(found: &[Difference], lost: &'a [String]) -> Vec<Option<&'a str>> {
    let mut budgets: Vec<(&str, usize)> = lost.iter().map(|text| (text.as_str(), count_of(text))).collect();
    found
        .iter()
        .map(|own| {
            budgets.iter_mut().find_map(|(text, left)| {
                if *left == 0 {
                    return None;
                }
                let reason = matched(own, text)?;
                *left -= 1;
                Some(reason)
            })
        })
        .collect()
}

fn count_of(text: &str) -> usize {
    let body = text.split_once(": ").map_or(text, |(_, body)| body);
    body.rsplit_once(' ')
        .and_then(|(_, count)| count.strip_suffix('개')?.parse().ok())
        .unwrap_or(1)
}

fn matched<'a>(own: &Difference, text: &'a str) -> Option<&'a str> {
    // 구역의 값은 그 구역의 정의가 든 문단에서, 모양 표와 그림의 내용은 문서 전체에서 한 번에 말한다.
    let section_field = matches!(own.what.as_str(), "편집 용지" | "개요 번호" | "구역 설정" | BORDERS);
    let in_section = |at: &str| {
        section_field
            && own.place.split(' ').count() == 2
            && at
                .strip_prefix(&own.place)
                .is_some_and(|rest| rest.starts_with(" 문단 "))
            && !at.contains(" 안의 ")
    };
    match text.split_once(": ") {
        Some((at, reason)) => ((at == own.place || in_section(at)) && explains(reason, &own.what)).then_some(reason),
        None => {
            let is_image = own.what == IMAGE && text.contains("그림과 OLE");
            (is_image || (own.place == WHOLE && text.ends_with(&own.what))).then_some(text)
        }
    }
}

fn explains(reason: &str, what: &str) -> bool {
    match reason.strip_prefix("원본이 없는 컨트롤 ") {
        Some(kind) => what.strip_prefix(MISSING).is_some_and(|own| own.trim() == kind),
        // "이 형식에 담지 못한 개체의 내용"처럼 다른 것의 이름으로 끝난다.
        None if reason.ends_with(what) => true,
        None => match what {
            EFFECTS => reason.contains(EFFECTS),
            "번호나 단의 설정" => reason.contains("바탕쪽"),
            "나누기" => reason == "다단 나누기",
            "안의 글" => reason.ends_with("글을 놓을 자리"),
            _ => false,
        },
    }
}

/// 모델만으로 쓸 수 있어야 하는 컨트롤. 나머지는 뜻이 모델에 없어 원본이 있어야 한다. `known`은 시작하는 쪽의 뜻을 아는 짝들이다.
fn is_written(own: &Control, known: &HashSet<SourceToken>) -> bool {
    use ControlKind::*;
    match own.pair {
        Some(pair) => known.contains(&pair),
        None => match own.kind {
            SectionStart | Columns | Table | Shape | Equation | HeaderFooter | Note | Number | PageNumber => true,
            Form => own.object.is_some(),
            _ => own.setting.is_some(),
        },
    }
}

/// 시작하는 쪽의 뜻이 모델에 있는 짝들
fn known_pairs(document: &Document) -> HashSet<SourceToken> {
    let mut out = HashSet::new();
    for (_, paragraph) in document.every_paragraph() {
        let begins = paragraph.controls().filter(|(_, own)| own.setting.is_some());
        out.extend(begins.filter_map(|(_, own)| own.pair));
    }
    out
}

/// 문단과 탭과, 모델만으로 쓸 수 있는 컨트롤의 이름표를 모두 뗀 문서. 저장하는 쪽은 이것들을 새로 만든 것으로 본다.
pub fn without_tokens(document: &Document) -> Document {
    fn strip(paragraph: &mut Arc<Paragraph>) {
        let own = Arc::make_mut(paragraph);
        own.source = None;
        // 탭은 제자리에서 고칠 수 없어 지우고 다시 넣는다.
        let places = (0..own.len()).filter(|at| has_inline(own.units()[*at]));
        let tabs: Vec<(usize, Tab)> = places
            .zip(own.inlines())
            .filter_map(|(at, inline)| match inline {
                Inline::Tab(tab) if tab.source.is_some() => Some((at, *tab)),
                _ => None,
            })
            .collect();
        for (at, tab) in tabs {
            let shape = own.shape_at(at);
            own.remove(at..at + 1);
            own.insert_inline(at, Inline::Tab(Tab { source: None, ..tab }), Some(shape));
        }
    }
    let known = known_pairs(document);
    let mut document = each_control(document, &mut |control| {
        if is_written(control, &known) {
            control.source = None;
        }
        let inside = control.lists.iter_mut().flat_map(|list| &mut list.paragraphs);
        inside.for_each(strip);
    });
    for section in &mut document.sections {
        Arc::make_mut(section).paragraphs.iter_mut().for_each(strip);
    }
    document
}

/// 컨트롤마다 `change`를 부른 문서. 바깥의 것이 먼저다.
fn each_control(document: &Document, change: &mut dyn FnMut(&mut Control)) -> Document {
    fn each(paragraph: &mut Arc<Paragraph>, change: &mut dyn FnMut(&mut Control)) {
        let places: Vec<usize> = paragraph.controls().map(|(at, _)| at).collect();
        if places.is_empty() {
            return;
        }
        let own = Arc::make_mut(paragraph);
        for at in places {
            let Some(control) = own.control_mut(at) else { continue };
            change(control);
            let inside = control.lists.iter_mut().flat_map(|list| &mut list.paragraphs);
            inside.for_each(|own| each(own, change));
        }
    }
    let mut document = document.clone();
    for section in &mut document.sections {
        let paragraphs = &mut Arc::make_mut(section).paragraphs;
        paragraphs.iter_mut().for_each(|own| each(own, change));
    }
    document
}

/// 값을 바꾼 문서와, 파일에서 그 값이 적힌 곳의 수
pub struct Changed {
    pub document: Document,
    pub places: usize,
}

/// 종류마다 첫 컨트롤의 값 하나, 구역마다 단의 간격, 첫 구역의 왼쪽 여백, 가운데 개체의 겹치는 차례를 바꾼다. 한 컨트롤의 두 값이 한 태그에 적히기도 해서, 개체마다 이미 하나씩 바꿨으면 겹치는 차례는 따로 바꾼다.
pub fn with_other_values(document: &Document) -> Vec<Changed> {
    let mut seen: Vec<ControlKind> = vec![];
    // 아직 바꾸지 않은 개체와 모든 개체의 순번
    let (mut free, mut framed) = (vec![], vec![]);
    let (mut places, mut definitions, mut nth) = (0, 0, 0);
    let mut own = each_control(document, &mut |own| {
        definitions += usize::from(own.kind == ControlKind::SectionStart);
        let is_changed = !seen.contains(&own.kind) && change_value(own);
        if is_changed {
            seen.push(own.kind);
            places += places_of(own);
        }
        if own.frame.is_some() && own.kind != ControlKind::Form {
            framed.push(nth);
            free.extend((!is_changed).then_some(nth));
        }
        nth += 1;
    });
    // 구역 정의가 없는 문서도 하나 있다. 거기서 값을 바꾸면 정의가 새로 생기므로 뺀다.
    if definitions > 0 {
        for section in &mut own.sections {
            Arc::make_mut(section).setup.column_gap.0 += 3;
        }
        Arc::make_mut(&mut own.sections[0]).page.left.0 ^= 1;
        places += own.sections.len() + 1;
    }
    if let Some(target) = free.get(free.len() / 2) {
        let raised = raised(&own, *target);
        return vec![Changed {
            places: places + raised.places,
            ..raised
        }];
    }
    let rest = framed.get(framed.len() / 2).map(|target| raised(document, *target));
    [Changed { document: own, places }].into_iter().chain(rest).collect()
}

/// `target`번째 컨트롤의 겹치는 차례를 바꾼 것
fn raised(document: &Document, target: usize) -> Changed {
    let (mut nth, mut places) = (0, 0);
    let document = each_control(document, &mut |own| {
        if nth == target {
            places = places_of(own);
            if let Some(frame) = own.frame.as_deref_mut() {
                frame.z_order ^= 1;
            }
        }
        nth += 1;
    });
    Changed { document, places }
}

/// 값 하나가 적히는 곳의 수. hwpx는 차트를 두 갈래로 되풀이해 적는다.
fn places_of(own: &Control) -> usize {
    1 + usize::from(has_chart(own))
}

fn has_chart(own: &Control) -> bool {
    let shape = match own.object.as_deref() {
        Some(Object::Shape(own)) => &own.kind,
        _ => return false,
    };
    matches!(shape, ShapeKind::Embedded(own) if own.chart.is_some())
}

fn change_value(own: &mut Control) -> bool {
    match (own.table.as_deref_mut(), own.object.as_deref_mut(), &mut own.setting) {
        (Some(table), ..) => table.repeat_header = !table.repeat_header,
        (_, Some(Object::Equation(own)), _) => own.baseline += 1,
        (_, Some(Object::Shape(_)), _) => match own.frame.as_deref_mut() {
            Some(own) => own.margin.left.0 += 7,
            None => return false,
        },
        (.., Some(Setting::Columns(own))) => {
            own.kind = match own.kind {
                ColumnKind::Balanced => ColumnKind::Normal,
                _ => ColumnKind::Balanced,
            };
        }
        (.., Some(Setting::AutoNumber(own))) => own.number += 1,
        (.., Some(Setting::NewNumber(own))) => own.number += 1,
        (.., Some(Setting::Hidden(own))) => own.header = !own.header,
        (.., Some(Setting::PageNumber(own))) => own.dash = if own.dash == Some('~') { None } else { Some('~') },
        (.., Some(Setting::HeaderFooter(own))) => {
            own.pages = match own.pages {
                Pages::Even => Pages::Odd,
                _ => Pages::Even,
            };
        }
        (_, Some(Object::Form(own)), _) => own.tab_order += 1,
        (.., Some(Setting::Field(own))) => own.modified = !own.modified,
        (.., Some(Setting::Bookmark(name))) => name.push('가'),
        (.., Some(Setting::IndexMark { first, .. })) => first.push('가'),
        (.., Some(Setting::Overlap(own))) => own.size -= 1,
        (.., Some(Setting::Ruby(own))) => own.size += 1,
        _ => return false,
    }
    true
}

/// `after`가 `before`와 다른 곳들. `converted`면 다른 형식으로 바꾼 것이다.
pub fn differences(before: &Document, after: &Document, converted: bool) -> Vec<Difference> {
    let mut comparing = Comparing {
        before,
        after,
        spans: [spans(before), spans(after)],
        converted,
        seen_old_ids: HashSet::new(),
        seen_new_ids: HashSet::new(),
        found: vec![],
    };
    if converted {
        comparing.compare(WHOLE, "문서 정보", &before.information, &after.information);
        let (mut old, new) = (styles(&before.styles), styles(&after.styles));
        // hwpx는 테두리 없음을 적으려고 끝에 보이지 않는 테두리를 더하기도 한다.
        let added = new
            .border_fills
            .as_slice()
            .iter()
            .skip(old.border_fills.as_slice().len());
        for own in added.filter(|own| own.is_invisible()) {
            old.border_fills.push(own.clone());
        }
        for table in old.differences(&new) {
            comparing.found.push(Difference {
                place: WHOLE.into(),
                what: table.into(),
                example: String::new(),
            });
        }
    }
    comparing.compare(WHOLE, "문서 전체의 설정", &before.setup, &after.setup);
    comparing.compare(WHOLE, "구역의 수", &before.sections.len(), &after.sections.len());
    for (index, (old, new)) in before.sections.iter().zip(&after.sections).enumerate() {
        comparing.section(index, old, new);
    }
    comparing.found
}

struct Comparing<'a> {
    before: &'a Document,
    after: &'a Document,
    /// 문단마다의 표시한 구간들
    spans: [HashMap<ParagraphPath, Vec<Span>>; 2],
    converted: bool,
    seen_old_ids: HashSet<u32>,
    seen_new_ids: HashSet<u32>,
    found: Vec<Difference>,
}

impl Comparing<'_> {
    fn compare<T: PartialEq + Debug>(&mut self, place: &str, what: impl Into<String>, before: &T, after: &T) {
        if before != after {
            self.found.push(Difference {
                place: place.to_owned(),
                what: what.into(),
                example: example(&format!("{before:?}"), &format!("{after:?}")),
            });
        }
    }

    fn section(&mut self, index: usize, old: &Section, new: &Section) {
        let place = format!("구역 {}", index + 1);
        self.compare(&place, "편집 용지", &old.page, &new.page);
        self.compare(&place, "개요 번호", &old.outline, &new.outline);
        let (mut old_setup, mut new_setup) = (old.setup, new.setup);
        let borders = [&mut old_setup, &mut new_setup].map(|own| std::mem::take(&mut own.borders));
        self.compare(&place, "구역 설정", &old_setup, &new_setup);
        let (old_borders, new_borders) = self.borders(borders);
        self.compare(&place, BORDERS, &old_borders, &new_borders);
        self.compare(&place, "문단의 수", &old.paragraphs.len(), &new.paragraphs.len());
        for (at, (old, new)) in old.paragraphs.iter().zip(&new.paragraphs).enumerate() {
            let path = ParagraphPath::body(index, at);
            if self.converted && at == 0 {
                self.paragraph(&path, old, &without_added(old, new));
            } else {
                self.paragraph(&path, old, new);
            }
        }
    }

    /// 한쪽에만 적힌 쪽 테두리가 보이지 않는 것이면 적지 않은 것과 같다. 한글은 쓰지 않는 것까지 셋을 모두 적는다.
    fn borders(&self, [old, new]: [PageBorders; 2]) -> (PageBorders, PageBorders) {
        let pair = |old: Option<PageBorder>, new: Option<PageBorder>| {
            let plain = |document: &Document, own: PageBorder| PageBorder {
                border_fill: visible(document, own.border_fill),
                ..own
            };
            let old = old.map(|own| plain(self.before, own));
            let new = new.map(|own| plain(self.after, own));
            let drawn = |own: &PageBorder| own.border_fill.is_some();
            match (old, new) {
                (None, new) => (None, new.filter(drawn)),
                (old, None) => (old.filter(drawn), None),
                both => both,
            }
        };
        let (every, even, odd) = (
            pair(old.every, new.every),
            pair(old.even, new.even),
            pair(old.odd, new.odd),
        );
        let gather = |every, even, odd| PageBorders { every, even, odd };
        (gather(every.0, even.0, odd.0), gather(every.1, even.1, odd.1))
    }

    fn paragraph(&mut self, path: &ParagraphPath, old: &Paragraph, new: &Paragraph) {
        let place = save::place(path);
        let mut old_places: Vec<String> = old
            .controls()
            .map(|(offset, _)| {
                save::control_place(
                    old,
                    &Position {
                        path: path.clone(),
                        offset,
                    },
                )
            })
            .collect();
        self.marks(path, &old_places, old);
        old_places = {
            let kinds = old.controls().map(|(_, own)| is_span(own));
            let own = old_places.into_iter().zip(kinds);
            own.filter(|(_, is_span)| !is_span).map(|(own, _)| own).collect()
        };
        let plain = (without_spans(old), without_spans(new));
        let (mut old, mut new) = (&plain.0, &plain.1);
        let (old_kept, new_kept);
        if kinds(old) != kinds(new) {
            let dropped_old = missing_indices(old, new);
            for &index in &dropped_old {
                let Some((_, control)) = old.controls().nth(index) else {
                    continue;
                };
                self.found.push(Difference {
                    place: old_places[index].clone(),
                    what: format!("{MISSING} {:?}", control.kind),
                    example: String::new(),
                });
            }
            old_kept = without_indices(old, &dropped_old);
            new_kept = new.clone();
            let mut kept_places = vec![];
            for (index, own) in old_places.into_iter().enumerate() {
                if !dropped_old.contains(&index) {
                    kept_places.push(own);
                }
            }
            old_places = kept_places;
            (old, new) = (&old_kept, &new_kept);
        }
        if old.units() != new.units() {
            self.found.push(Difference {
                place,
                what: "글".into(),
                example: example(&old.plain_text(), &new.plain_text()),
            });
            return;
        }
        self.compare(
            &place,
            "문단 모양",
            &(old.para_shape, old.style),
            &(new.para_shape, new.style),
        );
        let breaks = |own: &Paragraph| match self.converted {
            // 구역과 단의 나눔은 그 자리의 정의에 이미 있다. hwpx에는 따로 적는 자리가 없다.
            true => Breaks {
                section: false,
                columns: false,
                ..own.breaks
            },
            false => own.breaks,
        };
        let breaks = (breaks(old), breaks(new));
        self.compare(&place, "나누기", &breaks.0, &breaks.1);
        self.compare(&place, "앞 문단에 이어진 표시", &old.merged, &new.merged);
        self.compare(&place, "글자 모양", &old.shapes(), &new.shapes());
        self.compare(&place, "시작과 끝의 짝", &pairs_in(old), &pairs_in(new));
        let places = (0..old.len()).filter(|at| has_inline(old.units()[*at]));
        let mut control_index = 0;
        for (offset, pair) in places.zip(old.inlines().iter().zip(new.inlines())) {
            match pair {
                (Inline::Control(old), Inline::Control(new)) => {
                    let at = Position {
                        path: path.clone(),
                        offset,
                    };
                    let control_place = old_places.get(control_index).map_or(place.as_str(), String::as_str);
                    control_index += 1;
                    self.control(control_place, &at, old, new);
                }
                (Inline::Tab(old), Inline::Tab(new)) => {
                    let own = |own: &Tab| (own.width, own.leader, own.kind);
                    self.compare(&place, "탭", &own(old), &own(new));
                }
                (old, new) => self.compare(&place, "글 속의 컨트롤", old, new),
            }
        }
    }

    /// 표시한 구간들이 같은가. 같은 구간을 두 형식이 다른 수의 표시로 적으므로 표시 하나하나가 아니라 덮는 글로 견준다.
    fn marks(&mut self, path: &ParagraphPath, places: &[String], old: &Paragraph) {
        let [mut before, mut after] = self.spans.each_mut().map(|own| own.remove(path).unwrap_or_default());
        before.retain(|own| {
            let same = after.iter().position(|other| other == own);
            same.map(|at| after.remove(at)).is_none()
        });
        let begins = |own: &Span| {
            let mut controls = old.controls().enumerate();
            controls.find_map(|(nth, (_, control))| {
                (control.setting == own.setting && is_span(control) && control.begins_pair()).then_some(nth)
            })
        };
        for own in before {
            let place = begins(&own).and_then(|nth| places.get(nth).cloned());
            self.found.push(Difference {
                place: place.unwrap_or_else(|| save::place(path)),
                what: format!("{MISSING} {:?}", ControlKind::Mark),
                example: format!("{own:?} → {after:?}"),
            });
        }
    }

    fn control(&mut self, place: &str, at: &Position, old: &Control, new: &Control) {
        self.compare(place, "컨트롤의 종류", &old.kind, &new.kind);
        let plain = |own: &Control| Control {
            lists: vec![],
            ..own.clone()
        };
        let (mut old_own, mut new_own) = (plain(old), plain(new));
        for (document, own) in [(self.before, &mut old_own), (self.after, &mut new_own)] {
            if let Some(table) = own.table.as_deref_mut() {
                let borders = table.cells.iter_mut().map(|own| &mut own.border_fill);
                let borders = borders.chain(table.zones.iter_mut().map(|own| &mut own.border_fill));
                borders
                    .chain([&mut table.border_fill])
                    .for_each(|own| *own = visible(document, *own));
            }
        }
        for own in [&mut old_own, &mut new_own] {
            // hwpx의 양식 개체에는 글을 피하는 방식과 겹치는 차례가 없다. 글자처럼 취급하면 쓰이지도 않는다.
            if let (ControlKind::Form, Some(frame)) = (own.kind, own.frame.as_deref_mut())
                && frame.as_character
            {
                (frame.wrap, frame.flow, frame.z_order) = Default::default();
            }
        }
        if let (Some(Object::Shape(old)), Some(Object::Shape(new))) =
            (old_own.object.as_deref_mut(), new_own.object.as_deref_mut())
        {
            self.shapes(place, old, new);
        }
        self.compare(place, "표의 틀", &old_own.table, &new_own.table);
        self.compare(place, "개체의 크기와 자리", &old_own.frame, &new_own.frame);
        self.compare(place, "개체의 내용", &old_own.object, &new_own.object);
        self.compare(place, old.kind.setting_name(), &old_own.setting, &new_own.setting);
        let roles = |own: &Control| -> Vec<_> {
            let lists = own.lists.iter();
            lists.map(|list| (list.role, list.paragraphs.len())).collect()
        };
        self.compare(place, "안의 글", &roles(old), &roles(new));
        for (index, (old, new)) in old.lists.iter().zip(&new.lists).enumerate() {
            for (inside, (old, new)) in old.paragraphs.iter().zip(&new.paragraphs).enumerate() {
                self.paragraph(&ParagraphPath::inside(at, index, inside), old, new);
            }
        }
    }

    /// 뜻이 같은 것을 같은 꼴로 만들고, 가리키는 그림은 번호가 아니라 내용으로 견준다.
    fn shapes(&mut self, place: &str, old: &mut Shape, new: &mut Shape) {
        // 번호가 없던 개체와, 원본에서 이미 쓰여 겹쳤던 번호의 뒤쪽 개체는 새 고유 번호를 받는다.
        if old.id == 0 || new.id == 0 {
            (old.id, new.id) = (0, 0);
        } else if !self.seen_old_ids.insert(old.id) {
            if self.seen_new_ids.insert(new.id) {
                (old.id, new.id) = (0, 0);
            }
        } else {
            self.seen_new_ids.insert(new.id);
        }
        // 늘이기와 돌리기의 짝이 모자란 도형에는 아무 일도 하지 않는 짝이 더 적힌다.
        if old.placing.steps().len() < new.placing.steps().len() && old.placing.whole() == new.placing.whole() {
            old.placing = new.placing.clone();
        }
        if let (Some(old), Some(new)) = (&mut old.fill.image, &mut new.fill.image) {
            self.images(place, &mut old.image, &mut new.image);
        }
        match (&mut old.kind, &mut new.kind) {
            (ShapeKind::Picture(old_picture), ShapeKind::Picture(new)) => {
                self.compare(place, EFFECTS, &old_picture.has_effects, &new.has_effects);
                new.has_effects = old_picture.has_effects;
                match (&mut old_picture.image, &mut new.image) {
                    (Some(old), Some(new)) => self.images(place, old, new),
                    // 내용을 모르는 그림은 옮긴 문서에서 가리키지 않는다.
                    (Some(old), None) if content(self.before, Some(old.resource)).is_none() => {
                        self.compare(place, IMAGE, &Some(old.resource), &None);
                        old_picture.image = None;
                    }
                    _ => {}
                }
                // 자르지 않은 그림에는 한글이 원본 전체를 적는다.
                let whole = old_picture.source.unwrap_or(old.original);
                let whole = Crop::new(HwpUnit::ZERO, HwpUnit::ZERO, whole.width, whole.height);
                old_picture.crop = old_picture.crop.or(whole);
                new.crop = new.crop.or(whole);
            }
            (ShapeKind::Embedded(old), ShapeKind::Embedded(new)) => self.embedded(place, old, new),
            (ShapeKind::Group(olds), ShapeKind::Group(news)) => {
                for (old, new) in olds.iter_mut().zip(news) {
                    self.shapes(place, old, new);
                }
            }
            _ => {}
        }
    }

    fn images(&mut self, place: &str, old: &mut Image, new: &mut Image) {
        self.resources(place, Some(old.resource), Some(new.resource));
        new.resource = old.resource;
    }

    fn resources(&mut self, place: &str, old: Option<ResourceId>, new: Option<ResourceId>) {
        if content(self.before, old) != content(self.after, new) {
            self.found.push(Difference {
                place: place.to_owned(),
                what: IMAGE.into(),
                example: format!("{old:?} → {new:?}"),
            });
        }
    }

    /// hwp에는 차트의 자료가 저장소 안에만 있다. 따로 있던 것이 저장소 안에 그대로 들어갔고 저장소의 나머지가 같으면 같은 것이다.
    fn embedded(&mut self, place: &str, old: &mut Embedded, new: &mut Embedded) {
        let is_settled = || {
            let read = |document, id| match content(document, id)? {
                ResourceData::New(bytes) => storage(bytes),
                _ => None,
            };
            let ResourceData::New(chart) = content(self.before, old.chart)? else {
                return None;
            };
            let mut expected = read(self.before, old.resource)?;
            expected.insert("/OOXMLChartContents".into(), chart.to_vec());
            Some(expected == read(self.after, new.resource)?)
        };
        if !(old.chart.is_some() && new.chart.is_none() && is_settled() == Some(true)) {
            self.resources(place, old.resource, new.resource);
            self.resources(place, old.chart, new.chart);
        }
        (new.resource, new.chart) = (old.resource, old.chart);
    }
}

/// 모양 표가 가리키는 그림은 번호가 달라지므로 부르는 쪽이 내용으로 따로 견준다.
fn styles(own: &Styles) -> Styles {
    save::without_images(own).0
}

/// 보이지 않는 테두리를 가리키는 것과 가리키지 않는 것은 같다. hwpx는 없음을 그렇게 적는다.
fn visible(document: &Document, border: Option<BorderFillId>) -> Option<BorderFillId> {
    let fills = &document.styles.border_fills;
    border.filter(|id| fills.get(id.0).is_none_or(|own| !own.is_invisible()))
}

fn content(document: &Document, id: Option<ResourceId>) -> Option<&ResourceData> {
    let own = &document.resources.get(id?.0)?.data;
    (*own != ResourceData::Missing).then_some(own)
}

/// 앞에 길이가 붙은 OLE 저장소의 스트림들
fn storage(bytes: &[u8]) -> Option<BTreeMap<String, Vec<u8>>> {
    let mut file = cfb::CompoundFile::open(Cursor::new(bytes.get(4..)?)).ok()?;
    let entries: Vec<_> = file.walk().filter(cfb::Entry::is_stream).collect();
    let mut out = BTreeMap::new();
    for entry in entries {
        let mut data = vec![];
        file.open_stream(entry.path()).ok()?.read_to_end(&mut data).ok()?;
        out.insert(entry.path().display().to_string(), data);
    }
    Some(out)
}

/// 문단 하나에서 표시한 구간. 자리는 구간을 두르는 표시를 뺀 글에서 센다.
#[derive(Clone, Debug, PartialEq)]
struct Span {
    /// 뜻을 모르는 표시면 없다.
    setting: Option<Setting>,
    start: usize,
    end: usize,
}

/// 구간을 두르는 표시인가
fn is_span(own: &Control) -> bool {
    own.kind == ControlKind::Mark && own.pair.is_some()
}

fn without_spans(paragraph: &Paragraph) -> Paragraph {
    let mut own = paragraph.clone();
    let places: Vec<usize> = paragraph
        .controls()
        .filter(|(_, own)| is_span(own))
        .map(|(at, _)| at)
        .collect();
    places.into_iter().rev().for_each(|at| own.remove(at..at + 1));
    own
}

/// 문단마다의 구간들. hwp는 문단마다, hwpx는 글자 모양이 바뀔 때마다 구간을 나누어 적으므로 이어진 같은 뜻의 구간은 하나로 본다. 글이 없는 구간은 뜻이 없다. 문단의 끝을 지운 변경 추적만 남긴다.
fn spans(document: &Document) -> HashMap<ParagraphPath, Vec<Span>> {
    let mut out: HashMap<ParagraphPath, Vec<Span>> = HashMap::new();
    let mut open: Vec<(Option<SourceToken>, Option<Setting>, usize)> = vec![];
    let mut list: Option<ParagraphPath> = None;
    for (path, paragraph) in document.every_paragraph() {
        if paragraph.controls().all(|(_, own)| !is_span(own)) && open.is_empty() {
            continue;
        }
        if list.as_ref().is_some_and(|own| !own.same_list(&path)) {
            open.clear();
        }
        let mut own: Vec<Span> = vec![];
        // 짝을 잃은 표시는 옮기지 않고 잃었다고 말하는 것이라, 자리를 세는 데 넣지 않는다.
        let is_orphan = |own: &Control| own.kind == ControlKind::Mark && own.pair.is_none() && own.setting.is_none();
        let left_out = |own: &Control| is_span(own) || is_orphan(own);
        let marks = paragraph.controls().enumerate().filter(|(_, (_, own))| left_out(own));
        let plain = without_indices(paragraph, &marks.map(|(nth, _)| nth).collect::<Vec<_>>());
        let plain = plain.units();
        let mut put = |setting: Option<Setting>, start: usize, end: usize| {
            let covers_break = matches!(&setting, Some(Setting::Tracked(own)) if own.covers_break);
            if start == end && !covers_break {
                return;
            }
            // hwpx의 글자 스타일은 글의 속성이라 컨트롤만 덮은 것은 적을 자리가 없다. 컨트롤의 모양은 글자 모양에 이미 있다.
            if matches!(setting, Some(Setting::CharStyle(_))) && plain[start..end].iter().all(|own| *own == OBJECT) {
                return;
            }
            match own.iter_mut().find(|own| own.setting == setting && own.end == start) {
                Some(before) => before.end = end,
                None => own.push(Span { setting, start, end }),
            }
        };
        let mut before = 0;
        for (at, control) in paragraph.controls().filter(|(_, own)| left_out(own)) {
            let at = at - before;
            before += 1;
            if is_orphan(control) {
                continue;
            }
            if control.begins_pair() {
                open.push((control.pair, control.setting.clone(), at));
            } else if let Some(nth) = open.iter().rposition(|(pair, ..)| *pair == control.pair) {
                let (_, setting, start) = open.remove(nth);
                put(setting, start, at);
            }
        }
        for (_, setting, start) in &mut open {
            put(setting.clone(), std::mem::take(start), paragraph.len() - before);
        }
        list = Some(path.clone());
        out.insert(path, own);
    }
    out
}

/// 이 문단에서 끝나는 짝마다, 문단에서 몇 번째 컨트롤이 시작인지. 앞 문단에서 시작했으면 없다.
fn pairs_in(own: &Paragraph) -> Vec<Option<usize>> {
    let begin = |end: &Control| {
        let mut controls = own.controls();
        controls.position(|(_, own)| own.pair == end.pair && own.begins_pair())
    };
    let ends = own
        .controls()
        .filter(|(_, own)| own.pair.is_some() && !own.begins_pair());
    ends.map(|(_, own)| begin(own)).collect()
}

fn kinds(own: &Paragraph) -> Vec<ControlKind> {
    own.controls().map(|(_, own)| own.kind).collect()
}

/// 같은 종류의 컨트롤 가운데 남은 것끼리 짝짓고, `old`에서 빠진 순번을 돌려준다.
fn missing_indices(old: &Paragraph, new: &Paragraph) -> Vec<usize> {
    let olds: Vec<&Control> = old.controls().map(|(_, own)| &**own).collect();
    let news: Vec<&Control> = new.controls().map(|(_, own)| &**own).collect();
    let mut matched_old = vec![false; olds.len()];
    let score = |a: &Control, b: &Control| -> u8 {
        if a == b {
            return 4;
        }
        let same_id = matches!(
            (a.object.as_deref(), b.object.as_deref()),
            (Some(Object::Shape(a)), Some(Object::Shape(b))) if a.id != 0 && a.id == b.id
        );
        if same_id {
            return 3;
        }
        if has_content(a) == has_content(b) && a.lists.len() == b.lists.len() {
            return 2;
        }
        u8::from(has_content(a) == has_content(b))
    };
    let mut start_by_kind: Vec<(ControlKind, usize)> = vec![];
    for new_ctrl in &news {
        let from = start_by_kind
            .iter()
            .find(|(kind, _)| *kind == new_ctrl.kind)
            .map_or(0, |(_, at)| *at);
        let best = (from..olds.len())
            .filter(|&oi| !matched_old[oi] && olds[oi].kind == new_ctrl.kind)
            .max_by(|&a, &b| score(olds[a], new_ctrl).cmp(&score(olds[b], new_ctrl)).then(b.cmp(&a)));
        if let Some(oi) = best {
            matched_old[oi] = true;
            match start_by_kind.iter_mut().find(|(kind, _)| *kind == new_ctrl.kind) {
                Some((_, at)) => *at = oi + 1,
                None => start_by_kind.push((new_ctrl.kind, oi + 1)),
            }
        }
    }
    (0..olds.len()).filter(|&i| !matched_old[i]).collect()
}

fn has_content(own: &Control) -> bool {
    let is_known = |own: &Object| !matches!(own, Object::Shape(own) if own.kind == ShapeKind::Unknown);
    own.table.is_some() || own.setting.is_some() || own.object.as_deref().is_some_and(is_known)
}

fn without_indices(paragraph: &Paragraph, dropped: &[usize]) -> Paragraph {
    let mut own = paragraph.clone();
    let places: Vec<usize> = paragraph
        .controls()
        .enumerate()
        .filter(|(index, _)| dropped.contains(index))
        .map(|(_, (at, _))| at)
        .collect();
    places.into_iter().rev().for_each(|at| own.remove(at..at + 1));
    own
}

/// 구역의 첫 문단에 없던 구역 정의와 기본값의 단 설정이 생긴 것은 다른 것이 아니다. 두 형식 모두 늘 적는다.
fn without_added(old: &Paragraph, new: &Paragraph) -> Paragraph {
    let mut new = new.clone();
    let is_plain = |own: &Control| match own.kind {
        ControlKind::SectionStart => own.lists.is_empty(),
        ControlKind::Columns => own.setting == Some(Setting::Columns(Columns::default())),
        _ => false,
    };
    for kind in [ControlKind::SectionStart, ControlKind::Columns] {
        let added = new.controls().find(|(_, own)| own.kind == kind && is_plain(own));
        let added = added.map(|(at, _)| at).filter(|_| !kinds(old).contains(&kind));
        if let Some(at) = added {
            new.remove(at..at + 1);
        }
    }
    new
}

fn example(before: &str, after: &str) -> String {
    let same = before.chars().zip(after.chars()).take_while(|(a, b)| a == b).count();
    let cut = |text: &str| -> String { text.chars().skip(same.saturating_sub(60)).take(130).collect() };
    format!("…{}… → …{}…", cut(before), cut(after))
}
