//! 파일을 열고 저장할 때 형식 crate와 `engine`이 주고받는, 파일 형식에 매이지 않는 말들

use crate::{
    columns::Columns,
    document::{Document, Section},
    paragraph::{Control, ControlKind, Inline, ListRole, Paragraph, Setting, has_inline},
    position::ParagraphPath,
    resource::{Resource, ResourceData},
    section_setup::SectionSetup,
    source_token::SourceToken,
    stored_layout::SettledLayout,
    style::{FromOne, ResourceId, Styles},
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

    /// 옮겨 적은 것을 목록에서 뺀다.
    pub fn without(&self, name: &str, count: usize) -> Inventory {
        let mut rest = self.clone();
        if let Some(items) = rest.items.get_mut(name) {
            *items = items.saturating_sub(count);
        }
        rest.items.retain(|_, count| *count > 0);
        rest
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

/// 새로 쓰는 문서에 아직 옮기지 못하는 것
const SETUP: &str = "편집 용지와 개요 번호 밖의 구역 설정";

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
        // 단 설정은 구역 설정의 바로 뒤에 둔다. 구역 설정이 맨 앞이 아닌 문서도 있다.
        let mut place = 0;
        let had_source = find(&first, ControlKind::SectionStart).is_some_and(|(_, old)| old.source.is_some());
        for (kind, name) in [(ControlKind::SectionStart, SETUP), (ControlKind::Columns, "단 설정")] {
            let Some(own) = find(&blank_paragraph(blank), kind).map(|(_, own)| own) else {
                continue;
            };
            let shape = first.shape_at(place);
            let at = match find(&first, kind) {
                Some((at, old)) => {
                    // 원본이 있던 것이면 그 내용이 모델 밖에 남아 있다.
                    let set = old
                        .setting
                        .as_ref()
                        .is_some_and(|own| *own != Setting::Columns(Columns::default()));
                    if old.source.is_some() || set {
                        lost.push(format!("구역 {}: {name}", index + 1));
                    }
                    first.remove(at..at + 1);
                    first.insert_inline(at, Inline::Control(own), None);
                    at
                }
                None => {
                    first.insert_inline(place, Inline::Control(own), Some(shape));
                    // 글자의 자리가 밀렸다. 한글은 줄 배치가 없는 문단을 다시 조판한다.
                    settled.lines.remove(&ParagraphPath::body(index, 0));
                    place
                }
            };
            place = at + 1;
        }
        let own = Arc::make_mut(section);
        own.source = blank.source;
        // 처음부터 새로 만든 문서에는 앞에서 말할 원본이 없다.
        if !had_source && own.setup != blank.setup && own.setup != SectionSetup::default() {
            lost.push(format!("구역 {}: {SETUP}", index + 1));
        }
        own.setup = blank.setup;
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

/// 저장 목록에서 그림과 OLE 개체를 부르는 이름
pub const RESOURCE: &str = "그림과 OLE 개체";

/// 다른 형식으로 쓸 문서에서, 모양 표가 가리키는 그림만 남기고 번호를 다시 매긴 것과 옮긴 그림의 수. 내용을 모르는 그림은 가리키지 않게 한다. 가리키기만 남기면 없는 그림을 찾는 파일이 된다.
///
/// 성진: 본문의 그림과 OLE 개체는 아직 다른 형식으로 옮기지 못하므로 그 내용도 옮기지 않는다. 옮기게 되면(M4) 본문이 가리키는 것도 남긴다.
pub fn portable(document: &Document) -> (Document, usize) {
    let mut kept: Vec<ResourceId> = vec![];
    let mut resources = vec![];
    let mut place = |id: ResourceId| {
        let known = kept.iter().position(|own| *own == id);
        let at = known.or_else(|| {
            let own = document.resources.get(id.0)?;
            let known = matches!(own.data, ResourceData::New(_) | ResourceData::Linked(_));
            known.then(|| {
                kept.push(id);
                resources.push(own.clone());
                kept.len() - 1
            })
        })?;
        Some(ResourceId(at as u32 + 1))
    };
    let mut styles = Styles::clone(&document.styles);
    for fill in styles.border_fills.iter_mut() {
        fill.fill.image = fill.fill.image.and_then(|mut fill| {
            fill.image.resource = place(fill.image.resource)?;
            Some(fill)
        });
    }
    for bullet in styles.bullets.iter_mut() {
        bullet.image = bullet.image.and_then(|mut image| {
            image.resource = place(image.resource)?;
            Some(image)
        });
    }
    let moved = resources
        .iter()
        .filter(|own| matches!(own.data, ResourceData::New(_)))
        .count();
    let document = Document {
        styles: Arc::new(styles),
        resources: Arc::new(resources.into()),
        ..document.clone()
    };
    (document, moved)
}

/// 원본에 있는 그림의 내용을 `read`로 꺼내 문서에 담은 것. 다른 형식으로 쓰기 전에 부른다.
pub fn with_contents(document: &Document, read: impl Fn(SourceToken) -> Option<Vec<u8>>) -> Document {
    let mut resources = FromOne::clone(&document.resources);
    for own in resources.iter_mut() {
        if let ResourceData::Stored(token) = own.data {
            own.data = read(token).map_or(ResourceData::Missing, |bytes| ResourceData::New(bytes.into()));
        }
    }
    Document {
        resources: Arc::new(resources),
        ..document.clone()
    }
}

/// 원본의 그림 목록 뒤에 더한 것들. 원본의 것을 바꾸거나 뺐으면 `None`이다. 본문의 컨트롤이 번호나 이름으로 가리키고 있어 뺄 수 없다.
pub fn added_resources<'a>(original: &FromOne<Resource>, now: &'a FromOne<Resource>) -> Option<&'a [Resource]> {
    now.as_slice().strip_prefix(original.as_slice())
}

/// 그림을 가리키는 채우기와 글머리표를 뺀 모양 표와, 뺀 수
pub fn without_images(styles: &Styles) -> (Styles, usize) {
    let mut styles = styles.clone();
    let mut count = 0;
    let fills = (1..).map_while(|id| styles.border_fills.get(id).map(|fill| (id, fill.fill.image.is_some())));
    let fills: Vec<u32> = fills.filter(|(_, has)| *has).map(|(id, _)| id).collect();
    for id in fills {
        if let Some(fill) = styles.border_fills.get_mut(id) {
            (fill.fill.image, count) = (None, count + 1);
        }
    }
    let bullets = (1..).map_while(|id| styles.bullets.get(id).map(|bullet| (id, bullet.image.is_some())));
    let bullets: Vec<u32> = bullets.filter(|(_, has)| *has).map(|(id, _)| id).collect();
    for id in bullets {
        if let Some(bullet) = styles.bullets.get_mut(id) {
            (bullet.image, count) = (None, count + 1);
        }
    }
    (styles, count)
}

/// 저장 보고에서 문단을 부르는 말. "구역 1 문단 3 안의 2번째 글 문단 1"처럼 바깥에서 안으로 적는다.
pub fn place(path: &ParagraphPath) -> String {
    match path.owner() {
        Some((owner, list)) => format!(
            "{} 안의 {}번째 글 문단 {}",
            place(&owner.path),
            list + 1,
            path.index() + 1
        ),
        None => format!("구역 {} 문단 {}", path.section() + 1, path.index() + 1),
    }
}

/// 파일에 함께 적는 미리보기 글. 한글처럼 문단과 표의 줄을 줄바꿈으로 나누고(합친 칸이 걸친 줄은 잇는다) 표의 칸과 글상자의 글은 `<글>`로 적으며, 빈 줄은 하나까지만 두고 각주는 뺀다.
///
/// 성진: 한글이 적은 것과 처음부터 끝까지 같은 문서는 절반쯤이다. 나머지는 개체가 끼는 차례나 빈 줄 하나가 다르다. 찾기와 목록 화면에 쓰는 글이라 그대로 둔다.
pub fn preview(document: &Document) -> String {
    /// 한글이 적는 가장 긴 길이(UTF-16 단위)
    const LIMIT: usize = 1023;
    const LINE: &str = "\r\n";
    fn write(paragraph: &Paragraph, body: bool, out: &mut String) {
        let mut controls = paragraph.controls().peekable();
        let mut at = 0;
        for character in char::decode_utf16(paragraph.units().iter().copied()) {
            let character = character.unwrap_or(char::REPLACEMENT_CHARACTER);
            let control = controls.next_if(|(place, _)| *place == at);
            at += character.len_utf16();
            let Some((_, control)) = control else {
                let blank = character.is_control() || character.is_whitespace();
                out.push(if blank { ' ' } else { character });
                continue;
            };
            let shown = |role| matches!(role, ListRole::Cell | ListRole::TextBox);
            let cells = control.table.iter().flat_map(|table| &table.cells).map(Some);
            let mut cells = cells.chain(std::iter::repeat(None));
            let mut filled = 0;
            for list in control.lists.iter().filter(|list| shown(list.role)) {
                if let Some(cell) = cells.next().flatten() {
                    // 앞줄의 칸들이 모두 이 줄 앞에서 끝났을 때만 줄을 바꾼다.
                    if body && cell.row > 0 && cell.row == filled {
                        out.push_str(if out.ends_with(LINE) { "" } else { LINE });
                        filled = u16::MAX;
                    }
                    let end = cell.row.saturating_add(cell.row_span);
                    filled = if filled == u16::MAX { end } else { filled.max(end) };
                }
                out.push('<');
                for (index, inside) in list.paragraphs.iter().enumerate() {
                    if index > 0 {
                        out.push(' ');
                    }
                    write(inside, false, out);
                }
                out.push('>');
            }
            if body && control.kind == ControlKind::Table && at < paragraph.len() {
                out.push_str(LINE);
            }
        }
    }
    let mut out = String::new();
    for (_, paragraph) in document.paragraphs() {
        write(paragraph, true, &mut out);
        if !out.ends_with("\r\n\r\n") {
            out.push_str(LINE);
        }
        // 글자마다 많아야 네 바이트이므로 이만큼이면 넉넉하다.
        if out.len() > LIMIT * 4 {
            break;
        }
    }
    let mut units = 0;
    let end = out.char_indices().find(|(_, character)| {
        units += character.len_utf16();
        units > LIMIT
    });
    let end = end.map_or(out.len(), |(at, _)| at);
    out.truncate(end);
    out
}
