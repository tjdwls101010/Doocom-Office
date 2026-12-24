//! 쪽의 그릴 것(`doocom_layout::Mark`)을 차례대로 그린다.

use crate::{
    drawing::{clip, saved, trace},
    painter::{POINTS, Painter},
    resources::{Opened, Resources},
};
use doocom_fonts::Request;
use doocom_geom::{
    color::Color,
    drawing::{Drawing, FillRule, Rect, Transform},
};
use doocom_layout::{BackdropMark, EmbeddedMark, EquationMark, Mark, PictureMark};
use doocom_model::style::{Image, ImageEffect};
use objc2_core_foundation::{CFRetained, CGAffineTransform, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGContext, CGImage};
use std::{cell::RefCell, rc::Rc};

/// 해상도를 모르는 그림의 한 화소(HWPUNIT). 96dpi다.
const PIXEL: f64 = 75.0;

/// 다시 그릴 때 수식과 차트를 새로 짜지 않게 기억해 둔 그림들
#[derive(Default)]
pub(crate) struct Composed {
    equations: std::collections::HashMap<EquationKey, Rc<Drawing>>,
    charts: std::collections::HashMap<(crate::resources::Key, u64, u64), Option<Rc<Drawing>>>,
}

/// 스크립트, 크기, 색, 글꼴
type EquationKey = (String, i32, Color, String);

impl Painter {
    pub(crate) fn mark(&mut self, context: &CGContext, mark: &Mark, resources: &dyn Resources) {
        match mark {
            Mark::Item(item) => self.items(context, std::slice::from_ref(item)),
            Mark::Glyph(glyph) => self.glyph(context, glyph),
            Mark::Picture(own) => self.document_picture(context, own, resources),
            Mark::Backdrop(own) => self.backdrop(context, own, resources),
            Mark::Embedded(own) => self.embedded(context, own, resources),
            Mark::Equation(own) => self.equation(context, own),
        }
    }

    fn document_picture(&mut self, context: &CGContext, own: &PictureMark, resources: &dyn Resources) {
        let opened = own.image.and_then(|image| {
            let (key, opened) = self.resources.open(resources, image.resource)?;
            Some((image, key, opened))
        });
        let Some((image, key, opened)) = opened else {
            missing(context, &own.place);
            return;
        };
        let picture = match &*opened {
            Opened::Image(original) => self.look(key, original, &image),
            _ => None,
        };
        // 원본에서 보일 부분의 비율: 왼쪽, 위, 오른쪽, 아래
        let part = own.crop.and_then(|(crop, source)| {
            let pixels = |count: usize| count as f64 * PIXEL;
            let natural = picture
                .as_deref()
                .map(|own| (pixels(CGImage::width(Some(own))), pixels(CGImage::height(Some(own)))));
            let source = source.map(|own| (f64::from(own.width.0), f64::from(own.height.0)));
            let (width, height) = source.filter(|own| own.0 > 0.0 && own.1 > 0.0).or(natural)?;
            let part = [
                f64::from(crop.left.0) / width,
                f64::from(crop.top.0) / height,
                f64::from(crop.right.0) / width,
                f64::from(crop.bottom.0) / height,
            ];
            // 온전한 그림을 자른다고 적은 것은 반올림의 차이다.
            let whole = part
                .iter()
                .zip([0.0, 0.0, 1.0, 1.0])
                .all(|(own, all)| (own - all).abs() < 0.004);
            (!whole).then_some(part)
        });
        let [left, top, right, bottom] = part.unwrap_or([0.0, 0.0, 1.0, 1.0]);
        saved(context, || {
            CGContext::concat_ctm(Some(context), scaled(&own.place));
            CGContext::set_alpha(Some(context), own.opacity);
            if part.is_some() {
                CGContext::clip_to_rect(Some(context), rect(0.0, 0.0, 1.0, 1.0));
            }
            // 원본 전체가 놓이는 네모. 보일 부분이 1×1에 꼭 맞는다.
            let (width, height) = (1.0 / (right - left), 1.0 / (bottom - top));
            let whole = rect(-left * width, -top * height, width, height);
            match (&*opened, picture) {
                (_, Some(picture)) => upright(context, whole, &picture),
                (Opened::Drawing(drawing), _) => self.fitted(context, drawing, whole),
                (
                    Opened::Embedded {
                        presentation: Some(drawing),
                        ..
                    },
                    _,
                ) => self.fitted(context, drawing, whole),
                _ => {}
            }
        });
    }

    /// 밝기나 효과를 바꾸지 않은 그림은 그대로 쓴다.
    fn look(
        &mut self,
        key: crate::resources::Key,
        original: &CFRetained<CGImage>,
        image: &Image,
    ) -> Option<CFRetained<CGImage>> {
        if (image.brightness, image.contrast, image.effect) == (0, 0, ImageEffect::Original) {
            return Some(original.clone());
        }
        self.resources.adjusted(key, original, image)
    }

    /// 규칙 "면을 채우는 그림": 0~4는 바둑판(전체, 위, 아래, 왼쪽, 오른쪽), 5는 크기에 맞추기, 6~14는 한 장을 가운데·위·아래와 왼쪽·오른쪽에 붙이기다.
    fn backdrop(&mut self, context: &CGContext, own: &BackdropMark, resources: &dyn Resources) {
        let Some((key, opened)) = self.resources.open(resources, own.image.resource) else {
            return;
        };
        let area = own.area;
        let around = rect(
            area.x * POINTS,
            area.y * POINTS,
            area.width * POINTS,
            area.height * POINTS,
        );
        let picture = match &*opened {
            Opened::Image(original) => self.look(key, original, &own.image),
            _ => None,
        };
        saved(context, || {
            trace(context, &own.outline);
            clip(context, FillRule::NonZero);
            CGContext::set_alpha(Some(context), own.opacity);
            let Some(picture) = picture else {
                if let Opened::Drawing(drawing) = &*opened {
                    self.fitted(context, drawing, around);
                }
                return;
            };
            // 바둑판이 아니면 면보다 큰 그림은 면에 맞춰 줄인다. 가로와 세로를 따로 줄인다(`issue8575/shape_image_fill`의 여섯 도형).
            let tiles = own.mode <= 4;
            let natural = |count: usize, room: f64| {
                let own = count as f64 * PIXEL * POINTS;
                if tiles { own } else { own.min(room) }
            };
            let (width, height) = (
                natural(CGImage::width(Some(&picture)), around.size.width),
                natural(CGImage::height(Some(&picture)), around.size.height),
            );
            let left = around.origin.x;
            let top = around.origin.y;
            let (room, drop) = (around.size.width - width, around.size.height - height);
            // 가로와 세로로 붙이는 자리: 0은 왼쪽이나 위, 1은 가운데, 2는 오른쪽이나 아래
            let (across, down) = match own.mode {
                6 => (1, 1),
                7 => (1, 0),
                8 => (1, 2),
                9 => (0, 1),
                2 | 11 => (0, 2),
                12 => (2, 1),
                4 | 13 => (2, 0),
                14 => (2, 2),
                _ => (0, 0),
            };
            let at = |place: i32, room: f64| f64::from(place) * room / 2.0;
            let one = rect(left + at(across, room), top + at(down, drop), width, height);
            match own.mode {
                5 => upright(context, around, &picture),
                0..=4 => {
                    let strip = match own.mode {
                        1 | 2 => rect(left, one.origin.y, around.size.width, height),
                        3 | 4 => rect(one.origin.x, top, width, around.size.height),
                        _ => around,
                    };
                    CGContext::clip_to_rect(Some(context), strip);
                    turn_over(context, one);
                    let tile = rect(0.0, 0.0, one.size.width, one.size.height);
                    if tile.size.width > 0.0 && tile.size.height > 0.0 {
                        CGContext::draw_tiled_image(Some(context), tile, Some(&picture));
                    }
                }
                _ => upright(context, one, &picture),
            }
        });
    }

    fn embedded(&mut self, context: &CGContext, own: &EmbeddedMark, resources: &dyn Resources) {
        let resources_of = |painter: &mut Self, id| painter.resources.open(resources, id);
        let chart = own.chart.and_then(|id| resources_of(self, id));
        let object = own.resource.and_then(|id| resources_of(self, id));
        let mut drawn = None;
        for (key, opened) in [&chart, &object].into_iter().flatten() {
            let data = match &**opened {
                Opened::Chart(data) => Some(data),
                Opened::Embedded { chart, .. } => chart.as_ref(),
                _ => None,
            };
            drawn = drawn.or_else(|| self.chart(*key, data?, own.width, own.height));
        }
        let whole = rect(0.0, 0.0, own.width * POINTS, own.height * POINTS);
        let place = Transform {
            tx: own.place.tx * POINTS,
            ty: own.place.ty * POINTS,
            ..own.place
        };
        if drawn.is_none() && object.is_none() {
            let unit = Transform {
                a: own.width,
                d: own.height,
                ..Transform::IDENTITY
            };
            missing(context, &own.place.after(&unit));
            return;
        }
        saved(context, || {
            CGContext::concat_ctm(Some(context), plain(&place));
            if let Some(drawing) = drawn {
                return self.items(context, &drawing.items);
            }
            match object.as_ref().map(|(_, opened)| &**opened) {
                Some(Opened::Embedded {
                    presentation: Some(drawing),
                    ..
                }) => self.fitted(context, drawing, whole),
                Some(Opened::Drawing(drawing)) => self.fitted(context, drawing, whole),
                Some(Opened::Image(picture)) => upright(context, whole, picture),
                _ => {}
            }
        });
    }

    fn chart(&mut self, key: crate::resources::Key, data: &[u8], width: f64, height: f64) -> Option<Rc<Drawing>> {
        let known = (key, width.to_bits(), height.to_bits());
        if let Some(own) = self.composed.charts.get(&known) {
            return own.clone();
        }
        let drawn = doocom_chart::draw(data, width, height, &Ruler(RefCell::new(self)));
        let drawn = drawn.ok().map(|own| Rc::new(own.drawing));
        self.composed.charts.insert(known, drawn.clone());
        drawn
    }

    /// 규칙 "수식의 자리": 네모의 크기와 상관없이 제 크기로 왼쪽 위에 놓는다. 글꼴이 달라 조금 다른 것은 네모에 맞춘다. 맞추지 않으면 뒤의 글과 겹치거나 벌어진다.
    fn equation(&mut self, context: &CGContext, own: &EquationMark) {
        let equation = &own.equation;
        let key = (
            equation.script.clone(),
            equation.size.0,
            equation.color,
            equation.font.clone(),
        );
        let drawing = match self.composed.equations.get(&key) {
            Some(own) => own.clone(),
            None => {
                let size = f64::from(equation.size.0);
                let metrics = Ruler(RefCell::new(self));
                let own = doocom_equation::render(&equation.script, size, equation.color, &equation.font, &metrics);
                let own = Rc::new(own.drawing);
                self.composed.equations.insert(key, own.clone());
                own
            }
        };
        let near = |own: f64, area: f64| if (area / own - 1.0).abs() < 0.25 { area } else { own };
        let (width, height) = (
            near(drawing.width, own.area.width),
            near(drawing.height, own.area.height),
        );
        let Rect { x, y, .. } = own.area;
        self.fitted(
            context,
            &drawing,
            rect(x * POINTS, y * POINTS, width * POINTS, height * POINTS),
        );
    }

    /// 그림을 네모에 꼭 맞게 늘여 그린다.
    fn fitted(&mut self, context: &CGContext, drawing: &Drawing, area: CGRect) {
        if drawing.width <= 0.0 || drawing.height <= 0.0 {
            return;
        }
        saved(context, || {
            CGContext::translate_ctm(Some(context), area.origin.x, area.origin.y);
            let (x, y) = (
                area.size.width / (drawing.width * POINTS),
                area.size.height / (drawing.height * POINTS),
            );
            CGContext::scale_ctm(Some(context), x, y);
            self.items(context, &drawing.items);
        });
    }
}

/// 수식과 차트가 글자를 재는 자
struct Ruler<'a>(RefCell<&'a mut Painter>);

impl doocom_equation::FontMetrics for Ruler<'_> {
    fn glyph(&self, font: &str, ch: char, size: f64, bold: bool, _: bool) -> doocom_equation::GlyphMetrics {
        let mut painter = self.0.borrow_mut();
        let face = painter.fonts.face(Request {
            name: font,
            bold,
            ..Request::default()
        });
        let own = painter.fonts.drawing(face, ch);
        let ink = own.and_then(|own| painter.ink(own.file, u16::try_from(own.glyph.0).ok()?));
        let (above, below) = ink.unwrap_or((0.7, 0.0));
        doocom_equation::GlyphMetrics {
            advance: own.map_or(0.5, |own| own.em) * size,
            above: above * size,
            below: below * size,
        }
    }
}

impl doocom_chart::TextMeasure for Ruler<'_> {
    fn width(&self, text: &str, font: &str, size: f64, bold: bool, _: bool) -> f64 {
        let painter = self.0.borrow_mut();
        let face = painter.fonts.face(Request {
            name: font,
            bold,
            ..Request::default()
        });
        let em = text
            .chars()
            .map(|ch| painter.fonts.drawing(face, ch).map_or(0.5, |own| own.em));
        em.sum::<f64>() * size
    }
}

/// 내용을 찾지 못한 그림의 자리. 비워 두면 무엇이 빠졌는지 모른다.
fn missing(context: &CGContext, place: &Transform) {
    saved(context, || {
        let corner = |x: f64, y: f64| {
            let at = place.apply(doocom_geom::drawing::Point { x, y });
            CGPoint {
                x: at.x * POINTS,
                y: at.y * POINTS,
            }
        };
        let context = Some(context);
        let corners = [corner(0.0, 0.0), corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0)];
        CGContext::begin_path(context);
        CGContext::move_to_point(context, corners[0].x, corners[0].y);
        for at in &corners[1..] {
            CGContext::add_line_to_point(context, at.x, at.y);
        }
        CGContext::close_path(context);
        for (from, to) in [(corners[0], corners[2]), (corners[1], corners[3])] {
            CGContext::move_to_point(context, from.x, from.y);
            CGContext::add_line_to_point(context, to.x, to.y);
        }
        CGContext::set_rgb_stroke_color(context, 0.7, 0.7, 0.7, 1.0);
        CGContext::set_line_width(context, 0.5);
        CGContext::stroke_path(context);
    });
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> CGRect {
    CGRect {
        origin: CGPoint { x, y },
        size: CGSize { width, height },
    }
}

fn plain(own: &Transform) -> CGAffineTransform {
    CGAffineTransform {
        a: own.a,
        b: own.b,
        c: own.c,
        d: own.d,
        tx: own.tx,
        ty: own.ty,
    }
}

/// 너비와 높이가 1인 네모에서 HWPUNIT으로 가는 것을 포인트로 가게
fn scaled(own: &Transform) -> CGAffineTransform {
    CGAffineTransform {
        a: own.a * POINTS,
        b: own.b * POINTS,
        c: own.c * POINTS,
        d: own.d * POINTS,
        tx: own.tx * POINTS,
        ty: own.ty * POINTS,
    }
}

/// 이미지는 아래에서 위로 그려지므로 네모를 뒤집는다. 그 뒤로는 원점이 네모의 왼쪽 아래다.
fn turn_over(context: &CGContext, area: CGRect) {
    let flip = Transform {
        d: -1.0,
        tx: area.origin.x,
        ty: area.origin.y + area.size.height,
        ..Transform::IDENTITY
    };
    CGContext::concat_ctm(Some(context), plain(&flip));
}

fn upright(context: &CGContext, area: CGRect, picture: &CGImage) {
    saved(context, || {
        turn_over(context, area);
        let own = rect(0.0, 0.0, area.size.width, area.size.height);
        CGContext::draw_image(Some(context), own, Some(picture));
    });
}
