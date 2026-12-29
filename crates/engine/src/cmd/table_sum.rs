//! 고른 칸들의 합계와 평균

use super::text;
use crate::{
    address::{CellRange, ObjectAddress},
    edit::is_visible,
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
    const DESCRIPTION: &'static str = "고른 칸의 수를 더하거나 평균을 내, 고른 줄이나 칸의 끝에 있는 빈칸에 적는다. 아래 줄이 비었으면 칸(열)마다, 오른쪽 칸이 비었으면 줄마다 적는다. 제목 말고 다른 글이 든 줄이나 칸(비고)에는 적지 않는다. 적을 빈칸이 없으면 표는 그대로 두고 답만 말한다. `1,234`, `12.5%`, `300원`, `△1,234`와 `(1,234)`(음수)를 읽고, 답은 그 수들의 쉼표와 소수 자리를 따른다. 수가 아닌 칸은 건너뛰고 몇 칸을 셌는지 말한다. 글로 적으므로 수를 고쳐도 저절로 바뀌지 않는다.";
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
        if every.is_empty() {
            return Err(CommandError::Refused("선택한 칸에 숫자가 없다".into()));
        }
        let too_long = || CommandError::Refused("수가 너무 길어 셀 수 없다".into());
        let answers = grid.answers();
        let answers = answers
            .into_iter()
            .map(|(list, own)| Some((list, self.kind.of(&own)?, own.len())));
        let answers: Option<Vec<_>> = answers.collect();
        let answers = answers.ok_or_else(too_long)?;
        // 답을 하나만 적었으면 그 답을, 아니면 모두를 센 것을 말한다.
        let (told, count) = match &answers[..] {
            [(_, figure, count)] => (*figure, *count),
            _ => (self.kind.of(&every).ok_or_else(too_long)?, every.len()),
        };
        let mut end = context.caret.clone();
        for (list, figure, _) in &answers {
            let inside = Position {
                path: ParagraphPath::inside(&at, *list, 0),
                offset: 0,
            };
            end = text::insert(context, inside, &figure.to_string(), None)?;
        }
        let written = grid.cells.iter().filter(|own| !own.is_blank).count();
        let counted = match count == written {
            true => format!("{written}칸"),
            false => format!("글이 든 {written}칸 가운데 {count}칸"),
        };
        let done = match self.kind {
            Kind::Sum => format!("{counted}을 더했다"),
            Kind::Average => format!("{counted}의 평균을 냈다"),
        };
        context.say(match answers.len() {
            0 => format!("{done}: {told}. 끝에 빈칸을 함께 선택하지 않아 표에는 적지 않았다"),
            1 => format!("{done}: {told}"),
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

/// 한글 문서의 표에서 끝 칸(열)이 수가 아니라 덧붙이는 말의 자리임을 말하는 제목
const NOTES: [&str; 3] = ["비고", "참고", "메모"];

/// 고른 칸들에서 읽은 것
struct Grid {
    block: Block,
    /// 고른 것의 맨 오른쪽 칸(열)의 첫 줄에 적힌 글. 빈칸은 뺀다.
    last_title: Option<String>,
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
        let title = table
            .cell_at(0, block.right.saturating_sub(1))
            .and_then(|own| lists.get(own));
        let title = title.and_then(|own| written(&own.paragraphs));
        Grid {
            block,
            last_title: title.map(|own| own.split_whitespace().collect()),
            cells: read.collect(),
        }
    }

    /// 답을 적을 빈칸과 거기서 셀 수들. 고른 것의 아래 줄이 비었으면 그 빈칸들에 칸(열)의 답을, 오른쪽 칸이 비었으면 줄의 답을 적는다. 수가 있는 줄의 빈칸은 아직 채우지 않은 자료일 수 있고, 글이 있는 칸은 비고일 수 있어 두어 둔다. "합계" 같은 제목 하나는 있어도 된다.
    fn answers(&self) -> Vec<(usize, Vec<Figure>)> {
        let block = self.block;
        let bottom = |own: &Block| own.bottom == block.bottom;
        let right = |own: &Block| own.right == block.right;
        let texts =
            |wanted: &dyn Fn(&Read) -> bool| self.cells.iter().filter(|own| !own.is_blank && wanted(own)).count();
        let is_head = |own: &Read| own.figure.is_none();
        // 고른 것의 위에 있는 제목까지 본다. 비고는 비어 있어도 답을 적을 곳이 아니다.
        let is_note = self.last_title.as_deref().is_some_and(|own| NOTES.contains(&own));
        // 줄의 제목은 맨 왼쪽에, 칸의 제목은 맨 위에 있다.
        let has_row = block.bottom - block.top > 1
            && texts(&|own| bottom(&own.own) && !(is_head(own) && own.own.left == block.left)) == 0;
        let has_column = !is_note
            && block.right - block.left > 1
            && texts(&|own| right(&own.own) && !(is_head(own) && own.own.top == block.top)) == 0;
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
            if !figures.is_empty() {
                out.push((*list, figures));
            }
        }
        out
    }

    fn pick(&self, wanted: impl Fn(&Block) -> bool) -> Vec<Figure> {
        let own = self.cells.iter().filter(|own| wanted(&own.own));
        own.filter_map(|own| own.figure).collect()
    }
}

/// 칸의 글이 한 문단이면 그 글. 표나 그림이 들었으면 수가 아니다. 책갈피나 형광펜 같은 표시는 있어도 수다.
fn written(paragraphs: &[Arc<Paragraph>]) -> Option<String> {
    let mut own = paragraphs.iter().filter(|own| !is_blank(std::slice::from_ref(own)));
    let first = own.next()?;
    (own.next().is_none() && !first.controls().any(|(_, own)| is_visible(own))).then(|| first.plain_text())
}

fn is_blank(paragraphs: &[Arc<Paragraph>]) -> bool {
    paragraphs
        .iter()
        .all(|own| !own.controls().any(|(_, own)| is_visible(own)) && own.plain_text().trim().is_empty())
}
