//! 쪽을 화면이 아닌 곳에 그린다: PNG와 PDF. 화면과 같은 코드로 그리므로 모습이 같다.

use crate::{
    painter::{POINTS, Painter},
    resources::{Resources, metafile},
};
use doocom_layout::Page;
use objc2_core_foundation::{
    CFData, CFDictionary, CFMutableData, CFRetained, CFString, CFType, CGAffineTransform, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGContext, CGDataConsumer, CGImage,
    CGImageAlphaInfo, CGPDFContextBeginPage, CGPDFContextClose, CGPDFContextCreate, CGPDFContextEndPage,
    kCGColorSpaceSRGB, kCGPDFContextAuthor, kCGPDFContextMediaBox, kCGPDFContextTitle,
};
use objc2_image_io::CGImageDestination;

/// PNG 한 변의 상한(점). 넘으면 비율을 지키며 줄인다.
const LONGEST: f64 = 16_384.0;

/// 빈 그림 위에 그리는 자리. 왼쪽 아래가 원점이고 위로 커진다.
pub(crate) fn bitmap(width: usize, height: usize) -> Option<CFRetained<CGContext>> {
    // SAFETY: 이름은 CoreGraphics가 갖고 있는, 바뀌지 않는 문자열이다.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let info = CGImageAlphaInfo::NoneSkipLast.0;
    // SAFETY: 자리를 주지 않으면 CoreGraphics가 크기에 맞게 잡아 갖는다.
    unsafe { CGBitmapContextCreate(std::ptr::null_mut(), width, height, 8, 0, Some(&space), info) }
}

/// 흰 종이를 깐 `bitmap`
fn white(width: f64, height: f64) -> Option<CFRetained<CGContext>> {
    let context = bitmap(width as usize, height as usize)?;
    CGContext::set_rgb_fill_color(Some(&context), 1.0, 1.0, 1.0, 1.0);
    let whole = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize { width, height },
    };
    CGContext::fill_rect(Some(&context), whole);
    Some(context)
}

impl Painter {
    /// 쪽 하나를 흰 종이 위에 그린 PNG. `dpi`는 1인치의 점 수다. 그릴 수 없는 크기의 종이면 `None`이다.
    pub fn png(&mut self, page: &Page, resources: &dyn Resources, dpi: f64) -> Option<Vec<u8>> {
        let paper = paper_of(page)?;
        let scale = (dpi / 72.0).min(LONGEST / paper.width.max(paper.height));
        let (width, height) = ((paper.width * scale).ceil(), (paper.height * scale).ceil());
        let context = white(width, height)?;
        CGContext::concat_ctm(Some(&context), downward(scale, height));
        self.draw(&context, page, resources);
        encoded(&*CGBitmapContextCreateImage(Some(&context))?)
    }

    /// 옛 그림(WMF, EMF) 하나를 그 크기의 흰 바탕에 그린 PNG. 풀지 못하면 `None`이다.
    pub fn metafile_png(&mut self, bytes: &[u8]) -> Option<Vec<u8>> {
        /// 인쇄해도 흐리지 않은 해상도. 크기를 손톱만 하게 적거나 벽보만 하게 적은 그림이 많아 긴 변의 점 수를 이 안에 둔다.
        const DPI: f64 = 300.0;
        const LONG: (f64, f64) = (1_000.0, 4_000.0);
        let drawing = metafile(bytes)?;
        let (width, height) = (drawing.width * POINTS, drawing.height * POINTS);
        let long = width.max(height);
        let scale = (DPI / 72.0).clamp(LONG.0 / long, LONG.1 / long);
        let (width, height) = ((width * scale).ceil().max(1.0), (height * scale).ceil().max(1.0));
        let context = white(width, height)?;
        let whole = CGRect {
            origin: CGPoint { x: 0.0, y: 0.0 },
            size: CGSize { width, height },
        };
        CGContext::concat_ctm(Some(&context), downward(1.0, height));
        self.fitted(&context, &drawing, whole);
        encoded(&*CGBitmapContextCreateImage(Some(&context))?)
    }

    /// 쪽들을 차례로 담은 PDF. 글자는 고르고 찾을 수 있다. 종이의 크기는 쪽마다 다를 수 있다. 쪽 하나를 그릴 때마다 그린 수로 `goes_on`을 부르고, 거짓을 주면 그만두고 `None`이다.
    pub fn pdf<'a>(
        &mut self,
        pages: impl Iterator<Item = &'a Page>,
        resources: &dyn Resources,
        title: &str,
        author: &str,
        mut goes_on: impl FnMut(usize) -> bool,
    ) -> Option<Vec<u8>> {
        let data = CFMutableData::new(None, 0)?;
        let consumer = CGDataConsumer::with_cf_data(Some(&data))?;
        let (title, author) = (CFString::from_str(title), CFString::from_str(author));
        // SAFETY: 열쇠는 CoreGraphics가 갖고 있는 문자열이고 값은 문서에 적힌 대로 문자열이다. 종이의 크기는 쪽마다 따로 준다.
        let context = unsafe {
            let info = CFDictionary::from_slices(&[kCGPDFContextTitle, kCGPDFContextAuthor], &[&*title, &*author]);
            CGPDFContextCreate(Some(&consumer), std::ptr::null(), Some(info.as_opaque()))
        }?;
        for (index, page) in pages.enumerate() {
            let paper = CGRect {
                origin: CGPoint { x: 0.0, y: 0.0 },
                size: paper_of(page)?,
            };
            // SAFETY: `CGRect`는 실수 네 개로 된 C 구조체라 바이트로 읽을 수 있고, 값은 문서에 적힌 대로 그 바이트를 담은 `CFData`다.
            unsafe {
                let bytes = std::slice::from_raw_parts((&raw const paper).cast::<u8>(), size_of::<CGRect>());
                let area = CFData::from_bytes(bytes);
                let area: &CFType = area.as_ref();
                let info = CFDictionary::from_slices(&[kCGPDFContextMediaBox], &[area]);
                CGPDFContextBeginPage(Some(&context), Some(info.as_opaque()));
            }
            CGContext::concat_ctm(Some(&context), downward(1.0, paper.size.height));
            self.draw(&context, page, resources);
            CGPDFContextEndPage(Some(&context));
            if !goes_on(index + 1) {
                return None;
            }
        }
        CGPDFContextClose(Some(&context));
        Some(data.to_vec())
    }
}

/// 종이의 크기(포인트). 깨진 문서의 크기로는 그리지 않는다.
fn paper_of(page: &Page) -> Option<CGSize> {
    let points = |length: doocom_geom::unit::HwpUnit| f64::from(length.0) * POINTS;
    let size = CGSize {
        width: points(page.setup().width),
        height: points(page.setup().height),
    };
    (size.width >= 1.0 && size.height >= 1.0).then_some(size)
}

/// 왼쪽 위가 원점이고 아래로 커지는 좌표계로 바꾼다.
fn downward(scale: f64, height: f64) -> CGAffineTransform {
    CGAffineTransform {
        a: scale,
        b: 0.0,
        c: 0.0,
        d: -scale,
        tx: 0.0,
        ty: height,
    }
}

fn encoded(image: &CGImage) -> Option<Vec<u8>> {
    let data = CFMutableData::new(None, 0)?;
    let png = CFString::from_static_str("public.png");
    // SAFETY: 그림 하나를 담는다고 했고 하나를 담는다.
    unsafe {
        let file = CGImageDestination::with_data(&data, &png, 1, None)?;
        file.add_image(image, None);
        file.finalize().then(|| data.to_vec())
    }
}
