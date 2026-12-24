//! 파일을 열고 저장할 때 형식 crate와 `engine`이 주고받는, 파일 형식에 매이지 않는 말들

use crate::{
    document::{Document, Section},
    paragraph::{Control, ControlKind, Inline, Paragraph, has_inline},
    position::ParagraphPath,
    stored_layout::SettledLayout,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

/// 읽을 때 원본에 있던 것의 목록. 저장할 때 하나씩 대조해, 읽으면서 놓친 것이 "손실 0"으로 보이지 않게 한다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inventory {
    pub items: BTreeMap<String, usize>,
    /// 그 가운데 형식의 뼈대. 내용이 아니라서 다른 형식으로 쓰면 그 형식의 것이 새로 생긴다.
    pub framework: BTreeSet<String>,
}

impl Inventory {
    pub fn add(&mut self, name: impl Into<String>) {
        *self.items.entry(name.into()).or_default() += 1;
    }

    pub fn add_framework(&mut self, name: impl Into<String>) {
        let name = name.into();
        self.framework.insert(name.clone());
        self.add(name);
    }

    /// 다른 형식으로 쓸 때 옮기지 못하는 것. 글 속의 컨트롤은 문단마다 따로 알리므로 뺀다.
    pub fn left_behind(&self) -> impl Iterator<Item = String> {
        let content = self
            .items
            .iter()
            .filter(|(name, _)| !self.framework.contains(*name) && !name.starts_with(CONTROL));
        content.map(|(name, count)| format!("{name} {count}개"))
    }
}

/// 목록에서 글 속의 컨트롤을 적는 이름의 앞부분
pub const CONTROL: &str = "컨트롤 ";

/// 저장하면서 원본의 것들이 어떻게 됐는지
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveReport {
    /// 원본 바이트 그대로 둔 것의 수
    pub preserved: usize,
    /// 뜻을 지키며 새로 쓴 것
    pub rewritten: Vec<String>,
    /// 사용자가 지워서 없어진 것
    pub removed: Vec<String>,
    /// 담지 못해 없어진 것. 비어 있지 않으면 사용자에게 알리고 허락을 받아야 한다.
    pub lost: Vec<String>,
}

/// 원본이 없는 문서를 `blank`(같은 모양 표와 구역 수로 만든 빈 문서)에 얹은 것과, 그러면서 잃은 것
///
/// 구역 설정과 단 설정은 모델에 다 담기지 않아서, 첫 문단의 그 자리에 빈 문서의 것을 놓는다. 그러면 새 문서와 형식 바꾸기가 고친 문서의 저장과 같은 길을 지난다.
pub fn adopt(document: &Document, settled: &SettledLayout, blank: &Document) -> (Document, SettledLayout, Vec<String>) {
    let mut lost = vec![];
    let mut settled = settled.clone();
    let mut document = document.clone();
    for (index, (section, blank)) in document.sections.iter_mut().zip(&blank.sections).enumerate() {
        let mut first = section
            .paragraphs
            .first()
            .map_or_else(|| blank_paragraph(blank), |p| Paragraph::clone(p));
        for (order, (kind, name)) in [
            (ControlKind::SectionStart, "편집 용지 밖의 구역 설정"),
            (ControlKind::Columns, "단 설정"),
        ]
        .into_iter()
        .enumerate()
        {
            let Some(own) = find(&blank_paragraph(blank), kind).map(|(_, own)| own) else {
                continue;
            };
            let shape = first.shape_at(0);
            match find(&first, kind) {
                Some((at, old)) => {
                    // 원본이 있던 것이면 그 내용이 모델 밖에 남아 있다.
                    if old.source.is_some() {
                        lost.push(format!("구역 {}: {name}", index + 1));
                    }
                    first.remove(at..at + 1);
                    first.insert_inline(at, Inline::Control(own), None);
                }
                None => {
                    first.insert_inline(order, Inline::Control(own), Some(shape));
                    // 글자의 자리가 밀렸다. 한글은 줄 배치가 없는 문단을 다시 조판한다.
                    settled.lines.remove(&ParagraphPath::body(index, 0));
                }
            }
        }
        let own = Arc::make_mut(section);
        own.source = blank.source;
        match own.paragraphs.first_mut() {
            Some(place) => *place = Arc::new(first),
            None => own.paragraphs.push(Arc::new(first)),
        }
    }
    (document, settled, lost)
}

fn blank_paragraph(section: &Section) -> Paragraph {
    section.paragraphs.first().map_or_else(
        || Paragraph::new(Default::default(), Default::default(), Default::default()),
        |p| Paragraph::clone(p),
    )
}

/// 문단에서 이 종류의 첫 컨트롤과 그 자리
fn find(paragraph: &Paragraph, kind: ControlKind) -> Option<(usize, Arc<Control>)> {
    let places = (0..paragraph.len()).filter(|at| has_inline(paragraph.units()[*at]));
    places.zip(paragraph.inlines()).find_map(|(at, inline)| match inline {
        Inline::Control(control) if control.kind == kind => Some((at, control.clone())),
        _ => None,
    })
}
