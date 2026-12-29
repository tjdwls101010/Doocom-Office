//! 이름 있는 스타일을 만들고 고치고 입히는 명령

use super::char::end_of;
use crate::quote::{quoted, quoted_all};
use crate::{
    address::Address,
    format::{char::CharFormat, followed, json, para::ParaFormat},
    registry::{Command, CommandError, Context},
};
use doocom_model::{
    paragraph::{Control, Setting},
    position::Position,
    step::Side,
    style::{CharShapeId, NamedStyle, ParaShapeId, StyleId, StyleKind, Styles},
};
use schemars::JsonSchema;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use std::collections::HashSet;

/// 스타일의 종류
#[derive(Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// 문단 스타일
    #[default]
    Paragraph,
    /// 글자 스타일
    Character,
}

/// 스타일 입히기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Apply {
    /// 입힐 곳의 처음
    from: Address,
    /// 입힐 곳의 끝
    to: Address,
    /// 스타일의 이름
    style: String,
}

impl Command for Apply {
    const ID: &'static str = "style.apply";
    const TITLE: &'static str = "스타일";
    const DESCRIPTION: &'static str = "스타일을 입힌다. 문단 스타일이면 범위에 걸친 문단 전체의 문단 모양과 글자 모양이, 글자 스타일이면 범위의 글자 모양만 바뀐다.";
    const EXAMPLE: &'static str = r#"{"from": "s1/p2", "to": "s1/p3", "style": "바탕글"}"#;
    const FAILURES: &'static [&'static str] = &[
        "그 이름의 스타일이 없으면 실패하고, 있는 스타일을 모두 말한다. 받은 문서에는 `개요 1`이 없을 수 있다. 없으면 `style.create`로 만든다.",
        "두 끝이 서로 다른 표의 칸이거나 한쪽만 칸 안이면 실패한다. 칸 안과 밖을 따로 한다.",
        "`from`이 `to`보다 뒤면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let styles = &context.draft.document.styles;
        let id = find(styles, &self.style)?;
        let style = styles.named[id.0 as usize].clone();
        // 스타일이 없는 모양을 가리키면 그 모양은 지금 것을 둔다. 그대로 입히면 본문까지 없는 것을 가리킨다.
        let para = styles.para_shape(style.para_shape).map(|_| style.para_shape);
        let char = styles.char_shape(style.char_shape).map(|_| style.char_shape);
        let parts = context.span(&self.from, &self.to, false)?;
        for part in &parts {
            let whole = context.whole(&part.path);
            context.draft.format(&part.path, |own| match style.kind {
                StyleKind::Paragraph => {
                    (own.para_shape, own.style) = (para.unwrap_or(own.para_shape), id);
                    if let Some(char) = char {
                        own.set_shape(whole.map_or(0..0, |part| part.range), char);
                        own.set_end_shape(char);
                    }
                }
                StyleKind::Character => {
                    let Some(char) = char else { return };
                    own.set_shape(part.range.clone(), char);
                    if part.to_end {
                        own.set_end_shape(char);
                    }
                }
            });
        }
        end_of(&parts)
    }
}

/// 스타일 만들기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Create {
    /// 새 스타일의 이름. 문서에 없는 이름이어야 한다.
    name: String,
    /// 영어 이름
    english_name: Option<String>,
    /// 적지 않으면 문단 스타일이다.
    #[serde(default)]
    kind: Kind,
    /// 모양을 물려받을 스타일. 적지 않으면 첫 스타일(바탕글)이다.
    base: Option<String>,
    /// 스타일 대신 이 글자와 문단의 지금 모양을 물려받는다.
    like: Option<Address>,
    /// 물려받은 글자 모양에서 바꿀 것
    char: Option<CharFormat>,
    /// 물려받은 문단 모양에서 바꿀 것
    para: Option<ParaFormat>,
    /// 이 스타일의 문단에서 새로 만든 문단이 가질 스타일. 적지 않으면 자기 자신이다.
    next: Option<String>,
}

impl Command for Create {
    const ID: &'static str = "style.create";
    const TITLE: &'static str = "스타일 추가";
    const DESCRIPTION: &'static str = "이름 있는 스타일을 만든다. 만들기만 하고 입히지는 않는다.";
    const EXAMPLE: &'static str = r#"{"name": "큰 제목", "char": {"size": "20pt", "bold": true}, "para": {"alignment": "center"}, "next": "바탕글"}"#;
    const FAILURES: &'static [&'static str] = &[
        "같은 이름의 스타일이 이미 있으면 실패한다. `style.edit`로 고치거나 다른 이름을 쓴다.",
        "`base`와 `like`를 함께 적으면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let name = checked_name(&self.name)?;
        if self.base.is_some() && self.like.is_some() {
            return Err(CommandError::BadParams(
                "`base`와 `like`는 함께 쓸 수 없다. 하나만 적는다".into(),
            ));
        }
        let like = shapes_like(context, self.like.as_ref())?;
        context.draft.with_styles(|styles| {
            if styles.named.is_empty() {
                // 스타일이 없는 문서의 문단들은 모두 0번을 가리킨다. 새 스타일이 그 자리에 들어가면 모두 새 스타일의 문단이 된다.
                styles.named.push(NamedStyle {
                    name: "바탕글".into(),
                    english_name: "Normal".into(),
                    language: KOREAN,
                    ..NamedStyle::default()
                });
            }
            refuse_taken(styles, &name)?;
            let base = match &self.base {
                Some(base) => find(styles, base)?,
                None => StyleId(0),
            };
            let base = &styles.named[base.0 as usize];
            let (para, char) = like.unwrap_or((base.para_shape, base.char_shape));
            let (para, char) = shapes(styles, (para, char), self.para.as_ref(), self.char.as_ref())?;
            let id = StyleId(styles.named.len() as u32);
            let next = match self.next.as_ref().filter(|next| **next != name) {
                Some(next) => find(styles, next)?,
                None => id,
            };
            styles.named.push(NamedStyle {
                name,
                english_name: self.english_name.unwrap_or_default(),
                kind: match self.kind {
                    Kind::Paragraph => StyleKind::Paragraph,
                    Kind::Character => StyleKind::Character,
                },
                para_shape: para,
                char_shape: char,
                next,
                language: KOREAN,
                locked: false,
            });
            Ok(())
        })?;
        Ok(context.caret.clone())
    }
}

/// 한국어를 뜻하는 언어 번호(LCID). 한글이 만든 스타일은 모두 이 값이다.
const KOREAN: u16 = 1042;

/// 스타일 고치기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    /// 고칠 스타일의 이름
    style: String,
    /// 새 이름
    name: Option<String>,
    /// 새 영어 이름
    english_name: Option<String>,
    /// 이 글자와 문단의 지금 모양을 스타일의 모양으로 삼는다.
    like: Option<Address>,
    /// 글자 모양에서 바꿀 것
    char: Option<CharFormat>,
    /// 문단 모양에서 바꿀 것
    para: Option<ParaFormat>,
    /// 다음 문단에 쓸 스타일의 이름
    next: Option<String>,
}

impl Command for Edit {
    const ID: &'static str = "style.edit";
    const TITLE: &'static str = "스타일 편집";
    const DESCRIPTION: &'static str = "스타일의 이름이나 모양을 바꾼다. 그 스타일을 쓰는 문단이 함께 바뀌고, 문단에서 따로 바꿔 둔 값은 남는다. 글자 스타일이면 이미 입힌 글자는 바뀌지 않는다.";
    const EXAMPLE: &'static str =
        r#"{"style": "바탕글", "char": {"size": "11pt"}, "para": {"line_spacing": {"percent": 170}}}"#;
    const FAILURES: &'static [&'static str] = &[
        "그 이름의 스타일이 없으면 실패하고, 있는 스타일을 모두 말한다.",
        "바꿀 이름을 다른 스타일이 이미 쓰고 있으면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let id = find(&context.draft.document.styles, &self.style)?;
        let at = id.0 as usize;
        let name = self.name.as_deref().map(checked_name).transpose()?;
        let old = context.draft.document.styles.named[at].clone();
        let like = shapes_like(context, self.like.as_ref())?;
        context.draft.with_styles(|styles| {
            if let Some(name) = name.filter(|name| *name != old.name) {
                refuse_taken(styles, &name)?;
                styles.named[at].name = name;
            }
            if let Some(name) = self.english_name {
                styles.named[at].english_name = name;
            }
            if let Some(next) = &self.next {
                styles.named[at].next = find(styles, next)?;
            }
            let now = like.unwrap_or((old.para_shape, old.char_shape));
            let (para, char) = shapes(styles, now, self.para.as_ref(), self.char.as_ref())?;
            let own = &mut styles.named[at];
            (own.para_shape, own.char_shape) = (para, char);
            Ok::<_, CommandError>(())
        })?;
        if old.kind == StyleKind::Paragraph {
            follow(context, id, &old).map_err(CommandError::Internal)?;
        }
        Ok(context.caret.clone())
    }
}

/// 스타일을 쓰는 문단들이 바뀐 스타일을 따라간다. 문단에서 따로 바꿔 스타일과 달라져 있던 값은 둔다.
///
/// 성진: 한글이 따로 바꾼 값을 지키는지 덮어쓰는지는 편집기가 없어 확인하지 못했다. 지키는 쪽이 사용자가 한 일을 잃지 않는다.
///
/// 성진: 글자 스타일을 입힌 글에는 어느 스타일이었는지가 남지 않는다. 모델이 그것을 담게 되면 글자 스타일도 따라가게 한다.
fn follow(context: &mut Context<'_>, id: StyleId, old: &NamedStyle) -> Result<(), String> {
    let styles = context.draft.document.styles.clone();
    let new = &styles.named[id.0 as usize];
    let using = context.draft.document.every_paragraph();
    let using = using.filter(|(_, own)| own.style == id).map(|(path, _)| path);
    let paths: Vec<_> = using.collect();
    if old.para_shape != new.para_shape {
        let shape = |id: ParaShapeId| styles.para_shape(id).cloned().unwrap_or_default();
        let (old_shape, new_shape) = (shape(old.para_shape), shape(new.para_shape));
        let (before, after) = (
            json(&ParaFormat::of(&old_shape, &styles)),
            json(&ParaFormat::of(&new_shape, &styles)),
        );
        context.draft.reshape_paras(&paths, |own, styles| {
            let change: ParaFormat = parsed(followed(&before, &after, &json(&ParaFormat::of(own, styles))))?;
            let mut updated = change.apply(own, styles)?;
            // `ParaFormat`에는 문단 머리(글머리표·번호·개요)가 없어 따로 옮긴다. 문단에서 따로 바꾼 것은 남긴다.
            if old_shape.heading != new_shape.heading && own.heading == old_shape.heading {
                updated.heading = new_shape.heading;
            }
            Ok(updated)
        })?;
    }
    if old.char_shape != new.char_shape {
        let of = |id: CharShapeId| {
            json(&CharFormat::of(
                &styles.char_shape(id).cloned().unwrap_or_default(),
                &styles,
            ))
        };
        let (before, after) = (of(old.char_shape), of(new.char_shape));
        let parts: Vec<_> = paths.iter().filter_map(|path| context.whole(path)).collect();
        context.draft.reshape_chars(&parts, |own, styles| {
            let change: CharFormat = parsed(followed(&before, &after, &json(&CharFormat::of(own, styles))))?;
            change.apply(own, styles)
        })?;
    }
    Ok(())
}

fn parsed<T: DeserializeOwned>(own: Value) -> Result<T, String> {
    serde_json::from_value(own).map_err(|error| error.to_string())
}

/// 이 주소의 지금 모양
fn shapes_like(
    context: &Context<'_>,
    like: Option<&Address>,
) -> Result<Option<(ParaShapeId, CharShapeId)>, CommandError> {
    let Some(address) = like else { return Ok(None) };
    let at = context.resolve(address, Side::After, |_| 0)?;
    let own = context.draft.paragraph(&at.path);
    Ok(own.map(|own| (own.para_shape, own.shape_at(at.offset))))
}

/// 스타일 지우기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Delete {
    /// 지울 스타일의 이름
    style: String,
    /// 그 스타일을 쓰던 문단이 가질 스타일. 적지 않으면 첫 스타일(바탕글)이다. 문단의 모양은 그대로다.
    replace_with: Option<String>,
}

impl Command for Delete {
    const ID: &'static str = "style.delete";
    const TITLE: &'static str = "스타일 지우기";
    const DESCRIPTION: &'static str = "스타일을 없앤다. 그 스타일을 쓰던 문단은 지금 모양을 지킨 채 다른 스타일의 문단이 된다. 첫 스타일(바탕글)은 지울 수 없다.";
    const EXAMPLE: &'static str = r#"{"style": "제목"}"#;
    const FAILURES: &'static [&'static str] = &[
        "첫 스타일(바탕글)은 지울 수 없다.",
        "`replace_with`가 지울 스타일과 같거나 없는 스타일이면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let styles = &context.draft.document.styles;
        let gone = find(styles, &self.style)?;
        if gone.0 == 0 {
            return Err(CommandError::Refused(format!(
                "{}은 문서의 바탕이 되는 첫 스타일이라 지울 수 없다. 모양이나 이름은 `style.edit`로 바꾼다",
                quoted(&self.style)
            )));
        }
        let heir = self
            .replace_with
            .as_ref()
            .map_or(Ok(StyleId(0)), |name| find(styles, name))?;
        if heir == gone {
            return Err(CommandError::BadParams(
                "`replace_with`가 지울 스타일과 같다. 다른 스타일을 적는다".into(),
            ));
        }
        // 뒤의 스타일은 번호가 하나씩 당겨진다.
        let moved = |id: StyleId| match id {
            id if id == gone => StyleId(heir.0 - u32::from(heir > gone)),
            id => StyleId(id.0 - u32::from(id > gone)),
        };
        let using = context
            .draft
            .document
            .every_paragraph()
            .filter(|(_, own)| own.style >= gone);
        let paths: Vec<_> = using.map(|(path, _)| path).collect();
        context.draft.with_styles(|styles| {
            styles.named.remove(gone.0 as usize);
            styles.named.iter_mut().for_each(|own| own.next = moved(own.next));
        });
        for path in paths {
            context.draft.format(&path, |own| own.style = moved(own.style));
        }
        move_marks(context, gone, &moved);
        Ok(context.caret.clone())
    }
}

/// 글 속에서 스타일을 가리키는 것들의 번호를 옮긴다. 지운 글자 스타일의 표시는 없앤다. 글자의 모양은 글에 이미 있고, 대신할 스타일은 문단의 것일 수 있다.
fn move_marks(context: &mut Context<'_>, gone: StyleId, moved: &impl Fn(StyleId) -> StyleId) {
    let every = || {
        let document = &context.draft.document;
        document.every_paragraph().flat_map(|(path, own)| {
            let at = move |offset| Position {
                path: path.clone(),
                offset,
            };
            own.controls().map(move |(offset, own)| (at(offset), own))
        })
    };
    let points = |own: &Control| matches!(&own.setting, Some(Setting::CharStyle(id)) if *id == gone);
    let dropped: HashSet<_> = every()
        .filter(|(_, own)| points(own))
        .filter_map(|(_, own)| own.pair)
        .collect();
    let held = every().filter(|(_, own)| match &own.setting {
        Some(Setting::CharStyle(id)) => *id > gone,
        Some(Setting::Ruby(own)) => own.style >= gone,
        _ => false,
    });
    let held: Vec<Position> = held.map(|(at, _)| at).collect();
    let gone_marks = every().filter(|(_, own)| own.pair.is_some_and(|own| dropped.contains(&own)));
    let gone_marks: Vec<Position> = gone_marks.map(|(at, _)| at).collect();
    for at in held {
        context.draft.edit_control(&at, |own| match &mut own.setting {
            Some(Setting::CharStyle(id)) => *id = moved(*id),
            Some(Setting::Ruby(own)) if own.style == gone => own.style = StyleId(0),
            Some(Setting::Ruby(own)) => own.style = moved(own.style),
            _ => {}
        });
    }
    // 뒤에서부터 지워야 앞의 자리가 밀리지 않는다.
    for at in gone_marks.into_iter().rev() {
        context.draft.replace(&at.path, at.offset..at.offset + 1, "", None);
    }
}

/// 바꿀 것을 더한 모양들의 번호
fn shapes(
    styles: &mut Styles,
    (para, char): (ParaShapeId, CharShapeId),
    para_format: Option<&ParaFormat>,
    char_format: Option<&CharFormat>,
) -> Result<(ParaShapeId, CharShapeId), CommandError> {
    let (mut para, mut char) = (para, char);
    if let Some(format) = para_format {
        let own = styles.para_shape(para).cloned().unwrap_or_default();
        let new = format.apply(&own, styles).map_err(CommandError::BadParams)?;
        para = if new == own {
            para
        } else {
            styles.intern_para_shape(new)
        };
    }
    if let Some(format) = char_format {
        let own = styles.char_shape(char).cloned().unwrap_or_default();
        let new = format.apply(&own, styles).map_err(CommandError::BadParams)?;
        char = if new == own {
            char
        } else {
            styles.intern_char_shape(new)
        };
    }
    Ok((para, char))
}

/// 이름이나 영어 이름이 같은 스타일
pub fn find(styles: &Styles, name: &str) -> Result<StyleId, CommandError> {
    let by = |own: fn(&NamedStyle) -> &str| styles.named.iter().position(|style| own(style) == name);
    let found = by(|own| &own.name).or_else(|| by(|own| &own.english_name).filter(|_| !name.is_empty()));
    found.map(|at| StyleId(at as u32)).ok_or_else(|| {
        let known = quoted_all(styles.named.iter().map(|own| &own.name[..]));
        let name = quoted(name);
        CommandError::BadParams(match known.is_empty() {
            true => format!("이름이 {name}인 스타일이 없다. 이 문서에는 스타일이 없다. `style.create`로 만든다"),
            false => format!("이름이 {name}인 스타일이 없다. 있는 스타일: {known}"),
        })
    })
}

fn checked_name(name: &str) -> Result<String, CommandError> {
    let own = doocom_model::paragraph::storable(name).trim().to_owned();
    if own.is_empty() || own != name || own.contains(['\n', '\t']) {
        return Err(CommandError::BadParams(format!(
            "스타일 이름 {}은 사용할 수 없다. 앞뒤에 빈칸이 없고 줄바꿈과 탭이 없는 글이어야 한다",
            quoted(name)
        )));
    }
    Ok(own)
}

fn refuse_taken(styles: &Styles, name: &str) -> Result<(), CommandError> {
    match styles.named.iter().any(|own| own.name == name) {
        true => Err(CommandError::BadParams(format!(
            "이름이 {}인 스타일이 이미 있다. 다른 이름을 쓰거나 `style.edit`로 고친다",
            quoted(name)
        ))),
        false => Ok(()),
    }
}
