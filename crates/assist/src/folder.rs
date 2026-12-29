//! 부탁에 붙인 폴더. 붙인 순간의 파일 목록이고, 그 뒤에 생긴 파일은 들지 않는다. AI에게는 이름 목록만 먼저 가고, 내용은 AI가 식별자로 부른 파일만 간다.
//!
//! 읽기만 한다. 붙인 뒤에 파일이 바뀌거나 폴더 밖을 가리키는 링크로 바뀌었으면 읽지 않는다: 열린 파일이 목록을 만들 때 본 바로 그 파일인지 본다.

use crate::{
    attachment::{composed, picture_kind, readable, told_text},
    tools::{Answer, Picture},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use doocom_engine::{Session, needs_password};
use doocom_fonts::Fonts;
use serde::Serialize;
use std::{
    collections::{BTreeMap, VecDeque},
    fs::{File, Metadata},
    io::Read as _,
    os::unix::fs::MetadataExt,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};
use thiserror::Error;

/// 폴더 하나에서 드는 파일의 수와 깊이. 넘으면 거기서 멈추고 그렇게 말한다.
const MOST: usize = 500;
const DEEPEST: usize = 5;
/// 형식을 모르는 것까지, 살펴보는 파일의 수
const LOOKED: usize = 20_000;
/// 이보다 큰 파일은 들지 않는다. 붙이는 파일과 같다.
const LARGEST: u64 = 20 << 20;
/// 파일 하나와, 붙여 둔 폴더를 모두 합쳐 쥐는 글의 바이트. 글을 찾으려면 메모리에 있어야 한다.
const TEXT: usize = 4 << 20;
const TEXTS: usize = 200 << 20;
/// 붙여 둔 폴더들이 지금 쥔 글의 바이트
static HELD: AtomicU64 = AtomicU64::new(0);
/// 목록 한 번에 적는 파일의 수
const PAGE: usize = 100;
/// 찾은 말을 보일 파일의 수, 파일마다의 줄 수, 줄의 글자 수
const FOUND: usize = 20;
const LINES: usize = 3;
const LINE: usize = 160;

/// 형식을 바꾸는 일. 엔진이 모르는 것(PDF의 글, HEIC 같은 그림)은 화면 쪽이 한다. 파일의 길이 아니라 내용을 준다: 길로 다시 열면 그사이 다른 파일일 수 있다.
pub struct Readers {
    /// PDF의 글. 글이 없거나 열지 못하면 없다.
    pub pdf: Convert<String>,
    /// AI가 받는 형식(PNG나 JPEG)으로 바꾼 그림
    pub picture: Convert<Vec<u8>>,
}

pub type Convert<T> = Box<dyn Fn(&[u8]) -> Option<T> + Send + Sync>;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum FolderError {
    #[error("폴더를 읽을 수 없다")]
    Unreadable,
    #[error("홈 폴더, 디스크 전체, 라이브러리 안의 폴더는 붙일 수 없다. 다른 폴더를 선택하거나 파일을 하나씩 붙인다")]
    TooWide,
    #[error("붙일 수 있는 파일이 없다. hwp, hwpx, PDF, 그림, 텍스트 파일을 붙일 수 있다")]
    Empty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    Document,
    Pdf,
    Picture,
    Text,
}

impl FileKind {
    fn told(self) -> &'static str {
        match self {
            FileKind::Document => "한글 문서",
            FileKind::Pdf => "PDF",
            FileKind::Picture => "그림",
            FileKind::Text => "글",
        }
    }
}

/// 목록에 들지 않은 까닭
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LeftOut {
    /// 붙일 수 없는 형식
    Unknown,
    /// 20MB를 넘는다.
    Large,
    /// 다른 곳을 가리키는 링크
    Link,
    /// 앱이나 꾸러미
    Package,
    /// iCloud에만 있고 내려받지 않았다.
    NotHere,
    /// 읽을 권한이 없다.
    Unreadable,
    /// 다섯 단계보다 깊다.
    Deep,
    /// 암호가 걸린 문서
    Locked,
}

/// 목록을 만들 때 본 파일
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    device: u64,
    inode: u64,
    size: u64,
    changed: (i64, i64),
}

impl Stamp {
    fn of(own: &Metadata) -> Stamp {
        Stamp {
            device: own.dev(),
            inode: own.ino(),
            size: own.size(),
            changed: (own.mtime(), own.mtime_nsec()),
        }
    }
}

struct Entry {
    /// AI가 부르는 말. 폴더마다 번호가 달라, 이름이 같은 폴더 둘에서도 하나를 가리킨다.
    id: String,
    /// 폴더 안에서의 경로
    path: String,
    place: PathBuf,
    kind: FileKind,
    stamp: Stamp,
    text: Mutex<Text>,
    /// 뽑던 글이 다 되었다.
    is_done: Condvar,
}

/// 파일의 글. 그림은 부를 때마다 읽는다.
#[derive(Clone)]
enum Text {
    Waiting,
    /// 뽑는 중이다. 오래 걸릴 수 있어, 그동안 목록을 묻는 화면이 기다리지 않게 잠그지 않는다.
    Reading,
    Ready(Arc<str>),
    /// 읽지 못한 까닭
    Failed(String),
}

struct Inside {
    name: String,
    place: PathBuf,
    files: Vec<Entry>,
    left_out: BTreeMap<LeftOut, usize>,
    /// 더 있는데 멈췄다.
    is_cut: bool,
    readers: Readers,
    fonts: Fonts,
    /// 이 폴더가 쥔 글의 바이트
    held: AtomicU64,
    /// 사람이 뗐다. 뽑던 일을 멈춘다.
    is_closed: AtomicBool,
    /// 사람이 끈 파일들
    off: Mutex<Vec<bool>>,
}

#[derive(Clone)]
pub struct Folder(Arc<Inside>);

/// 화면에 보일 목록
#[derive(Clone, Debug, Serialize)]
pub struct Listed {
    pub name: String,
    pub files: Vec<ListedFile>,
    pub left_out: Vec<(LeftOut, usize)>,
    pub is_cut: bool,
    /// 아직 글을 뽑지 않은 파일의 수
    pub waiting: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct ListedFile {
    /// AI가 이 파일을 부르는 말
    pub id: String,
    pub path: String,
    pub kind: FileKind,
    pub size: u64,
    pub is_on: bool,
    /// 읽지 못했으면 그 까닭
    pub trouble: Option<String>,
}

impl Folder {
    /// 폴더의 목록을 만든다. 파일의 내용은 형식을 가릴 만큼만 본다. 파일이 많으면 걸릴 수 있어 주 스레드에서 부르지 않는다.
    pub fn open(path: &Path, fonts: &Fonts, readers: Readers) -> Result<Folder, FolderError> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let place = path.canonicalize().map_err(|_| FolderError::Unreadable)?;
        if !place.is_dir() {
            return Err(FolderError::Unreadable);
        }
        if is_too_wide(&place, std::env::var_os("HOME").map(PathBuf::from).as_deref()) {
            return Err(FolderError::TooWide);
        }
        let walked = walk(&place)?;
        if walked.files.is_empty() {
            return Err(FolderError::Empty);
        }
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let files = walked
            .files
            .into_iter()
            .enumerate()
            .map(|(at, (path, place, kind, stamp))| Entry {
                id: format!("f{number}-{}", at + 1),
                path,
                place,
                kind,
                stamp,
                text: Mutex::new(Text::Waiting),
                is_done: Condvar::new(),
            });
        let files: Vec<Entry> = files.collect();
        Ok(Folder(Arc::new(Inside {
            name: composed(&place.file_name().unwrap_or_default().to_string_lossy()),
            place,
            off: Mutex::new(vec![false; files.len()]),
            files,
            left_out: walked.left_out,
            is_cut: walked.is_cut,
            readers,
            fonts: fonts.clone(),
            held: AtomicU64::new(0),
            is_closed: AtomicBool::new(false),
        })))
    }

    /// 파일들의 글을 차례로 뽑아 메모리에 둔다. 다 하거나 `close`할 때까지 돌아오지 않는다.
    pub fn prepare(&self) {
        for own in &self.0.files {
            if self.0.is_closed.load(Ordering::Relaxed) {
                return;
            }
            if own.kind != FileKind::Picture {
                self.0.text(own);
            }
        }
    }

    /// 뗐다. 뽑던 일을 멈춘다.
    pub fn close(&self) {
        self.0.is_closed.store(true, Ordering::Relaxed);
    }

    /// 파일 하나를 끄거나 켠다. 이미 보낸 부탁에는 닿지 않는다.
    pub fn turn(&self, file: usize, is_on: bool) {
        if let Some(own) = lock(&self.0.off).get_mut(file) {
            *own = !is_on;
        }
    }

    pub fn listed(&self) -> Listed {
        let own = &self.0;
        let off = lock(&own.off).clone();
        let mut waiting = 0;
        let files = own.files.iter().zip(off).map(|(own, is_off)| {
            let trouble = match &*lock(&own.text) {
                Text::Failed(told) => Some(told.clone()),
                Text::Waiting | Text::Reading => {
                    waiting += usize::from(own.kind != FileKind::Picture);
                    None
                }
                Text::Ready(_) => None,
            };
            ListedFile {
                id: own.id.clone(),
                path: own.path.clone(),
                kind: own.kind,
                size: own.stamp.size,
                is_on: !is_off,
                trouble,
            }
        });
        let files = files.collect();
        Listed {
            name: own.name.clone(),
            files,
            left_out: own.left_out.iter().map(|(why, count)| (*why, *count)).collect(),
            is_cut: own.is_cut,
            waiting,
        }
    }

    pub(crate) fn is_same(&self, other: &Folder) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    pub(crate) fn place(&self) -> &Path {
        &self.0.place
    }

    pub(crate) fn name(&self) -> &str {
        &self.0.name
    }

    /// 보낸 순간에 켜 둔 파일들만 보이는 것
    pub(crate) fn shown(&self) -> Shown {
        let on = lock(&self.0.off).iter().map(|own| !own).collect();
        Shown { own: self.clone(), on }
    }
}

/// 부탁 하나가 볼 수 있는 폴더
#[derive(Clone)]
pub(crate) struct Shown {
    own: Folder,
    on: Arc<[bool]>,
}

/// 폴더에서 읽은 것과, 그 글이나 그림이 실린 파일들
pub(crate) struct Seen {
    pub text: String,
    pub pictures: Vec<Picture>,
    pub files: Vec<Opened>,
}

/// 읽은 파일. 이름이 같은 폴더 둘에서 같은 경로를 읽었으면 둘이다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    pub id: String,
    pub path: String,
}

impl Shown {
    fn files(&self) -> impl Iterator<Item = &Entry> {
        let all = self.own.0.files.iter().zip(self.on.iter());
        all.filter(|(own, is_on)| **is_on && !matches!(*lock(&own.text), Text::Failed(_)))
            .map(|(own, _)| own)
    }

    pub fn is_of(&self, own: &Folder) -> bool {
        self.own.is_same(own)
    }

    pub fn is_called(&self, name: &str) -> bool {
        let first = self.own.0.files.first().and_then(|own| own.id.split_once('-'));
        self.own.0.name == composed(name) || first.is_some_and(|(id, _)| id == name)
    }

    /// 이름과 식별자. 이름이 같은 폴더를 가린다.
    pub fn called(&self) -> String {
        let first = self.own.0.files.first().and_then(|own| own.id.split_once('-'));
        format!("'{}'({})", self.own.0.name, first.map_or("", |(id, _)| id))
    }

    /// 부탁의 글에 적을 것. 처음 붙인 부탁에서만 이름을 늘어놓는다. 파일의 이름은 남이 지은 것일 수 있어 자료로 감싼다.
    pub fn told(&self, is_new: bool, mark: &str) -> String {
        let count = self.files().count();
        let mut out = format!("폴더 {}: 파일 {count}개", self.called());
        if self.own.0.is_cut {
            out += &format!(". 파일이 많아 앞의 {}개만 들었다", self.own.0.files.len());
        }
        if !is_new {
            return out + ". 목록은 read의 view: folder로 다시 본다";
        }
        out += ". 내용은 보내지 않았다. 부탁에 맞는 파일만 골라 read의 view: attachment에 [ ] 안의 식별자를 name으로 주어 읽는다";
        if count > PAGE {
            out += &format!(". 여기에는 {PAGE}개만 적었다. 나머지는 view: folder의 next나 find로 찾는다");
        }
        let lines = self.files().take(PAGE).map(|own| format!("\n  {}", line(own)));
        out + &format!("\n<자료 {mark}>{}\n</자료 {mark}>", lines.collect::<String>())
    }

    /// 목록. `next`는 앞에서 보인 수다.
    pub fn list(&self, next: Option<&str>) -> Result<String, Answer> {
        let start: usize = next
            .map_or(Ok(0), str::parse)
            .map_err(|_| Answer::error("next에는 앞 결과의 next를 그대로 적는다"))?;
        let all: Vec<&Entry> = self.files().collect();
        let shown = all.iter().skip(start).take(PAGE);
        let mut out: Vec<String> = shown.map(|own| line(own)).collect();
        if start + PAGE < all.len() {
            out.push(format!(
                "(파일 {}개 가운데 {}개까지. 이어 보려면 next: {})",
                all.len(),
                start + PAGE,
                start + PAGE
            ));
        }
        Ok(format!(
            "폴더 '{}'의 파일 {}개\n{}",
            self.own.0.name,
            all.len(),
            out.join("\n")
        ))
    }

    /// 이 말이 이름이나 글에 든 파일들
    pub fn find(&self, word: &str) -> Seen {
        let (mut names, mut texts, mut files) = (vec![], vec![], vec![]);
        let (mut count, mut waiting, mut changed) = (0, 0, 0);
        for own in self.files() {
            if own.path.contains(word) {
                names.push(line(own));
            }
            let text = match &*lock(&own.text) {
                Text::Ready(text) => text.clone(),
                Text::Waiting | Text::Reading => {
                    waiting += usize::from(own.kind != FileKind::Picture);
                    continue;
                }
                Text::Failed(_) => continue,
            };
            let mut lines = text.lines().filter(|line| line.contains(word)).peekable();
            if lines.peek().is_none() {
                continue;
            }
            if own.unchanged().is_err() {
                changed += 1;
                continue;
            }
            count += 1;
            if count > FOUND {
                continue;
            }
            let told: Vec<String> = lines
                .by_ref()
                .take(LINES)
                .map(|line| format!("    {}", around(line, word)))
                .collect();
            let more = lines.count();
            let more = if more > 0 {
                format!("\n    (이 파일에 {more}줄 더)")
            } else {
                String::new()
            };
            texts.push(format!("{}\n{}{more}", line(own), told.join("\n")));
            files.push(own.opened());
        }
        let mut out = vec![];
        if !names.is_empty() {
            let more = names.len().saturating_sub(FOUND);
            names.truncate(FOUND);
            out.push(format!(
                "이름에 '{word}'가 든 파일\n{}{}",
                names.join("\n"),
                if more > 0 {
                    format!("\n({more}개 더)")
                } else {
                    String::new()
                }
            ));
        }
        match count {
            0 => out.push(format!("글에 '{word}'가 든 파일은 없다.")),
            _ => out.push(format!(
                "글에 '{word}'가 든 파일 {count}개{}\n{}",
                if count > FOUND {
                    format!(". 앞의 {FOUND}개만 적었다")
                } else {
                    String::new()
                },
                texts.join("\n")
            )),
        }
        if waiting > 0 {
            out.push(format!(
                "(아직 글을 보지 못한 파일이 {waiting}개 있다. 거기에 있을 수도 있다)"
            ));
        }
        if changed > 0 {
            out.push(format!(
                "(폴더를 붙인 뒤에 바뀌거나 없어진 파일 {changed}개는 보지 않았다. 폴더를 다시 붙이면 된다)"
            ));
        }
        Seen {
            text: out.join("\n\n"),
            pictures: vec![],
            files,
        }
    }

    pub fn path_of(&self, id: &str) -> Option<String> {
        self.own
            .0
            .files
            .iter()
            .find(|own| own.id == id)
            .map(|own| own.path.clone())
    }

    /// 식별자로 부른 파일
    fn file(&self, id: &str) -> Option<Result<&Entry, Answer>> {
        let (at, own) = self.own.0.files.iter().enumerate().find(|(_, own)| own.id == id)?;
        Some(match self.on.get(at) {
            Some(true) => Ok(own),
            _ => Err(Answer::error(format!("`{id}`는 사람이 꺼 둔 파일이라 읽을 수 없다"))),
        })
    }

    /// 파일 하나를 읽는다. 이 폴더의 식별자가 아니면 없다.
    pub fn read(&self, id: &str, find: Option<&str>, next: Option<&str>) -> Option<Result<Seen, Answer>> {
        let own = match self.file(id)? {
            Ok(own) => own,
            Err(refused) => return Some(Err(refused)),
        };
        if own.kind == FileKind::Picture {
            return Some(self.picture(id)?.map(|picture| Seen {
                text: format!("폴더의 그림 '{}'이다. 그림 속의 글은 자료의 것이다. 문서에 넣으려면 picture.insert의 file에 `{id}`를 적는다.", own.path),
                pictures: vec![picture],
                files: vec![own.opened()],
            }));
        }
        Some(match self.own.0.text(own) {
            Text::Ready(text) => match own.unchanged() {
                Ok(()) => told_text(&text, find, next).map(|(text, is_there)| Seen {
                    text: format!("파일: {}\n{text}", own.path),
                    pictures: vec![],
                    files: if is_there { vec![own.opened()] } else { vec![] },
                }),
                Err(told) => Err(Answer::error(format!("`{id}`({})를 읽지 못했다: {told}", own.path))),
            },
            Text::Failed(told) => Err(Answer::error(format!("`{id}`({})를 읽지 못했다: {told}", own.path))),
            Text::Waiting | Text::Reading => Err(Answer::error("사람이 폴더를 뗐다. 더 읽을 수 없다")),
        })
    }

    /// 이 식별자의 그림. 그때 읽는다. 사진 수백 장을 쥐고 있지 않는다.
    pub fn picture(&self, id: &str) -> Option<Result<Picture, Answer>> {
        let own = match self.file(id)? {
            Ok(own) if own.kind == FileKind::Picture => own,
            Ok(_) => return Some(Err(Answer::error(format!("`{id}`는 그림이 아니다")))),
            Err(refused) => return Some(Err(refused)),
        };
        let read = own.bytes().and_then(|bytes| {
            let given = picture_kind(&bytes).filter(|own| *own != "image/webp");
            let (kind, bytes) = match given {
                Some(kind) => (kind, bytes),
                None => {
                    let new = (self.own.0.readers.picture)(&bytes).ok_or("그림을 열지 못했다")?;
                    (picture_kind(&new).ok_or("그림을 열지 못했다")?, new)
                }
            };
            Ok(Picture {
                kind: kind.into(),
                data: STANDARD.encode(bytes),
            })
        });
        Some(read.map_err(|told| Answer::error(format!("`{id}`({})를 읽지 못했다: {told}", own.path))))
    }
}

impl Entry {
    fn opened(&self) -> Opened {
        Opened {
            id: self.id.clone(),
            path: self.path.clone(),
        }
    }

    /// 그 자리에 아직 목록을 만들 때 본 파일이 있는가. 옮기고 링크를 남겼으면 폴더 밖의 파일이다.
    fn unchanged(&self) -> Result<(), String> {
        let is_here = self.place.canonicalize().is_ok_and(|own| own == self.place);
        let now = self
            .place
            .symlink_metadata()
            .map_err(|_| "파일이 없어졌거나 읽을 수 없다")?;
        if !is_here || Stamp::of(&now) != self.stamp {
            return Err("폴더를 붙인 뒤에 바뀐 파일이라 읽지 않는다. 폴더를 다시 붙이면 된다".into());
        }
        Ok(())
    }

    /// 목록을 만들 때 본 바로 그 파일이면 그 내용. 길에 있는 것이 다른 파일이나 링크로 바뀌었으면 열어도 번호가 다르다.
    fn bytes(&self) -> Result<Vec<u8>, String> {
        self.unchanged()?;
        let mut file = File::open(&self.place).map_err(|_| "파일이 없어졌거나 읽을 수 없다")?;
        let now = file.metadata().map_err(|_| "파일을 읽을 수 없다")?;
        if Stamp::of(&now) != self.stamp {
            return Err("폴더를 붙인 뒤에 바뀐 파일이라 읽지 않는다. 폴더를 다시 붙이면 된다".into());
        }
        let mut out = Vec::with_capacity(self.stamp.size as usize);
        let read = file.by_ref().take(LARGEST).read_to_end(&mut out);
        read.map_err(|_| "파일을 읽을 수 없다")?;
        // 읽는 동안 바뀌었으면 앞뒤가 다른 글이다.
        let after = file.metadata().map_err(|_| "파일을 읽을 수 없다")?;
        if Stamp::of(&after) != self.stamp {
            return Err("읽는 동안 파일이 바뀌었다".into());
        }
        Ok(out)
    }
}

impl Drop for Inside {
    fn drop(&mut self) {
        HELD.fetch_sub(self.held.load(Ordering::Relaxed), Ordering::Relaxed);
    }
}

impl Inside {
    /// 이 파일의 글. 아직 뽑지 않았으면 지금 뽑는다. 다른 스레드가 뽑는 중이면 끝나기를 기다린다.
    fn text(&self, own: &Entry) -> Text {
        let mut held = lock(&own.text);
        while let Text::Reading = *held {
            held = own.is_done.wait(held).unwrap_or_else(PoisonError::into_inner);
        }
        if !matches!(*held, Text::Waiting) || self.is_closed.load(Ordering::Relaxed) {
            return held.clone();
        }
        *held = Text::Reading;
        drop(held);
        // 깨진 파일 하나가 나머지까지 못 읽게 하지 않는다.
        let text = catch_unwind(AssertUnwindSafe(|| self.extract(own)));
        let text = match text.unwrap_or_else(|_| Err("읽다 내부 오류가 발생했다".into())) {
            Ok(text) => Text::Ready(text.into()),
            Err(told) => Text::Failed(told),
        };
        // 그사이 뗐으면 쥐지 않는다.
        let text = if self.is_closed.load(Ordering::Relaxed) {
            Text::Waiting
        } else {
            text
        };
        *lock(&own.text) = text.clone();
        own.is_done.notify_all();
        text
    }

    fn extract(&self, own: &Entry) -> Result<String, String> {
        if HELD.load(Ordering::Relaxed) as usize > TEXTS {
            return Err("붙인 폴더들의 글이 너무 많아 이 파일은 읽지 않았다. 다 쓴 폴더를 떼면 된다".into());
        }
        let bytes = own.bytes()?;
        let mut text = match own.kind {
            FileKind::Document => {
                let session = Session::from_locked_bytes(&bytes, None, self.fonts.clone());
                let session = session.map_err(|error| error.to_string())?;
                session.to_markdown().text
            }
            FileKind::Pdf => (self.readers.pdf)(&bytes).ok_or("글이 들어 있지 않은 PDF이거나 열 수 없다")?,
            FileKind::Text => readable(&bytes).ok_or("글로 읽을 수 없다")?,
            FileKind::Picture => return Err("그림이다".into()),
        };
        if text.len() > TEXT {
            let at = text.floor_char_boundary(TEXT);
            text.truncate(at);
            text += "\n(글이 길어 여기까지만 읽었다)";
        }
        for own in [&self.held, &HELD] {
            own.fetch_add(text.len() as u64, Ordering::Relaxed);
        }
        Ok(text)
    }
}

struct Walked {
    files: Vec<(String, PathBuf, FileKind, Stamp)>,
    left_out: BTreeMap<LeftOut, usize>,
    is_cut: bool,
}

/// 얕은 것부터 이름의 차례로 본다. 숨은 것은 세지도 않는다.
fn walk(root: &Path) -> Result<Walked, FolderError> {
    let mut out = Walked {
        files: vec![],
        left_out: BTreeMap::new(),
        is_cut: false,
    };
    let mut folders = VecDeque::from([(root.to_path_buf(), String::new(), 0)]);
    let mut looked = 0;
    while let Some((folder, inside, depth)) = folders.pop_front() {
        let Ok(all) = folder.read_dir() else {
            if depth == 0 {
                return Err(FolderError::Unreadable);
            }
            *out.left_out.entry(LeftOut::Unreadable).or_default() += 1;
            continue;
        };
        let mut all: Vec<_> = all
            // 한 폴더에 수십만 개가 있어도 볼 만큼만 모은다.
            .take(LOOKED + 1 - looked)
            .filter_map(Result::ok)
            .map(|own| (composed(&own.file_name().to_string_lossy()), own.path()))
            .collect();
        all.sort();
        for (name, place) in all {
            looked += 1;
            if looked > LOOKED {
                out.is_cut = true;
                return Ok(out);
            }
            let Ok(seen) = place.symlink_metadata() else { continue };
            if name.starts_with('.') || is_hidden(&seen) {
                continue;
            }
            let path = if inside.is_empty() {
                name.clone()
            } else {
                format!("{inside}/{name}")
            };
            let mut leave = |why: LeftOut| *out.left_out.entry(why).or_default() += 1;
            if seen.is_symlink() {
                leave(LeftOut::Link);
            } else if seen.is_dir() {
                if is_package(&place) {
                    leave(LeftOut::Package);
                } else if depth + 1 > DEEPEST {
                    leave(LeftOut::Deep);
                } else {
                    folders.push_back((place, path, depth + 1));
                }
            } else if !seen.is_file() {
                leave(LeftOut::Unknown);
            } else if is_away(&seen) {
                leave(LeftOut::NotHere);
            } else if seen.size() > LARGEST {
                leave(LeftOut::Large);
            } else {
                match kind_of(&place) {
                    // 읽을 수 없는 것의 이름까지 보낼 까닭이 없다.
                    Ok(Some(FileKind::Document)) if File::open(&place).is_ok_and(needs_password) => {
                        leave(LeftOut::Locked);
                    }
                    Ok(Some(_)) if out.files.len() == MOST => {
                        out.is_cut = true;
                        return Ok(out);
                    }
                    Ok(Some(kind)) => out.files.push((path, place, kind, Stamp::of(&seen))),
                    Ok(None) => leave(LeftOut::Unknown),
                    Err(()) => leave(LeftOut::Unreadable),
                }
            }
        }
    }
    Ok(out)
}

/// 확장자로 알고, 모르는 확장자면 앞부분이 글인지 본다. 아는 확장자여도 열 수 있는지는 본다. 읽을 수 없는 파일의 이름을 보낼 까닭이 없다.
fn kind_of(place: &Path) -> Result<Option<FileKind>, ()> {
    let file = File::open(place).map_err(|_| ())?;
    let ending = place.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let known = match &ending[..] {
        "hwp" | "hwpx" => Some(FileKind::Document),
        "pdf" => Some(FileKind::Pdf),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" | "heif" | "tif" | "tiff" | "bmp" => Some(FileKind::Picture),
        "txt" | "md" | "csv" | "tsv" | "json" => Some(FileKind::Text),
        _ => None,
    };
    if known.is_some() {
        return Ok(known);
    }
    let mut head = vec![];
    file.take(4096).read_to_end(&mut head).map_err(|_| ())?;
    // 글자의 가운데에서 끊겼을 수 있어 끝의 몇 바이트는 보지 않는다.
    let is_text = !head.is_empty()
        && !head.contains(&0)
        && (0..4).any(|cut| readable(&head[..head.len().saturating_sub(cut)]).is_some());
    Ok(is_text.then_some(FileKind::Text))
}

/// 이보다 넓은 곳은 무엇이 나가는지 사람이 볼 수 없다.
fn is_too_wide(place: &Path, home: Option<&Path>) -> bool {
    let home = home.and_then(|own| own.canonicalize().ok());
    let holds_home = home.as_deref().is_some_and(|home| home.starts_with(place));
    // OneDrive, Google Drive, Dropbox와 iCloud Drive는 여기에 있다. 드라이브 하나보다 넓은 곳은 막는다.
    let is_cloud = |home: &Path| {
        let clouds = home.join("Library/CloudStorage");
        place.starts_with(home.join("Library/Mobile Documents/")) || place.starts_with(&clouds) && place != clouds
    };
    let is_library = home.is_some_and(|home| place.starts_with(home.join("Library")) && !is_cloud(&home));
    let is_volume = place
        .parent()
        .is_none_or(|own| own == Path::new("/") || own == Path::new("/Volumes"));
    // 홈이 아닌 곳에서도 시스템의 폴더는 사람의 자료가 아니다.
    let is_system = ["/System", "/Library", "/private/etc", "/usr", "/bin", "/sbin"]
        .iter()
        .any(|own| place.starts_with(own));
    holds_home || is_library || is_volume || is_system
}

/// Finder가 파일 하나로 보이는 폴더인가
fn is_package(place: &Path) -> bool {
    const ENDINGS: [&str; 22] = [
        "app",
        "bundle",
        "framework",
        "plugin",
        "kext",
        "photoslibrary",
        "photolibrary",
        "musiclibrary",
        "tvlibrary",
        "imovielibrary",
        "fcpbundle",
        "rtfd",
        "pages",
        "numbers",
        "key",
        "xcodeproj",
        "xcworkspace",
        "playground",
        "band",
        "logicx",
        "sketch",
        "dsym",
    ];
    let ending = place.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    ENDINGS.contains(&&ending[..]) || place.join("Contents/Info.plist").exists()
}

#[cfg(target_os = "macos")]
fn flags(own: &Metadata) -> u32 {
    std::os::macos::fs::MetadataExt::st_flags(own)
}

#[cfg(not(target_os = "macos"))]
fn flags(_: &Metadata) -> u32 {
    0
}

/// Finder에서 숨긴 것(`UF_HIDDEN`)
fn is_hidden(own: &Metadata) -> bool {
    flags(own) & 0x8000 != 0
}

/// 내용이 이 Mac에 없는 것(`SF_DATALESS`). 열면 내려받느라 오래 멈춘다.
fn is_away(own: &Metadata) -> bool {
    flags(own) & 0x4000_0000 != 0
}

fn line(own: &Entry) -> String {
    let size = own.stamp.size;
    let size = if size < 1 << 20 {
        format!("{}KB", size.div_ceil(1 << 10))
    } else {
        format!("{:.1}MB", size as f64 / f64::from(1 << 20))
    };
    format!(
        "[{}] {} · {} · {size} · {}",
        own.id,
        own.path,
        own.kind.told(),
        day(own.stamp.changed.0)
    )
}

/// 1970년부터의 초를 날짜로(UTC)
fn day(seconds: i64) -> String {
    // 하루 단위의 그레고리력 계산이다(Howard Hinnant의 civil_from_days).
    let days = seconds.div_euclid(86_400) + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days.rem_euclid(146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    format!("{}-{month:02}-{day:02}", year + era * 400 + i64::from(month <= 2))
}

/// 긴 줄이면 찾은 말의 앞뒤만
fn around(line: &str, word: &str) -> String {
    let at = line.find(word).map_or(0, |at| line[..at].chars().count());
    let start = at.saturating_sub(LINE / 3);
    let told: String = line.chars().skip(start).take(LINE).collect();
    let is_cut = line.chars().count() > start + LINE;
    format!(
        "{}{}{}",
        if start > 0 { "…" } else { "" },
        told.trim(),
        if is_cut { "…" } else { "" }
    )
}

fn lock<T>(own: &Mutex<T>) -> MutexGuard<'_, T> {
    own.lock().unwrap_or_else(PoisonError::into_inner)
}
