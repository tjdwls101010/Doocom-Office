//! 문서에 있는 필드를 찾는다: 누름틀, 하이퍼링크, 책갈피, 이름이 있는 칸, 메모, 그 밖의 필드
//!
//! 필드에는 문서를 다시 열어도 같은 번호가 없다. 한글처럼 이름과, 같은 이름 가운데 몇 번째인지(순번)로 부른다. 이름이 없는 것은 자리로 부른다.

use crate::quote::quoted;
use crate::{
    address::Address,
    format::names::LinkKind,
    registry::{CommandError, Context},
    session::Session,
};
use doocom_model::{
    document::Document,
    field::{ClickHere, Field, FieldKind, Link},
    object::Object,
    paragraph::{Control, ControlKind, LINE_BREAK, ListRole, Paragraph, Setting},
    position::{ParagraphPath, Position},
    shown::live_text,
    step::{Side, map_object_through, map_through},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{num::NonZeroUsize, sync::Arc};

/// 필드 목록의 한 토막
#[derive(Debug, Serialize)]
pub struct FieldPart {
    pub rev: String,
    pub fields: Vec<FieldEntry>,
    /// 뒤가 더 있으면 이어 볼 자리
    pub next: Option<Address>,
}

/// 필드 하나. 갈래에 없는 값은 적지 않는다.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FieldEntry {
    pub kind: &'static str,
    /// 이름이 없으면 빈 글이다.
    pub name: String,
    /// 같은 이름 가운데 몇 번째인가. 1부터 센다. 세지 않은 물음(`field`)이면 0이고 적지 않는다.
    #[serde(skip_serializing_if = "is_uncounted")]
    pub number: usize,
    /// 필드가 시작하는 자리. 칸이면 그 첫 문단이다.
    pub at: Address,
    /// 지금 값. 문단은 줄바꿈으로 나누고, 채우지 않은 누름틀은 빈 글이다.
    pub text: String,
    /// 누름틀을 채웠는가
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filled: Option<bool>,
    /// 누름틀을 채우기 전에 보이는 글
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guide: Option<String>,
    /// 누름틀의 도움말
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memo: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form_editable: Option<bool>,
    /// 하이퍼링크가 가리키는 것의 갈래와 주소
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<LinkKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// 메모를 단 사람과 메모의 글
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    /// 그 밖의 필드가 파일에 적힌 글. 날짜의 꼴이나 계산식이 여기 있다.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde가 참조로 부른다.
fn is_uncounted(number: &usize) -> bool {
    *number == 0
}

/// 필드 하나를 가리키는 법. 이름(과 순번)이나 자리 가운데 하나를 적는다.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FieldRef {
    /// 필드의 이름
    name: Option<String>,
    /// 같은 이름 가운데 몇 번째인가. 1부터 세고, 적지 않으면 첫 번째다.
    number: Option<NonZeroUsize>,
    /// 필드가 시작하는 자리나 그 안의 자리. 겹쳐 있으면 가장 안쪽이다. 이름이 있는 칸은 칸 안의 자리다.
    at: Option<Address>,
}

/// 필드가 놓인 꼴
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// 두 컨트롤이 두른 글. 끝을 잃은 파일이면 `end`가 없다.
    Span { begin: Position, end: Option<Position> },
    /// 한 지점의 책갈피
    Point(Position),
    /// 이름이 있는 칸
    Cell { owner: Position, list: usize },
    /// 하이퍼링크를 건 그림이나 도형
    Object(Position),
}

impl Place {
    /// 문서의 차례를 정하는 자리
    pub(crate) fn start(&self) -> Position {
        match self {
            Place::Span { begin, .. } => begin.clone(),
            Place::Point(at) | Place::Object(at) => at.clone(),
            Place::Cell { owner, list } => Position {
                path: ParagraphPath::inside(owner, *list, 0),
                offset: 0,
            },
        }
    }

    /// 안에 든 글의 처음과 끝
    pub(crate) fn inside(&self, document: &Document) -> Option<(Position, Position)> {
        match self {
            Place::Span { begin, end } => {
                let from = Position {
                    path: begin.path.clone(),
                    offset: begin.offset + 1,
                };
                Some((from, end.clone()?))
            }
            Place::Cell { owner, list } => {
                let host = document.paragraph(&owner.path)?;
                let (_, control) = host.controls().find(|(at, _)| *at == owner.offset)?;
                let paragraphs = &control.lists.get(*list)?.paragraphs;
                let path = ParagraphPath::inside(owner, *list, 0);
                let to = Position {
                    path: path.with_index(paragraphs.len().checked_sub(1)?),
                    offset: paragraphs.last()?.len(),
                };
                let offset = paragraphs.first()?.text_start();
                Some((Position { path, offset }, to))
            }
            Place::Point(_) | Place::Object(_) => None,
        }
    }
}

/// 찾은 필드 하나
#[derive(Clone, Debug)]
pub(crate) struct Found {
    pub place: Place,
    pub name: String,
    pub number: usize,
}

/// 컨트롤 하나에서 필드가 되는 것의 자리와 이름
fn of_control(document: &Document, at: Position, own: &Control, out: &mut Vec<(Place, String)>) {
    match &own.setting {
        Some(Setting::Field(field)) => {
            let end = end_of(document, &at, own);
            out.push((Place::Span { begin: at, end }, field.name.clone()));
            return;
        }
        Some(Setting::Bookmark(name)) => return out.push((Place::Point(at), name.clone())),
        _ => {}
    }
    if object_link(own).is_some() {
        out.push((Place::Object(at.clone()), String::new()));
    }
    let cells = own.table.iter().flat_map(|table| &table.cells).enumerate();
    out.extend(cells.filter(|(_, cell)| !cell.name.is_empty()).map(|(list, cell)| {
        let owner = at.clone();
        (Place::Cell { owner, list }, cell.name.clone())
    }));
}

fn object_link(own: &Control) -> Option<&str> {
    match own.object.as_deref()? {
        Object::Shape(own) => own.link.as_deref(),
        _ => None,
    }
}

/// 짝의 끝. 시작과 같은 목록에 있다.
fn end_of(document: &Document, begin: &Position, own: &Control) -> Option<Position> {
    own.pair?;
    let paths = (begin.path.index()..).map(|index| begin.path.with_index(index));
    let mut paragraphs = paths.map_while(|path| Some((document.paragraph(&path)?, path)));
    paragraphs.find_map(|(paragraph, path)| {
        let after = if path == begin.path { begin.offset + 1 } else { 0 };
        let mut controls = paragraph.controls().filter(|(at, _)| *at >= after);
        let end = controls.find(|(_, other)| other.kind == ControlKind::FieldEnd && other.pair == own.pair);
        end.map(|(offset, _)| Position { path, offset })
    })
}

/// 문서의 모든 필드. 문서에 나오는 차례다.
pub(crate) fn every(document: &Document) -> Vec<Found> {
    let mut own = vec![];
    for (path, paragraph) in document.every_paragraph() {
        for (offset, control) in paragraph.controls() {
            let at = Position {
                path: path.clone(),
                offset,
            };
            of_control(document, at, control, &mut own);
        }
    }
    own.sort_by_cached_key(|(place, _)| place.start());
    let mut counts = std::collections::HashMap::<String, usize>::new();
    let numbered = own.into_iter().map(|(place, name)| {
        let number = counts.entry(name.clone()).or_default();
        *number += 1;
        Found {
            place,
            name,
            number: *number,
        }
    });
    numbered.collect()
}

fn control<'d>(document: &'d Document, at: &Position) -> Option<&'d Arc<Control>> {
    let mut controls = document.paragraph(&at.path)?.controls();
    controls.find(|(own, _)| *own == at.offset).map(|(_, own)| own)
}

/// 두 자리 사이의 문단과 그 안의 범위
pub(crate) fn between<'d>(
    document: &'d Document,
    from: &'d Position,
    to: &'d Position,
) -> impl Iterator<Item = (&'d Arc<Paragraph>, std::ops::Range<usize>)> {
    (from.path.index()..=to.path.index()).filter_map(move |index| {
        let own = document.paragraph(&from.path.with_index(index))?;
        let start = if index == from.path.index() { from.offset } else { 0 };
        let end = if index == to.path.index() { to.offset } else { own.len() };
        Some((own, start..end))
    })
}

impl Found {
    /// 필드의 뜻. 책갈피 한 점이나 칸이면 없다.
    pub(crate) fn field<'d>(&self, document: &'d Document) -> Option<&'d Field> {
        match &self.place {
            Place::Span { begin, .. } => control(document, begin)?.field(),
            _ => None,
        }
    }

    /// 개체에 건 것까지, 하이퍼링크가 가리키는 곳
    pub(crate) fn link(&self, document: &Document) -> Option<Link> {
        match &self.place {
            Place::Object(at) => Some(Link::parse(object_link(control(document, at)?)?)),
            _ => self.field(document)?.as_link(),
        }
    }

    pub(crate) fn click_here(&self, document: &Document) -> Option<ClickHere> {
        self.field(document)?.as_click_here()
    }

    pub(crate) fn is_bookmark(&self, document: &Document) -> bool {
        matches!(self.place, Place::Point(_)) || self.field(document).is_some_and(|own| own.kind == FieldKind::Bookmark)
    }

    pub(crate) fn text(&self, document: &Document) -> String {
        let Some((from, to)) = self.place.inside(document) else {
            return String::new();
        };
        let texts = between(document, &from, &to).map(|(own, range)| live_text(own, range));
        let mut out = texts.collect::<Vec<_>>();
        let line_break = char::from_u32(LINE_BREAK.into()).unwrap_or('\n');
        out.iter_mut()
            .for_each(|own| *own = own.replace(line_break, "\u{2028}"));
        out.join("\n")
    }

    /// 필드의 바로 앞과 뒤에서 같은 문단에 있는 글(스무 글자까지). 이름이 같은 누름틀을 가려내는 데 쓴다. 칸의 앞뒤에는 글이 없다.
    pub(crate) fn around(&self, document: &Document) -> Option<(String, String)> {
        const MOST: usize = 20;
        let (begin, end) = match &self.place {
            Place::Span { begin, end } => (begin, end.as_ref().unwrap_or(begin)),
            Place::Point(at) | Place::Object(at) => (at, at),
            Place::Cell { .. } => return None,
        };
        let before = live_text(document.paragraph(&begin.path)?, 0..begin.offset);
        let last = document.paragraph(&end.path)?;
        let after = live_text(last, end.offset + 1..last.len());
        let skipped = before.chars().count().saturating_sub(MOST);
        Some((
            before.chars().skip(skipped).collect(),
            after.chars().take(MOST).collect(),
        ))
    }

    /// `entry`와 `around`에 글이 적히는 문단들: 놓인 문단, 값이 걸친 문단, 메모의 글
    pub(crate) fn holds(&self, document: &Document) -> Vec<ParagraphPath> {
        let start = self.place.start();
        let mut out = vec![start.path.clone()];
        if let Some((from, to)) = self.place.inside(document) {
            out.extend((from.path.index()..=to.path.index()).map(|index| from.path.with_index(index)));
        }
        let own = control(document, &start).filter(|_| self.field(document).and_then(Field::as_memo).is_some());
        for (list, own) in own.iter().flat_map(|own| own.lists.iter().enumerate()) {
            if own.role == ListRole::Memo {
                out.extend((0..own.paragraphs.len()).map(|index| ParagraphPath::inside(&start, list, index)));
            }
        }
        out
    }

    pub(crate) fn entry(&self, document: &Document) -> FieldEntry {
        let field = self.field(document);
        let click = self.click_here(document);
        let link = self.link(document);
        let text = self.text(document);
        let memo = field.and_then(Field::as_memo);
        let comment = memo.is_some().then(|| {
            let own = control(document, &self.place.start());
            let lists = own.iter().flat_map(|own| &own.lists);
            let paragraphs = lists
                .filter(|list| list.role == ListRole::Memo)
                .flat_map(|own| &own.paragraphs);
            let texts = paragraphs.map(|own| live_text(own, 0..own.len()));
            texts.collect::<Vec<_>>().join("\n")
        });
        let known = click.is_some() || link.is_some() || memo.is_some() || self.is_bookmark(document);
        let has_object = || {
            let inside = self.place.inside(document);
            inside.is_some_and(|(from, to)| holds_object(document, &from, &to))
        };
        FieldEntry {
            kind: match &self.place {
                Place::Span { .. } => field.map_or("unknown", |own| name_of(own.kind)),
                Place::Point(_) => "bookmark",
                Place::Cell { .. } => "cell",
                Place::Object(_) => "hyperlink",
            },
            name: self.name.clone(),
            number: self.number,
            at: match &self.place {
                Place::Cell { .. } => Address::of(document, &self.place.start().path),
                _ => Address::at(document, &self.place.start()),
            },
            filled: click.is_some().then(|| !text.is_empty() || has_object()),
            text,
            form_editable: field.filter(|_| click.is_some()).map(|own| own.form_editable),
            memo: click.as_ref().map(|own| own.memo.clone()),
            guide: click.map(|own| own.guide),
            link: link.as_ref().map(|own| own.kind.into()),
            target: link.map(|own| own.target),
            author: memo.map(|own| own.author),
            comment,
            command: field.filter(|_| !known).map(|own| own.command.clone()),
        }
    }
}

/// 표나 그림처럼 글이 아닌 것이 들었는가
pub(crate) fn holds_object(document: &Document, from: &Position, to: &Position) -> bool {
    between(document, from, to).any(|(own, range)| {
        own.controls()
            .any(|(at, own)| range.contains(&at) && own.kind.is_object())
    })
}

/// 스크립트가 쓰는 갈래의 이름
fn name_of(kind: FieldKind) -> &'static str {
    match kind {
        FieldKind::ClickHere => "click_here",
        FieldKind::Hyperlink => "hyperlink",
        FieldKind::Bookmark => "bookmark",
        FieldKind::Formula => "formula",
        FieldKind::CrossReference => "cross_reference",
        FieldKind::Date => "date",
        FieldKind::DocumentDate => "document_date",
        FieldKind::Path => "path",
        FieldKind::Summary => "summary",
        FieldKind::UserInformation => "user_information",
        FieldKind::MailMerge => "mail_merge",
        FieldKind::Memo => "memo",
        FieldKind::Proofreading(_) => "proofreading",
        FieldKind::PrivateInformation => "private_information",
        FieldKind::TableOfContents => "table_of_contents",
        FieldKind::Citation => "citation",
        FieldKind::Bibliography => "bibliography",
        FieldKind::Metadata => "metadata",
        FieldKind::Unknown => "unknown",
    }
}

impl Session {
    /// `from`부터 필드 `limit`개. `query`가 있으면 그 말이 이름, 값, 안내문, 주소 가운데 하나에 든 것만 준다.
    pub fn fields(&self, from: Option<&Address>, limit: usize, query: Option<&str>) -> Result<FieldPart, CommandError> {
        let document = self.document();
        let from = from.map(|address| {
            let path = address.resolve(document).map_err(|reason| CommandError::BadAddress {
                address: address.to_string(),
                reason,
            })?;
            let offset = address.offset.unwrap_or(0);
            Ok(Position { path, offset })
        });
        let from = from.transpose()?;
        let every = every(document).into_iter();
        let later = every.filter(|own| from.as_ref().is_none_or(|from| own.place.start() >= *from));
        let matching = |own: &FieldEntry| {
            query.is_none_or(|query| {
                let more = [&own.guide, &own.target, &own.comment].into_iter().flatten();
                [&own.name, &own.text]
                    .into_iter()
                    .chain(more)
                    .any(|own| own.contains(query))
            })
        };
        let mut rest = later.map(|own| own.entry(document)).filter(matching);
        Ok(FieldPart {
            rev: self.revision().to_owned(),
            fields: rest.by_ref().take(limit).collect(),
            next: rest.next().map(|own| own.at),
        })
    }
}

impl Session {
    /// 커서를 품은 가장 안쪽의 필드. 개체를 골랐으면 그 개체에 건 링크다.
    pub(crate) fn field_here(&self) -> Option<FieldEntry> {
        let document = self.document();
        let mut at = self.caret().clone();
        at.offset = at.offset.max(document.paragraph(&at.path)?.text_start());
        Some(here(document, &at)?.entry(document))
    }

    /// 이 자리를 품은 필드
    pub(crate) fn fields_at(&self, at: &Address) -> Result<FieldEntry, CommandError> {
        let own = self.looking(|context| context.field(&FieldRef::at(at.clone())))?;
        Ok(own.entry(self.document()))
    }
}

impl FieldRef {
    pub(crate) fn at(at: Address) -> FieldRef {
        FieldRef {
            name: None,
            number: None,
            at: Some(at),
        }
    }

    fn told(&self) -> String {
        match (&self.at, &self.name) {
            (Some(at), _) => at.to_string(),
            (None, name) => {
                let number = self.number.map_or(1, NonZeroUsize::get);
                format!("필드 {} {number}번", quoted(name.as_deref().unwrap_or_default()))
            }
        }
    }
}

impl Context<'_> {
    /// 이름이나 자리가 가리키는 필드. 자리와 순번은 문서를 연 시점의 것이고, 앞 명령이 만든 필드는 이름으로만 부를 수 있다.
    pub(crate) fn field(&self, wanted: &FieldRef) -> Result<Found, CommandError> {
        let (document, original) = (&self.draft.document, self.original);
        let own = match (&wanted.at, &wanted.name) {
            (Some(_), Some(_)) => {
                return Err(CommandError::BadParams(
                    "필드는 `name`이나 `at` 가운데 하나로 가리킨다".into(),
                ));
            }
            (None, None) => {
                return Err(CommandError::BadParams("필드의 `name`이나 `at`을 적는다".into()));
            }
            (Some(_), None) if wanted.number.is_some() => {
                return Err(CommandError::BadParams("`number`는 `name`과 함께 적는다".into()));
            }
            (Some(at), None) => {
                let place = self.locate(at, |_| 0)?;
                let found = innermost(every(original), &place);
                found.ok_or_else(|| CommandError::BadAddress {
                    address: at.to_string(),
                    reason: "여기에는 필드가 없다. `fields`가 주는 자리를 쓴다".into(),
                })?
            }
            (None, Some(name)) => {
                let number = wanted.number.map_or(1, NonZeroUsize::get);
                let same = |own: &Found| own.name == *name && own.number == number;
                match every(original).into_iter().find(same) {
                    Some(own) => own,
                    None => {
                        return every(document)
                            .into_iter()
                            .find(same)
                            .ok_or_else(|| self.no_field(wanted));
                    }
                }
            }
        };
        let start = own.place.start();
        let is_cell = matches!(own.place, Place::Cell { .. });
        let now = self.follow(&wanted.told(), |steps| match is_cell {
            true => map_through(steps, &start, Side::Before),
            false => map_object_through(steps, &start),
        })?;
        let same = |other: &Found| match (&other.place, is_cell) {
            (Place::Cell { owner, list }, true) => now.path.owner() == Some((owner.clone(), *list)),
            (Place::Cell { .. }, false) | (_, true) => false,
            (place, false) => place.start() == now,
        };
        every(document)
            .into_iter()
            .find(same)
            .ok_or_else(|| self.no_field(wanted))
    }

    fn no_field(&self, wanted: &FieldRef) -> CommandError {
        const MOST: usize = 20;
        let every = every(self.original);
        let mut names: Vec<String> = vec![];
        for own in every.iter().filter(|own| !own.name.is_empty() && own.number == 1) {
            let count = every.iter().filter(|other| other.name == own.name).count();
            names.push(match count {
                1 => quoted(&own.name),
                _ => format!("{}({count}개)", quoted(&own.name)),
            });
        }
        let known = match names.len() {
            0 => "이름이 있는 필드가 없다".to_owned(),
            count if count > MOST => format!("있는 이름: {} 등 {count}가지", names[..MOST].join(", ")),
            _ => format!("있는 이름: {}", names.join(", ")),
        };
        CommandError::Refused(format!("{}이 없다. {known}", wanted.told()))
    }
}

/// 자리에 놓이거나 그 자리를 품은 필드. 거기서 시작하는 것이 먼저고, 그다음은 가장 늦게 시작한 것이다.
fn innermost(own: Vec<Found>, at: &Position) -> Option<Found> {
    let holds = |own: &Found| match &own.place {
        Place::Span { begin, end } => {
            begin.path.same_list(&at.path) && begin < at && end.as_ref().is_some_and(|end| at <= end)
        }
        Place::Cell { owner, list } => at.path.owner() == Some((owner.clone(), *list)),
        Place::Point(_) | Place::Object(_) => false,
    };
    let starts = |own: &Found| !matches!(own.place, Place::Cell { .. }) && own.place.start() == *at;
    let last = own.iter().rposition(starts);
    // 칸은 그 안의 필드보다 먼저 나온다.
    let last = last.or_else(|| own.iter().rposition(holds));
    last.and_then(|last| own.into_iter().nth(last))
}

/// `innermost(every(document), at)`과 같은 것을 문서를 모두 훑지 않고 찾는다. 커서를 품을 수 있는 것은 그 목록에서 앞에 시작한 필드와 그 목록이 이루는 칸뿐이다. 순번은 문서를 모두 세야 알 수 있어 0으로 둔다.
pub(crate) fn here(document: &Document, at: &Position) -> Option<Found> {
    let found = |(place, name)| Found { place, name, number: 0 };
    if let Some(own) = control(document, at) {
        let mut starting = vec![];
        of_control(document, at.clone(), own, &mut starting);
        let own = starting
            .into_iter()
            .rfind(|(place, _)| !matches!(place, Place::Cell { .. }));
        if own.is_some() {
            return own.map(found);
        }
    }
    // 뒤에서부터 보면, 끝을 먼저 만난 짝은 커서 앞에서 닫힌 것이다.
    let mut closed = std::collections::HashSet::new();
    for index in (0..=at.path.index()).rev() {
        let path = at.path.with_index(index);
        let Some(paragraph) = document.paragraph(&path).filter(|own| !own.inlines().is_empty()) else {
            continue;
        };
        let before = if index == at.path.index() {
            at.offset
        } else {
            paragraph.len() + 1
        };
        let mut controls: Vec<_> = paragraph.controls().filter(|(offset, _)| *offset < before).collect();
        while let Some((offset, own)) = controls.pop() {
            if own.kind == ControlKind::FieldEnd {
                closed.extend(own.pair);
            }
            let Some(field) = own
                .field()
                .filter(|_| own.pair.is_some_and(|pair| !closed.contains(&pair)))
            else {
                continue;
            };
            let begin = Position {
                path: path.clone(),
                offset,
            };
            let end = end_of(document, &begin, own);
            if end.as_ref().is_some_and(|end| at <= end) {
                return Some(found((Place::Span { begin, end }, field.name.clone())));
            }
        }
    }
    let (owner, list) = at.path.owner()?;
    let cell = control(document, &owner)?.table.as_deref()?.cells.get(list)?;
    (!cell.name.is_empty()).then(|| found((Place::Cell { owner, list }, cell.name.clone())))
}

/// 이 자리가 짝의 두 끝 사이인가. 여기서 목록을 둘로 가르면 짝이 갈라진다. 형광펜과 변경 추적의 짝도 본다.
pub(crate) fn crosses(document: &Document, at: &Position) -> bool {
    let start = Position {
        path: at.path.with_index(0),
        offset: 0,
    };
    let mut open = std::collections::HashSet::new();
    for (own, range) in between(document, &start, at) {
        for (_, own) in own.controls().filter(|(at, _)| range.contains(at)) {
            match own.pair {
                Some(pair) if own.begins_pair() => drop(open.insert(pair)),
                Some(pair) => drop(open.remove(&pair)),
                None => {}
            }
        }
    }
    !open.is_empty()
}
