//! 부탁에 붙인 자료. 붙이는 순간 사람이 고른 파일만 읽는다. AI는 이름으로만 부른다.

use crate::tools::{Answer, Picture, view_of};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use doocom_engine::{OpenError, Part, Session, View};
use doocom_fonts::Fonts;
use encoding_rs::{EUC_KR, UTF_8};
use std::{
    path::Path,
    sync::{Arc, Mutex, PoisonError},
};
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;

/// 한 번에 읽어 줄 글자 수
const ROOM: usize = 16_000;
/// 이보다 큰 파일은 붙이지 않는다. 그림은 부탁과 함께 통째로 보낸다.
const LARGEST: u64 = 20 << 20;

#[derive(Clone)]
pub struct Attachment {
    /// 파일의 이름. 같은 이름이 둘이면 부르는 쪽이 다르게 짓는다.
    pub name: String,
    /// 쥐고 있는 바이트 수. 글을 뽑아 붙인 PDF는 그 글의 크기다.
    pub size: u64,
    pub(crate) content: Arc<Content>,
}

pub(crate) enum Content {
    Picture {
        kind: &'static str,
        base64: String,
    },
    Text(String),
    /// 읽으려면 배치해야 해서 잠근다.
    Document(Box<Mutex<Session>>),
}

/// 자료에서 읽은 것
pub(crate) enum Read {
    Text(String),
    Picture(Picture),
}

#[derive(Debug, Error)]
pub enum AttachError {
    #[error("파일을 읽지 못했다: {0}")]
    Io(#[from] std::io::Error),
    #[error("20MB보다 큰 파일은 붙일 수 없다")]
    Large,
    #[error("붙일 수 없는 파일이다. hwp, hwpx, PDF, 그림(PNG, JPEG, GIF, WebP), 글로 된 파일을 붙일 수 있다")]
    Unknown,
    #[error("{0}")]
    Document(#[from] OpenError),
}

impl Attachment {
    /// 파일 하나를 읽는다. PDF의 글은 화면 쪽이 뽑아 `text`로 준다.
    pub fn open(path: &Path, fonts: &Fonts) -> Result<Attachment, AttachError> {
        let size = path.metadata()?.len();
        if size > LARGEST {
            return Err(AttachError::Large);
        }
        let name = composed(&path.file_name().unwrap_or_default().to_string_lossy());
        let ending = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        if ["hwp", "hwpx"].contains(&&ending[..]) {
            let content = Content::Document(Box::new(Mutex::new(Session::open(path, None, fonts.clone())?)));
            return Ok(Attachment {
                name,
                size,
                content: Arc::new(content),
            });
        }
        let bytes = std::fs::read(path)?;
        if let Some(kind) = picture_kind(&bytes) {
            let content = Content::Picture {
                kind,
                base64: STANDARD.encode(&bytes),
            };
            return Ok(Attachment {
                name,
                size,
                content: Arc::new(content),
            });
        }
        // 글인지는 이름이 아니라 내용으로 가린다. UTF-16이 아니면 글에는 0이 없다.
        let is_wide = bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]);
        if bytes.contains(&0) && !is_wide || ending == "pdf" {
            return Err(AttachError::Unknown);
        }
        let text = readable(&bytes).ok_or(AttachError::Unknown)?;
        Ok(Attachment::text(name, &text))
    }

    /// 이미 뽑은 글
    pub fn text(name: String, text: &str) -> Attachment {
        Attachment {
            name: composed(&name),
            size: text.len() as u64,
            content: Arc::new(Content::Text(text.to_owned())),
        }
    }

    pub(crate) fn is_called(&self, name: &str) -> bool {
        self.name == composed(name)
    }

    /// 이름이 같은 다른 것이 아니라 바로 그 자료인가
    pub(crate) fn is_same(&self, other: &Attachment) -> bool {
        Arc::ptr_eq(&self.content, &other.content)
    }

    pub fn is_picture(&self) -> bool {
        matches!(*self.content, Content::Picture { .. })
    }

    /// 부탁의 글에 적을 한 줄. `is_new`면 이번 부탁에 붙인 것이다. 그림은 붙인 부탁과만 함께 간다.
    pub(crate) fn told(&self, is_new: bool) -> String {
        let seen = match is_new {
            true => "이 부탁과 함께 보인다",
            false => "이 부탁에는 다시 보내지 않았다. 다시 보려면 read의 view: attachment로 부른다",
        };
        match &*self.content {
            Content::Picture { kind: "image/webp", .. } => {
                format!("{}: 그림. {seen}. WebP라 문서에는 넣을 수 없다", self.name)
            }
            Content::Picture { .. } => format!(
                "{}: 그림. {seen}. 문서에 넣으려면 picture.insert의 file에 이 이름을 적는다",
                self.name
            ),
            Content::Text(own) => format!(
                "{}: 글 {}자. read의 view: attachment로 읽는다",
                self.name,
                own.chars().count()
            ),
            Content::Document(_) => format!(
                "{}: 다른 한글 문서. read의 view: attachment로 읽는다. 읽기만 된다",
                self.name
            ),
        }
    }

    /// 글이면 그 글, 그림이면 그 그림. 다른 AI로 바꿨거나 프로세스가 새로 떴으면 앞에서 보낸 그림을 본 적이 없다.
    pub(crate) fn read(&self, find: Option<&str>, next: Option<&str>) -> Result<Read, Answer> {
        match &*self.content {
            Content::Picture { kind, base64 } => Ok(Read::Picture(Picture {
                kind: (*kind).to_owned(),
                data: base64.clone(),
            })),
            Content::Document(own) => {
                let view = View {
                    query: find.map(str::to_owned),
                    cursor: next.map(str::to_owned),
                    ..View::default()
                };
                view_of(
                    &mut *own.lock().unwrap_or_else(PoisonError::into_inner),
                    Part::Lines,
                    &view,
                )
                .map(Read::Text)
            }
            Content::Text(own) => told_text(own, find, next).map(|(told, _)| Read::Text(told)),
        }
    }
}

/// 긴 글을 나누어 주거나, 이 말이 든 줄만 준다. `next`는 앞에서 준 글자 수다. 자료의 글이 하나라도 실렸는지도 준다.
pub(crate) fn told_text(own: &str, find: Option<&str>, next: Option<&str>) -> Result<(String, bool), Answer> {
    let start: usize = next
        .map_or(Ok(0), str::parse)
        .map_err(|_| Answer::error("next에는 앞 결과의 next를 그대로 적는다"))?;
    if let Some(find) = find {
        let lines: Vec<&str> = own.lines().filter(|line| line.contains(find)).collect();
        let told: String = lines.join("\n").chars().take(ROOM).collect();
        return Ok((
            format!("('{find}'이 든 줄 {}개)\n{told}", lines.len()),
            !told.is_empty(),
        ));
    }
    let text: String = own.chars().skip(start).take(ROOM).collect();
    let (count, end) = (own.chars().count(), start.saturating_add(ROOM));
    let more = match end < count {
        true => format!("({count}자 가운데 {end}자까지. 이어 읽으려면 next: {end})\n"),
        false => String::new(),
    };
    let is_there = !text.trim().is_empty();
    Ok((more + &text, is_there))
}

/// Mac의 파일 이름은 자모로 풀려 있기도 하다. AI는 모아 적으므로 여기서 모아 둔다. 이름에 줄바꿈이 들면 부탁의 글에서 다른 줄이 되어 지시처럼 보일 수 있으므로 빈칸으로 바꾼다.
pub(crate) fn composed(name: &str) -> String {
    name.nfc().map(|own| if own.is_control() { ' ' } else { own }).collect()
}

/// UTF-8과 UTF-16이나, Windows와 엑셀이 만드는 CP949. 어느 것도 아니면 깨진 글을 붙이지 않는다.
pub(crate) fn readable(bytes: &[u8]) -> Option<String> {
    let (text, _, is_broken) = UTF_8.decode(bytes);
    if !is_broken {
        return Some(text.into_owned());
    }
    let (text, _, is_broken) = EUC_KR.decode(bytes);
    (!is_broken).then(|| text.into_owned())
}

pub(crate) fn picture_kind(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}
