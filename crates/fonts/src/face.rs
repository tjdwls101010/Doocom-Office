use skrifa::{
    FontRef, MetadataProvider,
    instance::{LocationRef, Size},
};
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Error)]
#[error("글꼴 파일을 읽지 못했다: {0}")]
pub struct FontError(String);

/// 글꼴 파일 안에서의 글자 번호
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GlyphId(pub u32);

/// 문서를 재고 그릴 때 쓰는 글꼴. 복제해도 파일 내용은 공유한다.
#[derive(Clone)]
pub struct Fonts {
    data: Arc<[u8]>,
    index: u32,
    units_per_em: f64,
}

/// 문서의 글꼴 대신 쓸 수 있는, macOS에 늘 있는 글꼴
const INSTALLED: [&str; 2] = [
    "/System/Library/Fonts/Supplemental/AppleMyungjo.ttf",
    "/System/Library/Fonts/AppleSDGothicNeo.ttc",
];

impl Fonts {
    /// 이 컴퓨터에 있는 글꼴. 환경 변수 `DOOCOM_FONT`로 글꼴 파일을 정할 수 있다.
    pub fn installed() -> Result<Fonts, FontError> {
        let chosen = std::env::var_os("DOOCOM_FONT").map(std::path::PathBuf::from);
        let candidates = chosen.into_iter().chain(INSTALLED.iter().map(Into::into));
        let mut tried = vec![];
        for path in candidates {
            match std::fs::read(&path) {
                Ok(data) => return Fonts::from_file(data.into(), 0),
                Err(error) => tried.push(format!("{}: {error}", path.display())),
            }
        }
        Err(FontError(tried.join(", ")))
    }

    /// `index`는 여러 글꼴이 든 파일(.ttc)에서 몇 번째인가다.
    pub fn from_file(data: Arc<[u8]>, index: u32) -> Result<Fonts, FontError> {
        let font = FontRef::from_index(&data, index).map_err(|error| FontError(error.to_string()))?;
        let units_per_em = f64::from(font.metrics(Size::unscaled(), LocationRef::default()).units_per_em);
        if units_per_em <= 0.0 {
            return Err(FontError("em 크기가 0이다".into()));
        }
        Ok(Fonts {
            data,
            index,
            units_per_em,
        })
    }

    /// 그리는 쪽이 같은 글꼴을 열 수 있게 파일을 그대로 준다.
    pub fn file(&self) -> (&Arc<[u8]>, u32) {
        (&self.data, self.index)
    }

    /// 글자의 번호와 폭(em에 대한 비율). 글꼴에 없는 글자는 `None`이다.
    pub fn glyph(&self, c: char) -> Option<(GlyphId, f64)> {
        let font = FontRef::from_index(&self.data, self.index).ok()?;
        let id = font.charmap().map(c)?;
        let advance = font
            .glyph_metrics(Size::unscaled(), LocationRef::default())
            .advance_width(id)?;
        Some((GlyphId(id.to_u32()), f64::from(advance) / self.units_per_em))
    }
}
