//! 파일을 열고 저장할 때 형식 crate와 `engine`이 주고받는, 파일 형식에 매이지 않는 말들

use crate::{
    document::{Document, Section},
    object::{Embedded, Object, Shape, ShapeKind},
    paragraph::{Control, ControlKind, Inline, ListRole, Paragraph, has_inline},
    position::ParagraphPath,
    resource::{Resource, ResourceData},
    section_setup::SectionSetup,
    source_token::SourceToken,
    stored_layout::SettledLayout,
    style::{Fill, FromOne, ResourceId, Styles},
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

/// 매크로에 사용자가 적은 것이 하나도 없는가. 한글은 빈 문서에도 문서를 가리키는 변수 둘과, 설명만 든 빈 함수를 적어 둔다.
pub fn is_idle_macro(text: &str) -> bool {
    text.lines().all(|line| {
        let line = line.trim();
        let declared = line.strip_prefix("var ").and_then(|own| own.split_once(" = "));
        let declares =
            declared.is_some_and(|(_, value)| matches!(value, "XHwpDocuments;" | "Documents.Active_XHwpDocument;"));
        let named = line.strip_prefix("function ").and_then(|own| own.strip_suffix("()"));
        let opens = named.is_some_and(|own| own.chars().all(|c| c.is_alphanumeric() || c == '_'));
        line.is_empty() || line.starts_with("//") || matches!(line, "{" | "}") || declares || opens
    })
}

/// 목록에서 글 속의 컨트롤을 적는 이름의 앞부분
pub const CONTROL: &str = "컨트롤 ";

/// 원본의 문서 전체 설정과 다를 때 저장 보고에 적는 말. 새로 쓰는 문서에는 그대로 담긴다.
///
/// 성진: 원본이 있는 문서에는 바뀐 값을 고쳐 넣지 않는다. 이 설정을 바꾸는 명령을 넣을 때 두 형식이 고쳐 적게 한다.
pub const CHANGED_SETUP: &str = "바뀐 문서 전체의 설정";

/// 저장하면서 원본의 것들이 어떻게 됐는지
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveReport {
    /// 원본 바이트 그대로 둔 것의 수
    pub preserved: usize,
    /// 뜻을 지키며 새로 쓴 것
    pub rewritten: Vec<String>,
    /// 사용자가 지웠거나 문서의 어디에서도 쓰지 않아 없어진 것
    pub removed: Vec<String>,
    /// 담지 못해 없어진 것. 비어 있지 않으면 사용자에게 알리고 허락을 받아야 한다.
    pub lost: Vec<String>,
}

/// 원본이 없는 문서를 `blank`(같은 모양 표와 구역 수로 만든 빈 문서)에 얹은 것과, 그러면서 잃은 것
///
/// 구역 정의와 단 설정은 모델의 값을 그대로 두고 빈 문서의 것을 원본으로 삼는다. 없으면 빈 문서의 것을 놓는다. 그러면 새 문서와 형식 바꾸기가 고친 문서의 저장과 같은 길을 지난다.
pub fn adopt(document: &Document, settled: &SettledLayout, blank: &Document) -> (Document, SettledLayout, Vec<String>) {
    let mut settled = settled.clone();
    let mut document = document.clone();
    for (index, (section, blank)) in document.sections.iter_mut().zip(&blank.sections).enumerate() {
        let own = Arc::make_mut(section);
        let blank_first = blank_paragraph(blank);
        let mut first = own
            .paragraphs
            .first()
            .map_or_else(|| blank_first.clone(), |p| Paragraph::clone(p));
        let kinds = [ControlKind::SectionStart, ControlKind::Columns];
        let defaults = kinds.map(|kind| find(&blank_first, kind).map(|(_, own)| own));
        for at in define(&mut first, defaults.iter().flatten()) {
            settled.shift(&ParagraphPath::body(index, 0), at);
        }
        for default in defaults.iter().flatten() {
            let place = find(&first, default.kind).map(|(at, _)| at);
            if let Some(control) = place.and_then(|at| first.control_mut(at)) {
                control.source = default.source;
            }
        }
        own.source = blank.source;
        // 아무것도 정하지 않은 새 문서에는 그 형식이 새 문서에 적는 값(쪽 테두리 등)을 쓴다.
        if own.setup == SectionSetup::default() {
            own.setup = blank.setup;
        }
        match own.paragraphs.first_mut() {
            Some(place) => *place = Arc::new(first),
            None => own.paragraphs.push(Arc::new(first)),
        }
    }
    (document, settled, vec![])
}

/// 구역의 첫 문단에 없는 정의(구역 정의와 단 설정)를 앞에 놓는다. 놓은 자리들을 놓은 차례로 돌려준다.
pub fn define<'a>(first: &mut Paragraph, definitions: impl IntoIterator<Item = &'a Arc<Control>>) -> Vec<usize> {
    let mut added = vec![];
    // 단 설정은 구역 정의의 바로 뒤에 둔다. 구역 정의가 맨 앞이 아닌 문서도 있다.
    let mut place = 0;
    for own in definitions {
        place = match find(first, own.kind) {
            Some((at, _)) => at + 1,
            None => {
                let shape = first.shape_at(place);
                first.insert_inline(place, Inline::Control(own.clone()), Some(shape));
                added.push(place);
                place + 1
            }
        };
    }
    added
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

/// 다른 형식으로 쓸 문서에서, 모양 표나 본문의 개체가 가리키는 것만 남기고 번호를 다시 매긴 것과 옮긴 그림의 수. 남은 것의 차례는 바뀌지 않는다. 내용을 모르는 그림은 가리키지 않게 한다. 가리키기만 남기면 없는 그림을 찾는 파일이 된다.
pub fn portable(document: &Document) -> (Document, usize) {
    let mut used = BTreeSet::new();
    map_resources(document, &mut |id| {
        used.insert(id);
        Some(id)
    });
    let known = |id: &ResourceId| {
        let own = document.resources.get(id.0);
        own.is_some_and(|own| matches!(own.data, ResourceData::New(_) | ResourceData::Linked(_)))
    };
    let kept: Vec<ResourceId> = used.into_iter().filter(known).collect();
    let resources: Vec<Resource> = kept
        .iter()
        .filter_map(|id| document.resources.get(id.0).cloned())
        .collect();
    let moved = resources
        .iter()
        .filter(|own| matches!(own.data, ResourceData::New(_)))
        .count();
    let renumbered = |id: ResourceId| kept.binary_search(&id).ok().map(|at| ResourceId(at as u32 + 1));
    let mut document = map_resources(document, &mut |id| renumbered(id));
    document.resources = Arc::new(resources.into());
    (document, moved)
}

/// 다른 형식으로 옮긴 그림 `moved`개를 뺀, 문서의 어디에서도 가리키지 않는 그림의 수. 한글이 지운 그림을 목록에 남겨 두기도 한다.
pub fn unused_resources(document: &Document, moved: usize) -> usize {
    let own = document.resources.as_slice().iter();
    let known = own.filter(|own| matches!(own.data, ResourceData::New(_))).count();
    known.saturating_sub(moved)
}

/// 본문의 개체들이 그림과 OLE와 차트를 가리키는 수. 모양 표의 것은 세지 않는다.
pub fn resources_in_body(document: &Document) -> usize {
    let paragraphs = document.sections.iter().flat_map(|section| &section.paragraphs);
    paragraphs.map(|own| resources_of(own).len()).sum()
}

/// 본문의 OLE 개체와 차트마다 `change`를 부른 문서
pub fn map_embedded(document: &Document, change: &mut dyn FnMut(&mut Embedded)) -> Document {
    fn visit(shape: &mut Shape, change: &mut dyn FnMut(&mut Embedded)) {
        match &mut shape.kind {
            ShapeKind::Embedded(own) => change(own),
            ShapeKind::Group(children) => children.iter_mut().for_each(|own| visit(own, change)),
            _ => {}
        }
    }
    let mut document = document.clone();
    map_shapes(&mut document, &mut |shape| visit(shape, change));
    document
}

/// 모양 표와 본문의 개체가 가리키는 번호마다 `change`를 불러 바꾼 문서. `None`이면 가리키지 않게 한다.
fn map_resources(document: &Document, change: &mut dyn FnMut(ResourceId) -> Option<ResourceId>) -> Document {
    let mut document = document.clone();
    if !document.styles.border_fills.as_slice().is_empty() || !document.styles.bullets.as_slice().is_empty() {
        let styles = Arc::make_mut(&mut document.styles);
        styles
            .border_fills
            .iter_mut()
            .for_each(|own| map_fill(&mut own.fill, change));
        for bullet in styles.bullets.iter_mut() {
            bullet.image = bullet.image.and_then(|mut image| {
                image.resource = change(image.resource)?;
                Some(image)
            });
        }
    }
    map_shapes(&mut document, &mut |shape| map_shape(shape, change));
    document
}

/// 본문의 맨 바깥 도형마다 `change`를 부른다. 도형이 없는 문단은 새로 만들지 않아야 원본과 같은 것으로 남는다.
fn map_shapes(document: &mut Document, change: &mut dyn FnMut(&mut Shape)) {
    for section in &mut document.sections {
        if section.paragraphs.iter().any(|own| has_shapes(own)) {
            map_list(&mut Arc::make_mut(section).paragraphs, change);
        }
    }
}

fn map_fill(fill: &mut Fill, change: &mut dyn FnMut(ResourceId) -> Option<ResourceId>) {
    fill.image = fill.image.and_then(|mut own| {
        own.image.resource = change(own.image.resource)?;
        Some(own)
    });
}

fn map_list(paragraphs: &mut [Arc<Paragraph>], change: &mut dyn FnMut(&mut Shape)) {
    for paragraph in paragraphs.iter_mut().filter(|own| has_shapes(own)) {
        let paragraph = Arc::make_mut(paragraph);
        let places: Vec<usize> = paragraph.controls().map(|(at, _)| at).collect();
        for at in places {
            let Some(control) = paragraph.control_mut(at) else {
                continue;
            };
            if let Some(Object::Shape(shape)) = control.object.as_deref_mut() {
                change(shape);
            }
            for list in &mut control.lists {
                map_list(&mut list.paragraphs, change);
            }
        }
    }
}

fn map_shape(shape: &mut Shape, change: &mut dyn FnMut(ResourceId) -> Option<ResourceId>) {
    map_fill(&mut shape.fill, change);
    match &mut shape.kind {
        ShapeKind::Picture(own) => {
            own.image = own.image.and_then(|mut image| {
                image.resource = change(image.resource)?;
                Some(image)
            });
        }
        ShapeKind::Embedded(own) => {
            own.resource = own.resource.and_then(&mut *change);
            own.chart = own.chart.and_then(&mut *change);
        }
        ShapeKind::Group(children) => children.iter_mut().for_each(|own| map_shape(own, change)),
        _ => {}
    }
}

/// 이 문단이나 그 안의 글에 도형이 있는가
fn has_shapes(paragraph: &Paragraph) -> bool {
    paragraph.controls().any(|(_, control)| {
        matches!(control.object.as_deref(), Some(Object::Shape(_)))
            || control
                .lists
                .iter()
                .any(|list| list.paragraphs.iter().any(|own| has_shapes(own)))
    })
}

/// 문단과 그 안의 문단들에 있는 개체가 가리키는 그림·OLE 개체·차트. 가리키는 자리마다 하나씩이다.
fn resources_of(paragraph: &Paragraph) -> Vec<ResourceId> {
    fn shape(own: &Shape, out: &mut Vec<ResourceId>) {
        out.extend(own.fill.image.map(|fill| fill.image.resource));
        match &own.kind {
            ShapeKind::Picture(own) => out.extend(own.image.map(|image| image.resource)),
            ShapeKind::Embedded(own) => out.extend(own.resource.into_iter().chain(own.chart)),
            ShapeKind::Group(children) => children.iter().for_each(|own| shape(own, out)),
            _ => {}
        }
    }
    let mut out = vec![];
    for (_, control) in paragraph.controls() {
        if let Some(Object::Shape(own)) = control.object.as_deref() {
            shape(own, &mut out);
        }
        let inside = control.lists.iter().flat_map(|list| &list.paragraphs);
        inside.for_each(|own| out.extend(resources_of(own)));
    }
    out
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

/// 그림 목록의 끝에 더하고 그 번호를 돌려준다. 다른 프로그램이 만든 문서는 목록에 없는 번호를 가리키기도 하는데, 그것이 새 그림의 번호가 되면 비어 있던 자리에 새 그림이 나타난다. 그래서 그런 것은 먼저 가리키지 않게 한다.
pub fn add_resource(document: &mut Document, own: Resource) -> ResourceId {
    let count = document.resources.as_slice().len();
    let is_missing = |id: ResourceId| id.0 as usize > count;
    let mut dangles = false;
    map_resources(document, &mut |id| {
        dangles |= is_missing(id);
        Some(id)
    });
    if dangles {
        *document = map_resources(document, &mut |id| (!is_missing(id)).then_some(id));
    }
    ResourceId(Arc::make_mut(&mut document.resources).push(own))
}

/// 원본의 그림 목록 뒤에 더한 것들. 원본의 것을 바꾸거나 뺐으면 `None`이다. 본문의 컨트롤이 번호나 이름으로 가리키고 있어 뺄 수 없다.
pub fn added_resources<'a>(original: &FromOne<Resource>, now: &'a FromOne<Resource>) -> Option<&'a [Resource]> {
    now.as_slice().strip_prefix(original.as_slice())
}

/// 그림을 가리키는 채우기와 글머리표의 수. 한글은 그림을 고르지 않은 그림 채우기도 0번을 가리키는 것으로 적는데, 거기에는 옮길 것이 없다.
pub fn images_in_styles(styles: &Styles) -> usize {
    let fills = styles.border_fills.as_slice().iter();
    let fills = fills.filter_map(|own| Some(own.fill.image?.image));
    let bullets = styles.bullets.as_slice().iter().filter_map(|own| own.image);
    fills.chain(bullets).filter(|own| own.resource != ResourceId(0)).count()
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

/// 저장 보고에서 문단을 부르는 말. "구역 1 문단 3의 5번째 글자 안의 2번째 글 문단 1"처럼 바깥에서 안으로 적는다. 한 문단에 글상자가 여럿일 수 있어, 어느 것의 안인지 놓인 글자 자리로 말한다.
pub fn place(path: &ParagraphPath) -> String {
    match path.owner() {
        Some((owner, list)) => format!(
            "{}의 {}번째 글자 안의 {}번째 글 문단 {}",
            place(&owner.path),
            owner.offset + 1,
            list + 1,
            path.index() + 1
        ),
        None => format!("구역 {} 문단 {}", path.section() + 1, path.index() + 1),
    }
}

/// 저장 보고에서 컨트롤 하나를 부르는 말. 문단에 구역·단 정의 말고도 컨트롤이 여럿이면 순번까지 적는다.
pub fn control_place(paragraph: &Paragraph, at: &crate::position::Position) -> String {
    let is_body = |kind| !matches!(kind, ControlKind::SectionStart | ControlKind::Columns);
    let own = paragraph
        .controls()
        .filter(|(_, control)| is_body(control.kind))
        .map(|(offset, _)| offset);
    let mut total = 0;
    let mut nth = None;
    for offset in own {
        if offset == at.offset {
            nth = Some(total);
        }
        total += 1;
    }
    match nth.filter(|_| total > 1) {
        Some(nth) => format!("{}의 {}번째 컨트롤", place(&at.path), nth + 1),
        None => place(&at.path),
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
