use doocom_model::{
    document::Document,
    protection::Password,
    resource::{Resource, ResourceData},
    save::{self, Inventory, SaveReport},
    saved::{self, Compared},
    source_token::SourceToken,
    stored_layout::{SettledLayout, StoredLayout},
};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    io::{Read, Seek},
    path::Path,
    sync::Arc,
};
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
        std::io::ErrorKind::NotFound => "파일을 찾을 수 없다".into(),
        std::io::ErrorKind::PermissionDenied => {
            "파일을 읽을 권한이 없다. Finder의 정보 윈도우에서 권한을 변경한다".into()
        }
        std::io::ErrorKind::IsADirectory => "파일이 아니라 폴더다".into(),
        _ => error.to_string(),
    }
}

#[derive(Debug, Error)]
pub enum OpenError {
    #[error("파일을 읽을 수 없다: {}", unread(.0))]
    Io(#[from] std::io::Error),
    #[error("한글 문서(hwp, hwpx)가 아니다")]
    NotHancom,
    #[error("{0} 문서는 열 수 없다. 한컴오피스에서 hwp나 hwpx로 다시 저장하면 열 수 있다")]
    Unsupported(&'static str),
    #[error("암호가 걸린 문서다")]
    Encrypted,
    #[error("암호가 올바르지 않다")]
    WrongPassword,
    #[error("이 문서의 암호 방식은 지원하지 않는다: {0}")]
    UnknownEncryption(String),
    #[error("파일이 손상되었다: {0}")]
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

/// 암호가 걸려 본문을 읽을 수 없는 문서인가. 필요한 곳만 읽어, 큰 문서도 여는 것보다 훨씬 빠르다.
pub fn needs_password(mut file: impl Read + Seek) -> bool {
    let mut start = [0; 2];
    if file.read_exact(&mut start).and_then(|()| file.rewind()).is_err() {
        return false;
    }
    match &start == b"PK" {
        true => doocom_hwpx::needs_password(file),
        false => doocom_hwp5::needs_password(file),
    }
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
        let loaded = load(written, expected.protection.password()).map_err(|error| error.to_string())?;
        let saved = Compared {
            document: &loaded.document,
            contents: contents(&loaded.document, &loaded.origin),
        };
        let expected = Compared {
            document: expected,
            contents: contents(expected, self),
        };
        match self.is_rewritten(format) {
            true => saved::compare_rewritten(&saved, &expected, report),
            // 구역과 단이 바뀐다는 표시는 hwp에만 따로 있다. hwpx는 구역 정의와 단 설정이 그 뜻이다.
            false => saved::compare_edited(&saved, &expected, report, format == FileFormat::Hwp),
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

/// 문서에 든 그림마다 내용을 알아보는 값. 내용은 크므로 해시로 견준다. 내용이 없는 것은 `None`이다.
pub(crate) fn contents(document: &Document, origin: &Origin) -> Vec<Option<String>> {
    let content = |own: &Resource| match &own.data {
        ResourceData::Stored(token) => Some(revision(&origin.resource(*token)?)),
        ResourceData::New(bytes) => Some(revision(bytes)),
        ResourceData::Linked(path) => Some(path.clone()),
        ResourceData::Missing => None,
    };
    document.resources.as_slice().iter().map(content).collect()
}
