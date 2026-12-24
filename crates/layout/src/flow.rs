//! 문단의 줄들을 쪽에 놓는다.
//!
//! 한글이 저장한 위치가 있으면 줄의 자리는 "저장값 + 우리 계산의 차이"다. 이웃한 두 줄의 간격을 저장값에서 얻고, 편집으로 새로 생긴 간격만 우리가 계산해서 잇는다. 우리 계산이 한글과 몇 단위 어긋나는 문서도 편집하는 순간 출렁이지 않는다.

use crate::{
    learned::learn,
    line_break::break_lines,
    measure::Measure,
    pages::{Frame, Page, PageLine, Pages},
};
use doocom_fonts::Fonts;
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    document::{Document, PageSetup, Section},
    paragraph::{Inline, Paragraph},
    position::{ParagraphPath, Position},
    source_token::SourceToken,
    stored_layout::{Line, SettledLayout, StoredLayout},
    style::{CharShapeId, Styles, Wrap},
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
    /// 구역마다 줄이 들어갈 수 있는 아래쪽 끝. 한글이 본문 높이보다 조금 더 넣은 쪽이 있으면 그만큼은 넘친 것이 아니다. 연 순간에 정하고 바꾸지 않는다. 넘친 줄을 고칠 때마다 다시 정하면 손대지 않은 쪽까지 다르게 나뉜다.
    limits: HashMap<SourceToken, HwpUnit>,
}

/// 연 순간의 문단과 그 배치. 이것이 차이를 재는 기준이다.
struct OpenedParagraph {
    paragraph: Arc<Paragraph>,
    /// 바로 앞 문단과 뒤 문단
    before: Option<SourceToken>,
    after: Option<SourceToken>,
    column: HwpUnit,
    /// 한글이 저장한 줄. 없거나 믿을 수 없으면 우리가 계산해 앞 문단에 이어 놓은 줄이다.
    lines: Arc<[Line]>,
    /// `lines`가 파일에 있던 것인가
    from_file: bool,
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
            limits: HashMap::new(),
        };
        layouter.learn(&stored);
        let styles = &stored.opened.styles;
        for section in &stored.opened.sections {
            let column = column_width(&section.page);
            let from_file = section.paragraphs.iter().map(|paragraph| {
                let lines = stored.lines.get(&paragraph.source?)?;
                layouter.believable(paragraph, lines, styles).then(|| lines.clone())
            });
            let from_file: Vec<Option<Arc<[Line]>>> = from_file.collect();
            let bottoms = from_file.iter().flatten().flat_map(|lines| lines.iter());
            let bottoms = bottoms.map(|line| line.top + line.height);
            let limit = bottoms.fold(body_height(&section.page), HwpUnit::max);
            if let Some(token) = section.source {
                layouter.limits.insert(token, limit);
            }
            let mut before: Option<SourceToken> = None;
            for (paragraph, stored) in section.paragraphs.iter().zip(from_file) {
                let Some(token) = paragraph.source else {
                    before = None;
                    continue;
                };
                let above = before.and_then(|before| layouter.opened.get(&before));
                let above = above.and_then(|above| Some((above.paragraph.clone(), *above.lines.last()?)));
                let from_file = stored.is_some();
                let lines = stored.unwrap_or_else(|| {
                    let ours = layouter.break_new(paragraph, styles, column);
                    stack(&ours, paragraph, above.as_ref(), styles, limit)
                });
                let paragraph = paragraph.clone();
                layouter.opened.insert(
                    token,
                    OpenedParagraph {
                        paragraph,
                        before,
                        after: None,
                        column,
                        lines,
                        from_file,
                    },
                );
                if let Some(above) = before.and_then(|before| layouter.opened.get_mut(&before)) {
                    above.after = Some(token);
                }
                before = Some(token);
            }
        }
        layouter
    }

    /// 재는 데 쓰는 글꼴. 쪽의 글자를 그리려면 같은 것을 써야 한다.
    pub fn fonts(&self) -> &Fonts {
        &self.measure.fonts
    }

    /// 저장된 줄로 글꼴마다 어느 폭으로 재야 하는지 알아낸다.
    pub fn learn(&mut self, stored: &StoredLayout) {
        learn(&mut self.measure, stored);
    }

    /// 한글이 만든 파일에도 높이가 0이거나 긴 문단이 한 줄로만 적힌 것이 있다. 한글은 이런 줄을 무시하고 다시 조판한다.
    fn believable(&mut self, paragraph: &Paragraph, lines: &[Line], styles: &Styles) -> bool {
        if lines.iter().any(|line| line.height <= HwpUnit::ZERO) {
            return false;
        }
        let [only] = lines else { return true };
        // 줄 끝의 빈칸은 넘쳐도 그 줄에 매달린다.
        let cells = self.measure.cells(paragraph, styles);
        let hanging = cells
            .iter()
            .rev()
            .take_while(|cell| cell.character == Some(' '))
            .count();
        // 우리가 재는 폭은 대체 글꼴의 것이라 조금 넘치는 것으로는 의심하지 않는다.
        let natural = cells[..cells.len() - hanging]
            .iter()
            .map(|cell| i64::from(cell.advance()));
        let natural: i64 = natural.sum();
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
            // 성진: 표 칸의 글이 바뀌어도 표의 높이는 연 순간의 것으로 본다. 표를 배치하게 되면(M4) 다시 잰다.
            let same = paragraph.source.and_then(|token| self.opened.get(&token)).filter(|o| {
                o.column == column && (Arc::ptr_eq(&o.paragraph, paragraph) || o.paragraph.same_outside(paragraph))
            });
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

    /// 저장된 줄을 쓰지 않고 문단 하나를 너비가 `column`인 단이나 칸에서 나눈다. `wrap`은 그 칸의 설정이다. 줄의 위치(`top`)는 정하지 않는다. 글꼴의 폭을 몰라 짐작한 글자가 있으면 둘째 값이 거짓이다.
    pub fn break_paragraph(
        &mut self,
        paragraph: &Paragraph,
        styles: &Styles,
        column: HwpUnit,
        wrap: Wrap,
    ) -> (Vec<Line>, bool) {
        let known = self.measure.cells(paragraph, styles).iter().all(|cell| !cell.guessed);
        (break_lines(&mut self.measure, paragraph, styles, column, wrap), known)
    }

    fn break_new(&mut self, paragraph: &Paragraph, styles: &Styles, column: HwpUnit) -> Arc<[Line]> {
        break_lines(&mut self.measure, paragraph, styles, column, Wrap::Break).into()
    }

    fn place(
        &self,
        section: &Section,
        items: &[Item],
        styles: &Arc<Styles>,
        pages: &mut Vec<Arc<Page>>,
        settled: &mut SettledLayout,
    ) {
        let opened = section.source.and_then(|token| self.limits.get(&token));
        let limit = opened.copied().unwrap_or_else(|| body_height(&section.page));
        let body = body_frame(&section.page);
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
                    let lines = std::mem::take(&mut on_page);
                    pages.push(Arc::new(Page::new(
                        section.page,
                        vec![body],
                        lines,
                        styles,
                        &self.measure,
                    )));
                }
                line.top = step.top;
                on_page.push(PageLine {
                    frame: 0,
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
        pages.push(Arc::new(Page::new(
            section.page,
            vec![body],
            on_page,
            styles,
            &self.measure,
        )));
    }

    /// 구역의 첫 줄
    fn first_top(&self, item: &Item, at: usize, styles: &Styles) -> HwpUnit {
        let opened = item.paragraph.source.and_then(|token| self.opened.get(&token));
        match opened {
            // 연 순간에도 구역의 첫 문단이었으면 저장된 자리가 맞다.
            Some(opened) if item.as_opened && opened.before.is_none() => item.lines[at].top,
            _ => styles
                .para_shape(item.paragraph.para_shape)
                .map_or(HwpUnit::ZERO, |shape| styles.length(shape.space_before)),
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
        let known = if above.path == item.path {
            // 한 문단 안에서는 줄 전체가 연 순간의 것이거나 전부 새것이다.
            let inside = || {
                gap_or_break(
                    &above_line,
                    &line,
                    own_gap(&above_line, None, styles),
                    Follows::Line,
                    limit,
                )
            };
            item.as_opened.then(inside)
        } else {
            self.known_between(&items[..index], item, styles, limit)
        };
        let gap = match known {
            // 저장된 간격에 앞줄이 달라진 만큼만 더한다.
            Some(Known::Gap {
                stored,
                ours: ours_then,
            }) => {
                let gap = stored + (ours - ours_then);
                // 앞줄이 크게 줄면 다음 줄이 앞줄 위로 올라간다. 그런 자리는 파일에서 새 쪽으로 읽힌다.
                let overlaps = gap < HwpUnit::ZERO || gap == HwpUnit::ZERO && stored > HwpUnit::ZERO;
                if overlaps { stored.min(ours) } else { gap }
            }
            _ => ours,
        };
        let gap = gap.max(HwpUnit::ZERO);
        let top = before.top + gap;
        let fits = top + line.height <= limit;
        // 이 자리에 놓고 저장하면 다시 열 때 새 쪽으로 읽히는가
        let follows = match before.item == index {
            true => Follows::Line,
            false => Follows::paragraph(&item.paragraph),
        };
        let reads_as_new_page = |top| {
            let placed_above = Line {
                top: before.top,
                ..above_line
            };
            turns_page(&placed_above, &Line { top, ..line }, ours, follows)
        };
        let keeps_place = item.as_opened && matches!(known, Some(Known::PageBreak { .. }));
        let page_top = if keeps_place && reads_as_new_page(line.top) {
            line.top
        } else {
            HwpUnit::ZERO
        };
        let new_page = match known {
            // 넘치지 않는데도 한글이 나눈 자리는 우리가 모르는 이유가 있으므로 그대로 둔다.
            Some(Known::PageBreak { fits_by_our_rule: true }) => true,
            _ => !fits,
        };
        let top = match new_page {
            true => page_top,
            // 쪽 중간에서 겹쳐 있던 두 줄이 쪽의 맨 위로 밀렸다. 가장 작은 단위만큼 내려 이어진 줄로 읽히게 한다.
            false if reads_as_new_page(top) => before.top + HwpUnit(1),
            false => top,
        };
        Step { top, new_page }
    }

    /// 연 순간에도 이웃이던 두 문단이면 그때의 간격. `above`는 이 문단 앞의 모든 문단이다.
    ///
    /// 이웃 사이에 새 문단이 끼면 둘 사이에 있던 것(개체의 높이, 이유 모를 쪽 나눔)이 사라지지 않게 한쪽에 남긴다. 개체가 앞 문단에 달렸으면 새 문단은 개체 아래로 가고, 아니면 뒤 문단이 그 간격을 갖는다. 쪽은 원래대로 뒤 문단에서 바뀐다.
    fn known_between(&self, above: &[Item], item: &Item, styles: &Styles, limit: HwpUnit) -> Option<Known> {
        let of = |item: &Item| self.opened.get(&item.paragraph.source?);
        let (nearest, own) = (of(above.last()?), of(item));
        let (upper, lower) = match (nearest, own) {
            (Some(upper), None) => (upper, self.opened.get(&upper.after?)?),
            (_, Some(lower)) => (above.iter().rev().find_map(of)?, lower),
            (None, None) => return None,
        };
        if lower.before != upper.paragraph.source {
            return None;
        }
        let (last, first) = (upper.lines.last()?, lower.lines.first()?);
        let ours = own_gap(last, Some((&upper.paragraph, &lower.paragraph)), styles);
        let known = gap_or_break(last, first, ours, Follows::paragraph(&lower.paragraph), limit);
        let object_above = has_objects(&upper.paragraph);
        let keeps = match (&known, nearest, own) {
            (_, Some(_), Some(_)) => true,
            (Known::Gap { .. }, Some(_), None) => object_above,
            (Known::Gap { .. }, None, _) => !object_above,
            (Known::PageBreak { .. }, _, own) => own.is_some(),
        };
        keeps.then_some(known)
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
            .map_or(HwpUnit::ZERO, |shape| styles.length(shape.space_before));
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
fn gap_or_break(above: &Line, below: &Line, ours: HwpUnit, follows: Follows, limit: HwpUnit) -> Known {
    if turns_page(above, below, ours, follows) {
        return Known::PageBreak {
            fits_by_our_rule: above.top + ours + below.height <= limit,
        };
    }
    Known::Gap {
        stored: below.top - above.top,
        ours,
    }
}

/// 규칙 "쪽 되돌림": 저장된 두 줄 사이에서 쪽이 바뀌는가. 파일에는 쪽이 어디서 바뀌는지 적혀 있지 않아 줄의 자리로 안다.
///
/// 위로 돌아가면 새 쪽이다. 높이가 같을 때는 대개 이어진 줄이다. 간격이 없어 겹친 줄, 쪽 끝에서 넘치는 빈 문단이 앞줄과 같은 자리에 적히고, 한 문단의 줄은 그림 양옆으로 나뉘기도 한다. 둘 다 쪽의 맨 위에 있거나, 뒤가 개체를 거느린 다른 문단이면 새 쪽이다.
fn turns_page(above: &Line, below: &Line, ours: HwpUnit, follows: Follows) -> bool {
    let at_top = below.top == HwpUnit::ZERO;
    let level_turn = match follows {
        Follows::Line => at_top && !is_beside(above, below),
        Follows::Paragraph => at_top,
        Follows::ParagraphWithObject => true,
    };
    below.top < above.top || below.top == above.top && ours > HwpUnit::ZERO && level_turn
}

/// 줄이 앞줄과 어떤 사이인가
#[derive(Clone, Copy)]
enum Follows {
    /// 같은 문단
    Line,
    Paragraph,
    /// 표나 그림을 거느린 다른 문단
    ParagraphWithObject,
}

impl Follows {
    fn paragraph(paragraph: &Paragraph) -> Self {
        if has_objects(paragraph) {
            Follows::ParagraphWithObject
        } else {
            Follows::Paragraph
        }
    }
}

fn has_objects(paragraph: &Paragraph) -> bool {
    let is_object = |inline: &Inline| matches!(inline, Inline::Control(control) if control.kind.is_object());
    paragraph.inlines().iter().any(is_object)
}

/// 앞줄이 끝나는 곳보다 오른쪽에 놓인 줄인가. 왼쪽 끝만 견주면 들여 쓴 문단을 옆에 놓인 것으로 잘못 알고, 너비가 0으로 적힌 줄은 끝나는 곳이 곧 왼쪽 끝이다.
fn is_beside(above: &Line, below: &Line) -> bool {
    below.left > above.left && below.left >= above.left + above.width
}

/// 앞줄의 위쪽 끝에서 다음 줄의 위쪽 끝까지, 우리 계산으로
fn own_gap(above: &Line, between: Between<'_>, styles: &Styles) -> HwpUnit {
    let paragraphs = between.map_or(HwpUnit::ZERO, |(upper, lower)| {
        let after = styles
            .para_shape(upper.para_shape)
            .map_or(HwpUnit::ZERO, |shape| styles.length(shape.space_after));
        after
            + styles
                .para_shape(lower.para_shape)
                .map_or(HwpUnit::ZERO, |shape| styles.length(shape.space_before))
    });
    above.height + above.spacing + paragraphs
}

/// 본문이 놓이는 네모
fn body_frame(page: &PageSetup) -> Frame {
    Frame {
        left: page.left + page.gutter,
        top: page.top + page.header,
        width: column_width(page),
        height: body_height(page),
    }
}

pub fn column_width(page: &PageSetup) -> HwpUnit {
    page.width - page.left - page.right - page.gutter
}

pub fn body_height(page: &PageSetup) -> HwpUnit {
    page.height - page.top - page.header - page.bottom - page.footer
}
