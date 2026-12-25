//! 글로 내보낼 때 쓰는 문단 번호와 캡션 번호의 글
//!
//! 성진: `layout`도 같은 규칙으로 번호를 매기지만(`labels.rs`) 밖으로 내보내지 않는다. 그쪽이 번호의 글을 공개하면 이 파일을 없애고 그것을 쓴다. 여기서는 문단 번호와 그림·표·수식의 번호만 센다.

use doocom_model::{
    document::Document,
    number::{NumberKind, number_text},
    paragraph::{Control, ListRole, Paragraph, Setting},
    style::{Heading, NumberingId, Styles},
};
use std::{collections::HashMap, sync::Arc};

/// 문단과 컨트롤마다의 번호. 주소를 열쇠로 쓰므로 문서가 살아 있는 동안만 쓴다.
#[derive(Default)]
pub struct Heads(HashMap<usize, String>);

fn key<T>(own: &Arc<T>) -> usize {
    Arc::as_ptr(own) as usize
}

struct Counting<'d> {
    styles: &'d Styles,
    outline: Option<NumberingId>,
    levels: HashMap<NumberingId, Vec<Option<u32>>>,
    objects: HashMap<u8, u32>,
    out: HashMap<usize, String>,
}

impl Heads {
    pub fn of(document: &Document) -> Heads {
        let mut counting = Counting {
            styles: &document.styles,
            outline: None,
            levels: HashMap::new(),
            objects: HashMap::new(),
            out: HashMap::new(),
        };
        for section in &document.sections {
            counting.outline = section.outline;
            section.paragraphs.iter().for_each(|own| counting.paragraph(own, None));
        }
        Heads(counting.out)
    }

    /// 문단 앞에 놓이는 글. 글머리표도 든다.
    pub fn of_paragraph(&self, own: &Arc<Paragraph>) -> Option<String> {
        self.0.get(&key(own)).cloned()
    }

    /// 글 속의 번호
    pub fn of_number(&self, own: &Arc<Control>) -> Option<String> {
        self.0.get(&key(own)).cloned()
    }
}

impl Counting<'_> {
    /// `caption`은 이 문단이 캡션일 때 그 개체의 번호다.
    fn paragraph(&mut self, own: &Arc<Paragraph>, caption: Option<u32>) {
        if let Some(text) = self.head(own) {
            self.out.insert(key(own), text);
        }
        for (_, control) in own.controls() {
            match &control.setting {
                Some(Setting::NewNumber(own)) => {
                    self.objects
                        .insert(own.kind as u8, u32::from(own.number).saturating_sub(1));
                }
                // 쪽 번호는 쪽이 없는 글에서 뜻이 없고, 주석의 번호는 내보내는 쪽이 붙인다.
                Some(Setting::AutoNumber(own)) => {
                    let counted = matches!(own.kind, NumberKind::Figure | NumberKind::Table | NumberKind::Equation);
                    if let Some(number) = caption.filter(|_| counted) {
                        self.out
                            .insert(key(control), number_text(own.format.number_kind, number));
                    }
                }
                _ => {}
            }
            let kind = control.frame.as_ref().and_then(|own| own.numbering);
            let number = kind.map(|kind| {
                let count = self.objects.entry(kind as u8).or_default();
                *count += 1;
                *count
            });
            for list in &control.lists {
                let caption = number.filter(|_| list.role == ListRole::Caption);
                list.paragraphs.iter().for_each(|own| self.paragraph(own, caption));
            }
        }
    }

    fn head(&mut self, own: &Paragraph) -> Option<String> {
        let (id, level) = match self.styles.para_shape(own.para_shape)?.heading {
            Heading::None => return None,
            Heading::Bullet { bullet, .. } => {
                let own = self.styles.bullets.get(bullet.0)?;
                return (own.character != '\0').then(|| own.character.to_string());
            }
            Heading::Outline { level } => (self.outline?, usize::from(level)),
            Heading::Number { numbering, level } => (numbering, usize::from(level)),
        };
        let numbering = self.styles.numberings.get(id.0)?;
        let format = &numbering.levels.get(level)?.format;
        let counts = self.levels.entry(id).or_default();
        counts.resize(numbering.levels.len(), None);
        let start = |level: usize| numbering.levels[level].start.max(1);
        counts[level] = Some(counts[level].map_or(start(level), |count| count.saturating_add(1)));
        counts[level + 1..].fill(None);
        let number = |at: usize| {
            let count = counts.get(at).copied().flatten().unwrap_or(1);
            let kind = numbering.levels.get(at).map_or(0, |own| own.head.number_kind);
            number_text(kind, count)
        };
        let whole = || (0..=level).map(number).collect::<Vec<_>>().join(".");
        let mut out = String::new();
        let mut rest = format.chars().peekable();
        while let Some(character) = rest.next() {
            let code = rest.peek().copied().filter(|_| character == '^');
            let filled = match code {
                Some(digit @ '1'..='9') => number(digit as usize - '1' as usize),
                Some('n') => whole(),
                Some('N') => whole() + ".",
                _ => {
                    out.push(character);
                    continue;
                }
            };
            rest.next();
            out.push_str(&filled);
        }
        (!out.is_empty()).then_some(out)
    }
}
