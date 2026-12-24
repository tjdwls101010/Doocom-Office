use skrifa::{
    FontRef, MetadataProvider,
    instance::{LocationRef, Size},
    string::StringId,
};
use std::{fmt, path::PathBuf, sync::Arc};
use thiserror::Error;

#[derive(Debug, Error)]
#[error("글꼴 파일을 읽지 못했다: {0}")]
pub struct FontError(pub(crate) String);

/// 글꼴 파일 안에서의 글자 번호
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GlyphId(pub u32);

/// 글꼴 파일의 내용. 설치된 글꼴은 메모리에 올리지 않고 파일을 이어 쓴다.
#[derive(Clone)]
pub(crate) enum Data {
    Loaded(Arc<[u8]>),
    #[cfg(target_os = "macos")]
    Mapped(Arc<memmap2::Mmap>),
}

impl Data {
    fn bytes(&self) -> &[u8] {
        match self {
            Data::Loaded(bytes) => bytes,
            #[cfg(target_os = "macos")]
            Data::Mapped(map) => map,
        }
    }
}

/// 글자를 그리는 글꼴 파일 하나
#[derive(Clone)]
pub struct FontFile {
    data: Data,
    /// 여러 글꼴이 든 파일(.ttc)에서 몇 번째인가
    index: u32,
    units_per_em: f64,
    /// 설치된 글꼴이면 그 파일의 자리
    path: Option<PathBuf>,
    name: String,
}

impl fmt::Debug for FontFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FontFile({})", self.name)
    }
}

impl FontFile {
    pub(crate) fn new(data: Data, index: u32, path: Option<PathBuf>) -> Result<FontFile, FontError> {
        let font = FontRef::from_index(data.bytes(), index).map_err(|error| FontError(error.to_string()))?;
        let units_per_em = f64::from(font.metrics(Size::unscaled(), LocationRef::default()).units_per_em);
        if units_per_em <= 0.0 {
            return Err(FontError("em 크기가 0이다".into()));
        }
        let mut names = font.localized_strings(StringId::POSTSCRIPT_NAME);
        let name = names.next().map(|name| name.to_string()).unwrap_or_default();
        Ok(FontFile {
            data,
            index,
            units_per_em,
            path,
            name,
        })
    }

    /// 설치된 글꼴. `name`(PostScript 이름)이 같은 것을 고른다.
    #[cfg(target_os = "macos")]
    pub(crate) fn installed(path: PathBuf, name: &str) -> Result<FontFile, FontError> {
        let failed = |error: std::io::Error| FontError(format!("{}: {error}", path.display()));
        let file = std::fs::File::open(&path).map_err(failed)?;
        // SAFETY: 설치된 글꼴 파일을 읽기만 한다. 쓰는 동안 다른 프로그램이 이 파일을 제자리에서 고치면 글자의 폭이나 모양이 틀릴 수 있는데, 글꼴을 설치하는 프로그램은 파일을 통째로 바꾼다.
        let map = unsafe { memmap2::Mmap::map(&file) }.map_err(failed)?;
        let data = Data::Mapped(Arc::new(map));
        let first = FontFile::new(data.clone(), 0, Some(path.clone()))?;
        if first.name == name {
            return Ok(first);
        }
        let others = (1..256).map_while(|index| FontFile::new(data.clone(), index, Some(path.clone())).ok());
        Ok(others.into_iter().find(|own| own.name == name).unwrap_or(first))
    }

    pub fn bytes(&self) -> &[u8] {
        self.data.bytes()
    }

    pub fn path(&self) -> Option<&std::path::Path> {
        self.path.as_deref()
    }

    /// PostScript 이름
    pub fn name(&self) -> &str {
        &self.name
    }

    /// 글자의 번호와 폭(em에 대한 비율). 글꼴에 없는 글자는 `None`이다.
    pub fn glyph(&self, c: char) -> Option<(GlyphId, f64)> {
        let font = FontRef::from_index(self.bytes(), self.index).ok()?;
        let id = font.charmap().map(c)?;
        let advance = font
            .glyph_metrics(Size::unscaled(), LocationRef::default())
            .advance_width(id)?;
        Some((GlyphId(id.to_u32()), f64::from(advance) / self.units_per_em))
    }

    /// 글리프의 윤곽이 차지하는 가로 자리(em에 대한 비율)
    pub(crate) fn ink(&self, glyph: GlyphId) -> Option<(f64, f64)> {
        let font = FontRef::from_index(self.bytes(), self.index).ok()?;
        let metrics = font.glyph_metrics(Size::unscaled(), LocationRef::default());
        let area = metrics.bounds(skrifa::GlyphId::new(glyph.0))?;
        let at = |x: f32| f64::from(x) / self.units_per_em;
        (area.x_max > area.x_min).then(|| (at(area.x_min), at(area.x_max)))
    }
}
