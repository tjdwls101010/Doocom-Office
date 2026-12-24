//! 한글 수식 스크립트를 HWPUNIT 좌표의 그림으로 바꾼다.

mod layout;
mod script;
mod symbols;

use doocom_geom::color::Color;
use doocom_geom::drawing::Drawing;
use std::ops::Range;

/// 호출자가 가진 글꼴의 한 글자 치수. 크기와 치수의 단위는 HWPUNIT이다.
pub trait FontMetrics {
    fn glyph(&self, font: &str, ch: char, size: f64, bold: bool, italic: bool) -> GlyphMetrics;
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GlyphMetrics {
    pub advance: f64,
    /// 기준선 위쪽의 잉크 높이.
    pub above: f64,
    /// 기준선 아래쪽의 잉크 높이.
    pub below: f64,
}

#[derive(Debug)]
pub struct Equation {
    pub drawing: Drawing,
    /// 그림 위에서 글 기준선까지의 거리(HWPUNIT).
    pub baseline: f64,
    /// 해석하지 못한 스크립트의 UTF-8 바이트 범위. 알 수 없는 명령은 원문 글자로 표시한다. 짝이 없는 구조 기호는 숨긴다. 등록되지 않은 일반 낱말은 변수 또는 텍스트로 해석한다.
    pub unparsed: Vec<Range<usize>>,
}

/// 스크립트를 해석하고 그린다. 크기는 HWPUNIT이다. 입력 길이와 토큰 수를 넘긴 뒷부분은 줄임표로 표시하고 범위를 돌려준다.
pub fn render(script: &str, size: f64, color: Color, font: &str, metrics: &dyn FontMetrics) -> Equation {
    script::render(script, size, color, font, metrics)
}
