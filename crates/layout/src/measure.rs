use doocom_fonts::{Fonts, GlyphId};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    paragraph::{Inline, OBJECT, Paragraph, TAB},
    style::{CharShape, Script, Styles},
};
use std::collections::HashMap;

/// 탭 정지가 정해지지 않았을 때의 간격. 한글의 기본 탭이다.
const DEFAULT_TAB: i32 = 4000;

/// 글자마다의 폭을 재고 기억한다.
pub struct Measure {
    pub fonts: Fonts,
    glyphs: HashMap<char, Option<(GlyphId, f64)>>,
}

/// 글자 자리 하나. 보충 문자의 둘째 단위는 `character`가 없고 폭이 0이다.
#[derive(Clone, Copy, Debug)]
pub struct Cell {
    pub character: Option<char>,
    pub glyph: Option<GlyphId>,
    pub width: i32,
}

impl Measure {
    pub fn new(fonts: Fonts) -> Self {
        Measure {
            fonts,
            glyphs: HashMap::new(),
        }
    }

    pub fn cells(&mut self, paragraph: &Paragraph, styles: &Styles) -> Vec<Cell> {
        let mut out = Vec::with_capacity(paragraph.len());
        let mut inlines = paragraph.inlines().iter();
        let runs = paragraph.shapes();
        for (index, run) in runs.iter().enumerate() {
            let end = runs.get(index + 1).map_or(paragraph.len(), |next| next.start);
            let shape = styles.char_shape(run.shape);
            for decoded in char::decode_utf16(paragraph.units()[run.start..end].iter().copied()) {
                let c = decoded.unwrap_or(char::REPLACEMENT_CHARACTER);
                let unit = c as u32;
                let inline = if unit == u32::from(OBJECT) || unit == u32::from(TAB) {
                    inlines.next()
                } else {
                    None
                };
                let cell = match inline {
                    Some(Inline::Tab(tab)) => {
                        let width = if tab.width > HwpUnit::ZERO {
                            tab.width.0
                        } else {
                            DEFAULT_TAB
                        };
                        Cell {
                            character: Some('\t'),
                            glyph: None,
                            width,
                        }
                    }
                    Some(Inline::Control(_)) => Cell {
                        character: None,
                        glyph: None,
                        width: 0,
                    },
                    None => self.character(c, shape),
                };
                out.push(cell);
                if c.len_utf16() == 2 {
                    out.push(Cell {
                        character: None,
                        glyph: None,
                        width: 0,
                    });
                }
            }
        }
        out
    }

    fn character(&mut self, c: char, shape: Option<&CharShape>) -> Cell {
        if c == '\n' {
            return Cell {
                character: Some(c),
                glyph: None,
                width: 0,
            };
        }
        // 고정폭 빈칸은 글자 크기의 절반이다. 묶음 빈칸은 빈칸과 폭이 같다.
        let (glyph, em) = match c {
            '\u{2007}' => (None, 0.5),
            '\u{ad}' => (None, 0.0),
            _ => {
                let looked_up = if c == '\u{a0}' { ' ' } else { c };
                let found = *self
                    .glyphs
                    .entry(looked_up)
                    .or_insert_with(|| self.fonts.glyph(looked_up));
                // 글꼴에 없는 글자는 전각으로 본다.
                found.map_or((None, 1.0), |(glyph, em)| (Some(glyph), em))
            }
        };
        let width = shape.map_or(em * 1000.0, |shape| {
            let script = script_of(c);
            let size = f64::from(shape.size.0) * f64::from(shape.relative_size[script]) / 100.0;
            size * (em * f64::from(shape.ratio[script]) + f64::from(shape.spacing[script])) / 100.0
        });
        Cell {
            character: Some(c),
            glyph,
            width: width.round() as i32,
        }
    }
}

/// 글자가 어느 언어 칸의 모양을 쓰는가
///
/// 성진: 큰 갈래만 나눈다. 정확한 경계는 M3에서 한글이 만든 PDF의 글꼴로 확인한다.
pub fn script_of(c: char) -> Script {
    match c as u32 {
        0x20..=0x24F => Script::Latin,
        0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97F | 0xAC00..=0xD7FF => Script::Hangul,
        0x2E80..=0x2FDF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF => Script::Hanja,
        0x3040..=0x30FF => Script::Japanese,
        0x2000..=0x2BFF | 0x3000..=0x303F | 0xFF00..=0xFFEF => Script::Symbol,
        _ => Script::Other,
    }
}
