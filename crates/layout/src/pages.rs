use crate::{
    flow::column_width,
    line_break::indent_of,
    measure::{Cell, Measure, script_of},
};
use doocom_fonts::{Fonts, GlyphId};
use doocom_geom::color::Color;
use doocom_model::{
    document::PageSetup,
    paragraph::Paragraph,
    position::{ParagraphPath, Position},
    stored_layout::{Line, SettledLayout},
    style::{Alignment, Styles},
};
use std::{ops::Range, sync::Arc};

/// 조판한 문서. 만들어진 뒤에는 바뀌지 않아서 그리는 스레드가 잠금 없이 읽는다.
///
/// 좌표는 쪽의 왼쪽 위에서 잰 HWPUNIT이고 아래로 커진다.
#[derive(Clone)]
pub struct Pages {
    pages: Vec<Arc<Page>>,
    settled: SettledLayout,
}

pub struct Page {
    setup: PageSetup,
    lines: Vec<PageLine>,
    styles: Arc<Styles>,
    fonts: Fonts,
}

/// 쪽에 놓인 줄 하나
#[derive(Clone, Debug)]
pub struct PageLine {
    pub path: ParagraphPath,
    pub paragraph: Arc<Paragraph>,
    pub line: Line,
    /// 이 줄이 끝나는 글자 자리
    pub end: usize,
    /// 문단의 첫 줄, 마지막 줄인가
    pub first: bool,
    pub last: bool,
}

/// 그릴 글자 하나
#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub character: char,
    /// 글꼴에 없는 글자면 `None`이다.
    pub glyph: Option<GlyphId>,
    pub x: f64,
    /// 기준선
    pub y: f64,
    pub size: f64,
    /// 가로로 늘이는 비율(장평)
    pub stretch: f64,
    pub bold: bool,
    pub italic: bool,
    pub color: Color,
}

/// 커서를 그릴 자리
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caret {
    pub page: usize,
    pub x: f64,
    pub top: f64,
    pub height: f64,
}

/// 줄 하나에서 범위가 덮는 네모
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub page: usize,
    pub x: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl Pages {
    pub(crate) fn new(pages: Vec<Arc<Page>>, settled: SettledLayout) -> Self {
        Pages { pages, settled }
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Arc<Page>> {
        self.pages.iter()
    }

    /// 파일에 적을 줄 배치
    pub fn settled(&self) -> &SettledLayout {
        &self.settled
    }

    pub fn caret(&self, at: &Position) -> Option<Caret> {
        self.pages.iter().enumerate().find_map(|(page, content)| {
            let holds = |line: &&PageLine| {
                line.path == at.path
                    && at.offset >= line.line.start
                    && (at.offset < line.end || line.last && at.offset == line.end)
            };
            let line = content.lines.iter().find(holds)?;
            let x = content.boundaries(line, None)[at.offset - line.line.start];
            Some(Caret {
                page,
                x,
                top: content.top_of(line),
                height: f64::from(line.line.height.0),
            })
        })
    }

    /// 범위를 덮는 네모들. 줄마다 하나다. 글이 없는 줄도 문단이 이어지면 좁은 네모로 보여 준다.
    pub fn areas(&self, range: &Range<Position>) -> Vec<Area> {
        let mut out = vec![];
        for (page, content) in self.pages.iter().enumerate() {
            for line in &content.lines {
                let at = |offset| Position {
                    path: line.path.clone(),
                    offset,
                };
                if at(line.end) < range.start || at(line.line.start) >= range.end {
                    continue;
                }
                let start = if range.start > at(line.line.start) {
                    range.start.offset
                } else {
                    line.line.start
                };
                let end = if range.end < at(line.end) {
                    range.end.offset
                } else {
                    line.end
                };
                let boundaries = content.boundaries(line, None);
                let (left, right) = (boundaries[start - line.line.start], boundaries[end - line.line.start]);
                let height = f64::from(line.line.height.0);
                // 문단 끝까지 고르고 다음 문단으로 이어지면 끝 표시도 고른 것이다.
                let mark = if line.last && range.end.path > line.path {
                    height * 0.25
                } else {
                    0.0
                };
                if right - left + mark > 0.0 {
                    out.push(Area {
                        page,
                        x: left,
                        top: content.top_of(line),
                        width: right - left + mark,
                        height,
                    });
                }
            }
        }
        out
    }

    /// 좌표에서 가장 가까운 글자 사이. 빈 쪽이나 없는 쪽이면 `None`이다.
    pub fn hit(&self, page: usize, x: f64, y: f64) -> Option<Position> {
        let page = self.pages.get(page)?;
        let below = page.lines.iter().rposition(|line| page.top_of(line) <= y).unwrap_or(0);
        let line = page.lines.get(below)?;
        let boundaries = page.boundaries(line, None);
        let mut best = (f64::INFINITY, line.line.start);
        for (index, boundary) in boundaries.iter().enumerate() {
            let offset = line.line.start + index;
            let distance = (boundary - x).abs();
            if line.paragraph.is_boundary(offset) && distance < best.0 {
                best = (distance, offset);
            }
        }
        Some(Position {
            path: line.path.clone(),
            offset: best.1,
        })
    }
}

impl Page {
    pub(crate) fn new(setup: PageSetup, lines: Vec<PageLine>, styles: &Arc<Styles>, fonts: &Fonts) -> Self {
        Page {
            setup,
            lines,
            styles: styles.clone(),
            fonts: fonts.clone(),
        }
    }

    pub fn setup(&self) -> &PageSetup {
        &self.setup
    }

    pub fn lines(&self) -> &[PageLine] {
        &self.lines
    }

    /// 이 쪽에 그릴 글자들
    pub fn glyphs(&self) -> Vec<Glyph> {
        let mut measure = Measure::new(self.fonts.clone());
        let mut measured: Option<(&Arc<Paragraph>, Vec<Cell>)> = None;
        let mut out = vec![];
        for line in &self.lines {
            let cells = match measured.take() {
                Some((paragraph, cells)) if Arc::ptr_eq(paragraph, &line.paragraph) => cells,
                _ => measure.cells(&line.paragraph, &self.styles),
            };
            let boundaries = self.boundaries(line, Some(&cells));
            let y = self.top_of(line) + f64::from(line.line.baseline.0);
            for (offset, x) in (line.line.start..line.end).zip(boundaries) {
                let (cell, shape) = (cells[offset], self.styles.char_shape(line.paragraph.shape_at(offset)));
                let (Some(character), Some(shape)) = (cell.character, shape) else {
                    continue;
                };
                if matches!(character, '\n' | '\t') {
                    continue;
                }
                let script = script_of(character);
                out.push(Glyph {
                    character,
                    glyph: cell.glyph,
                    x,
                    y,
                    size: f64::from(shape.size.0) * f64::from(shape.relative_size[script]) / 100.0,
                    stretch: f64::from(shape.ratio[script]) / 100.0,
                    bold: shape.bold,
                    italic: shape.italic,
                    color: shape.color,
                });
            }
            measured = Some((&line.paragraph, cells));
        }
        out
    }

    fn top_of(&self, line: &PageLine) -> f64 {
        f64::from((self.setup.top + self.setup.header + line.line.top).0)
    }

    /// 줄 안의 글자 사이마다의 x. 글자 수보다 하나 많다.
    fn boundaries(&self, line: &PageLine, cells: Option<&[Cell]>) -> Vec<f64> {
        let measured;
        let cells = match cells {
            Some(cells) => cells,
            None => {
                measured = Measure::new(self.fonts.clone()).cells(&line.paragraph, &self.styles);
                &measured
            }
        };
        let cells = &cells[line.line.start..line.end];
        let shape = self.styles.para_shape(line.paragraph.para_shape);
        let indent = indent_of(shape, line.first);
        let alignment = shape.map_or(Alignment::Justify, |shape| shape.alignment);
        let ends_paragraph = line.last || cells.last().is_some_and(|cell| cell.character == Some('\n'));
        let mut x = f64::from((self.setup.left + self.setup.gutter + line.line.left + indent).0);
        let width = if line.line.width.0 > 0 {
            line.line.width
        } else {
            column_width(&self.setup)
        };
        let slack = Slack::new(cells, f64::from((width - indent).0), alignment, ends_paragraph);
        x += slack.before;
        let mut out = Vec::with_capacity(cells.len() + 1);
        for (index, cell) in cells.iter().enumerate() {
            out.push(x);
            x += f64::from(cell.width) + slack.after(index, cell);
        }
        out.push(x);
        out
    }
}

/// 줄에 남거나 모자라는 너비를 나누는 방법
struct Slack {
    before: f64,
    per_space: f64,
    per_character: f64,
    /// 줄 끝의 빈칸은 정렬에 끼지 않는다.
    visible: usize,
}

impl Slack {
    fn new(cells: &[Cell], room: f64, alignment: Alignment, ends_paragraph: bool) -> Self {
        let blank = |cell: &Cell| matches!(cell.character, Some(' ' | '\n'));
        let visible = cells.iter().rposition(|cell| !blank(cell)).map_or(0, |last| last + 1);
        let natural: f64 = cells[..visible].iter().map(|cell| f64::from(cell.width)).sum();
        let extra = room - natural;
        let spaces = cells[..visible]
            .iter()
            .filter(|cell| cell.character == Some(' '))
            .count();
        let mut out = Slack {
            before: 0.0,
            per_space: 0.0,
            per_character: 0.0,
            visible,
        };
        let spread_words = match alignment {
            // 양쪽 정렬의 마지막 줄은 그대로 두되, 넘치면 빈칸을 줄여 맞춘다.
            Alignment::Justify => !ends_paragraph || extra < 0.0,
            Alignment::DistributeWords => true,
            Alignment::Right => {
                out.before = extra;
                false
            }
            Alignment::Center => {
                out.before = extra / 2.0;
                false
            }
            Alignment::Left => extra < 0.0,
            Alignment::Distribute => false,
        };
        if spread_words && spaces > 0 {
            out.per_space = extra / spaces as f64;
        } else if (spread_words || alignment == Alignment::Distribute) && visible > 1 {
            out.per_character = extra / (visible - 1) as f64;
        }
        out
    }

    fn after(&self, index: usize, cell: &Cell) -> f64 {
        if index + 1 >= self.visible {
            return 0.0;
        }
        self.per_character
            + if cell.character == Some(' ') {
                self.per_space
            } else {
                0.0
            }
    }
}
