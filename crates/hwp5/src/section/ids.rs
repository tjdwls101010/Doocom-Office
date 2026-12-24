use super::Source;
use crate::frame;
use doocom_model::{
    document::{Document, Section},
    object::{Object, Shape, ShapeKind},
    paragraph::Paragraph,
    source_token::SourceToken,
};
use std::collections::{HashMap, HashSet};

/// 개체 컨트롤의 번호는 그 개체 요소의 번호에 이만큼을 더한 것이다. 번호가 둘 다 있는 개체 4,765개 가운데 4,328개가 그렇다.
const CONTROL_OFFSET: u32 = 0x3FFF_FFFF;
/// 새 번호가 시작하는 곳. 더한 번호가 겹치지 않게 `CONTROL_OFFSET`보다 작다.
const FIRST: u32 = 0x1000_0000;

/// 문서 안에서 겹치지 않는 새 번호를 준다. 지금 쓰이는 번호는 처음 물을 때 한 번 모은다.
#[derive(Default)]
pub struct Ids {
    used: Option<HashSet<u32>>,
    issued: u32,
    seen_controls: HashSet<SourceToken>,
    seen_shapes: HashSet<u32>,
    remap: HashMap<u32, u32>,
}

impl Ids {
    pub fn issue(&mut self, document: &Document, source: &Source) -> u32 {
        let used = self.used.get_or_insert_with(|| used(document, source));
        let is_free = |id: &u32| !used.contains(id) && !used.contains(&of_control(*id));
        let next = FIRST + self.issued;
        let id = (next..CONTROL_OFFSET).find(is_free).unwrap_or(next);
        used.insert(id);
        used.insert(of_control(id));
        self.issued = id + 1 - FIRST;
        id
    }

    /// 이 원본 컨트롤을 처음 적는가. 둘째부터는 복사본이라 새 번호를 준다.
    pub fn mark_control(&mut self, token: SourceToken) -> bool {
        self.seen_controls.insert(token)
    }

    /// 고치지 않고 옮긴 도형의 번호를 기록해 둔다.
    pub fn mark_shape(&mut self, shape: &Shape) {
        if shape.id != 0 {
            self.seen_shapes.insert(shape.id);
        }
        if let ShapeKind::Group(children) = &shape.kind {
            children.iter().for_each(|own| self.mark_shape(own));
        }
    }

    /// 고치지 않고 그대로 둔 구역의 컨트롤과 도형 번호를 기록한다.
    pub fn mark_section(&mut self, section: &Section) {
        fn visit(ids: &mut Ids, paragraph: &Paragraph) {
            for (_, control) in paragraph.controls() {
                if let Some(token) = control.source {
                    ids.seen_controls.insert(token);
                }
                if let Some(Object::Shape(shape)) = control.object.as_deref() {
                    ids.mark_shape(shape);
                }
                for list in &control.lists {
                    list.paragraphs.iter().for_each(|own| visit(ids, own));
                }
            }
        }
        section.paragraphs.iter().for_each(|own| visit(self, own));
    }

    /// 같은 번호가 이미 쓰였거나 복사본이면 새 번호를 주고, 묶음과 연결선이 가리키는 번호도 따라 바꾸어 준다.
    pub fn dedup_shape(&mut self, shape: &mut Shape, duplicated: bool, document: &Document, source: &Source) {
        fn assign(
            ids: &mut Ids,
            shape: &mut Shape,
            duplicated: bool,
            document: &Document,
            source: &Source,
            local: &mut HashMap<u32, u32>,
        ) {
            if shape.id != 0 && (duplicated || !ids.seen_shapes.insert(shape.id)) {
                let fresh = ids.issue(document, source);
                local.insert(shape.id, fresh);
                ids.remap.insert(shape.id, fresh);
                ids.seen_shapes.insert(fresh);
                shape.id = fresh;
            }
            if let ShapeKind::Group(children) = &mut shape.kind {
                for child in children {
                    assign(ids, child, duplicated, document, source, local);
                }
            }
        }
        fn relink(shape: &mut Shape, map: &HashMap<u32, u32>) {
            match &mut shape.kind {
                ShapeKind::Connector { start, end, .. } => {
                    for joint in [start, end] {
                        if let Some(link) = &mut joint.to
                            && let Some(&mapped) = map.get(&link.shape)
                        {
                            link.shape = mapped;
                        }
                    }
                }
                ShapeKind::Group(children) => children.iter_mut().for_each(|own| relink(own, map)),
                _ => {}
            }
        }
        let mut local = HashMap::new();
        assign(self, shape, duplicated, document, source, &mut local);
        if duplicated {
            relink(shape, &self.remap);
        } else if !local.is_empty() {
            relink(shape, &local);
        }
    }
}

/// 개체 요소의 번호가 `id`인 개체의 컨트롤에 적을 번호
pub fn of_control(id: u32) -> u32 {
    id.wrapping_add(CONTROL_OFFSET)
}

fn used(document: &Document, source: &Source) -> HashSet<u32> {
    fn collect(shape: &Shape, out: &mut HashSet<u32>) {
        out.insert(shape.id);
        if let ShapeKind::Group(children) = &shape.kind {
            children.iter().for_each(|own| collect(own, out));
        }
    }
    let mut out = HashSet::new();
    for (_, paragraph) in document.every_paragraph() {
        for (_, control) in paragraph.controls() {
            if let Some(Object::Shape(shape)) = control.object.as_deref() {
                collect(shape, &mut out);
            }
        }
    }
    for (token, inline) in &source.inlines {
        let header = source.stream_of(*token).map(|stream| &stream[inline.records.clone()]);
        // 레코드 머리 4바이트 뒤가 컨트롤 머리의 내용이다. 개체의 머리는 긴 꼴로 적을 만큼 길지 않다.
        let id = header.and_then(|own| frame::id(own.get(4..)?));
        out.extend(id.filter(|_| inline.control.frame.is_some()));
    }
    out
}
