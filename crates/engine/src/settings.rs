//! 문단이 아닌 것들: 문서 정보, 구역마다의 용지와 설정, 있던 스타일. 두 문서에서 무엇이 달라졌는지 가려내고 옛것으로 돌린다.

use crate::{
    clip::transplant,
    edit::{Draft, leads},
    format::char::DEFAULT_FONT,
};
use doocom_model::{
    columns::Columns,
    document::Document,
    paragraph::{ControlKind, ListRole, Paragraph, Setting},
    position::ParagraphPath,
    style::{
        BorderFill, BorderFillId, Bullet, CharShape, FromOne, Heading, NamedStyle, Numbering, NumberingId, ParaShape,
        Script, StyleId, Styles, TabStops,
    },
};
use std::{
    collections::{BTreeSet, HashSet},
    sync::Arc,
};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum SettingKey {
    /// 구역을 나누거나 이었다.
    Sections,
    Page(usize),
    Section(usize),
    /// 구역의 첫 문단 앞에 놓인 단 설정. 구역의 것이라 문단을 견줄 때는 보지 않는다.
    Columns(usize),
    Style(String),
    Document,
    Information,
}

/// 선도 바탕도 없는 테두리인가. 형식에 따라 이것을 적기도 하고 적지 않기도 한다.
pub(crate) fn draws_nothing(own: &BorderFill) -> bool {
    own.left.is_none()
        && own.right.is_none()
        && own.top.is_none()
        && own.bottom.is_none()
        && own.fill == Default::default()
}

/// 스타일 하나를 다른 문서의 것과 견줄 수 있게 푼 것. 번호는 문서마다 다르므로 가리키는 것의 내용으로 바꾼다.
#[derive(PartialEq)]
struct Told {
    own: NamedStyle,
    next: Option<String>,
    para: ParaShape,
    char: CharShape,
    fonts: Vec<String>,
    /// 문단과 글자의 테두리
    borders: [Option<BorderFill>; 2],
    tabs: TabStops,
    numbering: Option<Numbering>,
    bullet: Option<Bullet>,
}

fn style(document: &Document, name: &str) -> Option<Told> {
    let styles = &document.styles;
    let mut own = styles.named.iter().find(|own| own.name == name)?.clone();
    let mut para = styles.para_shape(own.para_shape).cloned().unwrap_or_default();
    let mut char = styles.char_shape(own.char_shape).cloned().unwrap_or_default();
    let next = styles.named.get(own.next.0 as usize).map(|own| own.name.clone());
    (own.para_shape, own.char_shape, own.next) = Default::default();
    let fill = |id: Option<BorderFillId>| {
        styles
            .border_fills
            .get(id?.0)
            .filter(|own| !draws_nothing(own))
            .cloned()
    };
    let borders = [fill(para.border.fill.take()), fill(char.border_fill.take())];
    let tabs = styles.tab_stops(para.tab_stops).cloned().unwrap_or_default();
    para.tab_stops = Default::default();
    let (mut numbering, mut bullet) = (None, None);
    match &mut para.heading {
        Heading::Number { numbering: id, .. } => {
            numbering = styles.numberings.get(id.0).cloned();
            *id = Default::default();
        }
        Heading::Bullet { bullet: id, .. } => {
            bullet = styles.bullets.get(id.0).cloned();
            *id = Default::default();
        }
        _ => {}
    }
    // 글꼴의 표에 없는 번호는 글꼴을 처음 더할 때 넣는 기본 글꼴로 그린다.
    let fonts = Script::ALL.into_iter().map(|script| {
        let own = styles.fonts[script].get(usize::from(char.font[script]));
        own.map_or(DEFAULT_FONT, |own| &own.name).to_owned()
    });
    let fonts = fonts.collect();
    char.font = Default::default();
    Some(Told {
        own,
        next,
        para,
        char,
        fonts,
        borders,
        tabs,
        numbering,
        bullet,
    })
}

/// 구역의 처음에 정한 단. 한 단은 적지 않은 것과 같다.
fn columns(document: &Document, section: usize) -> Vec<Columns> {
    let first = document.sections.get(section).and_then(|own| own.paragraphs.first());
    let own = first
        .into_iter()
        .flat_map(|own| leads(own))
        .filter_map(|(_, own)| match &own.setting {
            Some(Setting::Columns(own)) if own.count > 1 => Some(own.clone()),
            _ => None,
        });
    own.collect()
}

/// 구역의 바탕쪽이 쓰이는 곳과 그 수. 글은 안의 문단들이 말하지만, 통째로 생기거나 없어진 것은 거기서 드러나지 않는다.
pub(crate) fn masters(document: &Document, section: usize) -> (Option<Setting>, usize) {
    let first = document.sections.get(section).and_then(|own| own.paragraphs.first());
    let start = first.and_then(|own| own.controls().find(|(_, own)| own.kind == ControlKind::SectionStart));
    start.map_or((None, 0), |(_, own)| {
        let count = own.lists.iter().filter(|own| own.role == ListRole::MasterPage).count();
        ((count > 0).then(|| own.setting.clone()).flatten(), count)
    })
}

/// 구역의 설정을 다른 문서의 것과 견줄 수 있게 푼 것. 쪽 테두리와 개요 번호는 번호가 아니라 그 내용으로 견준다.
fn section(document: &Document, at: usize) -> Option<impl PartialEq + use<>> {
    let own = document.sections.get(at)?;
    let mut setup = own.setup;
    let borders = [
        &mut setup.borders.every,
        &mut setup.borders.even,
        &mut setup.borders.odd,
    ];
    let fills = borders.map(|own| {
        let fill = own.as_mut()?.border_fill.take()?;
        document.styles.border_fills.get(fill.0).cloned()
    });
    let outline = own.outline.and_then(|id| document.styles.numberings.get(id.0).cloned());
    Some((setup, fills, outline, masters(document, at)))
}

/// 두 문서에서 이 스타일이 같은가. 다음 스타일의 이름을 바꾼 것은 그 스타일의 일이지 이것이 달라진 것이 아니다.
fn same_style(one: &Document, other: &Document, name: &str) -> bool {
    let (mut own, theirs) = (style(one, name), style(other, name));
    if own == theirs {
        return true;
    }
    if let (Some(own), Some(theirs)) = (&mut own, &theirs)
        && own.next != theirs.next
    {
        let mut all = renamed(one, other).into_iter();
        let is_next = |(at, new): &(usize, String)| {
            Some(&one.styles.named[*at].name) == own.next.as_ref() && Some(new) == theirs.next.as_ref()
        };
        if all.any(|own| is_next(&own)) {
            own.next.clone_from(&theirs.next);
        }
    }
    own == theirs
}

/// 저쪽 표의 `id`번 것이 이 표에서는 몇 번인가. 없으면 더한다.
fn place<T: Clone + PartialEq>(all: &mut FromOne<T>, theirs: &FromOne<T>, id: u32) -> Option<u32> {
    let own = theirs.get(id)?;
    if all.get(id) == Some(own) {
        return Some(id);
    }
    let known = all.as_slice().iter().position(|other| other == own);
    Some(known.map_or_else(|| all.push(own.clone()), |at| at as u32 + 1))
}

/// 이름을 바꾼 스타일의 자리와 새 이름. 모양까지 달라졌으면 지우고 새로 만든 것일 수 있어, 그 스타일을 쓰던 문단이 지금도 그 자리의 스타일을 쓰는지 본다.
pub(crate) fn renamed(old: &Document, new: &Document) -> Vec<(usize, String)> {
    let users = |own: &Document, at: usize| -> HashSet<String> {
        let every = own.every_paragraph().filter(|(_, own)| own.style.0 as usize == at);
        every
            .map(|(_, own)| own.plain_text())
            .filter(|own| !own.trim().is_empty())
            .collect()
    };
    let is_kept = |at: usize| !users(old, at).is_disjoint(&users(new, at));
    let (old, new) = (&*old.styles, &*new.styles);
    let has = |all: &Styles, name: &str| all.named.iter().any(|own| own.name == name);
    let both = old.named.iter().zip(&new.named).enumerate();
    let own = both.filter(|(at, (a, b))| {
        let is_other = a.name != b.name && !has(new, &a.name) && !has(old, &b.name);
        let looks_same = old.para_shape(a.para_shape) == new.para_shape(b.para_shape)
            && old.char_shape(a.char_shape) == new.char_shape(b.char_shape);
        is_other && (looks_same || is_kept(*at))
    });
    own.map(|(at, (_, b))| (at, b.name.clone())).collect()
}

impl SettingKey {
    pub fn name(&self) -> &'static str {
        match self {
            SettingKey::Sections => "구역",
            SettingKey::Page(_) => "편집 용지",
            SettingKey::Section(_) => "구역 설정",
            SettingKey::Columns(_) => "단의 설정",
            SettingKey::Style(_) => "스타일",
            SettingKey::Document => "문서 설정",
            SettingKey::Information => "문서 정보",
        }
    }

    /// 구역의 것인가
    pub fn is_of_section(&self) -> bool {
        matches!(
            self,
            SettingKey::Sections | SettingKey::Page(_) | SettingKey::Section(_) | SettingKey::Columns(_)
        )
    }

    /// 보여 줄 구역
    pub fn section(&self) -> usize {
        match self {
            SettingKey::Page(own) | SettingKey::Section(own) | SettingKey::Columns(own) => *own,
            _ => 0,
        }
    }

    /// 두 문서에서 이것이 같은가
    pub fn is_same(&self, one: &Document, other: &Document) -> bool {
        let sections = |own: usize| (one.sections.get(own), other.sections.get(own));
        match self {
            SettingKey::Sections => one.sections.len() == other.sections.len(),
            SettingKey::Page(own) => match sections(*own) {
                (Some(a), Some(b)) => a.page == b.page,
                (a, b) => a.is_none() && b.is_none(),
            },
            SettingKey::Section(own) => section(one, *own) == section(other, *own),
            SettingKey::Columns(own) => columns(one, *own) == columns(other, *own),
            SettingKey::Style(name) => Arc::ptr_eq(&one.styles, &other.styles) || same_style(one, other, name),
            SettingKey::Document => one.setup == other.setup,
            SettingKey::Information => one.information == other.information,
        }
    }

    /// `one`의 이것이 `other`의 `there`와 같은가. 구역이 나뉘어 번호가 달라졌을 수 있다.
    pub fn is_same_as(&self, there: &SettingKey, one: &Document, other: &Document) -> bool {
        let sections = (one.sections.get(self.section()), other.sections.get(there.section()));
        match (self, sections) {
            (SettingKey::Page(_), (Some(a), Some(b))) => a.page == b.page,
            (SettingKey::Section(_), _) => section(one, self.section()) == section(other, there.section()),
            (SettingKey::Columns(a), _) => columns(one, *a) == columns(other, there.section()),
            _ => self.is_same(one, other),
        }
    }

    /// 구역의 첫 문단을 따라간 것. 어디로 갔는지 알 수 없으면 없다.
    pub fn moved(&self, to: impl Fn(&ParagraphPath) -> Option<ParagraphPath>) -> Option<SettingKey> {
        let section = |own: usize| to(&ParagraphPath::body(own, 0)).map(|own| own.section());
        Some(match self {
            SettingKey::Page(own) => SettingKey::Page(section(*own)?),
            SettingKey::Section(own) => SettingKey::Section(section(*own)?),
            SettingKey::Columns(own) => SettingKey::Columns(section(*own)?),
            other => other.clone(),
        })
    }

    /// `was`의 것(`section`번째 구역)으로 바꾼다. 문단들까지 얽혀 따로 되돌릴 수 없으면 거짓이다.
    pub fn put_back(&self, draft: &mut Draft, was: &Document, section: usize) -> bool {
        let old = was.sections.get(section).cloned();
        match (self, old, draft.document.sections.get_mut(self.section())) {
            (SettingKey::Sections, ..) => return false,
            (SettingKey::Information, ..) => draft.document.information = was.information.clone(),
            (SettingKey::Document, ..) => draft.document.setup = was.setup.clone(),
            (SettingKey::Page(_), Some(old), Some(now)) => Arc::make_mut(now).page = old.page,
            (SettingKey::Section(at), Some(old), Some(_)) => {
                // 번호는 그 문서의 표에서의 것이다. 그때만 있던 개요 번호와 테두리는 지금 표에 더한다. 그 안의 번호(번호의 글자 모양, 테두리의 그림)와 바탕쪽은 그대로 옮긴다: 고치는 명령이 없어 처음 연 때의 것이고, 그것은 갈라진 두 표에서도 같은 번호다. 고치는 명령을 두면 여기서도 옮겨야 한다.
                let (mut setup, theirs) = (old.setup, &was.styles);
                let outline = draft.with_styles(|styles| {
                    let borders = &mut setup.borders;
                    for own in [&mut borders.every, &mut borders.even, &mut borders.odd]
                        .into_iter()
                        .flatten()
                    {
                        let fill = own.border_fill.take();
                        let fill = fill.and_then(|id| place(&mut styles.border_fills, &theirs.border_fills, id.0));
                        own.border_fill = fill.map(BorderFillId);
                    }
                    let own = old
                        .outline
                        .and_then(|id| place(&mut styles.numberings, &theirs.numberings, id.0));
                    own.map(NumberingId)
                });
                if let Some(now) = draft.document.sections.get_mut(*at) {
                    let now = Arc::make_mut(now);
                    (now.setup, now.outline) = (setup, outline);
                }
                if masters(&draft.document, self.section()) != masters(was, section) {
                    draft.set_masters(&ParagraphPath::body(self.section(), 0), &old);
                }
            }
            (SettingKey::Columns(at), Some(old), Some(_)) => draft.set_lead_columns(&ParagraphPath::body(*at, 0), &old),
            (SettingKey::Style(name), ..) => {
                let Some(place) = was.styles.named.iter().position(|own| own.name == *name) else {
                    return false;
                };
                let own = was.styles.named[place].clone();
                let next = was.styles.named.get(own.next.0 as usize).map(|own| own.name.clone());
                let renamed = renamed(was, &draft.document);
                let is_renamed = |place: usize| renamed.iter().any(|(at, _)| *at == place);
                // 다음 스타일의 이름을 바꿨으면 이름은 없어도 그 자리에 있다.
                let kept_next = is_renamed(own.next.0 as usize).then_some(own.next.0 as usize);
                draft.with_styles(|styles| {
                    // 이름을 바꿨으면 그 이름부터 되돌린다. 새로 더하면 그 스타일을 쓰던 문단은 바꾼 이름에 남는다.
                    if is_renamed(place) {
                        styles.named[place].name.clone_from(&own.name);
                    }
                    // 스타일의 모양은 문단의 것과 같은 표에 있다. 그 모양을 입힌 문단처럼 옮긴다. 없는 스타일을 주어 다른 스타일까지 끌어오지 않게 한다.
                    let mut like = Paragraph::new(own.para_shape, StyleId(u32::MAX), own.char_shape);
                    transplant([(&*was.styles, &mut like)], styles);
                    let known = styles.named.iter().position(|own| own.name == *name);
                    let at = known.unwrap_or(styles.named.len());
                    let next = styles
                        .named
                        .iter()
                        .position(|own| Some(&own.name) == next.as_ref())
                        .or(kept_next)
                        .unwrap_or(at);
                    let new = NamedStyle {
                        para_shape: like.para_shape,
                        char_shape: like.shape_at(0),
                        next: StyleId(next as u32),
                        ..own
                    };
                    match styles.named.get_mut(at) {
                        Some(place) => *place = new,
                        None => styles.named.push(new),
                    }
                });
            }
            _ => return false,
        }
        true
    }
}

/// `old`에 있던 것 가운데 `new`에서 달라진 것. 새로 더해진 스타일은 달라진 것이 아니다.
pub(crate) fn settings_changed(old: &Document, new: &Document) -> BTreeSet<SettingKey> {
    let mut every = vec![SettingKey::Information, SettingKey::Document, SettingKey::Sections];
    // 구역의 수가 다르면 몇 번째가 어느 것인지 알 수 없다.
    if old.sections.len() == new.sections.len() {
        every.extend((0..old.sections.len()).flat_map(|own| {
            [
                SettingKey::Page(own),
                SettingKey::Section(own),
                SettingKey::Columns(own),
            ]
        }));
    }
    if !Arc::ptr_eq(&old.styles, &new.styles) {
        every.extend(old.styles.named.iter().map(|own| SettingKey::Style(own.name.clone())));
    }
    every.into_iter().filter(|own| !own.is_same(old, new)).collect()
}
