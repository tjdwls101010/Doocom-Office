//! 저절로 매기는 번호의 글: 문단 머리(개요, 문단 번호), 각주와 미주의 번호, 그림·표·수식의 번호, 쪽 번호. 글에는 자리만 있고 무엇이라 적히는지는 앞의 글을 세어야 안다.

use doocom_model::{
    document::Document,
    document_setup::FirstNumbers,
    number::{AutoNumber, NumberFormat, NumberKind, number_text},
    paragraph::{Control, ControlKind, ListRole, NoteKind, Paragraph, Setting},
    section_setup::NoteNumbering,
    style::{Heading, NumberingId, ParaHead, Styles},
};
use std::{collections::HashMap, sync::Arc};

/// 문단 하나에 보태지는 번호의 글
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Label {
    /// 첫 줄의 앞에 놓는 문단 번호
    pub head: Option<(String, ParaHead)>,
    /// 번호가 놓이는 글자 자리와 그 글
    pub inline: Vec<(usize, Number)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Number {
    pub text: String,
    /// 본문에서 각주나 미주를 가리키는 번호. 작게 위로 올려 쓴다.
    pub reference: bool,
    /// 쪽 번호면 그 꼴. 어느 쪽에 놓이는지 알아야 정해진다.
    pub page: Option<(NumberKind, NumberFormat)>,
    /// 쪽마다 새로 세는 각주면 그 꼴
    pub each_page: Option<NumberFormat>,
    /// 번호가 아니라 빈 누름틀에 보이는 안내문이다.
    pub guide: bool,
}

impl Label {
    pub fn at(&self, offset: usize) -> Option<&Number> {
        let index = self.inline.binary_search_by_key(&offset, |(at, _)| *at).ok()?;
        Some(&self.inline[index].1)
    }
}

/// 문단마다의 번호. 문단의 주소를 열쇠로 쓴다. 문단은 `Arc`로 나누어 갖고 바뀌면 새로 만들어지므로, 문서가 살아 있는 동안 주소는 그 문단만 가리킨다.
///
/// 성진: 같은 `Arc`가 문서의 두 곳에 있으면 뒤의 번호가 둘 다에 쓰인다. 붙여 넣기가 문단을 새로 만들면 생기지 않는다.
#[derive(Clone, Default)]
pub(crate) struct Labels {
    document: Arc<HashMap<usize, Arc<Label>>>,
    /// 컨트롤 안의 번호들을 합친 값. 안의 번호가 바뀌면 그 개체의 글을 다시 놓아야 한다.
    inside: Arc<HashMap<usize, u64>>,
    /// 이 쪽에서만 다른 번호
    page: HashMap<usize, Arc<Label>>,
}

fn key<T>(own: &T) -> usize {
    std::ptr::from_ref(own) as usize
}

impl Labels {
    pub fn of(&self, paragraph: &Paragraph) -> Option<&Arc<Label>> {
        let own = key(paragraph);
        self.page.get(&own).or_else(|| self.document.get(&own))
    }

    pub fn inside(&self, control: &Control) -> u64 {
        self.inside.get(&key(control)).copied().unwrap_or(0)
    }

    /// 이 쪽에서 이 문단의 번호를 바꾼 것
    pub fn set_on_page(&mut self, paragraph: &Paragraph, label: Label) {
        self.page.insert(key(paragraph), Arc::new(label));
    }

    /// 문서의 처음부터 끝까지 번호를 매긴다. `guides`면 빈 누름틀의 안내문도 놓는다.
    pub fn of_document(document: &Document, guides: bool) -> Self {
        let mut counting = Counting {
            styles: &document.styles,
            outline: None,
            notes: [NumberFormat::default(); 2],
            each_page: false,
            counts: Counts::new(document.setup.first_numbers),
            levels: HashMap::new(),
            labels: HashMap::new(),
            inside: HashMap::new(),
            guides,
        };
        for section in &document.sections {
            counting.outline = section.outline;
            let setup = &section.setup;
            counting.notes = [setup.footnotes.format, setup.endnotes.format];
            counting.each_page = setup.footnotes.numbering == NoteNumbering::EachPage;
            let counts = &mut counting.counts;
            for (count, start) in [
                (&mut counts.figure, setup.start_numbers.figure),
                (&mut counts.table, setup.start_numbers.table),
                (&mut counts.equation, setup.start_numbers.equation),
            ] {
                *count = start.map_or(*count, |start| u32::from(start).saturating_sub(1));
            }
            for (count, shape) in [
                (&mut counts.footnote, &setup.footnotes),
                (&mut counts.endnote, &setup.endnotes),
            ] {
                if shape.numbering == NoteNumbering::EachSection {
                    *count = u32::from(shape.start).saturating_sub(1);
                }
            }
            for paragraph in &section.paragraphs {
                counting.paragraph(paragraph, Holder::default());
            }
        }
        Labels {
            document: Arc::new(counting.labels),
            inside: Arc::new(counting.inside),
            page: HashMap::new(),
        }
    }
}

/// 앞뒤의 장식 글자를 붙인 번호
pub(crate) fn formatted(format: &NumberFormat, number: u32) -> String {
    let own = match (format.number_kind, format.symbol) {
        // 사용자 기호는 번호만큼 되풀이한다. 깨진 번호가 끝없는 글을 만들지 않게 한도를 둔다.
        (0x80.., Some(symbol)) => symbol.to_string().repeat(number.clamp(1, 20) as usize),
        (kind, _) => number_text(kind, number),
    };
    let edge = |own: Option<char>| own.map_or(String::new(), String::from);
    format!("{}{own}{}", edge(format.prefix), edge(format.suffix))
}

struct Counts {
    figure: u32,
    table: u32,
    equation: u32,
    footnote: u32,
    endnote: u32,
}

impl Counts {
    /// 규칙 "문서의 시작 번호": 구역이 따로 정하지 않은 번호는 문서의 시작 번호부터 센다.
    fn new(first: FirstNumbers) -> Self {
        let before = |own: u16| u32::from(own).saturating_sub(1);
        Counts {
            figure: before(first.figure),
            table: before(first.table),
            equation: before(first.equation),
            footnote: before(first.footnote),
            endnote: before(first.endnote),
        }
    }
}

/// 문단을 품은 것의 번호
#[derive(Clone, Copy, Default)]
struct Holder {
    /// 각주나 미주
    note: Option<u32>,
    /// 문단이 캡션이면 그 개체
    caption: Option<u32>,
}

struct Counting<'a> {
    styles: &'a Styles,
    outline: Option<NumberingId>,
    /// 각주와 미주의 번호 꼴
    notes: [NumberFormat; 2],
    each_page: bool,
    counts: Counts,
    /// 번호 목록마다의, 수준마다의 지금 번호. 개요와 문단 번호가 같은 목록을 쓰면 함께 센다.
    levels: HashMap<NumberingId, Vec<Option<u32>>>,
    labels: HashMap<usize, Arc<Label>>,
    inside: HashMap<usize, u64>,
    guides: bool,
}

impl Counting<'_> {
    /// `holder`는 이 문단을 품은 것의 번호다. 안의 번호들을 합친 값을 돌려준다.
    fn paragraph(&mut self, paragraph: &Arc<Paragraph>, holder: Holder) -> u64 {
        let mut label = Label {
            head: self.head(paragraph),
            inline: vec![],
        };
        let mut sum = 0;
        for (offset, control) in paragraph.controls() {
            let mut inner = Holder {
                caption: None,
                ..holder
            };
            match &control.setting {
                Some(Setting::NewNumber(own)) => {
                    if let Some(count) = self.count(own.kind) {
                        *count = u32::from(own.number).saturating_sub(1);
                    }
                }
                Some(Setting::AutoNumber(own)) => label.inline.push((offset, self.automatic(own, holder))),
                Some(Setting::Note(kind)) => {
                    let (count, format) = match kind {
                        NoteKind::Footnote => (&mut self.counts.footnote, self.notes[0]),
                        NoteKind::Endnote => (&mut self.counts.endnote, self.notes[1]),
                    };
                    *count += 1;
                    inner.note = Some(*count);
                    let own = Number {
                        text: formatted(&format, *count),
                        reference: true,
                        page: None,
                        each_page: (self.each_page && *kind == NoteKind::Footnote).then_some(format),
                        guide: false,
                    };
                    label.inline.push((offset, own));
                }
                _ => {}
            }
            // 규칙 "캡션의 번호": 같은 갈래의 개체를 캡션이 없는 것까지 모두 센 순번이다.
            let numbering = control.frame.as_ref().and_then(|frame| frame.numbering);
            let own = numbering.and_then(|kind| self.count(kind)).map(|count| {
                *count += 1;
                *count
            });
            let mut within: u64 = 0;
            // 메모와 숨은 설명의 글은 본문에 놓이지 않으므로 번호도 세지 않는다.
            let is_apart = matches!(control.kind, ControlKind::FieldBegin | ControlKind::HiddenComment);
            for list in control.lists.iter().filter(|_| !is_apart) {
                let inner = Holder {
                    caption: own.filter(|_| list.role == ListRole::Caption),
                    ..inner
                };
                for paragraph in &list.paragraphs {
                    within = mixed(within, self.paragraph(paragraph, inner));
                }
            }
            if within != 0 {
                self.inside.insert(key(&**control), within);
                sum = mixed(sum, within);
            }
        }
        if self.guides {
            let guides = doocom_model::shown::guides(paragraph).map(|(offset, text)| {
                let own = Number {
                    text,
                    guide: true,
                    ..Number::default()
                };
                (offset, own)
            });
            label.inline.extend(guides);
            label.inline.sort_by_key(|(offset, _)| *offset);
        }
        if label.head.is_some() || !label.inline.is_empty() {
            let texts = label.inline.iter().map(|(_, own)| &own.text);
            let texts = texts.chain(label.head.as_ref().map(|(text, _)| text));
            sum = texts
                .flat_map(|text| text.bytes())
                .fold(sum | 1, |sum, byte| mixed(sum, byte.into()));
            self.labels.insert(key(&**paragraph), Arc::new(label));
        }
        sum
    }

    fn count(&mut self, kind: NumberKind) -> Option<&mut u32> {
        match kind {
            NumberKind::Figure => Some(&mut self.counts.figure),
            NumberKind::Table => Some(&mut self.counts.table),
            NumberKind::Equation => Some(&mut self.counts.equation),
            NumberKind::Footnote => Some(&mut self.counts.footnote),
            NumberKind::Endnote => Some(&mut self.counts.endnote),
            NumberKind::Page | NumberKind::TotalPages => None,
        }
    }

    fn automatic(&mut self, own: &AutoNumber, holder: Holder) -> Number {
        let number = match own.kind {
            NumberKind::Footnote | NumberKind::Endnote => holder.note.unwrap_or(own.number.into()),
            kind => match (self.count(kind), holder.caption) {
                (Some(_), Some(caption)) => caption,
                (Some(count), None) => {
                    *count += 1;
                    *count
                }
                // 쪽을 나누기 전이라 저장할 때의 번호로 폭을 잰다.
                (None, _) => own.number.max(1).into(),
            },
        };
        let is_page = matches!(own.kind, NumberKind::Page | NumberKind::TotalPages);
        Number {
            text: formatted(&own.format, number),
            reference: false,
            page: is_page.then_some((own.kind, own.format)),
            each_page: (self.each_page && own.kind == NumberKind::Footnote).then_some(own.format),
            guide: false,
        }
    }

    /// 규칙 "문단 번호": 위 수준이 나오면 그 아래 수준은 처음부터 다시 센다. 번호 목록마다 따로 센다.
    fn head(&mut self, paragraph: &Paragraph) -> Option<(String, ParaHead)> {
        let shape = self.styles.para_shape(paragraph.para_shape)?;
        let (id, level) = match shape.heading {
            Heading::Outline { level } => (self.outline?, level),
            Heading::Number { numbering, level } => (numbering, level),
            Heading::None | Heading::Bullet { .. } => return None,
        };
        let numbering = self.styles.numberings.get(id.0)?;
        let level = usize::from(level);
        let own = numbering.levels.get(level)?;
        let counts = self.levels.entry(id).or_default();
        counts.resize(numbering.levels.len(), None);
        let start = |level: usize| numbering.levels.get(level).map_or(1, |own| own.start.max(1));
        counts[level] = Some(counts[level].map_or(start(level), |count| count.saturating_add(1)));
        counts[level + 1..].fill(None);
        let text = |level: usize| {
            let number = counts.get(level).copied().flatten().unwrap_or(start(level));
            let kind = numbering.levels.get(level).map_or(0, |own| own.head.number_kind);
            number_text(kind, number)
        };
        // `^1`은 그 수준의 번호, `^n`은 첫 수준부터 이 수준까지를 마침표로 이은 것, `^N`은 그 끝에도 마침표를 붙인 것이다.
        let whole = || (0..=level).map(text).collect::<Vec<_>>().join(".");
        let mut out = String::new();
        let mut characters = own.format.chars().peekable();
        while let Some(character) = characters.next() {
            let code = characters.peek().copied().filter(|_| character == '^');
            let filled = match code {
                Some(digit @ '1'..='9') => Some(text(digit as usize - '1' as usize)),
                Some('n') => Some(whole()),
                Some('N') => Some(whole() + "."),
                _ => None,
            };
            match filled {
                Some(filled) => {
                    characters.next();
                    out.push_str(&filled);
                }
                None => out.push(character),
            }
        }
        (!out.is_empty()).then_some((out, own.head))
    }
}

/// 차례까지 가리는 간단한 섞기(FNV-1a)
fn mixed(sum: u64, own: u64) -> u64 {
    (sum ^ own).wrapping_mul(0x0100_0000_01b3).rotate_left(5)
}
