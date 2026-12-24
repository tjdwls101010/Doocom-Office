//! 수식을 재고 그리는 글꼴.
//!
//! 한글은 수식을 HYhwpEQ나 HancomEQN으로 찍는다. 둘 다 이 Mac에 없으므로 폭은 `doocom_fonts`의 표에서 가져와 글자를 한글과 같은 자리에 놓고, 모양은 macOS에 늘 있는 STIX Two로 그린다.

use crate::{marks::Ruler, painter::Painter};
use doocom_equation::{FontMetrics, GlyphMetrics};
use doocom_fonts::{Drawing, FaceId, FontKind, Request};

/// 폭의 표에서 수식 글꼴의 이름 앞에 붙는 말
const MARK: &str = "수식 ";
const UPRIGHT: &str = "STIX Two Math";
const ITALIC: &str = "STIX Two Text Italic";

/// 문서에 적힌 글꼴을 재는 표의 이름. 한글이 수식에 쓰는 글꼴은 두 가지뿐이고, 이름이 비어 있는 옛 문서는 HYhwpEQ다.
pub(crate) fn measured_as(font: &str) -> &'static str {
    if font.eq_ignore_ascii_case("HancomEQN") {
        "수식 HancomEQN"
    } else {
        "수식 HYhwpEQ"
    }
}

/// 수식의 글꼴. 표의 이름이 아니면 `None`이다.
pub(crate) fn face(painter: &Painter, font: &str, bold: bool, italic: bool) -> Option<FaceId> {
    if !font.starts_with(MARK) {
        return None;
    }
    // 성진: 문서의 수식 글꼴이 이 Mac에 깔려 있어도 STIX로 그린다, 전용 코드의 글리프를 찾아 그리게 되면 바꾼다.
    let slanted = format!("{font} 기울임");
    Some(painter.fonts.face(Request {
        name: if italic { &slanted } else { font },
        substitute: Some((if italic { ITALIC } else { UPRIGHT }, FontKind::TrueType)),
        bold,
        ..Request::default()
    }))
}

/// 글자를 그릴 글꼴. 한글은 수식 글꼴에 없는 동그라미 문자를 바탕으로 찍는데, STIX의 것은 훨씬 작아 쓰지 않는다.
pub(crate) fn drawing(painter: &Painter, face: FaceId, character: char) -> Option<Drawing> {
    let face = if matches!(character, '\u{2460}'..='\u{24ff}' | '\u{3200}'..='\u{32ff}') {
        painter.fonts.face(Request {
            name: "바탕",
            ..Request::default()
        })
    } else {
        face
    };
    painter.fonts.drawing(face, character)
}

/// 대신 그리는 글자를 원래 글자의 폭 가운데 놓는다. 앞에 띄울 폭(em)과 가로로 줄일 비율이다.
pub(crate) fn fitted(painter: &Painter, face: FaceId, character: char, own: Drawing) -> (f64, f64) {
    let room = painter.fonts.advance(face, character).em;
    let stretch = if own.em > room { room / own.em } else { 1.0 };
    ((room - own.em * stretch) / 2.0, stretch)
}

impl FontMetrics for Ruler<'_> {
    fn glyph(&self, font: &str, ch: char, size: f64, bold: bool, italic: bool) -> GlyphMetrics {
        let mut painter = self.0.borrow_mut();
        let Some(face) = face(&painter, font, bold, italic) else {
            return GlyphMetrics::default();
        };
        let own = drawing(&painter, face, ch);
        let ink = own.and_then(|own| painter.ink(own.file, u16::try_from(own.glyph.0).ok()?));
        let (above, below) = ink.unwrap_or((0.7, 0.0));
        GlyphMetrics {
            advance: painter.fonts.advance(face, ch).em * size,
            above: above * size,
            below: below * size,
        }
    }
}
