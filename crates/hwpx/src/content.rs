//! 컨트롤 하나의 내용. 종류마다의 모듈을 고르고, 적은 것이 모델과 같은 뜻인지 다시 읽어 견준다.

use crate::{
    equation, form, frame,
    header::ResourceNames,
    merge::{LIST, PLACE},
    setting,
    setup::{self, Definition},
    shape,
    shell::Shell,
    sub_list, table,
    xml::Element,
};
use doocom_model::{
    frame::Frame,
    object::{Object, Placing, Shape, ShapeKind, Step},
    paragraph::{Control, ControlKind, ListRole, Setting},
    style::BorderFillId,
    table::Table,
};

/// 컨트롤의 요소 하나에서 읽은 것. 안의 글은 따로 읽는다.
pub struct Content {
    pub kind: ControlKind,
    pub table: Option<Table>,
    pub frame: Option<Frame>,
    pub object: Option<Object>,
    pub setting: Option<Setting>,
}

/// 갈래(`switch`)는 앞의 갈래가 말하는 것이다. 한글은 차트를 새 형식과 옛 형식의 두 갈래로 적는다.
///
/// 성진: 두 갈래의 캡션을 따로 읽는다. 차트의 캡션을 고치면 옛 갈래는 옛 글로 남는다. 차트를 고치는 명령이 생기면 함께 맞춘다.
fn chosen(element: &Element) -> &Element {
    let mut branches = element.elements().filter(|_| element.name == "switch");
    let chosen = branches.find_map(|branch| branch.elements().next());
    chosen.unwrap_or(element)
}

fn kind(name: &str) -> ControlKind {
    match name {
        "secPr" => ControlKind::SectionStart,
        "colPr" => ControlKind::Columns,
        "tbl" => ControlKind::Table,
        "pic" | "container" | "ole" | "line" | "rect" | "ellipse" | "arc" | "polygon" | "curve" | "connectLine"
        | "textart" | "video" | "chart" | "unknownObject" => ControlKind::Shape,
        "equation" => ControlKind::Equation,
        "header" | "footer" => ControlKind::HeaderFooter,
        "footNote" | "endNote" => ControlKind::Note,
        "autoNum" | "newNum" => ControlKind::Number,
        "pageNum" | "pageHiding" => ControlKind::PageNumber,
        "pageNumCtrl" => ControlKind::PageNumber,
        "bookmark" | "indexmark" => ControlKind::Bookmark,
        "compose" => ControlKind::Overlap,
        "dutmal" => ControlKind::Ruby,
        "hiddenComment" => ControlKind::HiddenComment,
        "fieldBegin" => ControlKind::FieldBegin,
        "fieldEnd" => ControlKind::FieldEnd,
        "btn" | "radioBtn" | "checkBtn" | "comboBox" | "listBox" | "edit" | "scrollBar" => ControlKind::Form,
        "markpenBegin" | "markpenEnd" | "insertBegin" | "insertEnd" | "deleteBegin" | "deleteEnd" | "titleMark" => {
            ControlKind::Mark
        }
        _ => ControlKind::Other,
    }
}

/// `lists`는 글 목록마다의 구실과 첫 문단이 시작하는 자리다.
pub fn read(element: &Element, names: &ResourceNames, lists: &[(ListRole, usize)]) -> Content {
    // 칸과 글 목록의 짝이 앞에서부터 하나씩 맞지 않는 깨진 표는 글만 다룬다.
    let cells = lists.iter().take_while(|(role, _)| *role == ListRole::Cell).count();
    let texts = lists.iter().filter(|(role, _)| *role == ListRole::Cell).count();
    let table = (element.name == "tbl").then(|| table::read(element));
    let chosen = chosen(element);
    let kind = kind(&chosen.name);
    let object = match kind {
        ControlKind::Shape => {
            let starts: Vec<usize> = lists.iter().map(|(_, start)| *start).collect();
            shape::read(element, names, &starts).map(Object::Shape)
        }
        ControlKind::Equation => Some(Object::Equation(equation::read(element))),
        ControlKind::Form => form::read(element).map(Object::Form),
        _ => None,
    };
    Content {
        kind,
        table: table.filter(|table| table.cells.len() == cells && cells == texts),
        frame: if kind.is_object() { frame::read(chosen) } else { None },
        object,
        setting: setting::read(chosen),
    }
}

/// 요소에 적혔지만 모델에 담지 않는 것과, 표의 칸에 있는 것이면 그 칸의 순번
pub fn unmodeled(element: &Element) -> Vec<(Option<usize>, &'static str)> {
    let whole = |found: Vec<&'static str>| found.into_iter().map(|name| (None, name));
    match kind(&chosen(element).name) {
        ControlKind::SectionStart => whole(setup::unmodeled(element)).collect(),
        ControlKind::Table => {
            let own = whole(frame::unmodeled(element));
            own.chain(table::unmodeled(element)).collect()
        }
        ControlKind::Shape => whole(shape::unmodeled(element)).collect(),
        ControlKind::Equation => whole(frame::unmodeled(element)).collect(),
        _ => whole(sub_list::unmodeled(element).into_iter().collect()).collect(),
    }
}

/// 원본 없이 모델만으로 쓸 수 있는가. 구역 정의는 `Section`의 값까지 있어야 해서 부르는 쪽이 정한다.
pub fn is_whole(control: &Control) -> bool {
    match (control.kind, &control.setting, control.object.as_deref()) {
        (ControlKind::Table, ..) => {
            let cells = control.lists.iter().filter(|list| list.role == ListRole::Cell).count();
            let same = |table: &Table| table.cells.len() == cells && table.rows > 0 && cells > 0;
            control.table.as_deref().is_some_and(same) && control.frame.is_some()
        }
        (ControlKind::Shape, _, Some(Object::Shape(own))) => own.kind != ShapeKind::Unknown && control.frame.is_some(),
        (ControlKind::Equation, _, Some(Object::Equation(_))) => control.frame.is_some(),
        (ControlKind::Columns, Some(Setting::Columns(_)), _) => true,
        (ControlKind::HeaderFooter, Some(Setting::HeaderFooter(_)), _) => true,
        (ControlKind::Note, Some(Setting::Note(_)), _) => true,
        (ControlKind::Number, Some(Setting::AutoNumber(_) | Setting::NewNumber(_)), _) => true,
        (ControlKind::PageNumber, Some(Setting::PageNumber(_) | Setting::Hidden(_) | Setting::PageParity(_)), _) => {
            true
        }
        (ControlKind::Form, _, Some(Object::Form(_))) => control.frame.is_some(),
        (ControlKind::FieldBegin, Some(Setting::Field(_)), _) => true,
        (ControlKind::Bookmark, Some(Setting::Bookmark(_) | Setting::IndexMark { .. }), _) => true,
        (ControlKind::Overlap, Some(Setting::Overlap(_)), _) => true,
        (ControlKind::Ruby, Some(Setting::Ruby(_)), _) => true,
        (ControlKind::HiddenComment, Some(Setting::HiddenComment), _) => true,
        (ControlKind::Mark, Some(Setting::TitleMark { .. }), _) => true,
        _ => false,
    }
}

/// 새 요소가 `run` 안에 바로 놓이는가. 아니면 `ctrl`에 싼다.
pub fn stands_alone(kind: ControlKind) -> bool {
    use ControlKind::*;
    matches!(kind, SectionStart | Table | Shape | Equation | Form | Overlap | Ruby)
}

/// 이 형식이 늘 적는 것을 채운 컨트롤: 도형의 고유 번호와, 놓는 차례의 짝. `old`는 같은 컨트롤의 원본이고, 거기서 이미 비어 있던 것은 그대로 둔다.
pub fn completed(control: &Control, old: Option<&Control>, id: &mut dyn FnMut() -> u32) -> Control {
    fn shape(own: &mut Shape, old: Option<&Shape>, id: &mut dyn FnMut() -> u32) {
        if own.id == 0 && old.is_none() {
            own.id = id();
        }
        // 한글은 옮기거나 늘이지 않은 개체에도 항등 행렬의 짝 하나를 적는다.
        if own.placing.steps().is_empty() && old.is_none() {
            let one = Placing::new(own.placing.shift(), vec![Step::default()]);
            own.placing = one.unwrap_or_default();
        }
        if let ShapeKind::Group(children) = &mut own.kind {
            let olds: &[Shape] = match old.map(|own| &own.kind) {
                Some(ShapeKind::Group(olds)) => olds,
                _ => &[],
            };
            for (at, child) in children.iter_mut().enumerate() {
                let same = olds.iter().find(|own| own.id != 0 && own.id == child.id);
                shape(child, same.or(olds.get(at).filter(|own| own.id == child.id)), id);
            }
        }
    }
    let mut control = control.clone();
    if let Some(Object::Shape(own)) = control.object.as_deref_mut() {
        let old = match old.and_then(|own| own.object.as_deref()) {
            Some(Object::Shape(old)) => Some(old),
            _ => None,
        };
        shape(own, old, id);
    }
    control
}

/// 컨트롤의 요소 하나. `definition`은 구역 정의일 때 그 구역의 값과 바탕쪽 파트의 이름들이다.
pub fn write(shell: &mut Shell, control: &Control, definition: Option<(&Definition, &[String])>) {
    if let Some((own, masters)) = definition {
        return setup::write(shell, own, masters);
    }
    let frame = control.frame.as_deref();
    match (control.table.as_deref(), control.object.as_deref(), &control.setting) {
        (Some(table), ..) => {
            if let Some(frame) = frame {
                table::write(shell, table, frame);
            }
        }
        (_, Some(Object::Shape(own)), _) => shape::write(shell, own, frame, 0),
        (_, Some(Object::Equation(own)), _) => equation::write(shell, own, frame),
        (_, Some(Object::Form(own)), _) => form::write(shell, own, frame),
        (.., Some(own)) => setting::write(shell, own),
        // 내용은 모르고 자리만 아는 개체(목록 상자, 스크롤 막대 등). 원본에 얹어서 그 자리를 고치는 데만 쓴다.
        _ => {
            let attributes = frame::attributes(frame, shell.id, "NONE");
            shell.element_of("hp:object", &attributes, |shell| {
                if let Some(frame) = frame {
                    frame::write_place(shell, frame);
                    frame::write_caption(shell, frame, 0);
                }
            });
        }
    }
}

/// 적은 요소를 다시 읽어, 모델과 달라진 것들의 이름을 준다. 이 형식에 없는 값이 조용히 다른 값이 되지 않게 한다. `no_border`는 테두리가 없을 때 대신 가리킨 것이다.
pub fn differences(
    written: &Element,
    control: &Control,
    names: &ResourceNames,
    no_border: BorderFillId,
) -> Vec<&'static str> {
    let mut starts: Vec<(ListRole, usize)> = control.lists.iter().map(|list| (list.role, usize::MAX)).collect();
    for place in written.descendants().filter(|own| own.name == PLACE) {
        if let Some(at) = place.attribute(LIST).and_then(|own| own.parse::<usize>().ok())
            && let Some(start) = starts.get_mut(at)
        {
            // 차트의 두 갈래가 캡션 하나를 함께 쓰기도 한다.
            start.1 = start.1.min(place.range.start);
        }
    }
    let own = read(written, names, &starts);
    let again = Control {
        kind: control.kind,
        pair: None,
        source: None,
        lists: vec![],
        table: own.table.map(Box::new),
        frame: own.frame.map(Box::new),
        object: own.object.map(Box::new),
        setting: if control.kind == ControlKind::SectionStart {
            control.setting.clone()
        } else {
            own.setting
        },
    };
    let expected = without_border(control, no_border);
    expected.changed_settings(&without_border(&again, no_border))
}

/// 보이지 않는 테두리를 가리키는 것과 테두리가 없는 것은 같은 뜻이다. 그림의 효과는 쓰는 쪽이 따로 알리므로 뺀다. 양식 개체의 요소에는 글을 피하는 방식과 겹치는 차례가 없고, 글자처럼 취급하면 쓰이지도 않는다.
fn without_border(control: &Control, no_border: BorderFillId) -> Control {
    fn clear_effects(shape: &mut Shape) {
        match &mut shape.kind {
            ShapeKind::Picture(picture) => picture.has_effects = false,
            ShapeKind::Group(children) => children.iter_mut().for_each(clear_effects),
            _ => {}
        }
    }
    let mut own = Control {
        lists: vec![],
        ..control.clone()
    };
    if let Some(table) = own.table.as_deref_mut() {
        let borders = table.cells.iter_mut().map(|cell| &mut cell.border_fill);
        let borders = borders.chain(table.zones.iter_mut().map(|zone| &mut zone.border_fill));
        for border in borders.chain([&mut table.border_fill]) {
            *border = border.filter(|id| *id != no_border);
        }
    }
    if let Some(Object::Shape(shape)) = own.object.as_deref_mut() {
        clear_effects(shape);
    }
    if let (Some(Object::Form(_)), Some(frame)) = (own.object.as_deref(), own.frame.as_deref_mut())
        && frame.as_character
    {
        (frame.wrap, frame.flow, frame.z_order) = Default::default();
    }
    own
}
