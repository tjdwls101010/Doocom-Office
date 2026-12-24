//! L1. 차트 데이터(OOXML·옛 차트)를 그리기 명령으로 바꾼다.
//!
//! [`draw`] 하나가 입구다. 그리지 못한 요소는 [`ChartDrawing::omitted`]에 적어 돌려주고, 차트로 읽을 수 없으면 [`ChartError`]로 이유를 말한다.

mod cartesian;
mod date;
mod frame;
mod ink;
mod legacy;
mod model;
mod number;
mod ooxml;
mod pen;
mod pie;
mod render;
mod scale;
mod solid;
mod stored;
mod theme;
mod xml;

use doocom_geom::drawing::Drawing;
use std::fmt;

/// 글자의 폭. 글꼴을 고르고 바꾸는 일은 부르는 쪽이 한다.
pub trait TextMeasure {
    /// 한 줄의 글을 `size`(HWPUNIT)로 적었을 때의 폭(HWPUNIT)
    fn width(&self, text: &str, font: &str, size: f64, bold: bool, italic: bool) -> f64;
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChartDrawing {
    pub drawing: Drawing,
    pub omitted: Vec<Omitted>,
}

/// 문서에 있으나 그리지 못했거나 한글과 같은지 확인하지 못한 채 그린 요소
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Omitted {
    pub element: String,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChartError {
    /// OOXML 차트도 옛 차트도 아니다.
    UnknownFormat,
    /// 형식에 어긋나 읽지 못했다.
    Malformed(String),
    /// 정해 둔 상한을 넘었다.
    TooLarge(&'static str),
    /// 읽었으나 그릴 줄 모르는 종류의 차트다.
    UnsupportedKind(String),
    /// 그릴 크기가 0 이하이거나 수가 아니다.
    BadSize,
}

impl fmt::Display for ChartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChartError::UnknownFormat => write!(f, "차트 데이터가 아니다"),
            ChartError::Malformed(reason) => write!(f, "차트 데이터가 깨졌다: {reason}"),
            ChartError::TooLarge(what) => write!(f, "차트 데이터가 상한을 넘었다: {what}"),
            ChartError::UnsupportedKind(kind) => write!(f, "그릴 줄 모르는 종류의 차트다: {kind}"),
            ChartError::BadSize => write!(f, "차트를 그릴 크기가 잘못됐다"),
        }
    }
}

impl std::error::Error for ChartError {}

/// 차트 데이터를 `width`×`height`(HWPUNIT)로 그린다.
///
/// `data`는 hwpx의 `Chart/chart*.xml`, 옛 hwp의 OLE 안에 든 `OOXMLChartContents` 스트림이나 `Contents` 스트림이다. 둘이 함께 있으면 `OOXMLChartContents`를 넘긴다. 한글이 그것으로 그린다.
pub fn draw(data: &[u8], width: f64, height: f64, measure: &dyn TextMeasure) -> Result<ChartDrawing, ChartError> {
    const LARGEST: f64 = 1e7;
    if !(width > 0.0 && height > 0.0 && width <= LARGEST && height <= LARGEST) {
        return Err(ChartError::BadSize);
    }
    let start = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data).trim_ascii_start();
    let chart = if start.starts_with(b"<") {
        ooxml::read(data)?
    } else if legacy::looks_like(data) {
        legacy::read(data)?
    } else {
        return Err(ChartError::UnknownFormat);
    };
    Ok(render::render(chart, width, height, measure))
}
