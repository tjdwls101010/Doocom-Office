use crate::{
    face::{Data, FontError, FontFile, GlyphId},
    similar::{is_drawn, similar},
    stand_in::stand_in,
    table::{self, Table, normalized},
};
use std::{
    collections::HashMap,
    fmt,
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
};

/// 문서에 적힌 글꼴의 종류
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FontKind {
    #[default]
    Unknown,
    TrueType,
    /// 한글이 갖고 다니는 글꼴(HFT)
    Hancom,
}

/// 문서가 바라는 글꼴
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Request<'a> {
    pub name: &'a str,
    pub kind: FontKind,
    /// 그 글꼴이 없을 때 쓰라고 문서가 적어 둔 글꼴
    pub substitute: Option<(&'a str, FontKind)>,
    pub bold: bool,
    pub widths: Widths,
}

/// 문서의 글꼴을 어느 폭으로 잴 것인가. 문서를 저장한 컴퓨터에 무엇이 있었는지에 따라 다르다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Widths {
    /// 파일에 적힌 것으로 고른다.
    #[default]
    ByRule,
    TrueType,
    Hancom,
    /// 문서가 적어 둔 대체 글꼴
    Substitute,
    /// 한글이 없는 글꼴 대신 쓰는 한컴바탕
    Default,
}

/// 고른 글꼴. 같은 `Fonts`에서만 뜻이 있다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FaceId(usize);

/// 글자를 그리는 파일. 같은 `Fonts`에서만 뜻이 있다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileId(usize);

/// 글자가 차지하는 폭
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Advance {
    /// em에 대한 비율
    pub em: f64,
    /// 글꼴의 실제 폭을 안다. 아니면 비슷한 글자로 짐작한 것이다.
    pub known: bool,
    /// 굵게 하면 넓어진다. 한글의 HFT는 굵은 글꼴이 따로 없어 획을 덧그리고 그만큼 넓힌다. 영문 HFT(`HCI …`)는 넓히지 않는다.
    pub widens_when_bold: bool,
}

/// 글자를 그리는 방법
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawing {
    pub file: FileId,
    pub glyph: GlyphId,
    /// 그 글꼴에서의 폭(em에 대한 비율). 문서의 글꼴 대신 쓰는 것이면 차지하는 폭과 다르다.
    pub em: f64,
    /// 파일이 이미 굵은 글꼴이다.
    pub bold: bool,
}

/// 문서를 재고 그리는 데 쓰는 글꼴 모두. 복제해도 내용은 공유한다.
///
/// 폭과 모양을 따로 고른다. 폭은 문서의 글꼴이 이 Mac에 없어도 표에서 찾아, 어느 Mac에서 열든 줄이 같은 자리에서 나뉜다. 모양은 있는 글꼴로 그린다.
#[derive(Clone)]
pub struct Fonts(Arc<Library>);

struct Library {
    /// 모든 글자에 쓰는 글꼴 하나. 시험과 `DOOCOM_FONT`에서만 있다.
    only: Option<FontFile>,
    state: Mutex<State>,
}

/// `Request`를 기억하는 꼴
type Key = (String, FontKind, Option<(String, FontKind)>, bool, Widths);

#[derive(Default)]
struct State {
    faces: Vec<Face>,
    known: HashMap<Key, FaceId>,
    files: Vec<FontFile>,
    /// 이름과 굵기로 찾은 파일. 없는 것도 기억한다.
    installed: HashMap<(String, bool), Option<FileId>>,
    /// 어느 글꼴에도 없어 시스템에 물어본 글자
    asked: HashMap<char, Option<FileId>>,
    symbols: Option<FileId>,
    inks: HashMap<(FileId, GlyphId), Option<(f64, f64)>>,
}

/// 고른 글꼴 하나
struct Face {
    /// 폭을 재는 표의 글꼴. 표가 모르는 글꼴이면 없다.
    table: Option<&'static table::Face>,
    /// 표에 없을 때 폭을 재는, 설치된 글꼴
    file: Option<FileId>,
    /// 문서의 글꼴과, 문서가 적어 둔 대체 글꼴. 그릴 글꼴을 찾는 차례이고, 참이면 이미 굵은 것이다.
    shapes: Vec<(FileId, bool)>,
    /// 그 글꼴들에 없는 글자를 그릴 비슷한 글꼴
    letters: Vec<(FileId, bool)>,
    latin: Vec<(FileId, bool)>,
    symbols: Vec<(FileId, bool)>,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| Table::parse(include_str!("../data/widths.txt")).unwrap_or_default());

/// 없는 글꼴을 재는 글꼴. 한글은 한글 글꼴이 없으면 이것으로 바꾼다.
const DEFAULT: &str = "한컴바탕";
/// Segoe UI Emoji의 폭. 한글의 PDF에 1/1000로 내려 적힌 값이다.
const EMOJI: f64 = 1.373;
const SYMBOLS: &str = "Wingdings";

impl fmt::Debug for Fonts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Fonts({} files)", self.state().files.len())
    }
}

impl Fonts {
    /// 이 컴퓨터에 있는 글꼴. 환경 변수 `DOOCOM_FONT`에 글꼴 파일을 적으면 그것 하나로 재고 그린다.
    pub fn installed() -> Result<Fonts, FontError> {
        if let Some(path) = std::env::var_os("DOOCOM_FONT") {
            let failed = |error| FontError(format!("{}: {error}", path.display()));
            return Fonts::from_file(std::fs::read(&path).map_err(failed)?.into(), 0);
        }
        Ok(Fonts::with(None))
    }

    /// 글꼴 하나로 모든 글자를 재고 그린다. `index`는 여러 글꼴이 든 파일(.ttc)에서 몇 번째인가다.
    pub fn from_file(data: Arc<[u8]>, index: u32) -> Result<Fonts, FontError> {
        Ok(Fonts::with(Some(FontFile::new(Data::Loaded(data), index, None)?)))
    }

    fn with(only: Option<FontFile>) -> Fonts {
        let state = State {
            files: only.iter().cloned().collect(),
            ..State::default()
        };
        Fonts(Arc::new(Library {
            only,
            state: Mutex::new(state),
        }))
    }

    /// 기억해 둔 것일 뿐이라, 다른 스레드가 쓰다가 죽었어도 그대로 쓴다.
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 문서의 글꼴 대신 쓸 것을 고른다.
    pub fn face(&self, request: Request) -> FaceId {
        let mut state = self.state();
        let substitute = request.substitute.map(|(name, kind)| (name.to_owned(), kind));
        let key = (
            request.name.to_owned(),
            request.kind,
            substitute,
            request.bold,
            request.widths,
        );
        if let Some(known) = state.known.get(&key) {
            return *known;
        }
        let face = match self.0.only {
            Some(_) => Face {
                table: None,
                file: Some(FileId(0)),
                shapes: vec![(FileId(0), false)],
                letters: vec![],
                latin: vec![],
                symbols: vec![],
            },
            None => state.choose(request),
        };
        let id = FaceId(state.faces.len());
        state.faces.push(face);
        state.known.insert(key, id);
        id
    }

    /// 이 글꼴을 재는 서로 다른 방법. 규칙대로 고른 것이 맨 앞이다.
    pub fn readings(&self, request: Request) -> Vec<Widths> {
        if self.0.only.is_some() {
            return vec![Widths::ByRule];
        }
        let all = [
            Widths::ByRule,
            Widths::TrueType,
            Widths::Hancom,
            Widths::Substitute,
            Widths::Default,
        ];
        let mut out: Vec<(Widths, *const table::Face)> = vec![];
        for widths in all {
            let Some(own) = widths_of(Request { widths, ..request }) else {
                continue;
            };
            if !out.iter().any(|(_, known)| std::ptr::eq(*known, own)) {
                out.push((widths, own));
            }
        }
        out.into_iter().map(|(widths, _)| widths).collect()
    }

    pub fn advance(&self, face: FaceId, c: char) -> Advance {
        let state = self.state();
        let own = &state.faces[face.0];
        let known = |em, widens_when_bold| Advance {
            em,
            known: true,
            widens_when_bold,
        };
        if let Some((em, from)) = own.table.and_then(|table| TABLE.width(table, c)) {
            return known(em, from.hancom && !from.name.starts_with("HCI "));
        }
        let symbols = state.symbols.filter(|_| is_symbol(c));
        let default = TABLE
            .find(DEFAULT, false)
            .filter(|_| self.0.only.is_none() && own.table.is_none());
        let files = [own.file, symbols].into_iter().flatten();
        let measured = files
            .filter_map(|file| state.files[file.0].glyph(c))
            .map(|(_, em)| em)
            .next();
        if let Some(em) = measured.or_else(|| Some(TABLE.width(default?, c)?.0)) {
            return known(em, false);
        }
        // 규칙 "이모지의 폭": 한글은 글꼴에 없는 이모지를 Segoe UI Emoji로 찍는다. 그 글꼴의 이모지는 폭이 모두 같다.
        if ('\u{1f300}'..='\u{1faff}').contains(&c) {
            return Advance {
                em: EMOJI,
                known: false,
                widens_when_bold: false,
            };
        }
        // 무엇인지 모르는 글자는 전각으로 본다.
        let guess = own.table.or(default).and_then(|table| table.guess(c));
        Advance {
            em: guess.unwrap_or(1.0),
            known: false,
            widens_when_bold: false,
        }
    }

    /// 어느 글꼴에도 없는 글자는 `None`이다. 한글만 쓰는 문자는 같은 모양의 표준 문자로 그린다.
    pub fn drawing(&self, face: FaceId, c: char) -> Option<Drawing> {
        self.own_drawing(face, c)
            .or_else(|| self.own_drawing(face, stand_in(c)?))
    }

    /// 글리프에서 잉크가 시작하고 끝나는 가로 자리(em에 대한 비율). 잉크가 없으면 `None`이다.
    pub fn ink(&self, drawing: &Drawing) -> Option<(f64, f64)> {
        let mut state = self.state();
        let key = (drawing.file, drawing.glyph);
        if let Some(known) = state.inks.get(&key) {
            return *known;
        }
        let ink = state.files[drawing.file.0].ink(drawing.glyph);
        state.inks.insert(key, ink);
        ink
    }

    fn own_drawing(&self, face: FaceId, c: char) -> Option<Drawing> {
        let mut state = self.state();
        let symbols = state.symbols.filter(|_| is_symbol(c)).map(|file| (file, false));
        let own = &state.faces[face.0];
        let nearer: &[(FileId, bool)] = match c {
            _ if c.is_ascii_alphanumeric() => &own.latin,
            _ if is_drawn(c) => &own.symbols,
            _ => &[],
        };
        let shapes = symbols.iter().chain(&own.shapes).chain(nearer).chain(&own.letters);
        let own = shapes.into_iter().find_map(|(file, bold)| {
            let (glyph, em) = state.files[file.0].glyph(c)?;
            Some(Drawing {
                file: *file,
                glyph,
                em,
                bold: *bold,
            })
        });
        if own.is_some() || self.0.only.is_some() {
            return own;
        }
        let file = state.ask_system(c)?;
        let (glyph, em) = state.files[file.0].glyph(c)?;
        Some(Drawing {
            file,
            glyph,
            em,
            bold: false,
        })
    }

    pub fn file(&self, id: FileId) -> FontFile {
        self.state().files[id.0].clone()
    }
}

impl State {
    fn choose(&mut self, request: Request) -> Face {
        let substitute = request.substitute.filter(|(name, _)| !name.is_empty());
        let table = widths_of(request);
        // 표가 모르는 글꼴도 이 Mac에 있으면 그것으로 잰다.
        let file = if table.is_none() {
            self.find(request.name, false)
        } else {
            None
        };
        if self.symbols.is_none() {
            self.symbols = self.find(SYMBOLS, false);
        }
        let mut shapes = vec![];
        let names = [Some(request.name), substitute.map(|(name, _)| name)];
        for name in names.into_iter().flatten() {
            let bold = if request.bold { self.find(name, true) } else { None };
            shapes.extend(bold.map(|file| (file, true)));
            shapes.extend(self.find(name, false).map(|file| (file, false)));
        }
        // 한글도 그 글꼴이 없어 다른 것으로 쟀으면, 그린 것도 그 글꼴이다.
        let looks = match request.widths {
            Widths::Default => DEFAULT,
            Widths::Substitute => substitute.map_or(request.name, |(name, _)| name),
            _ => request.name,
        };
        let similar = similar(looks, request.bold);
        let mut found = |names: Vec<(&str, bool)>| {
            let found = names
                .into_iter()
                .filter_map(|(name, bold)| Some((self.find(name, false)?, bold)));
            found.collect()
        };
        Face {
            table,
            file,
            shapes,
            letters: found(similar.letters),
            latin: found(similar.latin),
            symbols: found(similar.symbols),
        }
    }

    fn find(&mut self, name: &str, bold: bool) -> Option<FileId> {
        let key = (normalized(name), bold);
        if let Some(known) = self.installed.get(&key) {
            return *known;
        }
        let found = installed(&key.0, bold).map(|file| self.add(file));
        self.installed.insert(key, found);
        found
    }

    fn add(&mut self, file: FontFile) -> FileId {
        let same = |own: &FontFile| own.path() == file.path() && own.name() == file.name();
        let at = self.files.iter().position(same).unwrap_or(self.files.len());
        if at == self.files.len() {
            self.files.push(file);
        }
        FileId(at)
    }

    fn ask_system(&mut self, c: char) -> Option<FileId> {
        if let Some(known) = self.asked.get(&c) {
            return *known;
        }
        let found = for_character(c).map(|file| self.add(file));
        self.asked.insert(c, found);
        found
    }
}

fn widths_of(request: Request) -> Option<&'static table::Face> {
    let hancom = |kind: FontKind| kind == FontKind::Hancom;
    let substitute = request.substitute.filter(|(name, _)| !name.is_empty());
    let substitute = substitute.map(|(name, kind)| (name, hancom(kind)));
    match request.widths {
        Widths::ByRule => TABLE.choose(request.name, hancom(request.kind), substitute),
        Widths::TrueType => TABLE.find(request.name, false),
        Widths::Hancom => TABLE.find(request.name, true),
        Widths::Substitute => substitute.and_then(|(name, hancom)| TABLE.find_any(name, hancom)),
        Widths::Default => TABLE.find(DEFAULT, false),
    }
}

/// 기호 글꼴의 자리에 적힌 글자. 어느 글꼴이 지정돼 있든 Wingdings로 재고 그린다.
fn is_symbol(c: char) -> bool {
    ('\u{f020}'..='\u{f0ff}').contains(&c)
}

#[cfg(target_os = "macos")]
fn installed(name: &str, bold: bool) -> Option<FontFile> {
    crate::installed::by_name(name, bold)?.ok()
}

#[cfg(target_os = "macos")]
use crate::installed::for_character;

/// 다른 운영체제에는 앱이 없다. 폭은 표로 재고 모양은 그리지 않는다.
#[cfg(not(target_os = "macos"))]
fn installed(_: &str, _: bool) -> Option<FontFile> {
    None
}

#[cfg(not(target_os = "macos"))]
fn for_character(_: char) -> Option<FontFile> {
    None
}
