use crate::xml::Element;
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    style::{BorderFillId, Wrap},
    table::{Cell, CellAlignment, Sides, Table, TableBreak, TextDirection, Zone},
};

/// `tbl` 요소의 틀
pub fn read(element: &Element) -> Table {
    let cells = element
        .elements()
        .filter(|e| e.name == "tr")
        .flat_map(Element::elements);
    let zones = element.child("cellzoneList").into_iter().flat_map(Element::elements);
    Table {
        rows: element.number("rowCnt"),
        columns: element.number("colCnt"),
        cells: cells.filter(|e| e.name == "tc").map(cell).collect(),
        spacing: HwpUnit(element.number("cellSpacing")),
        padding: element.child("inMargin").map(sides).unwrap_or_default(),
        border_fill: border_fill(element),
        zones: zones.filter(|e| e.name == "cellzone").map(zone).collect(),
        // 이름은 표에서 본 것이다. `TABLE`이 칸 사이에서만, `CELL`이 칸 안에서도 나눈다.
        page_break: match element.attribute("pageBreak") {
            Some("CELL") => TableBreak::InsideCells,
            Some("TABLE") => TableBreak::BetweenCells,
            _ => TableBreak::None,
        },
        repeat_header: element.flag("repeatHeader"),
        fixed: element.flag("noAdjust"),
    }
}

fn cell(element: &Element) -> Cell {
    let of = |child: &str, name: &str| element.child(child).map_or(0, |e| e.number(name));
    let length = |name: &str| HwpUnit(element.child("cellSz").map_or(0, |e| e.number(name)));
    let list = element.child("subList");
    Cell {
        row: of("cellAddr", "rowAddr"),
        column: of("cellAddr", "colAddr"),
        row_span: of("cellSpan", "rowSpan").max(1),
        column_span: of("cellSpan", "colSpan").max(1),
        width: length("width"),
        height: length("height"),
        padding: element.child("cellMargin").map(sides).unwrap_or_default(),
        own_padding: element.flag("hasMargin"),
        border_fill: border_fill(element),
        vertical_alignment: vertical_alignment(list),
        wrap: wrap(list),
        direction: direction(list),
        header: element.flag("header"),
        protected: element.flag("protect"),
        editable: element.flag("editable"),
    }
}

/// `list`는 `subList`다. 글상자도 같은 속성을 쓴다.
pub fn vertical_alignment(list: Option<&Element>) -> CellAlignment {
    match list.and_then(|e| e.attribute("vertAlign")) {
        Some("CENTER") => CellAlignment::Center,
        Some("BOTTOM") => CellAlignment::Bottom,
        _ => CellAlignment::Top,
    }
}

pub fn wrap(list: Option<&Element>) -> Wrap {
    match list.and_then(|e| e.attribute("lineWrap")) {
        Some("SQUEEZE") => Wrap::Squeeze,
        Some("KEEP") => Wrap::Overflow,
        _ => Wrap::Break,
    }
}

pub fn direction(list: Option<&Element>) -> TextDirection {
    match list.and_then(|e| e.attribute("textDirection")) {
        Some("VERTICAL") => TextDirection::Vertical,
        Some("VERTICALALL") => TextDirection::VerticalUpright,
        _ => TextDirection::Horizontal,
    }
}

fn zone(element: &Element) -> Zone {
    Zone {
        first_row: element.number("startRowAddr"),
        first_column: element.number("startColAddr"),
        last_row: element.number("endRowAddr"),
        last_column: element.number("endColAddr"),
        border_fill: border_fill(element),
    }
}

pub fn sides(element: &Element) -> Sides {
    let length = |name: &str| HwpUnit(element.number(name));
    Sides {
        left: length("left"),
        right: length("right"),
        top: length("top"),
        bottom: length("bottom"),
    }
}

fn border_fill(element: &Element) -> Option<BorderFillId> {
    let id = element.number("borderFillIDRef");
    (id != 0).then_some(BorderFillId(id))
}
