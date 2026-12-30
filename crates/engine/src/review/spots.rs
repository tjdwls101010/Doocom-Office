//! 고친 것들을 사람이 볼 곳으로 묶어 보인다.

use super::{
    Change, Entry, Review, SpotId, Was,
    changes::{self, ShownChange, Touch, Touched, Work},
    every_text, hidden_places, is_split, style_name, unseen,
};
use crate::{
    address::Address,
    differ::hunks,
    format::{char::CharFormat, json, para::ParaFormat},
    formats::ListFormat,
    marked::shape,
    quantities::{changed, lost},
    queries::kind_of,
    settings::SettingKey,
    templates::{Unfilled, unfilled},
};
use doocom_model::{
    document::Document,
    paragraph::{Control, ControlKind, Paragraph, Setting, has_inline},
    position::{ParagraphPath, Position},
    style::{CharShapeId, Heading, ParaShapeId, StyleId, Styles},
};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// 고친 곳들을 사람에게 보일 꼴로
#[derive(Clone, Debug, Serialize)]
pub struct ReviewReport {
    /// 문서에 나오는 차례다. 번호는 1부터고 확인하거나 되돌리면 다시 매긴다.
    pub spots: Vec<Spot>,
    /// 원래 있던 숫자 가운데 달라지거나 없어진 것
    pub figures: Vec<FigureChange>,
    /// 있던 문단의 모양이 하나도 바뀌지 않았는가
    pub looks_kept: bool,
    /// 템플릿을 채웠거나 새로 만든 문서면, 아직 채우지 않은 곳들
    pub unfilled: Option<Unfilled>,
    /// 그 첫 곳이 있는 쪽
    pub unfilled_page: Option<usize>,
}

#[derive(Clone, Debug, Serialize)]
pub struct FigureChange {
    pub at: Address,
    pub before: String,
    /// 없어졌으면 `null`이다.
    pub after: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SpotKind {
    /// 있던 문단의 글을 고쳤다. 모양도 함께 바뀌었을 수 있다.
    Text,
    /// 글은 그대로고 모양만 바꿨다. 같은 변화는 문단이 몇이든 한 곳이다.
    Look,
    Added,
    Removed,
    /// 문단을 나누거나 이었거나, 표의 줄과 칸이 달라졌다.
    Rebuilt,
    Moved,
    /// 용지, 문서 정보, 스타일
    Setting,
    /// 템플릿을 채웠다. 곳이 몇이든 하나이고, 저마다는 `parts`에 있다.
    Filled,
    /// 빈 문서에서 새 문서를 만들었다.
    Begun,
}

/// 템플릿을 채운 곳 하나
#[derive(Clone, Debug, Serialize)]
pub struct FilledPlace {
    pub at: Address,
    pub page: Option<usize>,
    /// 지금 글. 문단을 없앴으면 `null`이다.
    pub text: Option<String>,
}

/// 확인할 곳 하나
#[derive(Clone, Debug, Serialize)]
pub struct Spot {
    /// 수락하거나 되돌릴 때 준다.
    pub ids: Vec<SpotId>,
    pub number: usize,
    pub kind: SpotKind,
    /// 지금 문서에서 보일 곳
    pub at: Address,
    pub page: Option<usize>,
    /// 표의 칸이면 앞 칸이나 머리 칸의 글
    pub label: Option<String>,
    /// 앞의 글과 지금 글. 길면 앞부분만이다. 문단 여럿이면 줄바꿈으로 잇는다.
    pub before: Option<String>,
    pub after: Option<String>,
    /// 무엇이 무엇으로 바뀌었는지, 앞에서부터. 글이 바뀌지 않았거나(모양, 옮김, 나누고 이은 것) 묶어 보이는 것(템플릿, 새 문서)이면 비었다. 많거나 길면 앞의 것만이다.
    pub changes: Vec<ShownChange>,
    /// 토막 모두의 수
    pub change_count: usize,
    /// 토막 모두. 종이 위에 표시할 때 쓰고, 답에는 적지 않는다.
    #[serde(skip)]
    pub(crate) every: Arc<[ShownChange]>,
    /// 토막들이 종이에서 놓인 자리
    #[serde(skip)]
    pub(crate) touched: Arc<[Touched]>,
    /// 새로 놓은 것과 없앤 것의 갈래(`table`, `picture`…). 글이 없는 표나 그림을 넣은 곳은 이것만이 무엇을 했는지 말한다.
    pub added_objects: Vec<&'static str>,
    pub gone_objects: Vec<&'static str>,
    /// 지금 문서에서 새로 쓴 글의 구간들
    pub written: Vec<(Address, Address)>,
    /// 지금 문서에서 글이 빠진 자리들
    pub cut: Vec<Address>,
    /// 바뀐 문단들. 모양만 바뀐 곳은 여럿이고, 많으면 앞의 것만이다. 모두의 수는 `count`다.
    pub paragraphs: Vec<Address>,
    pub count: usize,
    /// 템플릿을 채운 것이면 곳마다. 많으면 앞의 것만이다.
    pub parts: Vec<FilledPlace>,
    /// 바뀐 모양: 명령에 주는 것과 같은 이름과 새 값
    pub look: Option<Look>,
    /// 문단 밖의 것이면 그 이름
    pub setting: Option<&'static str>,
    /// 바뀐 문단 모두. 종이 위에 표시할 때 쓰고, 많을 수 있어 답에는 적지 않는다.
    #[serde(skip)]
    pub(crate) paths: Arc<[ParagraphPath]>,
    /// 이곳만 되돌릴 수 있는가. 구역을 나눈 것은 문단들과 얽혀 있어 되돌리기로만 돌아간다.
    pub can_revert: bool,
}

/// 문단들에서 똑같이 바뀐 모양
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Look {
    pub char: Value,
    pub para: Value,
    /// 새 스타일의 이름. 스타일이 바뀌었을 때만이다.
    pub style: Option<String>,
    /// 글자마다 다르게 바뀌어 `char`에 다 적지 못했다.
    pub mixed: bool,
    /// 글자와 문단의 모양이 아닌 것 가운데 바뀐 것들의 이름: 표나 그림의 속성, 쪽과 단 나누기
    pub object: Vec<&'static str>,
    /// 바뀐 문단이 본문에 몇, 표나 글상자 안에 몇인가
    pub body: usize,
    pub inside: usize,
    /// 글이 있는 나머지 문단 가운데 이 모양이 아닌 것
    pub others_body: usize,
    pub others_inside: usize,
    /// 앞의 값. 묶은 뒤에 채운다. 앞이 다른 문단들도 같은 모양이 되었으면 한 곳이기 때문이다.
    pub was: LookBefore,
}

/// `Look`에 든 것마다 앞의 값. 하나일 때만 있다. 앞에 그 값이 없었으면 `null`이고, 여럿이었으면 이름이 없다.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct LookBefore {
    pub char: Map<String, Value>,
    pub para: Map<String, Value>,
    pub style: Option<String>,
}

impl Look {
    fn is_nothing(&self) -> bool {
        let is_blank = |own: &Value| own.as_object().is_none_or(Map::is_empty);
        is_blank(&self.char) && is_blank(&self.para) && !self.mixed && self.style.is_none() && self.object.is_empty()
    }
}

/// 한 곳의 문단은 이만큼까지만 늘어놓는다. 문서 전체의 글꼴을 바꾸면 수만 개다.
const MOST: usize = 100;
/// 템플릿을 채운 묶음에 적는 곳의 수. 업무보고 템플릿이 180곳쯤이고, 곳마다 눌러서 간다.
const MOST_FILLED: usize = 400;
/// 이보다 긴 글은 잘라 보인다. 잘랐으면 끝이 `…`다.
const LONGEST: usize = 400;
/// 긴 글에서 바뀐 곳의 앞을 이만큼 함께 보인다.
const CONTEXT: usize = 60;

fn whole(own: &[&Paragraph]) -> String {
    let text = own.iter().map(|own| every_text(own).trim().to_owned());
    text.collect::<Vec<_>>().join("\n")
}

/// 긴 글이면 바뀐 곳의 조금 앞부터 보인다. 앞에서부터 자르면 정작 바뀐 말이 보이지 않는다.
fn from_change(before: &str, after: &str) -> (String, String) {
    let is_long = |own: &str| own.chars().nth(LONGEST).is_some();
    let same = before.chars().zip(after.chars()).take_while(|(a, b)| a == b).count();
    let skipped = same.saturating_sub(CONTEXT);
    if skipped == 0 || before.is_empty() || after.is_empty() || !(is_long(before) || is_long(after)) {
        return (shorten(before), shorten(after));
    }
    let rest = |own: &str| format!("…{}", shorten(&own.chars().skip(skipped).collect::<String>()));
    (rest(before), rest(after))
}

fn shorten(text: &str) -> String {
    match text.char_indices().nth(LONGEST) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

/// 두 모양에서 값이 다른 것만, 뒤의 값으로
fn differing(before: &Value, after: &Value) -> Map<String, Value> {
    let (Some(before), Some(after)) = (before.as_object(), after.as_object()) else {
        return Map::new();
    };
    let changed = after.iter().filter(|(name, own)| before.get(*name) != Some(own));
    let mut out: Map<String, Value> = changed.map(|(name, own)| (name.clone(), own.clone())).collect();
    // 없어진 것은 빈 값으로 말한다.
    out.extend(
        before
            .keys()
            .filter(|name| !after.contains_key(*name))
            .map(|name| (name.clone(), Value::Null)),
    );
    out
}

/// 모양을 풀어 적는 일은 비싸고 같은 짝이 수천 번 나온다.
#[derive(Default)]
struct Described {
    chars: HashMap<(usize, CharShapeId), Value>,
    paras: HashMap<(usize, ParaShapeId), Value>,
    /// 같은 두 모양의 짝이면 답도 같다.
    looks: HashMap<ShapePair, Arc<Look>>,
}

/// 앞의 표, 두 문단의 (문단 모양, 스타일)과, 글자 모양의 짝들
type ShapePair = (usize, [(ParaShapeId, StyleId); 2], Vec<(CharShapeId, CharShapeId)>);

impl Described {
    fn char(&mut self, styles: &Arc<Styles>, id: CharShapeId) -> &Value {
        let own = self.chars.entry((Arc::as_ptr(styles) as usize, id));
        own.or_insert_with(|| json(&CharFormat::of(&shape(styles, id), styles)))
    }

    fn para(&mut self, styles: &Arc<Styles>, id: ParaShapeId) -> &Value {
        let own = self.paras.entry((Arc::as_ptr(styles) as usize, id));
        own.or_insert_with(|| {
            let mut out = json(&ParaFormat::of(
                &styles.para_shape(id).cloned().unwrap_or_default(),
                styles,
            ));
            out["list"] = json!(ListFormat::of(id, styles));
            out
        })
    }

    /// 글이 같은 두 문단에서 달라진 모양. 글자마다 다르게 바뀌었으면 모두에서 같게 바뀐 것만이다.
    fn difference(&mut self, was: &Was, own: &Paragraph, styles: &Arc<Styles>) -> Arc<Look> {
        let mut pairs: Vec<(CharShapeId, CharShapeId)> = vec![];
        for (range, id) in was.own.shapes_in(was.own.text_start()..was.own.len()) {
            pairs.extend(own.shapes_in(range).map(|(_, new)| (id, new)));
        }
        if pairs.is_empty() {
            pairs.push((was.own.shape_at(was.own.len()), own.shape_at(own.len())));
        }
        pairs.sort_unstable_by_key(|(a, b)| (a.0, b.0));
        pairs.dedup();
        let shapes = [(was.own.para_shape, was.own.style), (own.para_shape, own.style)];
        let key: ShapePair = (Arc::as_ptr(&was.styles) as usize, shapes, pairs.clone());
        // 표나 그림이 놓였으면 그 속성까지 보아야 한다.
        let is_plain = own.controls().next().is_none() && was.own.breaks == own.breaks;
        if let Some(known) = self.looks.get(&key).filter(|_| is_plain) {
            return known.clone();
        }
        let para = differing(
            &self.para(&was.styles, was.own.para_shape).clone(),
            self.para(styles, own.para_shape),
        );
        let mut all: Option<Map<String, Value>> = None;
        let mut mixed = false;
        for (a, b) in pairs {
            let new = differing(&self.char(&was.styles, a).clone(), self.char(styles, b));
            let known = all.as_ref().filter(|own| !own.is_empty());
            mixed |= !new.is_empty() && known.is_some_and(|own| *own != new);
            all = Some(match all {
                None => new,
                // 이미 그 모양이던 글자는 바뀌지 않았을 뿐이다.
                Some(all) if new.is_empty() => all,
                Some(all) if all.is_empty() => new,
                Some(all) => all
                    .into_iter()
                    .filter(|(name, own)| new.get(name) == Some(own))
                    .collect(),
            });
        }
        let style = style_name(own, styles);
        let objects = was
            .own
            .controls()
            .zip(own.controls())
            .flat_map(|((_, a), (_, b))| a.changed_settings(b));
        let mut object: Vec<_> = objects.collect();
        // 번호 목록의 내용은 문단 모양의 밖에 있다. 1.을 가.로 바꾸거나 시작 번호를 바꾼 것은 눈에 띈다.
        let numbering = |id: ParaShapeId, styles: &Styles| match styles.para_shape(id)?.heading {
            // 아래 수준의 것은 이 문단의 번호에 나오지 않는다.
            Heading::Number { numbering, level } => {
                let own = styles.numberings.get(numbering.0)?;
                Some((
                    own.start,
                    own.levels
                        .iter()
                        .take(usize::from(level) + 1)
                        .cloned()
                        .collect::<Vec<_>>(),
                ))
            }
            _ => None,
        };
        let lists = numbering(was.own.para_shape, &was.styles).zip(numbering(own.para_shape, styles));
        object.extend(lists.is_some_and(|(old, new)| old != new).then_some("번호 모양"));
        // 문단의 모양이 아니라 어디서 시작하는가다. 눈에 띄는 변화인데 글자와 문단의 모양에는 없다.
        let (old, new) = (&was.own.breaks, &own.breaks);
        let columns = |own: &Paragraph| -> Vec<Option<Setting>> {
            let all = own.controls().filter(|(_, own)| own.kind == ControlKind::Columns);
            all.map(|(_, own)| own.setting.clone()).collect()
        };
        let starts = [
            ("쪽 나누기", old.page != new.page),
            ("단 나누기", old.column != new.column),
            ("구역 나누기", old.section != new.section),
            (
                "단의 설정",
                old.columns != new.columns || columns(&was.own) != columns(own),
            ),
        ];
        object.extend(starts.into_iter().filter(|(_, differs)| *differs).map(|(name, _)| name));
        object.sort_unstable();
        object.dedup();
        let look = Arc::new(Look {
            char: Value::Object(all.unwrap_or_default()),
            para: Value::Object(para),
            mixed,
            style: style.filter(|own| style_name(&was.own, &was.styles).as_ref() != Some(own)),
            object,
            body: 0,
            inside: 0,
            others_body: 0,
            others_inside: 0,
            was: LookBefore::default(),
        });
        if is_plain {
            self.looks.insert(key, look.clone());
        }
        look
    }
}

impl Described {
    /// 이 묶음의 문단들이 앞에 가졌던 값. 바뀐 것마다 모으고, 하나일 때만 말한다.
    fn before(
        &mut self,
        look: &Look,
        entries: &[(ParagraphPath, Entry)],
        now: &Document,
        review: &Review,
    ) -> LookBefore {
        // 모양의 번호가 같으면 값도 같다. 문단이 만 개여도 번호는 몇 개다.
        let mut chars: HashSet<(usize, CharShapeId, CharShapeId)> = HashSet::new();
        let mut paras: HashSet<(usize, ParaShapeId)> = HashSet::new();
        let mut names: HashSet<Option<String>> = HashSet::new();
        let mut tables: HashMap<usize, &Arc<Styles>> = HashMap::new();
        for (path, entry) in entries {
            let (Change::Edited { was, .. }, Some(own)) = (&entry.change, now.paragraph(path)) else {
                continue;
            };
            let table = Arc::as_ptr(&was.styles) as usize;
            tables.insert(table, &was.styles);
            paras.insert((table, was.own.para_shape));
            if look.style.is_some() {
                names.insert(style_name(&was.own, &was.styles));
            }
            let mut put = |old, new| _ = chars.insert((table, old, new));
            // 문단의 앞에 있는 용지와 단의 설정은 보이지 않는 글자이고, 글과 모양이 다르다. 사람이 바꾼 것은 글의 모양이다.
            let Compared { before, after, .. } = Compared::of(review, entry, was, own);
            let start = before.text_start();
            if before.len() == after.len() && start < before.len() {
                for (range, old) in before.shapes_in(start..before.len()) {
                    after.shapes_in(range).for_each(|(_, new)| put(old, new));
                }
            } else {
                put(before.shape_at(before.len()), after.shape_at(after.len()));
            }
        }
        let wanted = |own: &Value| own.as_object().cloned().unwrap_or_default();
        let gather = |wanted: Map<String, Value>, olds: &[Value]| -> Map<String, Value> {
            let one = |(name, new): (String, Value)| {
                // 이미 그 값이던 글자는 바뀌지 않았다.
                let mut all = olds.iter().map(|own| own.get(&name).cloned().unwrap_or(Value::Null));
                let first = all.find(|own| *own != new)?;
                all.all(|own| own == first || own == new).then_some((name, first))
            };
            wanted.into_iter().filter_map(one).collect()
        };
        let chars: Vec<Value> = chars
            .into_iter()
            .map(|(table, old, _)| self.char(tables[&table], old).clone())
            .collect();
        let paras: Vec<Value> = paras
            .into_iter()
            .map(|(table, old)| self.para(tables[&table], old).clone())
            .collect();
        let mut names = names.into_iter();
        LookBefore {
            char: gather(wanted(&look.char), &chars),
            para: gather(wanted(&look.para), &paras),
            style: names.next().filter(|_| names.next().is_none()).flatten(),
        }
    }
}

/// 문단마다의 차례와, 글이 있는 문단들
#[derive(Default)]
struct Order {
    at: HashMap<ParagraphPath, usize>,
    /// 차례마다, 그 앞까지 글이 있는 문단의 수
    written: Vec<usize>,
}

impl Order {
    fn of(document: &Document) -> Order {
        let mut own = Order::default();
        let mut count = 0;
        for (nth, (path, paragraph)) in document.every_paragraph().enumerate() {
            own.at.insert(path, nth);
            own.written.push(count);
            count += usize::from(!paragraph.plain_text().trim().is_empty());
        }
        own
    }

    /// `one` 바로 뒤가 `other`인가. 사이에 빈 문단만 있어도 그렇다.
    fn is_beside(&self, one: &ParagraphPath, other: &ParagraphPath) -> bool {
        let (Some(one), Some(other)) = (self.at.get(one), self.at.get(other)) else {
            return false;
        };
        one < other && self.written[*other] - self.written[one + 1] == 0
    }
}

/// 지금 문서에서 한 묶음으로 보이고 함께 되돌아가는 것들
struct Group {
    kind: SpotKind,
    /// 길은 지금 문서의 것이다.
    entries: Vec<(ParagraphPath, Entry)>,
    look: Option<Arc<Look>>,
}

impl Review {
    /// 있는 곳들을 묶는다. 문서에 나오는 차례다.
    fn groups(&self, now: &Document, confirmed: &HashSet<SpotId>, described: &mut Described) -> Vec<Group> {
        let mut placed = self.placed(now);
        placed.retain(|(_, own)| !confirmed.contains(&own.id));
        placed.sort_by(|(a, one), (b, other)| (a, one.order()).cmp(&(b, other.order())));
        let mut out: Vec<Group> = vec![];
        let mut looks: HashMap<*const Look, usize> = HashMap::new();
        let mut filled: Option<usize> = None;
        let order = if self.compares {
            Order::of(now)
        } else {
            Order::default()
        };
        let mut last_seen: Option<ParagraphPath> = None;
        for (path, entry) in placed {
            let own = now.paragraph(&path);
            let (kind, look) = match &entry.change {
                Change::Added { .. } => (SpotKind::Added, None),
                Change::Removed { .. } => (SpotKind::Removed, None),
                Change::Moved { .. } => (SpotKind::Moved, None),
                Change::Edited { whole: true, .. } => (SpotKind::Rebuilt, None),
                Change::Edited { was, .. } => match own.map(|own| Compared::of(self, &entry, was, own)) {
                    Some(own) if own.before.units() == own.after.units() => {
                        let was = Was {
                            own: Arc::new(own.before),
                            styles: was.styles.clone(),
                        };
                        (
                            SpotKind::Look,
                            Some(described.difference(&was, &own.after, &now.styles)),
                        )
                    }
                    _ => (SpotKind::Text, None),
                },
            };
            // 문단 끝의 모양처럼 화면에 보이지 않는 것만 바뀌었다.
            if look.as_ref().is_some_and(|own| own.is_nothing()) {
                last_seen = Some(path);
                continue;
            }
            // 있던 제목의 색을 바꾼 것은 채운 것이 아니다. 일정표의 막대처럼 보기 표의 모양을 바꾼 것은 채운 것이다.
            let has_table = || own.is_some_and(|own| own.controls().any(|(_, own)| own.kind == ControlKind::Table));
            if self.fills.contains(&entry.id) && (kind != SpotKind::Look || has_table()) {
                let at = *filled.get_or_insert_with(|| {
                    out.push(Group {
                        kind: SpotKind::Filled,
                        entries: vec![],
                        look: None,
                    });
                    out.len() - 1
                });
                out[at].entries.push((path, entry));
                continue;
            }
            let joins = out.last().is_some_and(|last| last.takes(kind, &path, &entry, now));
            let path_now = path.clone();
            // 같은 모양으로 바뀐 문단은 떨어져 있어도 한 곳이다. 한 부탁의 일이기 때문이다. 견준 것에서는 저마다 한 일이라, 사이에 바뀌지 않은 글이 있으면 따로 센다.
            let is_apart = self.compares && !last_seen.as_ref().is_some_and(|last| order.is_beside(last, &path));
            let same = look.as_ref().filter(|_| !is_apart).and_then(|look| {
                if self.compares {
                    let last = out.len().checked_sub(1)?;
                    return (out[last].look.as_ref() == Some(look)).then_some(last);
                }
                let known = looks.get(&Arc::as_ptr(look)).copied();
                let at = known.or_else(|| out.iter().position(|own| own.look.as_ref() == Some(look)))?;
                looks.insert(Arc::as_ptr(look), at);
                Some(at)
            });
            match (joins, same) {
                (_, Some(at)) => out[at].entries.push((path, entry)),
                (true, None) => {
                    let Some(last) = out.last_mut() else { continue };
                    if last.kind != kind {
                        last.kind = SpotKind::Rebuilt;
                    }
                    last.entries.push((path, entry));
                }
                _ => out.push(Group {
                    kind,
                    entries: vec![(path, entry)],
                    look,
                }),
            }
            last_seen = Some(path_now);
        }
        out
    }
}

impl Group {
    /// 바로 뒤의 것이 이 묶음에 드는가: 이어서 더한 문단, 이어서 옮긴 문단, 한 문단을 나눈 것, 두 문단을 이은 것
    fn takes(&self, kind: SpotKind, path: &ParagraphPath, entry: &Entry, now: &Document) -> bool {
        let Some((last, before)) = self.entries.last() else {
            return false;
        };
        let follows = *path == last.with_index(last.index() + 1);
        let first = match &self.entries[0].1.change {
            Change::Edited { was, whole: false, .. } => Some((&self.entries[0].0, was)),
            _ => None,
        };
        match (self.kind, kind) {
            (SpotKind::Added, SpotKind::Added) => follows,
            // 다른 데서 따로 옮겨 와 나란히 놓인 것은 저마다의 자리로 돌아간다.
            (SpotKind::Moved, SpotKind::Moved) => match (&before.change, &entry.change) {
                (
                    Change::Moved {
                        batch: a, nth: before, ..
                    },
                    Change::Moved { batch: b, nth, .. },
                ) => a == b && *nth == before + 1,
                _ => false,
            },
            // 나눈 것: 앞 조각은 옛 글의 앞이고, 새 문단은 옛 글의 뒤로 끝난다.
            (SpotKind::Text | SpotKind::Rebuilt, SpotKind::Added) if follows => {
                first.is_some_and(|(at, was)| is_split(&was.own, now.paragraph(at), now.paragraph(path)))
            }
            // 이은 것: 지금 글이 옛 문단의 글로 시작하고 없앤 문단의 글로 끝난다.
            (SpotKind::Text, SpotKind::Removed) => {
                let Change::Removed { was: gone, .. } = &entry.change else {
                    return false;
                };
                // 없앤 문단에 있던 짝의 반쪽을 넘겨받았으면, 하나만 되돌릴 때 짝의 앞뒤가 뒤집힌다.
                let lent_half = match &before.change {
                    Change::Edited { borrowed, .. } => {
                        let halves = gone
                            .iter()
                            .flat_map(|own| unseen(&own.own))
                            .filter(|own| own.pair.is_some());
                        halves
                            .into_iter()
                            .any(|own| borrowed.iter().any(|other| Arc::ptr_eq(own, other)))
                    }
                    _ => false,
                };
                if lent_half {
                    return true;
                }
                let is_next = *path == *last || follows;
                is_next
                    && matches!(before.change, Change::Edited { .. })
                    && first.zip(gone.last()).is_some_and(|((at, was), gone)| {
                        let joined = now.paragraph(at).map_or(&[][..], |own| own.units());
                        joined.starts_with(was.own.units())
                            && !gone.own.is_empty()
                            && joined.ends_with(gone.own.units())
                    })
            }
            _ => false,
        }
    }
}

impl Review {
    pub(crate) fn report(
        &self,
        now: &Document,
        confirmed: &HashSet<SpotId>,
        page: impl Fn(&ParagraphPath, usize) -> Option<usize>,
    ) -> ReviewReport {
        let mut described = Described::default();
        let groups = self.groups(now, confirmed, &mut described);
        let told = changes::told(self, now, &works(&groups), groups.len());
        let (groups, told) = gathered(groups, told);
        let mut told = told.into_iter();
        let mut spots = vec![];
        let mut figures: Vec<FigureChange> = vec![];
        // 고친 곳들의 앞의 글과 지금 글을 모두 이은 것
        let mut texts = (String::new(), String::new());
        for mut group in groups {
            let paths: Vec<ParagraphPath> = group.entries.iter().map(|(path, _)| path.clone()).collect();
            let mut look = group.look.take().map(|own| Look::clone(&own));
            if let Some(look) = &mut look {
                count_others(now, &paths, look, &mut described, self.compares);
                look.was = described.before(look, &group.entries, now, self);
            }
            let mut before: Vec<&Paragraph> = vec![];
            let mut after: Vec<&Paragraph> = vec![];
            let changes::Told {
                changes: every,
                touched,
                ..
            } = told.next().unwrap_or_default();
            let at = |path: &ParagraphPath, offset: usize| {
                Address::at(
                    now,
                    &Position {
                        path: path.clone(),
                        offset,
                    },
                )
            };
            let (mut written, mut cut) = (vec![], vec![]);
            for own in touched.iter().filter(|own| !own.is_inner) {
                match &own.what {
                    Touch::Written(range) => written.push((at(&own.path, range.start), at(&own.path, range.end))),
                    Touch::Word(_) => {}
                    Touch::Cut(offset) => cut.push(at(&own.path, *offset)),
                    Touch::Gone { above } => {
                        let own_length = |own: &Arc<Paragraph>| if *above { own.text_start() } else { own.len() };
                        cut.push(at(&own.path, now.paragraph(&own.path).map_or(0, own_length)));
                    }
                }
            }
            for (path, entry) in &group.entries {
                let own = now.paragraph(path);
                match &entry.change {
                    Change::Edited { was, .. } => {
                        before.push(&was.own);
                        after.extend(own.map(|own| &**own));
                    }
                    Change::Added { .. } => after.extend(own.map(|own| &**own)),
                    Change::Removed { was, .. } => before.extend(was.iter().map(|own| &*own.own)),
                    Change::Moved { .. } => after.extend(own.map(|own| &**own)),
                }
            }
            let first = &paths[0];
            // 보기로 넣은 숫자가 바뀐 것은 문서의 숫자가 바뀐 것이 아니다.
            if !matches!(group.kind, SpotKind::Look | SpotKind::Moved | SpotKind::Filled) {
                // 틀이 바뀐 문단이나 없앤 문단은 안의 글까지, 글만 고친 문단은 제 글만 본다. 안의 글은 거기서 따로 센다. 사람이 고친 칸의 숫자가 AI의 것으로 보이면 안 된다.
                let mut told = (String::new(), String::new());
                for (path, entry) in &group.entries {
                    let own = now.paragraph(path);
                    let mut put = |was: String, own: String| {
                        told.0 += &(was + "\n");
                        told.1 += &(own + "\n");
                    };
                    match &entry.change {
                        Change::Edited { was, whole: false, .. } => {
                            put(was.own.plain_text(), own.map_or(String::new(), |own| own.plain_text()))
                        }
                        Change::Edited { was, .. } => {
                            put(every_text(&was.own), own.map_or(String::new(), |own| every_text(own)))
                        }
                        Change::Added { .. } => put(String::new(), own.map_or(String::new(), |own| every_text(own))),
                        Change::Removed { was, .. } => {
                            was.iter().for_each(|own| put(every_text(&own.own), String::new()))
                        }
                        Change::Moved { .. } => {}
                    }
                }
                let at = Address::of(now, first);
                figures.extend(
                    changed(&told.0, &told.1)
                        .into_iter()
                        .map(|(before, after)| FigureChange {
                            at: at.clone(),
                            before,
                            after,
                        }),
                );
                texts.0 += &told.0;
                texts.1 += &told.1;
            }
            let rebuilt = matches!(
                &group.entries[..],
                [(
                    _,
                    Entry {
                        change: Change::Edited { whole: true, .. },
                        ..
                    }
                )]
            );
            let (shown_before, shown_after) = match (rebuilt, before.first(), after.first()) {
                // 표의 틀이 바뀌었으면 글이 길다. 없어진 글과 새 글만 보인다.
                (true, Some(old), Some(new)) => only_changed(old, new),
                _ => from_change(&whole(&before), &whole(&after)),
            };
            let is_look = group.kind == SpotKind::Look;
            let is_filled = group.kind == SpotKind::Filled;
            let part = |(path, entry): &(ParagraphPath, Entry)| {
                let own = now.paragraph(path)?;
                let is_gone = matches!(entry.change, Change::Removed { .. });
                Some(FilledPlace {
                    at: Address::of(now, path),
                    page: page(path, own.text_start()),
                    text: (!is_gone).then(|| shorten(every_text(own).trim())),
                })
            };
            let parts = group
                .entries
                .iter()
                .take(if is_filled { MOST_FILLED } else { 0 })
                .filter_map(part);
            let parts = parts.collect();
            let (added_objects, gone_objects) = placed(&before, &after);
            let start = now.paragraph(first).map_or(0, |own| own.text_start());
            spots.push(Spot {
                ids: group.entries.iter().map(|(_, own)| own.id).collect(),
                number: spots.len() + 1,
                kind: group.kind,
                at: Address::of(now, first),
                page: page(first, start),
                label: label(now, first),
                before: (!before.is_empty() && !is_look && !is_filled).then_some(shown_before),
                after: (!after.is_empty()).then_some(shown_after),
                changes: if is_filled { vec![] } else { changes::first_ones(&every) },
                change_count: if is_filled { 0 } else { every.len() },
                every: every.into(),
                touched: touched.into(),
                added_objects,
                gone_objects,
                written: if is_look { vec![] } else { written },
                cut,
                paragraphs: paths.iter().take(MOST).map(|own| Address::of(now, own)).collect(),
                count: paths.len(),
                parts,
                paths: paths.into(),
                look,
                setting: None,
                can_revert: true,
            });
        }
        for own in self
            .live_settings(now)
            .iter()
            .filter(|own| !confirmed.contains(&own.id))
        {
            let at = ParagraphPath::body(own.key.section(), 0);
            spots.push(Spot {
                ids: vec![own.id],
                number: spots.len() + 1,
                kind: SpotKind::Setting,
                page: page(&at, 0),
                at: Address::of(now, &at),
                label: match &own.key {
                    SettingKey::Style(name) => Some(name.clone()),
                    _ => None,
                },
                can_revert: own.key != SettingKey::Sections,
                before: None,
                after: None,
                changes: vec![],
                change_count: 0,
                every: Arc::from([]),
                touched: Arc::from([]),
                added_objects: vec![],
                gone_objects: vec![],
                written: vec![],
                cut: vec![],
                paragraphs: vec![],
                paths: Arc::from([]),
                parts: vec![],
                count: 0,
                look: None,
                setting: Some(own.key.name()),
            });
        }
        if let Some(own) = self.begun.as_ref().filter(|own| !confirmed.contains(&own.id)) {
            let first = ParagraphPath::body(0, 0);
            // 문서의 첫 글은 대개 제목이다.
            let mut texts = now.every_paragraph().map(|(_, own)| own.plain_text().trim().to_owned());
            let title = texts.find(|own| !own.is_empty()).unwrap_or_default();
            // 만든 것이 먼저이고, 그 뒤에 고친 것들이 온다.
            spots.iter_mut().for_each(|own| own.number += 1);
            let begun = Spot {
                ids: vec![own.id],
                number: 1,
                kind: SpotKind::Begun,
                page: page(&first, 0),
                at: Address::of(now, &first),
                label: None,
                before: None,
                after: Some(shorten(&title)),
                changes: vec![],
                change_count: 0,
                every: Arc::from([]),
                touched: Arc::from([]),
                added_objects: vec![],
                gone_objects: vec![],
                written: vec![],
                cut: vec![],
                paragraphs: vec![],
                parts: vec![],
                count: now.every_paragraph().count(),
                look: None,
                setting: None,
                paths: Arc::from([]),
                can_revert: own.made == *now,
            };
            spots.insert(0, begun);
        }
        // 글을 표로 바꾼 것처럼 다른 곳으로 간 숫자는 없어진 것이 아니다.
        let lost = lost(&texts.0, &texts.1);
        let mut left: HashMap<_, usize> = HashMap::new();
        lost.into_iter().for_each(|own| *left.entry(own).or_default() += 1);
        figures.retain(|own| {
            own.after.is_some()
                || left
                    .get_mut(&own.before)
                    .filter(|count| **count > 0)
                    .is_some_and(|count| {
                        *count -= 1;
                        true
                    })
        });
        let is_new = |own: &Spot| matches!(own.kind, SpotKind::Filled | SpotKind::Begun);
        let unfilled = spots.iter().any(is_new).then(|| unfilled(now)).flatten();
        let first = unfilled.as_ref().and_then(|own| own.places.first()?.resolve(now).ok());
        ReviewReport {
            unfilled_page: first.and_then(|own| page(&own, 0)),
            unfilled,
            looks_kept: !spots
                .iter()
                .any(|own| matches!(own.kind, SpotKind::Look | SpotKind::Setting))
                && self.texts_keep_looks(now, confirmed),
            figures,
            spots,
        }
    }

    /// 글을 고친 문단들이 문단 모양과, 고치지 않은 글자의 모양을 지켰는가
    fn texts_keep_looks(&self, now: &Document, confirmed: &HashSet<SpotId>) -> bool {
        let keeps = |was: &Was, before: &Paragraph, after: &Paragraph| {
            let same_para = before.para_shape == after.para_shape
                && style_name(before, &was.styles) == style_name(after, &now.styles);
            let mut old = 0;
            let mut new = 0;
            let ends = hunks(before.units(), after.units())
                .into_iter()
                .map(|own| (own.old, own.new));
            let last = (before.len()..before.len(), after.len()..after.len());
            same_para
                && ends.chain([last]).all(|(gone, made)| {
                    let same = (old..gone.start)
                        .zip(new..made.start)
                        .all(|(a, b)| before.shape_at(a) == after.shape_at(b));
                    // 새로 쓴 글에는 있던 모양만 있어야 한다.
                    let known = after
                        .shapes_in(made.clone())
                        .all(|(_, id)| before.shapes().iter().any(|own| own.shape == id));
                    (old, new) = (gone.end, made.end);
                    same && known
                })
        };
        self.placed(now)
            .iter()
            .filter(|(_, own)| !confirmed.contains(&own.id) && !self.fills.contains(&own.id))
            .all(|(path, entry)| {
                let (Change::Edited { was, whole, .. }, Some(own)) = (&entry.change, now.paragraph(path)) else {
                    return true;
                };
                let compared = Compared::of(self, entry, was, own);
                // 틀이 바뀐 표는 글이 같은 칸끼리 본다.
                let inside = || {
                    let mut inner = vec![];
                    collect(own, &mut inner);
                    let mut older = vec![];
                    collect(&was.own, &mut older);
                    older
                        .iter()
                        .filter(|own| !own.plain_text().trim().is_empty())
                        .all(|old| {
                            let mut same = inner.iter().filter(|own| own.units() == old.units()).peekable();
                            same.peek().is_none() || same.any(|own| keeps(was, old, own))
                        })
                };
                keeps(was, &compared.before, &compared.after) && (!whole || inside())
            })
    }
}

/// 잇거나 나누며 글까지 고쳤으면, 없앤 문단이나 새 문단을 그 글을 주고받은 곳에 넣는다. 따로 두면 할 말이 없는 곳이 되고, 그것만 되돌리면 같은 글이 두 번 있거나 사라진다. 글자 그대로 잇고 나눈 것은 `takes`가 먼저 묶는다.
fn gathered(mut groups: Vec<Group>, told: Vec<changes::Told>) -> (Vec<Group>, Vec<changes::Told>) {
    for at in 0..told.len() {
        let Some(mut by) = told[at].held_by else { continue };
        while let Some(next) = told[by].held_by {
            by = next;
        }
        let moved = std::mem::take(&mut groups[at].entries);
        let to = &mut groups[by];
        to.entries.extend(moved);
        to.entries.sort_by(|a, b| (&a.0, a.1.order()).cmp(&(&b.0, b.1.order())));
        to.kind = SpotKind::Rebuilt;
    }
    let all = groups.into_iter().zip(told);
    all.filter(|(_, told)| told.held_by.is_none()).unzip()
}

/// 토막을 구할 것들. 모양만 바꾼 것과 옮긴 것은 글이 그대로다.
fn works(groups: &[Group]) -> Vec<Work<'_>> {
    let mut out = vec![];
    for (spot, group) in groups.iter().enumerate() {
        if matches!(group.kind, SpotKind::Look | SpotKind::Moved) {
            continue;
        }
        out.extend(group.entries.iter().map(|(path, entry)| Work {
            spot,
            path,
            entry,
            is_alone: group.kind == SpotKind::Filled,
        }));
    }
    // 묶음은 나오는 차례지만, 템플릿을 채운 묶음은 뒤의 문단까지 품는다.
    out.sort_by(|a, b| (a.path, a.entry.order()).cmp(&(b.path, b.entry.order())));
    out
}

/// 넘겨주고 넘겨받은 설정을 뺀 두 문단
pub(super) struct Compared {
    pub before: Paragraph,
    pub after: Paragraph,
    /// `after`의 글자마다 지금 문단에서의 자리
    pub places: Vec<usize>,
}

impl Compared {
    pub(super) fn of(review: &Review, entry: &Entry, was: &Was, own: &Paragraph) -> Compared {
        let Change::Edited { borrowed, lent, .. } = &entry.change else {
            return Compared {
                before: Paragraph::clone(&was.own),
                after: own.clone(),
                places: (0..own.len()).collect(),
            };
        };
        // 사람이 넘어온 머리말의 글을 고쳤으면 가리키는 곳이 달라졌으므로, AI가 만든 문단에서 자리를 찾는다. 두 문단은 글자마다 짝이 맞는다.
        let hidden = |own: &Paragraph, taken: &[Arc<Control>]| hidden_places(own, &taken.iter().collect::<Vec<_>>());
        let made = review
            .after
            .paragraph(&entry.made)
            .filter(|made| made.len() == own.len());
        let gone = hidden(made.map_or(own, |own| own), borrowed);
        let strip = |own: &Paragraph, gone: &[usize]| {
            let mut out = own.clone();
            gone.iter().rev().for_each(|at| out.remove(*at..at + 1));
            out
        };
        Compared {
            before: strip(&was.own, &hidden(&was.own, lent)),
            after: strip(own, &gone),
            places: (0..own.len())
                .filter(|at| !gone.contains(at))
                .chain([own.len()])
                .collect(),
        }
    }
}

fn collect<'a>(own: &'a Paragraph, out: &mut Vec<&'a Paragraph>) {
    for (_, own) in own.inside(&ParagraphPath::body(0, 0)) {
        out.push(own);
        collect(own, out);
    }
}

/// 표가 든 두 문단에서 한쪽에만 있는 글들
fn only_changed(old: &Paragraph, new: &Paragraph) -> (String, String) {
    let texts = |own: &Paragraph| {
        let mut all = vec![own];
        collect(own, &mut all);
        let own = all.into_iter().map(|own| own.plain_text().trim().to_owned());
        own.filter(|own| !own.is_empty()).collect::<Vec<_>>()
    };
    let (old, new) = (texts(old), texts(new));
    let only = |own: &[String], other: &[String]| {
        let mut left: Vec<&String> = other.iter().collect();
        let own = own
            .iter()
            .filter(|own| match left.iter().position(|other| other == own) {
                Some(at) => {
                    left.remove(at);
                    false
                }
                None => true,
            });
        shorten(&own.cloned().collect::<Vec<_>>().join("\n"))
    };
    (only(&old, &new), only(&new, &old))
}

/// 묶음이 바꾼 모양이 아닌 나머지 문단을 센다. "표 안 349문단은 그대로"라고 말하는 데 쓴다.
///
/// 견준 것이면(`compares`) 나머지는 세지 않는다. 한 번에 시킨 일이 아니라 '나머지'가 뜻이 없고, 곳이 천이면 문서를 천 번 훑는다.
fn count_others(now: &Document, paths: &[ParagraphPath], look: &mut Look, described: &mut Described, compares: bool) {
    look.body = paths.iter().filter(|own| own.is_body()).count();
    look.inside = paths.len() - look.body;
    if compares {
        return;
    }
    let changed: HashSet<&ParagraphPath> = paths.iter().collect();
    let has = |own: &Value, wanted: &Value| {
        wanted.as_object().is_some_and(|wanted| {
            wanted
                .iter()
                .all(|(name, value)| own.get(name).unwrap_or(&Value::Null) == value)
        })
    };
    let mut known: HashMap<(ParaShapeId, CharShapeId), bool> = HashMap::new();
    for (path, own) in now.every_paragraph() {
        if changed.contains(&path) || !own.units().iter().any(|own| !has_inline(*own)) {
            continue;
        }
        let shape = own.shape_at(own.text_start());
        let same = *known.entry((own.para_shape, shape)).or_insert_with(|| {
            has(described.para(&now.styles, own.para_shape), &look.para)
                && has(described.char(&now.styles, shape), &look.char)
        });
        if !same {
            *(if path.is_body() {
                &mut look.others_body
            } else {
                &mut look.others_inside
            }) += 1;
        }
    }
}

/// 앞의 문단들에는 없던 것과, 지금은 없는 것의 갈래
fn placed(before: &[&Paragraph], after: &[&Paragraph]) -> (Vec<&'static str>, Vec<&'static str>) {
    let kinds = |own: &[&Paragraph]| -> Vec<&'static str> {
        let all = own.iter().flat_map(|own| own.controls());
        all.map(|(_, own)| kind_of(own))
            .filter(|own| *own != "unknown")
            .collect()
    };
    let (mut olds, mut news) = (kinds(before), kinds(after));
    news.retain(|own| match olds.iter().position(|old| old == own) {
        Some(at) => {
            olds.remove(at);
            false
        }
        None => true,
    });
    (news, olds)
}

/// 표의 칸을 부르는 말: 같은 줄의 바로 앞 칸, 없으면 같은 열의 맨 위 칸의 글. 길면 이름이 아니다.
fn label(now: &Document, path: &ParagraphPath) -> Option<String> {
    let (owner, list) = path.owner()?;
    let paragraph = now.paragraph(&owner.path)?;
    let (_, control) = paragraph.controls().find(|(at, _)| *at == owner.offset)?;
    let table = control.table.as_deref()?;
    let cell = table.cells.get(list)?;
    let text = |list: usize| -> Option<String> {
        let own = control.lists.get(list)?;
        let text: Vec<String> = own.paragraphs.iter().map(|own| own.plain_text()).collect();
        let text = text.join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
        (!text.is_empty() && text.chars().count() <= 20).then_some(text)
    };
    let fill = |list: usize| table.cells.get(list).and_then(|own| own.border_fill);
    let differs = |own: &usize| fill(*own) != cell.border_fill;
    // 이름을 적은 칸은 채우는 칸과 바탕이나 테두리가 다른 일이 많다. 가까운 것부터 찾고, 없으면 그 줄의 첫 칸이다.
    let beside = || {
        (0..cell.column)
            .rev()
            .filter_map(|column| table.cell_at(cell.row, column))
            .filter(|own| text(*own).is_some())
    };
    let left = beside().find(differs).or_else(|| beside().next_back());
    // 맨 위 줄은 제목 줄이거나 모양이 다를 때만 이름이다. 양식의 맨 위 칸에는 채운 값이 있다.
    let top = (cell.row > 0).then(|| table.cell_at(0, cell.column)).flatten();
    let is_head = |own: &usize| left.is_none() || differs(own) || table.cells.get(*own).is_some_and(|own| own.header);
    let names = [left, top.filter(is_head)]
        .into_iter()
        .flatten()
        .filter(|own| *own != list);
    let mut names: Vec<String> = names.filter_map(text).collect();
    names.dedup();
    (!names.is_empty()).then(|| names.join(" · "))
}
