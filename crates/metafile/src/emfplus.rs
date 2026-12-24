//! EMF+ (MS-EMFPLUS) 해석기. `EMR_COMMENT("EMF+")` 안의 기록을 `Drawing` 항목으로 바꾼다.

use crate::charset::decode_utf16le;
use crate::clip::{ClipEmitter, ClipStack};
use crate::error::{Error, UnsupportedTracker};
use crate::gdi::{
    arc_segments, compose_transform, ellipse_segments, hatch_pattern_tile, paint_from_argb, rect_segments,
};
use crate::limits::{EMFPLUS_MAX_OBJECTS, MAX_DC_DEPTH, MAX_EMFPLUS_CONT_BYTES, MAX_POINTS_PER_RECORD, MAX_TEXT_LEN};
use doocom_geom::drawing::{
    Cap, Fill, FillRule, Gradient, GradientShape, Group, Item, Join, Paint, Path, Pattern, Point, Rect, Segment,
    Stroke, Text, Transform,
};

const OBJ_BRUSH: u8 = 1;
const OBJ_PEN: u8 = 2;
const OBJ_PATH: u8 = 3;
const OBJ_FONT: u8 = 6;

#[derive(Clone)]
enum EpBrush {
    Solid(Paint),
    Hatch {
        style: u32,
        fg: Paint,
        bg: Paint,
    },
    LinearGradient {
        from: Point,
        to: Point,
        stops: Vec<(f64, Paint)>,
    },
    RadialGradient {
        center: Point,
        radius: f64,
        stops: Vec<(f64, Paint)>,
    },
    Unsupported(&'static str),
}

impl EpBrush {
    fn representative_paint(&self) -> Option<Paint> {
        match self {
            EpBrush::Solid(p) => Some(*p),
            EpBrush::Hatch { fg, .. } => Some(*fg),
            EpBrush::LinearGradient { stops, .. } | EpBrush::RadialGradient { stops, .. } => Some(
                stops
                    .first()
                    .map(|s| s.1)
                    .unwrap_or_else(|| paint_from_argb(0xFF00_0000)),
            ),
            EpBrush::Unsupported(_) => None,
        }
    }

    fn to_fill(&self, xf: Transform) -> Option<Fill> {
        match self {
            EpBrush::Solid(p) => Some(Fill::Solid(*p)),
            EpBrush::Hatch { style, fg, bg } => {
                let scale = (xf.a.hypot(xf.b) + xf.c.hypot(xf.d)) * 0.5;
                let tile = hatch_pattern_tile(*style, *fg, Some(*bg));
                Some(Fill::Pattern(Pattern {
                    tile,
                    area: Rect {
                        x: 0.0,
                        y: 0.0,
                        width: 8.0 * scale.max(1.0),
                        height: 8.0 * scale.max(1.0),
                    },
                }))
            }
            EpBrush::LinearGradient { from, to, stops } => Some(Fill::Gradient(Gradient {
                shape: GradientShape::Linear {
                    from: xf.apply(*from),
                    to: xf.apply(*to),
                },
                stops: stops.clone(),
            })),
            EpBrush::RadialGradient { center, radius, stops } => {
                let c = xf.apply(*center);
                let scale = (xf.a.hypot(xf.b) + xf.c.hypot(xf.d)) * 0.5;
                Some(Fill::Gradient(Gradient {
                    shape: GradientShape::Radial {
                        center: c,
                        radius: (*radius * scale).max(1.0),
                    },
                    stops: stops.clone(),
                }))
            }
            EpBrush::Unsupported(_) => None,
        }
    }
}

#[derive(Clone)]
struct EpPen {
    paint: Paint,
    width: f64,
    unit: u32,
    cap: Cap,
    join: Join,
    dash: Vec<f64>,
}

#[derive(Clone)]
struct EpPath {
    segments: Vec<Segment>,
    rule: FillRule,
}

#[derive(Clone)]
struct EpFont {
    size: f64,
    unit: u32,
    bold: bool,
    italic: bool,
    family: String,
}

#[derive(Clone)]
enum EpObject {
    Brush(EpBrush),
    Pen(EpPen),
    Path(EpPath),
    Font(EpFont),
    Unsupported,
    Other,
}

#[derive(Clone)]
struct EpState {
    world: Transform,
    page_unit: u16,
    page_scale: f64,
    clip: ClipStack,
}

impl Default for EpState {
    fn default() -> Self {
        Self {
            world: Transform::IDENTITY,
            page_unit: 2, // UnitPixel
            page_scale: 1.0,
            clip: ClipStack::default(),
        }
    }
}

struct ContBuffer {
    id: usize,
    obj_type: u8,
    total_size: usize,
    bytes: Vec<u8>,
}

/// EMF 파일 안에서 `EMR_COMMENT("EMF+")` 조각들을 순서대로 받아 상태를 유지하는 실행기.
pub(crate) struct EmfPlusPlayer {
    device_to_hwp: Transform,
    canvas_rect: Rect,
    dpi_x: f64,
    dpi_y: f64,
    pub(crate) active: bool,
    pub(crate) dual_mode: bool,
    pub(crate) get_dc_pending: bool,
    pub(crate) has_unsupported_draw: bool,
    state: EpState,
    stack: Vec<(u32, EpState)>,
    objects: Vec<Option<EpObject>>,
    cont: Option<ContBuffer>,
    emitter: ClipEmitter,
    next_clip_id: u64,
}

impl EmfPlusPlayer {
    pub(crate) fn new(device_to_hwp: Transform, canvas_rect: Rect) -> Self {
        Self {
            device_to_hwp,
            canvas_rect,
            dpi_x: 96.0,
            dpi_y: 96.0,
            active: false,
            dual_mode: false,
            get_dc_pending: false,
            has_unsupported_draw: false,
            state: EpState::default(),
            stack: Vec::new(),
            objects: vec![None; EMFPLUS_MAX_OBJECTS],
            cont: None,
            emitter: ClipEmitter::new(canvas_rect),
            next_clip_id: 1,
        }
    }

    pub(crate) fn push_gdi_item(&mut self, clip: &ClipStack, item: Item) -> Result<(), Error> {
        self.emitter.push(clip, item)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.emitter.is_empty()
    }

    pub(crate) fn finish(self) -> Result<Vec<Item>, Error> {
        self.emitter.finish()
    }

    /// `EMR_COMMENT` 본문 중 `"EMF+"` 서명 뒤의 바이트열을 처리한다.
    pub(crate) fn feed_chunk(&mut self, data: &[u8], unsupported: &mut UnsupportedTracker) -> Result<(), Error> {
        let mut off = 0usize;
        while off + 12 <= data.len() {
            let rec_type = u16::from_le_bytes([data[off], data[off + 1]]);
            let flags = u16::from_le_bytes([data[off + 2], data[off + 3]]);
            let rec_size = u32::from_le_bytes([data[off + 4], data[off + 5], data[off + 6], data[off + 7]]) as usize;
            let data_size = u32::from_le_bytes([data[off + 8], data[off + 9], data[off + 10], data[off + 11]]) as usize;
            if rec_size < 12 || off + rec_size > data.len() {
                break;
            }
            let payload_len = data_size.min(rec_size - 12);
            let payload = &data[off + 12..off + 12 + payload_len];
            off += rec_size;

            self.exec_record(rec_type, flags, payload, unsupported)?;
        }
        Ok(())
    }

    fn exec_record(
        &mut self,
        rec_type: u16,
        flags: u16,
        payload: &[u8],
        unsupported: &mut UnsupportedTracker,
    ) -> Result<(), Error> {
        if rec_type != 0x4004 {
            self.get_dc_pending = false;
        }
        match rec_type {
            0x4001 => {
                // EmfPlusHeader
                self.active = true;
                self.dual_mode = (flags & 0x0001) != 0;
                if payload.len() >= 16 {
                    let dx = read_u32(payload, 8).unwrap_or(96) as f64;
                    let dy = read_u32(payload, 12).unwrap_or(96) as f64;
                    if dx > 1.0 && dy > 1.0 {
                        self.dpi_x = dx;
                        self.dpi_y = dy;
                    }
                }
            }
            0x4002 | 0x4003 => {}
            0x4004 => {
                self.get_dc_pending = true;
            }
            0x401D..=0x4024 => {}
            0x4008 => {
                self.handle_object(flags, payload, unsupported);
            }
            0x4009 => {
                if let Some(argb) = read_u32(payload, 0) {
                    let paint = paint_from_argb(argb);
                    let item = Item::Path(Path {
                        segments: rect_segments(self.canvas_rect),
                        fill: Some(Fill::Solid(paint)),
                        rule: FillRule::NonZero,
                        stroke: None,
                    });
                    self.emitter.push(&self.state.clip, item)?;
                }
            }
            0x4025 => {
                if let Some(id) = read_u32(payload, 0)
                    && self.stack.len() < MAX_DC_DEPTH
                {
                    self.stack.push((id, self.state.clone()));
                }
            }
            0x4026 | 0x4029 => {
                if let Some(id) = read_u32(payload, 0) {
                    if let Some(pos) = self.stack.iter().rposition(|(sid, _)| *sid == id) {
                        self.state = self.stack[pos].1.clone();
                        self.stack.truncate(pos);
                    }
                } else if let Some((_, st)) = self.stack.pop() {
                    self.state = st;
                }
            }
            0x4027 => {
                // EmfPlusBeginContainer: DestRect(16B), SrcRect(16B), StackIndex(4B)
                let id = read_u32(payload, 32).unwrap_or(0);
                if self.stack.len() < MAX_DC_DEPTH {
                    self.stack.push((id, self.state.clone()));
                }
                if let (Some(dst), Some(src)) = (read_rect_f32(payload, 0), read_rect_f32(payload, 16))
                    && src.width.abs() > 1e-9
                    && src.height.abs() > 1e-9
                {
                    let sx = dst.width / src.width;
                    let sy = dst.height / src.height;
                    let m = Transform {
                        a: sx,
                        b: 0.0,
                        c: 0.0,
                        d: sy,
                        tx: dst.x - src.x * sx,
                        ty: dst.y - src.y * sy,
                    };
                    self.state.world = compose_transform(self.state.world, m);
                }
            }
            0x4028 => {
                let id = read_u32(payload, 0).unwrap_or(0);
                if self.stack.len() < MAX_DC_DEPTH {
                    self.stack.push((id, self.state.clone()));
                }
            }
            0x402A => {
                if let Some(m) = read_matrix(payload, 0) {
                    self.state.world = m;
                }
            }
            0x402B => {
                self.state.world = Transform::IDENTITY;
            }
            0x402C => {
                if let Some(m) = read_matrix(payload, 0) {
                    let post = (flags & 0x2000) != 0;
                    self.state.world = if post {
                        compose_transform(m, self.state.world)
                    } else {
                        compose_transform(self.state.world, m)
                    };
                }
            }
            0x402D => {
                if let (Some(dx), Some(dy)) = (read_f32(payload, 0), read_f32(payload, 4)) {
                    let t = Transform {
                        a: 1.0,
                        b: 0.0,
                        c: 0.0,
                        d: 1.0,
                        tx: dx as f64,
                        ty: dy as f64,
                    };
                    let post = (flags & 0x2000) != 0;
                    self.state.world = if post {
                        compose_transform(t, self.state.world)
                    } else {
                        compose_transform(self.state.world, t)
                    };
                }
            }
            0x402E => {
                if let (Some(sx), Some(sy)) = (read_f32(payload, 0), read_f32(payload, 4)) {
                    let s = Transform {
                        a: sx as f64,
                        b: 0.0,
                        c: 0.0,
                        d: sy as f64,
                        tx: 0.0,
                        ty: 0.0,
                    };
                    let post = (flags & 0x2000) != 0;
                    self.state.world = if post {
                        compose_transform(s, self.state.world)
                    } else {
                        compose_transform(self.state.world, s)
                    };
                }
            }
            0x402F => {
                if let Some(deg) = read_f32(payload, 0) {
                    let rad = (deg as f64).to_radians();
                    let (sin, cos) = rad.sin_cos();
                    let r = Transform {
                        a: cos,
                        b: sin,
                        c: -sin,
                        d: cos,
                        tx: 0.0,
                        ty: 0.0,
                    };
                    let post = (flags & 0x2000) != 0;
                    self.state.world = if post {
                        compose_transform(r, self.state.world)
                    } else {
                        compose_transform(self.state.world, r)
                    };
                }
            }
            0x4030 => {
                self.state.page_unit = flags & 0xFF;
                if let Some(sc) = read_f32(payload, 0)
                    && sc > 0.0
                {
                    self.state.page_scale = sc as f64;
                }
            }
            0x4031 => {
                self.state.clip.reset(&mut self.next_clip_id);
            }
            0x4032 => {
                // EmfPlusSetClipRect: CombineMode in (flags >> 8) & 0x0F
                let mode = (flags >> 8) & 0x0F;
                if let Some(r) = read_rect_f32(payload, 0) {
                    let xf = self.full_transform();
                    match mode {
                        0 => {
                            let segs = transform_segments(&rect_segments(r), xf);
                            self.state
                                .clip
                                .replace_include(segs, FillRule::NonZero, &mut self.next_clip_id);
                        }
                        1 => {
                            let segs = transform_segments(&rect_segments(r), xf);
                            self.state
                                .clip
                                .push_include(segs, FillRule::NonZero, &mut self.next_clip_id);
                        }
                        4 => {
                            let p0 = xf.apply(Point { x: r.x, y: r.y });
                            let p1 = xf.apply(Point {
                                x: r.x + r.width,
                                y: r.y + r.height,
                            });
                            let ex = crate::gdi::rect_from_corners(p0, p1);
                            self.state.clip.push_exclude_rect(ex, &mut self.next_clip_id);
                        }
                        _ => {
                            unsupported.record(
                                rec_type as u32,
                                "EmfPlusSetClipRect",
                                "Replace·Intersect·Exclude 이외의 자르기 결합 모드는 지원하지 않는다",
                            );
                        }
                    }
                }
            }
            0x4033 => {
                let id = (flags & 0xFF) as usize;
                let mode = (flags >> 8) & 0x0F;
                if let Some(Some(EpObject::Path(p))) = self.objects.get(id) {
                    let segs = transform_segments(&p.segments, self.full_transform());
                    match mode {
                        0 => self.state.clip.replace_include(segs, p.rule, &mut self.next_clip_id),
                        1 => self.state.clip.push_include(segs, p.rule, &mut self.next_clip_id),
                        _ => {
                            unsupported.record(
                                rec_type as u32,
                                "EmfPlusSetClipPath",
                                "Replace·Intersect 이외의 경로 자르기 결합 모드는 지원하지 않는다",
                            );
                        }
                    }
                }
            }
            0x4014 => {
                // EmfPlusFillPath
                let path_id = (flags & 0xFF) as usize;
                let brush_val = read_u32(payload, 0).unwrap_or(0);
                let fill = self.resolve_fill(flags, brush_val, rec_type, unsupported);
                if let (Some(fill), Some(Some(EpObject::Path(p)))) = (fill, self.objects.get(path_id)) {
                    let segs = transform_segments(&p.segments, self.full_transform());
                    let item = Item::Path(Path {
                        segments: segs,
                        fill: Some(fill),
                        rule: p.rule,
                        stroke: None,
                    });
                    self.emitter.push(&self.state.clip, item)?;
                }
            }
            0x4015 => {
                // EmfPlusDrawPath
                let path_id = (flags & 0xFF) as usize;
                let pen_id = read_u32(payload, 0).unwrap_or(0) as usize;
                let stroke = self.resolve_pen(pen_id);
                if let (Some(stroke), Some(Some(EpObject::Path(p)))) = (stroke, self.objects.get(path_id)) {
                    let segs = transform_segments(&p.segments, self.full_transform());
                    let item = Item::Path(Path {
                        segments: segs,
                        fill: None,
                        rule: p.rule,
                        stroke: Some(stroke),
                    });
                    self.emitter.push(&self.state.clip, item)?;
                }
            }
            0x400A => {
                // EmfPlusFillRects
                let brush_val = read_u32(payload, 0).unwrap_or(0);
                let count = read_u32(payload, 4).unwrap_or(0) as usize;
                let fill = self.resolve_fill(flags, brush_val, rec_type, unsupported);
                let compressed = (flags & 0x4000) != 0;
                if let Some(fill) = fill {
                    let rects = read_rects(payload, 8, count, compressed);
                    let xf = self.full_transform();
                    for r in rects {
                        let segs = transform_segments(&rect_segments(r), xf);
                        let item = Item::Path(Path {
                            segments: segs,
                            fill: Some(fill.clone()),
                            rule: FillRule::NonZero,
                            stroke: None,
                        });
                        self.emitter.push(&self.state.clip, item)?;
                    }
                }
            }
            0x400B => {
                let pen_id = (flags & 0xFF) as usize;
                let count = read_u32(payload, 0).unwrap_or(0) as usize;
                let compressed = (flags & 0x4000) != 0;
                if let Some(stroke) = self.resolve_pen(pen_id) {
                    let rects = read_rects(payload, 4, count, compressed);
                    let xf = self.full_transform();
                    for r in rects {
                        let segs = transform_segments(&rect_segments(r), xf);
                        let item = Item::Path(Path {
                            segments: segs,
                            fill: None,
                            rule: FillRule::NonZero,
                            stroke: Some(stroke.clone()),
                        });
                        self.emitter.push(&self.state.clip, item)?;
                    }
                }
            }
            0x400E => {
                let brush_val = read_u32(payload, 0).unwrap_or(0);
                let compressed = (flags & 0x4000) != 0;
                if let (Some(fill), Some(r)) = (
                    self.resolve_fill(flags, brush_val, rec_type, unsupported),
                    read_rect_opt(payload, 4, compressed),
                ) {
                    let segs = transform_segments(&ellipse_segments(r), self.full_transform());
                    let item = Item::Path(Path {
                        segments: segs,
                        fill: Some(fill),
                        rule: FillRule::NonZero,
                        stroke: None,
                    });
                    self.emitter.push(&self.state.clip, item)?;
                }
            }
            0x400F => {
                let pen_id = (flags & 0xFF) as usize;
                let compressed = (flags & 0x4000) != 0;
                if let (Some(stroke), Some(r)) = (self.resolve_pen(pen_id), read_rect_opt(payload, 0, compressed)) {
                    let segs = transform_segments(&ellipse_segments(r), self.full_transform());
                    let item = Item::Path(Path {
                        segments: segs,
                        fill: None,
                        rule: FillRule::NonZero,
                        stroke: Some(stroke),
                    });
                    self.emitter.push(&self.state.clip, item)?;
                }
            }
            0x400C => {
                let brush_val = read_u32(payload, 0).unwrap_or(0);
                let count = read_u32(payload, 4).unwrap_or(0) as usize;
                let compressed = (flags & 0x4000) != 0;
                if let Some(fill) = self.resolve_fill(flags, brush_val, rec_type, unsupported) {
                    let pts = read_points(payload, 8, count, compressed);
                    if pts.len() >= 2 {
                        let xf = self.full_transform();
                        let mut segs = Vec::with_capacity(pts.len() + 1);
                        for (i, pt) in pts.into_iter().enumerate() {
                            let p = xf.apply(pt);
                            if i == 0 {
                                segs.push(Segment::Move(p));
                            } else {
                                segs.push(Segment::Line(p));
                            }
                        }
                        segs.push(Segment::Close);
                        let item = Item::Path(Path {
                            segments: segs,
                            fill: Some(fill),
                            rule: FillRule::EvenOdd,
                            stroke: None,
                        });
                        self.emitter.push(&self.state.clip, item)?;
                    }
                }
            }
            0x400D => {
                let pen_id = (flags & 0xFF) as usize;
                let count = read_u32(payload, 0).unwrap_or(0) as usize;
                let compressed = (flags & 0x4000) != 0;
                let closed = (flags & 0x2000) != 0;
                if let Some(stroke) = self.resolve_pen(pen_id) {
                    let pts = read_points(payload, 4, count, compressed);
                    if pts.len() >= 2 {
                        let xf = self.full_transform();
                        let mut segs = Vec::with_capacity(pts.len() + 1);
                        for (i, pt) in pts.into_iter().enumerate() {
                            let p = xf.apply(pt);
                            if i == 0 {
                                segs.push(Segment::Move(p));
                            } else {
                                segs.push(Segment::Line(p));
                            }
                        }
                        if closed {
                            segs.push(Segment::Close);
                        }
                        let item = Item::Path(Path {
                            segments: segs,
                            fill: None,
                            rule: FillRule::NonZero,
                            stroke: Some(stroke),
                        });
                        self.emitter.push(&self.state.clip, item)?;
                    }
                }
            }
            0x4012 => {
                let pen_id = (flags & 0xFF) as usize;
                let compressed = (flags & 0x4000) != 0;
                if let (Some(stroke), Some(start), Some(sweep), Some(r)) = (
                    self.resolve_pen(pen_id),
                    read_f32(payload, 0),
                    read_f32(payload, 4),
                    read_rect_opt(payload, 8, compressed),
                ) {
                    let raw = arc_segments(
                        r.x + r.width * 0.5,
                        r.y + r.height * 0.5,
                        r.width * 0.5,
                        r.height * 0.5,
                        (start as f64).to_radians(),
                        (sweep as f64).to_radians(),
                        true,
                    );
                    let segs = transform_segments(&raw, self.full_transform());
                    let item = Item::Path(Path {
                        segments: segs,
                        fill: None,
                        rule: FillRule::NonZero,
                        stroke: Some(stroke),
                    });
                    self.emitter.push(&self.state.clip, item)?;
                }
            }
            0x401C => {
                // EmfPlusDrawString
                let font_id = (flags & 0xFF) as usize;
                let brush_val = read_u32(payload, 0).unwrap_or(0);
                let len = read_u32(payload, 8).unwrap_or(0) as usize;
                if let (Some(paint), Some(r)) = (
                    self.resolve_brush(flags, brush_val, rec_type, unsupported),
                    read_rect_f32(payload, 12),
                ) {
                    let char_len = len.min(MAX_TEXT_LEN);
                    if let Some(str_bytes) = payload.get(28..28 + char_len * 2) {
                        let text = decode_utf16le(str_bytes);
                        let font = match self.objects.get(font_id) {
                            Some(Some(EpObject::Font(f))) => f.clone(),
                            _ => EpFont {
                                size: 12.0,
                                unit: 2,
                                bold: false,
                                italic: false,
                                family: String::new(),
                            },
                        };
                        let xf = self.full_transform();
                        let dev_size = self.unit_to_device_y(font.size, font.unit);
                        let hwp_scale_y = self.device_to_hwp.c.hypot(self.device_to_hwp.d);
                        let world_scale_y = self.state.world.c.hypot(self.state.world.d);
                        let size = dev_size * hwp_scale_y * world_scale_y;
                        let p = xf.apply(Point { x: r.x, y: r.y });
                        let mut item = Item::Text(Text {
                            text,
                            origin: Point {
                                x: p.x,
                                y: p.y + size * 0.8,
                            },
                            font: font.family,
                            size,
                            bold: font.bold,
                            italic: font.italic,
                            paint,
                            advances: Vec::new(),
                        });
                        // 월드 변환에 회전·기울임이 있으면 Group 변환으로 감싼다.
                        if xf.b.abs() > 1e-6 || xf.c.abs() > 1e-6 {
                            let sx = xf.a.hypot(xf.b).max(1e-9);
                            let sy = xf.c.hypot(xf.d).max(1e-9);
                            let rot = Transform {
                                a: xf.a / sx,
                                b: xf.b / sx,
                                c: xf.c / sy,
                                d: xf.d / sy,
                                tx: p.x - (xf.a / sx) * p.x - (xf.c / sy) * p.y,
                                ty: p.y - (xf.b / sx) * p.x - (xf.d / sy) * p.y,
                            };
                            item = Item::Group(Group {
                                transform: rot,
                                clip: None,
                                items: vec![item],
                            });
                        }
                        self.emitter.push(&self.state.clip, item)?;
                    }
                }
            }
            _ => {
                self.has_unsupported_draw = true;
                unsupported.record(
                    rec_type as u32,
                    emfplus_record_name(rec_type),
                    "지원하지 않는 EMF+ 기록이다",
                );
            }
        }
        Ok(())
    }

    fn handle_object(&mut self, flags: u16, payload: &[u8], unsupported: &mut UnsupportedTracker) {
        let id = (flags & 0xFF) as usize;
        if id >= EMFPLUS_MAX_OBJECTS {
            return;
        }
        let obj_type = ((flags >> 8) & 0x3F) as u8;
        let continued = (flags & 0x8000) != 0;

        // MS-EMFPLUS 2.3.5.1: 계속(C=1) 비트가 붙은 모든 조각은 앞에 4바이트 TotalObjectSize가 있다.
        if continued {
            if payload.len() < 4 {
                return;
            }
            let total_size = read_u32(payload, 0).unwrap_or(0) as usize;
            let chunk = &payload[4..];
            if self.cont.is_none() {
                if total_size > MAX_EMFPLUS_CONT_BYTES {
                    return;
                }
                let mut bytes = Vec::with_capacity(total_size.min(65536));
                bytes.extend_from_slice(chunk);
                self.cont = Some(ContBuffer {
                    id,
                    obj_type,
                    total_size,
                    bytes,
                });
            } else if let Some(ref mut c) = self.cont
                && c.id == id
                && c.obj_type == obj_type
                && c.bytes.len() + chunk.len() <= MAX_EMFPLUS_CONT_BYTES
            {
                c.bytes.extend_from_slice(chunk);
            }
            return;
        }

        let owned: Vec<u8>;
        let (final_id, final_type, obj_bytes) = if let Some(mut c) = self.cont.take() {
            if c.id == id && c.obj_type == obj_type {
                if c.bytes.len() + payload.len() <= MAX_EMFPLUS_CONT_BYTES {
                    c.bytes.extend_from_slice(payload);
                }
                let cap = c.total_size.min(c.bytes.len());
                owned = c.bytes[..cap].to_vec();
                (c.id, c.obj_type, owned.as_slice())
            } else {
                (id, obj_type, payload)
            }
        } else {
            (id, obj_type, payload)
        };

        let parsed = match final_type {
            OBJ_BRUSH => parse_ep_brush(obj_bytes).map(EpObject::Brush),
            OBJ_PEN => parse_ep_pen(obj_bytes).map(EpObject::Pen),
            OBJ_PATH => match parse_ep_path(obj_bytes) {
                Ok(p) => Some(EpObject::Path(p)),
                Err(reason) => {
                    self.has_unsupported_draw = true;
                    unsupported.record(0x4008, "EmfPlusObject", reason);
                    Some(EpObject::Unsupported)
                }
            },
            OBJ_FONT => parse_ep_font(obj_bytes).map(EpObject::Font),
            _ => Some(EpObject::Other),
        };
        // 항상 슬롯을 덮어써 이전 객체가 조용히 남지 않게 한다.
        self.objects[final_id] = parsed;
    }

    fn unit_to_device_y(&self, value: f64, unit: u32) -> f64 {
        match unit {
            3 => value * self.dpi_y / 72.0,  // UnitPoint
            4 => value * self.dpi_y,         // UnitInch
            5 => value * self.dpi_y / 300.0, // UnitDocument
            6 => value * self.dpi_y / 25.4,  // UnitMillimeter
            _ => value,                      // UnitWorld / UnitDisplay / UnitPixel
        }
    }

    fn page_to_device_scale(&self) -> (f64, f64) {
        let s = self.state.page_scale;
        match self.state.page_unit {
            3 => (s * self.dpi_x / 72.0, s * self.dpi_y / 72.0),
            4 => (s * self.dpi_x, s * self.dpi_y),
            5 => (s * self.dpi_x / 300.0, s * self.dpi_y / 300.0),
            6 => (s * self.dpi_x / 25.4, s * self.dpi_y / 25.4),
            _ => (s, s),
        }
    }

    fn full_transform(&self) -> Transform {
        let (px, py) = self.page_to_device_scale();
        let page = Transform {
            a: px,
            b: 0.0,
            c: 0.0,
            d: py,
            tx: 0.0,
            ty: 0.0,
        };
        let world_to_dev = compose_transform(page, self.state.world);
        compose_transform(self.device_to_hwp, world_to_dev)
    }

    fn resolve_brush(
        &mut self,
        flags: u16,
        brush_val: u32,
        rec_type: u16,
        unsupported: &mut UnsupportedTracker,
    ) -> Option<Paint> {
        if (flags & 0x8000) != 0 {
            Some(paint_from_argb(brush_val))
        } else {
            match self.objects.get(brush_val as usize) {
                Some(Some(EpObject::Brush(EpBrush::Unsupported(reason)))) => {
                    self.has_unsupported_draw = true;
                    unsupported.record(rec_type as u32, emfplus_record_name(rec_type), reason);
                    None
                }
                Some(Some(EpObject::Brush(b))) => b.representative_paint(),
                _ => None,
            }
        }
    }

    fn resolve_fill(
        &mut self,
        flags: u16,
        brush_val: u32,
        rec_type: u16,
        unsupported: &mut UnsupportedTracker,
    ) -> Option<Fill> {
        if (flags & 0x8000) != 0 {
            Some(Fill::Solid(paint_from_argb(brush_val)))
        } else {
            let xf = self.full_transform();
            match self.objects.get(brush_val as usize) {
                Some(Some(EpObject::Brush(EpBrush::Unsupported(reason)))) => {
                    self.has_unsupported_draw = true;
                    unsupported.record(rec_type as u32, emfplus_record_name(rec_type), reason);
                    None
                }
                Some(Some(EpObject::Brush(b))) => b.to_fill(xf),
                _ => None,
            }
        }
    }

    fn resolve_pen(&self, pen_id: usize) -> Option<Stroke> {
        let Some(Some(EpObject::Pen(p))) = self.objects.get(pen_id) else {
            return None;
        };
        let dev_w = self.unit_to_device_y(p.width, p.unit);
        let scale = if matches!(p.unit, 0 | 2) {
            let xf = self.full_transform();
            (xf.a.hypot(xf.b) + xf.c.hypot(xf.d)) * 0.5
        } else {
            (self.device_to_hwp.a.hypot(self.device_to_hwp.b) + self.device_to_hwp.c.hypot(self.device_to_hwp.d)) * 0.5
        };
        let width = (dev_w * scale).max(0.0);
        let dash = p.dash.iter().map(|&d| d * width.max(scale)).collect();
        Some(Stroke {
            paint: p.paint,
            width,
            cap: p.cap,
            join: p.join,
            dash,
        })
    }
}

fn parse_ep_brush(data: &[u8]) -> Option<EpBrush> {
    if data.len() < 12 {
        return None;
    }
    let brush_type = read_u32(data, 4)?;
    match brush_type {
        0 => {
            let argb = read_u32(data, 8)?;
            Some(EpBrush::Solid(paint_from_argb(argb)))
        }
        1 => {
            let style = read_u32(data, 8)?;
            let fg = paint_from_argb(read_u32(data, 12)?);
            let bg = paint_from_argb(read_u32(data, 16).unwrap_or(0));
            Some(EpBrush::Hatch { style, fg, bg })
        }
        2 => Some(EpBrush::Unsupported("EMF+ 텍스처(그림) 브러시는 지원하지 않는다")),
        3 => {
            if data.len() < 32 {
                return None;
            }
            let center_color = paint_from_argb(read_u32(data, 16)?);
            let cx = read_f32(data, 20)? as f64;
            let cy = read_f32(data, 24)? as f64;
            let surround_cnt = read_u32(data, 28)? as usize;
            let outer_color = if surround_cnt > 0 {
                read_u32(data, 32).map(paint_from_argb).unwrap_or(center_color)
            } else {
                center_color
            };
            Some(EpBrush::RadialGradient {
                center: Point { x: cx, y: cy },
                radius: 50.0,
                stops: vec![(0.0, center_color), (1.0, outer_color)],
            })
        }
        4 => {
            if data.len() < 48 {
                return None;
            }
            let bflags = read_u32(data, 8)?;
            let rect = read_rect_f32(data, 16)?;
            let start = paint_from_argb(read_u32(data, 32)?);
            let end = paint_from_argb(read_u32(data, 36)?);
            let mut stops = vec![(0.0, start), (1.0, end)];
            let mut off = 48usize;
            // MS-EMFPLUS 2.2.2.24: 기본 선형 그러데이션은 RectF의 가로(왼쪽→오른쪽) 방향이다.
            let mut from = Point { x: rect.x, y: rect.y };
            let mut to = Point {
                x: rect.x + rect.width,
                y: rect.y,
            };
            if (bflags & 0x0002) != 0 {
                if let Some(m) = read_matrix(data, off) {
                    from = m.apply(from);
                    to = m.apply(to);
                }
                off += 24;
            }
            if (bflags & 0x0004) != 0
                && let Some(cnt) = read_u32(data, off)
            {
                let n = (cnt as usize).min(64);
                let pos_off = off + 4;
                let col_off = pos_off + n * 4;
                if col_off + n * 4 <= data.len() && n >= 2 {
                    let mut parsed = Vec::with_capacity(n);
                    for i in 0..n {
                        if let (Some(p), Some(c)) = (read_f32(data, pos_off + i * 4), read_u32(data, col_off + i * 4)) {
                            parsed.push(((p as f64).clamp(0.0, 1.0), paint_from_argb(c)));
                        }
                    }
                    if parsed.len() >= 2 {
                        stops = parsed;
                    }
                }
            }
            Some(EpBrush::LinearGradient { from, to, stops })
        }
        _ => Some(EpBrush::Unsupported("지원하지 않는 EMF+ 브러시 종류다")),
    }
}

fn parse_ep_pen(data: &[u8]) -> Option<EpPen> {
    if data.len() < 20 {
        return None;
    }
    let pen_flags = read_u32(data, 8)?;
    let unit = read_u32(data, 12)?;
    let width = read_f32(data, 16)? as f64;
    let mut off = 20usize;

    let mut cap = Cap::Butt;
    let mut join = Join::Miter;
    let mut dash = Vec::new();

    if (pen_flags & 0x0001) != 0 {
        off += 24;
    }
    if (pen_flags & 0x0002) != 0 {
        if let Some(c) = read_u32(data, off) {
            cap = match c {
                1 => Cap::Square,
                2 => Cap::Round,
                _ => Cap::Butt,
            };
        }
        off += 4;
    }
    if (pen_flags & 0x0004) != 0 {
        off += 4;
    }
    if (pen_flags & 0x0008) != 0 {
        if let Some(j) = read_u32(data, off) {
            join = match j {
                1 => Join::Bevel,
                2 => Join::Round,
                _ => Join::Miter,
            };
        }
        off += 4;
    }
    if (pen_flags & 0x0010) != 0 {
        off += 4;
    }
    if (pen_flags & 0x0020) != 0 {
        if let Some(ds) = read_u32(data, off) {
            dash = match ds {
                1 => vec![3.0, 1.0],
                2 => vec![1.0, 1.0],
                3 => vec![3.0, 1.0, 1.0, 1.0],
                4 => vec![3.0, 1.0, 1.0, 1.0, 1.0, 1.0],
                _ => Vec::new(),
            };
        }
        off += 4;
    }
    if (pen_flags & 0x0040) != 0 {
        off += 4;
    }
    if (pen_flags & 0x0080) != 0 {
        off += 4;
    }
    if (pen_flags & 0x0100) != 0 {
        let cnt = read_u32(data, off).unwrap_or(0) as usize;
        off += 4;
        dash.clear();
        for i in 0..cnt.min(64) {
            if let Some(v) = read_f32(data, off + i * 4) {
                dash.push(v as f64);
            }
        }
        off += cnt.saturating_mul(4);
    }
    if (pen_flags & 0x0200) != 0 {
        off += 4;
    }
    if (pen_flags & 0x0400) != 0 {
        let cnt = read_u32(data, off).unwrap_or(0) as usize;
        off += 4 + cnt.saturating_mul(4);
    }
    if (pen_flags & 0x0800) != 0 {
        let sz = read_u32(data, off).unwrap_or(0) as usize;
        off += 4 + sz;
    }
    if (pen_flags & 0x1000) != 0 {
        let sz = read_u32(data, off).unwrap_or(0) as usize;
        off += 4 + sz;
    }

    let paint = data
        .get(off..)
        .and_then(parse_ep_brush)
        .and_then(|b| b.representative_paint())
        .unwrap_or_else(|| paint_from_argb(0xFF00_0000));

    Some(EpPen {
        paint,
        width,
        unit,
        cap,
        join,
        dash,
    })
}

fn parse_ep_path(data: &[u8]) -> Result<EpPath, &'static str> {
    if data.len() < 12 {
        return Err("EMF+ 경로 헤더가 잘렸다");
    }
    let count = (read_u32(data, 4).ok_or("EMF+ 경로 점 개수 오류")? as usize).min(MAX_POINTS_PER_RECORD);
    let path_flags = read_u32(data, 8).ok_or("EMF+ 경로 플래그 오류")?;
    if (path_flags & 0x0800) != 0 {
        return Err("EMF+ 상대 좌표 경로(EmfPlusPointR)는 지원하지 않는다");
    }
    let compressed = (path_flags & 0x4000) != 0;
    let rle = (path_flags & 0x1000) != 0;

    let pts = read_points(data, 12, count, compressed);
    let pts_bytes = if compressed { pts.len() * 4 } else { pts.len() * 8 };
    let types_off = 12 + pts_bytes;
    let types_slice = data.get(types_off..).ok_or("EMF+ 경로 점 타입이 잘렸다")?;

    let mut types = Vec::with_capacity(pts.len());
    if rle {
        // MS-EMFPLUS 2.2.2.39: RunCount는 하위 6비트(0x3F)다.
        let mut ti = 0usize;
        while ti + 1 < types_slice.len() && types.len() < pts.len() {
            let run = types_slice[ti] as usize;
            let ty = types_slice[ti + 1];
            ti += 2;
            let n = (run & 0x3F).min(pts.len() - types.len());
            for _ in 0..n {
                types.push(ty);
            }
        }
    } else {
        let n = pts.len().min(types_slice.len());
        types.extend_from_slice(&types_slice[..n]);
    }

    let mut segments = Vec::with_capacity(pts.len());
    let mut i = 0usize;
    while i < pts.len() && i < types.len() {
        let raw_ty = types[i];
        let kind = raw_ty & 0x07;
        let close = (raw_ty & 0x80) != 0;
        match kind {
            0 => {
                segments.push(Segment::Move(pts[i]));
                i += 1;
            }
            1 => {
                segments.push(Segment::Line(pts[i]));
                if close {
                    segments.push(Segment::Close);
                }
                i += 1;
            }
            3 => {
                if i + 2 < pts.len() {
                    let close3 = (types.get(i + 2).copied().unwrap_or(0) & 0x80) != 0;
                    segments.push(Segment::Curve(pts[i], pts[i + 1], pts[i + 2]));
                    if close3 {
                        segments.push(Segment::Close);
                    }
                    i += 3;
                } else {
                    break;
                }
            }
            _ => i += 1,
        }
    }

    Ok(EpPath {
        segments,
        rule: FillRule::EvenOdd,
    })
}

fn parse_ep_font(data: &[u8]) -> Option<EpFont> {
    if data.len() < 24 {
        return None;
    }
    let size = read_f32(data, 4)? as f64;
    let unit = read_u32(data, 8)?;
    let style = read_u32(data, 12)?;
    let name_len = (read_u32(data, 20)? as usize).min(256);
    let family = data.get(24..24 + name_len * 2).map(decode_utf16le).unwrap_or_default();
    Some(EpFont {
        size,
        unit,
        bold: (style & 1) != 0,
        italic: (style & 2) != 0,
        family,
    })
}

fn transform_segments(segs: &[Segment], xf: Transform) -> Vec<Segment> {
    segs.iter()
        .map(|&s| match s {
            Segment::Move(p) => Segment::Move(xf.apply(p)),
            Segment::Line(p) => Segment::Line(xf.apply(p)),
            Segment::Curve(c1, c2, e) => Segment::Curve(xf.apply(c1), xf.apply(c2), xf.apply(e)),
            Segment::Close => Segment::Close,
        })
        .collect()
}

fn read_u32(data: &[u8], off: usize) -> Option<u32> {
    let b = data.get(off..off + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_f32(data: &[u8], off: usize) -> Option<f32> {
    let b = data.get(off..off + 4)?;
    let v = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    v.is_finite().then_some(v)
}

fn read_i16(data: &[u8], off: usize) -> Option<i16> {
    let b = data.get(off..off + 2)?;
    Some(i16::from_le_bytes([b[0], b[1]]))
}

fn read_matrix(data: &[u8], off: usize) -> Option<Transform> {
    Some(Transform {
        a: read_f32(data, off)? as f64,
        b: read_f32(data, off + 4)? as f64,
        c: read_f32(data, off + 8)? as f64,
        d: read_f32(data, off + 12)? as f64,
        tx: read_f32(data, off + 16)? as f64,
        ty: read_f32(data, off + 20)? as f64,
    })
}

fn read_rect_f32(data: &[u8], off: usize) -> Option<Rect> {
    Some(Rect {
        x: read_f32(data, off)? as f64,
        y: read_f32(data, off + 4)? as f64,
        width: read_f32(data, off + 8)? as f64,
        height: read_f32(data, off + 12)? as f64,
    })
}

fn read_rect_opt(data: &[u8], off: usize, compressed: bool) -> Option<Rect> {
    if compressed {
        Some(Rect {
            x: read_i16(data, off)? as f64,
            y: read_i16(data, off + 2)? as f64,
            width: read_i16(data, off + 4)? as f64,
            height: read_i16(data, off + 6)? as f64,
        })
    } else {
        read_rect_f32(data, off)
    }
}

fn read_rects(data: &[u8], off: usize, count: usize, compressed: bool) -> Vec<Rect> {
    let step = if compressed { 8 } else { 16 };
    let n = count.min(MAX_POINTS_PER_RECORD);
    let mut out = Vec::with_capacity(n.min(256));
    for i in 0..n {
        let Some(r) = read_rect_opt(data, off + i * step, compressed) else {
            break;
        };
        out.push(r);
    }
    out
}

fn read_points(data: &[u8], off: usize, count: usize, compressed: bool) -> Vec<Point> {
    let step = if compressed { 4 } else { 8 };
    let n = count.min(MAX_POINTS_PER_RECORD);
    let mut out = Vec::with_capacity(n.min(1024));
    for i in 0..n {
        let o = off + i * step;
        let pt = if compressed {
            let (Some(x), Some(y)) = (read_i16(data, o), read_i16(data, o + 2)) else {
                break;
            };
            Point {
                x: x as f64,
                y: y as f64,
            }
        } else {
            let (Some(x), Some(y)) = (read_f32(data, o), read_f32(data, o + 4)) else {
                break;
            };
            Point {
                x: x as f64,
                y: y as f64,
            }
        };
        out.push(pt);
    }
    out
}

fn emfplus_record_name(code: u16) -> &'static str {
    match code {
        0x4001 => "EmfPlusHeader",
        0x4002 => "EmfPlusEndOfFile",
        0x4003 => "EmfPlusComment",
        0x4004 => "EmfPlusGetDC",
        0x4008 => "EmfPlusObject",
        0x4009 => "EmfPlusClear",
        0x400A => "EmfPlusFillRects",
        0x400B => "EmfPlusDrawRects",
        0x400C => "EmfPlusFillPolygon",
        0x400D => "EmfPlusDrawLines",
        0x400E => "EmfPlusFillEllipse",
        0x400F => "EmfPlusDrawEllipse",
        0x4010 => "EmfPlusFillPie",
        0x4011 => "EmfPlusDrawPie",
        0x4012 => "EmfPlusDrawArc",
        0x4013 => "EmfPlusFillRegion",
        0x4014 => "EmfPlusFillPath",
        0x4015 => "EmfPlusDrawPath",
        0x4016 => "EmfPlusFillClosedCurve",
        0x4017 => "EmfPlusDrawClosedCurve",
        0x4018 => "EmfPlusDrawCurve",
        0x4019 => "EmfPlusDrawBeziers",
        0x401A => "EmfPlusDrawImage",
        0x401B => "EmfPlusDrawImagePoints",
        0x401C => "EmfPlusDrawString",
        0x4036 => "EmfPlusDrawDriverString",
        _ => "EmfPlusUnknown",
    }
}
