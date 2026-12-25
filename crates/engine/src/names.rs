//! 스크립트에서 앞 명령이 만든 것에 붙인 이름. `$t1/r2c3/p1`을 명령이 읽는 주소로 바꾼다.
//!
//! 연 시점의 주소가 연 문서를 기준으로 하듯, 이름으로 쓴 주소는 그것을 만든 바로 뒤의 문서를 기준으로 한다. 그래서 그 문서를 이름과 함께 들고 있다가, 이름을 쓰는 명령에게 연 시점의 문서 대신 준다.

use crate::{
    address::{Address, CellRange, ObjectAddress},
    edit::Draft,
    registry::{CommandError, CommandInfo, Context, Lay},
    session::{apply, changed},
};
use doocom_model::{
    document::Document,
    paragraph::ControlKind,
    position::{ParagraphPath, Position},
    step::{Moved, Side, Step, map_object_through, map_through},
};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashSet},
    ops::Range,
    sync::Arc,
};

/// 이름의 앞에 붙여 주소 대신 쓰는 글자
const MARK: char = '$';

/// 명령들을 차례로 적용하면서 이름을 기억한다.
pub struct Naming<'a> {
    original: &'a Document,
    /// 명령마다 만든 걸음의 범위
    done: Vec<Range<usize>>,
    made: Vec<Made>,
    pub merged_cells: Vec<MergedCell>,
}

/// 합친 칸에 가려진 자리로 부른 칸. 부른 이가 다른 칸이라고 여겼을 수 있어 어느 칸을 썼는지 알린다.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MergedCell {
    /// 몇 번째(1부터) 명령인가
    pub op: usize,
    /// 스크립트에 적힌 주소나 칸의 범위
    pub given: String,
    /// 실제로 쓴 것
    pub used: String,
}

/// 이름이 붙은 것 하나
struct Made {
    name: String,
    /// 몇 번째(0부터) 명령이 만들었나
    index: usize,
    things: Things,
    /// 만든 바로 뒤의 문서와, 그때까지의 걸음 수
    document: Document,
    steps: usize,
}

enum Things {
    /// 표, 그림, 각주 하나
    Object(ObjectAddress),
    /// 글을 넣은 문단들. 넣은 글의 첫 줄이 든 문단부터다.
    Paragraphs(Vec<Address>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Paragraph,
    Object,
}

/// `$t1/r2c3/p1`을 이름과 나머지로 나눈 것
struct Reference<'a> {
    made: usize,
    rest: &'a str,
}

impl<'a> Naming<'a> {
    pub fn new(original: &'a Document) -> Self {
        Naming {
            original,
            done: vec![],
            made: vec![],
            merged_cells: vec![],
        }
    }

    /// 명령 하나를 적용하고, 이름이 있으면 만든 것에 붙인다.
    pub fn apply(
        &mut self,
        command: &'static CommandInfo,
        draft: &mut Draft,
        caret: &Position,
        lay: Lay<'_>,
        name: Option<String>,
        mut with: Value,
    ) -> Result<Position, CommandError> {
        if let Some(name) = &name {
            self.check_new(name)?;
        }
        let start = draft.steps.len();
        let before = name.is_some().then(|| draft.document.clone());
        let fields = address_fields(command, &with);
        let base = self.latest(&fields, &with)?;
        let merged = self.covered(&fields, &with);
        let removes = with["remove"] == true;
        let caret = match base {
            None => apply(command, draft, (self.original, &self.done, caret), Some(lay), with)?,
            Some(base) => {
                let written = self.write_addresses(base, &fields, draft, caret, &mut with)?;
                let base = &self.made[base];
                let mut since = Draft {
                    document: std::mem::take(&mut draft.document),
                    steps: draft.steps.split_off(base.steps),
                    said: vec![],
                };
                let done = self.done_since(base.steps);
                let caret = apply(command, &mut since, (&base.document, &done, caret), Some(lay), with);
                draft.document = since.document;
                draft.steps.extend(since.steps);
                draft.said.extend(since.said);
                caret.map_err(|error| as_written(error, &written))?
            }
        };
        if let (Some(name), Some(before)) = (name, before) {
            let things = made_by(command, &before, draft, start, (&caret, removes)).ok_or_else(|| {
                CommandError::Refused(format!(
                    "주소로 가리킬 만든 것이 없어 이름 `{name}`을 붙이지 못한다. `as`는 글, 표, 그림, 도형, 각주, 머리말, 표의 줄과 칸을 넣는 명령과 칸, 쪽, 단, 구역을 나누는 명령에 쓴다"
                ))
            })?;
            self.made.push(Made {
                name,
                index: self.done.len(),
                things,
                document: draft.document.clone(),
                steps: draft.steps.len(),
            });
        }
        self.done.push(start..draft.steps.len());
        self.merged_cells.extend(merged);
        Ok(caret)
    }

    /// 인자의 주소와 칸의 범위 가운데 합친 칸에 가려진 자리를 부른 것. 틀린 주소는 명령이 까닭을 말한다.
    fn covered(&self, fields: &[(String, Kind)], with: &Value) -> Vec<MergedCell> {
        let mut out = vec![];
        let mut tell = |given: &str, used: String| {
            out.push(MergedCell {
                op: self.done.len() + 1,
                given: given.to_owned(),
                used,
            });
        };
        for (field, kind) in fields {
            let Some(given) = with.pointer(field).and_then(Value::as_str) else {
                continue;
            };
            // 이름에서 시작한 주소는 이름에서 시작한 것으로 답해야 그대로 다시 쓸 수 있다.
            let (document, address, name) = match given.starts_with(MARK) {
                false => (self.original, Ok(given.to_owned()), None),
                true => {
                    let Ok(own) = self.parse(given) else { continue };
                    let made = &self.made[own.made];
                    let name = match &made.things {
                        Things::Object(object) => Some((object.to_string(), format!("{MARK}{}", made.name))),
                        Things::Paragraphs(_) => None,
                    };
                    (&made.document, made.address(own.rest, *kind), name)
                }
            };
            let Ok(address) = address else { continue };
            let place = address.split('@').next().unwrap_or(&address);
            let used = match kind {
                Kind::Paragraph => place.parse::<Address>().ok().and_then(|own| {
                    let path = own.resolve(document).ok()?;
                    Some(Address::of(document, &path).to_string())
                }),
                Kind::Object => ObjectAddress::try_from(place.to_owned()).ok().and_then(|own| {
                    let at = own.resolve(document).ok()?;
                    if let Some((given, used)) = widened(document, &at, &with["cells"]) {
                        tell(&given, used);
                    }
                    Some(ObjectAddress::of(document, &at)?.to_string())
                }),
            };
            if let Some(used) = used.filter(|used| used != place) {
                let rest = name.and_then(|(object, name)| Some(name + used.strip_prefix(&object)?));
                tell(given.split('@').next().unwrap_or(given), rest.unwrap_or(used));
            }
        }
        out
    }

    /// 이름마다 만든 것의 지금 주소. 문단이 여럿이면 첫 문단이고, 그 뒤에 지워졌으면 `None`이다.
    pub fn addresses(&self, draft: &Draft) -> BTreeMap<String, Option<String>> {
        let now = |made: &Made| {
            let later = &draft.steps[made.steps..];
            match &made.things {
                Things::Object(object) => {
                    let at = object.resolve(&made.document).ok()?;
                    let Moved::To(at) = map_object_through(later, &at) else {
                        return None;
                    };
                    Some(ObjectAddress::of(&draft.document, &at)?.to_string())
                }
                Things::Paragraphs(own) => {
                    let path = own.first()?.resolve(&made.document).ok()?;
                    let Moved::To(at) = map_through(later, &Position { path, offset: 0 }, Side::Before) else {
                        return None;
                    };
                    Some(Address::of(&draft.document, &at.path).to_string())
                }
            }
        };
        self.made.iter().map(|made| (made.name.clone(), now(made))).collect()
    }

    fn check_new(&self, name: &str) -> Result<(), CommandError> {
        let fits = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
        if name.is_empty() || !name.chars().all(fits) {
            return Err(CommandError::BadParams(format!(
                "이름 `{name}`에 쓸 수 없는 글자가 있다. 글자, 숫자, `_`, `-`만 쓰고 빈칸과 `$`는 뺀다. `$`는 이름을 가리킬 때만 붙인다"
            )));
        }
        match self.made.iter().find(|made| made.name == name) {
            Some(made) => Err(CommandError::Refused(format!(
                "이름 `{name}`은 {}번째 명령이 이미 붙였다. 다른 이름을 쓴다",
                made.index + 1
            ))),
            None => Ok(()),
        }
    }

    /// 인자가 가리키는 이름 가운데 가장 나중에 만든 것. 이름을 쓰지 않았으면 `None`이다.
    fn latest(&self, fields: &[(String, Kind)], with: &Value) -> Result<Option<usize>, CommandError> {
        let mut latest = None;
        for (field, _) in fields {
            let own = with.pointer(field).and_then(Value::as_str);
            if let Some(text) = own.filter(|text| text.starts_with(MARK)) {
                latest = latest.max(Some(self.parse(text)?.made));
            }
        }
        Ok(latest)
    }

    fn parse<'t>(&self, text: &'t str) -> Result<Reference<'t>, CommandError> {
        let own = text.trim_start_matches(MARK);
        let (name, rest) = own.split_at(own.find(['/', '@']).unwrap_or(own.len()));
        let made = self.made.iter().position(|made| made.name == name);
        made.map(|made| Reference { made, rest }).ok_or_else(|| {
            let known: Vec<&str> = self.made.iter().map(|made| &made.name[..]).collect();
            let known = match known.is_empty() {
                true => "앞 명령이 붙인 이름이 하나도 없다. 만드는 명령에 `\"as\": \"이름\"`을 적는다".to_owned(),
                false => format!("앞 명령이 붙인 이름: {}", known.join(", ")),
            };
            bad(text, format!("`{name}`이라는 이름은 없다. {known}"))
        })
    }

    /// 주소를 모두 `base`를 만든 때의 것으로 바꾼다. 바꾼 것과 스크립트에 적힌 것의 짝을 돌려준다.
    fn write_addresses(
        &self,
        base: usize,
        fields: &[(String, Kind)],
        draft: &Draft,
        caret: &Position,
        with: &mut Value,
    ) -> Result<Vec<(String, String)>, CommandError> {
        let mut out = vec![];
        for (field, kind) in fields {
            let Some(text) = with.pointer(field).and_then(Value::as_str).map(str::to_owned) else {
                continue;
            };
            let (from, address) = match text.starts_with(MARK) {
                true => {
                    let own = self.parse(&text)?;
                    let made = &self.made[own.made];
                    let address = made.address(own.rest, *kind).map_err(|reason| bad(&text, reason))?;
                    ((&made.document, made.steps), address)
                }
                false => ((self.original, 0), text.clone()),
            };
            let base = &self.made[base];
            let address = match from.1 == base.steps && text.starts_with(MARK) {
                true => address,
                false => self
                    .moved(from, base, field, *kind, &address, (draft, caret))
                    .map_err(|error| as_written(error, &[(address, text.clone())]))?,
            };
            if let Some(own) = with.pointer_mut(field) {
                *own = Value::from(address.clone());
            }
            out.push((address, text));
        }
        Ok(out)
    }

    /// 다른 때의 주소를 `base`를 만든 때의 것으로 옮긴다.
    ///
    /// 주소를 둘 넘게 받는 명령은 모두 범위(`from`, `to`)와 본보기(`like`)로 받으므로, 글자 자리를 적지 않았을 때의 뜻도 그것을 따른다: 끝이면 문단 끝, 나머지는 문단 처음.
    fn moved(
        &self,
        (from, steps): (&Document, usize),
        base: &Made,
        field: &str,
        kind: Kind,
        address: &str,
        (draft, caret): (&Draft, &Position),
    ) -> Result<String, CommandError> {
        let mut then = Draft {
            document: base.document.clone(),
            steps: draft.steps[steps..base.steps].to_vec(),
            said: vec![],
        };
        let context = Context {
            draft: &mut then,
            original: from,
            done: &self.done_since(steps),
            caret,
            lay: None,
        };
        let wrong = |error: String| CommandError::BadParams(error);
        match kind {
            Kind::Object => {
                let own = ObjectAddress::try_from(address.to_owned()).map_err(wrong)?;
                let at = context.object(&own)?;
                let own = ObjectAddress::of(&base.document, &at);
                own.map(|own| own.to_string())
                    .ok_or_else(|| CommandError::Internal("옮긴 자리에 개체가 없다".into()))
            }
            Kind::Paragraph => {
                let own: Address = address
                    .parse()
                    .map_err(|error: crate::address::AddressError| wrong(error.to_string()))?;
                let at = match field {
                    "/to" => context.resolve(&own, Side::Before, |length| length)?,
                    _ => context.resolve(&own, Side::After, |_| 0)?,
                };
                Ok(Address::at(&base.document, &at).to_string())
            }
        }
    }

    /// 걸음을 `steps`부터 셀 때의 명령마다의 범위. 그 앞의 명령은 빈 범위라 지운 명령으로 꼽히지 않는다.
    fn done_since(&self, steps: usize) -> Vec<Range<usize>> {
        let own = self.done.iter();
        own.map(|range| range.start.saturating_sub(steps)..range.end.saturating_sub(steps))
            .collect()
    }
}

impl Made {
    /// 이름 뒤에 적은 것까지 이은, 만든 때의 주소
    fn address(&self, rest: &str, kind: Kind) -> Result<String, String> {
        let name = &self.name;
        match &self.things {
            Things::Object(object) => {
                let object = object.to_string();
                if kind == Kind::Paragraph && !rest.starts_with('/') {
                    let is_table = object.rsplit('/').next().is_some_and(|last| last.starts_with('t'));
                    let inside = if is_table { "/r1c1/p1" } else { "/p1" };
                    return Err(format!(
                        "여기에는 글의 자리를 적는데 이 이름은 개체 하나를 가리킨다. 그 안의 글은 `${name}{inside}`처럼 가리킨다"
                    ));
                }
                Ok(object + rest)
            }
            Things::Paragraphs(own) => {
                let (index, rest) = match rest.strip_prefix("/p") {
                    None => (1, rest),
                    Some(rest) => {
                        let end = rest.find(['/', '@']).unwrap_or(rest.len());
                        (rest[..end].parse().unwrap_or(0), &rest[end..])
                    }
                };
                if kind == Kind::Object && !rest.starts_with('/') {
                    return Err(format!(
                        "여기에는 표나 그림을 적는데 이 이름은 문단을 가리킨다. 표나 그림을 만든 명령의 이름을 쓰거나, 그 문단에 든 것을 `${name}/p1/t1`처럼 가리킨다"
                    ));
                }
                let count = own.len();
                let own = usize::checked_sub(index, 1).and_then(|index| own.get(index));
                let own = own.ok_or_else(|| {
                    format!("`{name}`은 문단 {count}개다. `${name}/p1`에서 `${name}/p{count}`까지로 가리킨다")
                })?;
                Ok(own.to_string() + rest)
            }
        }
    }
}

/// `cells`가 부른 칸들과 실제로 쓰는 칸들. 부른 범위에서 시작하는 칸뿐이면 없다.
fn widened(document: &Document, table: &Position, cells: &Value) -> Option<(String, String)> {
    let given = CellRange::try_from(cells.as_str()?.to_owned()).ok()?;
    let paragraph = document.paragraph(&table.path)?;
    let (_, control) = paragraph.controls().find(|(at, _)| *at == table.offset)?;
    let own = control.table.as_deref()?;
    let cell = |(row, column): (usize, usize)| own.cell_at(row.try_into().ok()?, column.try_into().ok()?);
    let block = own.block_of(cell(given.first)?, cell(given.last)?)?;
    let is_given = |list: usize| {
        let own = &own.cells[list];
        given.holds(own.row.into(), own.column.into())
    };
    let used = CellRange {
        first: (block.top.into(), block.left.into()),
        last: (usize::from(block.bottom) - 1, usize::from(block.right) - 1),
    };
    (!own.cells_in(block).all(is_given)).then(|| (given.into(), used.into()))
}

/// 인자에 든 주소마다의 자리(JSON Pointer)와, 그것이 개체를 가리키는지. `$이름`은 이 묶음 안의 것이라 빼고 준다.
pub(crate) fn addresses_in(command: &CommandInfo, with: &Value) -> Vec<(String, bool)> {
    let is_plain = |(field, _): &(String, Kind)| {
        let own = with.pointer(field).and_then(Value::as_str);
        own.is_some_and(|own| !own.starts_with(MARK))
    };
    let own = address_fields(command, with).into_iter().filter(is_plain);
    own.map(|(field, kind)| (field, kind == Kind::Object)).collect()
}

/// 주소를 적은 자리들. 글에 든 `$`를 이름으로 잘못 보지 않도록 명령의 스키마에서 찾는다. 안쪽에 든 것과 배열의 것까지다.
fn address_fields(command: &CommandInfo, with: &Value) -> Vec<(String, Kind)> {
    fn walk(root: &Value, schema: &Value, own: &Value, at: &str, out: &mut Vec<(String, Kind)>) {
        let kind = schema["$ref"].as_str().and_then(|own| own.strip_prefix("#/$defs/"));
        match kind {
            Some(kind @ ("Address" | "ObjectAddress")) => {
                let kind = if kind == "Address" {
                    Kind::Paragraph
                } else {
                    Kind::Object
                };
                // 여러 꼴 가운데 하나인 인자는 같은 자리를 두 번 만난다.
                if own.is_string() && !out.iter().any(|(known, _)| known == at) {
                    out.push((at.to_owned(), kind));
                }
                return;
            }
            Some(kind) => return walk(root, &root["$defs"][kind], own, at, out),
            None => {}
        }
        for many in ["anyOf", "oneOf", "allOf"] {
            for schema in schema[many].as_array().into_iter().flatten() {
                walk(root, schema, own, at, out);
            }
        }
        for (name, schema) in schema["properties"].as_object().into_iter().flatten() {
            if let Some(own) = own.get(name) {
                walk(root, schema, own, &format!("{at}/{name}"), out);
            }
        }
        if schema["items"].is_object() {
            for (index, own) in own.as_array().into_iter().flatten().enumerate() {
                walk(root, &schema["items"], own, &format!("{at}/{index}"), out);
            }
        }
    }
    let (schema, mut out) = (command.schema(), vec![]);
    walk(&schema, &schema, with, "", &mut out);
    out
}

/// `start`번째 걸음부터가 만든 것. 무엇을 가리키는지 분명한 명령에만 이름을 붙인다. 걸음만 보고 고르면 조판 부호를 놓은 문단처럼 만들지 않은 것을 가리킨다.
fn made_by(
    command: &CommandInfo,
    before: &Document,
    draft: &Draft,
    start: usize,
    (caret, removes): (&Position, bool),
) -> Option<Things> {
    let steps = &draft.steps[start..];
    let after = &draft.document;
    match command.id {
        "text.insert" | "text.paste" | "table.to_text" => {
            let creates = |step: &Step| match step {
                Step::Text { inserted, .. } => *inserted > 0,
                Step::Split { .. } | Step::Insert { .. } => true,
                _ => false,
            };
            let own = Draft {
                document: after.clone(),
                steps: steps.to_vec(),
                said: vec![],
            };
            steps.iter().any(creates).then(|| Things::Paragraphs(changed(&own)))
        }
        // 나눈 뒤의 커서는 새 쪽, 단, 구역의 처음에 선다.
        "page.break" | "column.break" | "section.split" => {
            (!removes).then(|| Things::Paragraphs(vec![Address::of(after, &caret.path)]))
        }
        // 새 줄과 칸은 여럿이라 표로 부른다. 이름은 만든 바로 뒤의 문서를 기준으로 하므로, 끼운 뒤의 행과 열로 새 칸을 가리킨다.
        "table.insert_rows" | "table.insert_columns" | "cell.split" => {
            let (owner, _) = caret.path.owner()?;
            ObjectAddress::of(after, &owner).map(Things::Object)
        }
        // 있던 머리말의 글을 바꿨으면 새 개체는 없지만, 커서는 그 머리말 안에 선다.
        "page.header" | "page.footer" => {
            let (owner, _) = caret.path.owner()?;
            ObjectAddress::of(after, &owner).map(Things::Object)
        }
        "text.replace" => None,
        _ => new_object(before, after, steps).map(Things::Object),
    }
}

/// 걸음들이 처음 놓은 개체. 원래 있던 것을 옮긴 것은 새것이 아니다.
fn new_object(before: &Document, after: &Document, steps: &[Step]) -> Option<ObjectAddress> {
    let old: HashSet<_> = before
        .every_paragraph()
        .flat_map(|(_, own)| own.controls())
        .map(|(_, control)| Arc::as_ptr(control))
        .collect();
    let object_at = |at: &Position| {
        let paragraph = after.paragraph(&at.path)?;
        let (_, control) = paragraph.controls().find(|(offset, _)| *offset == at.offset)?;
        let named = control.kind.is_object() || matches!(control.kind, ControlKind::Note | ControlKind::HeaderFooter);
        (named && !old.contains(&Arc::as_ptr(control)))
            .then(|| ObjectAddress::of(after, at))
            .flatten()
    };
    steps.iter().enumerate().find_map(|(index, step)| {
        let later = &steps[index + 1..];
        let now = |path: ParagraphPath, offset| match map_object_through(later, &Position { path, offset }) {
            Moved::To(at) => Some(at),
            Moved::Deleted(_) => None,
        };
        match step {
            Step::Text { path, at, inserted, .. } => {
                (*at..at + inserted).find_map(|offset| object_at(&now(path.clone(), offset)?))
            }
            Step::Insert { path, count } => (0..*count).find_map(|own| {
                let path = now(path.with_index(path.index() + own), 0)?.path;
                let paragraph = after.paragraph(&path)?;
                paragraph.controls().find_map(|(offset, _)| {
                    object_at(&Position {
                        path: path.clone(),
                        offset,
                    })
                })
            }),
            _ => None,
        }
    })
}

/// 오류가 말하는 주소를 스크립트에 적힌 것으로 되돌린다.
fn as_written(error: CommandError, written: &[(String, String)]) -> CommandError {
    match error {
        CommandError::BadAddress { address, reason } => {
            let own = written.iter().find(|(translated, _)| *translated == address);
            CommandError::BadAddress {
                address: own.map_or(address, |(_, own)| own.clone()),
                reason,
            }
        }
        CommandError::Refused(mut reason) => {
            for (translated, own) in written.iter().filter(|(translated, own)| translated != own) {
                if reason.contains(&translated[..]) {
                    reason += &format!(" ({translated}: 스크립트의 `{own}`)");
                }
            }
            CommandError::Refused(reason)
        }
        other => other,
    }
}

fn bad(address: &str, reason: String) -> CommandError {
    CommandError::BadAddress {
        address: address.to_owned(),
        reason,
    }
}
