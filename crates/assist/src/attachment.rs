//! 부탁에 붙인 자료. 붙이는 순간 사람이 고른 파일만 읽는다. AI는 이름으로만 부른다.

use crate::tools::{Answer, view_of};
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
    pub(crate) content: Arc<Content>,
}

pub(crate) enum Content {
    Picture {
        kind: &'static str,
        base64: String,
    },
    Text(Vec<char>),
    /// 읽으려면 배치해야 해서 잠근다.
    Document(Box<Mutex<Session>>),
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
        if path.metadata()?.len() > LARGEST {
            return Err(AttachError::Large);
        }
        let name = composed(&path.file_name().unwrap_or_default().to_string_lossy());
        let ending = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        if ["hwp", "hwpx"].contains(&&ending[..]) {
            let content = Content::Document(Box::new(Mutex::new(Session::open(path, None, fonts.clone())?)));
            return Ok(Attachment {
                name,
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
            content: Arc::new(Content::Text(text.chars().collect())),
        }
    }

    pub(crate) fn is_called(&self, name: &str) -> bool {
        self.name == composed(name)
    }

    pub fn is_picture(&self) -> bool {
        matches!(*self.content, Content::Picture { .. })
    }

    /// 부탁의 글에 적을 한 줄
    pub(crate) fn told(&self) -> String {
        match &*self.content {
            Content::Picture { kind: "image/webp", .. } => format!(
                "{}: 그림. 이 부탁과 함께 보인다. WebP라 문서에는 넣을 수 없다",
                self.name
            ),
            Content::Picture { .. } => format!(
                "{}: 그림. 이 부탁과 함께 보인다. 문서에 넣으려면 picture.insert의 file에 이 이름을 적는다",
                self.name
            ),
            Content::Text(own) => format!("{}: 글 {}자. read의 view: attachment로 읽는다", self.name, own.len()),
            Content::Document(_) => format!(
                "{}: 다른 한글 문서. read의 view: attachment로 읽는다. 읽기만 된다",
                self.name
            ),
        }
    }

    pub(crate) fn read(&self, find: Option<&str>, next: Option<&str>) -> Result<String, Answer> {
        match &*self.content {
            Content::Picture { .. } => Err(Answer::error("그림이라 읽을 글이 없다. 부탁과 함께 보인 그림을 본다")),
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
            }
            Content::Text(own) => {
                let start: usize = next
                    .map_or(Ok(0), str::parse)
                    .map_err(|_| Answer::error("next에는 앞 결과의 next를 그대로 적는다"))?;
                if let Some(find) = find {
                    let all: String = own.iter().collect();
                    let lines: Vec<&str> = all.lines().filter(|line| line.contains(find)).collect();
                    let told: String = lines.join("\n").chars().take(ROOM).collect();
                    return Ok(format!("('{find}'이 든 줄 {}개)\n{told}", lines.len()));
                }
                let end = start.saturating_add(ROOM).min(own.len());
                let text: String = own.get(start..end).unwrap_or(&[]).iter().collect();
                let more = if end < own.len() {
                    format!("({}자 가운데 {end}자까지. 이어 읽으려면 next: {end})\n", own.len())
                } else {
                    String::new()
                };
                Ok(more + &text)
            }
        }
    }
}

/// Mac의 파일 이름은 자모로 풀려 있기도 하다. AI는 모아 적으므로 여기서 모아 둔다.
fn composed(name: &str) -> String {
    name.nfc().collect()
}

/// UTF-8과 UTF-16이나, Windows와 엑셀이 만드는 CP949. 어느 것도 아니면 깨진 글을 붙이지 않는다.
fn readable(bytes: &[u8]) -> Option<String> {
    let (text, _, is_broken) = UTF_8.decode(bytes);
    if !is_broken {
        return Some(text.into_owned());
    }
    let (text, _, is_broken) = EUC_KR.decode(bytes);
    (!is_broken).then(|| text.into_owned())
}

fn picture_kind(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}
