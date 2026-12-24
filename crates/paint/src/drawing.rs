//! 그리기 명령(`geom::drawing`)을 CoreGraphics로 그린다. 도형, 표의 선, 그림, 수식, 차트, 옛 그림이 모두 이것을 지난다.

use crate::{
    equation,
    painter::{Look, POINTS, Painter},
};
use doocom_fonts::Request;
use doocom_geom::drawing::{
    Cap, Drawing, Fill, FillRule, Gradient, GradientShape, Group, Item, Join, Paint, Path, Pattern, Picture, Pixels,
    Point, Rect, Segment, Stroke, Text, Transform,
};
use objc2_core_foundation::{CFData, CFRetained, CGAffineTransform, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGContext, CGDataProvider, CGGradient,
    CGGradientDrawingOptions, CGImage, CGImageAlphaInfo, CGLineCap, CGLineJoin,
};
use std::sync::Arc;

/// 폭이 0인 선의 굵기(포인트). 화면과 인쇄에서 보이는 가장 가는 선이다.
const HAIRLINE: f64 = 0.24;
/// 네모난 그러데이션을 나눠 칠하는 겹의 수
const SQUARE_STEPS: usize = 128;

/// 풀어 놓은 그림마다 만들어 둔 이미지. 열쇠는 내용이 있는 자리이고, 그 자리가 다른 그림에 다시 쓰이지 않게 내용을 함께 갖는다.
pub(crate) type Images = std::collections::HashMap<usize, (Arc<[u8]>, Option<CFRetained<CGImage>>)>;

impl Painter {
    /// 왼쪽 위 귀퉁이를 `at`(HWPUNIT)에 두고 그린다. 좌표계는 `draw`와 같다.
    pub fn draw_drawing(&mut self, context: &CGContext, drawing: &Drawing, at: Point) {
        saved(context, || {
            CGContext::translate_ctm(Some(context), at.x * POINTS, at.y * POINTS);
            self.items(context, &drawing.items);
        });
    }

    pub(crate) fn items(&mut self, context: &CGContext, items: &[Item]) {
        for item in items {
            match item {
                Item::Path(path) => self.path(context, path),
                Item::Text(text) => self.text(context, text),
                Item::Picture(picture) => self.picture(context, picture),
                Item::Group(group) => saved(context, || self.group(context, group)),
            }
        }
    }

    fn group(&mut self, context: &CGContext, group: &Group) {
        CGContext::concat_ctm(Some(context), matrix(&group.transform));
        if let Some((segments, rule)) = &group.clip {
            trace(context, segments);
            clip(context, *rule);
        }
        self.items(context, &group.items);
    }

    fn path(&mut self, context: &CGContext, path: &Path) {
        match &path.fill {
            None => {}
            Some(Fill::Solid(paint)) => {
                trace(context, &path.segments);
                fill_with(context, *paint);
                match path.rule {
                    FillRule::NonZero => CGContext::fill_path(Some(context)),
                    FillRule::EvenOdd => CGContext::eo_fill_path(Some(context)),
                }
            }
            Some(Fill::Gradient(gradient)) => saved(context, || {
                trace(context, &path.segments);
                clip(context, path.rule);
                shade(context, gradient);
            }),
            Some(Fill::Pattern(pattern)) => saved(context, || {
                trace(context, &path.segments);
                clip(context, path.rule);
                self.tile(context, pattern);
            }),
        }
        if let Some(stroke) = &path.stroke {
            trace(context, &path.segments);
            stroke_with(context, stroke);
            CGContext::stroke_path(Some(context));
        }
    }

    fn picture(&mut self, context: &CGContext, picture: &Picture) {
        let Some(image) = self.image(&picture.pixels) else {
            return;
        };
        saved(context, || {
            let area = upright(context, &picture.area);
            CGContext::draw_image(Some(context), area, Some(&image));
        });
    }

    fn tile(&mut self, context: &CGContext, pattern: &Pattern) {
        // 한 장이 화면의 점보다 훨씬 작으면 셀 수 없이 많이 그리게 된다.
        if pattern.area.width <= 0.0 || pattern.area.height <= 0.0 {
            return;
        }
        let Some(image) = self.image(&pattern.tile) else {
            return;
        };
        let area = upright(context, &pattern.area);
        CGContext::draw_tiled_image(Some(context), area, Some(&image));
    }

    fn image(&mut self, pixels: &Pixels) -> Option<CFRetained<CGImage>> {
        let key = pixels.data.as_ptr() as usize;
        let (_, image) = self
            .images
            .entry(key)
            .or_insert_with(|| (pixels.data.clone(), image_of(pixels)));
        image.clone()
    }

    fn text(&mut self, context: &CGContext, text: &Text) {
        let equation = equation::face(self, &text.font, text.bold, text.italic);
        let face = equation.unwrap_or_else(|| {
            self.fonts.face(Request {
                name: &text.font,
                bold: text.bold,
                ..Request::default()
            })
        });
        let mut natural = 0.0;
        for (index, character) in text.text.chars().enumerate() {
            let x = text.advances.get(index).copied().unwrap_or(natural);
            let drawing = match equation {
                Some(face) => equation::drawing(self, face, character),
                None => self.fonts.drawing(face, character),
            };
            natural = x + drawing.map_or(0.5, |own| own.em) * text.size;
            let (shift, stretch) = match (equation, drawing) {
                (Some(face), Some(own)) => equation::fitted(self, face, character, own),
                _ => (0.0, 1.0),
            };
            let slanted =
                equation.is_some() && drawing.is_some_and(|own| self.fonts.file(own.file).name().contains("Italic"));
            let look = Look {
                character,
                drawing,
                x: (text.origin.x + x + shift * text.size) * POINTS,
                y: text.origin.y * POINTS,
                size: text.size * POINTS,
                stretch,
                bold: text.bold,
                italic: text.italic && !slanted,
                sideways: false,
                paint: text.paint,
            };
            self.draw_look(context, &look);
        }
    }
}

/// 그리는 상태를 바꾸고 되돌린다.
pub(crate) fn saved(context: &CGContext, draw: impl FnOnce()) {
    CGContext::save_g_state(Some(context));
    draw();
    CGContext::restore_g_state(Some(context));
}

fn matrix(own: &Transform) -> CGAffineTransform {
    CGAffineTransform {
        a: own.a,
        b: own.b,
        c: own.c,
        d: own.d,
        tx: own.tx * POINTS,
        ty: own.ty * POINTS,
    }
}

fn point(own: Point) -> CGPoint {
    CGPoint {
        x: own.x * POINTS,
        y: own.y * POINTS,
    }
}

/// 이미지는 아래에서 위로 그려지므로 자리를 뒤집는다. 돌려준 네모에 그리면 제대로 선다.
fn upright(context: &CGContext, area: &Rect) -> CGRect {
    let size = CGSize {
        width: area.width * POINTS,
        height: area.height * POINTS,
    };
    let flip = CGAffineTransform {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: -1.0,
        tx: area.x * POINTS,
        ty: area.y * POINTS + size.height,
    };
    CGContext::concat_ctm(Some(context), flip);
    CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size,
    }
}

pub(crate) fn trace(context: &CGContext, segments: &[Segment]) {
    let context = Some(context);
    CGContext::begin_path(context);
    // 옮기기 없이 시작하는 길은 첫 점에서 시작한다.
    let mut started = false;
    let mut start = |at: CGPoint| {
        if !std::mem::replace(&mut started, true) {
            CGContext::move_to_point(context, at.x, at.y);
        }
    };
    for segment in segments {
        match *segment {
            Segment::Move(at) => {
                let at = point(at);
                start(at);
                CGContext::move_to_point(context, at.x, at.y);
            }
            Segment::Line(at) => {
                let at = point(at);
                start(at);
                CGContext::add_line_to_point(context, at.x, at.y);
            }
            Segment::Curve(one, two, end) => {
                let (one, two, end) = (point(one), point(two), point(end));
                start(one);
                CGContext::add_curve_to_point(context, one.x, one.y, two.x, two.y, end.x, end.y);
            }
            Segment::Close => CGContext::close_path(context),
        }
    }
}

pub(crate) fn clip(context: &CGContext, rule: FillRule) {
    match rule {
        FillRule::NonZero => CGContext::clip(Some(context)),
        FillRule::EvenOdd => CGContext::eo_clip(Some(context)),
    }
}

fn channels(paint: Paint) -> [f64; 4] {
    let of = |value: u8| f64::from(value) / 255.0;
    let color = paint.color;
    [of(color.red), of(color.green), of(color.blue), paint.opacity]
}

fn fill_with(context: &CGContext, paint: Paint) {
    let [red, green, blue, alpha] = channels(paint);
    CGContext::set_rgb_fill_color(Some(context), red, green, blue, alpha);
}

fn stroke_with(context: &CGContext, stroke: &Stroke) {
    let [red, green, blue, alpha] = channels(stroke.paint);
    let context = Some(context);
    CGContext::set_rgb_stroke_color(context, red, green, blue, alpha);
    CGContext::set_line_width(context, (stroke.width * POINTS).max(HAIRLINE));
    CGContext::set_line_cap(
        context,
        match stroke.cap {
            Cap::Butt => CGLineCap::Butt,
            Cap::Round => CGLineCap::Round,
            Cap::Square => CGLineCap::Square,
        },
    );
    CGContext::set_line_join(
        context,
        match stroke.join {
            Join::Miter => CGLineJoin::Miter,
            Join::Round => CGLineJoin::Round,
            Join::Bevel => CGLineJoin::Bevel,
        },
    );
    // 길이가 모두 0인 점선은 그을 수 없다.
    let dash: Vec<f64> = stroke.dash.iter().map(|length| length.max(0.0) * POINTS).collect();
    let dash = if dash.iter().sum::<f64>() > 0.0 { &dash[..] } else { &[] };
    // SAFETY: 포인터와 개수는 이 호출 동안 살아 있는 같은 배열의 것이다.
    unsafe { CGContext::set_line_dash(context, 0.0, dash.as_ptr(), dash.len()) };
}

fn shade(context: &CGContext, own: &Gradient) {
    let Some(gradient) = gradient_of(&own.stops) else {
        return;
    };
    let (context, gradient) = (Some(context), Some(&*gradient));
    let beyond = CGGradientDrawingOptions::DrawsBeforeStartLocation | CGGradientDrawingOptions::DrawsAfterEndLocation;
    match own.shape {
        GradientShape::Linear { from, to } => {
            CGContext::draw_linear_gradient(context, gradient, point(from), point(to), beyond);
        }
        GradientShape::Radial { center, radius } => {
            let center = point(center);
            CGContext::draw_radial_gradient(context, gradient, center, 0.0, center, radius * POINTS, beyond);
        }
        GradientShape::Conical { center, angle } => {
            // y가 아래로 커지는 좌표계라 각이 커지는 쪽이 시계 방향이다.
            if let Some(context) = context {
                CGContext::draw_conic_gradient(context, gradient, point(center), angle.to_radians());
            }
        }
        GradientShape::Square {
            center,
            half_width,
            half_height,
        } => {
            // 바깥에서 안으로 네모를 겹쳐 칠한다. 가장 바깥의 색은 네모 밖까지 채운다.
            fill_with_all(own.stops.last().map(|(_, paint)| *paint), context);
            for step in (0..SQUARE_STEPS).rev() {
                let at = (step as f64 + 0.5) / SQUARE_STEPS as f64;
                let outer = (step + 1) as f64 / SQUARE_STEPS as f64;
                if let (Some(paint), Some(context)) = (color_at(&own.stops, at), context) {
                    fill_with(context, paint);
                    let corner = point(Point {
                        x: center.x - half_width * outer,
                        y: center.y - half_height * outer,
                    });
                    let size = CGSize {
                        width: half_width * 2.0 * outer * POINTS,
                        height: half_height * 2.0 * outer * POINTS,
                    };
                    CGContext::fill_rect(Some(context), CGRect { origin: corner, size });
                }
            }
        }
    }
}

fn fill_with_all(paint: Option<Paint>, context: Option<&CGContext>) {
    if let (Some(paint), Some(context)) = (paint, context) {
        fill_with(context, paint);
        CGContext::fill_rect(Some(context), CGContext::clip_bounding_box(Some(context)));
    }
}

fn color_at(stops: &[(f64, Paint)], at: f64) -> Option<Paint> {
    let after = stops.iter().position(|(place, _)| *place >= at);
    let (Some(after), Some(last)) = (after, stops.last()) else {
        return stops.last().map(|(_, paint)| *paint);
    };
    let Some(((from, one), (to, two))) = after.checked_sub(1).map(|before| (stops[before], stops[after])) else {
        return stops.first().or(Some(last)).map(|(_, paint)| *paint);
    };
    let part = if to > from { (at - from) / (to - from) } else { 1.0 };
    let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * part).round() as u8;
    Some(Paint {
        color: doocom_geom::color::Color {
            red: mix(one.color.red, two.color.red),
            green: mix(one.color.green, two.color.green),
            blue: mix(one.color.blue, two.color.blue),
        },
        opacity: one.opacity + (two.opacity - one.opacity) * part,
    })
}

fn gradient_of(stops: &[(f64, Paint)]) -> Option<CFRetained<CGGradient>> {
    let space = CGColorSpace::new_device_rgb();
    let colors: Vec<f64> = stops.iter().flat_map(|(_, paint)| channels(*paint)).collect();
    let places: Vec<f64> = stops.iter().map(|(place, _)| place.clamp(0.0, 1.0)).collect();
    if stops.is_empty() {
        return None;
    }
    // SAFETY: 색은 자리마다 네 값이고, 두 배열은 이 호출 동안 살아 있으며 개수가 맞는다.
    unsafe { CGGradient::with_color_components(space.as_deref(), colors.as_ptr(), places.as_ptr(), stops.len()) }
}

pub(crate) fn image_of(pixels: &Pixels) -> Option<CFRetained<CGImage>> {
    let (width, height) = (pixels.width as usize, pixels.height as usize);
    if width == 0 || height == 0 || pixels.data.len() < width.checked_mul(height)?.checked_mul(4)? {
        return None;
    }
    let provider = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(&pixels.data)))?;
    let space = CGColorSpace::new_device_rgb()?;
    let alpha = CGBitmapInfo(CGImageAlphaInfo::Last.0);
    // SAFETY: 줄마다 `width * 4`바이트씩 `height`줄이 있음을 위에서 확인했다. 값을 바꾸는 표는 없어도 된다.
    unsafe {
        CGImage::new(
            width,
            height,
            8,
            32,
            width * 4,
            Some(&space),
            alpha,
            Some(&provider),
            std::ptr::null(),
            true,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}
