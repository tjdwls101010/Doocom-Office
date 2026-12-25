//! 표의 칸을 합치고 나누고 꾸미는 명령

use super::{
    field::one_line,
    table::{border_of, edit, first_of, over},
};
use crate::{
    address::{CellRange, ObjectAddress},
    format::{
        border::{HatchFormat, LineFormat, set_fill_color, set_hatch},
        names::{CellAlignment, TextDirection, Wrap},
        para::PaddingFormat,
        value::{Color, OrNone, Within},
    },
    registry::{Command, CommandError, Context},
};
use doocom_model::{
    position::Position,
    style::{BorderFill, BorderFillId, Diagonal},
    table::{Block, Cell},
};
use schemars::JsonSchema;
use serde::Deserialize;

/// 셀 합치기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Merge {
    /// 표
    table: ObjectAddress,
    /// 합칠 칸들
    cells: CellRange,
}

impl Command for Merge {
    const ID: &'static str = "cell.merge";
    const TITLE: &'static str = "셀 합치기";
    const DESCRIPTION: &'static str = "네모로 이어진 칸들을 하나로 합친다. 글은 차례대로 한 칸에 모이고, 모양은 첫 칸을 따른다. 이미 합친 칸이 걸치면 그 칸까지 넓혀 합친다.";
    const EXAMPLE: &'static str = r#"{"table": "s1/p4/t1", "cells": "r2c1:r2c2"}"#;
    const FAILURES: &'static [&'static str] = &[
        "칸 하나만 부르면 합칠 것이 없어 실패한다. `r1c1:r1c2`처럼 두 모서리를 적는다.",
        "표에 없는 행이나 열을 부르면 실패하고, 표가 몇 행 몇 열인지 말한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let block = context.cells(&self.table, Some(self.cells))?;
        edit(context, &self.table, (block.top, block.left), |table| {
            table.merge(block)
        })
    }
}

/// 셀 나누기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Split {
    /// 표
    table: ObjectAddress,
    /// 나눌 칸들. 칸마다 따로 나눈다.
    cells: CellRange,
    /// 나눌 줄(행) 수
    rows: Within<1, 100>,
    /// 나눌 칸(열) 수
    columns: Within<1, 100>,
}

impl Command for Split {
    const ID: &'static str = "cell.split";
    const TITLE: &'static str = "셀 나누기";
    const DESCRIPTION: &'static str = "칸을 같은 크기의 여러 칸으로 나눈다. 글은 첫 칸에 남는다. 같은 줄과 열에 있는 다른 칸은 그대로 보인다. `as`로 이름을 붙이면 뒤 명령이 나눈 뒤의 행과 열로 새 칸을 `$이름/r1c2/p1`처럼 가리켜 채운다.";
    const EXAMPLE: &'static str = r#"{"table": "s1/p4/t1", "cells": "r1c1", "rows": 1, "columns": 2}"#;
    const FAILURES: &'static [&'static str] = &[
        "`rows`와 `columns`가 모두 1이면 실패한다.",
        "칸이 너무 작으면 실패하고, 몇 개까지 나눌 수 있는지 말한다.",
        "표에 없는 행이나 열을 부르면 실패하고, 표가 몇 행 몇 열인지 말한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let block = context.cells(&self.table, Some(self.cells))?;
        let (rows, columns) = (self.rows.0 as u16, self.columns.0 as u16);
        edit(context, &self.table, (block.top, block.left), |table| {
            table.split(block, rows, columns)
        })
    }
}

/// 셀 내용 지우기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Clear {
    /// 표
    table: ObjectAddress,
    /// 비울 칸들. 적지 않으면 표 전체다.
    cells: Option<CellRange>,
}

impl Command for Clear {
    const ID: &'static str = "cell.clear";
    const TITLE: &'static str = "셀 내용 지우기";
    const DESCRIPTION: &'static str =
        "칸 안의 글과 개체를 지우고 칸은 남긴다. 칸마다 첫 글자의 모양을 가진 빈 문단이 하나 남는다.";
    const EXAMPLE: &'static str = r#"{"table": "s1/p4/t1", "cells": "r2c1:r2c2"}"#;
    const FAILURES: &'static [&'static str] = &["표에 없는 행이나 열을 부르면 실패하고, 표가 몇 행 몇 열인지 말한다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let block = context.cells(&self.table, self.cells)?;
        let (at, table) = context.table(&self.table)?;
        let lists: Vec<usize> = table.cells_in(block).collect();
        for list in &lists {
            let start = first_of(&at, *list);
            let own = context.draft.control(&at).and_then(|own| own.lists.get(*list));
            let last = own.map_or(0, |own| own.paragraphs.len() - 1);
            for index in (1..=last).rev() {
                context.draft.remove(&start.path.with_index(index));
            }
            let length = context.draft.paragraph(&start.path).map_or(0, |own| own.len());
            context.draft.replace(&start.path, 0..length, "", None);
            // 단 설정과 함께 그 앞에서 나눈다는 표시도 비운다.
            context.draft.format(&start.path, |own| own.breaks = Default::default());
        }
        Ok(first_of(&at, lists.first().copied().unwrap_or(0)))
    }
}

/// 셀의 속성. 적은 것만 바뀐다.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CellFormat {
    /// 안 여백. `"none"`이면 표에서 정한 여백을 따른다.
    padding: Option<OrNone<PaddingFormat>>,
    /// 세로 정렬
    vertical_alignment: Option<CellAlignment>,
    /// 글자 방향
    direction: Option<TextDirection>,
    /// 한 줄로 입력
    wrap: Option<Wrap>,
    /// 제목 셀. 표의 첫 줄부터 이어진 제목 줄이 쪽마다 되풀이된다.
    header: Option<bool>,
    /// 셀 보호
    protected: Option<bool>,
    /// 양식 모드에서 편집 가능
    editable: Option<bool>,
    /// 필드로 쓸 이름. `field.fill`이 이 이름으로 칸을 채운다. 빈 글이면 이름을 없앤다.
    name: Option<String>,
    /// 배경색
    fill: Option<OrNone<Color>>,
    /// 배경 무늬
    hatch: Option<OrNone<HatchFormat>>,
}

/// 셀 속성
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Format {
    /// 표
    table: ObjectAddress,
    /// 바꿀 칸들. 적지 않으면 표 전체다.
    cells: Option<CellRange>,
    /// 바꿀 것만 적는다.
    set: CellFormat,
}

impl Command for Format {
    const ID: &'static str = "cell.format";
    const TITLE: &'static str = "셀 속성";
    const DESCRIPTION: &'static str = "칸의 안 여백, 세로 정렬, 글자 방향, 제목 셀, 이름, 배경색을 바꾼다. 글의 모양은 `char.format`과 `para.format`으로 바꾼다.";
    const EXAMPLE: &'static str = r##"{"table": "s1/p4/t1", "cells": "r1c1:r1c2", "set": {"fill": "#DDEEFF", "vertical_alignment": "center", "header": true}}"##;
    const FAILURES: &'static [&'static str] = &[
        "표에 없는 행이나 열을 부르면 실패하고, 표가 몇 행 몇 열인지 말한다.",
        "색은 `\"#RRGGBB\"`나 `\"none\"`이다. 색의 이름을 적으면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let block = context.cells(&self.table, self.cells)?;
        let (at, table) = context.table(&self.table)?;
        let mut own = table.clone();
        let set = &self.set;
        let name = set.name.as_deref().map(|own| one_line("name", own)).transpose()?;
        for list in table.cells_in(block) {
            let cell = &mut own.cells[list];
            match &set.padding {
                Some(OrNone::Some(padding)) => {
                    let now = if cell.own_padding { cell.padding } else { table.padding };
                    (cell.padding, cell.own_padding) = (over(padding, now)?, true);
                }
                Some(OrNone::None) => cell.own_padding = false,
                None => {}
            }
            cell.vertical_alignment = set.vertical_alignment.map_or(cell.vertical_alignment, Into::into);
            cell.direction = set.direction.map_or(cell.direction, Into::into);
            cell.wrap = set.wrap.map_or(cell.wrap, Into::into);
            cell.header = set.header.unwrap_or(cell.header);
            cell.protected = set.protected.unwrap_or(cell.protected);
            cell.editable = set.editable.unwrap_or(cell.editable);
            cell.name = name.clone().unwrap_or(std::mem::take(&mut cell.name));
        }
        let first = table.cells_in(block).next().unwrap_or(0);
        if set.fill.is_some() || set.hatch.is_some() {
            let inside: Vec<usize> = table.cells_in(block).collect();
            let cells = own.cells.iter_mut().enumerate();
            let chosen = cells.filter(|(list, _)| inside.contains(list)).map(|(_, cell)| cell);
            redraw(context, chosen, |_, own| {
                set.fill.iter().for_each(|color| set_fill_color(&mut own.fill, *color));
                set.hatch.iter().for_each(|hatch| set_hatch(&mut own.fill, *hatch));
            });
        }
        context
            .draft
            .edit_control(&at, |control| control.table = Some(Box::new(own)));
        Ok(first_of(&at, first))
    }
}

/// 칸 묶음에서 선을 그을 곳
#[derive(Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Edge {
    /// 네 변의 모든 선
    All,
    /// 묶음의 바깥쪽 네 변
    Outside,
    /// 묶음 안쪽의 모든 선
    Inside,
    Left,
    Right,
    Top,
    Bottom,
    /// 묶음 안쪽의 가로 선
    InsideHorizontal,
    /// 묶음 안쪽의 세로 선
    InsideVertical,
    /// 칸마다 왼쪽 위에서 오른쪽 아래로 긋는 대각선
    DiagonalDown,
    /// 칸마다 왼쪽 아래에서 오른쪽 위로 긋는 대각선
    DiagonalUp,
}

/// 셀 테두리
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Border {
    /// 표
    table: ObjectAddress,
    /// 바꿀 칸들. 적지 않으면 표 전체다.
    cells: Option<CellRange>,
    /// 선을 그을 곳들
    #[schemars(length(min = 1))]
    edges: Vec<Edge>,
    /// 그을 선. `"none"`이면 선을 없앤다. 적지 않은 것은 지금 값을 둔다.
    line: OrNone<LineFormat>,
}

impl Command for Border {
    const ID: &'static str = "cell.border";
    const TITLE: &'static str = "셀 테두리";
    const DESCRIPTION: &'static str =
        "칸들의 테두리를 긋거나 없앤다. 맞닿은 이웃 칸의 선도 함께 바꿔, 두 칸이 다른 선을 갖지 않게 한다.";
    const EXAMPLE: &'static str = r#"{"table": "s1/p4/t1", "cells": "r1c1:r1c2", "edges": ["bottom", "top"], "line": {"kind": "double", "width": "0.5mm"}}"#;
    const FAILURES: &'static [&'static str] = &[
        "`edges`가 비면 실패한다.",
        "선의 굵기는 정해진 값만 된다. 다른 값이면 실패하고, 쓸 수 있는 값을 말한다.",
        "표에 없는 행이나 열을 부르면 실패하고, 표가 몇 행 몇 열인지 말한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        if self.edges.is_empty() {
            return Err(CommandError::BadParams(
                "`edges`가 비었다. `all`, `outside`, `inside`, `left`, `right`, `top`, `bottom`, `inside_horizontal`, `inside_vertical`, `diagonal_down`, `diagonal_up` 가운데 하나 이상을 적는다".into(),
            ));
        }
        let block = context.cells(&self.table, self.cells)?;
        let (at, table) = context.table(&self.table)?;
        let first = table.cells_in(block).next().unwrap_or(0);
        let mut own = table.clone();
        let line = self.line;
        redraw(context, own.cells.iter_mut(), |cell, own| {
            let [left, right, top, bottom] = touched(block, &cell.block(), &self.edges);
            for (chosen, side) in [
                (left, &mut own.left),
                (right, &mut own.right),
                (top, &mut own.top),
                (bottom, &mut own.bottom),
            ] {
                if chosen {
                    *side = line.into_option().map(|line| line.over(*side));
                }
            }
            if !block.covers(&cell.block()) {
                return;
            }
            for (edge, diagonal) in [
                (Edge::DiagonalDown, &mut own.back_slash),
                (Edge::DiagonalUp, &mut own.slash),
            ] {
                if self.edges.contains(&edge) {
                    *diagonal = Diagonal {
                        shape: if matches!(line, OrNone::Some(_)) { ACROSS } else { 0 },
                        ..Diagonal::default()
                    };
                }
            }
            // 선 하나를 두 대각선이 함께 쓴다. 한글도 칸마다 대각선의 선이 하나뿐이다.
            let crossed = [Edge::DiagonalDown, Edge::DiagonalUp]
                .iter()
                .any(|own| self.edges.contains(own));
            if let (true, OrNone::Some(line)) = (crossed, line) {
                own.diagonal = Some(line.over(own.diagonal));
            }
        });
        context
            .draft
            .edit_control(&at, |control| control.table = Some(Box::new(own)));
        Ok(first_of(&at, first))
    }
}

/// 명세의 대각선 모양에서 모서리에서 모서리로 곧게 긋는 것
const ACROSS: u8 = 0b010;

/// 이 칸의 왼쪽, 오른쪽, 위, 아래 변 가운데 바꿀 것. 묶음 밖의 칸이면 묶음의 바깥 변과 맞닿은 변이다.
fn touched(block: Block, cell: &Block, edges: &[Edge]) -> [bool; 4] {
    let has = |own: &[Edge]| own.iter().any(|edge| edges.contains(edge));
    let (left, right) = (
        has(&[Edge::All, Edge::Outside, Edge::Left]),
        has(&[Edge::All, Edge::Outside, Edge::Right]),
    );
    let (top, bottom) = (
        has(&[Edge::All, Edge::Outside, Edge::Top]),
        has(&[Edge::All, Edge::Outside, Edge::Bottom]),
    );
    let vertical = has(&[Edge::All, Edge::Inside, Edge::InsideVertical]);
    let horizontal = has(&[Edge::All, Edge::Inside, Edge::InsideHorizontal]);
    if block.covers(cell) {
        return [
            if cell.left == block.left { left } else { vertical },
            if cell.right == block.right { right } else { vertical },
            if cell.top == block.top { top } else { horizontal },
            if cell.bottom == block.bottom {
                bottom
            } else {
                horizontal
            },
        ];
    }
    // 이웃 칸이 묶음보다 길면 그 변의 일부만 맞닿는다. 선은 변 전체의 것이라, 묶음 안에 드는 칸만 바꾼다.
    let beside = block.top <= cell.top && cell.bottom <= block.bottom;
    let stacked = block.left <= cell.left && cell.right <= block.right;
    [
        beside && cell.left == block.right && right,
        beside && cell.right == block.left && left,
        stacked && cell.top == block.bottom && bottom,
        stacked && cell.bottom == block.top && top,
    ]
}

/// 칸마다의 테두리와 배경을 고쳐 표에 더한다.
fn redraw<'c>(
    context: &mut Context<'_>,
    cells: impl Iterator<Item = &'c mut Cell>,
    change: impl Fn(&Cell, &mut BorderFill),
) {
    let document = context.draft.document.clone();
    context.draft.with_styles(|styles| {
        for cell in cells {
            let before = border_of(&document, cell.border_fill);
            let mut after = before.clone();
            change(cell, &mut after);
            if after != before {
                let id: BorderFillId = styles.intern_border_fill(after);
                cell.border_fill = Some(id);
            }
        }
    });
}
