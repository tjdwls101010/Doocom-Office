//! 누름틀, 책갈피, 하이퍼링크

use super::text;
use crate::quote::{quoted, quoted_all};
use crate::{
    address::Address,
    edit::Part,
    fields::{self, FieldRef, Found, Place},
    format::names::LinkKind,
    registry::{Command, CommandError, Context},
};
use doocom_geom::color::Color;
use doocom_model::{
    field::{ClickHere, Field, FieldKind, Link},
    object::Object,
    paragraph::{Control, ControlKind, Inline, Setting, storable},
    position::Position,
    shown::live_text,
    step::Side,
    style::{CharShape, CharShapeId, LineKind, Underline, UnderlinePlace},
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::{ops::Range, sync::Arc};

/// 누름틀 넣기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InsertClickHere {
    /// 넣을 자리. 글자 자리를 적지 않으면 문단 끝이다.
    at: Address,
    /// 채우기 전에 화면에 보이는 안내문. 인쇄하거나 PDF로 뽑으면 보이지 않는다.
    guide: String,
    /// 채울 사람에게 보일 도움말
    #[serde(default)]
    memo: String,
    /// 필드의 이름. `field.fill`이 이 이름으로 부른다.
    #[serde(default)]
    name: String,
    /// 양식 모드에서 고칠 수 있게 한다. 적지 않으면 고칠 수 있다.
    form_editable: Option<bool>,
}

impl Command for InsertClickHere {
    const ID: &'static str = "field.click_here";
    const TITLE: &'static str = "누름틀 넣기";
    const DESCRIPTION: &'static str =
        "안내문이 보이는 빈자리를 넣는다. 거기에 글을 넣으면 안내문이 사라지고 누름틀은 남는다.";
    const EXAMPLE: &'static str = r#"{"at": "s1/p3", "guide": "담당자의 이름", "name": "담당자"}"#;
    const FAILURES: &'static [&'static str] = &["누름틀 안에 넣으면 실패한다.", "`guide`가 비면 실패한다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = context.resolve(&self.at, Side::After, |length| length)?;
        if enclosing(context, &at, FieldKind::ClickHere) {
            return Err(CommandError::BadAddress {
                address: self.at.to_string(),
                reason: "누름틀 안에는 누름틀을 넣을 수 없다".into(),
            });
        }
        let guide = one_line("guide", &self.guide)?;
        if guide.is_empty() {
            return Err(CommandError::BadParams(
                "`guide`가 비었다. 안내문이 없으면 누름틀이 어디 있는지 보이지 않는다".into(),
            ));
        }
        let own = ClickHere {
            guide,
            memo: storable(&self.memo),
        };
        let field = Field::click_here(&one_line("name", &self.name)?, &own, self.form_editable.unwrap_or(true));
        // 누름틀에 친 글은 이 모양을 따른다.
        let shape = context.draft.paragraph(&at.path).map(|own| {
            let before = at.offset.saturating_sub(1).max(own.text_start());
            own.shape_at(before.min(at.offset))
        });
        let end = context.draft.replace(&at.path, at.offset..at.offset, &own.guide, shape);
        wrap(context, &at..&end, Setting::Field(field));
        Ok(Position {
            offset: at.offset + 1,
            ..at
        })
    }
}

/// 책갈피 넣기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InsertBookmark {
    /// 책갈피를 놓을 자리. 글자 자리를 적지 않으면 문단 처음이다.
    at: Address,
    /// 적으면 `at`부터 여기까지의 글을 두르는 블록 책갈피가 된다. 글자 자리를 적지 않으면 문단 끝이다.
    to: Option<Address>,
    /// 책갈피의 이름. 문서에 하나뿐이어야 한다.
    name: String,
}

impl Command for InsertBookmark {
    const ID: &'static str = "field.bookmark";
    const TITLE: &'static str = "책갈피 넣기";
    const DESCRIPTION: &'static str = "글의 한 자리나 범위에 이름을 붙인다. 화면에는 보이지 않고, 하이퍼링크가 이 이름으로 찾아온다. 이름은 `field.format`으로 바꾸고 `field.remove`로 지운다.";
    const EXAMPLE: &'static str = r#"{"at": "s1/p2", "name": "추진 일정"}"#;
    const FAILURES: &'static [&'static str] = &[
        "같은 이름의 책갈피가 이미 있으면 실패한다.",
        "`at`과 `to` 사이에 글이 없으면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let name = bookmark_name(context, &self.name, None)?;
        let Some(to) = &self.to else {
            let at = context.resolve(&self.at, Side::After, |_| 0)?;
            let at = context.draft.outside_guide(at);
            let own = Control::of(ControlKind::Bookmark, Some(Setting::Bookmark(name)));
            context
                .draft
                .insert_inline(&at.path, at.offset, Inline::Control(Arc::new(own)));
            return Ok(super::object::after(&at));
        };
        let range = context.range(&self.at, to)?;
        if range.start == range.end {
            return Err(CommandError::Refused(
                "`at`과 `to` 사이에 글이 없다. 한 자리에 놓으려면 `to`를 적지 않는다".into(),
            ));
        }
        refuse_crossing(context, &range)?;
        let field = Field {
            kind: FieldKind::Bookmark,
            name,
            ..Field::default()
        };
        Ok(wrap(context, &range.start..&range.end, Setting::Field(field)))
    }
}

/// 하이퍼링크 넣기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InsertHyperlink {
    /// 링크를 걸 글의 처음. 글자 자리를 적지 않으면 문단 처음이다.
    from: Address,
    /// 링크를 걸 글의 끝. 같은 문단이어야 한다. 글자 자리를 적지 않으면 문단 끝이다.
    to: Address,
    /// 보일 글. 적으면 범위의 글을 이것으로 바꾼다. 적지 않았는데 범위에 글도 없으면 `target`을 쓴다.
    text: Option<String>,
    /// 연결할 곳의 갈래
    kind: LinkKind,
    /// 웹 주소, 전자우편 주소, 이 문서에 있는 책갈피의 이름, 파일의 경로
    target: String,
}

impl Command for InsertHyperlink {
    const ID: &'static str = "field.hyperlink";
    const TITLE: &'static str = "하이퍼링크 넣기";
    const DESCRIPTION: &'static str = "글에 웹 주소, 전자우편, 책갈피, 파일로 가는 링크를 건다. 글은 파란색에 밑줄이 그어진다. 주소는 `field.format`으로, 글은 `field.fill`로 고치고 `field.remove`로 푼다.";
    const EXAMPLE: &'static str =
        r#"{"from": "s1/p2@0", "to": "s1/p2@2", "kind": "web", "target": "https://www.korea.kr"}"#;
    const FAILURES: &'static [&'static str] = &[
        "범위가 문단을 넘으면 실패한다. 문단마다 따로 건다.",
        "이미 링크가 걸린 글이면 실패한다. `field.format`으로 고친다.",
        "`kind`가 `bookmark`인데 그 책갈피가 없으면 실패하고, 있는 책갈피를 말한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let link = link(context, self.kind, &self.target)?;
        let range = context.range(&self.from, &self.to)?;
        let Range { start, mut end } = range.clone();
        if start.path != end.path {
            return Err(CommandError::Refused(
                "하이퍼링크는 문단을 넘을 수 없다. 문단마다 따로 건다".into(),
            ));
        }
        let has_link = fields::every(&context.draft.document).into_iter().any(|own| {
            let start = own.place.start();
            matches!(own.place, Place::Span { .. })
                && own.link(&context.draft.document).is_some()
                && range.start <= start
                && start < range.end
        });
        if has_link || enclosing(context, &start, FieldKind::Hyperlink) {
            return Err(CommandError::Refused(
                "이 글에는 이미 하이퍼링크가 걸려 있다. `field.format`으로 고치거나 `field.remove`로 먼저 푼다".into(),
            ));
        }
        refuse_crossing(context, &range)?;
        let own = context.draft.paragraph(&start.path);
        let is_empty = own.is_none_or(|own| live_text(own, start.offset..end.offset).is_empty())
            && !fields::holds_object(&context.draft.document, &start, &end);
        let text = self.text.filter(|own| !own.is_empty());
        if let Some(text) = text.or_else(|| is_empty.then(|| link.target.clone())) {
            let text = one_line("text", &text)?;
            text::refuse_range(context, &range, false)?;
            let shape = shape_inside(context, &start, &end);
            let at = context.draft.delete(&start, &end, false);
            let at = context.draft.open(at);
            end = context.draft.replace(&at.path, at.offset..at.offset, &text, shape);
            let range = at.offset..end.offset;
            let after = wrap(context, &at..&end, Setting::Field(Field::hyperlink(&link)));
            paint(context, &after, range)?;
            return Ok(after);
        }
        let after = wrap(context, &start..&end, Setting::Field(Field::hyperlink(&link)));
        paint(context, &after, start.offset..end.offset)?;
        Ok(after)
    }
}

/// 필드 채우기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fill {
    /// 채울 누름틀, 하이퍼링크, 블록 책갈피, 이름이 있는 칸
    field: FieldRef,
    /// 넣을 글. 지금 있는 글을 모두 바꾼다. 비우면 누름틀은 안내문이 보이는 처음 상태로 돌아간다. 줄바꿈(\n)마다 새 문단이 된다.
    text: String,
}

impl Command for Fill {
    const ID: &'static str = "field.fill";
    const TITLE: &'static str = "필드 채우기";
    const DESCRIPTION: &'static str = "이름이나 자리로 부른 필드의 글을 바꾼다. 필드는 그대로 남아 다시 채울 수 있다. 글의 모양은 있던 글을 따르고, 안내문만 있던 누름틀이면 안내문이 아니라 누름틀 둘레의 글을 따른다. 필드의 이름과 지금 값은 `doocom inspect FILE --part fields`가 보여 준다.";
    const EXAMPLE: &'static str = r#"{"field": {"name": "성명"}, "text": "홍길동"}"#;
    const FAILURES: &'static [&'static str] = &[
        "그 이름의 필드가 없으면 실패하고, 있는 이름을 말한다. 이름과 순번은 `inspect --part fields`가 준다.",
        "필드 안에 표나 그림이 있으면 실패한다.",
        "날짜나 계산식처럼 저절로 채워지는 필드면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let own = context.field(&self.field)?;
        let kind = own.field(&context.draft.document).map(|own| own.kind);
        let is_cell = matches!(own.place, Place::Cell { .. });
        let fillable = [FieldKind::ClickHere, FieldKind::Hyperlink, FieldKind::Bookmark];
        let range = own.place.inside(&context.draft.document);
        let Some((from, to)) = range.filter(|_| is_cell || kind.is_some_and(|own| fillable.contains(&own))) else {
            return Err(CommandError::Refused(
                "글을 채울 수 있는 필드가 아니다. 누름틀, 하이퍼링크, 블록 책갈피, 이름이 있는 칸을 채울 수 있다"
                    .into(),
            ));
        };
        if kind == Some(FieldKind::Hyperlink) {
            if self.text.is_empty() {
                return Err(CommandError::Refused(
                    "하이퍼링크의 글을 비우면 누를 곳이 없다. 링크를 풀려면 `field.remove`를 부른다".into(),
                ));
            }
            one_line("text", &self.text)?;
        }
        if fields::holds_object(&context.draft.document, &from, &to) {
            return Err(CommandError::Refused(
                "필드 안에 표나 그림이 있어 글로 바꾸지 않았다. 그것을 먼저 `object.delete`로 지운다".into(),
            ));
        }
        // 안내문은 빨갛게 기울인 자기 모양을 갖기도 한다. 채운 글은 그것이 아니라 누름틀이 시작하는 표시의 모양, 곧 둘레 본문의 모양이다.
        let shape = match context.draft.blank_at(&from) {
            Some(blank) => context.draft.paragraph(&from.path).map(|own| own.shape_at(blank.begin)),
            None => shape_inside(context, &from, &to),
        };
        let at = context.draft.delete(&from, &to, false);
        let guide = own.click_here(&context.draft.document).filter(|_| self.text.is_empty());
        match guide {
            Some(guide) => Ok(context.draft.show_guide(&own.place.start(), &guide.guide, shape)),
            None => {
                mark_filled(context, &own);
                text::insert(context, at, &self.text, shape)
            }
        }
    }
}

/// 필드의 값. 갈래에 없는 값을 적으면 거절한다.
#[derive(Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct FieldFormat {
    /// 누름틀, 책갈피, 칸의 이름
    name: Option<String>,
    /// 누름틀의 안내문
    guide: Option<String>,
    /// 누름틀의 도움말
    memo: Option<String>,
    /// 누름틀을 양식 모드에서 고칠 수 있게 한다.
    form_editable: Option<bool>,
    /// 하이퍼링크로 연결할 곳의 갈래. `target`과 함께 적는다.
    kind: Option<LinkKind>,
    /// 하이퍼링크의 주소
    target: Option<String>,
}

/// 필드 속성
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Format {
    /// 고칠 필드
    field: FieldRef,
    /// 바꿀 것만 적는다.
    set: FieldFormat,
}

impl Command for Format {
    const ID: &'static str = "field.format";
    const TITLE: &'static str = "필드 속성";
    const DESCRIPTION: &'static str = "누름틀의 이름과 안내문, 책갈피의 이름, 하이퍼링크의 주소를 바꾼다. 책갈피의 이름을 바꿔도 그 책갈피로 가던 하이퍼링크는 따라 바뀌지 않는다.";
    const EXAMPLE: &'static str = r#"{"field": {"name": "성명"}, "set": {"guide": "신청인의 이름", "name": "신청인"}}"#;
    const FAILURES: &'static [&'static str] = &[
        "그 갈래에 없는 값을 적으면 실패한다. 누름틀은 `name`, `guide`, `memo`, `form_editable`, 책갈피와 칸은 `name`, 하이퍼링크는 `kind`와 `target`이다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let own = context.field(&self.field)?;
        let start = own.place.start();
        let set = self.set;
        let document = &context.draft.document;
        let (click, link_now) = (own.click_here(document), own.link(document));
        let is_named = click.is_some() || own.is_bookmark(document) || matches!(own.place, Place::Cell { .. });
        let wrong = [
            ("name", set.name.is_some() && !is_named),
            ("guide", set.guide.is_some() && click.is_none()),
            ("memo", set.memo.is_some() && click.is_none()),
            ("form_editable", set.form_editable.is_some() && click.is_none()),
            ("kind", set.kind.is_some() && link_now.is_none()),
            ("target", set.target.is_some() && link_now.is_none()),
        ];
        if let Some((name, _)) = wrong.iter().find(|(_, wrong)| *wrong) {
            return Err(CommandError::BadParams(format!(
                "이 필드에는 `{name}`이 없다. 누름틀은 `name`, `guide`, `memo`, `form_editable`을, 책갈피와 칸은 `name`을, 하이퍼링크는 `kind`와 `target`을 갖는다"
            )));
        }
        let name = match &set.name {
            Some(name) if own.is_bookmark(document) => Some(bookmark_name(context, name, Some(&own.name))?),
            Some(name) => Some(one_line("name", name)?),
            None => None,
        };
        if let Some(now) = link_now {
            if set.kind.is_some_and(|kind| kind != now.kind.into()) && set.target.is_none() {
                return Err(CommandError::BadParams(
                    "`kind`를 바꾸면 주소의 뜻도 바뀌므로 `target`을 함께 적는다".into(),
                ));
            }
            if let Some(target) = &set.target {
                let new = link(context, set.kind.unwrap_or(now.kind.into()), target)?;
                context.draft.edit_control(&start, |control| {
                    match (&mut control.setting, control.object.as_deref_mut()) {
                        (Some(Setting::Field(own)), _) => own.command = new.command(),
                        (_, Some(Object::Shape(own))) => own.link = Some(new.command()),
                        _ => {}
                    }
                });
            }
            return Ok(start);
        }
        let mut caret = start.clone();
        if let Some(mut click) = click {
            if let Some(guide) = &set.guide {
                click.guide = one_line("guide", guide)?;
                if click.guide.is_empty() {
                    return Err(CommandError::BadParams(
                        "`guide`가 비었다. 안내문은 비울 수 없다".into(),
                    ));
                }
                let inside = Position {
                    offset: start.offset + 1,
                    ..start.clone()
                };
                if context.draft.blank_at(&inside).is_some() {
                    // 이어서 치는 글이 누름틀을 채운다. 앞에 서면 누름틀 밖에 들어간다.
                    caret = context.draft.show_guide(&start, &click.guide, None);
                }
            }
            click.memo = set.memo.as_deref().map_or(click.memo, storable);
            context.draft.edit_control(&start, |control| {
                if let Some(Setting::Field(own)) = &mut control.setting {
                    if set.guide.is_some() || set.memo.is_some() {
                        own.command = click.command();
                    }
                    own.form_editable = set.form_editable.unwrap_or(own.form_editable);
                }
            });
        }
        if let Some(name) = name {
            rename(context, &own, name);
        }
        Ok(caret)
    }
}

/// 필드 풀기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Remove {
    /// 없앨 필드
    field: FieldRef,
}

impl Command for Remove {
    const ID: &'static str = "field.remove";
    const TITLE: &'static str = "필드 풀기";
    const DESCRIPTION: &'static str = "누름틀, 책갈피, 하이퍼링크, 메모를 없애고 그것이 두르던 글은 남긴다. 채우지 않은 누름틀의 안내문은 함께 없어지고, 칸은 이름만 없어진다.";
    const EXAMPLE: &'static str = r#"{"field": {"name": "성명"}}"#;
    const FAILURES: &'static [&'static str] = &["그 이름의 필드가 없으면 실패하고, 있는 이름을 말한다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let own = context.field(&self.field)?;
        let start = own.place.start();
        match &own.place {
            Place::Cell { .. } => rename(context, &own, String::new()),
            Place::Object(at) => context.draft.edit_control(at, |control| {
                if let Some(Object::Shape(own)) = control.object.as_deref_mut() {
                    own.link = None;
                }
            }),
            Place::Point(at) => drop(context.draft.replace(&at.path, at.offset..at.offset + 1, "", None)),
            Place::Span { begin, end } => {
                let is_link = own.link(&context.draft.document).is_some();
                let mut end = end.clone();
                if let (Some(blank), Some(end)) = (context.draft.blank_at(&super::object::after(begin)), &mut end) {
                    context.draft.replace(&begin.path, blank.begin + 1..blank.end, "", None);
                    end.offset = blank.begin + 1;
                }
                if let Some(end) = &end {
                    if is_link && end.path == begin.path {
                        unpaint(context, begin, end.offset)?;
                    }
                    context.draft.replace(&end.path, end.offset..end.offset + 1, "", None);
                }
                context
                    .draft
                    .replace(&begin.path, begin.offset..begin.offset + 1, "", None);
            }
        }
        Ok(start)
    }
}

/// 범위를 새 짝으로 두르고 그 뒤를 돌려준다. 두 끝은 한 목록에 있다.
fn wrap(context: &mut Context<'_>, range: Range<&Position>, setting: Setting) -> Position {
    let [begin, end] = Control::new_pair(setting).map(|own| Inline::Control(Arc::new(own)));
    let (from, to) = (range.start, range.end);
    context.draft.insert_inline(&to.path, to.offset, end);
    context.draft.insert_inline(&from.path, from.offset, begin);
    Position {
        path: to.path.clone(),
        offset: to.offset + 1 + usize::from(from.path == to.path),
    }
}

/// 필드의 이름을 바꾼다.
fn rename(context: &mut Context<'_>, own: &Found, name: String) {
    let (at, list) = match &own.place {
        Place::Cell { owner, list } => (owner.clone(), *list),
        place => (place.start(), 0),
    };
    context.draft.edit_control(&at, |control| match &mut control.setting {
        Some(Setting::Field(own)) => own.name = name,
        Some(Setting::Bookmark(own)) => *own = name,
        _ => {
            let cells = control.table.as_deref_mut().map(|table| &mut table.cells);
            if let Some(cell) = cells.and_then(|cells| cells.get_mut(list)) {
                cell.name = name;
            }
        }
    });
}

fn mark_filled(context: &mut Context<'_>, own: &Found) {
    if let Place::Span { begin, .. } = &own.place {
        context.draft.edit_control(begin, |control| {
            if let Some(Setting::Field(own)) = &mut control.setting {
                own.modified = true;
            }
        });
    }
}

/// 이 자리를 품은 이 갈래의 필드가 있는가
fn enclosing(context: &Context<'_>, at: &Position, kind: FieldKind) -> bool {
    let document = &context.draft.document;
    fields::every(document).iter().any(|own| match &own.place {
        Place::Span { begin, end: Some(end) } => {
            begin.path.same_list(&at.path)
                && begin < at
                && at <= end
                && own.field(document).is_some_and(|own| own.kind == kind)
        }
        _ => false,
    })
}

/// 다른 필드의 한쪽 끝만 든 범위에는 새 필드를 두를 수 없다. 서로 엇갈린 필드는 어느 쪽이 안인지 알 수 없다. 형광펜이나 변경 추적은 필드와 엇갈려도 된다.
fn refuse_crossing(context: &Context<'_>, range: &Range<Position>) -> Result<(), CommandError> {
    let holds = |at: &Position| range.start <= *at && *at < range.end;
    let every = fields::every(&context.draft.document);
    let mut spans = every.iter().filter_map(|own| match &own.place {
        Place::Span { begin, end: Some(end) } if begin.path.same_list(&range.start.path) => Some((begin, end)),
        _ => None,
    });
    let in_guide = [&range.start, &range.end]
        .into_iter()
        .any(|at| range.start != range.end && context.draft.blank_at(at).is_some());
    if in_guide || spans.any(|(begin, end)| holds(begin) != holds(end)) {
        return Err(CommandError::Refused(
            "범위의 한쪽 끝이 다른 필드의 안에 있다. 그 필드의 안쪽이나 바깥쪽에서 범위를 잡는다".into(),
        ));
    }
    Ok(())
}

/// 필드 안 첫 글자의 모양. 글이 없으면 필드가 시작하는 곳의 모양이다.
fn shape_inside(context: &Context<'_>, from: &Position, to: &Position) -> Option<CharShapeId> {
    let own = fields::between(&context.draft.document, from, to).find_map(|(own, range)| {
        let mut letters = range.filter(|at| own.units()[*at] != doocom_model::paragraph::OBJECT);
        letters.next().map(|at| own.shape_at(at))
    });
    own.or_else(|| Some(context.draft.paragraph(&from.path)?.shape_at(from.offset)))
}

/// 한 줄의 글. 파일에 담을 수 없는 글자는 뺀다.
pub fn one_line(name: &str, text: &str) -> Result<String, CommandError> {
    let text = storable(text);
    match text.contains(['\n', '\r', '\t', '\u{2028}']) {
        true => Err(CommandError::BadParams(format!(
            "`{name}`에는 줄바꿈과 탭을 넣을 수 없다"
        ))),
        false => Ok(text),
    }
}

/// 책갈피의 이름은 문서에 하나뿐이어야 한다. 하이퍼링크가 이름으로 찾는다.
fn bookmark_name(context: &Context<'_>, name: &str, own: Option<&str>) -> Result<String, CommandError> {
    let name = one_line("name", name.trim())?;
    if name.is_empty() {
        return Err(CommandError::BadParams("책갈피의 `name`이 비었다".into()));
    }
    let document = &context.draft.document;
    let mut others = fields::every(document).into_iter();
    if own != Some(&name) && others.any(|own| own.name == name && own.is_bookmark(document)) {
        return Err(CommandError::Refused(format!(
            "이름이 {}인 책갈피가 이미 있다. 다른 이름을 쓴다",
            quoted(&name)
        )));
    }
    Ok(name)
}

fn link(context: &Context<'_>, kind: LinkKind, target: &str) -> Result<Link, CommandError> {
    let mut target = one_line("target", target.trim())?;
    let refused = |reason: String| Err(CommandError::BadParams(reason));
    match kind {
        LinkKind::Mail => {
            target = target.strip_prefix("mailto:").unwrap_or(&target).to_owned();
            if !target.contains('@') {
                return refused(format!(
                    "전자우편 주소 {}에 @가 없다. `name@example.com`처럼 쓴다",
                    quoted(&target)
                ));
            }
        }
        LinkKind::Bookmark => {
            let document = &context.draft.document;
            let every = fields::every(document);
            let known: Vec<_> = every.iter().filter(|own| own.is_bookmark(document)).collect();
            if !known.iter().any(|own| own.name == target) {
                let names: Vec<&str> = known.iter().map(|own| &own.name[..]).take(20).collect();
                return refused(match names.is_empty() {
                    true => "이 문서에는 책갈피가 없다. `field.bookmark`로 먼저 만든다".into(),
                    false => format!(
                        "이름이 {}인 책갈피가 없다. 있는 책갈피: {}",
                        quoted(&target),
                        quoted_all(names)
                    ),
                });
            }
        }
        LinkKind::Web | LinkKind::File if target.is_empty() => {
            return refused("`target`이 비었다. `https://www.korea.kr`이나 `자료/표.hwpx`처럼 쓴다".into());
        }
        LinkKind::Web | LinkKind::File => {}
    }
    Ok(Link {
        kind: kind.into(),
        target,
    })
}

/// 한글이 새 링크에 주는 색. 개발용 hwpx에서 링크의 모양 가운데 파란 글과 파란 밑줄이 85곳, 한 번 누른 보라색이 23곳이다.
const LINK_COLOR: Color = Color {
    red: 0,
    green: 0,
    blue: 255,
};
const VISITED_COLOR: Color = Color {
    red: 0x80,
    green: 0,
    blue: 0x80,
};

/// 링크의 글을 파란색과 밑줄로 보인다. `after`는 끝 표시의 뒤이고, `range`는 두르기 전의 글자 자리다.
fn paint(context: &mut Context<'_>, after: &Position, range: Range<usize>) -> Result<(), CommandError> {
    let part = Part {
        path: after.path.clone(),
        range: range.start + 1..range.end + 1,
        to_end: false,
    };
    let painted = context.draft.reshape_chars(&[part], |own, _| {
        Ok(CharShape {
            color: LINK_COLOR,
            underline: Some(Underline {
                place: UnderlinePlace::Below,
                kind: LineKind::Solid,
                color: LINK_COLOR,
            }),
            ..own.clone()
        })
    });
    painted.map_err(CommandError::Refused)
}

/// 링크를 풀면 링크로 보이던 모양도 문단 스타일의 색으로 되돌린다. 사용자가 따로 정한 색은 건드리지 않는다.
fn unpaint(context: &mut Context<'_>, begin: &Position, end: usize) -> Result<(), CommandError> {
    let Some(style) = context.draft.paragraph(&begin.path).map(|own| own.style) else {
        return Ok(());
    };
    let styles = &context.draft.document.styles;
    let base = styles.named.get(style.0 as usize);
    let base = base.and_then(|own| styles.char_shape(own.char_shape)).cloned();
    let (color, underline) = base.map_or((Color::default(), None), |own| (own.color, own.underline));
    let part = Part {
        path: begin.path.clone(),
        range: begin.offset + 1..end,
        to_end: false,
    };
    let plain = context.draft.reshape_chars(&[part], |own, _| {
        Ok(
            match [LINK_COLOR, VISITED_COLOR].contains(&own.color) && own.underline.is_some() {
                true => CharShape {
                    color,
                    underline,
                    ..own.clone()
                },
                false => own.clone(),
            },
        )
    });
    plain.map_err(CommandError::Refused)
}
