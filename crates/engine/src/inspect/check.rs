//! 파일의 구조 검사와, 다른 것으로 그리는 글꼴

use super::{Part, View, cut};
use crate::{address::Address, files, registry::CommandError, session::Session};
use doocom_fonts::{FontKind, Fonts, Request, Widths};
use doocom_model::{
    document::Document,
    position::{ParagraphPath, Position},
    style::{self, FontFace, Script},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{ops::Range, path::Path};

/// 이 컴퓨터에 없어 다른 것으로 그리는 글꼴
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SubstitutedFont {
    /// 문서에 적힌 이름
    pub font: String,
    /// 대신 그리는 글꼴의 PostScript 이름. 그릴 것이 없으면 `None`이다.
    pub drawn_with: Option<String>,
}

/// 대신 그리는 글꼴과, 그 글꼴로 쓴 첫 글
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MissingFont {
    #[serde(flatten)]
    pub own: SubstitutedFont,
    pub from: Address,
    pub to: Address,
}

impl Session {
    /// 문서의 글이 쓰는 글꼴 가운데 이 컴퓨터에 없는 것. 문서에 나오는 차례다.
    pub fn substituted_fonts(&self) -> Vec<SubstitutedFont> {
        self.missing_fonts().into_iter().map(|own| own.own).collect()
    }

    /// `substituted_fonts`와 같고, 그 글꼴로 쓴 첫 글이 어디인지도 답한다.
    pub fn missing_fonts(&self) -> Vec<MissingFont> {
        let mut out: Vec<MissingFont> = vec![];
        for Use { face, c, path, range } in faces_in_use(self.document()) {
            if is_installed(self.fonts(), &face.name) || out.iter().any(|own| own.own.font == face.name) {
                continue;
            }
            let substitute = face.substitute.as_ref().map(|(name, own)| (&name[..], kind(*own)));
            let request = Request {
                name: &face.name,
                kind: kind(face.kind),
                substitute,
                ..Request::default()
            };
            let at = |offset| {
                let path = path.clone();
                Address::at(self.document(), &Position { path, offset })
            };
            out.push(MissingFont {
                own: SubstitutedFont {
                    font: face.name.clone(),
                    drawn_with: drawn_with(self.fonts(), request, c),
                },
                from: at(range.start),
                to: at(range.end),
            });
        }
        out
    }
}

/// 연 파일 `file`이 구조 규칙을 지키는가. 문서가 아니라 디스크의 바이트를 본다.
pub fn check(session: &Session, file: &Path, view: &View) -> Result<Value, CommandError> {
    let refused = |reason: String| CommandError::Refused(format!("{}: {reason}", crate::quote::quoted(file.display())));
    let bytes = std::fs::read(file).map_err(|error| refused(format!("읽지 못했다: {error}")))?;
    if files::revision(&bytes) != session.revision() {
        return Err(refused("여는 동안 파일이 바뀌었다. 다시 한다".into()));
    }
    let password = session.document().protection.password();
    let findings = match session.format() {
        files::FileFormat::Hwp => doocom_hwp5::validate(&bytes, password).map_err(|error| error.to_string()),
        files::FileFormat::Hwpx => doocom_hwpx::validate(&bytes, password).map_err(|error| error.to_string()),
    };
    let findings = findings.map_err(|error| refused(format!("구조를 검사하지 못했다: {error}")))?;
    let numbered = findings.iter().enumerate().collect();
    let (shown, total, next) = cut(numbered, |(index, _)| (index + 1).to_string(), view, Part::Check)?;
    let shown = shown
        .into_iter()
        .map(|(_, own)| json!({ "rule": own.rule, "place": own.place, "detail": own.detail }));
    Ok(json!({
        "total": total,
        "next": next,
        "findings": shown.collect::<Vec<_>>(),
        "substituted_fonts": session.substituted_fonts(),
    }))
}

/// 글이 쓰는 글꼴과 그 글꼴로 쓴 글자 하나, 그 글자가 든 첫 글
struct Use<'a> {
    face: &'a FontFace,
    c: char,
    path: ParagraphPath,
    range: Range<usize>,
}

/// 글이 쓰는 글꼴마다 처음 쓴 곳
///
/// 성진: 한글, 영문·숫자, 한자만 본다. 기호와 일어의 언어 칸은 `layout`만 알아서, 그 칸에만 쓴 글꼴은 여기 나오지 않는다. `layout`이 문단의 글꼴을 공개하면 그것을 쓴다.
fn faces_in_use(document: &Document) -> Vec<Use<'_>> {
    let styles = &document.styles;
    let mut out: Vec<Use<'_>> = vec![];
    for (path, paragraph) in document.every_paragraph() {
        for (range, shape) in paragraph.shapes_in(0..paragraph.len()) {
            let Some(shape) = styles.char_shape(shape) else {
                continue;
            };
            let mut seen = [false; 3];
            for c in char::decode_utf16(paragraph.units()[range.clone()].iter().copied()).filter_map(Result::ok) {
                let (script, at) = match c {
                    '가'..='힣' => (Script::Hangul, 0),
                    _ if c.is_ascii_alphanumeric() => (Script::Latin, 1),
                    '\u{4e00}'..='\u{9fff}' => (Script::Hanja, 2),
                    _ => continue,
                };
                if std::mem::replace(&mut seen[at], true) {
                    continue;
                }
                let face = styles.fonts[script].get(usize::from(shape.font[script]));
                let Some(face) = face.filter(|face| !out.iter().any(|own| own.face == *face)) else {
                    continue;
                };
                out.push(Use {
                    face,
                    c,
                    path: path.clone(),
                    range: range.clone(),
                });
            }
        }
    }
    out
}

/// 그 이름의 글꼴로 그려지는가. 이름을 모르는 글꼴과 모든 글자가 같은 파일로 그려지면 없는 것이다.
fn is_installed(fonts: &Fonts, name: &str) -> bool {
    // 대신 쓸 글꼴을 고르는 데 이름이 끼어들지 않게 한다.
    let with = |name, c| {
        let request = Request {
            name,
            widths: Widths::Default,
            ..Request::default()
        };
        drawn_with(fonts, request, c)
    };
    let plain = |name: &str| name.replace([' ', '-'], "").to_lowercase();
    ['가', 'A', '漢'].into_iter().any(|c| {
        let own = with(name, c);
        // 대신 쓰는 글꼴의 이름을 문서가 그대로 적었을 수도 있다.
        let same_name = own
            .as_ref()
            .is_some_and(|own| !name.is_empty() && plain(own).starts_with(&plain(name)));
        own != with("", c) || same_name
    })
}

fn drawn_with(fonts: &Fonts, request: Request<'_>, c: char) -> Option<String> {
    let drawing = fonts.drawing(fonts.face(request), c)?;
    Some(fonts.file(drawing.file).name().to_owned())
}

fn kind(own: style::FontKind) -> FontKind {
    match own {
        style::FontKind::Unknown => FontKind::Unknown,
        style::FontKind::TrueType => FontKind::TrueType,
        style::FontKind::Hancom => FontKind::Hancom,
    }
}
