//! 고른 칸들의 합계와 평균

use super::text;
use crate::{
    address::{CellRange, ObjectAddress},
    figures::{self, Figure},
    registry::{Command, CommandError, Context},
};
use doocom_model::{
    paragraph::Paragraph,
    position::{ParagraphPath, Position},
    table::{Block, Table},
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::sync::Arc;

#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Kind {
    #[default]
    Sum,
    Average,
}

/// 블록 합계와 평균
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Sum {
    /// 표
    table: ObjectAddress,
    /// 더할 칸들. 답을 적을 빈칸까지 고른다.
    cells: CellRange,
    /// `sum`(합계)이나 `average`(평균). 적지 않으면 합계다.
    #[serde(default)]
    kind: Kind,
}

impl Command for Sum {
    const ID: &'static str = "table.sum";
    const TITLE: &'static str = "블록 합계";
    const DESCRIPTION: &'static str = "고른 칸의 수를 더하거나 평균을 내, 고른 줄이나 칸의 끝에 있는 빈칸에 적는다. 아래 줄이 비었으면 칸(열)마다, 오른쪽 칸이 비었으면 줄마다 적는다. 빈칸이 없으면 표는 그대로 두고 답만 말한다. `1,234`, `12.5%`, `300원`, `△1,234`와 `(1,234)`(음수)를 읽고, 답은 그 수들의 쉼표와 소수 자리를 따른다. 수가 아닌 칸은 건너뛰고 몇 칸을 셌는지 말한다. 글로 적으므로 수를 고쳐도 저절로 바뀌지 않는다.";
    const EXAMPLE: &'static str = r#"{"table": "s1/p4/t1", "cells": "r2c1:r3c1"}"#;
    const FAILURES: &'static [&'static str] = &[
        "고른 칸에 수가 하나도 없으면 실패한다.",
        "표에 없는 행이나 열을 부르면 실패하고, 표가 몇 행 몇 열인지 말한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let block = context.cells(&self.table, Some(self.cells))?;
        let (at, table) = context.table(&self.table)?;
        let grid = Grid::read(context, &at, table, block);
        let every = grid.pick(|_| true);
        let whole = self.kind.of(&every);
        let whole = whole.ok_or_else(|| CommandError::Refused("고른 칸에 수가 없다".into()))?;
        let answers = grid.answers(self.kind);
        let mut end = context.caret.clone();
        for (list, figure) in &answers {
            let inside = Position {
                path: ParagraphPath::inside(&at, *list, 0),
                offset: 0,
            };
            end = text::insert(context, inside, &figure.to_string(), None)?;
        }
        let written = grid.cells.iter().filter(|own| !own.is_blank).count();
        let counted = match every.len() == written {
            true => format!("{written}칸"),
            false => format!("글이 든 {written}칸 가운데 {}칸", every.len()),
        };
        let done = match self.kind {
            Kind::Sum => format!("{counted}을 더했다"),
            Kind::Average => format!("{counted}의 평균을 냈다"),
        };
        context.say(match answers.len() {
            0 => format!("{done}: {whole}. 끝에 빈칸을 함께 고르지 않아 표에는 적지 않았다"),
            1 => format!("{done}: {whole}"),
            count => format!("{done}. 답 {count}개를 빈칸에 적었다"),
        });
        if every.iter().any(|own| own.is_bracketed()) {
            context.say("괄호 안의 수는 음수로 읽었다");
        }
        Ok(end)
    }
}

impl Kind {
    fn of(self, own: &[Figure]) -> Option<Figure> {
        match self {
            Kind::Sum => figures::sum(own),
            Kind::Average => figures::average(own),
        }
    }
}

/// 고른 칸들에서 읽은 것
struct Grid {
    block: Block,
    cells: Vec<Read>,
}

struct Read {
    /// 표의 몇 번째 칸인가
    list: usize,
    own: Block,
    figure: Option<Figure>,
    is_blank: bool,
}

impl Grid {
    fn read(context: &Context<'_>, at: &Position, table: &Table, block: Block) -> Grid {
        let lists = context.draft.control(at).map_or(&[][..], |own| &own.lists);
        let cells = table.cells.iter().zip(lists).enumerate();
        // 고른 네모는 합친 칸을 모두 품도록 넓혀져 있다.
        let holds = |own: &Block| {
            own.top >= block.top && own.bottom <= block.bottom && own.left >= block.left && own.right <= block.right
        };
        let cells = cells.filter(|(_, (cell, _))| holds(&cell.block()));
        let read = cells.map(|(list, (cell, own))| Read {
            list,
            own: cell.block(),
            figure: written(&own.paragraphs).and_then(|own| Figure::read(&own)),
            is_blank: is_blank(&own.paragraphs),
        });
        Grid {
            block,
            cells: read.collect(),
        }
    }

    /// 빈칸마다의 답. 고른 것의 아래 줄에 수가 없으면 그 빈칸들에 칸(열)의 답을, 오른쪽 칸에 수가 없으면 줄의 답을 적는다. 수가 있는 줄의 빈칸은 아직 채우지 않은 자료일 수 있어 두어 둔다.
    fn answers(&self, kind: Kind) -> Vec<(usize, Figure)> {
        let block = self.block;
        let bottom = |own: &Block| own.bottom == block.bottom;
        let right = |own: &Block| own.right == block.right;
        let has_row = block.bottom - block.top > 1 && self.pick(bottom).is_empty();
        let has_column = block.right - block.left > 1 && self.pick(right).is_empty();
        let mut out = vec![];
        for Read { list, own: at, .. } in self.cells.iter().filter(|own| own.is_blank) {
            let is_above = |own: &Block| own.bottom <= at.top;
            let is_before = |own: &Block| own.right <= at.left;
            let figures = match (has_row && bottom(at), has_column && right(at)) {
                // 줄과 칸의 답이 만나는 모서리는 전체의 답이다.
                (true, true) => self.pick(|own| is_above(own) && is_before(own)),
                (true, false) => self.pick(|own| is_above(own) && own.left >= at.left && own.right <= at.right),
                (false, true) => self.pick(|own| is_before(own) && own.top >= at.top && own.bottom <= at.bottom),
                (false, false) => vec![],
            };
            out.extend(kind.of(&figures).map(|figure| (*list, figure)));
        }
        out
    }

    fn pick(&self, wanted: impl Fn(&Block) -> bool) -> Vec<Figure> {
        let own = self.cells.iter().filter(|own| wanted(&own.own));
        own.filter_map(|own| own.figure).collect()
    }
}

/// 칸의 글이 한 문단이면 그 글. 표나 그림이 들었으면 수가 아니다.
fn written(paragraphs: &[Arc<Paragraph>]) -> Option<String> {
    let mut own = paragraphs.iter().filter(|own| !is_blank(std::slice::from_ref(own)));
    let first = own.next()?;
    (own.next().is_none() && first.controls().next().is_none()).then(|| first.plain_text())
}

fn is_blank(paragraphs: &[Arc<Paragraph>]) -> bool {
    paragraphs
        .iter()
        .all(|own| own.controls().next().is_none() && own.plain_text().trim().is_empty())
}
