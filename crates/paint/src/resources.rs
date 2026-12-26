//! 문서에 든 그림과 OLE 개체를 그릴 수 있는 것으로 푼다. 한 번 푼 것은 `Painter`가 기억한다.

use crate::drawing::image_of;
use doocom_geom::drawing::{Drawing, Pixels};
use doocom_model::{
    resource::ResourceData,
    source_token::SourceToken,
    style::{Image, ImageEffect, ResourceId},
};
use objc2_core_foundation::{CFData, CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo, CGInterpolationQuality,
};
use objc2_image_io::CGImageSource;
use std::{collections::HashMap, rc::Rc, sync::Arc};

/// 문서에 든 자료를 내주는 것
pub trait Resources {
    fn data(&self, id: ResourceId) -> Option<&ResourceData>;
    /// 원본에 있는 자료의 내용
    fn stored(&self, token: SourceToken) -> Option<Vec<u8>>;
}

/// 그림이 없는 문서
pub struct NoResources;

impl Resources for NoResources {
    fn data(&self, _: ResourceId) -> Option<&ResourceData> {
        None
    }

    fn stored(&self, _: SourceToken) -> Option<Vec<u8>> {
        None
    }
}

/// 푼 것
pub(crate) enum Opened {
    Image(CFRetained<CGImage>),
    /// 옛 그림(WMF, EMF)
    Drawing(Drawing),
    Embedded {
        chart: Option<Vec<u8>>,
        presentation: Option<Drawing>,
    },
    /// 파일로 있는 차트 자료
    Chart(Vec<u8>),
}

/// 번호가 같아도 되돌리기 뒤에 다른 그림이 될 수 있어, 번호가 아니라 내용의 이름표로 기억한다.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    Stored(SourceToken),
    /// 메모리에 있는 내용의 자리. 그 자리가 다시 쓰이지 않게 `Cache`가 내용을 함께 갖는다.
    New(usize),
}

struct Held {
    /// 메모리에 있던 내용. 놓으면 그 자리에 다른 그림이 올 수 있다.
    _content: Option<Arc<[u8]>>,
    opened: Option<Rc<Opened>>,
}

#[derive(Default)]
pub(crate) struct Cache {
    opened: HashMap<Key, Held>,
    /// 밝기나 효과를 바꾼 그림
    adjusted: HashMap<(Key, Image), Option<CFRetained<CGImage>>>,
}

impl Cache {
    pub fn open(&mut self, resources: &dyn Resources, id: ResourceId) -> Option<(Key, Rc<Opened>)> {
        let data = resources.data(id)?;
        let key = match data {
            ResourceData::Stored(token) => Key::Stored(*token),
            ResourceData::New(own) => Key::New(own.as_ptr() as usize),
            // 문서 밖의 파일은 열지 않는다. 받은 문서가 이 컴퓨터의 파일을 가리킬 수 있다.
            ResourceData::Linked(_) | ResourceData::Missing => return None,
        };
        let held = self.opened.entry(key).or_insert_with(|| match data {
            ResourceData::New(own) => Held {
                _content: Some(own.clone()),
                opened: open(own),
            },
            ResourceData::Stored(token) => Held {
                _content: None,
                opened: resources.stored(*token).and_then(|own| open(&own)),
            },
            _ => Held {
                _content: None,
                opened: None,
            },
        });
        Some((key, held.opened.clone()?))
    }

    /// 문서가 정한 밝기, 명암, 효과를 입힌 그림
    pub fn adjusted(&mut self, key: Key, original: &CGImage, look: &Image) -> Option<CFRetained<CGImage>> {
        let own = self.adjusted.entry((key, *look));
        own.or_insert_with(|| adjust(original, look)).clone()
    }
}

fn open(bytes: &[u8]) -> Option<Rc<Opened>> {
    if let Some(own) = doocom_ole::contents(bytes) {
        let presentation = own.presentation.as_deref().and_then(metafile);
        return Some(Rc::new(Opened::Embedded {
            chart: own.chart,
            presentation,
        }));
    }
    let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes).trim_ascii_start();
    let opened = match metafile(bytes) {
        Some(own) => Opened::Drawing(own),
        // 성진: SVG는 풀지 못한다. ImageIO가 읽지 못하고, 문서에는 대개 같은 그림의 PNG가 함께 있다.
        None if text.starts_with(b"<") => Opened::Chart(bytes.to_vec()),
        None => Opened::Image(decode(bytes)?),
    };
    Some(Rc::new(opened))
}

/// 옛 그림을 푼 것. 크기가 없는 것은 그릴 수 없다.
pub(crate) fn metafile(bytes: &[u8]) -> Option<Drawing> {
    let own = doocom_metafile::parse(bytes).ok()?.drawing;
    (own.width > 0.0 && own.height > 0.0).then_some(own)
}

fn decode(bytes: &[u8]) -> Option<CFRetained<CGImage>> {
    let data = CFData::from_bytes(bytes);
    // SAFETY: 선택 사항은 주지 않는다. 풀지 못하면 null을 준다.
    unsafe { CGImageSource::with_data(&data, None)?.image_at_index(0, None) }
}

fn adjust(original: &CGImage, look: &Image) -> Option<CFRetained<CGImage>> {
    /// 몇십 KB의 압축 그림이 수십억 점일 수 있다. 이보다 크면 줄여서 바꾼다. A4에 가득 찬 그림이 600dpi에서 3,500만 점이다.
    const MOST: f64 = 40e6;
    let (width, height) = (CGImage::width(Some(original)), CGImage::height(Some(original)));
    let shrink = (MOST / (width as f64 * height as f64)).sqrt().min(1.0);
    let [width, height] = [width, height].map(|own| ((own as f64 * shrink) as usize).max(own.min(1)));
    let mut data = pixels(original, width, height)?;
    let gray = |pixel: &[u8]| 0.299 * f64::from(pixel[0]) + 0.587 * f64::from(pixel[1]) + 0.114 * f64::from(pixel[2]);
    // 성진: 밝기와 명암의 식은 어림한 것이다. 한글의 PDF에서 재면 바꾼다.
    let (brightness, contrast) = (f64::from(look.brightness) / 100.0, f64::from(look.contrast) / 100.0);
    let slope = if contrast >= 1.0 {
        255.0
    } else {
        (1.0 + contrast.max(-1.0)) / (1.0 - contrast.max(0.0))
    };
    let level = |value: f64| ((value / 255.0 - 0.5) * slope + 0.5 + brightness).clamp(0.0, 1.0) * 255.0;
    for pixel in data.as_chunks_mut::<4>().0 {
        match look.effect {
            ImageEffect::Original => {
                for value in &mut pixel[..3] {
                    *value = level(f64::from(*value)).round() as u8;
                }
            }
            ImageEffect::Grayscale => {
                let own = level(gray(pixel)).round() as u8;
                pixel[..3].fill(own);
            }
            ImageEffect::BlackWhite | ImageEffect::Pattern => {
                let own = if level(gray(pixel)) < 127.5 { 0 } else { 255 };
                pixel[..3].fill(own);
            }
        }
    }
    image_of(&Pixels {
        width: u32::try_from(width).ok()?,
        height: u32::try_from(height).ok()?,
        data: data.into(),
    })
}

/// 그림을 빨강·초록·파랑·불투명도로 푼 것
fn pixels(image: &CGImage, width: usize, height: usize) -> Option<Vec<u8>> {
    let length = width.checked_mul(height)?.checked_mul(4)?;
    if length == 0 {
        return None;
    }
    let mut data = vec![0_u8; length];
    let space = CGColorSpace::new_device_rgb()?;
    // SAFETY: `data`는 줄마다 `width * 4`바이트씩 `height`줄이고, 이 함수가 끝날 때까지 살아 있다. 그림판은 그 전에 버려진다.
    let context = unsafe {
        let premultiplied = CGImageAlphaInfo::PremultipliedLast.0;
        CGBitmapContextCreate(
            data.as_mut_ptr().cast(),
            width,
            height,
            8,
            width * 4,
            Some(&space),
            premultiplied,
        )
    }?;
    CGContext::set_interpolation_quality(Some(&context), CGInterpolationQuality::None);
    let size = CGSize {
        width: width as f64,
        height: height as f64,
    };
    let origin = CGPoint { x: 0.0, y: 0.0 };
    CGContext::draw_image(Some(&context), CGRect { origin, size }, Some(image));
    drop(context);
    for pixel in data.as_chunks_mut::<4>().0 {
        let alpha = pixel[3];
        if alpha != 0 && alpha != 255 {
            for value in &mut pixel[..3] {
                *value = (u32::from(*value) * 255 / u32::from(alpha)).min(255) as u8;
            }
        }
    }
    Some(data)
}
