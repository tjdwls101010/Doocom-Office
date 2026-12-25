use doocom_model::{
    document::Document,
    paragraph::{Breaks, Control, ControlKind, Inline, Paragraph, has_inline},
    position::ParagraphPath,
    protection::Password,
    save::{self, Inventory, SaveReport},
    source_token::SourceToken,
    stored_layout::{SettledLayout, StoredLayout},
};
use sha2::{Digest, Sha256};
use std::{borrow::Cow, collections::HashMap, path::Path, sync::Arc};
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileFormat {
    Hwp,
    Hwpx,
}

impl FileFormat {
    /// 파일 이름에 붙는 확장자
    pub fn extension(self) -> &'static str {
        match self {
            FileFormat::Hwp => "hwp",
            FileFormat::Hwpx => "hwpx",
        }
    }

    /// 이 이름이 말하는 형식. 다른 확장자거나 확장자가 없으면 `None`이다. 링크면 실제로 쓰이는, 링크가 가리키는 파일의 이름을 본다.
    pub fn of_name(path: &Path) -> Option<Self> {
        let target = path.canonicalize();
        let target = target.as_deref().unwrap_or(path);
        let given = target.extension()?.to_string_lossy().to_lowercase();
        [FileFormat::Hwp, FileFormat::Hwpx]
            .into_iter()
            .find(|own| own.extension() == given)
    }
}

/// 운영체제가 읽기를 막은 까닭과 할 일. 그 밖의 드문 것은 운영체제의 말을 그대로 전한다.
pub(crate) fn unread(error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::NotFound => "파일이 그 자리에 없다".into(),
        std::io::ErrorKind::PermissionDenied => "읽을 권한이 없다. Finder의 정보 창에서 권한을 바꾼다".into(),
        std::io::ErrorKind::IsADirectory => "파일이 아니라 폴더다".into(),
        _ => error.to_string(),
    }
}

#[derive(Debug, Error)]
pub enum OpenError {
    #[error("파일을 읽지 못했다: {}", unread(.0))]
    Io(#[from] std::io::Error),
    #[error("한글 문서(hwp, hwpx)가 아니다")]
    NotHancom,
    #[error("{0} 문서는 아직 열지 못한다. 한컴오피스에서 hwp나 hwpx로 다시 저장하면 열 수 있다")]
    Unsupported(&'static str),
    #[error("암호가 걸린 문서다")]
    Encrypted,
    #[error("암호가 맞지 않는다")]
    WrongPassword,
    #[error("이 문서의 암호 방식은 지원하지 않는다: {0}")]
    UnknownEncryption(String),
    #[error("파일이 손상됐다: {0}")]
    Damaged(String),
}

/// 연 파일의 원본. 형식마다 다른 원본 저장소를 여기서 묶는다. 복제해도 내용은 공유하므로 싸다.
#[derive(Clone)]
pub struct Origin {
    pub format: FileFormat,
    source: Arc<Source>,
    inventory: Arc<Inventory>,
    /// 연 순간의 문단과 한글이 저장한 줄
    stored: Arc<StoredLayout>,
}

enum Source {
    Hwp(Box<doocom_hwp5::Source>),
    Hwpx(Box<doocom_hwpx::Source>),
    /// 파일에서 오지 않은 새 문서
    New,
    /// 다른 형식의 파일에서 온 문서. 그림의 내용만 여기서 꺼내고, 저장은 새 문서처럼 처음부터 쓴다.
    Converted(Arc<Source>),
}

impl Source {
    fn format(&self) -> Option<FileFormat> {
        match self {
            Source::Hwp(_) => Some(FileFormat::Hwp),
            Source::Hwpx(_) => Some(FileFormat::Hwpx),
            Source::New | Source::Converted(_) => None,
        }
    }

    fn resource(&self, token: SourceToken) -> Option<Vec<u8>> {
        match self {
            Source::Hwp(source) => source.resource(token),
            Source::Hwpx(source) => source.resource(token),
            Source::New => None,
            Source::Converted(source) => source.resource(token),
        }
    }
}

pub struct Loaded {
    pub document: Document,
    pub stored_layout: StoredLayout,
    pub origin: Origin,
}

/// 확장자가 아니라 내용으로 형식을 정한다.
pub fn load(bytes: &[u8], password: Option<&Password>) -> Result<Loaded, OpenError> {
    if bytes.starts_with(b"PK") {
        let opened = doocom_hwpx::read_with(bytes, password).map_err(|error| match error {
            doocom_hwpx::ReadError::NotHwpx => OpenError::NotHancom,
            doocom_hwpx::ReadError::Encrypted => OpenError::Encrypted,
            doocom_hwpx::ReadError::WrongPassword => OpenError::WrongPassword,
            doocom_hwpx::ReadError::UnknownEncryption(method) => OpenError::UnknownEncryption(method),
            doocom_hwpx::ReadError::Damaged(reason) => OpenError::Damaged(reason),
        })?;
        let origin = Origin {
            format: FileFormat::Hwpx,
            source: Arc::new(Source::Hwpx(Box::new(opened.source))),
            inventory: Arc::new(opened.inventory),
            stored: Arc::new(opened.stored_layout.clone()),
        };
        return Ok(Loaded {
            document: opened.document,
            stored_layout: opened.stored_layout,
            origin,
        });
    }
    if bytes.starts_with(b"HWP Document File V") {
        return Err(OpenError::Unsupported("한글 3.x"));
    }
    if !bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return Err(OpenError::NotHancom);
    }
    let opened = doocom_hwp5::read_with(bytes, password).map_err(|error| match error {
        doocom_hwp5::ReadError::NotHwp5 => OpenError::NotHancom,
        doocom_hwp5::ReadError::Encrypted => OpenError::Encrypted,
        doocom_hwp5::ReadError::WrongPassword => OpenError::WrongPassword,
        doocom_hwp5::ReadError::UnknownEncryption(method) => OpenError::UnknownEncryption(method),
        doocom_hwp5::ReadError::Damaged(reason) => OpenError::Damaged(reason),
    })?;
    let origin = Origin {
        format: FileFormat::Hwp,
        source: Arc::new(Source::Hwp(Box::new(opened.source))),
        inventory: Arc::new(opened.inventory),
        stored: Arc::new(opened.stored_layout.clone()),
    };
    Ok(Loaded {
        document: opened.document,
        stored_layout: opened.stored_layout,
        origin,
    })
}

impl Origin {
    /// 새 문서. 저장하면 `format`으로 쓴다.
    pub fn new(format: FileFormat) -> Self {
        Origin {
            format,
            source: Arc::new(Source::New),
            inventory: Arc::default(),
            stored: Arc::default(),
        }
    }

    /// 원본에 든 그림이나 OLE 개체의 내용
    pub fn resource(&self, token: SourceToken) -> Option<Vec<u8>> {
        self.source.resource(token)
    }

    /// 이제부터 `format`으로 저장한다. 되돌리기가 가리키는 그림도 꺼낼 수 있게 원본은 계속 들고 있고, 원래 형식으로 돌아오면 다시 원본에 고친 것만 쓴다.
    pub fn convert(&mut self, format: FileFormat) {
        self.source = match &*self.source {
            Source::Converted(source) if source.format() == Some(format) => source.clone(),
            Source::New | Source::Converted(_) => self.source.clone(),
            own if own.format() == Some(format) => self.source.clone(),
            _ => Arc::new(Source::Converted(self.source.clone())),
        };
        self.format = format;
    }

    /// 저장한 바이트. 연 파일과 다른 형식이면 처음부터 새로 쓴다.
    pub fn write(
        &self,
        document: &Document,
        settled: &SettledLayout,
        format: FileFormat,
    ) -> Result<(Vec<u8>, SaveReport), String> {
        let inventory = Some(&*self.inventory);
        match (self.source_for(format), format) {
            (Source::Hwp(source), FileFormat::Hwp) => {
                doocom_hwp5::write(document, settled, Some(source), inventory).map_err(|error| error.to_string())
            }
            (Source::Hwpx(source), FileFormat::Hwpx) => {
                doocom_hwpx::write(document, settled, Some(source), inventory).map_err(|error| error.to_string())
            }
            (source, format) => {
                let settled = &self.with_stored_lines(document, settled);
                let document = save::with_contents(document, |token| source.resource(token));
                match format {
                    FileFormat::Hwp => {
                        doocom_hwp5::write(&document, settled, None, inventory).map_err(|error| error.to_string())
                    }
                    FileFormat::Hwpx => {
                        doocom_hwpx::write(&document, settled, None, inventory).map_err(|error| error.to_string())
                    }
                }
            }
        }
    }

    /// `settled`에는 원본에 있는 것과 달라진 줄만 있다. 새로 쓰는 파일에는 고치지 않은 문단의 저장된 줄도 옮겨야 다시 열었을 때 쪽이 같다.
    fn with_stored_lines(&self, document: &Document, settled: &SettledLayout) -> SettledLayout {
        let opened = self.stored.opened.every_paragraph();
        let opened: HashMap<_, _> = opened.filter_map(|(_, own)| Some((own.source?, own))).collect();
        let mut settled = settled.clone();
        for (path, paragraph) in document.every_paragraph() {
            let kept = paragraph.source.filter(|token| opened.get(token) == Some(&paragraph));
            if let Some(lines) = kept.and_then(|token| self.stored.lines.get(&token)) {
                settled.lines.entry(path).or_insert_with(|| lines.clone());
            }
        }
        settled
    }

    /// `format`으로 쓴 바이트를 다시 읽어 저장하려던 문서와 견준다.
    pub fn check(
        &self,
        written: &[u8],
        expected: &Document,
        report: &SaveReport,
        format: FileFormat,
    ) -> Result<(), String> {
        match self.is_rewritten(format) {
            true => check_rewritten(written, expected, report),
            false => check_saved(written, expected, report),
        }
    }

    /// 이 형식으로 저장하면 원본의 바이트를 두지 않고 처음부터 새로 쓰는가
    fn is_rewritten(&self, format: FileFormat) -> bool {
        self.source_for(format).format() != Some(format)
    }

    /// 이 형식으로 저장할 때 쓸 원본. 형식을 바꿨다가 원래 형식으로 돌아오면 처음의 원본이다.
    fn source_for(&self, format: FileFormat) -> &Source {
        match &*self.source {
            Source::Converted(source) if source.format() == Some(format) => source,
            source => source,
        }
    }
}

/// 내용이 같은 파일인지 알아보는 값. 스크립트의 `rev`도 이것이다.
pub fn revision(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// 저장한 바이트를 다시 읽은 문서가 저장하려던 문서와 같은 뜻인가. 다르면 무엇이 다른지 말한다.
fn check_saved(bytes: &[u8], expected: &Document, report: &SaveReport) -> Result<(), String> {
    let saved = load(bytes, expected.protection.password()).map_err(|error| error.to_string())?;
    let (saved, format) = (saved.document, saved.origin.format);
    let own = |document: &Document| -> Vec<usize> { document.sections.iter().map(|s| s.paragraphs.len()).collect() };
    let count = |document: &Document| document.every_paragraph().count();
    if own(&saved) != own(expected) || count(&saved) != count(expected) {
        return Err("구역이나 문단의 수가 다르다".into());
    }
    if saved.protection != expected.protection {
        return Err("암호가 다르게 걸렸다".into());
    }
    if saved.information != expected.information {
        return Err("문서 정보가 다르다".into());
    }
    if saved.resources.as_slice().len() != expected.resources.as_slice().len() {
        return Err("그림의 수가 다르다".into());
    }
    // 구역과 단이 바뀐다는 표시는 hwp에만 따로 있다. hwpx는 구역 정의와 단 설정이 그 뜻이다.
    let breaks = |own: &Paragraph| match format {
        FileFormat::Hwp => own.breaks,
        FileFormat::Hwpx => Breaks {
            section: false,
            columns: false,
            ..own.breaks
        },
    };
    for ((_, saved), (path, expected)) in saved.every_paragraph().zip(expected.every_paragraph()) {
        let saved = &*without_added_definition(saved, expected, &path);
        // 문단의 스타일을 잃는 것은 보고가 이미 말했고 사용자가 허락했다. 그 문단도 다른 것은 모두 같아야 한다.
        let is_told = || {
            let own = format!("{}: 스타일 번호", save::place(&path));
            report.lost.iter().any(|lost| lost.starts_with(&own))
        };
        let same_style = saved.style == expected.style || is_told();
        if !same_meaning(saved, expected) || !same_style || breaks(saved) != breaks(expected) {
            return Err(format!("{}의 내용이 다르다", save::place(&path)));
        }
    }
    Ok(())
}

/// 구역 정의가 없던 문서의 구역 설정을 바꾸면 쓰는 쪽이 첫 문단에 정의를 놓는다. 그것을 뺀, 저장된 문단
fn without_added_definition<'a>(
    saved: &'a Paragraph,
    expected: &Paragraph,
    path: &ParagraphPath,
) -> Cow<'a, Paragraph> {
    let defines = |own: &Paragraph| own.controls().any(|(_, own)| own.kind == ControlKind::SectionStart);
    if !(path.is_body() && path.index() == 0 && defines(saved) && !defines(expected)) {
        return Cow::Borrowed(saved);
    }
    let mut own = without(saved, |kind| kind == ControlKind::SectionStart).into_owned();
    // 정의를 놓은 문단에는 거기서 나눈다는 표시도 함께 적힌다.
    (own.breaks.section, own.breaks.columns) = (expected.breaks.section, expected.breaks.columns);
    Cow::Owned(own)
}

/// 처음부터 새로 쓴 바이트를 다시 읽은 문서가 저장하려던 문서와 같은 글인가. 표와 개체의 속은 형식 crate가 쓰면서 견주어 잃은 것으로 알리므로, 여기서는 글과 모양이 제자리에 있는지만 본다.
fn check_rewritten(bytes: &[u8], expected: &Document, report: &SaveReport) -> Result<(), String> {
    let saved = load(bytes, expected.protection.password())
        .map_err(|error| error.to_string())?
        .document;
    if saved.protection != expected.protection {
        return Err("암호가 다르게 걸렸다".into());
    }
    if saved.sections.len() != expected.sections.len() {
        return Err("구역의 수가 다르다".into());
    }
    // 잃는 것이 있으면 어디가 달라지는지 보고가 이미 말했다.
    if !report.lost.is_empty() {
        return Ok(());
    }
    if saved.every_paragraph().count() != expected.every_paragraph().count() {
        return Err("문단의 수가 다르다".into());
    }
    for ((_, saved), (path, expected)) in saved.every_paragraph().zip(expected.every_paragraph()) {
        // 구역의 첫 문단에 구역 정의나 단 설정이 없으면 새로 쓰면서 놓는다.
        let is_added = |kind: ControlKind| {
            kind == ControlKind::Mark
                || path.is_body()
                    && path.index() == 0
                    && matches!(kind, ControlKind::SectionStart | ControlKind::Columns)
        };
        let (a, b) = (without(saved, is_added), without(expected, is_added));
        // 구역과 단이 바뀐다는 표시는 hwp에만 따로 있다. hwpx는 구역 정의와 단 설정이 그 뜻이다.
        let shapes = |own: &Paragraph| (own.para_shape, own.style, own.breaks.page, own.breaks.column);
        if a.units() != b.units() || a.shapes() != b.shapes() || shapes(&a) != shapes(&b) {
            return Err(format!("{}의 내용이 다르다", save::place(&path)));
        }
    }
    Ok(())
}

/// 안에 든 글은 몇 개씩인지만 본다. 그 글의 뜻과 스타일과 나누는 표시는 `check_saved`가 문단마다 견준다.
fn same_meaning(a: &Paragraph, b: &Paragraph) -> bool {
    let (a, b) = (without_marks(a), without_marks(b));
    let same = |(a, b): (&Inline, &Inline)| match (a, b) {
        // 저장한 것을 다시 읽으면 이름표는 새로 붙는다.
        (Inline::Control(a), Inline::Control(b)) => {
            let lists = |control: &Control| -> Vec<_> {
                let lists = control.lists.iter();
                lists.map(|list| (list.role, list.paragraphs.len())).collect()
            };
            a.kind == b.kind && a.table == b.table && lists(a) == lists(b)
        }
        (Inline::Tab(a), Inline::Tab(b)) => (a.width, a.leader, a.kind) == (b.width, b.leader, b.kind),
        _ => false,
    };
    a.units() == b.units()
        && a.shapes() == b.shapes()
        && a.inlines().len() == b.inlines().len()
        && a.inlines().iter().zip(b.inlines()).all(same)
        && a.para_shape == b.para_shape
}

/// 형광펜처럼 폭 없는 표시를 뺀 문단. hwp는 표시한 영역을 문단마다 따로 적어서, 영역 가운데서 문단을 나누면 한 쌍이던 표시가 두 쌍이 된다. 영역이 사라지지 않았는지는 표시를 아는 `hwp5`와 `hwpx`가 저장한 결과에서 센다.
fn without_marks(paragraph: &Paragraph) -> Cow<'_, Paragraph> {
    without(paragraph, |kind| kind == ControlKind::Mark)
}

fn without(paragraph: &Paragraph, is_left_out: impl Fn(ControlKind) -> bool) -> Cow<'_, Paragraph> {
    let is_mark = |inline: &Inline| matches!(inline, Inline::Control(c) if is_left_out(c.kind));
    if !paragraph.inlines().iter().any(is_mark) {
        return Cow::Borrowed(paragraph);
    }
    let places = (0..paragraph.len()).filter(|at| has_inline(paragraph.units()[*at]));
    let marks = places.zip(paragraph.inlines()).filter(|(_, inline)| is_mark(inline));
    let marks: Vec<usize> = marks.map(|(at, _)| at).collect();
    let mut plain = paragraph.clone();
    marks.into_iter().rev().for_each(|at| plain.remove(at..at + 1));
    Cow::Owned(plain)
}
