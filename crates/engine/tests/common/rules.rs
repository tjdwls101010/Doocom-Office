//! 어느 명령을 불러도 지켜야 하는 문서의 구조 규칙

use doocom_model::{
    document::Document,
    field::FieldKind,
    object::{Object, ShapeKind},
    paragraph::{Control, ControlKind, DEEPEST, Inline, ListRole, Paragraph, Setting, has_inline},
    position::ParagraphPath,
    source_token::SourceToken,
    style::{Heading, StyleId, Styles},
};
use std::{
    collections::{BTreeSet, HashSet},
    sync::Arc,
};

/// 어긴 것들. 파일이 처음부터 어긴 것과 견주도록 자리는 빼고 규칙의 이름만 준다.
pub fn broken(document: &Document) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if document.sections.is_empty() {
        out.insert("구역이 없다".to_owned());
    }
    if document.sections.iter().any(|own| own.paragraphs.is_empty()) {
        out.insert("빈 구역".into());
    }
    let mut seen = HashSet::new();
    let lists = document.every_paragraph().flat_map(|(_, own)| own.controls());
    let lists = lists.flat_map(|(_, own)| &own.lists).map(|own| &own.paragraphs);
    let mut lists = document.sections.iter().map(|own| &own.paragraphs).chain(lists);
    if !lists.all(|own| pairs(own.iter(), &mut seen)) {
        out.insert("짝을 잃은 표시".into());
    }
    let marks = document.every_paragraph().flat_map(|(_, own)| own.controls());
    let names = marks.filter_map(|(_, own)| match &own.setting {
        Some(Setting::Bookmark(name)) => Some(name),
        Some(Setting::Field(own)) if own.kind == FieldKind::Bookmark => Some(&own.name),
        _ => None,
    });
    let names: Vec<_> = names.collect();
    if names.iter().collect::<HashSet<_>>().len() < names.len() {
        out.insert("이름이 같은 책갈피".into());
    }
    for (path, paragraph) in document.every_paragraph() {
        check(&path, paragraph, document, &mut out);
    }
    styles(&document.styles, &mut out);
    out
}

fn check(path: &ParagraphPath, own: &Paragraph, document: &Document, out: &mut BTreeSet<String>) {
    let styles = &document.styles;
    let mut need = |ok: bool, rule: &str| {
        if !ok {
            out.insert(rule.to_owned());
        }
    };
    let inlines = own.units().iter().filter(|unit| has_inline(**unit)).count();
    need(inlines == own.inlines().len(), "글자 속의 표시와 컨트롤의 짝");
    need(
        own.shapes().iter().all(|run| styles.char_shape(run.shape).is_some()),
        "없는 글자 모양",
    );
    need(
        own.shapes()[0].start == 0 && own.shapes().windows(2).all(|pair| pair[0].start < pair[1].start),
        "글자 모양의 차례",
    );
    need(
        own.shapes().iter().all(|run| run.start <= own.len()),
        "글 밖의 글자 모양",
    );
    need(styles.para_shape(own.para_shape).is_some(), "없는 문단 모양");
    need(named(styles, own.style), "없는 스타일");
    need(!path.is_body() || own.nesting() <= DEEPEST, "너무 깊은 겹");
    for (_, control) in own.controls() {
        let style = match &control.setting {
            Some(Setting::CharStyle(id)) => *id,
            Some(Setting::Ruby(own)) => own.style,
            _ => StyleId(0),
        };
        need(named(styles, style), "없는 글자 스타일");
        need(
            control.lists.iter().all(|list| !list.paragraphs.is_empty()),
            "문단이 없는 글",
        );
        let border =
            |id: Option<doocom_model::style::BorderFillId>| id.is_none_or(|id| styles.border_fills.get(id.0).is_some());
        if let Some(table) = &control.table {
            need(table.problem().is_none(), "표의 격자");
            let cells = control
                .lists
                .iter()
                .take_while(|list| list.role == ListRole::Cell)
                .count();
            need(cells == table.cells.len(), "칸과 글의 짝");
            need(
                border(table.border_fill) && table.cells.iter().all(|cell| border(cell.border_fill)),
                "없는 테두리",
            );
            need(
                table.zones.iter().all(|own| {
                    own.first_row <= own.last_row
                        && own.last_row < table.rows
                        && own.first_column <= own.last_column
                        && own.last_column < table.columns
                }),
                "표를 벗어난 영역",
            );
        }
        let captions = control
            .lists
            .iter()
            .filter(|list| list.role == ListRole::Caption)
            .count();
        let framed = control.frame.as_ref().is_some_and(|frame| frame.caption.is_some());
        need(captions <= 1 && (captions == 1) == framed, "캡션의 틀과 글의 짝");
        need(resources(control, document), "없는 그림");
        if let Some(Object::Shape(shape)) = control.object.as_deref()
            && let Some(text) = &shape.text
        {
            let list = text.list.map(|list| control.lists.get(list).map(|list| list.role));
            need(list.is_none_or(|role| role == Some(ListRole::TextBox)), "글상자의 글");
        }
    }
    // 섹션 설정은 첫 문단의 것이다.
    let starts = own.inlines().iter().any(
        |inline| matches!(inline, Inline::Control(c) if c.kind == doocom_model::paragraph::ControlKind::SectionStart),
    );
    need(!starts || path.is_body() && path.index() == 0, "가운데 낀 구역 설정");
}

/// 짝의 시작마다 끝이 하나, 끝마다 시작이 하나 같은 목록의 뒤쪽에 있다. 한쪽만 남으면 어디까지인지 알 수 없는 영역이 된다.
fn pairs<'d>(own: impl Iterator<Item = &'d Arc<Paragraph>>, seen: &mut HashSet<SourceToken>) -> bool {
    let mut open = HashSet::new();
    for control in own.flat_map(|own| own.controls()).map(|(_, own)| own) {
        let Some(pair) = control.pair else {
            if matches!(control.kind, ControlKind::FieldBegin | ControlKind::FieldEnd) {
                return false;
            }
            continue;
        };
        let fits = match control.begins_pair() {
            true => seen.insert(pair) && open.insert(pair),
            false => open.remove(&pair),
        };
        if !fits {
            return false;
        }
    }
    open.is_empty()
}

fn named(styles: &Styles, id: StyleId) -> bool {
    styles.named.is_empty() || styles.named.len() > id.0 as usize
}

fn resources(control: &Control, document: &Document) -> bool {
    let Some(Object::Shape(shape)) = control.object.as_deref() else {
        return true;
    };
    match &shape.kind {
        ShapeKind::Picture(own) => own
            .image
            .is_none_or(|image| document.resources.get(image.resource.0).is_some()),
        _ => true,
    }
}

fn styles(styles: &Styles, out: &mut BTreeSet<String>) {
    for shape in &styles.para_shapes {
        let known = match shape.heading {
            Heading::Number { numbering, .. } => styles.numberings.get(numbering.0).is_some(),
            Heading::Bullet { bullet, .. } => styles.bullets.get(bullet.0).is_some(),
            _ => true,
        };
        if !known {
            out.insert("없는 번호 목록".to_owned());
        }
        if !styles.tab_stops.is_empty() && styles.tab_stops(shape.tab_stops).is_none() {
            out.insert("없는 탭".to_owned());
        }
        if shape
            .border
            .fill
            .is_some_and(|id| styles.border_fills.get(id.0).is_none())
        {
            out.insert("없는 문단 테두리".to_owned());
        }
    }
    for own in &styles.named {
        let known = styles.para_shape(own.para_shape).is_some() && styles.char_shape(own.char_shape).is_some();
        if !known || !named(styles, own.next) {
            out.insert("스타일이 가리키는 것".to_owned());
        }
    }
}
