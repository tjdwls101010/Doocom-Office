use doocom_fonts::Fonts;
use doocom_layout::{Glyph, Page};
use objc2_core_foundation::{CFData, CFRetained, CGAffineTransform, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGContext, CGDataProvider, CGFont, CGTextDrawingMode};
use objc2_core_text::CTFont;
use std::{collections::HashMap, ptr::NonNull};

/// HWPUNIT(1/7200인치)에서 포인트(1/72인치)로
const POINTS: f64 = 0.01;
/// 굵은 글꼴이 따로 없을 때 테두리를 덧그려 굵게 만든다. 글자 크기에 대한 비율이다.
const FAKE_BOLD: f64 = 0.035;
/// 기울임꼴이 따로 없을 때 눕히는 정도. 약 12도다.
const FAKE_ITALIC: f64 = 0.21;

/// 문서 하나를 그리는 데 쓰는 글꼴들
pub struct Painter {
    font: Option<CFRetained<CGFont>>,
    /// 크기(1/100pt)마다의 글꼴
    sized: HashMap<i64, CFRetained<CTFont>>,
}

impl Painter {
    pub fn new(fonts: &Fonts) -> Self {
        let (data, _) = fonts.file();
        let data = CFData::from_bytes(data);
        let font = CGDataProvider::with_cf_data(Some(&data)).and_then(|provider| CGFont::with_data_provider(&provider));
        Painter {
            font,
            sized: HashMap::new(),
        }
    }

    /// 쪽의 내용을 그린다. 좌표계는 쪽의 왼쪽 위가 원점이고 아래로 커지며 단위는 포인트여야 한다. 종이의 바탕은 부르는 쪽이 칠한다.
    pub fn draw(&mut self, context: &CGContext, page: &Page) {
        CGContext::save_g_state(Some(context));
        for glyph in page.glyphs() {
            self.draw_glyph(context, &glyph);
        }
        CGContext::restore_g_state(Some(context));
    }

    fn draw_glyph(&mut self, context: &CGContext, glyph: &Glyph) {
        let size = glyph.size * POINTS;
        let (x, y) = (glyph.x * POINTS, glyph.y * POINTS);
        let channel = |value: u8| f64::from(value) / 255.0;
        let (red, green, blue) = (
            channel(glyph.color.red),
            channel(glyph.color.green),
            channel(glyph.color.blue),
        );
        CGContext::set_rgb_fill_color(Some(context), red, green, blue, 1.0);
        let (Some(id), Some(font)) = (glyph.glyph.and_then(|id| u16::try_from(id.0).ok()), self.font(size)) else {
            // 글꼴에 없는 글자는 빈 네모로 자리를 보여 준다.
            if !glyph.character.is_whitespace() && glyph.character != '\u{ad}' {
                CGContext::set_rgb_stroke_color(Some(context), red, green, blue, 0.5);
                let origin = CGPoint {
                    x: x + size * 0.1,
                    y: y - size * 0.7,
                };
                let area = CGSize {
                    width: size * glyph.stretch * 0.8,
                    height: size * 0.75,
                };
                CGContext::stroke_rect_with_width(Some(context), CGRect { origin, size: area }, 0.5);
            }
            return;
        };
        CGContext::save_g_state(Some(context));
        // 글자는 위로 커지는 좌표계로 그려지므로 기준선에서 뒤집는다.
        let slant = if glyph.italic { FAKE_ITALIC * glyph.stretch } else { 0.0 };
        let place = CGAffineTransform {
            a: glyph.stretch,
            b: 0.0,
            c: slant,
            d: -1.0,
            tx: x,
            ty: y,
        };
        CGContext::concat_ctm(Some(context), place);
        CGContext::set_text_matrix(
            Some(context),
            CGAffineTransform {
                a: 1.0,
                b: 0.0,
                c: 0.0,
                d: 1.0,
                tx: 0.0,
                ty: 0.0,
            },
        );
        if glyph.bold {
            CGContext::set_rgb_stroke_color(Some(context), red, green, blue, 1.0);
            CGContext::set_line_width(Some(context), size * FAKE_BOLD);
            CGContext::set_text_drawing_mode(Some(context), CGTextDrawingMode::FillStroke);
        }
        let (mut id, mut origin) = (id, CGPoint { x: 0.0, y: 0.0 });
        // SAFETY: 두 포인터는 이 호출 동안 살아 있는 값 하나씩을 가리키고, 개수도 1이다.
        unsafe { font.draw_glyphs(NonNull::from(&mut id), NonNull::from(&mut origin), 1, context) };
        CGContext::restore_g_state(Some(context));
    }

    fn font(&mut self, size: f64) -> Option<CFRetained<CTFont>> {
        let font = self.font.as_ref()?;
        let key = (size * 100.0).round() as i64;
        let sized = self.sized.entry(key).or_insert_with(|| {
            // SAFETY: 행렬 포인터는 null이어도 되고, 그러면 항등 행렬을 쓴다.
            unsafe { CTFont::with_graphics_font(font, size, std::ptr::null(), None) }
        });
        Some(sized.clone())
    }
}
