//! 문단의 줄들을 쪽에 놓는다.
//!
//! 한글이 저장한 위치가 있으면 줄의 자리는 "저장값 + 우리 계산의 차이"다. 이웃한 두 줄의 간격을 저장값에서 얻고, 편집으로 새로 생긴 간격만 우리가 계산해서 잇는다. 우리 계산이 한글과 몇 단위 어긋나는 문서도 편집하는 순간 출렁이지 않는다.

use crate::{
    line_break::break_lines,
    measure::Measure,
    pages::{Page, PageLine, Pages},
};
use doocom_fonts::Fonts;
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    document::{Document, PageSetup, Section},
    paragraph::Paragraph,
    position::{ParagraphPath, Position},
    source_token::SourceToken,
    stored_layout::{Line, SettledLayout, StoredLayout},
    style::{CharShapeId, Styles},
};
use std::{collections::HashMap, sync::Arc};

/// 입력기가 조합하고 있어 아직 문서에 들어가지 않은 글자
#[derive(Clone, Debug)]
pub struct Composing {
    pub at: Position,
    pub text: String,
    /// 확정되면 갖게 될 모양. 없으면 앞 글자를 따른다.
    pub shape: Option<CharShapeId>,
}

/// 문서 하나를 거듭 조판한다. 연 순간의 배치와 이미 나눈 줄을 기억해서, 바뀐 문단만 새로 계산한다.
pub struct Layouter {
    measure: Measure,
    opened: HashMap<SourceToken, OpenedParagraph>,
    broken: HashMap<usize, Broken>,
}

/// 연 순간의 문단과 그 배치. 이것이 차이를 재는 기준이다.
struct OpenedParagraph {
    paragraph: Arc<Paragraph>,
    /// 바로 앞 문단
    before: Option<SourceToken>,
    column: HwpUnit,
    /// 한글이 저장한 줄. 없거나 믿을 수 없으면 우리가 계산해 앞 문단에 이어 놓은 줄이다.
    lines: Arc<[Line]>,
    /// `lines`가 파일에 있던 것인가
    from_file: bool,
    /// 이 문단이 시작할 때 쪽이 바뀌는가. 줄마다의 쪽 나눔은 위치가 되돌아가는 것으로 안다.
    starts_page: bool,
}

/// 우리가 나눈 줄. 주소를 열쇠로 쓰므로 문단을 함께 들고 있어 그 주소가 다시 쓰이지 않게 한다.
struct Broken {
    paragraph: Arc<Paragraph>,
    styles: Arc<Styles>,
    column: HwpUnit,
    lines: Arc<[Line]>,
}

/// 놓을 차례가 된 문단
struct Item {
    path: ParagraphPath,
    paragraph: Arc<Paragraph>,
    lines: Arc<[Line]>,
    /// 연 순간과 같은 문단이라 `lines`가 그때의 배치인가
    as_opened: bool,
    /// 줄 정보를 파일에 적을 것인가. 손대지 않은 문단에 없던 줄 정보를 지어내지 않는다.
    settle: bool,
}

impl Layouter {
    pub fn new(stored: StoredLayout, fonts: Fonts) -> Self {
        let mut layouter = Layouter {
            measure: Measure::new(fonts),
            opened: HashMap::new(),
            broken: HashMap::new(),
        };
        let styles = &stored.opened.styles;
        for section in &stored.opened.sections {
            let column = column_width(&section.page);
            let mut before: Option<SourceToken> = None;
            for paragraph in &section.paragraphs {
                let Some(token) = paragraph.source else {
                    before = None;
                    continue;
                };
                let above = before.and_then(|before| layouter.opened.get(&before));
                let above = above.and_then(|above| Some((above.paragraph.clone(), *above.lines.last()?)));
                let lines = stored
                    .lines
                    .get(&token)
                    .filter(|l| layouter.believable(paragraph, l, styles))
                    .cloned();
                let from_file = lines.is_some();
                let lines = lines.unwrap_or_else(|| {
                    let ours = layouter.break_new(paragraph, styles, column);
                    stack(&ours, paragraph, above.as_ref(), styles, body_height(&section.page))
                });
                let starts_page =
                    matches!((&above, lines.first()), (Some((_, last)), Some(first)) if first.top <= last.top);
                let paragraph = paragraph.clone();
                layouter.opened.insert(
                    token,
                    OpenedParagraph {
                        paragraph,
                        before,
                        column,
                        lines,
                        from_file,
                        starts_page,
                    },
                );
                before = Some(token);
            }
        }
        layouter
    }

    /// 한글이 만든 파일에도 높이가 0이거나 긴 문단이 한 줄로만 적힌 것이 있다. 한글은 이런 줄을 무시하고 다시 조판한다.
    fn believable(&mut self, paragraph: &Paragraph, lines: &[Line], styles: &Styles) -> bool {
        if lines.iter().any(|line| line.height <= HwpUnit::ZERO) {
            return false;
        }
        let [only] = lines else { return true };
        // 우리가 재는 폭은 대체 글꼴의 것이라 조금 넘치는 것으로는 의심하지 않는다.
        let natural: i64 = self
            .measure
            .cells(paragraph, styles)
            .iter()
            .map(|cell| i64::from(cell.width))
            .sum();
        natural * 4 <= i64::from(only.width.0) * 5
    }

    /// 문서 전체를 조판한다. `composing`은 이번 결과에만 반영된다.
    pub fn layout(&mut self, document: &Document, composing: Option<&Composing>) -> Pages {
        let mut pages = vec![];
        let mut settled = SettledLayout::default();
        let previous = std::mem::take(&mut self.broken);
        for (index, section) in document.sections.iter().enumerate() {
            let items = self.items(document, index, section, composing, &previous);
            self.place(section, &items, &document.styles, &mut pages, &mut settled);
        }
        Pages::new(pages, settled)
    }

    fn items(
        &mut self,
        document: &Document,
        index: usize,
        section: &Section,
        composing: Option<&Composing>,
        previous: &HashMap<usize, Broken>,
    ) -> Vec<Item> {
        let column = column_width(&section.page);
        let mut items = Vec::with_capacity(section.paragraphs.len());
        for (at, paragraph) in section.paragraphs.iter().enumerate() {
            let path = ParagraphPath::body(index, at);
            if let Some(composing) = composing.filter(|c| c.at.path == path) {
                let mut composed = Paragraph::clone(paragraph);
                composed.insert_text(
                    composing.at.offset.min(composed.len()),
                    &composing.text,
                    composing.shape,
                );
                let lines = self.break_new(&composed, &document.styles, column);
                let paragraph = Arc::new(composed);
                items.push(Item {
                    path,
                    paragraph,
                    lines,
                    as_opened: false,
                    settle: true,
                });
                continue;
            }
            let same = paragraph
                .source
                .and_then(|token| self.opened.get(&token))
                .filter(|o| o.column == column && (Arc::ptr_eq(&o.paragraph, paragraph) || o.paragraph == *paragraph));
            if let Some(opened) = same {
                let (paragraph, lines) = (paragraph.clone(), opened.lines.clone());
                items.push(Item {
                    path,
                    paragraph,
                    lines,
                    as_opened: true,
                    settle: opened.from_file,
                });
                continue;
            }
            let key = Arc::as_ptr(paragraph) as usize;
            let reusable = previous
                .get(&key)
                .filter(|broken| Arc::ptr_eq(&broken.paragraph, paragraph))
                .filter(|broken| broken.column == column && Arc::ptr_eq(&broken.styles, &document.styles));
            let lines = match reusable {
                Some(broken) => broken.lines.clone(),
                None => self.break_new(paragraph, &document.styles, column),
            };
            let styles = document.styles.clone();
            self.broken.insert(
                key,
                Broken {
                    paragraph: paragraph.clone(),
                    styles,
                    column,
                    lines: lines.clone(),
                },
            );
            items.push(Item {
                path,
                paragraph: paragraph.clone(),
                lines,
                as_opened: false,
                settle: true,
            });
        }
        items
    }

    fn break_new(&mut self, paragraph: &Paragraph, styles: &Styles, column: HwpUnit) -> Arc<[Line]> {
        let cells = self.measure.cells(paragraph, styles);
        break_lines(paragraph, &cells, styles, column).into()
    }

    fn place(
        &self,
        section: &Section,
        items: &[Item],
        styles: &Arc<Styles>,
        pages: &mut Vec<Arc<Page>>,
        settled: &mut SettledLayout,
    ) {
        // 한글이 본문 높이보다 조금 더 넣은 쪽이 있으면 그만큼은 넘친 것이 아니다.
        let stored_lines = items
            .iter()
            .filter(|item| item.as_opened)
            .flat_map(|item| item.lines.iter());
        let limit = stored_lines
            .map(|line| line.top + line.height)
            .fold(body_height(&section.page), HwpUnit::max);
        let mut on_page: Vec<PageLine> = vec![];
        let mut previous: Option<Placed> = None;
        for (index, item) in items.iter().enumerate() {
            let mut lines = item.lines.to_vec();
            for (at, line) in lines.iter_mut().enumerate() {
                let step = match &previous {
                    None => Step {
                        top: self.first_top(item, at, styles),
                        new_page: false,
                    },
                    Some(before) => self.step(before, items, index, at, styles, limit),
                };
                if step.new_page {
                    pages.push(Arc::new(Page::new(
                        section.page,
                        std::mem::take(&mut on_page),
                        styles,
                        &self.measure.fonts,
                    )));
                }
                line.top = step.top;
                on_page.push(PageLine {
                    path: item.path.clone(),
                    paragraph: item.paragraph.clone(),
                    line: *line,
                    end: item.lines.get(at + 1).map_or(item.paragraph.len(), |next| next.start),
                    first: at == 0,
                    last: at + 1 == item.lines.len(),
                });
                previous = Some(Placed {
                    item: index,
                    line: at,
                    top: step.top,
                });
            }
            if item.settle {
                let unmoved = item.as_opened && lines[..] == item.lines[..];
                settled.lines.insert(
                    item.path.clone(),
                    if unmoved { item.lines.clone() } else { lines.into() },
                );
            }
        }
        pages.push(Arc::new(Page::new(section.page, on_page, styles, &self.measure.fonts)));
    }

    /// 구역의 첫 줄
    fn first_top(&self, item: &Item, at: usize, styles: &Styles) -> HwpUnit {
        let opened = item.paragraph.source.and_then(|token| self.opened.get(&token));
        match opened {
            // 연 순간에도 구역의 첫 문단이었으면 저장된 자리가 맞다.
            Some(opened) if item.as_opened && opened.before.is_none() => item.lines[at].top,
            _ => styles
                .para_shape(item.paragraph.para_shape)
                .map_or(HwpUnit::ZERO, |shape| shape.space_before),
        }
    }

    fn step(&self, before: &Placed, items: &[Item], index: usize, at: usize, styles: &Styles, limit: HwpUnit) -> Step {
        let (above, item) = (&items[before.item], &items[index]);
        let line = item.lines[at];
        if at == 0 && item.paragraph.breaks.page {
            return Step {
                top: if item.as_opened { line.top } else { HwpUnit::ZERO },
                new_page: true,
            };
        }
        let above_line = above.lines[before.line];
        let ours = own_gap(
            &above_line,
            (before.item != index).then_some((&above.paragraph, &item.paragraph)),
            styles,
        );
        let known = self.known_gap(above, before.line, item, at, styles, limit);
        let gap = match known {
            // 저장된 간격에 앞줄이 달라진 만큼만 더한다.
            Some(Known::Gap {
                stored,
                ours: ours_then,
            }) => stored + (ours - ours_then),
            _ => ours,
        };
        let top = before.top + gap;
        let fits = top + line.height <= limit;
        let page_top = if item.as_opened && matches!(known, Some(Known::PageBreak { .. })) {
            line.top
        } else {
            HwpUnit::ZERO
        };
        let new_page = match known {
            // 넘치지 않는데도 한글이 나눈 자리는 우리가 모르는 이유가 있으므로 그대로 둔다.
            Some(Known::PageBreak { fits_by_our_rule: true }) => true,
            _ => !fits,
        };
        if new_page {
            Step {
                top: page_top,
                new_page,
            }
        } else {
            Step { top, new_page }
        }
    }

    /// 연 순간에도 이웃이던 두 줄이면 그때의 간격
    fn known_gap(
        &self,
        above: &Item,
        above_at: usize,
        item: &Item,
        at: usize,
        styles: &Styles,
        limit: HwpUnit,
    ) -> Option<Known> {
        if above.path == item.path {
            // 한 문단 안에서는 줄 전체가 연 순간의 것이거나 전부 새것이다.
            let (upper, lower) = (&item.lines[above_at], &item.lines[at]);
            return item
                .as_opened
                .then(|| gap_or_break(upper, lower, own_gap(upper, None, styles), false, limit));
        }
        let token = item.paragraph.source?;
        let opened = self.opened.get(&token)?;
        if at != 0 || opened.before != above.paragraph.source {
            return None;
        }
        let opened_above = self.opened.get(&opened.before?)?;
        let (last, first) = (opened_above.lines.last()?, opened.lines.first()?);
        let ours = own_gap(last, Some((&opened_above.paragraph, &opened.paragraph)), styles);
        Some(gap_or_break(last, first, ours, opened.starts_page, limit))
    }
}

/// 우리가 나눈 줄을 앞 문단에 이어 놓는다. 줄 정보가 없던 문단도 연 순간의 자리를 가져야, 그 뒤 문단의 저장된 자리까지의 간격을 잴 수 있다.
fn stack(
    lines: &[Line],
    paragraph: &Arc<Paragraph>,
    above: Option<&(Arc<Paragraph>, Line)>,
    styles: &Styles,
    limit: HwpUnit,
) -> Arc<[Line]> {
    // 쪽 나누기가 있으면 앞 문단과 이어지지 않는다.
    let above = above.filter(|_| !paragraph.breaks.page);
    let mut previous = above.map(|(above, line)| (*line, own_gap(line, Some((above, paragraph)), styles)));
    let mut out = lines.to_vec();
    if let (None, false, Some(first)) = (above, paragraph.breaks.page, out.first_mut()) {
        first.top = styles
            .para_shape(paragraph.para_shape)
            .map_or(HwpUnit::ZERO, |shape| shape.space_before);
    }
    for line in &mut out {
        if let Some((above, gap)) = previous {
            line.top = above.top + gap;
            if line.top + line.height > limit {
                line.top = HwpUnit::ZERO;
            }
        }
        previous = Some((*line, own_gap(line, None, styles)));
    }
    out.into()
}

struct Placed {
    item: usize,
    line: usize,
    top: HwpUnit,
}

struct Step {
    top: HwpUnit,
    new_page: bool,
}

enum Known {
    /// 저장된 간격과, 그때의 두 줄로 우리가 계산한 간격
    Gap {
        stored: HwpUnit,
        ours: HwpUnit,
    },
    PageBreak {
        fits_by_our_rule: bool,
    },
}

type Between<'a> = Option<(&'a Arc<Paragraph>, &'a Arc<Paragraph>)>;

/// 연 순간의 이웃한 두 줄 사이. `limit`은 쪽에 줄이 들어갈 수 있는 아래쪽 끝이다.
fn gap_or_break(above: &Line, below: &Line, ours: HwpUnit, starts_page: bool, limit: HwpUnit) -> Known {
    if starts_page || below.top < above.top {
        return Known::PageBreak {
            fits_by_our_rule: above.top + ours + below.height <= limit,
        };
    }
    Known::Gap {
        stored: below.top - above.top,
        ours,
    }
}

/// 앞줄의 위쪽 끝에서 다음 줄의 위쪽 끝까지, 우리 계산으로
fn own_gap(above: &Line, between: Between<'_>, styles: &Styles) -> HwpUnit {
    let paragraphs = between.map_or(HwpUnit::ZERO, |(upper, lower)| {
        let after = styles
            .para_shape(upper.para_shape)
            .map_or(HwpUnit::ZERO, |shape| shape.space_after);
        after
            + styles
                .para_shape(lower.para_shape)
                .map_or(HwpUnit::ZERO, |shape| shape.space_before)
    });
    above.height + above.spacing + paragraphs
}

pub fn column_width(page: &PageSetup) -> HwpUnit {
    page.width - page.left - page.right - page.gutter
}

pub fn body_height(page: &PageSetup) -> HwpUnit {
    page.height - page.top - page.header - page.bottom - page.footer
}
