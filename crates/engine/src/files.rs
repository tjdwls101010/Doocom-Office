use doocom_model::{
    document::Document,
    paragraph::{Control, ControlKind, Inline, Paragraph, has_inline},
    protection::Password,
    save::{self, Inventory, SaveReport},
    stored_layout::{SettledLayout, StoredLayout},
};
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileFormat {
    Hwp,
    Hwpx,
}

#[derive(Debug, Error)]
pub enum OpenError {
    #[error("파일을 읽지 못했다: {0}")]
    Io(#[from] std::io::Error),
    #[error("한글 문서(hwp, hwpx)가 아니다")]
    NotHancom,
    #[error("{0} 문서는 아직 열지 못한다")]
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

/// 연 파일의 원본. 형식마다 다른 원본 저장소를 여기서 묶는다.
pub struct Origin {
    pub format: FileFormat,
    source: Source,
    inventory: Inventory,
}

enum Source {
    Hwp(Box<doocom_hwp5::Source>),
    Hwpx(Box<doocom_hwpx::Source>),
    /// 파일에서 오지 않은 새 문서
    New,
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
            source: Source::Hwpx(Box::new(opened.source)),
            inventory: opened.inventory,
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
        source: Source::Hwp(Box::new(opened.source)),
        inventory: opened.inventory,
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
            source: Source::New,
            inventory: Inventory::default(),
        }
    }

    /// 이 문서의 파일 이름에 붙는 확장자
    pub fn extension(&self) -> &'static str {
        match self.format {
            FileFormat::Hwp => "hwp",
            FileFormat::Hwpx => "hwpx",
        }
    }

    /// 원본에 든 그림이나 OLE 개체의 내용
    pub fn resource(&self, token: doocom_model::source_token::SourceToken) -> Option<Vec<u8>> {
        match &self.source {
            Source::Hwp(source) => source.resource(token),
            Source::Hwpx(source) => source.resource(token),
            Source::New => None,
        }
    }

    pub fn write(&self, document: &Document, settled: &SettledLayout) -> Result<(Vec<u8>, SaveReport), String> {
        match &self.source {
            Source::Hwp(source) => doocom_hwp5::write(document, settled, Some(source), Some(&self.inventory))
                .map_err(|error| error.to_string()),
            Source::Hwpx(source) => doocom_hwpx::write(document, settled, Some(source), Some(&self.inventory))
                .map_err(|error| error.to_string()),
            Source::New => match self.format {
                FileFormat::Hwp => doocom_hwp5::write(document, settled, None, None).map_err(|error| error.to_string()),
                FileFormat::Hwpx => {
                    doocom_hwpx::write(document, settled, None, None).map_err(|error| error.to_string())
                }
            },
        }
    }
}

/// 내용이 같은 파일인지 알아보는 값. 스크립트의 `rev`도 이것이다.
pub fn revision(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// 저장한 바이트를 다시 읽은 문서가 저장하려던 문서와 같은 뜻인가. 다르면 무엇이 다른지 말한다.
pub fn check_saved(bytes: &[u8], expected: &Document) -> Result<(), String> {
    let saved = load(bytes, expected.protection.password())
        .map_err(|error| error.to_string())?
        .document;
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
    for ((_, saved), (path, expected)) in saved.every_paragraph().zip(expected.every_paragraph()) {
        if !same_meaning(saved, expected) {
            return Err(format!("{}의 내용이 다르다", save::place(&path)));
        }
    }
    Ok(())
}

/// 안에 든 글은 몇 개씩인지만 본다. 그 글의 뜻은 `check_saved`가 문단마다 견준다.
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
        && (a.para_shape, a.style, a.breaks) == (b.para_shape, b.style, b.breaks)
}

/// 형광펜처럼 폭 없는 표시를 뺀 문단. hwp는 표시한 영역을 문단마다 따로 적어서, 영역 가운데서 문단을 나누면 한 쌍이던 표시가 두 쌍이 된다. 영역이 사라지지 않았는지는 표시를 아는 `hwp5`와 `hwpx`가 저장한 결과에서 센다.
fn without_marks(paragraph: &Paragraph) -> Cow<'_, Paragraph> {
    let is_mark = |inline: &Inline| matches!(inline, Inline::Control(c) if c.kind == ControlKind::Mark);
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
