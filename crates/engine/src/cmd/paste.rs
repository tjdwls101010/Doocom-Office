//! 복사한 조각, HTML, 그림, 일반 글을 문서에 붙인다.

use super::{
    list::default_numbering,
    object::add_caption_on,
    picture::picture,
    table::{Content, below_text, new_table, place_as},
};
use crate::{
    address::Address,
    clip::{Clip, PasteStyle},
    format::{char::CharFormat, value::Length},
    html_read::{Block, Cell, HtmlTable, Kind, Run, TextBlock, read},
    registry::{Command, CommandError, Context},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use doocom_model::{
    frame::CaptionSide,
    paragraph::{Control, Inline, Paragraph},
    position::{ParagraphPath, Position},
    step::Side,
    style::{Bullet, BulletId, Heading, NumberingId, ParaHead, StyleId},
    table::{Block as Cells, Table},
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::sync::Arc;

/// 붙이기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Paste {
    /// 붙일 자리. 글자 자리를 적지 않으면 문단 처음이다.
    from: Address,
    /// 바꿔 넣을 범위의 끝. 적지 않으면 아무것도 지우지 않는다.
    to: Option<Address>,
    /// 이 앱에서 복사한 조각의 이름표. 앱이 떠 있는 동안에만 통한다. 이름표가 낡았으면 아래에 적은 것을 붙인다.
    #[schemars(extend("x-app-only" = true))]
    native: Option<String>,
    /// 문단, 제목, 목록, 표, 굵게·기울임 같은 글자 모양, base64로 든 그림을 읽는다. 모양은 `style` 속성으로 적는다.
    html: Option<String>,
    /// 그림 파일의 내용을 base64로 적은 글
    image: Option<String>,
    /// 일반 글. 줄바꿈(\n)마다 새 문단이 된다.
    text: Option<String>,
    /// 원래 모양을 지킬지, 붙일 자리의 모양을 따를지
    #[serde(default)]
    style: PasteStyle,
}

impl Command for Paste {
    const ID: &'static str = "text.paste";
    const TITLE: &'static str = "붙이기";
    const DESCRIPTION: &'static str = "HTML, 그림, 글을 문단과 표로 넣는다. `html`, `image`, `text` 가운데 하나를 적고, 여럿을 적으면 이 차례로 처음 것을 붙인다. HTML의 제목은 개요 스타일이 되고, CSS 클래스와 링크의 주소는 옮기지 않는다.";
    const EXAMPLE: &'static str =
        r#"{"from": "s1/p2@2", "html": "<h2>현황</h2><ul><li>하나</li><li><b>둘</b></li></ul>"}"#;
    const FAILURES: &'static [&'static str] = &[
        "`html`, `image`, `text`를 하나도 적지 않으면 실패한다.",
        "`image`가 base64로 적은 PNG, JPEG, GIF, BMP가 아니면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let clip = self.native.as_deref().and_then(Clip::named);
        if clip.is_none() && self.html.is_none() && self.image.is_none() && self.text.is_none() {
            return Err(CommandError::BadParams(match self.native {
                Some(_) => "`native`의 이름표가 낡았다. 앱을 다시 켰거나 그 뒤에 다른 것을 복사했다. `html`이나 `text`를 함께 적는다",
                None => "붙일 것이 없다. `html`, `image`, `text` 가운데 하나는 적는다",
            }
            .into()));
        }
        if let Some(clip) = clip.as_ref().filter(|clip| clip.is_cells()) {
            let at = context.resolve(&self.from, Side::After, |_| 0)?;
            if let Some((owner, corner)) = cell_of(context, &at) {
                // 고른 글이 없을 때와 셀 블록을 골랐을 때만 칸을 채우고, 칸 안에서 글을 골랐으면 그 자리를 바꿔 넣는다.
                let fills = match &self.to {
                    None => true,
                    Some(to) if self.from.offset.is_none() && to.offset.is_none() => {
                        let end = context.resolve(to, Side::Before, |length| length)?;
                        cell_of(context, &end).is_some_and(|(other, _)| other == owner)
                    }
                    Some(to) => {
                        let range = context.range(&self.from, to)?;
                        range.start == range.end
                    }
                };
                if fills {
                    return clip.fill(context, self.style, &owner, corner);
                }
            }
        }
        let at = match &self.to {
            Some(to) => {
                let whole = match context.across_sections(&self.from, to)? {
                    Some(ranges) => ranges,
                    None => vec![context.range(&self.from, to)?],
                };
                // 지울 글이 없어도 넣을 곳은 고른 것의 처음이다. 같은 자리에 앞서 넣은 것이 있으면 그 앞이다.
                let mut at = whole[0].start.clone();
                let ranges = whole
                    .into_iter()
                    .flat_map(|own| crate::target::body_ranges(&context.draft.document, own));
                let ranges: Vec<_> = ranges.collect();
                // 뒤에서부터 지워야 앞의 자리가 그대로고, 처음 자리에 붙는다.
                for range in ranges.into_iter().rev() {
                    if range.start < range.end {
                        super::text::refuse_range(context, &range, true)?;
                        let range = super::text::outside_guides(context, range)?;
                        let left = context.draft.delete(&range.start, &range.end, true);
                        if range.start.path == at.path {
                            at = left;
                        }
                    }
                }
                at
            }
            None => context.resolve(&self.from, Side::After, |_| 0)?,
        };
        let at = context.draft.open(at);
        if let Some(clip) = clip {
            return clip.insert(context, self.style, at);
        }
        if let Some(html) = &self.html {
            return insert(context, at, html, self.style);
        }
        if let Some(image) = self.image {
            let bytes = STANDARD
                .decode(image)
                .map_err(|_| CommandError::BadParams("`image`가 base64가 아니다".into()))?;
            let control = picture(context, &at.path, bytes, (None, None), true)?;
            return context
                .draft
                .insert_control(&at, control)
                .map_err(CommandError::Refused);
        }
        super::text::insert(context, at, &self.text.unwrap_or_default(), None)
    }
}

/// 이 자리를 품은 가장 안쪽 칸의 표와, 그 칸의 줄과 칸
fn cell_of(context: &Context<'_>, at: &Position) -> Option<(Position, (u16, u16))> {
    let (owner, list) = at.path.owner()?;
    let table = context.draft.control(&owner)?.table.as_deref()?;
    let cell = table.cells.get(list)?;
    Some((owner, (cell.row, cell.column)))
}

/// 이보다 많은 칸은 표로 만들지 않는다. `colspan`만으로 끝없이 큰 표를 말할 수 있다.
const MOST_CELLS: usize = 50_000;

pub fn insert(
    context: &mut Context<'_>,
    at: Position,
    html: &str,
    style: PasteStyle,
) -> Result<Position, CommandError> {
    let blocks = read(html);
    let host = context.draft.paragraph(&at.path).map(|own| {
        let before = if at.offset > own.text_start() {
            at.offset - 1
        } else {
            at.offset
        };
        Paragraph::new(own.para_shape, own.style, own.shape_at(before))
    });
    let host = host.ok_or_else(|| CommandError::Internal("넣을 문단이 없다".into()))?;
    let mut writer = Writer {
        path: at.path.clone(),
        host,
        style,
        is_inside: false,
        numbering: None,
        bullet: None,
    };
    let paragraphs = writer.blocks(context, blocks)?;
    if paragraphs.is_empty() {
        return Err(CommandError::Refused("HTML에 넣을 글이나 표가 없다".into()));
    }
    let first = paragraphs[0].controls().next().map(|(_, own)| own.clone());
    let at = match first {
        Some(own) => below_text(context, at, &own)?,
        None => at,
    };
    let own = paragraphs.into_iter().map(|own| Paragraph::clone(&own)).collect();
    context.draft.insert_paragraphs(&at, own).map_err(CommandError::Refused)
}

struct Writer {
    path: ParagraphPath,
    /// 모양을 물려줄 빈 문단
    host: Paragraph,
    style: PasteStyle,
    /// 표의 칸에 들어갈 글을 만드는 중인가. 칸 안의 표는 글과 함께 흐른다.
    is_inside: bool,
    /// 이 HTML의 번호 목록과 글머리표. 처음 쓸 때 만든다.
    numbering: Option<NumberingId>,
    bullet: Option<BulletId>,
}

impl Writer {
    fn blocks(&mut self, context: &mut Context<'_>, blocks: Vec<Block>) -> Result<Vec<Arc<Paragraph>>, CommandError> {
        let mut out = vec![];
        for block in blocks {
            let own = match block {
                Block::Text(own) => self.text(context, own)?,
                Block::Table(table) => match self.table(context, table)? {
                    Some(control) => {
                        let mut own = self.host.clone();
                        own.insert_inline(0, Inline::Control(Arc::new(control)), None);
                        own
                    }
                    None => continue,
                },
            };
            out.push(Arc::new(own));
        }
        Ok(out)
    }

    fn text(&mut self, context: &mut Context<'_>, block: TextBlock) -> Result<Paragraph, CommandError> {
        let keep = self.style == PasteStyle::Keep;
        let mut own = self.host.clone();
        if keep {
            self.shape(context, &block, &mut own);
        }
        let base = own.shape_at(0);
        let mut runs = block.runs;
        // `<br>`로 끝나는 문단의 마지막 줄 나눔은 보이지 않는다.
        if let Some(Run::Text(text, _)) = runs.last_mut()
            && text.ends_with('\u{2028}')
        {
            text.pop();
        }
        for run in runs {
            match run {
                Run::Text(text, format) => {
                    let shape = match keep && format != CharFormat::default() {
                        true => {
                            let shape = context.draft.with_styles(|styles| {
                                let own = styles.char_shape(base).cloned().unwrap_or_default();
                                let new = format.apply(&own, styles)?;
                                Ok(if new == own {
                                    base
                                } else {
                                    styles.intern_char_shape(new)
                                })
                            });
                            shape.map_err(CommandError::BadParams)?
                        }
                        false => base,
                    };
                    own.insert_text(own.len(), &text.replace('\u{2028}', "\n"), Some(shape));
                }
                Run::Picture(data, width, height) => {
                    // 읽지 못하는 그림 하나 때문에 글까지 잃지 않는다.
                    let Ok(bytes) = STANDARD.decode(data) else { continue };
                    let size = (width.map(Length), height.map(Length));
                    if let Ok(control) = picture(context, &self.path, bytes, size, true) {
                        own.insert_inline(own.len(), Inline::Control(Arc::new(control)), Some(base));
                    }
                }
            }
        }
        Ok(own)
    }

    /// 제목과 목록과 정렬
    fn shape(&mut self, context: &mut Context<'_>, block: &TextBlock, own: &mut Paragraph) {
        if let Kind::Heading { level } = block.kind {
            let name = format!("개요 {}", level + 1);
            let named = &context.draft.document.styles.named;
            if let Some(at) = named.iter().position(|own| own.name == name) {
                let style = named[at].clone();
                *own = Paragraph::new(style.para_shape, StyleId(at as u32), style.char_shape);
            }
        }
        let heading = match block.kind {
            Kind::Number { level } => {
                let numbering = *self.numbering.get_or_insert_with(|| {
                    context
                        .draft
                        .with_styles(|styles| NumberingId(styles.numberings.push(default_numbering())))
                });
                Some(Heading::Number { numbering, level })
            }
            Kind::Bullet { level } => {
                let bullet = *self.bullet.get_or_insert_with(|| {
                    let bullet = Bullet {
                        head: ParaHead {
                            auto_indent: true,
                            ..ParaHead::default()
                        },
                        character: '●',
                        ..Bullet::default()
                    };
                    context.draft.with_styles(|styles| styles.intern_bullet(bullet))
                });
                Some(Heading::Bullet { bullet, level })
            }
            // 개요 스타일이 없는 문서에서는 문단 모양에 개요를 적는다.
            Kind::Heading { level } => Some(Heading::Outline { level }),
            Kind::Plain => None,
        };
        context.draft.with_styles(|styles| {
            let mut shape = styles.para_shape(own.para_shape).cloned().unwrap_or_default();
            shape.heading = heading.unwrap_or(shape.heading);
            shape.alignment = block.alignment.map_or(shape.alignment, Into::into);
            own.para_shape = styles.intern_para_shape(shape);
        });
    }

    fn table(&mut self, context: &mut Context<'_>, table: HtmlTable) -> Result<Option<Control>, CommandError> {
        let Placed {
            cells: placed,
            height,
            width,
        } = places(&table.rows)?;
        if width == 0 || height == 0 {
            return Ok(None);
        }
        let mut grid: Vec<Vec<Content<'_>>> = (0..height)
            .map(|_| (0..width).map(|_| Content::Paragraphs(vec![])).collect())
            .collect();
        let mut borders = vec![];
        let is_inside = std::mem::replace(&mut self.is_inside, true);
        for (cells, cell) in &placed {
            let own = self.blocks(context, cell.blocks.clone())?;
            grid[usize::from(cells.top)][usize::from(cells.left)] = Content::Paragraphs(own);
            borders.push((*cells, cell.border));
        }
        self.is_inside = is_inside;
        let mut control = new_table(context, &self.path, grid, width)?;
        place_as(&mut control, is_inside.then_some(true));
        let merged = control.edit_table(|table| {
            let wide = placed
                .iter()
                .filter(|(own, _)| own.bottom - own.top > 1 || own.right - own.left > 1);
            // 합치면 어느 칸도 시작하지 않는 줄이 사라져 뒤의 자리가 밀리므로, 뒤에서부터 합친다.
            let mut wide: Vec<Cells> = wide.map(|(own, _)| *own).collect();
            wide.reverse();
            wide.into_iter().try_for_each(|own| table.merge(own))
        });
        merged.map_err(|error| CommandError::Internal(format!("{error:?}")))?;
        if self.style == PasteStyle::Keep
            && let Some(table) = control.table.as_deref_mut()
        {
            context.draft.with_styles(|styles| {
                // 줄이 사라져도 칸의 차례는 그대로다.
                for (cell, (_, border)) in table.cells.iter_mut().zip(covering(&placed, height, width)) {
                    let own = cell.border_fill.and_then(|id| styles.border_fills.get(id.0));
                    let mut own = own.cloned().unwrap_or_default();
                    let before = own.clone();
                    border.iter().for_each(|border| border.apply(&mut own));
                    if own != before {
                        cell.border_fill = Some(styles.intern_border_fill(own));
                    }
                }
            });
        }
        if !table.caption.is_empty() {
            let paragraphs = self.blocks(context, table.caption)?;
            if !paragraphs.is_empty() {
                let side = if table.caption_below {
                    CaptionSide::Bottom
                } else {
                    CaptionSide::Top
                };
                add_caption_on(&mut control, paragraphs, side);
            }
        }
        Ok(Some(control))
    }
}

struct Placed {
    cells: Vec<(Cells, Cell)>,
    height: usize,
    width: usize,
}

/// 칸마다 놓일 네모. 위에서 내려온 `rowspan`이 차지한 자리는 건너뛴다. 겹치는 `colspan`은 빈자리까지만 쓴다.
fn places(rows: &[Vec<Cell>]) -> Result<Placed, CommandError> {
    let mut out: Vec<(Cells, Cell)> = vec![];
    // 칸마다 어느 줄까지 찼는가
    let mut filled: Vec<usize> = vec![];
    let height = rows.len();
    let (mut max_bottom, mut max_right) = (0usize, 0usize);
    let too_big = |rows: usize, cols: usize| {
        CommandError::Refused(format!(
            "HTML의 표가 {rows}줄 {cols}칸이라 너무 크다. {}줄 {}칸, 모두 {MOST_CELLS}칸까지다",
            Table::MOST_ROWS,
            Table::MOST_COLUMNS
        ))
    };
    for (row, cells) in rows.iter().enumerate() {
        let mut column = 0usize;
        for cell in cells {
            while filled.get(column).is_some_and(|until| *until > row) {
                column += 1;
            }
            let free = |at: usize| filled.get(at).is_none_or(|until| *until <= row);
            let width = (column..column + usize::from(cell.columns))
                .take_while(|at| free(*at))
                .count();
            // 표보다 아래로 뻗은 `rowspan`은 표의 끝까지다.
            let bottom = row.saturating_add(usize::from(cell.rows)).min(height);
            let right = column + width.max(1);
            max_bottom = max_bottom.max(bottom);
            max_right = max_right.max(right);
            if max_bottom > usize::from(Table::MOST_ROWS)
                || max_right > usize::from(Table::MOST_COLUMNS)
                || max_bottom.saturating_mul(max_right) > MOST_CELLS
            {
                return Err(too_big(max_bottom, max_right));
            }
            if filled.len() < right {
                filled.resize(right, 0);
            }
            filled[column..right].fill(bottom);
            let own = Cells {
                top: row as u16,
                left: column as u16,
                bottom: bottom as u16,
                right: right as u16,
            };
            out.push((own, cell.clone()));
            column = right;
        }
    }
    Ok(Placed {
        cells: out,
        height: max_bottom,
        width: max_right,
    })
}

/// 표를 빈틈없이 덮는 칸들을 줄과 칸의 차례로. 적히지 않은 자리는 모양이 없는 칸이다.
fn covering(
    placed: &[(Cells, Cell)],
    height: usize,
    width: usize,
) -> Vec<(Cells, Option<crate::format::border::BorderFormat>)> {
    let mut covered = vec![false; height * width];
    let mut out = vec![];
    for (own, cell) in placed {
        for row in usize::from(own.top)..usize::from(own.bottom) {
            covered[row * width + usize::from(own.left)..row * width + usize::from(own.right)].fill(true);
        }
        out.push((*own, Some(cell.border)));
    }
    for (at, _) in covered.iter().enumerate().filter(|(_, covered)| !**covered) {
        let (row, column) = ((at / width) as u16, (at % width) as u16);
        let own = Cells {
            top: row,
            left: column,
            bottom: row + 1,
            right: column + 1,
        };
        out.push((own, None));
    }
    out.sort_by_key(|(own, _)| (own.top, own.left));
    out
}
