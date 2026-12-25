//! 표를 만들고 줄과 칸을 고치는 명령

use crate::{
    address::{Address, CellRange, ObjectAddress},
    format::{
        border::PLAIN,
        names::TableBreak,
        para::{PaddingFormat, not_negative},
        value::{Length, Within},
    },
    registry::{Command, CommandError, Context},
    target::room,
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    document::Document,
    frame::{Extent, Frame, TextWrap},
    number::NumberKind,
    paragraph::{Control, ControlKind, List, ListRole, OBJECT, Paragraph},
    position::{ParagraphPath, Position},
    step::Side,
    style::{BorderFill, BorderFillId, CharShape, Heading, ParaShape, Styles},
    table::{Cell, CellAlignment, Sides, Table},
    table_edit::{TableEdit, TableError},
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::{ops::Range, sync::Arc};

/// 한글이 새 표의 칸에 두는 안 여백(왼쪽·오른쪽 1.8mm, 위·아래 0.5mm). 개발용 hwpx의 표 2,555개 가운데 가장 흔한 값이다.
const PADDING: Sides = Sides {
    left: HwpUnit(510),
    right: HwpUnit(510),
    top: HwpUnit(141),
    bottom: HwpUnit(141),
};
/// 새 표의 바깥 여백(1mm). 역시 가장 흔한 값이다.
const MARGIN: Sides = Sides {
    left: HwpUnit(283),
    right: HwpUnit(283),
    top: HwpUnit(283),
    bottom: HwpUnit(283),
};

type Rows = Within<1, 5000>;
type Columns = Within<1, 250>;

/// 표 만들기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Create {
    /// 표를 넣을 자리. 글자 자리를 적지 않으면 문단 끝이다.
    at: Address,
    /// 줄(행) 수
    rows: Rows,
    /// 칸(열) 수
    columns: Columns,
    /// 표의 너비. 적지 않으면 글이 놓이는 너비에 맞춘다.
    width: Option<Length>,
    /// 줄의 높이. 적지 않으면 글 한 줄에 맞춘다.
    row_height: Option<Length>,
    /// 칸에 넣을 글. 줄마다 칸의 글을 차례로 적는다. 모자라면 빈 칸이다. 글 안의 줄바꿈(\n)은 새 문단이 된다.
    text: Option<Vec<Vec<String>>>,
    /// 첫 줄을 제목 줄로 한다. 표가 쪽을 넘으면 되풀이된다.
    #[serde(default)]
    header: bool,
    /// 글자처럼 취급. 적지 않으면 본문에서는 아니고, 칸이나 글상자 안에서는 그렇다. 글자처럼 취급하는 표는 쪽에서 나뉘지 않는다.
    as_character: Option<bool>,
}

impl Command for Create {
    const ID: &'static str = "table.create";
    const TITLE: &'static str = "표 만들기";
    const DESCRIPTION: &'static str = "표를 만든다. 쪽을 넘으면 줄에서 나뉜다. 넣을 자리의 앞에 글이 있으면 문단을 나눠 그 아래에 놓고, 글자처럼 취급하는 표만 글 사이에 놓는다. 칸의 글은 바탕글 스타일이고, 네 변에 0.12mm 실선이 있다.";
    const EXAMPLE: &'static str = r#"{"at": "s1/p2", "rows": 2, "columns": 3, "text": [["이름", "나이", "비고"], ["성진", "30"]], "header": true}"#;
    const FAILURES: &'static [&'static str] = &[
        "`text`의 줄이나 칸이 `rows`, `columns`보다 많으면 표에 들어가지 않는다며 실패한다. 모자라는 것은 빈 칸이 된다.",
        "줄은 5000, 칸(열)은 250까지다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = context.resolve(&self.at, Side::After, |length| length)?;
        let at = context.draft.open(at);
        let (rows, columns) = (self.rows.0 as u16, self.columns.0 as u16);
        let text = self.text.unwrap_or_default();
        if text.len() > usize::from(rows) || text.iter().any(|row| row.len() > usize::from(columns)) {
            let widest = text.iter().map(Vec::len).max().unwrap_or(0);
            return Err(CommandError::BadParams(format!(
                "`text`가 {}줄 {widest}칸이라 {rows}줄 {columns}칸인 표에 들어가지 않는다",
                text.len()
            )));
        }
        let cells = (0..rows).map(|row| {
            let own = text.get(usize::from(row));
            let own = own.into_iter().flatten().map(|text| Content::Text(text));
            own.collect()
        });
        let mut control = new_table(context, &at.path, cells.collect(), usize::from(columns))?;
        let changed = control.edit_table(|table| {
            if let Some(width) = self.width {
                table.resize_width(width.0)?;
            }
            if let Some(height) = self.row_height {
                table.resize_rows(&(0..rows).map(|row| (row, height.0)).collect::<Vec<_>>())?;
            }
            Ok(())
        });
        changed.map_err(|error| refused(error, "새 표"))?;
        if let Some(table) = control.table.as_mut().filter(|_| self.header) {
            table
                .cells
                .iter_mut()
                .filter(|cell| cell.row == 0)
                .for_each(|cell| cell.header = true);
        }
        place_as(&mut control, self.as_character);
        let at = below_text(context, at, &control)?;
        context
            .draft
            .insert_control(&at, control)
            .map_err(CommandError::Refused)?;
        Ok(first_of(&at, 0))
    }
}

/// 새 개체를 글자처럼 취급할지 정한다.
pub fn place_as(control: &mut Control, as_character: Option<bool>) {
    if let (Some(frame), Some(given)) = (&mut control.frame, as_character) {
        frame.as_character = given;
    }
}

/// 자리를 차지하는 표를 넣을 곳. 그런 표는 달린 문단의 위에 놓이므로, 앞에 글이 있으면 문단을 나눠 그 글의 아래에 놓는다. 나뉜 문단은 새 항목이 아니라 앞 글에 이어지는 것이라 번호를 달지 않는다.
pub fn below_text(context: &mut Context<'_>, at: Position, control: &Control) -> Result<Position, CommandError> {
    let has_text = context.draft.paragraph(&at.path).is_some_and(|own| {
        own.units()[own.text_start().min(at.offset)..at.offset]
            .iter()
            .any(|own| *own != OBJECT)
    });
    if !has_text || !crate::edit::floats(control) {
        return Ok(at);
    }
    let below = context.draft.split(&at);
    let plain = |own: &ParaShape, _: &mut Styles| {
        Ok(ParaShape {
            heading: Heading::None,
            ..own.clone()
        })
    };
    let path = std::slice::from_ref(&below.path);
    context
        .draft
        .reshape_paras(path, plain)
        .map_err(CommandError::Refused)?;
    Ok(below)
}

/// 새 칸에 넣을 것
pub enum Content<'a> {
    Text(&'a str),
    Paragraphs(Vec<Arc<Paragraph>>),
}

/// 줄마다의 칸으로 만든 표. 모자란 칸은 빈 칸이다.
pub fn new_table(
    context: &mut Context<'_>,
    path: &ParagraphPath,
    rows: Vec<Vec<Content<'_>>>,
    columns: usize,
) -> Result<Control, CommandError> {
    let document = &context.draft.document;
    let blank = plain_paragraph(document, path);
    let shape = document.styles.char_shape(blank.shape_at(0));
    let line = shape.map_or(CharShape::default().size, |shape| shape.size);
    let height = line + PADDING.top + PADDING.bottom;
    let width = room(document, path) - MARGIN.left - MARGIN.right;
    let least = Table::LEAST.0 * columns as i32;
    let width = HwpUnit(width.0.max(least));
    let border = context
        .draft
        .with_styles(|styles| styles.intern_border_fill(plain_border()));
    let count = rows.len();
    let (mut cells, mut lists) = (vec![], vec![]);
    for (row, own) in rows.into_iter().enumerate() {
        let mut own = own.into_iter();
        for column in 0..columns {
            let edge = |at: usize| (i64::from(width.0) * at as i64 / columns as i64) as i32;
            cells.push(Cell {
                row: row as u16,
                column: column as u16,
                row_span: 1,
                column_span: 1,
                width: HwpUnit(edge(column + 1) - edge(column)),
                height,
                padding: PADDING,
                border_fill: Some(border),
                vertical_alignment: CellAlignment::Center,
                ..Cell::default()
            });
            let paragraphs = match own.next() {
                Some(Content::Text(text)) => paragraphs_of_text(&blank, text),
                Some(Content::Paragraphs(own)) if !own.is_empty() => own,
                _ => vec![Arc::new(blank.clone())],
            };
            lists.push(List {
                role: ListRole::Cell,
                paragraphs,
            });
        }
    }
    let frame = Frame {
        width: Extent::Length(width),
        height: Extent::Length(HwpUnit(height.0.saturating_mul(count as i32))),
        margin: MARGIN,
        // 글자처럼 취급하는 표는 쪽에서 나뉘지 않아, 한 쪽을 넘으면 넘친 줄이 보이지도 찍히지도 않는다. 칸이나 글상자 안에서는 글과 함께 흐르는 것이 낫다.
        as_character: !path.is_body(),
        wrap: TextWrap::TopAndBottom,
        keep_in_page: true,
        numbering: Some(NumberKind::Table),
        ..Frame::default()
    };
    Ok(Control {
        kind: ControlKind::Table,
        pair: None,
        source: None,
        lists,
        table: Some(Box::new(Table {
            rows: count as u16,
            columns: columns as u16,
            cells,
            spacing: HwpUnit::ZERO,
            padding: PADDING,
            border_fill: Some(border),
            zones: vec![],
            page_break: doocom_model::table::TableBreak::InsideCells,
            repeat_header: true,
            fixed: false,
            label: None,
        })),
        frame: Some(Box::new(frame)),
        object: None,
        setting: None,
    })
}

fn plain_border() -> BorderFill {
    let line = Some(PLAIN);
    BorderFill {
        left: line,
        right: line,
        top: line,
        bottom: line,
        ..BorderFill::default()
    }
}

/// 새 개체 안에 둘 빈 문단. 바탕글이고, 스타일이 없는 문서면 `path`의 문단을 따른다.
pub fn plain_paragraph(document: &Document, path: &ParagraphPath) -> Paragraph {
    match document.styles.named.first() {
        Some(base) => Paragraph::new(base.para_shape, Default::default(), base.char_shape),
        None => document.paragraph(path).map_or_else(
            || Paragraph::new(Default::default(), Default::default(), Default::default()),
            |own| own.blank_like(),
        ),
    }
}

/// 줄바꿈마다 새 문단
pub fn paragraphs_of_text(blank: &Paragraph, text: &str) -> Vec<Arc<Paragraph>> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let paragraphs = text.split('\n').map(|line| {
        let mut own = blank.clone();
        own.insert_text(0, &line.replace('\u{2028}', "\n"), None);
        Arc::new(own)
    });
    paragraphs.collect()
}

/// 컨트롤의 `list`번째 목록의 첫 자리
pub fn first_of(owner: &Position, list: usize) -> Position {
    Position {
        path: ParagraphPath::inside(owner, list, 0),
        offset: 0,
    }
}

fn refused(error: TableError, what: impl std::fmt::Display) -> CommandError {
    match error {
        TableError::Refused(reason) => CommandError::Refused(format!("{what}: {reason}")),
        TableError::Broken(reason) => CommandError::Internal(reason),
    }
}

/// 표를 고치고 `(row, column)`을 덮는 칸의 처음을 돌려준다.
pub fn edit(
    context: &mut Context<'_>,
    address: &ObjectAddress,
    (row, column): (u16, u16),
    change: impl FnOnce(&mut TableEdit) -> Result<(), String>,
) -> Result<Position, CommandError> {
    let (at, _) = context.table(address)?;
    context
        .draft
        .edit_table(&at, change)
        .map_err(|error| refused(error, address))?;
    let control = context.draft.control(&at);
    let table = control.and_then(|control| control.table.as_deref());
    let list = table.and_then(|table| table.cell_at(row.min(table.rows - 1), column.min(table.columns - 1)));
    Ok(first_of(&at, list.unwrap_or(0)))
}

/// 커서가 이 표의 칸(이나 그 안의 글상자)에 있으면 그 칸의 처음 줄과 칸, 아니면 표의 처음. 줄을 더하면 새 줄의 같은 칸에서 이어 쓰게 한다.
fn standing(context: &Context<'_>, address: &ObjectAddress) -> Result<(u16, u16), CommandError> {
    let (at, table) = context.table(address)?;
    let mut inside = context.caret.path.owner();
    while let Some((owner, list)) = inside {
        if owner == at {
            let cell = table.cells.get(list);
            return Ok(cell.map_or((0, 0), |own| (own.row, own.column)));
        }
        inside = owner.path.owner();
    }
    Ok((0, 0))
}

/// 표의 어느 쪽인가
#[derive(Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum RowSide {
    Above,
    #[default]
    Below,
}

#[derive(Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum ColumnSide {
    Left,
    #[default]
    Right,
}

/// 줄 추가하기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InsertRows {
    /// 표
    table: ObjectAddress,
    /// 기준이 되는 줄. 1부터 센다. 새 줄은 이 줄의 모양을 따른다.
    row: Rows,
    /// 기준 줄의 위나 아래. 적지 않으면 아래다.
    #[serde(default)]
    side: RowSide,
    /// 추가할 줄의 수. 적지 않으면 하나다.
    count: Option<Within<1, 1000>>,
}

impl Command for InsertRows {
    const ID: &'static str = "table.insert_rows";
    const TITLE: &'static str = "줄 추가하기";
    const DESCRIPTION: &'static str = "표에 줄을 끼운다. 끼우는 자리를 가로지르는 합친 칸은 그만큼 늘어난다. `as`로 이름을 붙이면 뒤 명령이 끼운 뒤의 행과 열로 새 칸을 `$이름/r3c1/p1`처럼 가리켜 채운다.";
    const EXAMPLE: &'static str = r#"{"table": "s1/p4/t1", "row": 2, "side": "below", "count": 1}"#;
    const FAILURES: &'static [&'static str] =
        &["표에 없는 줄을 기준으로 부르면 실패하고, 표가 몇 행인지 말한다. 번호는 문서를 연 때의 것이다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let like = context.row(&self.table, self.row.0 as u16)?;
        let at = match self.side {
            RowSide::Above => like,
            RowSide::Below => like + 1,
        };
        let count = self.count.map_or(1, |own| own.0 as u16);
        let (_, column) = standing(context, &self.table)?;
        edit(context, &self.table, (at, column), |table| {
            table.insert_rows(at, count, like)
        })
    }
}

/// 칸 추가하기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InsertColumns {
    /// 표
    table: ObjectAddress,
    /// 기준이 되는 칸(열). 1부터 센다. 새 칸은 이 칸의 모양과 너비를 따른다.
    column: Columns,
    /// 기준 칸의 왼쪽이나 오른쪽. 적지 않으면 오른쪽이다.
    #[serde(default)]
    side: ColumnSide,
    /// 추가할 칸(열)의 수. 적지 않으면 하나다.
    count: Option<Within<1, 250>>,
}

impl Command for InsertColumns {
    const ID: &'static str = "table.insert_columns";
    const TITLE: &'static str = "칸 추가하기";
    const DESCRIPTION: &'static str = "표에 칸(열)을 끼운다. 표는 그만큼 넓어진다. 너비를 지키려면 이어서 `table.resize`를 부른다. `as`로 이름을 붙이면 뒤 명령이 끼운 뒤의 행과 열로 새 칸을 `$이름/r1c2/p1`처럼 가리켜 채운다.";
    const EXAMPLE: &'static str = r#"{"table": "s1/p4/t1", "column": 1, "side": "left"}"#;
    const FAILURES: &'static [&'static str] =
        &["표에 없는 칸(열)을 기준으로 부르면 실패하고, 표가 몇 열인지 말한다. 번호는 문서를 연 때의 것이다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let like = context.column(&self.table, self.column.0 as u16)?;
        let at = match self.side {
            ColumnSide::Left => like,
            ColumnSide::Right => like + 1,
        };
        let count = self.count.map_or(1, |own| own.0 as u16);
        let (row, _) = standing(context, &self.table)?;
        edit(context, &self.table, (row, at), |table| {
            table.insert_columns(at, count, like)
        })
    }
}

/// 줄 지우기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteRows {
    /// 표
    table: ObjectAddress,
    /// 지울 첫 줄. 1부터 센다.
    from: Rows,
    /// 지울 마지막 줄. 적지 않으면 한 줄만 지운다.
    to: Option<Rows>,
}

impl Command for DeleteRows {
    const ID: &'static str = "table.delete_rows";
    const TITLE: &'static str = "줄 지우기";
    const DESCRIPTION: &'static str =
        "표의 줄을 글과 함께 지운다. 걸친 합친 칸은 그만큼 준다. 모든 줄을 지우려면 `object.delete`로 표를 지운다.";
    const EXAMPLE: &'static str = r#"{"table": "s1/p4/t1", "from": 2}"#;
    const FAILURES: &'static [&'static str] = &[
        "모든 줄을 지우려 하면 실패한다. 표를 없애려면 `object.delete`를 부른다.",
        "표에 없는 줄이거나 `from`이 `to`보다 크면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let rows = lines(self.from.0, self.to.map(|own| own.0), |row| {
            context.row(&self.table, row)
        })?;
        let (_, column) = standing(context, &self.table)?;
        edit(context, &self.table, (rows.start, column), |table| {
            table.delete_rows(rows)
        })
    }
}

/// 칸 지우기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteColumns {
    /// 표
    table: ObjectAddress,
    /// 지울 첫 칸(열). 1부터 센다.
    from: Columns,
    /// 지울 마지막 칸. 적지 않으면 한 칸만 지운다.
    to: Option<Columns>,
}

impl Command for DeleteColumns {
    const ID: &'static str = "table.delete_columns";
    const TITLE: &'static str = "칸 지우기";
    const DESCRIPTION: &'static str =
        "표의 칸(열)을 글과 함께 지운다. 모든 칸을 지우려면 `object.delete`로 표를 지운다.";
    const EXAMPLE: &'static str = r#"{"table": "s1/p4/t1", "from": 1}"#;
    const FAILURES: &'static [&'static str] = &[
        "모든 칸을 지우려 하면 실패한다. 표를 없애려면 `object.delete`를 부른다.",
        "표에 없는 칸이거나 `from`이 `to`보다 크면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let own = lines(self.from.0, self.to.map(|own| own.0), |at| {
            context.column(&self.table, at)
        })?;
        let (row, _) = standing(context, &self.table)?;
        edit(context, &self.table, (row, own.start), |table| {
            table.delete_columns(own)
        })
    }
}

/// 1부터 센 두 줄 사이를 지금 표의 줄들로
fn lines(
    from: i32,
    to: Option<i32>,
    now: impl Fn(u16) -> Result<u16, CommandError>,
) -> Result<Range<u16>, CommandError> {
    let to = to.unwrap_or(from);
    if to < from {
        return Err(CommandError::BadParams(format!(
            "처음이 끝보다 뒤에 있다(`from` {from}, `to` {to})"
        )));
    }
    Ok(now(from as u16)?..now(to as u16)? + 1)
}

/// 표 크기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Resize {
    /// 표
    table: ObjectAddress,
    /// 표 전체의 너비. 칸마다의 비율은 그대로다.
    width: Option<Length>,
    /// 표 전체의 높이. 글이 다 들어가지 않는 줄은 이보다 커진다.
    height: Option<Length>,
}

impl Command for Resize {
    const ID: &'static str = "table.resize";
    const TITLE: &'static str = "표 전체 크기";
    const DESCRIPTION: &'static str = "표 전체의 너비와 높이를 정한다. 줄과 칸은 비율대로 커지거나 작아진다.";
    const EXAMPLE: &'static str = r#"{"table": "s1/p4/t1", "width": "80pt"}"#;
    const FAILURES: &'static [&'static str] = &[
        "`width`와 `height`를 둘 다 적지 않으면 실패한다.",
        "줄이나 칸 하나가 1mm보다 작아질 크기면 실패하고, 얼마부터인지 말한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        if self.width.is_none() && self.height.is_none() {
            return Err(CommandError::BadParams(
                "`width`와 `height` 가운데 하나는 적어야 한다".into(),
            ));
        }
        edit(context, &self.table, (0, 0), |table| {
            self.width.map_or(Ok(()), |own| table.resize_width(own.0))?;
            self.height.map_or(Ok(()), |own| table.resize_height(own.0))
        })
    }
}

/// 줄 높이
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResizeRows {
    /// 표
    table: ObjectAddress,
    /// 바꿀 첫 줄. 1부터 센다.
    from: Rows,
    /// 바꿀 마지막 줄. 적지 않으면 한 줄만 바꾼다.
    to: Option<Rows>,
    /// 줄마다의 높이. 글이 다 들어가지 않으면 이보다 커진다.
    height: Length,
    /// `height`가 줄마다가 아니라 그 줄들을 합친 높이다. 여러 줄을 합친 칸 하나의 높이를 바꿀 때 쓴다. 지금의 비율대로 나눈다.
    #[serde(default)]
    whole: bool,
    /// 표의 높이를 지킨다. 바로 아래 줄에서 그만큼 뺀다.
    #[serde(default)]
    keep_size: bool,
}

impl Command for ResizeRows {
    const ID: &'static str = "table.resize_rows";
    const TITLE: &'static str = "줄 높이";
    const DESCRIPTION: &'static str = "줄의 높이를 정한다. 표는 그만큼 커지거나 작아진다.";
    const EXAMPLE: &'static str = r#"{"table": "s1/p4/t1", "from": 1, "to": 2, "height": "20pt"}"#;
    const FAILURES: &'static [&'static str] = &[
        "줄의 높이나 칸의 너비가 1mm보다 작아지면 실패한다.",
        "`keep_size`를 true로 하고 마지막 줄을 부르면 높이를 뺄 다음 줄이 없어 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let rows = lines(self.from.0, self.to.map(|own| own.0), |row| {
            context.row(&self.table, row)
        })?;
        let now = context.table(&self.table)?.1.row_heights();
        let sizes = sizes(&now, rows.clone(), (self.height.0, self.whole), self.keep_size)?;
        edit(context, &self.table, (rows.start, 0), |table| table.resize_rows(&sizes))
    }
}

/// 칸 너비
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResizeColumns {
    /// 표
    table: ObjectAddress,
    /// 바꿀 첫 칸(열). 1부터 센다.
    from: Columns,
    /// 바꿀 마지막 칸. 적지 않으면 한 칸만 바꾼다.
    to: Option<Columns>,
    /// 칸마다의 너비
    width: Length,
    /// `width`가 칸마다가 아니라 그 칸들을 합친 너비다. 여러 칸을 합친 칸 하나의 너비를 바꿀 때 쓴다. 지금의 비율대로 나눈다.
    #[serde(default)]
    whole: bool,
    /// 표의 너비를 지킨다. 바로 오른쪽 칸에서 그만큼 뺀다.
    #[serde(default)]
    keep_size: bool,
}

impl Command for ResizeColumns {
    const ID: &'static str = "table.resize_columns";
    const TITLE: &'static str = "칸 너비";
    const DESCRIPTION: &'static str = "칸(열)의 너비를 정한다. 표는 그만큼 넓어지거나 좁아진다.";
    const EXAMPLE: &'static str = r#"{"table": "s1/p4/t1", "from": 1, "width": "25pt"}"#;
    const FAILURES: &'static [&'static str] = &[
        "줄의 높이나 칸의 너비가 1mm보다 작아지면 실패한다.",
        "`keep_size`를 true로 하고 마지막 칸을 부르면 너비를 뺄 다음 칸이 없어 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let own = lines(self.from.0, self.to.map(|own| own.0), |at| {
            context.column(&self.table, at)
        })?;
        let now = context.table(&self.table)?.1.column_widths();
        let sizes = sizes(&now, own.clone(), (self.width.0, self.whole), self.keep_size)?;
        edit(context, &self.table, (0, own.start), |table| {
            table.resize_columns(&sizes)
        })
    }
}

/// 줄들에 줄 크기. `whole`이면 `size`가 그 줄들을 합친 크기다. `keep`이면 다음 줄이 늘어난 만큼 준다.
fn sizes(
    now: &[HwpUnit],
    lines: Range<u16>,
    (size, whole): (HwpUnit, bool),
    keep: bool,
) -> Result<Vec<(u16, HwpUnit)>, CommandError> {
    let chosen = &now[usize::from(lines.start)..usize::from(lines.end)];
    if whole && chosen.iter().copied().sum::<HwpUnit>() == size {
        return Ok(vec![]);
    }
    // 글에 맞춰 저절로 정해지는 줄은 높이가 0으로 적혀 있다. 그런 줄도 몫을 갖는다.
    let chosen: Vec<HwpUnit> = chosen.iter().map(|own| (*own).max(Table::LEAST)).collect();
    let sum: i64 = chosen.iter().map(|own| i64::from(own.0)).sum();
    // 앞에서부터 쌓은 자리를 나눠, 어림이 쌓이지 않고 합이 꼭 맞는다.
    let edge = |count: usize| {
        let before: i64 = chosen[..count].iter().map(|own| i64::from(own.0)).sum();
        (before * i64::from(size.0) / sum.max(1)) as i32
    };
    let each = |index: usize| match whole {
        true => HwpUnit(edge(index + 1) - edge(index)),
        false => size,
    };
    let out = lines.clone().enumerate().map(|(index, at)| (at, each(index))).collect();
    balanced(now, lines, out, keep)
}

/// 새 크기들에 다음 줄의 것을 더한다. `keep`이면 다음 줄이 늘어난 만큼 준다.
fn balanced(
    now: &[HwpUnit],
    lines: Range<u16>,
    mut out: Vec<(u16, HwpUnit)>,
    keep: bool,
) -> Result<Vec<(u16, HwpUnit)>, CommandError> {
    if keep {
        let next = usize::from(lines.end);
        let Some(room) = now.get(next) else {
            return Err(CommandError::Refused(
                "마지막 줄(칸)이라 크기를 뺄 다음 줄(칸)이 없다. `keep_size`를 적지 않는다".into(),
            ));
        };
        let before: HwpUnit = now[usize::from(lines.start)..next].iter().copied().sum();
        let after: HwpUnit = out.iter().map(|(_, size)| *size).sum();
        out.push((lines.end, *room + before - after));
    }
    Ok(out)
}

/// 본문의 표가 `size`만큼 커지면 종이를 벗어나는가. 글자처럼 취급하는 표는 쪽에서 나뉘지 않아 본문의 높이까지다.
fn refuse_beyond_paper(
    context: &Context<'_>,
    table: &ObjectAddress,
    axis: Axis,
    size: HwpUnit,
) -> Result<(), CommandError> {
    let (at, _) = context.table(table)?;
    let page = context.original.sections.get(at.path.section()).map(|own| own.page);
    let frame = context.draft.control(&at).and_then(|own| own.frame.clone());
    let (Some(page), Some(frame), true) = (page, frame, at.path.is_body()) else {
        return Ok(());
    };
    let (room, reason) = match axis {
        Axis::Column => (page.width, "표가 종이보다 넓어진다"),
        Axis::Row if frame.as_character => (
            page.height - page.top - page.bottom - page.header - page.footer,
            "글자처럼 취급하는 표라 쪽에서 나뉘지 않는데 본문보다 높아진다",
        ),
        Axis::Row => return Ok(()),
    };
    match size > room {
        true => Err(CommandError::Refused(reason.into())),
        false => Ok(()),
    }
}

/// 줄이나 칸
#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Axis {
    Row,
    Column,
}

/// 표의 경계선 옮기기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveBorder {
    /// 표
    table: ObjectAddress,
    /// 줄 사이의 가로 경계(row)나 칸 사이의 세로 경계(column)
    axis: Axis,
    /// 옮길 경계. `n`은 n번째 줄이나 칸의 아래(오른쪽) 경계다. 1부터 센다.
    border: Rows,
    /// 옮길 거리. 양수면 아래나 오른쪽이다.
    by: Length,
    /// 여러 줄이나 칸을 함께 바꿀 때 그 첫째. 여기부터 `border`까지가 저마다 `by`만큼 커진다. 적지 않으면 `border` 하나다.
    from: Option<Rows>,
}

impl Command for MoveBorder {
    const ID: &'static str = "table.move_border";
    const TITLE: &'static str = "줄·칸 경계 옮기기";
    const DESCRIPTION: &'static str = "경계선을 끌어 옮긴 것과 같다. 칸 사이의 경계는 양옆 칸이 서로 주고받아 표의 너비가 그대로고, 맨 오른쪽 경계와 줄 사이의 경계는 표를 키우거나 줄인다.";
    const EXAMPLE: &'static str = r#"{"table": "s1/p4/t1", "axis": "column", "border": 1, "by": "5pt"}"#;
    const FAILURES: &'static [&'static str] = &[
        "줄의 높이나 칸의 너비가 1mm보다 작아지면 실패한다.",
        "표에 없는 경계를 부르면 실패한다. `border`는 1부터이고 줄이나 칸의 수까지다.",
        "표가 종이보다 넓어지거나, 글자처럼 취급하는 표가 본문보다 높아지면 실패한다. 넘친 칸은 보이지도 찍히지도 않는다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let given = self.border.0 as u16;
        let (at, now) = match self.axis {
            Axis::Row => (
                context.row(&self.table, given)?,
                context.table(&self.table)?.1.row_heights(),
            ),
            Axis::Column => (
                context.column(&self.table, given)?,
                context.table(&self.table)?.1.column_widths(),
            ),
        };
        let first = self.from.map_or(Ok(at), |own| match self.axis {
            Axis::Row => context.row(&self.table, own.0 as u16),
            Axis::Column => context.column(&self.table, own.0 as u16),
        })?;
        if first > at {
            return Err(CommandError::BadParams("`from`이 `border`보다 뒤에 있다".into()));
        }
        let inner = matches!(self.axis, Axis::Column) && usize::from(at) + 1 < now.len();
        let new = (first..=at).map(|at| (at, now[usize::from(at)] + self.by.0)).collect();
        let sizes = balanced(&now, first..at + 1, new, inner)?;
        if !inner && self.by.0 > HwpUnit(0) {
            let whole: HwpUnit = now.iter().copied().sum();
            let grown = whole + HwpUnit(self.by.0.0 * i32::from(at + 1 - first));
            refuse_beyond_paper(context, &self.table, self.axis, grown)?;
        }
        match self.axis {
            Axis::Row => edit(context, &self.table, (at, 0), |table| table.resize_rows(&sizes)),
            Axis::Column => edit(context, &self.table, (0, at), |table| table.resize_columns(&sizes)),
        }
    }
}

/// 셀 높이를 같게
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EqualizeRows {
    /// 표
    table: ObjectAddress,
    /// 높이를 같게 할 칸들. 적지 않으면 표 전체다.
    cells: Option<CellRange>,
}

impl Command for EqualizeRows {
    const ID: &'static str = "table.equalize_rows";
    const TITLE: &'static str = "셀 높이를 같게";
    const DESCRIPTION: &'static str =
        "칸들이 걸친 줄의 높이를 같게 한다. 합친 높이는 그대로고, 그 줄의 다른 칸도 함께 바뀐다.";
    const EXAMPLE: &'static str = r#"{"table": "s1/p4/t1"}"#;
    const FAILURES: &'static [&'static str] = &["표에 없는 행이나 열을 부르면 실패하고, 표가 몇 행 몇 열인지 말한다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let block = context.cells(&self.table, self.cells)?;
        edit(context, &self.table, (block.top, block.left), |table| {
            table.equalize_rows(block.top..block.bottom)
        })
    }
}

/// 셀 너비를 같게
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EqualizeColumns {
    /// 표
    table: ObjectAddress,
    /// 너비를 같게 할 칸들. 적지 않으면 표 전체다.
    cells: Option<CellRange>,
}

impl Command for EqualizeColumns {
    const ID: &'static str = "table.equalize_columns";
    const TITLE: &'static str = "셀 너비를 같게";
    const DESCRIPTION: &'static str =
        "칸들이 걸친 열의 너비를 같게 한다. 합친 너비는 그대로고, 그 열의 다른 칸도 함께 바뀐다.";
    const EXAMPLE: &'static str = r#"{"table": "s1/p4/t1", "cells": "r1c1:r1c2"}"#;
    const FAILURES: &'static [&'static str] = &["표에 없는 행이나 열을 부르면 실패하고, 표가 몇 행 몇 열인지 말한다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let block = context.cells(&self.table, self.cells)?;
        edit(context, &self.table, (block.top, block.left), |table| {
            table.equalize_columns(block.left..block.right)
        })
    }
}

/// 표의 속성. 적은 것만 바뀐다.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct TableFormat {
    /// 쪽 경계에서의 나눔
    page_break: Option<TableBreak>,
    /// 제목 줄 자동 반복. 제목 줄은 `cell.format`의 `header`로 정한다.
    repeat_header: Option<bool>,
    /// 셀 간격
    spacing: Option<Length>,
    /// 모든 셀의 안 여백. 여백을 따로 정한 셀은 그대로다.
    padding: Option<PaddingFormat>,
    /// 셀 크기 고정: 글이 늘어도 칸이 커지지 않는다.
    fixed: Option<bool>,
}

/// 표 속성
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Format {
    /// 표
    table: ObjectAddress,
    /// 바꿀 것만 적는다.
    set: TableFormat,
}

impl Command for Format {
    const ID: &'static str = "table.format";
    const TITLE: &'static str = "표 속성";
    const DESCRIPTION: &'static str = "쪽 경계에서 나누는 방식, 제목 줄 반복, 셀 간격, 안 여백을 바꾼다. 표의 자리와 배치는 `object.format`으로 바꾼다.";
    const EXAMPLE: &'static str = r#"{"table": "s1/p4/t1", "set": {"page_break": "between_cells", "repeat_header": true, "padding": {"left": "3pt", "right": "3pt"}}}"#;
    const FAILURES: &'static [&'static str] = &[
        "그 자리에 표나 그림이 없으면 실패하고, 그 문단에 든 것의 수를 말한다.",
        "`spacing`이나 `padding`이 음수면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let (at, table) = context.table(&self.table)?;
        let mut own = table.clone();
        own.page_break = self.set.page_break.map_or(own.page_break, Into::into);
        own.repeat_header = self.set.repeat_header.unwrap_or(own.repeat_header);
        own.fixed = self.set.fixed.unwrap_or(own.fixed);
        let mut grown = (HwpUnit::ZERO, HwpUnit::ZERO);
        if let Some(spacing) = self.set.spacing {
            let spacing = not_negative(spacing, "셀 간격").map_err(CommandError::BadParams)?;
            let by = spacing - own.spacing;
            // 합친 칸은 걸친 틈까지가 자기 크기다.
            let gaps = |count: u16| HwpUnit(by.0.saturating_mul(i32::from(count.max(1)) - 1));
            for cell in &mut own.cells {
                cell.width = (cell.width + gaps(cell.column_span)).max(HwpUnit::ZERO);
                cell.height = (cell.height + gaps(cell.row_span)).max(HwpUnit::ZERO);
            }
            grown = (gaps(own.columns), gaps(own.rows));
            own.spacing = spacing;
        }
        if let Some(padding) = &self.set.padding {
            own.padding = over(padding, own.padding)?;
        }
        context.draft.edit_control(&at, |control| {
            control.table = Some(Box::new(own));
            if let Some(frame) = &mut control.frame {
                for (extent, by) in [(&mut frame.width, grown.0), (&mut frame.height, grown.1)] {
                    if let Extent::Length(length) = extent {
                        *length += by;
                    }
                }
            }
        });
        Ok(first_of(&at, 0))
    }
}

pub fn over(given: &PaddingFormat, now: Sides) -> Result<Sides, CommandError> {
    let sides = given.over([now.left, now.right, now.top, now.bottom]);
    let [left, right, top, bottom] = sides.map_err(CommandError::BadParams)?;
    Ok(Sides {
        left,
        right,
        top,
        bottom,
    })
}

/// 칸에 테두리가 없으면 표의 것도 없는 것이다.
pub fn border_of(document: &Document, id: Option<BorderFillId>) -> BorderFill {
    let own = id.and_then(|id| document.styles.border_fills.get(id.0));
    own.cloned().unwrap_or_default()
}
