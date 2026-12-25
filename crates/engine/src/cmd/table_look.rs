//! 표 하나의 모양을 다른 표에 입힌다.

use crate::{
    address::ObjectAddress,
    cmd::table::{border_of, first_of},
    format::{char::CharFormat, followed, json},
    marked::shape,
    registry::{Command, CommandError, Context},
};
use doocom_model::{
    paragraph::{ListRole, Paragraph},
    position::{ParagraphPath, Position},
    style::{BorderFill, CharShapeId, ParaShape, Styles},
    table::Table,
};
use schemars::JsonSchema;
use serde::Deserialize;

/// 표 모양 복사
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CopyLook {
    /// 모양을 가져올 표
    like: ObjectAddress,
    /// 입힐 표
    table: ObjectAddress,
}

impl Command for CopyLook {
    const ID: &'static str = "table.copy_look";
    const TITLE: &'static str = "표 모양 복사";
    const DESCRIPTION: &'static str = "한 표의 모양을 다른 표에 입힌다. 칸마다의 테두리와 배경, 안 여백, 세로 정렬, 글의 글자 모양과 문단 모양이다. 글, 칸의 크기와 합치기, 표의 자리는 그대로다. 두 표의 크기가 다르면 첫 줄과 마지막 줄, 첫 칸과 마지막 칸끼리 맞추고 그 사이는 가운데 줄과 칸의 모양을 되풀이한다. 한 칸 안에서 일부 글자만 굵게 한 것 같은 차이는 지킨다.";
    const EXAMPLE: &'static str = r#"{"like": "s1/p4/t1", "table": "s1/p7/t1"}"#;
    const FAILURES: &'static [&'static str] = &["두 주소가 같은 표거나, 표가 아닌 것을 가리키면 실패한다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let (like_at, like) = context.table(&self.like)?;
        let (at, own) = context.table(&self.table)?;
        if like_at == at {
            return Err(CommandError::Refused("두 주소가 같은 표를 가리킨다".into()));
        }
        let (like, mut own) = (like.clone(), own.clone());
        let source = context.draft.control(&like_at).cloned();
        let source = source.ok_or_else(|| CommandError::Internal("표가 없다".into()))?;
        let size = (own.rows, own.columns);
        let same_size = (like.rows, like.columns) == size;
        // 칸마다 본받을 칸
        let mut models = vec![];
        for index in 0..own.cells.len() {
            let cell = &own.cells[index];
            let corner = |row: u16, column: u16| {
                let row = matching(row, own.rows, like.rows);
                like.cell_at(row, matching(column, own.columns, like.columns))
            };
            let last = |start: u16, span: u16| start + span.max(1) - 1;
            let first = corner(cell.row, cell.column);
            let end = corner(last(cell.row, cell.row_span), last(cell.column, cell.column_span));
            let model = first.zip(end.or(first));
            models.push(model);
            let Some((first, end)) = model else { continue };
            let border = border_between(context, &like, first, end);
            let model = &like.cells[first];
            let cell = &mut own.cells[index];
            cell.border_fill = Some(context.draft.with_styles(|styles| styles.intern_border_fill(border)));
            (cell.padding, cell.own_padding) = (model.padding, model.own_padding);
            cell.vertical_alignment = model.vertical_alignment;
        }
        own.border_fill = like.border_fill;
        own.padding = like.padding;
        // 영역의 테두리는 칸의 것 위에 덮인다. 크기가 다르면 어디를 덮을지 알 수 없다.
        own.zones = if same_size { like.zones.clone() } else { vec![] };
        context
            .draft
            .edit_control(&at, |control| control.table = Some(Box::new(own)));
        for (list, model) in models.into_iter().enumerate() {
            let Some(model) = model.and_then(|(own, _)| source.lists.get(own)) else {
                continue;
            };
            let paragraphs = context.draft.control(&at).and_then(|own| own.lists.get(list));
            let paragraphs = paragraphs.filter(|own| own.role == ListRole::Cell);
            for index in 0..paragraphs.map_or(0, |own| own.paragraphs.len()) {
                let path = ParagraphPath::inside(&at, list, index);
                if let Some(like) = model.paragraphs.get(index).or(model.paragraphs.last()) {
                    dress(context, &path, like)?;
                }
            }
        }
        if !same_size {
            context.say(format!(
                "두 표의 크기가 달라({}줄 {}칸과 {}줄 {}칸) 가장자리끼리 맞추고 가운데는 되풀이했다",
                like.rows, like.columns, size.0, size.1
            ));
        }
        Ok(first_of(&at, 0))
    }
}

/// `count`줄 가운데 `index`번째가 `models`줄 가운데 본받을 줄. 칸도 같다.
fn matching(index: u16, count: u16, models: u16) -> u16 {
    if count == models || index == 0 || models <= 1 {
        return index.min(models.saturating_sub(1));
    }
    if models == 2 || index + 1 == count {
        return models - 1;
    }
    1 + (index - 1) % (models - 2)
}

/// 합친 칸의 왼쪽과 위는 첫 칸을, 오른쪽과 아래는 끝 칸을 따른다.
fn border_between(context: &Context<'_>, like: &Table, first: usize, end: usize) -> BorderFill {
    let border = |index: usize| border_of(&context.draft.document, like.cells[index].border_fill);
    let mut own = border(first);
    let end = border(end);
    (own.right, own.bottom) = (end.right, end.bottom);
    own
}

/// 문단에 본받을 문단의 모양을 입힌다. 문단 번호와, 문단에서 가장 많은 글자와 다르게 해 둔 글자 모양은 지킨다.
fn dress(context: &mut Context<'_>, path: &ParagraphPath, like: &Paragraph) -> Result<(), CommandError> {
    let Some(own) = context.draft.paragraph(path).cloned() else {
        return Ok(());
    };
    let (base, model) = (most_used(&own), most_used(like));
    let para = context.draft.with_styles(|styles| {
        let of = |id| styles.para_shape(id).cloned().unwrap_or_default();
        let new = ParaShape {
            heading: of(own.para_shape).heading,
            ..of(like.para_shape)
        };
        styles.intern_para_shape(new)
    });
    let described = |id: CharShapeId, styles: &Styles| json(&CharFormat::of(&shape(styles, id), styles));
    let styles = &context.draft.document.styles;
    let (before, after) = (described(base, styles), described(model, styles));
    let parts: Vec<_> = context.whole(path).into_iter().collect();
    let base = shape(styles, base);
    let model = shape(styles, model);
    let changed = context.draft.reshape_chars(&parts, |own, styles| {
        if *own == base {
            return Ok(model.clone());
        }
        let change = followed(&before, &after, &json(&CharFormat::of(own, styles)));
        let change: CharFormat = serde_json::from_value(change).map_err(|error| error.to_string())?;
        change.apply(own, styles)
    });
    changed.map_err(CommandError::Internal)?;
    context
        .draft
        .format(path, |own| (own.para_shape, own.style) = (para, like.style));
    Ok(())
}

/// 가장 많은 글자가 가진 모양. 글이 없으면 끝 표시의 것이다.
fn most_used(own: &Paragraph) -> CharShapeId {
    let mut counts: Vec<(CharShapeId, usize)> = vec![];
    for (range, id) in own.shapes_in(own.text_start()..own.len()) {
        match counts.iter_mut().find(|(known, _)| *known == id) {
            Some((_, count)) => *count += range.len(),
            None => counts.push((id, range.len())),
        }
    }
    // 같으면 먼저 나온 것이다.
    let most = counts.iter().rev().max_by_key(|(_, count)| *count);
    most.map_or(own.shape_at(own.len()), |(id, _)| *id)
}
