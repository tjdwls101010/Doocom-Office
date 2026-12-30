use crate::{
    address::{Address, ObjectAddress},
    clip::transplant_shape,
    cmd, compare,
    differ::{Hunk, widened},
    edit::{Draft, floats, is_visible},
    files::{self, FileFormat, Loaded, OpenError, Origin},
    follow::{Walk, stand},
    format::char::CharFormat,
    formats::Formats,
    history::{DELETING, DroppedWork, History, HistoryStep, LeftBehind, Moment, Past, TYPING, Typed},
    new_document,
    picked::{Picked, Selected},
    queries::kind_of,
    registry::{self, CommandError, CommandInfo, Context, Lay, Outcome},
    repeated::Whereabouts,
    review::{Comparing, Review, Reviewed, SpotId},
    rows::Rows,
    save_guard::{self, Expect, SaveError},
    trial::{Held, Trial},
};
use doocom_fonts::Fonts;
use doocom_layout::{Area, Caret, Composing, Layouter, Pages, Spot};
use doocom_model::{
    document::{Document, Section},
    paragraph::{Control, ControlKind, Inline, OBJECT, Paragraph, storable},
    position::{ParagraphPath, Position},
    protection::{Password, Protection},
    save::{self, SaveReport},
    shown::{Blank, Shown, blanks, shown},
    source_token::SourceToken,
    step::{ListPlace, Moved, Side, Step, map_through},
    stored_layout::StoredLayout,
    style::{CharShapeId, Styles},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    ops::Range,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use unicode_segmentation::UnicodeSegmentation;

/// 연 문서 하나. 문서를 바꾸는 유일한 통로다.
///
/// 조합 중인 글자는 문서에 넣지 않고 따로 들고 있다가 조판에만 얹는다. 확정되면 그때 명령 하나로 들어가므로, 조합하는 동안에는 되돌리기 기록이 생기지 않는다.
pub struct Session {
    document: Document,
    /// 마지막으로 열거나 저장한 내용. 사본에서 되살려 아직 저장한 적이 없으면 `None`이다.
    saved: Option<Document>,
    /// 디스크에 마지막으로 있던 문서의 보호. 사본에서 되살려 저장한 내용을 몰라도 이것은 안다.
    on_disk: Protection,
    origin: Origin,
    path: Option<PathBuf>,
    revision: String,
    layouter: Layouter,
    pages: Option<Pages>,
    history: History,
    /// 선택의 처음. 커서와 같으면 선택이 없다.
    anchor: Position,
    caret: Position,
    /// 줄이 나뉜 자리에 선 커서를 앞줄의 끝에 보일 것인가
    line_end: bool,
    composing: Option<Composition>,
    /// 다음에 넣을 글의 모양. 고른 글을 조합으로 바꿔 칠 때 지운 글의 모양이거나, 고른 글 없이 글자 모양을 바꿨을 때의 모양이다.
    typing: Option<Typing>,
    /// 글 대신 고른 칸이나 개체. 커서는 그 칸이나 개체 앞에 있다.
    pub(crate) picked: Option<Picked>,
    /// 글을 고르다가 다른 칸까지 넘어가 칸들을 골랐으면, 글을 고르기 시작한 자리
    began: Option<Position>,
    /// 위아래로 움직일 때 지키는 가로 위치
    column: Option<f64>,
    /// 마지막으로 되돌리거나 다시 실행해서 바뀐 문단들
    touched: Vec<ParagraphPath>,
    /// 마지막으로 저장하면서 허락한 손실
    accepted: Losses,
    /// 아직 문서에 있는 AI의 고침들과, 그 가운데 사람이 확인한 것
    pub(crate) review: Option<Arc<Review>>,
    pub(crate) confirmed: HashSet<SpotId>,
    pub(crate) reviewed: Option<Reviewed>,
    /// 다른 때나 다른 파일과 견주고 있으면 그것
    pub(crate) comparing: Option<Comparing>,
    pub(crate) whereabouts: Whereabouts,
    /// 원본에 든 그림마다, 꺼낼 수 있는지 들여다본 답. 이름표는 문서마다 달라 낡지 않는다.
    pub(crate) looked: HashMap<SourceToken, Result<(), String>>,
    /// 모양을 입혀 보는 중이면, 시작할 때 붙든 것
    pub(crate) trial: Option<Trial>,
}

/// 기록 목록의 한 줄에서 한 일
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct HistoryDetail {
    /// 바뀐 곳이 지금 있는 쪽(1부터). 그 문단이 이제 없으면 가까운 문단의 것이다.
    pub page: Option<usize>,
    pub kind: HistoryDetailKind,
    /// 지금 것의 앞부분. 지우기만 했으면 비고, 모양만 바꿨으면 그 문단의 처음이다. 개체면 넣은 것의 갈래(`table`, `picture`…)다.
    pub text: String,
    /// 옛것의 앞부분. 더하기만 했거나 모양만 바꿨으면 비었다. 개체면 지운 것의 갈래다.
    pub was: String,
}

/// 기록 한 줄에서 바뀐 것의 갈래. 이것이 있어야 `text`가 새로 쓴 글인지 그저 그 자리의 글인지 안다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryDetailKind {
    /// 글을 더하거나 지우거나 바꿨다. 그림이나 표도 함께 바꿨으면 글만 말한다.
    Text,
    /// 글도 개체도 그대로고 모양만 바꿨다.
    Look,
    /// 표나 그림 같은 개체를 넣거나 지우거나 다른 것으로 바꿨다.
    Object,
    /// 용지처럼 문단이 아닌 것만 바꿨다.
    #[default]
    Setting,
}

/// 바뀐 곳에서 사람에게 보일 것
struct Told {
    detail: HistoryDetail,
    /// 바뀐 글이 시작하는 곳(바꾼 뒤의 문서에서)과, 거기서부터 그 줄 안의 글
    at: Option<(Position, Vec<u16>)>,
}

fn told(before: &Document, after: &Document, own: &compare::Change) -> Told {
    const LONGEST: usize = 60;
    /// 한꺼번에 많이 바꾼 것은 앞부분만 본다.
    const MOST: usize = 200;
    const LINE: u16 = b'\n' as u16;
    // 문단들을 줄바꿈으로 이어, 문단을 나누거나 합친 것도 글의 차이로 본다. 문단끼리만 견주면 옮겨 갔을 뿐인 글을 지웠다고 한다.
    let joined = |document: &Document, paths: &[ParagraphPath]| {
        let (mut text, mut starts) = (vec![], vec![]);
        for path in paths.iter().take(MOST) {
            let Some(own) = document.paragraph(path) else { continue };
            if !starts.is_empty() {
                text.push(LINE);
            }
            starts.push((path.clone(), text.len()));
            text.extend_from_slice(own.units());
        }
        (text, starts)
    };
    let (old, _) = joined(before, &own.before.paragraphs);
    let (new, starts) = joined(after, &own.after.paragraphs);
    let mut head = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    // 이모지는 두 단위다. 앞이나 뒤의 절반이 같은 다른 이모지로 바꾼 것을 가운데에서 자르지 않는다.
    let is_low = |own: Option<&u16>| own.is_some_and(|own| (0xDC00..0xE000).contains(own));
    if is_low(old.get(head)) || is_low(new.get(head)) {
        head = head.saturating_sub(1);
    }
    let is_whole = own.before.paragraphs.len().max(own.after.paragraphs.len()) <= MOST;
    let rest = if is_whole { old.len().min(new.len()) - head } else { 0 };
    let tail = old.iter().rev().zip(new.iter().rev()).take(rest);
    let mut tail = tail.take_while(|(a, b)| a == b).count();
    if tail > 0 && is_low(old.get(old.len() - tail)) {
        tail -= 1;
    }
    let clean = |own: &[u16]| {
        let own = own.iter().copied().filter(|unit| *unit != OBJECT);
        let own = char::decode_utf16(own).map(|own| own.unwrap_or(char::REPLACEMENT_CHARACTER));
        // 줄이 바뀐 곳은 빈칸 하나로 보인다.
        let own = own.map(|own| if own == '\n' { ' ' } else { own });
        let own: String = own
            .filter(|own| !own.is_control())
            .skip_while(|own| own.is_whitespace())
            .take(LONGEST)
            .collect();
        own.trim_end().to_owned()
    };
    let written = &new[head..new.len() - tail];
    let (text, cut) = (clean(written), clean(&old[head..old.len() - tail]));
    // 바꾼 것은 무엇이 되었는지 알게 낱말과 수의 전체로 말한다. 넣거나 지우기만 한 것은 그 글 그대로다. 다만 수의 자릿수를 고친 것은 수를 바꾼 것이다.
    let hull = Hunk {
        old: head..old.len() - tail,
        new: head..new.len() - tail,
    };
    let wide = widened(vec![hull], &old, &new, (&[], &[])).pop();
    let is_digit = |own: &u16| char::from_u32((*own).into()).is_some_and(|own| own.is_ascii_digit());
    // 띄어 쓰지 않은 긴 글이면 넓힌 앞부분만 보이고 바뀐 글자는 잘려 나간다. 그때는 바뀐 글자만 말한다.
    let wide = wide.filter(|own| own.old.len().max(own.new.len()) <= LONGEST);
    let wide = wide.filter(|own| match (text.is_empty(), cut.is_empty()) {
        // 수의 가운데에 각주를 단 것처럼 개체 글자만 달라졌다.
        (true, true) => false,
        (false, false) => true,
        _ => old[own.old.clone()].iter().any(is_digit),
    });
    let (text, cut) = wide.map_or((text, cut), |own| (clean(&new[own.new]), clean(&old[own.old])));
    let detail = |kind: HistoryDetailKind, text: String, was: String| HistoryDetail {
        page: None,
        kind,
        text,
        was,
    };
    // 쓴 글의 첫 글자. 줄을 바꾸고 쓴 것이면 바꾼 뒤의 줄이다.
    let first = head + written.iter().take_while(|own| **own == LINE).count();
    let place = |unit: usize| {
        let (path, start) = starts.iter().rev().find(|(_, start)| *start <= unit)?;
        let line = new.get(unit..).unwrap_or_default().split(|own| *own == LINE).next();
        let position = Position {
            path: path.clone(),
            offset: unit - start,
        };
        Some((
            position,
            line.unwrap_or_default().iter().copied().take(LONGEST).collect(),
        ))
    };
    // 글의 양끝에 링크를 걸면 그 사이가 바뀐 범위지만 글은 같다.
    if text != cut {
        return Told {
            at: place(if text.is_empty() { head } else { first }),
            detail: detail(HistoryDetailKind::Text, text, cut),
        };
    }
    // 글에서 개체 글자를 지우고 나면 모양만 바꾼 것과 가를 수 없다. 앞뒤 문단에 달린 것을 갈래마다 세어 본다.
    let objects = |document: &Document, paths: &[ParagraphPath]| -> Vec<&'static str> {
        let all = paths.iter().take(MOST).filter_map(|path| document.paragraph(path));
        let kind = |own: &Arc<Control>| match own.kind {
            // 링크와 누름틀, 책갈피는 문서의 갈래를 셀 때의 개체가 아니지만, 넣고 지운 것은 한 일이다.
            ControlKind::FieldBegin => "field",
            ControlKind::Bookmark => "bookmark",
            ControlKind::Form => "form",
            _ => kind_of(own),
        };
        let all = all.flat_map(|own| own.controls().map(|(_, own)| kind(own)).collect::<Vec<_>>());
        all.filter(|own| *own != "unknown").collect()
    };
    let (gone, made) = (
        objects(before, &own.before.paragraphs),
        objects(after, &own.after.paragraphs),
    );
    let only = |own: &[&'static str], other: &[&'static str]| {
        let mut left = other.to_vec();
        let found = own
            .iter()
            .find(|own| match left.iter().position(|other| other == *own) {
                Some(at) => {
                    left.remove(at);
                    false
                }
                None => true,
            });
        found.map_or(String::new(), |own| (*own).to_owned())
    };
    let (put, taken) = (only(&made, &gone), only(&gone, &made));
    if !put.is_empty() || !taken.is_empty() {
        return Told {
            at: place(0),
            detail: detail(HistoryDetailKind::Object, put, taken),
        };
    }
    Told {
        at: place(0),
        detail: detail(HistoryDetailKind::Look, clean(&new), String::new()),
    }
}

/// `then`의 문단이 지금 문서의 어디인가. 문단은 고치지 않는 한 나누어 가지므로 같은 것을 찾고, 없으면 그 앞의 이웃이다. 문서를 처음부터 견주면 목록의 줄마다 수십 ms가 든다.
fn standing(then: &Document, path: &ParagraphPath, now: &Document) -> ParagraphPath {
    let (section, at) = (path.section(), path.body_index());
    let Some(old) = then.sections.get(section) else {
        return path.clone();
    };
    let find = |index: usize| {
        let wanted = old.paragraphs.get(index)?;
        now.sections.iter().enumerate().find_map(|(section, own)| {
            let found = own.paragraphs.iter().position(|other| Arc::ptr_eq(other, wanted))?;
            Some((section, found))
        })
    };
    if let Some((section, index)) = find(at) {
        return path.with_body(section, index);
    }
    let near = (1..=20).find_map(|back| Some((find(at.checked_sub(back)?)?, back)));
    let (section, index) = near.map_or((section, at), |((section, own), back)| (section, own + back));
    let count = now.sections.get(section).map_or(0, |own| own.paragraphs.len());
    ParagraphPath::body(section, index.min(count.saturating_sub(1)))
}

/// 용지나 구역의 설정이 달라진 첫 구역
fn changed_section(before: &Document, after: &Document) -> Option<usize> {
    let same =
        |(a, b): (&Arc<Section>, &Arc<Section>)| (&a.page, &a.outline, &a.setup) == (&b.page, &b.outline, &b.setup);
    before.sections.iter().zip(&after.sections).position(|own| !same(own))
}

/// 글도 칸도 제자리에 있는가. 고른 것의 자리가 그대로 맞는다.
fn keeps_places(steps: &[Step]) -> bool {
    let stays = |step: &Step| match step {
        Step::Format { .. } | Step::NewLists { .. } => true,
        Step::Lists { places, .. } => {
            let mut own = places.iter().enumerate();
            own.all(|(index, place)| matches!(place, ListPlace::At { list, after: 0 } if *list == index))
        }
        _ => false,
    };
    // 표의 맨 끝에 줄을 더하면 옛 칸은 모두 제자리지만, 명령은 새 줄에 커서를 둔다.
    let adds_cells = |step: &Step| match step {
        Step::Lists { owner, .. } => steps
            .iter()
            .any(|own| matches!(own, Step::NewLists { owner: at, .. } if at == owner)),
        _ => false,
    };
    steps.iter().all(|step| stays(step) && !adds_cells(step))
}

/// 커서를 움직이는 방법
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    LineStart,
    LineEnd,
    DocumentStart,
    DocumentEnd,
}

/// 다음에 넣을 글의 모양
#[derive(Clone)]
pub struct Typing {
    /// 그 모양이 든 표. 글을 넣기 전에는 문서를 바꾸지 않으므로 따로 들고 있는다.
    styles: Arc<Styles>,
    shape: CharShapeId,
}

/// 입력기가 조합하고 있는 글자
struct Composition {
    text: String,
    started: Duration,
    latest: Duration,
}

impl Session {
    pub fn open(path: &Path, password: Option<&Password>, fonts: Fonts) -> Result<Session, OpenError> {
        let mut session = Session::from_locked_bytes(&std::fs::read(path)?, password, fonts)?;
        session.path = Some(path.to_owned());
        Ok(session)
    }

    pub fn from_bytes(bytes: &[u8], fonts: Fonts) -> Result<Session, OpenError> {
        Session::from_locked_bytes(bytes, None, fonts)
    }

    pub fn from_locked_bytes(bytes: &[u8], password: Option<&Password>, fonts: Fonts) -> Result<Session, OpenError> {
        let loaded = files::load(bytes, password)?;
        let revision = files::revision(bytes);
        Ok(Session::with(loaded, revision, fonts))
    }

    /// 빈 문서. 처음 저장할 때 `format`으로 쓴다. 이 문서의 `revision`은 빈 글이다.
    pub fn new(format: FileFormat, fonts: Fonts) -> Session {
        let document = new_document::document();
        let loaded = Loaded {
            stored_layout: StoredLayout {
                opened: document.clone(),
                ..StoredLayout::default()
            },
            document,
            origin: Origin::new(format),
        };
        Session::with(loaded, String::new(), fonts)
    }

    pub(crate) fn with(loaded: Loaded, revision: String, fonts: Fonts) -> Session {
        let start = first_text(&loaded.document);
        Session {
            saved: Some(loaded.document.clone()),
            on_disk: loaded.document.protection.clone(),
            document: loaded.document,
            origin: loaded.origin,
            path: None,
            revision,
            layouter: Layouter::new(loaded.stored_layout, fonts),
            pages: None,
            history: History::default(),
            anchor: start.clone(),
            caret: start,
            line_end: false,
            composing: None,
            typing: None,
            picked: None,
            began: None,
            column: None,
            touched: vec![],
            accepted: Losses::default(),
            review: None,
            confirmed: HashSet::new(),
            reviewed: None,
            comparing: None,
            whereabouts: Whereabouts::default(),
            looked: HashMap::new(),
            trial: None,
        }
    }

    /// 지금 내용과 같은, 저장한 적 없는 새 문서. 입혀 보던 모양과 조합 중인 글자는 아직 문서의 것이 아니어서 빠지고, 이 문서의 것은 그대로 이어진다. 암호는 함께 가고 되돌리기 기록은 가지 않는다.
    ///
    /// 파일로 쓰고 다시 읽는 길은 쓰지 않는다. 담지 못하는 것을 말없이 잃고, 저장된 줄에서 배운 배치도 잃는다.
    pub fn duplicate(&self) -> Session {
        let document = self.kept().clone();
        let start = first_text(&document);
        Session {
            saved: None,
            on_disk: Protection::None,
            document,
            origin: self.origin.clone(),
            path: None,
            revision: String::new(),
            layouter: self.layouter.twin(),
            pages: None,
            history: History::default(),
            anchor: start.clone(),
            caret: start,
            line_end: false,
            composing: None,
            typing: None,
            picked: None,
            began: None,
            column: None,
            touched: vec![],
            accepted: Losses::default(),
            review: None,
            confirmed: HashSet::new(),
            reviewed: None,
            comparing: None,
            whereabouts: Whereabouts::default(),
            looked: HashMap::new(),
            trial: None,
        }
    }

    /// `Errand::fit`에 줄 사본. 확인하지 않은 AI의 고침까지 들고 간다. 새 결과가 거기에 더해진다.
    pub fn twin(&self) -> Session {
        Session {
            review: self.review.clone(),
            confirmed: self.confirmed.clone(),
            ..self.duplicate()
        }
    }

    /// 마지막으로 한 일들이 모두 `review`의 고침들을 넣은 것이면, 그것들을 되돌리고 참을 준다.
    pub(crate) fn undo_reviewed(&mut self, review: &Arc<Review>) -> bool {
        let mut expected = Some(review.clone());
        let mut count = 0;
        for (before, after, is_taken) in self.history.past() {
            let Some(own) = &expected else { break };
            let is_take = is_taken
                && after.review.as_ref().is_some_and(|other| Arc::ptr_eq(other, own))
                && !before.review.as_ref().is_some_and(|other| Arc::ptr_eq(other, own))
                && (count > 0 || after.document == self.document);
            // 앞의 부탁에서 확인한 것까지 되돌아간다.
            if !is_take || own.has_any(&self.confirmed) {
                return false;
            }
            count += 1;
            // 확인을 마친 옛 고침만 남은 순간이면 거기까지다.
            expected = before
                .review
                .clone()
                .filter(|own| !own.is_done(&before.document, &self.confirmed));
        }
        expected.is_none() && count > 0 && (0..count).all(|_| self.undo())
    }

    /// 초안을 만들며 함께 쓰는 것들: 문서, 커서, 배치하는 일
    pub(crate) fn workbench(&mut self) -> (&Document, &Position, impl FnMut(&Document) -> Pages) {
        let layouter = &mut self.layouter;
        (&self.document, &self.caret, |own: &Document| layouter.layout(own, None))
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub(crate) fn origin(&self) -> &Origin {
        &self.origin
    }

    pub fn format(&self) -> FileFormat {
        self.origin.format
    }

    /// 마지막으로 열거나 저장한 파일 내용의 해시
    pub fn revision(&self) -> &str {
        &self.revision
    }

    /// 되돌릴 일이 생길 때마다 달라지는 수. 명령이 문서를 정말 바꿨는지 앞뒤로 견준다.
    pub fn recorded(&self) -> u64 {
        self.history.recorded()
    }

    /// 저장하지 않은 것이 있는가. 입혀 보는 중인 모양은 아직 고친 것이 아니다.
    pub fn is_modified(&self) -> bool {
        self.saved.as_ref() != Some(self.kept())
    }

    /// 편집으로 남은 문서. 입혀 보는 중이면 시작할 때의 것이다.
    pub(crate) fn kept(&self) -> &Document {
        let held = self.trial.as_ref();
        held.map_or(&self.document, |own| &own.held.moment.document)
    }

    /// 연 파일
    #[cfg(target_os = "macos")]
    pub(crate) fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// 디스크에 있는 문서의 보호
    pub(crate) fn saved_protection(&self) -> &Protection {
        &self.on_disk
    }

    /// 디스크의 파일과 지금 문서의 암호를 견준 것
    pub fn lock(&self) -> Lock {
        match (self.on_disk.password(), self.document.protection.password()) {
            // 저장한 적 없는 문서는 디스크에 암호가 걸린 파일이 없다.
            (_, Some(_)) if self.path.is_none() => Lock::WillLock,
            (_, None) if self.path.is_none() => Lock::None,
            (None, None) => Lock::None,
            (None, Some(_)) => Lock::WillLock,
            (Some(_), None) => Lock::WillUnlock,
            (Some(old), Some(new)) if old == new => Lock::Locked,
            (Some(_), Some(_)) => Lock::WillChange,
        }
    }

    /// 지금 내용은 어디에도 저장한 적이 없고, 저장하면 `revision`인 `path`를 바꾼다. 디스크의 보호는 연 사본의 것으로 남는다.
    pub(crate) fn never_saved(&mut self, path: Option<&Path>, revision: &str) {
        self.saved = None;
        self.path = path.map(Path::to_owned);
        self.revision = revision.to_owned();
    }

    /// 인쇄하거나 PDF로 내보낼 쪽들. 화면에만 보이는 것(채우지 않은 누름틀의 안내문)이 빠져 줄과 쪽이 화면과 다를 수 있다.
    pub fn printed_pages(&mut self) -> Pages {
        self.commit_composing();
        self.layouter.print(&self.document)
    }

    /// 조합 중인 글자를 뺀 배치
    pub(crate) fn settled_pages(&mut self) -> Pages {
        self.layouter.layout(&self.document, None)
    }

    /// 지금을 이 문서의 처음으로 삼는다. 앱이 새 문서를 내놓기 전에 한 준비(가로 용지)를 사람이 되돌리거나, 저장할지 묻게 하지 않는다.
    pub fn start_here(&mut self) {
        self.commit_composing();
        self.history = History::default();
        self.saved = Some(self.document.clone());
    }

    /// 이미 만들어 둔 배치. 새로 조판하지 않는다.
    pub(crate) fn cached_pages(&self) -> Option<&Pages> {
        self.pages.as_ref()
    }

    /// 지금 문서의 배치. 조합 중인 글자도 들어 있다.
    pub fn pages(&mut self) -> &Pages {
        let composing = self.composing.as_ref().map(|composition| Composing {
            at: self.caret.clone(),
            text: composition.text.clone(),
            shape: self.typing.as_ref().map(|typing| typing.shape),
        });
        let (layouter, mut document) = (&mut self.layouter, self.document.clone());
        if let (Some(_), Some(typing)) = (&composing, &self.typing) {
            document.styles = typing.styles.clone();
        }
        self.pages
            .get_or_insert_with(|| layouter.layout(&document, composing.as_ref()))
    }

    // ---- 명령 ----

    /// 등록된 명령을 실행한다. 실패하거나 패닉이 나면 문서는 실행 전 그대로다.
    pub fn run(&mut self, id: &str, params: Value) -> Result<Outcome, CommandError> {
        self.run_named(id, params, None)
    }

    /// `run`과 같고, 되돌리기가 말할 이름을 부르는 쪽이 준다. 앱의 '진하게'는 엔진에서 '글자 모양'이다.
    pub fn run_named(&mut self, id: &str, params: Value, name: Option<&str>) -> Result<Outcome, CommandError> {
        let command = registry::find(id)?;
        self.refuse_trying()?;
        self.commit_composing();
        let mut draft = Draft::new(&self.document);
        let (document, caret, mut lay) = self.workbench();
        let caret = apply(command, &mut draft, (document, &[], caret), Some(&mut lay), params)?;
        drop(lay);
        let outcome = Outcome {
            caret: Address::at(&draft.document, &caret),
            changed: changed(&draft),
            said: draft.said.clone(),
        };
        self.adopt(name.unwrap_or(command.title), draft, caret, None);
        self.history.seal();
        Ok(outcome)
    }

    /// 여러 명령으로 만든 변화를 되돌리기 한 번으로 받아들인다. `name`은 되돌리기가 말할 이름이다.
    pub(crate) fn adopt(&mut self, name: &str, draft: Draft, caret: Position, typed: Option<Typed>) {
        if draft.document != self.document {
            let before = self.moment();
            self.wear(draft, caret);
            self.history.record(name, before, self.moment(), typed);
            self.touched = vec![];
        } else if self.selection().is_some_and(|own| replaces(&draft, &own)) {
            // 같은 글로 바꿔 넣으면 문서는 그대로지만 커서는 넣은 글 뒤로 가야 한다. 골라진 채 두면 다음 글자가 그것을 지운다.
            self.place_caret(caret);
        }
        self.pages = None;
    }

    /// `adopt`와 같고, 확인할 고침들도 이것으로 바꾼다. 되돌리면 함께 돌아온다.
    pub(crate) fn adopt_reviewed(&mut self, name: &str, draft: Draft, caret: Position, review: Arc<Review>) {
        let before = self.moment();
        let is_same = draft.document == self.document;
        self.wear(draft, caret);
        self.review = Some(review);
        if !is_same {
            self.history.record(name, before, self.moment(), None);
        }
        self.touched = vec![];
    }

    /// 만든 변화를 문서로 삼는다. 기록하지 않는다.
    pub(crate) fn wear(&mut self, draft: Draft, caret: Position) {
        // 모양이나 칸의 크기만 바꿨으면 고른 것을 그대로 둔다. 굵게 한 뒤 이어서 크기를 바꾸려는 것이 보통이다.
        let rewrites = !keeps_places(&draft.steps);
        self.document = draft.document;
        if rewrites {
            self.place_caret(caret);
        }
        self.typing = None;
        self.pages = None;
    }

    /// `before`부터 지금까지를 되돌리기 한 번으로 남긴다. 문서가 같으면 남기지 않고 거짓을 준다.
    pub(crate) fn record(&mut self, name: &str, before: Moment) -> bool {
        if before.document == self.document {
            return false;
        }
        self.history.record(name, before, self.moment(), None);
        self.touched = vec![];
        true
    }

    /// 돌아올 수 있게 지금을 붙든다.
    pub(crate) fn hold(&self) -> Held {
        Held {
            moment: self.moment(),
            typing: self.typing.clone(),
            line_end: self.line_end,
            began: self.began.clone(),
            column: self.column,
            whereabouts: self.whereabouts.clone(),
            pages: self.pages.clone(),
        }
    }

    pub(crate) fn put(&mut self, held: Held) {
        let Moment {
            document,
            anchor,
            caret,
            picked,
            review,
        } = held.moment;
        self.document = document;
        (self.anchor, self.caret, self.picked, self.review) = (anchor, caret, picked, review);
        (self.typing, self.pages) = (held.typing, held.pages);
        (self.line_end, self.began, self.column) = (held.line_end, held.began, held.column);
        self.whereabouts.go_back(held.whereabouts);
    }

    /// 입혀 보는 동안의 편집은 붙든 문서와 어긋나, 그만둘 때 함께 사라진다. 여는 곳이 막지 못한 것까지 여기서 막는다.
    pub(crate) fn refuse_trying(&self) -> Result<(), CommandError> {
        match self.trial {
            Some(_) => Err(CommandError::Refused(
                "모양을 미리 보는 중이다. 먼저 적용하거나 취소한다".into(),
            )),
            None => Ok(()),
        }
    }

    pub(crate) fn layouter(&self) -> &Layouter {
        &self.layouter
    }

    /// 다른 곳에서 만들어 온 문서와 배치로 통째로 바꾸고 되돌리기 한 번으로 남긴다. `steps`는 옛 문서에서 새 문서까지의 걸음이고, 사람이 보던 자리들은 그것을 따라 옮긴다. 고른 것은 `pick`이 옮긴다.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn swap(
        &mut self,
        (name, spots): (&str, usize),
        document: Document,
        layouter: Layouter,
        pages: Pages,
        steps: &[Step],
        review: Arc<Review>,
        pick: &dyn Fn(&Picked) -> Option<Picked>,
    ) {
        let before = self.moment();
        // 이어 칠 글의 모양은 옛 문서의 모양 표에 든 번호다. 새 표에 같은 모양을 넣고 그 번호로 바꾼다.
        let typing = self.typing.take();
        let old = std::mem::replace(&mut self.document, document);
        (self.layouter, self.pages) = (layouter, Some(pages));
        self.typing = typing.map(|own| {
            let mut styles = Styles::clone(&self.document.styles);
            let shape = transplant_shape(own.shape, &own.styles, &mut styles);
            let same = styles == *self.document.styles;
            let styles = if same {
                self.document.styles.clone()
            } else {
                Arc::new(styles)
            };
            Typing { styles, shape }
        });
        // 고른 글의 두 끝은 안쪽 글자를, 커서는 앞 글자를 따라간다. 문단 처음의 커서는 앞 글자가 없으므로 뒤 글자를 따라간다. 아니면 앞에 끼워 넣은 문단으로 간다.
        let starts = |own: &Position| {
            old.paragraph(&own.path)
                .is_some_and(|text| own.offset <= text.text_start() && own.offset < text.len())
        };
        let place = |own: &Position, other: &Position| {
            let after = own < other || own == other && starts(own);
            stand(
                steps,
                &self.document,
                own,
                if after { Side::After } else { Side::Before },
            )
        };
        let caret = place(&self.caret, &self.anchor).unwrap_or_else(|| first_text(&self.document));
        let anchor = place(&self.anchor, &self.caret).unwrap_or_else(|| caret.clone());
        (self.caret, self.anchor) = (self.nearest(caret), self.nearest(anchor));
        self.picked = self.picked.take().and_then(|own| pick(&own));
        self.began = self
            .began
            .take()
            .and_then(|own| stand(steps, &self.document, &own, Side::Before));
        let kept = |own: &Position| match map_through(steps, own, Side::Before) {
            Moved::To(own) => Some(own),
            Moved::Deleted(_) => None,
        };
        let path = |own: &ParagraphPath| {
            let own = Position {
                path: own.clone(),
                offset: 0,
            };
            Some(kept(&own)?.path)
        };
        self.whereabouts.follow(path, kept);
        self.touched = vec![];
        self.review = Some(review);
        drop(old);
        let after = self.moment();
        self.history.record_taken(name, before, after, spots);
        self.history.seal();
    }

    /// 뒤에 치는 글자를 방금 한 일과 묶지 않는다.
    pub(crate) fn end_typing(&mut self) {
        self.history.seal();
    }

    fn moment(&self) -> Moment {
        Moment {
            document: self.document.clone(),
            anchor: self.anchor.clone(),
            caret: self.caret.clone(),
            picked: self.picked.clone(),
            review: self.review.clone(),
        }
    }

    // ---- 암호 ----

    /// 저장할 때 걸 암호를 바꾼다. `None`이면 푼다. 되돌릴 수 있다.
    pub fn set_password(&mut self, password: Option<Password>) -> Result<(), CommandError> {
        // 한글이 다른 글자를 어떤 바이트로 바꾸는지 확인하지 못했다. 다르면 한글에서 열 수 없는 문서가 된다.
        let typed = |password: &Password| {
            let text = password.as_str();
            !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_graphic() || byte == b' ')
        };
        if !password.as_ref().is_none_or(typed) {
            return Err(CommandError::Refused("암호는 영문자와 숫자와 기호로 만든다".into()));
        }
        self.refuse_trying()?;
        self.commit_composing();
        let mut draft = Draft::new(&self.document);
        refuse_distributed(&draft.document)?;
        let name = if password.is_some() {
            "암호 걸기"
        } else {
            "암호 풀기"
        };
        draft.document.protection = password.map_or(Protection::None, Protection::Password);
        self.adopt(name, draft, self.caret.clone(), None);
        self.history.seal();
        Ok(())
    }

    // ---- 되돌리기 ----

    pub fn undo(&mut self) -> bool {
        if self.trial.is_some() {
            return false;
        }
        self.discard_composing();
        let moment = self.history.undo();
        self.restore(moment)
    }

    pub fn redo(&mut self) -> bool {
        if self.trial.is_some() {
            return false;
        }
        self.discard_composing();
        let moment = self.history.redo();
        self.restore(moment)
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// 되돌리면 없어질 일의 이름
    pub fn undo_name(&self) -> Option<&str> {
        self.history.undo_name()
    }

    /// 다시 실행하면 돌아올 일의 이름
    pub fn redo_name(&self) -> Option<&str> {
        self.history.redo_name()
    }

    /// 처음부터 지금까지 한 일의 목록. 같은 문단에서 이어 쓰고 지운 것은 한 줄이다.
    pub fn history(&self) -> Vec<HistoryStep> {
        self.history.steps()
    }

    /// `history`와 `dropped_work`가 달라질 때마다 달라지는 수
    pub fn history_version(&self) -> u64 {
        self.history.version()
    }

    /// 지금 문서까지 한 일의 번호
    pub(crate) fn done_so_far(&self) -> u64 {
        self.history.now()
    }

    /// 이 일을 되돌려 두었는가
    pub(crate) fn has_undone(&self, id: u64) -> bool {
        self.history.has_undone(id)
    }

    /// 되돌린 채로 새 일을 해서 버린 작업들. 새것부터다.
    pub fn dropped_work(&self) -> Vec<DroppedWork> {
        self.history.dropped().cloned().collect()
    }

    /// 기록 목록에서 지난 때로 가 있는 동안, 지금 문서보다 뒤에 있는 것. 되돌리기로 돌아간 것은 다른 앱에서도 닫으면 없어지는 것이라 세지 않는다.
    pub fn left_behind(&self) -> LeftBehind {
        self.history.left_behind()
    }

    /// 지난 문서. 그 자리가 이제 없거나 저장한 적이 없으면 없다.
    pub fn past_document(&self, past: Past) -> Option<&Document> {
        // 아직 아무 일도 하지 않았으면 처음의 문서가 지금 문서다.
        let is_start = past == Past::Step(0) && self.history.is_empty();
        self.history.document(past).or_else(|| is_start.then(|| self.kept()))
    }

    /// `history`의 이 줄에서 무엇을 했는가. 없는 번호이거나 맨 앞의 줄이면 없다.
    pub fn history_detail(&mut self, id: u64) -> Option<HistoryDetail> {
        let (before, after) = self.history.row(id)?;
        let (before, after) = (before.document.clone(), after.document.clone());
        let changes = compare::changes(&before, &after);
        let Some(first) = changes.first() else {
            // 용지처럼 문단이 아닌 것만 바꿨으면 그 구역의 첫 쪽이다.
            let section = changed_section(&before, &after);
            let page = section.and_then(|at| self.page_of(&ParagraphPath::body(at, 0)));
            return Some(HistoryDetail {
                page,
                ..HistoryDetail::default()
            });
        };
        let Told { mut detail, at } = told(&before, &after, first);
        detail.page = match at {
            Some((at, line)) => {
                let here = standing(&after, &at.path, &self.document);
                self.page_with(&here, at.offset, &line).or_else(|| self.page_of(&here))
            }
            None => first.after.clone().shown().next().and_then(|own| {
                let here = standing(&after, &own, &self.document);
                self.page_of(&here)
            }),
        };
        Some(detail)
    }

    /// 이 문단이 시작하는 쪽(1부터)
    fn page_of(&mut self, path: &ParagraphPath) -> Option<usize> {
        let areas = self.pages().areas_of(&HashSet::from([path.clone()]));
        areas.first().map(|own| own.page + 1)
    }

    /// 이 문단의 `offset`에 있던 글 `line`이 지금 놓인 쪽. 여러 쪽에 걸친 문단도 있고, 그 뒤에 문단을 나누었으면 뒤의 문단으로 옮겨 갔다.
    fn page_with(&mut self, path: &ParagraphPath, offset: usize, line: &[u16]) -> Option<usize> {
        let nested = !path.is_body();
        let near =
            (0..=if nested { 0 } else { 3 }).map(|step| path.with_body(path.section(), path.body_index() + step));
        let place = near.enumerate().find_map(|(step, path)| {
            let text = self.document.paragraph(&path)?.units();
            let offset = if step == 0 && text.get(offset..).is_some_and(|own| own.starts_with(line)) {
                offset
            } else if line.is_empty() {
                return None;
            } else {
                text.windows(line.len()).position(|own| own == line)?
            };
            Some(Position { path, offset })
        })?;
        let spot = Spot {
            position: place,
            line_end: false,
        };
        self.pages().line_of(&spot).map(|(page, _)| page + 1)
    }

    /// `history`의 이 줄까지 한 문서로 간다. 되돌리거나 다시 실행하기를 그만큼 되풀이한 것과 같다. 이미 거기거나, 없는 번호거나, 모양을 입혀 보는 중이면 거짓이다.
    pub fn travel(&mut self, id: u64) -> bool {
        // 갈 곳이 없는데 조합 중인 글자를 버리면 그 글자만 사라진다.
        if self.trial.is_some() || !self.history.leads(id) {
            return false;
        }
        self.discard_composing();
        let moment = self.history.travel(id);
        self.restore(moment)
    }

    /// 버린 작업을 되살린다. 버리기 직전의 문서로 가는 새 기록이라 다시 되돌릴 수 있다. 그 뒤에 건 암호는 말없이 풀리지 않게 지금 것을 남긴다.
    pub fn restore_dropped(&mut self, id: u64) -> bool {
        if self.trial.is_some() {
            return false;
        }
        // 조합하던 글자를 넣으면 되돌려 둔 것들을 버려, 가장 오래된 것이 밀려난다. 되살릴 것을 먼저 꺼낸다.
        let Some(mut moment) = self.history.take_dropped(id) else {
            return false;
        };
        self.commit_composing();
        moment.document.protection = self.document.protection.clone();
        let before = self.moment();
        self.restore(Some(moment));
        // 글은 같고 두컴 AI가 고친 곳의 표시만 돌아올 수도 있다. 그것도 되돌릴 수 있어야 한다.
        let marks = |own: &Option<Arc<Review>>| own.as_ref().map(Arc::as_ptr);
        if before.document != self.document || marks(&before.review) != marks(&self.review) {
            self.history.record("삭제된 작업 복구", before, self.moment(), None);
        }
        true
    }

    /// 방금 되돌리거나 다시 실행해서 바뀐 문단들. 지금 문서의 주소이고, 문단이 사라졌으면 그 자리의 이웃이다. 그 뒤에 문서를 고쳤으면 없다.
    pub fn touched(&self) -> Vec<Address> {
        let own = self.touched.iter().filter(|_| self.trial.is_none());
        own.map(|path| Address::of(&self.document, path)).collect()
    }

    /// `touched`의 문단들과 거기 달린 표와 그림이 놓인 네모들. 문서 전체를 바꿨으면 수천이므로, 보고 있는 쪽들(`shown`)에 있으면 그 쪽들의 것만, 없으면 커서가 있는 쪽의 것, 그것도 없으면 처음 나오는 쪽의 것만 준다.
    pub fn touched_areas(&mut self, shown: Range<usize>) -> Vec<Area> {
        let own: HashSet<ParagraphPath> = self.touched.iter().cloned().collect();
        if own.is_empty() || self.trial.is_some() {
            return vec![];
        }
        let mut found = self.pages().areas_of(&own);
        // 고치는 중인 머리말의 줄은 본문의 배치에 없다.
        if found.is_empty() {
            found = self.active_pages().areas_of(&own);
        }
        let caret = self.caret_place().map(|own| own.page);
        let on = |page: usize| page..page + 1;
        let first = found.first().map(|own| on(own.page));
        let choices = [Some(shown), caret.map(on), first].into_iter().flatten();
        let mut choices = choices.filter(|pages| found.iter().any(|own| pages.contains(&own.page)));
        let chosen = choices.next().unwrap_or_default();
        found.retain(|own| chosen.contains(&own.page));
        found
    }

    fn restore(&mut self, moment: Option<Moment>) -> bool {
        let Some(moment) = moment else { return false };
        let before = std::mem::replace(&mut self.document, moment.document);
        self.place_caret(moment.caret);
        self.anchor = self.nearest(moment.anchor);
        // 그때의 문서로 돌아왔으므로 그때 고른 칸과 개체도 그대로 있다.
        self.picked = moment.picked;
        self.review = moment.review;
        self.pages = None;
        let changes = compare::changes(&before, &self.document);
        self.touched = changes.into_iter().flat_map(|own| own.after.shown()).collect();
        true
    }

    // ---- 글자 입력 ----

    /// 고른 개체나 칸에 이 글을 쳐 넣어도 되는가. 개체는 글로 바뀌면 사라지고, 여러 칸은 어디에 넣을지 알 수 없다. 칸 하나는 스프레드시트처럼 그 내용을 바꾼다. 줄바꿈과 탭은 내용을 바꾸려는 것이 아니다.
    ///
    /// 글을 받는 길은 모두 시작할 때 이것을 묻는다. 조합을 받은 뒤에 거절하면 화면에 보이던 글자가 사라진다.
    fn accepts_typing(&self, text: &str) -> Result<(), CommandError> {
        self.refuse_trying()?;
        refuse_distributed(&self.document)?;
        let blank = || text.chars().all(|own| matches!(own, '\n' | '\r' | '\t' | '\u{2028}'));
        let reason = match &self.picked {
            Some(Picked::Object(_)) => "개체를 선택한 동안에는 글을 입력할 수 없다. ⎋를 누르면 글로 돌아간다",
            Some(Picked::Cells { first, last, .. }) if first != last => {
                "칸을 여러 개 선택한 동안에는 글을 입력할 수 없다. 하나만 선택하면 그 내용이 바뀐다"
            }
            Some(Picked::Cells { .. }) if blank() => {
                "칸을 선택한 동안에는 줄을 바꾸거나 탭을 입력할 수 없다. ⎋를 누르면 글로 돌아간다"
            }
            Some(Picked::Cells { table, first, .. }) if self.holds_more_than_text(table, *first) => {
                "이 칸에는 글 말고도 그림이나 누름틀 같은 것이 들어 있어 통째로 바꿀 수 없다. ⎋를 누르면 글로 돌아간다"
            }
            _ => return Ok(()),
        };
        Err(CommandError::Refused(reason.into()))
    }

    /// 표의 이 칸에 그림, 안쪽 표, 각주, 누름틀, 링크처럼 글로 다시 칠 수 없는 것이 들어 있는가
    fn holds_more_than_text(&self, table: &Position, cell: usize) -> bool {
        let owner = self.document.paragraph(&table.path);
        let owner = owner.and_then(|own| own.controls().find(|(at, _)| *at == table.offset));
        let paragraphs = owner.and_then(|(_, own)| own.lists.get(cell));
        let paragraphs = paragraphs.into_iter().flat_map(|own| &own.paragraphs);
        paragraphs
            .flat_map(|own| own.controls())
            .any(|(_, own)| is_visible(own) && !crate::edit::is_character(own) || own.kind == ControlKind::FieldBegin)
    }

    /// 확정된 글자를 커서에 넣는다. 선택이 있으면 바꿔 넣는다. `when`은 앱이 켜진 뒤로 흐른 시간이다.
    ///
    /// 이어서 친 글자는 되돌리기 한 번으로 묶이고, 커서 이동·다른 명령·줄바꿈·1초 이상 쉼에서 끊긴다.
    pub fn type_text(&mut self, text: &str, when: Duration) -> Result<(), CommandError> {
        // 문서에 넣을 수 없는 글자뿐이면 고른 칸을 비우지 않는다.
        if self.picked.is_some() && storable(text).is_empty() {
            return Ok(());
        }
        self.accepts_typing(text)?;
        let started = self.composing.take().map_or(when, |composition| composition.started);
        self.pages = None;
        self.edit_at_caret(TYPING, text, Some(Typed { started, ended: when }))?;
        if text.contains(['\n', '\r']) {
            self.history.seal();
        }
        Ok(())
    }

    /// 커서가 있는 문단의 한 범위를 `text`로 바꿔 친다. 입력기가 방금 넣은 글자를 고쳐 넣을 때 쓴다.
    ///
    /// macOS의 두벌식은 조합 중인 글자를 `set_composing`으로 주지 않고, 자모를 넣은 뒤 그 글자를 바꿔 넣기를 되풀이한다. 그래서 이어서 친 것으로 보고 얼마나 쉬었든 앞의 기록에 합친다. 커서를 옮긴 뒤라면 새 기록이다.
    pub fn type_over(&mut self, range: Range<usize>, text: &str, when: Duration) -> Result<(), CommandError> {
        // 고른 칸을 통째로 바꾸는 것이라 문단 안의 범위는 뜻이 없다.
        if self.picked.is_some() {
            return self.type_text(text, when);
        }
        let started = self.history.typed_at().unwrap_or(when);
        self.put_over(TYPING, range, text, Typed { started, ended: when })
    }

    /// `type_over`와 같지만 지우기 글쇠를 누른 것이다. 두벌식은 방금 친 글자를 지울 때 자모를 하나씩 뺀 글자로 바꿔 넣는다. 이어지는 `erase`와 한 번에 되돌려진다.
    ///
    /// 바꿔 넣는 글만 보고는 모른다. "가바"를 칠 때도 "갑"이 "가"로 줄어든다.
    pub fn erase_over(&mut self, range: Range<usize>, text: &str, when: Duration) -> Result<(), CommandError> {
        if self.picked.is_some() {
            return self.erase(false, when);
        }
        let typed = Typed {
            started: when,
            ended: when,
        };
        self.put_over(DELETING, range, text, typed)
    }

    fn put_over(&mut self, name: &str, range: Range<usize>, text: &str, typed: Typed) -> Result<(), CommandError> {
        self.commit_composing();
        let before = (self.anchor.clone(), self.caret.clone());
        let path = self.caret.path.clone();
        let at = |offset| {
            self.nearest(Position {
                path: path.clone(),
                offset,
            })
        };
        (self.anchor, self.caret) = (at(range.start), at(range.end));
        let recorded = self.history.recorded();
        let result = self.edit_at_caret(name, text, Some(typed));
        if result.is_err() {
            (self.anchor, self.caret) = before;
        } else if self.history.recorded() != recorded {
            // 새 기록이 되었다(저장한 바로 뒤). 바꿔 칠 글자를 고른 채로 되돌리면 다음에 치는 글이 그 글자를 지운다.
            self.history.began_at(before.0, before.1);
        }
        result
    }

    /// 입력기가 조합하고 있는 글자를 바꾼다. 빈 글이면 조합을 버린다. 문서와 되돌리기 기록은 바뀌지 않는다.
    ///
    /// 선택이 있으면 조합이 시작될 때 선택한 글을 지운다. 이 삭제는 뒤에 확정되는 글과 함께 되돌려진다.
    pub fn set_composing(&mut self, text: &str, when: Duration) -> Result<(), CommandError> {
        // 확정할 때 빠질 글자를 세면 커서가 없는 자리를 가리킨다.
        let text = &storable(text)[..];
        if !text.is_empty() && self.composing.is_none() {
            self.accepts_typing(text)?;
            if self.selection().is_some() || self.picked.is_some() {
                let typed = Typed {
                    started: when,
                    ended: when,
                };
                let replaced = self.shape_of_selection();
                self.edit_at_caret(TYPING, "", Some(typed))?;
                // 빈 칸이면 지운 것이 없어 고른 채로 남는다.
                self.picked = None;
                self.typing = replaced.map(|shape| Typing {
                    styles: self.document.styles.clone(),
                    shape,
                });
            }
            // 넣을 수 없는 곳에서 조합을 받으면 확정할 때 글자가 사라진다. 시작할 때 거절한다.
            let params = json!({ "at": Address::at(&self.document, &self.caret), "text": text });
            apply(
                registry::find("text.insert")?,
                &mut Draft::new(&self.document),
                (&self.document, &[], &self.caret),
                None,
                params,
            )?;
        }
        let started = self.composing.take().map_or(when, |composition| composition.started);
        self.composing = (!text.is_empty()).then(|| Composition {
            text: text.to_owned(),
            started,
            latest: when,
        });
        self.pages = None;
        Ok(())
    }

    pub fn composing(&self) -> Option<&str> {
        self.composing.as_ref().map(|composition| &composition.text[..])
    }

    /// 조합 중이던 글자를 버린다. 배치에는 들어 있었으므로 다시 조판해야 한다.
    fn discard_composing(&mut self) {
        if self.composing.take().is_some() {
            self.pages = None;
        }
    }

    /// 조합 중이던 글자를 그대로 확정한다. 다른 곳을 누르거나 창을 떠날 때 부른다.
    pub fn commit_composing(&mut self) {
        if let Some(Composition { text, started, latest }) = self.composing.take() {
            self.pages = None;
            // 이 자리에 넣을 수 있다는 것은 조합을 시작할 때 확인했다.
            let _ = self.edit_at_caret(TYPING, &text, Some(Typed { started, ended: latest }));
            self.history.seal();
        }
    }

    pub fn delete_backward(&mut self) -> Result<(), CommandError> {
        self.delete_toward(Motion::Left, None)
    }

    /// 고른 것을 지운다. `name`은 되돌리기가 말할 이름이다.
    pub(crate) fn delete_named(&mut self, name: &str) -> Result<(), CommandError> {
        self.delete_toward(Motion::Left, Some(name))
    }

    pub fn delete_forward(&mut self) -> Result<(), CommandError> {
        self.delete_toward(Motion::Right, None)
    }

    /// 지우기 글쇠를 한 번 눌렀다. `when`은 앱이 켜진 뒤로 흐른 시간이다.
    ///
    /// 이어서 지운 글자는 되돌리기 한 번으로 묶이고, 친 글과 같은 데서 끊긴다. 고른 것을 지우거나 문단을 합친 것은 저마다 한 번이다.
    pub fn erase(&mut self, forward: bool, when: Duration) -> Result<(), CommandError> {
        self.refuse_trying()?;
        self.commit_composing();
        let motion = if forward { Motion::Right } else { Motion::Left };
        let start = self.caret.clone();
        let other = self.target(motion);
        let is_letter = self.picked.is_none()
            && self.selection().is_none()
            && other.path == start.path
            && other != start
            && !self.passes_control(&start, &other);
        if !is_letter {
            return self.delete_toward(motion, None);
        }
        let recorded = self.history.recorded();
        self.anchor = other;
        let typed = Typed {
            started: when,
            ended: when,
        };
        let result = self.edit_at_caret(DELETING, "", Some(typed));
        if result.is_err() {
            self.anchor = self.caret.clone();
        } else if self.history.recorded() != recorded {
            // 지운 글자를 고른 채로 되돌리면 다음에 치는 글이 그 글자를 지운다.
            self.history.began_at(start.clone(), start);
        }
        result
    }

    /// 한 문단의 두 자리 사이에 글자가 아닌 것(그림, 표, 필드)이 있는가
    fn passes_control(&self, one: &Position, other: &Position) -> bool {
        let between = one.offset.min(other.offset)..one.offset.max(other.offset);
        let paragraph = self.document.paragraph(&one.path);
        paragraph.is_some_and(|own| own.controls().any(|(offset, _)| between.contains(&offset)))
    }

    fn delete_toward(&mut self, motion: Motion, name: Option<&str>) -> Result<(), CommandError> {
        self.refuse_trying()?;
        self.commit_composing();
        let start = self.caret.clone();
        let recorded = self.history.recorded();
        let mut passed = false;
        let command = match self.selected() {
            Selected::Object { object } => Some(("object.delete", json!({ "object": object }))),
            Selected::Cells { table, cells, .. } => Some(("cell.clear", json!({ "table": table, "cells": cells }))),
            Selected::Caret { .. } | Selected::Text { .. } => None,
        };
        if let Some((id, params)) = command {
            return self.run_named(id, params, name).map(|_| ());
        }
        if self.selection().is_none() {
            let other = self.target(motion);
            if other == self.caret {
                return Ok(());
            }
            // 떠 있는 개체는 커서 옆의 보이지 않는 글자 하나에 달려 있고, 보이는 곳은 멀 수 있다. 말없이 사라지지 않게 먼저 고르고, 한 번 더 누르면 지운다.
            if let Some(object) = self.floating_between(&other) {
                return self.select_object(&object);
            }
            self.anchor = other;
            passed = true;
        }
        // 글이 없이 구역이나 단 설정이 나뉜 자리만 골랐다. 지울 것은 그 나눔이다.
        if let (true, Some(own)) = (self.sections_selected().is_empty(), self.selection()) {
            return self.remove_breaks(own);
        }
        let result = self.edit_at_caret(name.unwrap_or(DELETING), "", None);
        if result.is_err() {
            self.anchor = self.caret.clone();
        } else if passed && self.history.recorded() != recorded {
            // 고른 것이 없었다. 되살린 것을 고른 채로 되돌리면 다음에 치는 글이 그것을 다시 지운다.
            self.history.began_at(start.clone(), start);
        }
        self.history.seal();
        result
    }

    /// 커서와 이웃한 자리 `other` 사이에 달린, 글자처럼 놓이지 않은 개체. 커서는 책갈피처럼 보이지 않는 것을 건너뛰므로 사이에 여럿이 있을 수 있다.
    fn floating_between(&self, other: &Position) -> Option<ObjectAddress> {
        if other.path != self.caret.path {
            return None;
        }
        let between = other.offset.min(self.caret.offset)..other.offset.max(self.caret.offset);
        let mut controls = self.document.paragraph(&other.path)?.controls();
        let (offset, _) = controls.find(|(at, own)| between.contains(at) && floats(own))?;
        let at = Position {
            path: other.path.clone(),
            offset,
        };
        ObjectAddress::of(&self.document, &at)
    }

    /// 낱말이나 줄을 지우는 글쇠가 커서를 옮기며 고른 글을 지운다. 고른 것을 지우는 것과 달리, 그 사이에 달린 떠 있는 개체는 남긴다. 사람은 거기 달린 줄 모른다.
    pub fn delete_passed(&mut self) -> Result<(), CommandError> {
        let passed = self.selection().filter(|_| self.picked.is_none());
        let has_floating = |own: &Range<Position>| {
            let every = self.document.every_paragraph();
            let inside = every.filter(|(path, _)| (&own.start.path..=&own.end.path).contains(&path));
            let mut inside = inside.filter(|(path, _)| path.same_list(&own.start.path));
            inside.any(|(path, paragraph)| {
                paragraph.controls().any(|(offset, control)| {
                    let at = Position {
                        path: path.clone(),
                        offset,
                    };
                    own.contains(&at) && floats(control)
                })
            })
        };
        let Some(own) = passed.filter(has_floating) else {
            return self.delete_forward();
        };
        self.edit_with(DELETING, |context| {
            cmd::text::refuse_range(context, &own, true)?;
            let own = cmd::text::outside_guides(context, own)?;
            Ok(context.draft.delete_text(&own.start, &own.end))
        })
    }

    /// `range`의 두 끝 사이에서 나뉜 구역과 문단 앞 단 설정을 없앤다. 커서는 있던 글에 남는다.
    fn remove_breaks(&mut self, range: Range<Position>) -> Result<(), CommandError> {
        let caret = &self.caret;
        let start = |path: &ParagraphPath| self.document.paragraph(path).map_or(0, |own| own.text_start());
        let inside = caret.offset.saturating_sub(start(&caret.path));
        // 구역이 이어지면 커서의 문단은 앞 구역들의 문단 수만큼 뒤가 된다.
        let before = self.document.sections[range.start.path.section()..caret.path.section()].iter();
        let index = before.map(|own| own.paragraphs.len()).sum::<usize>() + caret.path.body_index();
        self.anchor = self.caret.clone();
        let mut ops = vec![];
        let (first_sec, last_sec) = (range.start.path.section(), range.end.path.section());
        for section in (first_sec..=last_sec).rev() {
            let Some(paragraphs) = self.document.sections.get(section).map(|own| &own.paragraphs) else {
                continue;
            };
            let first = if section == first_sec {
                range.start.path.index()
            } else {
                0
            };
            let last = if section == last_sec {
                range.end.path.index()
            } else {
                paragraphs.len().saturating_sub(1)
            };
            for index in (first..=last).rev() {
                let path = ParagraphPath::body(section, index);
                if path == range.start.path {
                    continue;
                }
                if index == 0 {
                    let at = Address::of(&self.document, &path);
                    ops.push(crate::script::Operation {
                        command: "section.split".into(),
                        name: None,
                        with: json!({ "at": at, "remove": true }),
                    });
                } else if crate::target::has_leading_columns(&paragraphs[index]) {
                    let at = Address::of(&self.document, &path);
                    ops.push(crate::script::Operation {
                        command: "column.format".into(),
                        name: None,
                        with: json!({ "at": at, "remove": true }),
                    });
                }
            }
        }
        if !ops.is_empty() {
            self.run_all(ops, Some(DELETING)).map_err(|error| match error {
                crate::script::ScriptError::Command { source, .. } => source,
                other => CommandError::Internal(other.to_string()),
            })?;
        }
        let path = ParagraphPath::body(first_sec, index);
        let offset = self.document.paragraph(&path).map_or(0, |own| own.text_start()) + inside;
        self.move_to(Position { path, offset }, false);
        Ok(())
    }

    /// 선택한 글의 첫 글자 모양. 문단 끝부터 골랐으면 따를 글자가 없다. 앞에 낀 폭 없는 표시의 모양은 보이지 않으므로 따르지 않는다.
    fn shape_of_selection(&self) -> Option<CharShapeId> {
        let start = self.selection()?.start;
        let paragraph = self.document.paragraph(&start.path)?;
        let hidden = hidden(paragraph);
        let first = (start.offset..paragraph.len()).find(|at| !hidden(*at))?;
        Some(paragraph.shape_at(first))
    }

    /// 선택한 글을 `text`로 바꾼다. 넣는 글은 지운 글의 모양을 따른다.
    fn edit_at_caret(&mut self, name: &str, text: &str, typed: Option<Typed>) -> Result<(), CommandError> {
        let shape = self
            .shape_of_selection()
            .or(self.typing.as_ref().map(|typing| typing.shape));
        self.replace_with(name, typed, |context, at| match text.is_empty() {
            true => Ok(at),
            false => cmd::text::insert(context, at, text, shape),
        })
    }

    /// 선택한 글을 지우고 그 자리에서 `edit`를 한다. 되돌리기 한 번이고, 뒤에 치는 글과 묶이지 않는다.
    pub(crate) fn replace_selection(
        &mut self,
        name: &str,
        edit: impl FnOnce(&mut Context<'_>, Position) -> Result<Position, CommandError>,
    ) -> Result<(), CommandError> {
        self.commit_composing();
        self.replace_with(name, None, edit)?;
        self.history.seal();
        Ok(())
    }

    fn replace_with(
        &mut self,
        name: &str,
        typed: Option<Typed>,
        edit: impl FnOnce(&mut Context<'_>, Position) -> Result<Position, CommandError>,
    ) -> Result<(), CommandError> {
        self.refuse_trying()?;
        let mut draft = Draft::new(&self.document);
        let typing = self.typing.as_ref().map(|typing| typing.styles.clone());
        let mut caret = self.caret.clone();
        let removals = match self.selected() {
            // 구역의 설정은 지우지 않으므로 구역마다 나누어 지운다. 뒤에서부터 지워 커서는 처음 자리에 남는다.
            Selected::Text { .. } => self
                .sections_selected()
                .into_iter()
                .rev()
                .map(|own| {
                    let (from, to) = (
                        Address::at(&self.document, &own.start),
                        Address::at(&self.document, &own.end),
                    );
                    ("text.delete", json!({ "from": from, "to": to, "objects": true }))
                })
                .collect(),
            Selected::Object { object } => vec![("object.delete", json!({ "object": object }))],
            // 친 글은 고른 칸의 내용을 바꾼다. 붙이기는 칸에 더한다.
            Selected::Cells { table, cells, .. } if typed.is_some() => {
                vec![("cell.clear", json!({ "table": table, "cells": cells }))]
            }
            Selected::Caret { .. } | Selected::Cells { .. } => vec![],
        };
        for (id, params) in removals {
            let given = (&self.document, &[][..], &self.caret);
            caret = apply(registry::find(id)?, &mut draft, given, None, params)?;
        }
        // 첫 조각에 지울 글이 없으면 지운 것은 뒤 구역이나 뒤 단의 글이다. 넣을 곳은 그래도 고른 것의 처음이다.
        if let (Selected::Text { .. }, Some(own)) = (self.selected(), self.selection())
            && own.start.path != caret.path
        {
            caret = own.start;
        }
        // 지운 뒤의 자리에서 고쳐야 하므로 지운 문서를 기준으로 다시 시작한다.
        let mut base = draft.document.clone();
        if let Some(styles) = typing {
            base.styles = styles;
        }
        let mut second = Draft::new(&base);
        let at = caret.clone();
        caret = guarded(&mut second, (&base, &[], &caret), None, |context| edit(context, at))?;
        // 넣은 글이 없으면 거기 쓰려던 모양도 문서에 남기지 않는다.
        if second.steps.is_empty() {
            second.document.styles = draft.document.styles.clone();
        }
        draft.document = second.document;
        draft.steps.extend(second.steps);
        // 고른 칸의 내용과 같은 글을 치면 문서는 그대로지만, 칸을 고른 채 두면 다음 글자가 그 칸을 다시 비운다.
        let typed_over_cell = typed.is_some() && matches!(self.picked, Some(Picked::Cells { .. }));
        let is_same = draft.document == self.document;
        let end = caret.clone();
        self.adopt(name, draft, caret, typed);
        if typed_over_cell && is_same {
            self.place_caret(end);
        }
        Ok(())
    }

    /// 명령이 아닌 고치기 하나. 되돌리기 한 번이다.
    pub(crate) fn edit_with(
        &mut self,
        name: &str,
        edit: impl FnOnce(&mut Context<'_>) -> Result<Position, CommandError>,
    ) -> Result<(), CommandError> {
        self.refuse_trying()?;
        self.commit_composing();
        let mut draft = Draft::new(&self.document);
        let caret = guarded(&mut draft, (&self.document, &[], &self.caret), None, edit)?;
        self.adopt(name, draft, caret, None);
        self.history.seal();
        Ok(())
    }

    /// 고른 글 없이 글자 모양을 바꾼다. 문서는 그대로고, 커서를 옮기기 전에 이어서 넣는 글이 이 모양을 갖는다. `set`의 꼴은 `char.format`의 `set`과 같다.
    pub fn set_typing_format(&mut self, set: Value) -> Result<(), CommandError> {
        self.refuse_trying()?;
        self.commit_composing();
        self.shape_typing(set)
    }

    pub(crate) fn shape_typing(&mut self, set: Value) -> Result<(), CommandError> {
        let format: CharFormat =
            serde_json::from_value(set).map_err(|error| CommandError::BadParams(error.to_string()))?;
        let (styles, shape) = self.typing_shape();
        let mut styles = Styles::clone(&styles);
        let own = styles.char_shape(shape).cloned().unwrap_or_default();
        let new = format.apply(&own, &mut styles).map_err(CommandError::BadParams)?;
        let shape = if new == own {
            shape
        } else {
            styles.intern_char_shape(new)
        };
        let styles = if styles == *self.document.styles {
            self.document.styles.clone()
        } else {
            Arc::new(styles)
        };
        self.typing = Some(Typing { styles, shape });
        Ok(())
    }

    /// 지금 글을 넣으면 갖게 될 모양
    fn typing_shape(&self) -> (Arc<Styles>, CharShapeId) {
        if let Some(typing) = &self.typing {
            return (typing.styles.clone(), typing.shape);
        }
        let own = self.document.paragraph(&self.caret.path);
        let at = self.caret.offset;
        let shape = own.map_or(CharShapeId(0), |own| {
            own.shape_at(if at > own.text_start() { at - 1 } else { at })
        });
        (self.document.styles.clone(), shape)
    }

    /// 범위의 모양. 서로 다른 값은 "섞임"으로 이름만 준다. 대화상자와 도구 막대가 쓴다. 처음과 끝이 같으면 거기에 글을 넣을 때의 모양이다.
    pub fn formats(&self, from: &Address, to: &Address) -> Result<Formats, CommandError> {
        let parts = self.looking(|context| context.span(from, to, false))?;
        Ok(Formats::of(&self.document, &parts))
    }

    /// 고른 글이나 커서의 모양
    pub fn selected_formats(&self) -> Formats {
        let at = |own: &Position| Address::at(&self.document, own);
        let range = self.selection().unwrap_or(self.caret.clone()..self.caret.clone());
        let mut out = self.formats(&at(&range.start), &at(&range.end)).unwrap_or_default();
        if range.start == range.end {
            let (styles, shape) = self.typing_shape();
            out.set_char(&styles, shape);
        }
        out
    }

    /// 고른 것이 걸친 문단들. 개체를 골랐으면 그것이 달린 문단이고, 고른 것이 없으면 비어 있다.
    pub fn chosen_paragraphs(&self) -> Vec<Address> {
        let (from, to) = match self.selected() {
            Selected::Caret { .. } => return vec![],
            Selected::Object { object } => {
                let at = object.resolve(&self.document).ok();
                return at
                    .map(|own| Address::of(&self.document, &own.path))
                    .into_iter()
                    .collect();
            }
            Selected::Text { from, to } | Selected::Cells { from, to, .. } => (from, to),
        };
        let parts = self
            .looking(|context| context.span(&from, &to, false))
            .unwrap_or_default();
        let mut out: Vec<Address> = parts.iter().map(|own| Address::of(&self.document, &own.path)).collect();
        out.dedup();
        out
    }

    // ---- 커서와 선택 ----

    pub fn caret(&self) -> &Position {
        &self.caret
    }

    /// 고르기 시작한 자리. 고른 것이 없으면 커서다.
    pub(crate) fn anchor(&self) -> &Position {
        &self.anchor
    }

    fn spot(&self) -> Spot {
        Spot {
            position: self.caret.clone(),
            line_end: self.line_end,
        }
    }

    /// 커서를 그릴 자리. 조합 중이면 조합 중인 글자의 뒤다.
    pub fn caret_place(&mut self) -> Option<Caret> {
        let mut spot = self.spot();
        // 비어 있는 누름틀의 안내문은 시작 표시가 차지하는 너비다. 커서는 그 앞에 보인다.
        let paragraph = self.document.paragraph(&spot.position.path);
        let blank = paragraph.and_then(|own| blanks(own).into_iter().find(|own| own.holds(spot.position.offset)));
        if let (Some(own), None) = (blank, &self.composing) {
            spot.position.offset = own.begin;
        }
        let composing = self.composing().map_or(0, |text| text.encode_utf16().count());
        if composing > 0 {
            spot.position.offset += composing;
            spot.line_end = false;
        }
        match self.repeated_text() {
            Some(_) => self.active_pages().caret(&spot),
            None => self.pages().caret(&spot),
        }
    }

    /// 쪽 위의 한 점(HWPUNIT)에서 가장 가까운 글자 사이로 커서를 옮긴다. 없는 쪽이면 아무 일도 없다.
    pub fn move_to_point(&mut self, page: usize, x: f64, y: f64, extend: bool) {
        // 조합 중인 글자가 밀어낸 자리가 아니라 확정된 뒤의 자리를 찾아야 한다.
        self.commit_composing();
        if !extend && self.press_in_repeated(page, x, y) {
            return;
        }
        // 고르기를 늘리는 동안에는 시작한 글에 머물고, 그냥 누르면 본문이다.
        let pages = if extend {
            self.active_pages()
        } else {
            self.pages().clone()
        };
        let Some(spot) = pages.hit(page, x, y) else { return };
        if extend {
            self.move_beside_letter(spot, x, true);
        } else {
            self.move_to(spot.position.clone(), false);
            self.move_beside_letter(spot, x, false);
        }
    }

    /// `x`를 눌러 찾은 곳으로 옮기되, 커서가 설 수 없는 자리면 고친다.
    pub(crate) fn move_beside_letter(&mut self, spot: Spot, x: f64, extend: bool) {
        let spot = self.beside_letter(spot, x);
        self.move_to_spot(spot, extend);
    }

    /// 가로 자리로 찾은 곳을 커서가 설 수 있는 곳으로 고친다. 배치는 글자마다의 자리만 알아서, 자모를 이어 적은 옛한글이나 이모지의 가운데와 누름틀의 안내문 앞을 준다.
    fn beside_letter(&mut self, spot: Spot, x: f64) -> Spot {
        let at = spot.position.offset;
        let Some(paragraph) = self.document.paragraph(&spot.position.path).cloned() else {
            return spot;
        };
        let blanks = blanks(&paragraph);
        let near = |own: &&Blank| (own.begin..=own.end + 1).contains(&at);
        let blank = blanks.iter().find(near);
        let inside = at > 0 && at < paragraph.len();
        let letter = inside.then(|| previous_boundary(paragraph.units(), at));
        let letter = letter.map(|start| (start, next_boundary(paragraph.units(), start)));
        let letter = letter.filter(|(_, end)| *end > at);
        // 거의 언제나 고칠 것이 없다.
        if blank.is_none() && letter.is_none() {
            return spot;
        }
        let pages = self.active_pages();
        let place = |offset: usize| {
            let position = Position {
                path: spot.position.path.clone(),
                offset,
            };
            let caret = pages.caret(&Spot {
                position,
                line_end: spot.line_end && offset == at,
            });
            caret.map(|caret| (caret.page, caret.top, caret.x))
        };
        let moved = |offset| Spot {
            position: Position {
                path: spot.position.path.clone(),
                offset,
            },
            line_end: spot.line_end && offset == at,
        };
        // 안내문은 어디를 눌러도 누름틀 안이다.
        let on_guide = |own: &&Blank| {
            let ends = place(own.begin).zip(place(own.end));
            ends.is_some_and(|(left, right)| left.1 != right.1 || (left.2..=right.2).contains(&x))
        };
        if let Some(own) = blank.filter(on_guide) {
            return moved(own.begin + 1);
        }
        let Some((start, end)) = letter else { return spot };
        let away = |offset| place(offset).map_or(f64::INFINITY, |own| (own.2 - x).abs());
        moved(if away(start) < away(end) { start } else { end })
    }

    fn move_to_spot(&mut self, spot: Spot, extend: bool) {
        self.move_to(spot.position, extend);
        self.line_end = spot.line_end;
    }

    /// 선택한 범위. 문서 순서대로다. 두 끝은 늘 같은 글에 있다: 한쪽이 표나 글상자나 주석 안에 있으면 그것을 통째로 고른 것이다.
    ///
    /// 고르기 시작한 자리와 커서는 그대로 둔다. 표 밖으로 끌었다가 돌아오면 칸 안의 글만 고른 것이 되어야 한다.
    pub fn selection(&self) -> Option<Range<Position>> {
        if self.anchor == self.caret {
            return None;
        }
        let (one, other) = together(&self.anchor, &self.caret)?;
        // 한 개체 안의 서로 다른 글(칸과 캡션)이다. 개체를 통째로 고른 것으로 보면 지울 때 함께 사라진다.
        if one == other && one.1 {
            return None;
        }
        let (start, end) = if one.0 <= other.0 { (one, other) } else { (other, one) };
        // 품은 개체는 그 글자 자리의 뒤까지다.
        let after = |(own, holds): &(Position, bool)| Position {
            path: own.path.clone(),
            offset: own.offset + usize::from(*holds),
        };
        let end = if start.0 == end.0 {
            after(&start).max(after(&end))
        } else {
            after(&end)
        };
        Some(start.0..end)
    }

    /// 선택한 범위를 구역과 문단 앞 단 설정마다 나눈 것. 빈 조각은 뺀다.
    fn sections_selected(&self) -> Vec<Range<Position>> {
        let Some(own) = self.selection() else { return vec![] };
        crate::target::body_ranges(&self.document, own)
    }

    /// 커서를 옮긴다. `extend`면 선택을 늘린다. 문서에 없는 자리는 가장 가까운 자리로 고친다.
    pub fn move_to(&mut self, position: Position, extend: bool) {
        self.commit_composing();
        self.history.seal();
        self.column = None;
        self.line_end = false;
        self.typing = None;
        // 칸들을 고른 채로 늘리면 처음 고른 칸에서 시작한다. 끌어서 고른 것이면 끌기 시작한 글이다.
        let began = match (self.picked.take(), self.began.take()) {
            (Some(Picked::Cells { table, first, .. }), began) => Some(began.unwrap_or(Position {
                path: ParagraphPath::inside(&table, first, 0),
                offset: 0,
            })),
            _ => None,
        };
        let position = self.nearest(position);
        if !extend {
            self.anchor = position.clone();
        } else if let Some(began) = began {
            // 칸들을 고르다가 처음 칸으로 돌아오면 거기 고르던 글이다.
            self.anchor = began;
        }
        self.caret = position;
        if extend {
            self.settle_selection();
        }
        self.remember_body();
    }

    /// 늘린 선택을 사용자가 고르려 한 것으로 맞춘다. 고르는 길은 모두 `move_to`로 여기를 지난다. 고르지 않은 것이 함께 지워지지 않게 하는 곳이 하나여야 한다.
    fn settle_selection(&mut self) {
        // 머리말은 본문 어딘가에 숨은 글자 하나라, 본문까지 고르면 보이지 않게 함께 골라진다.
        if self.repeated_around(&self.anchor).map(|own| own.0) != self.repeated_text() {
            self.anchor = self.caret.clone();
            return;
        }
        // 칸을 넘는 글은 지우거나 바꿀 수 없다. 거기까지 고르려는 것은 그 칸들이다.
        if let Some((table, first, last)) = self.cells_apart() {
            let began = self.anchor.clone();
            self.pick_cells(table, first, last);
            self.began = Some(began);
            return;
        }
        // 칸에서 캡션까지처럼 한 개체 안의 다른 글로 넘어가면, 고르기 시작한 글의 끝에서 멈춘다.
        if together(&self.anchor, &self.caret).is_some_and(|(one, other)| one == other && one.1) {
            let first = self.anchor.path.with_index(0);
            let (path, is_after) = match self.caret > self.anchor {
                true => (self.last_of(&first), true),
                false => (first, false),
            };
            let paragraph = self.document.paragraph(&path);
            let offset = paragraph.map_or(0, |own| if is_after { own.len() } else { own.text_start() });
            self.caret = Position { path, offset };
        }
        // 폭 없는 표시만 골랐으면 화면에는 고른 것도 커서도 없고, 지우면 보이지 않는 것이 사라진다.
        if self.covers_nothing() {
            self.anchor = self.caret.clone();
        }
    }

    /// 두 자리 사이를 고른다. 커서는 `to`에 있다.
    pub fn select(&mut self, from: Position, to: Position) {
        self.move_to(from, false);
        self.move_to(to, true);
    }

    /// 두 범위를 함께 덮게 고른다. 낱말이나 문단 단위로 끌 때 쓴다. 커서는 `now`의 바깥쪽 끝에 있다.
    pub fn select_both(&mut self, first: Range<Position>, now: Range<Position>) {
        let is_backward = match together(&now.start, &first.start) {
            Some((one, other)) if one == other => now.start < first.start,
            Some((one, other)) => one < other,
            None => now.start < first.start,
        };
        match is_backward {
            true => self.select(first.end, now.start),
            false => self.select(first.start, now.end),
        }
    }

    /// 커서가 있는 문단의 글자들. 보이지 않는 것은 폭이 없고 낱말을 끊지 않는 글자(U+2060)로 바꾸어, 형광펜이나 책갈피가 낀 낱말도 하나로 센다.
    pub fn words_at_caret(&self) -> Vec<u16> {
        let Some(paragraph) = self.document.paragraph(&self.caret.path) else {
            return vec![];
        };
        let hidden = hidden(paragraph);
        let units = paragraph.units().iter().enumerate();
        units
            .map(|(at, unit)| if hidden(at) { 0x2060 } else { *unit })
            .collect()
    }

    fn covers_nothing(&self) -> bool {
        let Some(range) = self.selection() else { return false };
        let Some(paragraph) = self.document.paragraph(&range.start.path) else {
            return false;
        };
        range.start.path == range.end.path && (range.start.offset..range.end.offset).all(hidden(paragraph))
    }

    pub fn move_caret(&mut self, motion: Motion, extend: bool) {
        self.commit_composing();
        self.history.seal();
        // 고른 채로 위아래로 가면 고른 것의 위나 아래로 나간다. 커서가 그 반대쪽 끝에 있어도 같다.
        if let (Motion::Up | Motion::Down, false, Some(selected)) = (motion, extend, self.selection()) {
            let start = if motion == Motion::Up {
                selected.start
            } else {
                selected.end
            };
            if start != self.caret {
                self.move_to(start, false);
            }
        }
        // 선택이 있을 때 좌우 화살표는 선택의 끝으로 간다.
        let collapse = match (motion, self.selection()) {
            (Motion::Left, Some(selected)) if !extend => Some(selected.start),
            (Motion::Right, Some(selected)) if !extend => Some(selected.end),
            _ => None,
        };
        let vertical = matches!(motion, Motion::Up | Motion::Down);
        let column = self.column;
        let at = |position| Spot {
            position,
            line_end: false,
        };
        let target = match (collapse, motion) {
            (Some(position), _) => at(position),
            (None, Motion::Up | Motion::Down | Motion::LineStart | Motion::LineEnd) => {
                self.line_target(motion).unwrap_or_else(|| self.spot())
            }
            _ => {
                let target = self.target(motion);
                // 칸의 끝에서는 옆 칸으로 이어진다. 고르거나 지울 때는 칸 안에 머문다.
                let stuck = !extend && target == self.caret && matches!(motion, Motion::Left | Motion::Right);
                let beside = stuck.then(|| self.beside_cell(motion == Motion::Right)).flatten();
                at(beside.unwrap_or(target))
            }
        };
        let kept = self.column;
        self.move_to_spot(target, extend);
        self.column = if vertical { kept.or(column) } else { None };
    }

    pub fn select_all(&mut self) {
        let (start, end) = self.ends();
        self.move_to(start, false);
        self.move_to(end, true);
    }

    /// 문서의 처음과 끝. 머리말처럼 되풀이하는 글을 고치는 중이면 그 글의 처음과 끝이다. 거기서 모두 골라 지우는 것이 본문을 지우면 안 된다.
    fn ends(&self) -> (Position, Position) {
        let Some(first) = self.repeated_text() else {
            return (first_text(&self.document), self.document_end());
        };
        let last = self.last_of(&first);
        let length = self.document.paragraph(&last).map_or(0, |own| own.len());
        let start = self.document.paragraph(&first).map_or(0, |own| own.text_start());
        let at = |path, offset| Position { path, offset };
        (at(first, start), at(last, length))
    }

    fn target(&mut self, motion: Motion) -> Position {
        let caret = self.caret.clone();
        let paragraph = |path: &ParagraphPath| self.document.paragraph(path).cloned();
        let Some(here) = paragraph(&caret.path) else {
            return caret;
        };
        match motion {
            Motion::Left => match previous_stop(&here, caret.offset) {
                Some(offset) => Position {
                    path: caret.path,
                    offset,
                },
                None => self.neighbor(&caret.path, false).unwrap_or(caret),
            },
            Motion::Right => match next_stop(&here, caret.offset) {
                Some(offset) => Position {
                    path: caret.path,
                    offset,
                },
                None => self.neighbor(&caret.path, true).unwrap_or(caret),
            },
            Motion::DocumentStart => self.ends().0,
            Motion::DocumentEnd => self.ends().1,
            // 줄을 따라 움직이는 것은 `line_target`이 한다.
            Motion::Up | Motion::Down | Motion::LineStart | Motion::LineEnd => caret,
        }
    }

    /// 바로 앞이나 뒤 문단의 가까운 끝. 본문은 구역을 넘어 이어지고, 표 칸 같은 안쪽 글은 자기 목록에서 멈춘다.
    fn neighbor(&self, path: &ParagraphPath, forward: bool) -> Option<Position> {
        let beside = match forward {
            true => path.index().checked_add(1),
            false => path.index().checked_sub(1),
        };
        let beside = beside.map(|index| path.with_index(index));
        let beside = beside.filter(|path| self.document.paragraph(path).is_some());
        let path = beside.or_else(|| {
            let sections = &self.document.sections;
            let section = match (path.is_body(), forward) {
                (false, _) => return None,
                (true, true) => (path.section() + 1..sections.len()).find(|at| !sections[*at].paragraphs.is_empty())?,
                (true, false) => (0..path.section()).rfind(|at| !sections[*at].paragraphs.is_empty())?,
            };
            let last = sections[section].paragraphs.len() - 1;
            Some(ParagraphPath::body(section, if forward { 0 } else { last }))
        })?;
        let offset = if forward {
            0
        } else {
            self.document.paragraph(&path)?.len()
        };
        Some(Position { path, offset })
    }

    fn line_target(&mut self, motion: Motion) -> Option<Spot> {
        let column = self.column;
        let spot = self.spot();
        let pages = self.active_pages();
        let (at_page, at_line) = pages.line_of(&spot)?;
        let lines = |page: usize| pages.iter().nth(page).map(|page| page.lines());
        let line = lines(at_page)?.get(at_line)?;
        let path = spot.position.path.clone();
        let on_line = |offset, line_end| {
            let position = Position { path, offset };
            Some(Spot { position, line_end })
        };
        match motion {
            Motion::LineStart => on_line(line.line.start, false),
            Motion::LineEnd if line.last => on_line(line.end, false),
            Motion::LineEnd if line.wraps() => on_line(line.end, true),
            // 줄 나눔 글자의 앞이 그 줄의 끝이다.
            Motion::LineEnd => on_line(line.end - 1, false),
            _ => {
                let x = column.unwrap_or(pages.caret(&spot)?.x);
                self.column = Some(x);
                let down = motion == Motion::Down;
                // 첫 줄에서 위로는 줄의 처음, 마지막 줄에서 아래로는 줄의 끝이다.
                let edge = || on_line(if down { line.end } else { line.line.start }, false);
                let next = Rows { pages: &pages, x, down }.next(&spot).or_else(edge)?;
                Some(self.beside_letter(next, x))
            }
        }
    }

    fn document_end(&self) -> Position {
        let last = self.document.paragraphs().last();
        last.map_or(self.caret.clone(), |(path, paragraph)| Position {
            path,
            offset: paragraph.len(),
        })
    }

    fn place_caret(&mut self, caret: Position) {
        let caret = self.nearest(caret);
        self.anchor = caret.clone();
        self.caret = caret;
        self.column = None;
        self.line_end = false;
        self.typing = None;
        self.picked = None;
        self.remember_body();
    }

    fn nearest(&self, position: Position) -> Position {
        let Some(paragraph) = self.document.paragraph(&position.path) else {
            return self.document_end();
        };
        let mut offset = position.offset.clamp(paragraph.text_start(), paragraph.len());
        while !paragraph.is_boundary(offset) {
            offset -= 1;
        }
        // 안내문은 글이 아니라서 그 사이에 서거나 일부를 고를 수 없다.
        if let Some(blank) = blanks(paragraph).into_iter().find(|own| own.holds(offset)) {
            offset = blank.begin + 1;
        }
        Position {
            path: position.path,
            offset,
        }
    }

    // ---- 저장 ----

    /// 연 파일이 옮겨졌거나 이름이 바뀌었다. 이후의 저장은 옮겨 간 곳에 하고, 거기 있는 것이 열었을 때의 내용이 아니면 전처럼 막는다.
    pub fn follow(&mut self, path: &Path) {
        self.path = Some(path.to_owned());
    }

    /// 연 파일에 저장한다. 잃는 것이 있으면 `allow_loss`가 아닌 한 저장하지 않고 무엇을 잃는지 알린다.
    pub fn save(&mut self, allow_loss: bool) -> Result<SaveReport, SaveError> {
        let path = self.path.clone().ok_or(SaveError::NoPath)?;
        let revision = self.revision.clone();
        // 연 형식은 이름이 아니라 내용으로 정했다. 이름이 다르더라도 그냥 저장이 형식을 바꾸지 않는다.
        self.save_with(&path, self.format(), Expect::Revision(&revision), allow_loss)
    }

    /// 문서를 재고 그리는 글꼴
    pub fn fonts(&self) -> &Fonts {
        self.layouter.fonts()
    }

    /// 다른 곳에 저장하고, 이후로는 그 파일을 편집하는 것으로 본다. 이름의 확장자가 형식을 정한다. 형식을 말하지 않는 이름이면 지금의 형식이다.
    pub fn save_as(&mut self, path: &Path, overwrite: bool, allow_loss: bool) -> Result<SaveReport, SaveError> {
        let expect = if overwrite { Expect::Anything } else { Expect::Nothing };
        let format = FileFormat::of_name(path).unwrap_or(self.format());
        self.save_with(path, format, expect, allow_loss)
    }

    /// 저장했을 때의 바이트와 보고. 디스크에는 쓰지 않는다.
    pub fn to_bytes(&mut self) -> Result<(Vec<u8>, SaveReport), SaveError> {
        self.to_bytes_as(self.format())
    }

    /// `format`으로 저장했을 때의 바이트와 보고. 디스크에는 쓰지 않는다.
    pub fn to_bytes_as(&mut self, format: FileFormat) -> Result<(Vec<u8>, SaveReport), SaveError> {
        self.commit_composing();
        // 배포용 문서는 만든 이가 고치지 못하게 한 것이라, 형식을 바꾸면 그 뜻이 사라진다.
        if format != self.format() && matches!(self.document.protection, Protection::Distribution { .. }) {
            return Err(SaveError::Distribution);
        }
        let settled = self.pages().settled().clone();
        self.origin
            .write(&self.document, &settled, format)
            .map_err(SaveError::Verification)
    }

    fn save_with(
        &mut self,
        path: &Path,
        format: FileFormat,
        expect: Expect<'_>,
        allow_loss: bool,
    ) -> Result<SaveReport, SaveError> {
        // 보이는 대로 저장한다. 입혀 보던 것을 두면, 저장한 파일에 있는 것을 그만둘 때 되돌리기 기록도 없이 잃는다.
        self.accept_trial();
        let (bytes, report) = self.to_bytes_as(format)?;
        let lost = Losses::of(&self.document, format, &report.lost);
        let news = lost.beyond(&self.accepted);
        if !news.is_empty() && !allow_loss {
            return Err(SaveError::WouldLose(news));
        }
        let result = save_guard::save(path, &bytes, expect, |written| {
            self.origin.check(written, &self.document, &report, format)
        });
        // 저장하는 순간에 다른 프로그램이 끼어든 경우에도 우리 문서는 저장됐다.
        if matches!(
            result,
            Ok(()) | Err(SaveError::ChangedDuringSave { .. } | SaveError::LostOutside { .. })
        ) {
            self.revision = files::revision(&bytes);
            self.saved = Some(self.document.clone());
            self.history.save(self.document.clone());
            self.on_disk = self.document.protection.clone();
            self.path = Some(path.to_owned());
            self.accepted = lost;
            if format != self.format() {
                self.origin.convert(format);
            }
        }
        result.map(|()| report)
    }
}

/// 파일에 암호가 걸려 있는가, 그리고 저장하면 어떻게 되는가. 암호는 저장할 때 걸리고 풀리므로 둘이 다를 수 있다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Lock {
    None,
    Locked,
    WillLock,
    WillUnlock,
    WillChange,
}

/// 저장하면서 잃는 것들. 형식을 바꾼 문서는 저장할 때마다 같은 것을 잃으므로, 이미 허락한 것 말고 새로 잃는 것만 다시 묻는다.
#[derive(Default)]
struct Losses {
    format: Option<FileFormat>,
    /// 잃는 것과 사용자에게 보일 말
    own: Vec<(Loss, String)>,
}

/// 앞의 글을 고치면 보고에 적힌 자리("구역 1 문단 3")가 밀린다. 그래서 자리 대신 그 문단의 이름표로 같은 손실인지 안다. 이름표가 없는 새 문단이면 적힌 그대로다.
#[derive(PartialEq, Eq, PartialOrd, Ord, Clone)]
enum Loss {
    Of(SourceToken, String),
    Plain(String),
}

impl Losses {
    fn of(document: &Document, format: FileFormat, lost: &[String]) -> Self {
        let mut places = HashMap::new();
        if !lost.is_empty() {
            let every = document.every_paragraph();
            places.extend(every.filter_map(|(path, own)| Some((save::place(&path), own.source?))));
        }
        let loss = |own: &String| {
            let Some((place, what)) = own.split_once(": ") else {
                return Loss::Plain(own.clone());
            };
            // "구역 1 문단 3의 2번째 컨트롤"
            let (paragraph, control) = match places.contains_key(place) {
                true => (place, ""),
                false => place.rsplit_once('의').unwrap_or((place, "")),
            };
            match places.get(paragraph) {
                Some(token) => Loss::Of(*token, format!("{control}: {what}")),
                None => Loss::Plain(own.clone()),
            }
        };
        Losses {
            format: Some(format),
            own: lost.iter().map(|own| (loss(own), own.clone())).collect(),
        }
    }

    /// 이 가운데 `accepted`에 없는 것
    fn beyond(&self, accepted: &Losses) -> Vec<String> {
        let mut known: BTreeMap<&Loss, usize> = BTreeMap::new();
        if self.format == accepted.format {
            accepted
                .own
                .iter()
                .for_each(|(own, _)| *known.entry(own).or_default() += 1);
        }
        let is_new = |(own, _): &&(Loss, String)| match known.get_mut(own) {
            Some(rest) if *rest > 0 => {
                *rest -= 1;
                false
            }
            _ => true,
        };
        self.own.iter().filter(is_new).map(|(_, text)| text.clone()).collect()
    }
}

/// 명령이 보는 것들: 연 시점의 문서, 앞 명령들의 걸음, 커서
type Given<'a> = (&'a Document, &'a [Range<usize>], &'a Position);

/// 명령 하나를 초안에 적용한다. 실패하거나 패닉이 나면 초안은 버려야 한다.
pub(crate) fn apply(
    command: &CommandInfo,
    draft: &mut Draft,
    given: Given<'_>,
    lay: Option<Lay<'_>>,
    params: Value,
) -> Result<Position, CommandError> {
    guarded(draft, given, lay, |context| command.run(context, params))
}

/// 만든 이가 고치지 못하게 배포한 문서다.
fn refuse_distributed(document: &Document) -> Result<(), CommandError> {
    match document.protection {
        Protection::Distribution { .. } => Err(CommandError::Refused("배포용 문서라 고칠 수 없다".into())),
        _ => Ok(()),
    }
}

/// 초안을 고치는 일 하나를 하고, 패닉과 문서의 틀을 깨는 변화를 오류로 바꾼다.
fn guarded(
    draft: &mut Draft,
    (original, done, caret): Given<'_>,
    lay: Option<Lay<'_>>,
    edit: impl FnOnce(&mut Context<'_>) -> Result<Position, CommandError>,
) -> Result<Position, CommandError> {
    refuse_distributed(original)?;
    let run = AssertUnwindSafe(|| {
        // 초안과 배치는 빌린 때가 다르다. 짧은 쪽에 맞추려면 새로 감싸야 한다.
        let mut lay = lay.map(|lay| move |own: &Document| lay(own));
        let lay = lay.as_mut().map(|own| own as Lay<'_>);
        let end = edit(&mut Context {
            draft,
            original,
            done,
            caret,
            lay,
        })?;
        // 구역 설정이 첫 문단을 떠나면 한글이 그 구역의 용지를 잃는다. 원래 그런 문서도 있어서, 명령이 옮겼을 때만 막는다.
        let moved = |(before, after): (&Arc<Section>, &Arc<Section>)| starts_section(before) && !starts_section(after);
        if original.sections.iter().zip(&draft.document.sections).any(moved) {
            return Err(CommandError::Internal("구역 설정이 첫 문단에서 밀려났다".into()));
        }
        Ok(end)
    });
    catch_unwind(run).unwrap_or_else(|panic| {
        let reason = panic
            .downcast_ref::<&str>()
            .map(ToString::to_string)
            .or_else(|| panic.downcast_ref::<String>().cloned());
        Err(CommandError::Internal(
            reason.unwrap_or_else(|| "이유를 알 수 없음".into()),
        ))
    })
}

/// 걸음들이 건드린 문단의 지금 주소
pub(crate) fn changed(draft: &Draft) -> Vec<Address> {
    let mut touched = BTreeSet::new();
    let walk = Walk::of(&draft.steps);
    for (index, step) in draft.steps.iter().enumerate() {
        let paths = match step {
            Step::Text { path, .. } | Step::Join { path, .. } | Step::Format { path } => vec![path.clone()],
            Step::SplitSection { path } => vec![path.with_body(path.section() + 1, 0)],
            Step::Insert { path, count } => (0..*count).map(|at| path.with_index(path.index() + at)).collect(),
            // 칸을 다시 놓은 것은 그 표가 놓인 문단이 바뀐 것으로 말한다.
            Step::Lists { owner, .. } => vec![owner.path.clone()],
            Step::NewLists { owner, lists } => {
                let paths = |(list, count): &(usize, usize)| {
                    let first = ParagraphPath::inside(owner, *list, 0);
                    (0..*count).map(move |index| first.with_index(index))
                };
                lists.iter().flat_map(paths).collect()
            }
            Step::Split { path, .. } => {
                vec![path.clone(), path.with_index(path.index() + 1)]
            }
            // 이은 문단들의 글은 그대로다. 잇는 곳의 문단만 바뀌었다.
            Step::JoinSection { path } => vec![path.clone()],
            Step::Remove { .. } => vec![],
            Step::Move { to, count, .. } => (0..*count).map(|at| to.with_index(to.index() + at)).collect(),
        };
        touched.extend(paths.into_iter().filter_map(|path| walk.path_since(index, path)));
    }
    let address = |path| Address::of(&draft.document, &path);
    touched.into_iter().map(address).collect()
}

/// 고른 글이 있던 문단들에서 글을 지우고 넣었는가
fn replaces(draft: &Draft, selected: &Range<Position>) -> bool {
    let inside = |path: &ParagraphPath| (&selected.start.path..=&selected.end.path).contains(&path);
    let mut steps = draft.steps.iter();
    steps.any(|step| matches!(step, Step::Text { path, removed, .. } if *removed > 0 && inside(path)))
}

/// 두 자리를 함께 품은 가장 안쪽 글에서 본 두 자리. 표나 상자 안의 자리는 그것이 놓인 글자의 자리이고 참이 붙는다.
fn together(one: &Position, other: &Position) -> Option<((Position, bool), (Position, bool))> {
    let outward = |own: &Position| -> Vec<Position> {
        std::iter::successors(Some(own.clone()), |own| own.path.owner().map(|(owner, _)| owner)).collect()
    };
    let same = |a: &Position, b: &Position| a.path.is_body() && b.path.is_body() || a.path.same_list(&b.path);
    let others = outward(other);
    outward(one).into_iter().enumerate().find_map(|(depth, own)| {
        let at = others.iter().position(|other| same(&own, other))?;
        Some(((own, depth > 0), (others[at].clone(), at > 0)))
    })
}

/// 구역 정보처럼 보이지 않는 것 뒤, 글이 시작하는 자리
fn starts_section(section: &Section) -> bool {
    let Some(first) = section.paragraphs.first() else {
        return false;
    };
    let settings = &first.inlines()[..first.text_start()];
    let is_section = |inline: &Inline| matches!(inline, Inline::Control(c) if c.kind == ControlKind::SectionStart);
    settings.iter().any(is_section)
}

fn first_text(document: &Document) -> Position {
    let path = ParagraphPath::body(0, 0);
    let offset = document.paragraph(&path).map_or(0, |paragraph| paragraph.text_start());
    Position { path, offset }
}

/// 사람이 한 글자로 보는 단위(자소 묶음)로 앞뒤를 찾는다. 가족 이모지는 여러 문자지만 한 글자다.
/// 오른쪽으로 한 글자 간 자리. 폭이 없어 보이지 않는 것은 글자와 함께 지나간다. 문단에 남은 글자가 없으면 `None`이다.
///
/// 채우지 않은 누름틀에서는 안내문 전체가 한 글자다. 커서는 그 앞에만 서고, 거기서 친 글이 안내문을 대신한다.
fn next_stop(paragraph: &Paragraph, mut at: usize) -> Option<usize> {
    let blanks = blanks(paragraph);
    if let Some(own) = blanks.iter().find(|own| own.holds(at)) {
        return Some(own.end + 1);
    }
    let hidden = hidden(paragraph);
    while hidden(at) {
        if blanks.iter().any(|own| own.begin == at) {
            return Some(at + 1);
        }
        at += 1;
    }
    (at < paragraph.len()).then(|| next_boundary(paragraph.units(), at))
}

fn previous_stop(paragraph: &Paragraph, mut at: usize) -> Option<usize> {
    let start = paragraph.text_start();
    let blanks = blanks(paragraph);
    // 오른쪽으로 갈 때처럼 누름틀의 앞에도 한 번 선다.
    if let Some(own) = blanks.iter().find(|own| own.holds(at)) {
        return Some(own.begin).filter(|at| *at >= start);
    }
    let hidden = hidden(paragraph);
    while at > start && hidden(at - 1) {
        if let Some(own) = blanks.iter().find(|own| own.end == at - 1) {
            return Some(own.begin + 1);
        }
        at -= 1;
    }
    (at > start).then(|| previous_boundary(paragraph.units(), at))
}

/// 화면에 보이지 않는 자리인가: 폭 없는 컨트롤과, 변경 추적으로 지워 감춘 글
pub(crate) fn hidden(paragraph: &Paragraph) -> impl Fn(usize) -> bool {
    let shown = shown(paragraph, false);
    move |at| {
        shown.get(at) == Some(&Shown::Hidden)
            || paragraph.units().get(at) == Some(&OBJECT)
                && matches!(&paragraph.inlines()[paragraph.inline_index(at)], Inline::Control(control) if !is_visible(control))
    }
}

fn next_boundary(units: &[u16], at: usize) -> usize {
    let text = String::from_utf16_lossy(&units[at..]);
    at + text
        .graphemes(true)
        .next()
        .map_or(1, |cluster| cluster.encode_utf16().count())
}

fn previous_boundary(units: &[u16], at: usize) -> usize {
    let text = String::from_utf16_lossy(&units[..at]);
    at - text
        .graphemes(true)
        .next_back()
        .map_or(0, |cluster| cluster.encode_utf16().count())
}
