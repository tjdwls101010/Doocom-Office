use crate::{
    drawing::Images,
    marks::Composed,
    resources::{Cache, Resources},
};
use doocom_fonts::{Drawing, FileId, FontFile, Fonts};
use doocom_geom::drawing::Paint;
use doocom_layout::{Glyph, Mark, Page};
use objc2_core_foundation::{
    CFData, CFRetained, CFString, CFURL, CFURLPathStyle, CGAffineTransform, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{CGContext, CGDataProvider, CGFont, CGTextDrawingMode};
use objc2_core_text::{
    CTFont, CTFontDescriptor, CTFontManagerCreateFontDescriptorsFromURL, CTFontOrientation, kCTFontNameAttribute,
};
use std::{collections::HashMap, ptr::NonNull};

/// HWPUNIT(1/7200인치)에서 포인트(1/72인치)로
pub(crate) const POINTS: f64 = 0.01;
/// 굵은 글꼴이 따로 없을 때 테두리를 덧그려 굵게 만든다. 글자 크기에 대한 비율이고, 한글 PDF의 글자 916곳이 모두 이 값이다.
const FAKE_BOLD: f64 = 0.02;
/// 기울임꼴이 따로 없을 때 눕히는 정도. 한글 PDF의 글자 164곳이 모두 이 값이다(약 18도).
const FAKE_ITALIC: f64 = 0.333;

/// 그릴 글자 하나. 길이의 단위는 포인트다.
pub(crate) struct Look {
    pub character: char,
    pub drawing: Option<Drawing>,
    pub x: f64,
    /// 기준선
    pub y: f64,
    pub size: f64,
    pub stretch: f64,
    pub bold: bool,
    pub italic: bool,
    /// 시계 방향으로 90도 눕힌다.
    pub sideways: bool,
    pub paint: Paint,
}

/// 문서 하나를 그리는 데 쓰는 글꼴과 그림들
pub struct Painter {
    pub(crate) fonts: Fonts,
    pub(crate) images: Images,
    pub(crate) resources: Cache,
    pub(crate) composed: Composed,
    /// 글리프마다 기준선 위와 아래의 잉크(글자 크기에 대한 비율)
    inks: HashMap<(FileId, u16), Option<(f64, f64)>>,
    /// 열지 못한 파일도 기억한다.
    opened: HashMap<FileId, Option<Source>>,
    /// 파일과 크기(1/100pt)마다의 글꼴
    sized: HashMap<(FileId, i64), CFRetained<CTFont>>,
    /// 있으면 글자를 그리지 않고 여기에 적는다.
    listed: Option<Vec<Letter>>,
    /// 지금 그리는 것이 그림이나 차트의 안인가
    in_picture: bool,
}

/// 쪽에 그리는 글자 하나와 그 자리. 길이의 단위는 HWPUNIT이고 쪽의 왼쪽 위에서 잰다.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Letter {
    pub character: char,
    pub x: f64,
    /// 기준선
    pub y: f64,
    pub size: f64,
    /// 차트나 그림 안의 글자
    pub in_picture: bool,
}

impl Painter {
    pub fn new(fonts: &Fonts) -> Self {
        Painter {
            fonts: fonts.clone(),
            images: Images::new(),
            resources: Cache::default(),
            composed: Composed::default(),
            inks: HashMap::new(),
            opened: HashMap::new(),
            sized: HashMap::new(),
            listed: None,
            in_picture: false,
        }
    }

    /// 쪽의 내용을 그린다. `resources`는 이 문서에 든 그림이다. 좌표계는 쪽의 왼쪽 위가 원점이고 아래로 커지며 단위는 포인트여야 한다. 종이의 바탕은 부르는 쪽이 칠한다.
    pub fn draw(&mut self, context: &CGContext, page: &Page, resources: &dyn Resources) {
        CGContext::save_g_state(Some(context));
        // macOS는 글자의 획을 부풀려 다듬는다. 끄지 않으면 같은 글꼴도 한글의 PDF보다 20%쯤 진하다.
        CGContext::set_should_smooth_fonts(Some(context), false);
        for mark in &page.scene() {
            self.in_picture = matches!(mark, Mark::Picture(_) | Mark::Backdrop(_) | Mark::Embedded(_));
            self.mark(context, mark, resources);
        }
        CGContext::restore_g_state(Some(context));
    }

    /// 쪽에 그리는 모든 글자. 글만이 아니라 수식, 차트, 옛 그림 안의 글자까지다. 그리는 코드를 그대로 지나며 적으므로 보이는 것과 어긋나지 않는다.
    pub fn letters(&mut self, page: &Page, resources: &dyn Resources) -> Vec<Letter> {
        let Some(context) = crate::export::bitmap(1, 1) else {
            return vec![];
        };
        self.listed = Some(vec![]);
        self.draw(&context, page, resources);
        self.listed.take().unwrap_or_default()
    }

    /// 글리프의 잉크가 기준선에서 위와 아래로 뻗은 정도(글자 크기에 대한 비율). '−'처럼 기준선 위에 떠 있으면 아래가 음수다.
    pub(crate) fn ink(&mut self, file: FileId, glyph: u16) -> Option<(f64, f64)> {
        const SIZE: f64 = 100.0;
        if let Some(known) = self.inks.get(&(file, glyph)) {
            return *known;
        }
        let ink = self.font(file, SIZE).map(|font| {
            let mut id = glyph;
            // SAFETY: 글리프 하나와 개수 1이고, 글리프마다의 네모는 받지 않는다.
            let area = unsafe {
                font.bounding_rects_for_glyphs(
                    CTFontOrientation::Default,
                    NonNull::from(&mut id),
                    std::ptr::null_mut(),
                    1,
                )
            };
            let top = area.origin.y + area.size.height;
            (top / SIZE, -area.origin.y / SIZE)
        });
        self.inks.insert((file, glyph), ink);
        ink
    }

    pub(crate) fn glyph(&mut self, context: &CGContext, glyph: &Glyph) {
        let look = Look {
            character: glyph.character,
            drawing: glyph.drawing,
            x: glyph.x * POINTS,
            y: glyph.y * POINTS,
            size: glyph.size * POINTS,
            stretch: glyph.stretch,
            bold: glyph.bold,
            italic: glyph.italic,
            sideways: glyph.sideways,
            paint: Paint {
                color: glyph.color,
                opacity: 1.0,
            },
        };
        self.draw_look(context, &look);
    }

    pub(crate) fn draw_look(&mut self, context: &CGContext, glyph: &Look) {
        let (x, y, size) = (glyph.x, glyph.y, glyph.size);
        if let Some(listed) = &mut self.listed {
            let own = CGContext::ctm(Some(context));
            let scale = (own.a * own.d - own.b * own.c).abs().sqrt();
            listed.push(Letter {
                character: glyph.character,
                x: (own.a * x + own.c * y + own.tx) / POINTS,
                y: (own.b * x + own.d * y + own.ty) / POINTS,
                size: size * scale / POINTS,
                in_picture: self.in_picture,
            });
            return;
        }
        let channel = |value: u8| f64::from(value) / 255.0;
        let color = glyph.paint.color;
        let (red, green, blue) = (channel(color.red), channel(color.green), channel(color.blue));
        let alpha = glyph.paint.opacity;
        CGContext::set_rgb_fill_color(Some(context), red, green, blue, alpha);
        let own = glyph.drawing.and_then(|own| {
            let id = u16::try_from(own.glyph.0).ok()?;
            Some((id, self.font(own.file, size)?, own.bold))
        });
        let Some((id, font, already_bold)) = own else {
            // 글꼴에 없는 글자는 빈 네모로 자리를 보여 준다.
            if !is_invisible(glyph.character) {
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
        let place = match glyph.sideways {
            true => CGAffineTransform {
                a: 0.0,
                b: glyph.stretch,
                c: 1.0,
                d: slant,
                ..place
            },
            false => place,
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
        if glyph.bold && !already_bold {
            CGContext::set_rgb_stroke_color(Some(context), red, green, blue, alpha);
            CGContext::set_line_width(Some(context), size * FAKE_BOLD);
            CGContext::set_text_drawing_mode(Some(context), CGTextDrawingMode::FillStroke);
        }
        let (mut id, mut origin) = (id, CGPoint { x: 0.0, y: 0.0 });
        // SAFETY: 두 포인터는 이 호출 동안 살아 있는 값 하나씩을 가리키고, 개수도 1이다.
        unsafe { font.draw_glyphs(NonNull::from(&mut id), NonNull::from(&mut origin), 1, context) };
        CGContext::restore_g_state(Some(context));
    }

    fn font(&mut self, file: FileId, size: f64) -> Option<CFRetained<CTFont>> {
        let fonts = &self.fonts;
        let opened = self
            .opened
            .entry(file)
            .or_insert_with(|| Source::open(&fonts.file(file)));
        let source = opened.as_ref()?;
        let key = (file, (size * 100.0).round() as i64);
        let sized = self.sized.entry(key).or_insert_with(|| source.sized(size));
        Some(sized.clone())
    }
}

/// 글꼴에 없어도 보일 것이 없는 글자: 빈칸, 줄 끝에서만 보이는 하이픈, 폭 없는 문자, 글의 방향을 바꾸는 문자
fn is_invisible(character: char) -> bool {
    character.is_whitespace()
        || matches!(character, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{feff}')
}

/// 크기를 정하기 전의 글꼴
enum Source {
    Installed(CFRetained<CTFontDescriptor>),
    Loaded(CFRetained<CGFont>),
}

impl Source {
    fn open(file: &FontFile) -> Option<Source> {
        let Some(path) = file.path() else {
            let provider = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(file.bytes())))?;
            return CGFont::with_data_provider(&provider).map(Source::Loaded);
        };
        let path = CFString::from_str(path.to_str()?);
        let url = CFURL::with_file_system_path(None, Some(&path), CFURLPathStyle::CFURLPOSIXPathStyle, false)?;
        // SAFETY: 배열에는 문서에 적힌 대로 글꼴 서술자만 들어 있고, 이름의 종류는 쓰기 전에 확인한다.
        let found = unsafe {
            let all = CTFontManagerCreateFontDescriptorsFromURL(&url)?;
            let all = all.cast_unchecked::<CTFontDescriptor>();
            let same = |own: &CFRetained<CTFontDescriptor>| {
                let name = own.attribute(kCTFontNameAttribute);
                let name = name.and_then(|name| name.downcast::<CFString>().ok());
                name.is_some_and(|name| name.to_string() == file.name())
            };
            // 파일 하나에 여러 글꼴이 들어 있으면 이름으로 고른다.
            all.iter().find(same).or_else(|| all.get(0))
        };
        found.map(Source::Installed)
    }

    fn sized(&self, size: f64) -> CFRetained<CTFont> {
        // SAFETY: 행렬 포인터는 null이어도 되고, 그러면 항등 행렬을 쓴다.
        unsafe {
            match self {
                Source::Installed(font) => CTFont::with_font_descriptor(font, size, std::ptr::null()),
                Source::Loaded(font) => CTFont::with_graphics_font(font, size, std::ptr::null(), None),
            }
        }
    }
}
