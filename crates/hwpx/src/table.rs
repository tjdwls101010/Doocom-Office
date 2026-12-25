//! 표의 틀과 칸

use crate::{
    frame::{self, sides, write_sides},
    header::{Names, bit, value},
    shell::{Shell, named},
    sub_list::{self, TextFrame},
    xml::{Attributes, Element, wrapped},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    frame::Frame,
    paragraph::ListRole,
    style::BorderFillId,
    table::{Cell, Label, Table, TableBreak, Zone},
    validate::{CellPlace, tiling_problem},
};

/// 이름은 표에서 본 것이다. `TABLE`이 칸 사이에서만, `CELL`이 칸 안에서도 나눈다.
const BREAKS: &Names<TableBreak> = &[
    ("NONE", TableBreak::None),
    ("TABLE", TableBreak::BetweenCells),
    ("CELL", TableBreak::InsideCells),
];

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
        page_break: value(BREAKS, element, "pageBreak").unwrap_or(TableBreak::None),
        repeat_header: element.flag("repeatHeader"),
        fixed: element.flag("noAdjust"),
        label: element.child("label").map(label),
    }
}

fn label(element: &Element) -> Label {
    Label {
        top: element.length("topmargin"),
        left: element.length("leftmargin"),
        width: element.length("boxwidth"),
        height: element.length("boxlength"),
        column_gap: element.length("boxmarginhor"),
        row_gap: element.length("boxmarginver"),
        columns: element.number("labelcols"),
        rows: element.number("labelrows"),
        // 용지의 방향과 같은 이름이다. HWP의 0이 `WIDELY`다.
        landscape: element.attribute("landscape") == Some("NARROWLY"),
        page_width: element.length("pagewidth"),
        page_height: element.length("pageheight"),
    }
}

fn write_label(shell: &mut Shell, own: &Label) {
    let attributes: Attributes<'_> = &[
        ("topmargin", &own.top.0),
        ("leftmargin", &own.left.0),
        ("boxwidth", &own.width.0),
        ("boxlength", &own.height.0),
        ("boxmarginhor", &own.column_gap.0),
        ("boxmarginver", &own.row_gap.0),
        ("labelcols", &own.columns),
        ("labelrows", &own.rows),
        ("landscape", &if own.landscape { "NARROWLY" } else { "WIDELY" }),
        ("pagewidth", &own.page_width.0),
        ("pageheight", &own.page_height.0),
    ];
    shell.leaf("hp:label", attributes);
}

fn cell(element: &Element) -> Cell {
    let of = |child: &str, name: &str| element.child(child).map_or(0, |e| e.number(name));
    let length = |name: &str| element.child("cellSz").map_or(HwpUnit::ZERO, |e| e.length(name));
    let text = sub_list::read(element.child("subList"));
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
        vertical_alignment: text.alignment,
        wrap: text.wrap,
        direction: text.direction,
        header: element.flag("header"),
        protected: element.flag("protect"),
        editable: element.flag("editable"),
        name: element.attribute("name").unwrap_or_default().to_owned(),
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

fn border_fill(element: &Element) -> Option<BorderFillId> {
    let id = element.number("borderFillIDRef");
    (id != 0).then_some(BorderFillId(id))
}

pub fn write(shell: &mut Shell, table: &Table, frame: &Frame) {
    let mut attributes = frame::attributes(Some(frame), shell.id, "TABLE");
    let border = shell.border(table.border_fill);
    let (rows, columns) = grid(table);
    attributes.extend([
        ("pageBreak", named(BREAKS, &table.page_break, "CELL").to_owned()),
        ("repeatHeader", bit(table.repeat_header).to_string()),
        ("rowCnt", rows.to_string()),
        ("colCnt", columns.to_string()),
        ("cellSpacing", table.spacing.0.to_string()),
        ("borderFillIDRef", border.to_string()),
        ("noAdjust", bit(table.fixed).to_string()),
    ]);
    let lists = shell
        .lists
        .iter()
        .enumerate()
        .filter(|(_, list)| list.role == ListRole::Cell);
    let mut lists = lists.map(|(at, _)| at);
    // 큰 표에서 줄마다 모든 칸을 훑지 않게 먼저 나눈다.
    let mut lines: Vec<Vec<(&Cell, Option<usize>)>> = vec![vec![]; rows.into()];
    for cell in &table.cells {
        let list = lists.next();
        if let Some(row) = lines.get_mut(usize::from(cell.row)) {
            row.push((cell, list));
        }
    }
    shell.element_of("hp:tbl", &attributes, |shell| {
        frame::write_place(shell, frame);
        frame::write_caption(shell, frame, 0);
        write_sides(shell, "hp:inMargin", table.padding);
        if !table.zones.is_empty() {
            shell.element("hp:cellzoneList", &[], |shell| {
                table.zones.iter().for_each(|zone| write_zone(shell, zone));
            });
        }
        for row in lines {
            shell.element("hp:tr", &[], |shell| {
                row.into_iter().for_each(|(cell, list)| write_cell(shell, cell, list));
            });
        }
        if let Some(label) = &table.label {
            write_label(shell, label);
        }
    });
}

/// 적을 줄과 열의 수. 칸들이 틀을 꼭 덮지 않는 깨진 표는 틀을 칸에 맞춘다. 틀이 달라졌다고 알려지고, 칸의 글은 남는다.
fn grid(table: &Table) -> (u16, u16) {
    let place = |own: &Cell| CellPlace {
        row: own.row.into(),
        column: own.column.into(),
        row_span: own.row_span.into(),
        column_span: own.column_span.into(),
    };
    let places: Vec<CellPlace> = table.cells.iter().map(place).collect();
    if tiling_problem(table.rows.into(), table.columns.into(), &places).is_none() {
        return (table.rows, table.columns);
    }
    let end = |at: u16, span: u16| at.saturating_add(span.max(1));
    let rows = table.cells.iter().map(|own| end(own.row, own.row_span)).max();
    let columns = table.cells.iter().map(|own| end(own.column, own.column_span)).max();
    rows.zip(columns).unwrap_or((table.rows, table.columns))
}

fn write_zone(shell: &mut Shell, zone: &Zone) {
    let attributes: Attributes<'_> = &[
        ("startRowAddr", &zone.first_row),
        ("startColAddr", &zone.first_column),
        ("endRowAddr", &zone.last_row),
        ("endColAddr", &zone.last_column),
        ("borderFillIDRef", &shell.border(zone.border_fill)),
    ];
    shell.leaf("hp:cellzone", attributes);
}

fn write_cell(shell: &mut Shell, cell: &Cell, list: Option<usize>) {
    let attributes: Attributes<'_> = &[
        ("name", &cell.name),
        ("header", &bit(cell.header)),
        ("hasMargin", &bit(cell.own_padding)),
        ("protect", &bit(cell.protected)),
        ("editable", &bit(cell.editable)),
        ("dirty", &0),
        ("borderFillIDRef", &shell.border(cell.border_fill)),
    ];
    let text = TextFrame {
        alignment: cell.vertical_alignment,
        wrap: cell.wrap,
        direction: cell.direction,
        ..TextFrame::default()
    };
    shell.element("hp:tc", attributes, |shell| {
        shell.list(text, list);
        shell.leaf("hp:cellAddr", &[("colAddr", &cell.column), ("rowAddr", &cell.row)]);
        let span: Attributes<'_> = &[("colSpan", &cell.column_span), ("rowSpan", &cell.row_span)];
        shell.leaf("hp:cellSpan", span);
        let size: Attributes<'_> = &[("width", &wrapped(cell.width)), ("height", &wrapped(cell.height))];
        shell.leaf("hp:cellSz", size);
        write_sides(shell, "hp:cellMargin", cell.padding);
    });
}

/// 모델에 담지 않는 것과, 칸의 것이면 그 칸의 순번
pub fn unmodeled(element: &Element) -> Vec<(Option<usize>, &'static str)> {
    let mut found = vec![];
    let cells = element
        .elements()
        .filter(|own| own.name == "tr")
        .flat_map(Element::elements);
    for (at, cell) in cells.filter(|own| own.name == "tc").enumerate() {
        let tag = cell.child("subList").and_then(|own| own.attribute("metatag"));
        if tag.is_some_and(|own| !own.is_empty()) {
            found.push((Some(at), "칸의 메타태그"));
        }
    }
    found
}
