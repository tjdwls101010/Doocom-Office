//! 클립보드의 엔진 쪽. 고른 것을 문서 조각으로 떼어 내고, 다른 문서의 조각을 모양과 그림까지 옮겨 붙인다.
//!
//! 성진: 조각은 프로그램 안에서만 오간다. 창 사이에는 이것을 그대로 주고, 다른 프로그램이나 따로 뜬 우리 앱에는 HTML과 일반 글을 준다. hwpx로 새 개체를 쓸 수 있게 되면 조각을 hwpx로 적어 프로그램 사이에서도 잃는 것 없이 옮긴다.

use crate::{
    edit::is_visible,
    html,
    picked::Selected,
    registry::{CommandError, Context},
    session::Session,
    text_export::export,
};
use doocom_model::{
    document::Document,
    field::FieldKind,
    object::{Object, Shape, ShapeKind},
    paragraph::{Control, List, Paragraph, Setting, new_pair_token},
    position::{ParagraphPath, Position},
    resource::{Resource, ResourceData},
    save,
    shown::{Shown, blanks, shown},
    source_token::SourceToken,
    style::{
        BorderFill, BorderFillId, Bullet, BulletId, CharShape, CharShapeId, FromOne, Heading, NumberingId, ParaHead,
        ParaShape, ParaShapeId, PerScript, ResourceId, Script, StyleId, Styles,
    },
    table::{Block, Table},
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

/// 이름표로 부를 수 있게 남겨 두는 조각의 수. 붙임판에는 마지막에 복사한 것만 있지만, 여러 창이 엇갈려 복사하는 사이를 견딘다.
const KEPT: usize = 4;

static NAMED: Mutex<VecDeque<(String, Clip)>> = Mutex::new(VecDeque::new());

/// 떼어 낸 문서 조각
#[derive(Clone, Debug)]
pub struct Clip {
    paragraphs: Vec<Paragraph>,
    /// 떼어 낸 문서의 그림 목록 그대로. 같은 문서에 붙일 때 이미 있는 그림인지 안다.
    stored: Arc<FromOne<Resource>>,
    /// 조각이 쓰는 모양 표와 그림. 그림의 내용은 조각이 갖고 있어, 원래 문서를 닫아도 붙일 수 있다.
    document: Document,
    /// 셀 블록이면 참이다. 표의 칸에 붙이면 칸마다 채운다.
    cells: bool,
    /// 떼어 낸 문서의 이름표. 파일에서 연 문서에만 있다.
    home: Option<SourceToken>,
}

/// 붙일 때의 모양
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PasteStyle {
    /// 원래 모양을 지킨다.
    #[default]
    Keep,
    /// 붙일 자리의 글자 모양과 문단 모양을 따른다.
    Match,
}

impl Clip {
    /// 다른 프로그램에 줄 HTML
    pub fn html(&self) -> String {
        html::write(&self.document, &self.shared())
    }

    /// 다른 프로그램에 줄 일반 글
    pub fn text(&self) -> String {
        let own = export(&self.document, self.shared().iter(), false).text;
        own.strip_suffix('\n').unwrap_or(&own).to_owned()
    }

    pub(crate) fn is_cells(&self) -> bool {
        self.cells
    }

    pub(crate) fn insert(
        &self,
        context: &mut Context<'_>,
        style: PasteStyle,
        at: Position,
    ) -> Result<Position, CommandError> {
        let own = moved(context, self, style, &at, |_| false);
        context.draft.insert_paragraphs(&at, own).map_err(CommandError::Refused)
    }

    /// 셀 블록을 표의 `corner`(줄, 칸)부터 칸마다 채운다.
    pub(crate) fn fill(
        &self,
        context: &mut Context<'_>,
        style: PasteStyle,
        owner: &Position,
        corner: (u16, u16),
    ) -> Result<Position, CommandError> {
        fill_cells(context, self, style, owner, corner)
    }

    /// 글로만 주고받는 곳(명령의 인자, 붙임판)에서 이 조각을 부를 이름표. 이 프로그램이 떠 있는 동안, 뒤에 `KEPT`개를 더 복사하기 전까지 통한다.
    pub fn name(&self) -> String {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let name = format!(
            "doocom-clip-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let mut kept = NAMED.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.len() >= KEPT {
            kept.pop_front();
        }
        kept.push_back((name.clone(), self.clone()));
        name
    }

    pub(crate) fn named(name: &str) -> Option<Clip> {
        let kept = NAMED.lock().unwrap_or_else(PoisonError::into_inner);
        kept.iter().find(|(own, _)| own == name).map(|(_, clip)| clip.clone())
    }

    fn shared(&self) -> Vec<Arc<Paragraph>> {
        self.paragraphs.iter().cloned().map(Arc::new).collect()
    }
}

impl Session {
    /// 고른 글, 칸, 개체의 조각. 고른 것이 없으면 `None`이다.
    pub fn copy(&mut self) -> Option<Clip> {
        self.commit_composing();
        let document = self.document();
        let (paragraphs, cells) = match self.selected() {
            Selected::Caret { .. } => return None,
            Selected::Text { .. } => {
                let own = self.selection()?;
                let (first, last) = (own.start.path.index(), own.end.path.index());
                if !own.start.path.same_list(&own.end.path) {
                    // 본문은 구역을 넘어 고를 수 있다.
                    let paragraphs = document
                        .paragraphs()
                        .filter(|(path, _)| (&own.start.path..=&own.end.path).contains(&path));
                    let cut = paragraphs.map(|(path, paragraph)| {
                        let from = if path == own.start.path { own.start.offset } else { 0 };
                        let to = if path == own.end.path {
                            own.end.offset
                        } else {
                            paragraph.len()
                        };
                        piece(paragraph, from, to)
                    });
                    (cut.collect(), false)
                } else {
                    let cut = (first..=last).filter_map(|index| {
                        let paragraph = document.paragraph(&own.start.path.with_index(index))?;
                        let from = if index == first { own.start.offset } else { 0 };
                        let to = if index == last { own.end.offset } else { paragraph.len() };
                        Some(piece(paragraph, from, to))
                    });
                    (cut.collect(), false)
                }
            }
            Selected::Object { object } => (vec![self.object_piece(&object.resolve(document).ok()?, None)?], false),
            Selected::Cells { table, cells, .. } => {
                let at = table.resolve(document).ok()?;
                let block = self.looking(|context| context.cells(&table, Some(cells))).ok()?;
                (vec![self.object_piece(&at, Some(block))?], true)
            }
        };
        let mut own = Clip {
            paragraphs: fresh(paragraphs),
            stored: document.resources.clone(),
            document: Document {
                styles: document.styles.clone(),
                resources: document.resources.clone(),
                sections: document.sections.iter().map(empty).collect(),
                ..Document::default()
            },
            cells,
            home: document.sections.iter().find_map(|own| own.source),
        };
        self.fill(&mut own);
        Some(own)
    }

    /// 개체 하나만 든 문단. `block`이 있으면 표에서 그 칸들만 남긴다.
    fn object_piece(&self, at: &Position, block: Option<Block>) -> Option<Paragraph> {
        let own = self.document().paragraph(&at.path)?;
        let mut own = piece(own, at.offset, at.offset + 1);
        if let (Some(block), Some(control)) = (block, own.control_mut(0)) {
            crop(control, block)?;
        }
        Some(own)
    }

    /// 조각이 쓰는 그림의 내용을 원본에서 꺼내 담는다. 쓰지 않는 그림은 담지 않는다.
    fn fill(&self, clip: &mut Clip) {
        let mut used = vec![];
        clip.paragraphs.iter_mut().for_each(|own| {
            visit(own, &mut |control| pictures(control, &mut |id| used.push(*id)));
        });
        let styles = &clip.document.styles;
        let fills = styles.border_fills.as_slice().iter().filter_map(|own| own.fill.image);
        used.extend(fills.map(|own| own.image.resource));
        used.extend(
            styles
                .bullets
                .as_slice()
                .iter()
                .filter_map(|own| own.image)
                .map(|own| own.resource),
        );
        let resources = Arc::make_mut(&mut clip.document.resources);
        for (at, own) in resources.iter_mut().enumerate() {
            let ResourceData::Stored(token) = own.data else {
                continue;
            };
            let wanted = used.contains(&ResourceId(at as u32 + 1));
            let bytes = wanted.then(|| self.origin().resource(token)).flatten();
            own.data = bytes.map_or(ResourceData::Missing, |bytes| ResourceData::New(bytes.into()));
        }
    }

    /// 고른 것을 떼어 내며 문서에서 지운다.
    pub fn cut(&mut self) -> Result<Option<Clip>, CommandError> {
        let own = self.copy();
        if own.is_some() {
            self.delete_named("오려 두기")?;
        }
        Ok(own)
    }

    /// 조각을 커서에 붙인다. 고른 글이 있으면 바꿔 넣는다. 되돌리기 한 번이다.
    pub fn paste(&mut self, clip: &Clip, style: PasteStyle) -> Result<(), CommandError> {
        if let (true, Selected::Cells { table, cells, .. }) = (clip.cells, self.selected()) {
            let at = table.resolve(self.document()).map_err(CommandError::Refused)?;
            return self.edit_with(PASTING, |context| {
                let block = context.cells(&table, Some(cells))?;
                fill_cells(context, clip, style, &at, (block.top, block.left))
            });
        }
        // 셀 블록을 칸 안의 커서에 붙이면 그 칸부터 채운다.
        if let (true, None, Some((owner, list))) = (clip.cells, self.selection(), self.caret().path.owner()) {
            let document = self.document();
            let own = document.paragraph(&owner.path);
            let control = own.and_then(|own| own.controls().find(|(at, _)| *at == owner.offset));
            let cell = control.and_then(|(_, own)| own.table.as_deref()?.cells.get(list));
            if let Some(corner) = cell.map(|cell| (cell.row, cell.column)) {
                return self.edit_with(PASTING, |context| fill_cells(context, clip, style, &owner, corner));
            }
        }
        self.replace_selection(PASTING, |context, at| clip.insert(context, style, at))
    }

    /// 다른 프로그램에서 복사한 HTML을 붙인다.
    pub fn paste_html(&mut self, html: &str, style: PasteStyle) -> Result<(), CommandError> {
        self.replace_selection(PASTING, |context, at| {
            crate::cmd::paste::insert(context, at, html, style)
        })
    }
}

/// 되돌리기가 말할 이름
const PASTING: &str = "붙이기";

/// 글이 없는 구역. 조각의 개요 번호가 무엇인지 알려면 구역의 설정이 있어야 한다.
fn empty(own: &Arc<doocom_model::document::Section>) -> Arc<doocom_model::document::Section> {
    Arc::new(doocom_model::document::Section {
        paragraphs: vec![],
        source: None,
        ..doocom_model::document::Section::clone(own)
    })
}

/// 문단의 한 부분. 문서의 내용이 아닌 글은 뺀다. 지운 글은 표시를 떼면 산 글이 되고, 안내문은 누름틀과 함께 고른 것만 안내문이다.
fn piece(own: &Paragraph, from: usize, to: usize) -> Paragraph {
    let mut out = own.clone();
    let shown = shown(own, false);
    let whole: Vec<_> = blanks(own)
        .into_iter()
        .filter(|own| from <= own.begin && own.end < to)
        .collect();
    out.remove(to..own.len());
    for at in (from..to.min(shown.len())).rev() {
        let dead = match shown[at] {
            Shown::Hidden | Shown::Deleted => true,
            Shown::Guide => !whole.iter().any(|own| own.holds(at)),
            Shown::Plain | Shown::Inserted => false,
        };
        if dead {
            out.remove(at..at + 1);
        }
    }
    out.remove(0..from.min(out.len()));
    out
}

/// 문서에 하나만 있어야 하는가. 책갈피는 이름이 둘이 되고, 메모와 교정 부호는 번호로 이어져 있다.
fn is_single(own: &Control) -> bool {
    match &own.setting {
        Some(Setting::Bookmark(_)) => true,
        Some(Setting::Field(own)) => matches!(
            own.kind,
            FieldKind::Bookmark | FieldKind::Memo | FieldKind::Proofreading(_)
        ),
        _ => false,
    }
}

/// 이 표시를 조각에 담는가. 변경 추적은 붙인 사람이 한 일이 아니다. 문서에 하나만 있어야 하는 책갈피와 메모는 담아 두고 붙일 때 정한다: 오려 냈으면 문서에 없으므로 되살려야 한다.
fn is_copied(own: &Control) -> bool {
    match &own.setting {
        Some(Setting::Bookmark(_)) => true,
        Some(Setting::Field(own)) => !matches!(own.kind, FieldKind::Proofreading(_)),
        Some(Setting::Highlight(_) | Setting::CharStyle(_)) => true,
        _ => false,
    }
}

/// 같은 글을 새 문단들로. 한 문단이나 컨트롤이 문서의 두 곳에 있으면 번호가 섞이고, 원본의 이름표가 겹치면 저장할 때 어느 것이 원본인지 모른다.
///
/// 구역 설정처럼 보이지 않는 것은 뺀다. 붙인 곳의 용지가 바뀐다. 누름틀과 형광펜처럼 두르는 것은 두 끝이 다 있을 때만 옮긴다.
fn fresh(mut own: Vec<Paragraph>) -> Vec<Paragraph> {
    let controls = || own.iter().flat_map(|own| own.controls()).map(|(_, own)| own);
    let ends: HashSet<_> = controls()
        .filter(|own| !own.begins_pair())
        .filter_map(|own| own.pair)
        .collect();
    let begins = controls().filter(|own| own.begins_pair() && is_copied(own));
    let whole: HashSet<_> = begins
        .filter_map(|own| own.pair)
        .filter(|own| ends.contains(own))
        .collect();
    for own in &mut own {
        own.source = None;
        own.breaks = Default::default();
        own.merged = false;
        let left = |own: &Control| match own.pair {
            Some(own) => whole.contains(&own),
            None => is_visible(own) || is_copied(own),
        };
        let dropped: Vec<usize> = own.controls().filter(|(_, own)| !left(own)).map(|(at, _)| at).collect();
        dropped.into_iter().rev().for_each(|at| own.remove(at..at + 1));
        let places: Vec<usize> = own.controls().map(|(at, _)| at).collect();
        for at in places {
            let Some(control) = own.control_mut(at) else { continue };
            if control.pair.is_some() {
                control.source = None;
            }
            for list in &mut control.lists {
                // 여기서도 지운 글의 표시를 떼므로 그 글을 먼저 뺀다.
                let inside = list.paragraphs.iter().map(|own| piece(own, 0, own.len()));
                let inside = fresh(inside.collect());
                list.paragraphs = inside.into_iter().map(Arc::new).collect();
            }
        }
    }
    renew_pairs(&mut own);
    own
}

/// 새 구역이 물려받는 바탕쪽의 글. 같은 문단이나 짝이 문서의 두 곳에 있지 않게 새로 만들고, 하나만 있어야 하는 것은 앞 구역에 남긴다. 나머지는 보이지 않는 것까지 그대로다.
pub(crate) fn inherited(list: &List) -> List {
    let mut own: Vec<Paragraph> = list.paragraphs.iter().map(|own| Paragraph::clone(own)).collect();
    let controls = own.iter().flat_map(|own| own.controls()).map(|(_, own)| own);
    let single: HashSet<_> = controls
        .filter(|own| is_single(own))
        .filter_map(|own| own.pair)
        .collect();
    for own in &mut own {
        own.source = None;
        let left = |own: &Control| is_single(own) || own.pair.is_some_and(|own| single.contains(&own));
        let left: Vec<usize> = own.controls().filter(|(_, own)| left(own)).map(|(at, _)| at).collect();
        left.into_iter().rev().for_each(|at| own.remove(at..at + 1));
        let places: Vec<usize> = own.controls().map(|(at, _)| at).collect();
        for at in places {
            let Some(control) = own.control_mut(at) else { continue };
            if control.pair.is_some() {
                control.source = None;
            }
            control.lists = control.lists.iter().map(inherited).collect();
        }
    }
    renew_pairs(&mut own);
    List {
        role: list.role,
        paragraphs: own.into_iter().map(Arc::new).collect(),
    }
}

/// 문서에 하나만 있어야 하는 것 가운데 이미 있는 것들
struct Known {
    bookmarks: HashSet<String>,
    memos: HashSet<u32>,
    /// 조각을 떼어 낸 문서인가. 메모의 모양은 문서마다 달라 다른 문서로는 옮기지 않는다.
    is_same: bool,
}

impl Known {
    /// `leaves`인 문단은 곧 조각의 글로 바뀌므로 세지 않는다.
    fn of(document: &Document, clip: &Clip, leaves: impl Fn(&ParagraphPath) -> bool) -> Known {
        let mut out = Known {
            bookmarks: HashSet::new(),
            memos: HashSet::new(),
            is_same: clip.home.is_some() && document.sections.iter().any(|own| own.source == clip.home),
        };
        for (_, own) in document.every_paragraph().filter(|(path, _)| !leaves(path)) {
            for (_, own) in own.controls() {
                match &own.setting {
                    Some(Setting::Bookmark(name)) => drop(out.bookmarks.insert(name.clone())),
                    Some(Setting::Field(own)) if own.kind == FieldKind::Bookmark => {
                        out.bookmarks.insert(own.name.clone());
                    }
                    Some(Setting::Field(own)) if own.kind == FieldKind::Memo => drop(out.memos.insert(own.number)),
                    _ => {}
                }
            }
        }
        out
    }

    fn has(&self, own: &Control) -> bool {
        match &own.setting {
            Some(Setting::Bookmark(name)) => self.bookmarks.contains(name),
            Some(Setting::Field(own)) if own.kind == FieldKind::Bookmark => self.bookmarks.contains(&own.name),
            Some(Setting::Field(own)) if own.kind == FieldKind::Memo => {
                !self.is_same || self.memos.contains(&own.number)
            }
            _ => false,
        }
    }
}

/// 문서에 이미 있는 책갈피와 메모를 조각에서 뺀다. 두르던 글은 남는다.
fn drop_known(own: &mut [Paragraph], known: &Known) {
    let mut pairs = HashSet::new();
    own.iter_mut().for_each(|own| {
        visit(own, &mut |own| {
            if known.has(own) {
                pairs.extend(own.pair);
            }
        });
    });
    fn strip(own: &mut Paragraph, unwanted: &impl Fn(&Control) -> bool) {
        let left: Vec<usize> = own
            .controls()
            .filter(|(_, own)| unwanted(own))
            .map(|(at, _)| at)
            .collect();
        left.into_iter().rev().for_each(|at| own.remove(at..at + 1));
        let places: Vec<usize> = own.controls().map(|(at, _)| at).collect();
        for at in places {
            let Some(control) = own.control_mut(at) else { continue };
            for own in control.lists.iter_mut().flat_map(|list| &mut list.paragraphs) {
                strip(Arc::make_mut(own), unwanted);
            }
        }
    }
    let unwanted = |own: &Control| match own.pair {
        Some(pair) => pairs.contains(&pair),
        None => known.has(own),
    };
    own.iter_mut().for_each(|own| strip(own, &unwanted));
}

/// 짝마다 새 이름표를 준다. 같은 조각을 두 번 붙여도 짝이 섞이지 않는다.
fn renew_pairs(own: &mut [Paragraph]) {
    let mut renewed = HashMap::new();
    for own in own {
        visit(own, &mut |control| {
            control.pair = control
                .pair
                .map(|own| *renewed.entry(own).or_insert_with(new_pair_token));
        });
    }
}

/// 표에서 네모 안의 칸만 남긴다.
fn crop(control: &mut Control, block: Block) -> Option<()> {
    let table = control.table.as_deref()?;
    let (rows, columns) = (table.rows, table.columns);
    let cropped = control.edit_table(|own| {
        if block.bottom < rows {
            own.delete_rows(block.bottom..rows)?;
        }
        if block.top > 0 {
            own.delete_rows(0..block.top)?;
        }
        if block.right < columns {
            own.delete_columns(block.right..columns)?;
        }
        if block.left > 0 {
            own.delete_columns(0..block.left)?;
        }
        Ok(())
    });
    cropped.ok()?;
    control.lists.truncate(control.table.as_deref()?.cells.len());
    if let Some(frame) = &mut control.frame {
        frame.caption = None;
    }
    Some(())
}

/// 문단과 그 안의 모든 컨트롤
fn visit(own: &mut Paragraph, look: &mut impl FnMut(&mut Control)) {
    let places: Vec<usize> = own.controls().map(|(at, _)| at).collect();
    for at in places {
        if let Some(control) = own.control_mut(at) {
            look(control);
            for own in control.lists.iter_mut().flat_map(|list| &mut list.paragraphs) {
                visit(Arc::make_mut(own), look);
            }
        }
    }
}

/// 컨트롤이 가리키는 그림의 번호들
pub(crate) fn pictures(control: &mut Control, look: &mut impl FnMut(&mut ResourceId)) {
    fn shape(own: &mut Shape, look: &mut impl FnMut(&mut ResourceId)) {
        if let Some(image) = &mut own.fill.image {
            look(&mut image.image.resource);
        }
        match &mut own.kind {
            ShapeKind::Picture(own) => own.image.iter_mut().for_each(|own| look(&mut own.resource)),
            ShapeKind::Embedded(own) => own.resource.iter_mut().chain(&mut own.chart).for_each(look),
            ShapeKind::Group(children) => children.iter_mut().for_each(|own| shape(own, look)),
            _ => {}
        }
    }
    if let Some(Object::Shape(own)) = control.object.as_deref_mut() {
        shape(own, look);
    }
}

/// 조각의 문단들을 이 문서의 모양 번호로 바꾼 것
fn moved(
    context: &mut Context<'_>,
    clip: &Clip,
    style: PasteStyle,
    at: &Position,
    leaves: impl Fn(&ParagraphPath) -> bool,
) -> Vec<Paragraph> {
    let mut own = clip.paragraphs.clone();
    drop_known(&mut own, &Known::of(&context.draft.document, clip, leaves));
    let document = &mut context.draft.document;
    let mut added: HashMap<ResourceId, ResourceId> = HashMap::new();
    let mut place = |id: ResourceId, document: &mut Document| -> ResourceId {
        let here = document.resources.get(id.0);
        if here.is_some() && here == clip.stored.get(id.0) {
            return id;
        }
        let own = clip.document.resources.get(id.0);
        *added
            .entry(id)
            .or_insert_with(|| own.map_or(id, |own| resource(document, own)))
    };
    own.iter_mut().for_each(|own| {
        visit(own, &mut |control| {
            pictures(control, &mut |id| *id = place(*id, document))
        });
    });
    if !Arc::ptr_eq(&document.styles, &clip.document.styles) {
        let mut styles = Styles::clone(&document.styles);
        let mut transfer = Transfer {
            from: &clip.document.styles,
            to: &mut styles,
            picture: &mut |id| place(id, document),
            is_older: false,
            chars: HashMap::new(),
            paras: HashMap::new(),
            borders: HashMap::new(),
            styles: HashMap::new(),
        };
        own.iter_mut().for_each(|own| transfer.paragraph(own));
        if styles != *document.styles {
            document.styles = Arc::new(styles);
        }
    }
    renumber(&context.draft.document, &mut own);
    renew_pairs(&mut own);
    if let (PasteStyle::Match, Some(host)) = (style, context.draft.paragraph(&at.path)) {
        // 거기에 글을 치면 갖게 될 모양이다.
        let before = if at.offset > host.text_start() {
            at.offset - 1
        } else {
            at.offset
        };
        let shape = host.shape_at(before);
        for own in &mut own {
            (own.para_shape, own.style) = (host.para_shape, host.style);
            plain(own, shape);
        }
    }
    own
}

/// 안에 든 글까지 글자 모양을 하나로
fn plain(own: &mut Paragraph, shape: CharShapeId) {
    own.set_shape(0..own.len(), shape);
    own.set_end_shape(shape);
    visit(own, &mut |control| {
        for own in control.lists.iter_mut().flat_map(|list| &mut list.paragraphs) {
            let own = Arc::make_mut(own);
            own.set_shape(0..own.len(), shape);
            own.set_end_shape(shape);
        }
    });
}

/// 붙인 도형에 이 문서에서 쓰지 않은 번호를 준다.
fn renumber(document: &Document, own: &mut [Paragraph]) {
    let shapes = document.every_paragraph().flat_map(|(_, own)| own.controls());
    let used = shapes.filter_map(|(_, own)| match own.object.as_deref() {
        Some(Object::Shape(own)) => Some(own.id),
        _ => None,
    });
    let mut next = used.max().unwrap_or(0);
    for own in own {
        visit(own, &mut |control| {
            if let Some(Object::Shape(own)) = control.object.as_deref_mut() {
                next = next.wrapping_add(1).max(1);
                own.id = next;
            }
        });
    }
}

/// 내용이 같은 그림이 있으면 그것을 쓴다.
fn resource(document: &mut Document, own: &Resource) -> ResourceId {
    let known = document.resources.as_slice().iter().position(|other| other == own);
    known.map_or_else(
        || save::add_resource(document, own.clone()),
        |at| ResourceId(at as u32 + 1),
    )
}

/// 같은 문서의 옛 문단들이 가리키는 모양을 지금의 표로 옮긴다. 문단마다 그때의 표를 준다. 그림은 늘기만 하므로 번호가 그대로다.
pub(crate) fn transplant<'a>(own: impl IntoIterator<Item = (&'a Styles, &'a mut Paragraph)>, to: &mut Styles) {
    let mut groups: HashMap<*const Styles, (&Styles, Vec<&mut Paragraph>)> = HashMap::new();
    for (from, own) in own {
        groups.entry(from).or_insert((from, vec![])).1.push(own);
    }
    for (from, own) in groups.into_values() {
        let mut transfer = Transfer {
            from,
            to,
            picture: &mut |id| id,
            is_older: true,
            chars: HashMap::new(),
            paras: HashMap::new(),
            borders: HashMap::new(),
            styles: HashMap::new(),
        };
        own.into_iter().for_each(|own| transfer.paragraph(own));
    }
}

/// 글자 모양 하나를 다른 표로 옮긴다. 두 표가 갈라진 뒤에 저마다 글꼴을 더했으면 같은 번호가 다른 글꼴이다.
pub(crate) fn transplant_shape(shape: CharShapeId, from: &Styles, to: &mut Styles) -> CharShapeId {
    let mut transfer = Transfer {
        from,
        to,
        picture: &mut |id| id,
        is_older: false,
        chars: HashMap::new(),
        paras: HashMap::new(),
        borders: HashMap::new(),
        styles: HashMap::new(),
    };
    transfer.char(shape)
}

/// 다른 문서의 모양을 이 문서의 표로 옮긴다. 뜻이 같은 모양이 있으면 그것을 다시 쓴다.
struct Transfer<'a> {
    from: &'a Styles,
    to: &'a mut Styles,
    picture: &'a mut dyn FnMut(ResourceId) -> ResourceId,
    /// `from`이 `to`의 옛것인가. 그러면 번호가 같고 내용이 같은 것은 그대로 쓴다. 내용만 같은 다른 번호 목록을 고르면 번호가 거기에 이어진다.
    is_older: bool,
    chars: HashMap<CharShapeId, CharShapeId>,
    paras: HashMap<ParaShapeId, ParaShapeId>,
    borders: HashMap<BorderFillId, BorderFillId>,
    styles: HashMap<StyleId, StyleId>,
}

impl Transfer<'_> {
    fn paragraph(&mut self, own: &mut Paragraph) {
        own.para_shape = self.para(own.para_shape);
        own.style = self.style(own.style);
        let ids: Vec<_> = own.shapes().iter().map(|run| run.shape).collect();
        let map: HashMap<_, _> = ids.into_iter().map(|id| (id, self.char(id))).collect();
        let end = own.shape_at(own.len());
        own.map_shapes(0..own.len(), |id| map.get(&id).copied().unwrap_or(id));
        own.set_end_shape(map.get(&end).copied().unwrap_or(end));
        let places: Vec<(usize, Arc<Control>)> = own.controls().map(|(at, own)| (at, own.clone())).collect();
        for (at, old) in places {
            // 옮길 것이 없으면 그대로 나누어 갖는다. 문단들이 주고받은 설정은 가리키는 곳으로 알아본다.
            let mut new = Control::clone(&old);
            self.control(&mut new);
            if new != *old
                && let Some(own) = own.control_mut(at)
            {
                *own = new;
            }
        }
    }

    fn control(&mut self, control: &mut Control) {
        if let Some(table) = control.table.as_deref_mut() {
            self.table(table);
        }
        if let Some(Object::Form(own)) = control.object.as_deref_mut() {
            own.char_shape = self.char(own.char_shape);
        }
        match &mut control.setting {
            Some(Setting::Overlap(own)) => {
                own.shapes.iter_mut().flatten().for_each(|id| *id = self.char(*id));
            }
            Some(Setting::Ruby(own)) => own.style = self.style(own.style),
            Some(Setting::CharStyle(id)) => *id = self.style(*id),
            _ => {}
        }
        for own in control.lists.iter_mut().flat_map(|list| &mut list.paragraphs) {
            let mut new = Paragraph::clone(own);
            self.paragraph(&mut new);
            if new != **own {
                *own = Arc::new(new);
            }
        }
    }

    fn table(&mut self, own: &mut Table) {
        own.border_fill = own.border_fill.map(|id| self.border(id));
        for cell in &mut own.cells {
            cell.border_fill = cell.border_fill.map(|id| self.border(id));
        }
        for zone in &mut own.zones {
            zone.border_fill = zone.border_fill.map(|id| self.border(id));
        }
    }

    fn char(&mut self, id: CharShapeId) -> CharShapeId {
        if let Some(known) = self.chars.get(&id) {
            return *known;
        }
        // 두 표가 갈라진 뒤에 저마다 글꼴이나 테두리를 더했으면, 모양이 같아 보여도 가리키는 것이 다르다.
        let points_same = |own: &CharShape| {
            let mut fonts = Script::ALL
                .into_iter()
                .map(|script| (script, usize::from(own.font[script])));
            fonts.all(|(script, at)| self.from.fonts[script].get(at) == self.to.fonts[script].get(at))
                && own.border_fill.is_none_or(|id| self.has_same_border(id))
        };
        let own = self.from.char_shape(id);
        if self.is_older && own == self.to.char_shape(id) && own.is_none_or(points_same) {
            return id;
        }
        let own = self.from.char_shape(id).cloned().unwrap_or_default();
        let mut font = PerScript::default();
        for script in Script::ALL {
            let name = self.from.fonts[script].get(usize::from(own.font[script]));
            let known = name.and_then(|name| {
                let same = |own: &doocom_model::style::FontFace| own.name == name.name;
                let known = self.to.fonts[script].iter().position(same);
                known.map_or_else(
                    || self.to.intern_font(script, name.clone()),
                    |at| u16::try_from(at).ok(),
                )
            });
            font.0[script as usize] = known.unwrap_or(0);
        }
        let border_fill = own.border_fill.map(|id| self.border(id));
        let new = self.to.intern_char_shape(CharShape {
            font,
            border_fill,
            ..own
        });
        self.chars.insert(id, new);
        new
    }

    fn para(&mut self, id: ParaShapeId) -> ParaShapeId {
        if let Some(known) = self.paras.get(&id) {
            return *known;
        }
        let points_same = |own: &ParaShape| {
            self.from.tab_stops(own.tab_stops) == self.to.tab_stops(own.tab_stops)
                && own.border.fill.is_none_or(|id| self.has_same_border(id))
                && match own.heading {
                    Heading::Number { numbering: id, .. } => {
                        self.from.numberings.get(id.0) == self.to.numberings.get(id.0)
                    }
                    Heading::Bullet { bullet: id, .. } => self.from.bullets.get(id.0) == self.to.bullets.get(id.0),
                    _ => true,
                }
        };
        let own = self.from.para_shape(id);
        if self.is_older && own == self.to.para_shape(id) && own.is_none_or(points_same) {
            return id;
        }
        let mut own: ParaShape = self.from.para_shape(id).cloned().unwrap_or_default();
        let tabs = self.from.tab_stops(own.tab_stops).cloned().unwrap_or_default();
        own.tab_stops = self.to.intern_tab_stops(tabs);
        own.border.fill = own.border.fill.map(|id| self.border(id));
        own.heading = match own.heading {
            Heading::Number { numbering, level } => match self.numbering(numbering) {
                Some(numbering) => Heading::Number { numbering, level },
                None => Heading::None,
            },
            Heading::Bullet { bullet, level } => match self.bullet(bullet) {
                Some(bullet) => Heading::Bullet { bullet, level },
                None => Heading::None,
            },
            other => other,
        };
        let new = self.to.intern_para_shape(own);
        self.paras.insert(id, new);
        new
    }

    fn has_same_border(&self, id: BorderFillId) -> bool {
        self.from.border_fills.get(id.0) == self.to.border_fills.get(id.0)
    }

    fn border(&mut self, id: BorderFillId) -> BorderFillId {
        if let Some(known) = self.borders.get(&id) {
            return *known;
        }
        if self.is_older && self.has_same_border(id) {
            return id;
        }
        let mut own: BorderFill = self.from.border_fills.get(id.0).cloned().unwrap_or_default();
        if let Some(image) = &mut own.fill.image {
            image.image.resource = (self.picture)(image.image.resource);
        }
        let new = self.to.intern_border_fill(own);
        self.borders.insert(id, new);
        new
    }

    fn head(&mut self, own: &mut ParaHead) {
        own.char_shape = own.char_shape.map(|id| self.char(id));
    }

    fn numbering(&mut self, id: NumberingId) -> Option<NumberingId> {
        if self.is_older && self.from.numberings.get(id.0) == self.to.numberings.get(id.0) {
            return Some(id);
        }
        let mut own = self.from.numberings.get(id.0)?.clone();
        own.levels.iter_mut().for_each(|level| self.head(&mut level.head));
        Some(self.to.intern_numbering(own))
    }

    fn bullet(&mut self, id: BulletId) -> Option<BulletId> {
        let mut own: Bullet = self.from.bullets.get(id.0)?.clone();
        self.head(&mut own.head);
        if let Some(image) = &mut own.image {
            image.resource = (self.picture)(image.resource);
        }
        Some(self.to.intern_bullet(own))
    }

    /// 이름이 같은 스타일이 있으면 이 문서의 것을 쓴다. 문단의 모양은 원래 것이 그대로 남는다.
    fn style(&mut self, id: StyleId) -> StyleId {
        if let Some(known) = self.styles.get(&id) {
            return *known;
        }
        let Some(own) = self.from.named.get(id.0 as usize).cloned() else {
            return StyleId(0);
        };
        let known = self.to.named.iter().position(|other| other.name == own.name);
        let new = known.map_or_else(
            || {
                let new = StyleId(self.to.named.len() as u32);
                self.to.named.push(own.clone());
                new
            },
            |at| StyleId(at as u32),
        );
        // 다음 스타일이 서로를 가리킬 수 있어, 먼저 번호를 정하고 채운다.
        self.styles.insert(id, new);
        if known.is_none() {
            let (para, char, next) = (
                self.para(own.para_shape),
                self.char(own.char_shape),
                self.style(own.next),
            );
            let place = &mut self.to.named[new.0 as usize];
            (place.para_shape, place.char_shape, place.next) = (para, char, next);
        }
        new
    }
}

/// 셀 블록을 표의 `corner`(줄, 칸)부터 칸마다 채운다.
fn fill_cells(
    context: &mut Context<'_>,
    clip: &Clip,
    style: PasteStyle,
    owner: &Position,
    (top, left): (u16, u16),
) -> Result<Position, CommandError> {
    let inside = Position {
        path: ParagraphPath::inside(owner, 0, 0),
        offset: 0,
    };
    // 고른 칸의 글은 조각의 글로 바뀐다. 거기 있던 책갈피를 이미 있다고 보고 빼면 둘 다 없어진다.
    let source = clip.paragraphs.first().and_then(|own| own.controls().next());
    let source = source.and_then(|(_, own)| own.table.as_deref());
    let cells = context.draft.control(owner).and_then(|own| own.table.clone());
    let replaced = |list: usize| {
        let cell = cells.as_deref().and_then(|own| own.cells.get(list));
        cell.zip(source).is_some_and(|(cell, source)| {
            let mut starts = source.cells.iter().map(|own| (top + own.row, left + own.column));
            starts.any(|own| own == (cell.row, cell.column))
        })
    };
    let leaves = |path: &ParagraphPath| {
        let mut outer = std::iter::successors(path.owner(), |(own, _)| own.path.owner());
        outer.any(|(own, list)| own == *owner && replaced(list))
    };
    let paragraphs = moved(context, clip, style, &inside, leaves);
    let control = paragraphs
        .first()
        .and_then(|own| own.controls().next())
        .map(|(_, own)| own.clone());
    let source = control.as_ref().and_then(|own| Some((own, own.table.as_deref()?)));
    let target = context.draft.control(owner).cloned();
    let Some(((control, source), target)) = source.zip(target) else {
        return Err(CommandError::Internal("붙일 칸이나 표가 없다".into()));
    };
    let table = target.table.as_deref().cloned();
    let table = table.ok_or_else(|| CommandError::Internal("표의 틀이 없다".into()))?;
    if top + source.rows > table.rows || left + source.columns > table.columns {
        return Err(CommandError::Refused(format!(
            "붙일 칸이 {}줄 {}칸이라 여기서부터는 표({}줄 {}칸)를 벗어난다. 줄과 칸을 먼저 늘리거나 왼쪽 위의 칸을 선택한다",
            source.rows, source.columns, table.rows, table.columns
        )));
    }
    let mut last = 0;
    for (cell, list) in source.cells.iter().zip(&control.lists) {
        let (row, column) = (top + cell.row, left + cell.column);
        let Some(place) = table.cell_at(row, column) else {
            continue;
        };
        let target_cell = &table.cells[place];
        last = place;
        if (target_cell.row, target_cell.column) == (row, column) {
            context.draft.replace_list(owner, place, list.paragraphs.clone());
        } else if has_content(&list.paragraphs) {
            // 합친 칸의 가운데로 떨어져 들어갈 칸이 없는 글은 말없이 빠뜨리지 않고 그 합친 칸에 이어 넣는다.
            let empty = context
                .draft
                .control(owner)
                .and_then(|own| own.lists.get(place))
                .is_some_and(|own| !has_content(&own.paragraphs));
            if empty {
                context.draft.replace_list(owner, place, list.paragraphs.clone());
            } else {
                context.draft.append_list(owner, place, list.paragraphs.clone());
            }
        }
    }
    Ok(Position {
        path: ParagraphPath::inside(owner, last, 0),
        offset: 0,
    })
}

/// 빈 문단 하나뿐이 아닌, 남길 글이나 개체가 있는 목록인가
fn has_content(paragraphs: &[Arc<Paragraph>]) -> bool {
    paragraphs.len() > 1 || paragraphs.first().is_some_and(|own| !own.is_empty())
}

impl crate::edit::Draft {
    /// 목록 하나의 문단을 모두 바꾼다.
    fn replace_list(&mut self, owner: &Position, list: usize, own: Vec<Arc<Paragraph>>) {
        let first = ParagraphPath::inside(owner, list, 0);
        let Some(count) = self
            .control(owner)
            .and_then(|own| Some(own.lists.get(list)?.paragraphs.len()))
        else {
            return;
        };
        self.insert_whole(&first.with_index(count), own);
        (0..count).for_each(|_| self.remove(&first));
    }

    /// 목록 하나의 뒤에 문단들을 이어 붙인다.
    fn append_list(&mut self, owner: &Position, list: usize, own: Vec<Arc<Paragraph>>) {
        let first = ParagraphPath::inside(owner, list, 0);
        let Some(count) = self
            .control(owner)
            .and_then(|own| Some(own.lists.get(list)?.paragraphs.len()))
        else {
            return;
        };
        self.insert_whole(&first.with_index(count), own);
    }
}
