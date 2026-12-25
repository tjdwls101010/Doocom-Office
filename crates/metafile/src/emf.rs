//! EMF(Enhanced Metafile, MS-EMF) 파서와 그리기 해석기.
//!
//! `EMR_COMMENT("EMF+")`가 들어 있으면 `EmfPlusPlayer`로 넘겨 EMF+ 기록도 함께 해석한다.

use crate::charset::{decode_gdi_bytes, decode_utf16le, decode_utf16le_z};
use crate::clip::{ClipEmitter, ClipStack};
use crate::dib::{combine_mask_and_color, combine_mask_and_color_xor, decode_dib_split};
use crate::emfplus::EmfPlusPlayer;
use crate::error::{Error, Format, Output, UnsupportedTracker};
use crate::gdi::{
    GdiArcMode, HIMETRIC_TO_HWPUNIT, PX96_TO_HWPUNIT, adjust_text_origin, color_from_colorref, compose_transform,
    dx_to_advances, ellipse_segments, escapement_to_radians, estimate_text_width, gdi_arc_segments, hatch_pattern_tile,
    make_filled_rect, opaque_paint, pen_cap, pen_dash_pattern, pen_join, rect_from_corners, rect_segments,
    rects_approx_eq, rotation_around, round_rect_segments, sub_rect,
};
use crate::limits::{
    MAX_DC_DEPTH, MAX_HANDLES, MAX_PATH_SEGMENTS, MAX_POINTS_PER_RECORD, MAX_POLYS_PER_RECORD, MAX_RECORDS,
    MAX_TEXT_LEN, MAX_TOTAL_PIXEL_BYTES,
};
use doocom_geom::color::Color;
use doocom_geom::drawing::{
    Cap, Drawing, Fill, FillRule, Group, Item, Join, Path, Pattern, Picture, Pixels, Point, Rect, Segment, Stroke,
    Text, Transform,
};
use std::sync::Arc;

const MM_TEXT: u32 = 1;
const MM_LOMETRIC: u32 = 2;
const MM_HIMETRIC: u32 = 3;
const MM_LOENGLISH: u32 = 4;
const MM_HIENGLISH: u32 = 5;
const MM_TWIPS: u32 = 6;
const MM_ISOTROPIC: u32 = 7;
const MM_ANISOTROPIC: u32 = 8;

const MWT_IDENTITY: u32 = 1;
const MWT_LEFTMULTIPLY: u32 = 2;
const MWT_RIGHTMULTIPLY: u32 = 3;
const MWT_SET: u32 = 4;

const R2_BLACK: u32 = 1;
const R2_NOP: u32 = 11;
const R2_COPYPEN: u32 = 13;
const R2_WHITE: u32 = 16;

const ETO_OPAQUE: u32 = 0x0002;
const ETO_CLIPPED: u32 = 0x0004;
const ETO_GLYPH_INDEX: u32 = 0x0010;
const ETO_PDY: u32 = 0x2000;
const TA_UPDATECP: u32 = 0x0001;

const ROP_SRCCOPY: u32 = 0x00CC_0020;
const ROP_SRCPAINT: u32 = 0x00EE_0086;
const ROP_SRCAND: u32 = 0x0088_00C6;
const ROP_SRCINVERT: u32 = 0x0066_0046;
const ROP_PATCOPY: u32 = 0x00F0_0021;
const ROP_BLACKNESS: u32 = 0x0000_0042;
const ROP_WHITENESS: u32 = 0x00FF_0062;
const ROP_NOP: u32 = 0x00AA_0029;

const STOCK_OBJECT_BASE: u32 = 0x8000_0000;

#[derive(Clone)]
struct EmfPen {
    style: u32,
    width: f64,
    is_geometric: bool,
    color: Color,
    cap: Cap,
    join: Join,
    dash: Vec<f64>,
}

impl Default for EmfPen {
    fn default() -> Self {
        Self {
            style: 0,
            width: 1.0,
            is_geometric: true,
            color: Color::BLACK,
            cap: Cap::Round,
            join: Join::Round,
            dash: Vec::new(),
        }
    }
}

#[derive(Clone)]
struct EmfBrush {
    style: u32,
    color: Color,
    hatch: u32,
    pattern: Option<Pixels>,
}

impl Default for EmfBrush {
    fn default() -> Self {
        Self {
            style: 0,
            color: Color {
                red: 255,
                green: 255,
                blue: 255,
            },
            hatch: 0,
            pattern: None,
        }
    }
}

#[derive(Clone)]
struct EmfFont {
    height: i32,
    escapement: i32,
    weight: i32,
    italic: bool,
    underline: bool,
    strikeout: bool,
    charset: u8,
    face_name: String,
}

impl Default for EmfFont {
    fn default() -> Self {
        Self {
            height: -12,
            escapement: 0,
            weight: 400,
            italic: false,
            underline: false,
            strikeout: false,
            charset: 0,
            face_name: String::new(),
        }
    }
}

#[derive(Clone)]
enum EmfObject {
    Pen(EmfPen),
    Brush(EmfBrush),
    Font(EmfFont),
    Palette,
}

#[derive(Clone)]
struct EmfDc {
    map_mode: u32,
    world: Transform,
    win_org: (f64, f64),
    win_ext: (f64, f64),
    vp_org: (f64, f64),
    vp_ext: (f64, f64),
    pen: EmfPen,
    brush: EmfBrush,
    font: EmfFont,
    text_color: Color,
    bk_color: Color,
    bk_mode: u32,
    poly_fill_mode: FillRule,
    text_align: u32,
    rop2: u32,
    arc_ccw: bool,
    cur_pos: (f64, f64),
    clip: ClipStack,
}

impl Default for EmfDc {
    fn default() -> Self {
        Self {
            map_mode: MM_TEXT,
            world: Transform::IDENTITY,
            win_org: (0.0, 0.0),
            win_ext: (1.0, 1.0),
            vp_org: (0.0, 0.0),
            vp_ext: (1.0, 1.0),
            pen: EmfPen::default(),
            brush: EmfBrush::default(),
            font: EmfFont::default(),
            text_color: Color::BLACK,
            bk_color: Color {
                red: 255,
                green: 255,
                blue: 255,
            },
            bk_mode: 2,
            poly_fill_mode: FillRule::EvenOdd,
            text_align: 0,
            rop2: R2_COPYPEN,
            arc_ccw: true,
            cur_pos: (0.0, 0.0),
            clip: ClipStack::default(),
        }
    }
}

struct EmfPendingMask {
    rtype: u32,
    rop: u32,
    area: Rect,
    pixels: Pixels,
    clip: ClipStack,
}

struct EmfCanvas {
    width: f64,
    height: f64,
    device_to_hwp: Transform,
    px_per_mm_x: f64,
    px_per_mm_y: f64,
}

fn account_pixels(total: &mut usize, bytes: usize) -> Result<(), Error> {
    *total = total.saturating_add(bytes);
    if *total > MAX_TOTAL_PIXEL_BYTES {
        return Err(Error::LimitExceeded("비트맵·무늬 누적 메모리 상한 초과"));
    }
    Ok(())
}

/// EMF 바이트를 해석해 `Output`으로 돌려준다.
pub(crate) fn parse_emf(data: &[u8]) -> Result<Output, Error> {
    if data.len() < 88 {
        return Err(Error::Truncated);
    }
    let first_type = read_u32(data, 0)?;
    let first_size = read_u32(data, 4)? as usize;
    if first_type != 1 || &data[40..44] != b" EMF" {
        return Err(Error::InvalidHeader("EMF 서명이 올바르지 않다"));
    }
    if first_size < 88 || first_size > data.len() {
        return Err(Error::Truncated);
    }

    let bounds = (
        read_i32(data, 8)? as f64,
        read_i32(data, 12)? as f64,
        read_i32(data, 16)? as f64,
        read_i32(data, 20)? as f64,
    );
    let frame = (
        read_i32(data, 24)? as f64,
        read_i32(data, 28)? as f64,
        read_i32(data, 32)? as f64,
        read_i32(data, 36)? as f64,
    );
    let n_handles = (read_u16(data, 56)? as usize).min(MAX_HANDLES);
    let dev_cx = read_i32(data, 72)? as f64;
    let dev_cy = read_i32(data, 76)? as f64;
    let mm_cx = read_i32(data, 80)? as f64;
    let mm_cy = read_i32(data, 84)? as f64;

    let canvas = build_canvas(bounds, frame, (dev_cx, dev_cy), (mm_cx, mm_cy));
    let canvas_rect = Rect {
        x: 0.0,
        y: 0.0,
        width: canvas.width,
        height: canvas.height,
    };

    let mut dc = EmfDc::default();
    let mut dc_stack: Vec<EmfDc> = Vec::new();
    let mut objects: Vec<Option<EmfObject>> = vec![None; n_handles.max(16)];
    let mut gdi_emitter = ClipEmitter::new(canvas_rect);
    let mut unsupported = UnsupportedTracker::default();
    let mut total_pixel_bytes = 0usize;
    let mut next_clip_id = 1u64;
    let mut pending_mask: Option<EmfPendingMask> = None;

    let mut in_path = false;
    let mut path_segs: Vec<Segment> = Vec::new();

    let mut emfplus = EmfPlusPlayer::new(canvas.device_to_hwp, canvas_rect);

    let mut pos = first_size;
    let mut rec_count = 1usize;

    while pos + 8 <= data.len() {
        rec_count += 1;
        if rec_count > MAX_RECORDS {
            return Err(Error::LimitExceeded("EMF 기록 수 상한 초과"));
        }
        // 기록 하나가 더하는 수는 따로 막혀 있어 기록마다 보면 된다.
        if path_segs.len() > MAX_PATH_SEGMENTS {
            return Err(Error::LimitExceeded("경로의 길이 상한 초과"));
        }
        let rtype = read_u32(data, pos)?;
        let rsize = read_u32(data, pos + 4)? as usize;
        if rsize < 8 || pos + rsize > data.len() {
            unsupported.record(rtype, emf_record_name(rtype), "파일 끝에서 EMF 기록이 중간에 잘렸다");
            break;
        }
        let rec = &data[pos..pos + rsize];
        pos += rsize;

        if rtype == 14 {
            break;
        }

        if !matches!(rtype, 76 | 77 | 80 | 81 | 21)
            && let Some(mask) = pending_mask.take()
        {
            flush_emf_mask(&mut gdi_emitter, &mut emfplus, mask, &mut unsupported)?;
        }

        match rtype {
            70 => {
                if rsize >= 16 {
                    let data_size = read_u32(rec, 8).unwrap_or(0) as usize;
                    let end = (12 + data_size).min(rsize);
                    if end >= 16 && &rec[12..16] == b"EMF+" {
                        emfplus.feed_chunk(&rec[16..end], &mut unsupported)?;
                    }
                }
            }
            33 => {
                if dc_stack.len() < MAX_DC_DEPTH {
                    dc_stack.push(dc.clone());
                }
            }
            34 => {
                let n = read_i32(rec, 8).unwrap_or(-1);
                if n < 0 {
                    let pops = n.unsigned_abs() as usize;
                    if pops <= dc_stack.len() {
                        let target = dc_stack.len() - pops;
                        dc = dc_stack[target].clone();
                        dc_stack.truncate(target);
                    }
                } else if n > 0 {
                    let target = (n as usize) - 1;
                    if target < dc_stack.len() {
                        dc = dc_stack[target].clone();
                        dc_stack.truncate(target);
                    }
                }
            }
            17 => {
                if let Ok(mm) = read_u32(rec, 8) {
                    dc.map_mode = mm;
                    apply_fixed_map_mode(&mut dc, &canvas);
                }
            }
            9 => {
                // MS-EMF: SetWindowExtEx는 MM_ISOTROPIC/MM_ANISOTROPIC에서만 효력이 있다.
                if matches!(dc.map_mode, MM_ISOTROPIC | MM_ANISOTROPIC)
                    && let (Ok(cx), Ok(cy)) = (read_i32(rec, 8), read_i32(rec, 12))
                    && cx != 0
                    && cy != 0
                {
                    dc.win_ext = (cx as f64, cy as f64);
                }
            }
            10 => {
                if let (Ok(x), Ok(y)) = (read_i32(rec, 8), read_i32(rec, 12)) {
                    dc.win_org = (x as f64, y as f64);
                }
            }
            11 => {
                if matches!(dc.map_mode, MM_ISOTROPIC | MM_ANISOTROPIC)
                    && let (Ok(cx), Ok(cy)) = (read_i32(rec, 8), read_i32(rec, 12))
                    && cx != 0
                    && cy != 0
                {
                    dc.vp_ext = (cx as f64, cy as f64);
                }
            }
            12 => {
                if let (Ok(x), Ok(y)) = (read_i32(rec, 8), read_i32(rec, 12)) {
                    dc.vp_org = (x as f64, y as f64);
                }
            }
            31 => {
                if matches!(dc.map_mode, MM_ISOTROPIC | MM_ANISOTROPIC)
                    && let (Ok(xn), Ok(xd), Ok(yn), Ok(yd)) = (
                        read_i32(rec, 8),
                        read_i32(rec, 12),
                        read_i32(rec, 16),
                        read_i32(rec, 20),
                    )
                    && xd != 0
                    && yd != 0
                    && xn != 0
                    && yn != 0
                {
                    dc.vp_ext.0 *= xn as f64 / xd as f64;
                    dc.vp_ext.1 *= yn as f64 / yd as f64;
                }
            }
            32 => {
                if matches!(dc.map_mode, MM_ISOTROPIC | MM_ANISOTROPIC)
                    && let (Ok(xn), Ok(xd), Ok(yn), Ok(yd)) = (
                        read_i32(rec, 8),
                        read_i32(rec, 12),
                        read_i32(rec, 16),
                        read_i32(rec, 20),
                    )
                    && xd != 0
                    && yd != 0
                    && xn != 0
                    && yn != 0
                {
                    dc.win_ext.0 *= xn as f64 / xd as f64;
                    dc.win_ext.1 *= yn as f64 / yd as f64;
                }
            }
            35 => {
                if let Some(m) = read_xform(rec, 8) {
                    dc.world = m;
                }
            }
            36 => {
                if let (Some(m), Ok(mode)) = (read_xform(rec, 8), read_u32(rec, 32)) {
                    dc.world = match mode {
                        MWT_IDENTITY => Transform::IDENTITY,
                        MWT_LEFTMULTIPLY => compose_transform(dc.world, m),
                        MWT_RIGHTMULTIPLY => compose_transform(m, dc.world),
                        MWT_SET => m,
                        _ => dc.world,
                    };
                }
            }
            18 => {
                if let Ok(m) = read_u32(rec, 8) {
                    dc.bk_mode = m;
                }
            }
            19 => {
                if let Ok(m) = read_u32(rec, 8) {
                    dc.poly_fill_mode = if m == 2 { FillRule::NonZero } else { FillRule::EvenOdd };
                }
            }
            20 => {
                if let Ok(r) = read_u32(rec, 8) {
                    dc.rop2 = r;
                }
            }
            22 => {
                if let Ok(ta) = read_u32(rec, 8) {
                    dc.text_align = ta;
                }
            }
            24 => {
                if let Ok(cr) = read_u32(rec, 8) {
                    dc.text_color = color_from_colorref(cr);
                }
            }
            25 => {
                if let Ok(cr) = read_u32(rec, 8) {
                    dc.bk_color = color_from_colorref(cr);
                }
            }
            57 => {
                if let Ok(d) = read_u32(rec, 8) {
                    dc.arc_ccw = d != 2;
                }
            }
            13 | 16 | 21 | 23 | 48 | 49 | 50 | 51 | 52 | 58 | 98 | 99 | 100 | 101 | 115 => {
                if rtype == 49
                    && let Ok(ih) = read_u32(rec, 8)
                {
                    put_object(&mut objects, ih as usize, EmfObject::Palette)?;
                }
            }
            38 => {
                if let (Ok(ih), Ok(style), Ok(width_x), Ok(cr)) = (
                    read_u32(rec, 8),
                    read_u32(rec, 12),
                    read_i32(rec, 16),
                    read_u32(rec, 24),
                ) {
                    put_object(
                        &mut objects,
                        ih as usize,
                        EmfObject::Pen(EmfPen {
                            style,
                            width: width_x.unsigned_abs() as f64,
                            is_geometric: true,
                            color: color_from_colorref(cr),
                            cap: Cap::Round,
                            join: Join::Round,
                            dash: Vec::new(),
                        }),
                    )?;
                }
            }
            95 => {
                if rsize >= 52 {
                    let ih = read_u32(rec, 8)?;
                    let style = read_u32(rec, 28)?;
                    let width = read_u32(rec, 32)? as f64;
                    let brush_style = read_u32(rec, 36)?;
                    let cr = read_u32(rec, 40)?;
                    let num_dash = read_u32(rec, 48).unwrap_or(0) as usize;
                    let mut dash = Vec::new();
                    for i in 0..num_dash.min(64) {
                        if let Ok(v) = read_u32(rec, 52 + i * 4) {
                            dash.push(v as f64);
                        }
                    }
                    let eff_style = if brush_style == 1 { 5 } else { style };
                    let is_geometric = (style & 0x0001_0000) != 0;
                    put_object(
                        &mut objects,
                        ih as usize,
                        EmfObject::Pen(EmfPen {
                            style: eff_style,
                            width,
                            is_geometric,
                            color: color_from_colorref(cr),
                            cap: pen_cap(style),
                            join: pen_join(style),
                            dash,
                        }),
                    )?;
                }
            }
            39 => {
                if let (Ok(ih), Ok(style), Ok(cr)) = (read_u32(rec, 8), read_u32(rec, 12), read_u32(rec, 16)) {
                    let hatch = read_u32(rec, 20).unwrap_or(0);
                    put_object(
                        &mut objects,
                        ih as usize,
                        EmfObject::Brush(EmfBrush {
                            style,
                            color: color_from_colorref(cr),
                            hatch,
                            pattern: None,
                        }),
                    )?;
                }
            }
            93 | 94 => {
                // EMR_CREATEMONOBRUSH(93) / EMR_CREATEDIBPATTERNBRUSHPT(94)
                if rsize >= 32 {
                    let ih = read_u32(rec, 8)?;
                    let off_bmi = read_u32(rec, 16)? as usize;
                    let cb_bmi = read_u32(rec, 20)? as usize;
                    let off_bits = read_u32(rec, 24)? as usize;
                    let cb_bits = read_u32(rec, 28)? as usize;
                    let decoded = rec
                        .get(off_bmi..off_bmi.saturating_add(cb_bmi))
                        .zip(rec.get(off_bits..off_bits.saturating_add(cb_bits)))
                        .and_then(|(bmi, bits)| decode_dib_split(bmi, bits));
                    if let Some(d) = decoded {
                        account_pixels(&mut total_pixel_bytes, d.rgba.len())?;
                        put_object(
                            &mut objects,
                            ih as usize,
                            EmfObject::Brush(EmfBrush {
                                style: 5,
                                color: dc.text_color,
                                hatch: 0,
                                pattern: Some(Pixels {
                                    width: d.width,
                                    height: d.height,
                                    data: Arc::from(d.rgba),
                                }),
                            }),
                        )?;
                    } else {
                        put_object(
                            &mut objects,
                            ih as usize,
                            EmfObject::Brush(EmfBrush {
                                style: 1, // 실패 시 이전 붓이 남지 않게 빈 붓을 둔다.
                                color: Color::BLACK,
                                hatch: 0,
                                pattern: None,
                            }),
                        )?;
                        unsupported.record(rtype, emf_record_name(rtype), "무늬 붓 DIB를 해석할 수 없다");
                    }
                }
            }
            82 => {
                if rsize >= 104 {
                    let ih = read_u32(rec, 8)?;
                    let height = read_i32(rec, 12)?;
                    let escapement = read_i32(rec, 20)?;
                    let weight = read_i32(rec, 28)?;
                    let italic = rec[32] != 0;
                    let underline = rec[33] != 0;
                    let strikeout = rec[34] != 0;
                    let charset = rec[35];
                    let face_name = decode_utf16le_z(&rec[40..104]);
                    put_object(
                        &mut objects,
                        ih as usize,
                        EmfObject::Font(EmfFont {
                            height,
                            escapement,
                            weight,
                            italic,
                            underline,
                            strikeout,
                            charset,
                            face_name,
                        }),
                    )?;
                }
            }
            37 => {
                if let Ok(ih) = read_u32(rec, 8) {
                    if ih >= STOCK_OBJECT_BASE {
                        select_stock_object(&mut dc, ih - STOCK_OBJECT_BASE);
                    } else if let Some(Some(obj)) = objects.get(ih as usize) {
                        match obj {
                            EmfObject::Pen(p) => dc.pen = p.clone(),
                            EmfObject::Brush(b) => dc.brush = b.clone(),
                            EmfObject::Font(f) => dc.font = f.clone(),
                            EmfObject::Palette => {}
                        }
                    }
                }
            }
            40 => {
                if let Ok(ih) = read_u32(rec, 8)
                    && let Some(slot) = objects.get_mut(ih as usize)
                {
                    *slot = None;
                }
            }
            59 => {
                in_path = true;
                path_segs.clear();
            }
            60 => {
                in_path = false;
            }
            61 => {
                if in_path {
                    path_segs.push(Segment::Close);
                }
            }
            68 => {
                in_path = false;
                path_segs.clear();
            }
            62 => {
                let segs = std::mem::take(&mut path_segs);
                if emf_rop2_allows_draw(&dc, rtype, &mut unsupported) {
                    let fill = current_emf_fill(&dc, &mut total_pixel_bytes)?;
                    emit_emf_path(&mut gdi_emitter, &mut emfplus, &dc, segs, fill, None)?;
                }
            }
            64 => {
                let segs = std::mem::take(&mut path_segs);
                if emf_rop2_allows_draw(&dc, rtype, &mut unsupported) {
                    let stroke = current_emf_stroke(&dc, &canvas);
                    emit_emf_path(&mut gdi_emitter, &mut emfplus, &dc, segs, None, stroke)?;
                }
            }
            63 => {
                let segs = std::mem::take(&mut path_segs);
                if emf_rop2_allows_draw(&dc, rtype, &mut unsupported) {
                    let fill = current_emf_fill(&dc, &mut total_pixel_bytes)?;
                    let stroke = current_emf_stroke(&dc, &canvas);
                    emit_emf_path(&mut gdi_emitter, &mut emfplus, &dc, segs, fill, stroke)?;
                }
            }
            67 => {
                // EMR_SELECTCLIPPATH: RGN_AND(1), RGN_COPY(5)
                let mode = read_u32(rec, 8).unwrap_or(5);
                let segs = std::mem::take(&mut path_segs);
                match mode {
                    5 => dc.clip.replace_include(segs, dc.poly_fill_mode, &mut next_clip_id),
                    1 => dc.clip.push_include(segs, dc.poly_fill_mode, &mut next_clip_id),
                    _ => {
                        unsupported.record(
                            rtype,
                            emf_record_name(rtype),
                            "교집합·복사 이외의 경로 자르기 결합 모드는 지원하지 않는다",
                        );
                    }
                }
            }
            30 => {
                if let (Ok(l), Ok(t), Ok(r), Ok(b)) = (
                    read_i32(rec, 8),
                    read_i32(rec, 12),
                    read_i32(rec, 16),
                    read_i32(rec, 20),
                ) {
                    let xf = logical_to_hwp(&dc, &canvas);
                    let rect = rect_from_corners(
                        xf.apply(Point {
                            x: l as f64,
                            y: t as f64,
                        }),
                        xf.apply(Point {
                            x: r as f64,
                            y: b as f64,
                        }),
                    );
                    dc.clip.push_include_rect(rect, &mut next_clip_id);
                }
            }
            29 => {
                if let (Ok(l), Ok(t), Ok(r), Ok(b)) = (
                    read_i32(rec, 8),
                    read_i32(rec, 12),
                    read_i32(rec, 16),
                    read_i32(rec, 20),
                ) {
                    let xf = logical_to_hwp(&dc, &canvas);
                    let excl = rect_from_corners(
                        xf.apply(Point {
                            x: l as f64,
                            y: t as f64,
                        }),
                        xf.apply(Point {
                            x: r as f64,
                            y: b as f64,
                        }),
                    );
                    dc.clip.push_exclude_rect(excl, &mut next_clip_id);
                }
            }
            75 => {
                // EMR_EXTSELECTCLIPRGN: cbRgnData(8), iMode(12), RGNDATAHEADER(16..48), rects(48..)
                let rgn_size = read_u32(rec, 8).unwrap_or(0) as usize;
                let mode = read_u32(rec, 12).unwrap_or(5);
                if rgn_size == 0 && mode == 5 {
                    dc.clip.reset(&mut next_clip_id);
                } else if rsize >= 48 && rgn_size >= 32 {
                    let n_count = (read_u32(rec, 24).unwrap_or(0) as usize).min(1024);
                    let mut rects = Vec::with_capacity(n_count);
                    for i in 0..n_count {
                        let o = 48 + i * 16;
                        if o + 16 > rec.len() {
                            break;
                        }
                        let l = read_i32(rec, o).unwrap_or(0) as f64;
                        let t = read_i32(rec, o + 4).unwrap_or(0) as f64;
                        let r = read_i32(rec, o + 8).unwrap_or(0) as f64;
                        let b = read_i32(rec, o + 12).unwrap_or(0) as f64;
                        rects.push(rect_from_corners(
                            canvas.device_to_hwp.apply(Point { x: l, y: t }),
                            canvas.device_to_hwp.apply(Point { x: r, y: b }),
                        ));
                    }
                    match mode {
                        5 => {
                            let mut segs = Vec::new();
                            for r in rects {
                                segs.extend(rect_segments(r));
                            }
                            dc.clip.replace_include(segs, FillRule::NonZero, &mut next_clip_id);
                        }
                        1 => {
                            let mut segs = Vec::new();
                            for r in rects {
                                segs.extend(rect_segments(r));
                            }
                            dc.clip.push_include(segs, FillRule::NonZero, &mut next_clip_id);
                        }
                        4 => {
                            // RGN_DIFF: 각 사각형을 제외한다.
                            for r in rects {
                                dc.clip.push_exclude_rect(r, &mut next_clip_id);
                            }
                        }
                        _ => {
                            unsupported.record(
                                rtype,
                                emf_record_name(rtype),
                                "COPY·AND·DIFF 이외의 영역 자르기 모드는 지원하지 않는다",
                            );
                        }
                    }
                }
            }
            27 => {
                if let (Ok(x), Ok(y)) = (read_i32(rec, 8), read_i32(rec, 12)) {
                    dc.cur_pos = (x as f64, y as f64);
                    if in_path {
                        let p = logical_to_hwp(&dc, &canvas).apply(Point {
                            x: x as f64,
                            y: y as f64,
                        });
                        path_segs.push(Segment::Move(p));
                    }
                }
            }
            54 => {
                if let (Ok(x), Ok(y)) = (read_i32(rec, 8), read_i32(rec, 12)) {
                    let xf = logical_to_hwp(&dc, &canvas);
                    let p0 = xf.apply(Point {
                        x: dc.cur_pos.0,
                        y: dc.cur_pos.1,
                    });
                    let p1 = xf.apply(Point {
                        x: x as f64,
                        y: y as f64,
                    });
                    dc.cur_pos = (x as f64, y as f64);
                    if in_path {
                        if path_segs.is_empty() {
                            path_segs.push(Segment::Move(p0));
                        }
                        path_segs.push(Segment::Line(p1));
                    } else if emf_rop2_allows_draw(&dc, rtype, &mut unsupported) {
                        let stroke = current_emf_stroke(&dc, &canvas);
                        emit_emf_path(
                            &mut gdi_emitter,
                            &mut emfplus,
                            &dc,
                            vec![Segment::Move(p0), Segment::Line(p1)],
                            None,
                            stroke,
                        )?;
                    }
                }
            }
            43 => {
                if let (Ok(l), Ok(t), Ok(r), Ok(b)) = (
                    read_i32(rec, 8),
                    read_i32(rec, 12),
                    read_i32(rec, 16),
                    read_i32(rec, 20),
                ) {
                    let xf = logical_to_hwp(&dc, &canvas);
                    let segs = vec![
                        Segment::Move(xf.apply(Point {
                            x: l as f64,
                            y: t as f64,
                        })),
                        Segment::Line(xf.apply(Point {
                            x: r as f64,
                            y: t as f64,
                        })),
                        Segment::Line(xf.apply(Point {
                            x: r as f64,
                            y: b as f64,
                        })),
                        Segment::Line(xf.apply(Point {
                            x: l as f64,
                            y: b as f64,
                        })),
                        Segment::Close,
                    ];
                    if in_path {
                        path_segs.extend(segs);
                    } else if emf_rop2_allows_draw(&dc, rtype, &mut unsupported) {
                        let fill = current_emf_fill(&dc, &mut total_pixel_bytes)?;
                        let stroke = current_emf_stroke(&dc, &canvas);
                        emit_emf_path(&mut gdi_emitter, &mut emfplus, &dc, segs, fill, stroke)?;
                    }
                }
            }
            42 => {
                if let (Ok(l), Ok(t), Ok(r), Ok(b)) = (
                    read_i32(rec, 8),
                    read_i32(rec, 12),
                    read_i32(rec, 16),
                    read_i32(rec, 20),
                ) {
                    let xf = logical_to_hwp(&dc, &canvas);
                    let raw = ellipse_segments(rect_from_corners(
                        Point {
                            x: l as f64,
                            y: t as f64,
                        },
                        Point {
                            x: r as f64,
                            y: b as f64,
                        },
                    ));
                    let segs = apply_transform_segs(&raw, xf);
                    if in_path {
                        path_segs.extend(segs);
                    } else if emf_rop2_allows_draw(&dc, rtype, &mut unsupported) {
                        let fill = current_emf_fill(&dc, &mut total_pixel_bytes)?;
                        let stroke = current_emf_stroke(&dc, &canvas);
                        emit_emf_path(&mut gdi_emitter, &mut emfplus, &dc, segs, fill, stroke)?;
                    }
                }
            }
            44 => {
                if let (Ok(l), Ok(t), Ok(r), Ok(b), Ok(cw), Ok(ch)) = (
                    read_i32(rec, 8),
                    read_i32(rec, 12),
                    read_i32(rec, 16),
                    read_i32(rec, 20),
                    read_i32(rec, 24),
                    read_i32(rec, 28),
                ) {
                    let xf = logical_to_hwp(&dc, &canvas);
                    let raw = round_rect_segments(
                        rect_from_corners(
                            Point {
                                x: l as f64,
                                y: t as f64,
                            },
                            Point {
                                x: r as f64,
                                y: b as f64,
                            },
                        ),
                        cw as f64 * 0.5,
                        ch as f64 * 0.5,
                    );
                    let segs = apply_transform_segs(&raw, xf);
                    if in_path {
                        path_segs.extend(segs);
                    } else if emf_rop2_allows_draw(&dc, rtype, &mut unsupported) {
                        let fill = current_emf_fill(&dc, &mut total_pixel_bytes)?;
                        let stroke = current_emf_stroke(&dc, &canvas);
                        emit_emf_path(&mut gdi_emitter, &mut emfplus, &dc, segs, fill, stroke)?;
                    }
                }
            }
            45..=47 | 55 => {
                if let (Ok(l), Ok(t), Ok(r), Ok(b), Ok(xs), Ok(ys), Ok(xe), Ok(ye)) = (
                    read_i32(rec, 8),
                    read_i32(rec, 12),
                    read_i32(rec, 16),
                    read_i32(rec, 20),
                    read_i32(rec, 24),
                    read_i32(rec, 28),
                    read_i32(rec, 32),
                    read_i32(rec, 36),
                ) {
                    let xf = logical_to_hwp(&dc, &canvas);
                    // 논리 좌표에서 Y축이 위로 커지면(행렬식 < 0) 화면 기준 호 방향이 반대가 된다.
                    let det = xf.a * xf.d - xf.b * xf.c;
                    let ccw_in_logical = if det < 0.0 { !dc.arc_ccw } else { dc.arc_ccw };
                    let mode = match rtype {
                        46 => GdiArcMode::Chord,
                        47 => GdiArcMode::Pie,
                        _ => GdiArcMode::Arc,
                    };
                    let raw = gdi_arc_segments(
                        rect_from_corners(
                            Point {
                                x: l as f64,
                                y: t as f64,
                            },
                            Point {
                                x: r as f64,
                                y: b as f64,
                            },
                        ),
                        Point {
                            x: xs as f64,
                            y: ys as f64,
                        },
                        Point {
                            x: xe as f64,
                            y: ye as f64,
                        },
                        ccw_in_logical,
                        mode,
                    );
                    let mut segs = apply_transform_segs(&raw, xf);
                    if rtype == 55 && !segs.is_empty() {
                        // EMR_ARCTO: 현재 위치에서 호 시작점으로 잇고, 현재 위치를 호 끝점으로 옮긴다.
                        let p_cur = xf.apply(Point {
                            x: dc.cur_pos.0,
                            y: dc.cur_pos.1,
                        });
                        if let Segment::Move(p_start) = segs[0] {
                            segs[0] = Segment::Line(p_start);
                            segs.insert(0, Segment::Move(p_cur));
                        }
                        if let Some(Segment::Curve(_, _, end_pt)) = raw.last() {
                            dc.cur_pos = (end_pt.x, end_pt.y);
                        }
                    }
                    if in_path {
                        path_segs.extend(segs);
                    } else if emf_rop2_allows_draw(&dc, rtype, &mut unsupported) {
                        let fill = if matches!(rtype, 46 | 47) {
                            current_emf_fill(&dc, &mut total_pixel_bytes)?
                        } else {
                            None
                        };
                        let stroke = current_emf_stroke(&dc, &canvas);
                        emit_emf_path(&mut gdi_emitter, &mut emfplus, &dc, segs, fill, stroke)?;
                    }
                }
            }
            2 | 3 | 4 | 5 | 6 | 85 | 86 | 87 | 88 | 89 => {
                let is_16 = rtype >= 85;
                let base_kind = if is_16 { rtype - 83 } else { rtype };
                let pts = read_emf_points(rec, 24, is_16);
                let xf = logical_to_hwp(&dc, &canvas);
                let mut segs = Vec::new();
                match base_kind {
                    2 => {
                        if pts.len() >= 4 {
                            segs.push(Segment::Move(xf.apply(pts[0])));
                            let mut i = 1;
                            while i + 2 < pts.len() {
                                segs.push(Segment::Curve(
                                    xf.apply(pts[i]),
                                    xf.apply(pts[i + 1]),
                                    xf.apply(pts[i + 2]),
                                ));
                                i += 3;
                            }
                        }
                    }
                    5 => {
                        if pts.len() >= 3 {
                            if !in_path || path_segs.is_empty() {
                                segs.push(Segment::Move(xf.apply(Point {
                                    x: dc.cur_pos.0,
                                    y: dc.cur_pos.1,
                                })));
                            }
                            let mut i = 0;
                            while i + 2 < pts.len() {
                                segs.push(Segment::Curve(
                                    xf.apply(pts[i]),
                                    xf.apply(pts[i + 1]),
                                    xf.apply(pts[i + 2]),
                                ));
                                dc.cur_pos = (pts[i + 2].x, pts[i + 2].y);
                                i += 3;
                            }
                        }
                    }
                    3 => {
                        for (i, pt) in pts.iter().enumerate() {
                            let p = xf.apply(*pt);
                            if i == 0 {
                                segs.push(Segment::Move(p));
                            } else {
                                segs.push(Segment::Line(p));
                            }
                        }
                        if segs.len() >= 2 {
                            segs.push(Segment::Close);
                        }
                    }
                    4 => {
                        for (i, pt) in pts.iter().enumerate() {
                            let p = xf.apply(*pt);
                            if i == 0 {
                                segs.push(Segment::Move(p));
                            } else {
                                segs.push(Segment::Line(p));
                            }
                        }
                    }
                    6 if !pts.is_empty() => {
                        if !in_path || path_segs.is_empty() {
                            segs.push(Segment::Move(xf.apply(Point {
                                x: dc.cur_pos.0,
                                y: dc.cur_pos.1,
                            })));
                        }
                        for pt in &pts {
                            segs.push(Segment::Line(xf.apply(*pt)));
                            dc.cur_pos = (pt.x, pt.y);
                        }
                    }
                    _ => {}
                }
                if in_path {
                    path_segs.extend(segs);
                } else if emf_rop2_allows_draw(&dc, rtype, &mut unsupported) && !segs.is_empty() {
                    let fill = if base_kind == 3 {
                        current_emf_fill(&dc, &mut total_pixel_bytes)?
                    } else {
                        None
                    };
                    let stroke = current_emf_stroke(&dc, &canvas);
                    emit_emf_path(&mut gdi_emitter, &mut emfplus, &dc, segs, fill, stroke)?;
                }
            }
            7 | 8 | 90 | 91 => {
                let is_16 = matches!(rtype, 90 | 91);
                let is_polygon = matches!(rtype, 8 | 91);
                let segs = read_emf_polypoly(rec, is_16, is_polygon, logical_to_hwp(&dc, &canvas));
                if in_path {
                    path_segs.extend(segs);
                } else if emf_rop2_allows_draw(&dc, rtype, &mut unsupported) && !segs.is_empty() {
                    let fill = if is_polygon {
                        current_emf_fill(&dc, &mut total_pixel_bytes)?
                    } else {
                        None
                    };
                    let stroke = current_emf_stroke(&dc, &canvas);
                    emit_emf_path(&mut gdi_emitter, &mut emfplus, &dc, segs, fill, stroke)?;
                }
            }
            83 | 84 => {
                handle_emf_exttextout(
                    rec,
                    rtype == 84,
                    &mut dc,
                    &canvas,
                    &mut gdi_emitter,
                    &mut emfplus,
                    &mut next_clip_id,
                    &mut unsupported,
                )?;
            }
            108 => {
                handle_emf_smalltextout(rec, &dc, &canvas, &mut gdi_emitter, &mut emfplus)?;
            }
            81 => {
                handle_emf_stretchdibits(
                    rec,
                    &dc,
                    &canvas,
                    &mut gdi_emitter,
                    &mut emfplus,
                    &mut pending_mask,
                    &mut total_pixel_bytes,
                    &mut unsupported,
                )?;
            }
            76 | 77 => {
                handle_emf_bitblt(
                    rec,
                    rtype,
                    &dc,
                    &canvas,
                    &mut gdi_emitter,
                    &mut emfplus,
                    &mut total_pixel_bytes,
                    &mut unsupported,
                )?;
            }
            80 => {
                handle_emf_setdibits(
                    rec,
                    &dc,
                    &canvas,
                    &mut gdi_emitter,
                    &mut emfplus,
                    &mut total_pixel_bytes,
                    &mut unsupported,
                )?;
            }
            _ => {
                if !(emfplus.active && emfplus.dual_mode && !emfplus.get_dc_pending) {
                    unsupported.record(rtype, emf_record_name(rtype), "지원하지 않는 EMF 기록이다");
                }
            }
        }
    }

    if let Some(mask) = pending_mask.take() {
        flush_emf_mask(&mut gdi_emitter, &mut emfplus, mask, &mut unsupported)?;
    }

    // DualMode EMF+: EMF+에 미지원 그리기 기록이 있거나 항목이 비었으면 GDI 폴백을 사용한다.
    let use_emfplus = emfplus.active && !emfplus.is_empty() && !(emfplus.dual_mode && emfplus.has_unsupported_draw);
    let (format, final_items) = if use_emfplus {
        (Format::EmfPlus, emfplus.finish()?)
    } else {
        (Format::Emf, gdi_emitter.finish()?)
    };

    Ok(Output {
        format,
        drawing: Drawing {
            width: canvas.width,
            height: canvas.height,
            items: final_items,
        },
        unsupported: unsupported.into_vec(),
    })
}

fn push_gdi_item(
    gdi_emitter: &mut ClipEmitter,
    emfplus: &mut EmfPlusPlayer,
    clip: &ClipStack,
    item: Item,
) -> Result<(), Error> {
    if emfplus.active && emfplus.get_dc_pending {
        emfplus.push_gdi_item(clip, item.clone())?;
    }
    gdi_emitter.push(clip, item)
}

fn emf_rop2_allows_draw(dc: &EmfDc, rtype: u32, unsupported: &mut UnsupportedTracker) -> bool {
    match dc.rop2 {
        R2_COPYPEN | R2_BLACK | R2_WHITE => true,
        R2_NOP => false,
        _ => {
            unsupported.record(
                rtype,
                emf_record_name(rtype),
                "배경 픽셀과 섞는 ROP2 연산은 Drawing에서 표현할 수 없다",
            );
            false
        }
    }
}

fn build_canvas(
    bounds: (f64, f64, f64, f64),
    frame: (f64, f64, f64, f64),
    dev: (f64, f64),
    mm: (f64, f64),
) -> EmfCanvas {
    let px_per_mm_x = if dev.0 > 0.0 && mm.0 > 0.0 {
        dev.0 / mm.0
    } else {
        96.0 / 25.4
    };
    let px_per_mm_y = if dev.1 > 0.0 && mm.1 > 0.0 {
        dev.1 / mm.1
    } else {
        96.0 / 25.4
    };

    let frame_w = (frame.2 - frame.0).abs();
    let frame_h = (frame.3 - frame.1).abs();
    let (width, height, origin_x, origin_y, sx, sy) = if frame_w > 0.5 && frame_h > 0.5 {
        let w = frame_w * HIMETRIC_TO_HWPUNIT;
        let h = frame_h * HIMETRIC_TO_HWPUNIT;
        let ox = frame.0.min(frame.2) * HIMETRIC_TO_HWPUNIT;
        let oy = frame.1.min(frame.3) * HIMETRIC_TO_HWPUNIT;
        let sx = (100.0 / px_per_mm_x) * HIMETRIC_TO_HWPUNIT;
        let sy = (100.0 / px_per_mm_y) * HIMETRIC_TO_HWPUNIT;
        (w, h, ox, oy, sx, sy)
    } else {
        let bw = (bounds.2 - bounds.0).abs().max(1.0);
        let bh = (bounds.3 - bounds.1).abs().max(1.0);
        let ox = bounds.0.min(bounds.2) * PX96_TO_HWPUNIT;
        let oy = bounds.1.min(bounds.3) * PX96_TO_HWPUNIT;
        (
            bw * PX96_TO_HWPUNIT,
            bh * PX96_TO_HWPUNIT,
            ox,
            oy,
            PX96_TO_HWPUNIT,
            PX96_TO_HWPUNIT,
        )
    };

    let device_to_hwp = Transform {
        a: sx,
        b: 0.0,
        c: 0.0,
        d: sy,
        tx: -origin_x,
        ty: -origin_y,
    };

    EmfCanvas {
        width,
        height,
        device_to_hwp,
        px_per_mm_x,
        px_per_mm_y,
    }
}

fn apply_fixed_map_mode(dc: &mut EmfDc, canvas: &EmfCanvas) {
    match dc.map_mode {
        MM_TEXT => {
            dc.win_ext = (1.0, 1.0);
            dc.vp_ext = (1.0, 1.0);
        }
        MM_LOMETRIC => {
            dc.win_ext = (10.0, 10.0);
            dc.vp_ext = (canvas.px_per_mm_x, -canvas.px_per_mm_y);
        }
        MM_HIMETRIC => {
            dc.win_ext = (100.0, 100.0);
            dc.vp_ext = (canvas.px_per_mm_x, -canvas.px_per_mm_y);
        }
        MM_LOENGLISH => {
            dc.win_ext = (100.0, 100.0);
            dc.vp_ext = (canvas.px_per_mm_x * 25.4, -canvas.px_per_mm_y * 25.4);
        }
        MM_HIENGLISH => {
            dc.win_ext = (1000.0, 1000.0);
            dc.vp_ext = (canvas.px_per_mm_x * 25.4, -canvas.px_per_mm_y * 25.4);
        }
        MM_TWIPS => {
            dc.win_ext = (1440.0, 1440.0);
            dc.vp_ext = (canvas.px_per_mm_x * 25.4, -canvas.px_per_mm_y * 25.4);
        }
        _ => {}
    }
}

fn logical_to_hwp(dc: &EmfDc, canvas: &EmfCanvas) -> Transform {
    let sx = if dc.win_ext.0.abs() > 1e-9 {
        dc.vp_ext.0 / dc.win_ext.0
    } else {
        1.0
    };
    let sy = if dc.win_ext.1.abs() > 1e-9 {
        dc.vp_ext.1 / dc.win_ext.1
    } else {
        1.0
    };
    let win_to_dev = Transform {
        a: sx,
        b: 0.0,
        c: 0.0,
        d: sy,
        tx: dc.vp_org.0 - dc.win_org.0 * sx,
        ty: dc.vp_org.1 - dc.win_org.1 * sy,
    };
    let log_to_dev = compose_transform(win_to_dev, dc.world);
    compose_transform(canvas.device_to_hwp, log_to_dev)
}

fn current_emf_fill(dc: &EmfDc, total_pixel_bytes: &mut usize) -> Result<Option<Fill>, Error> {
    if dc.brush.style == 1 {
        return Ok(None);
    }
    if dc.rop2 == R2_BLACK {
        return Ok(Some(Fill::Solid(opaque_paint(Color::BLACK))));
    }
    if dc.rop2 == R2_WHITE {
        return Ok(Some(Fill::Solid(opaque_paint(Color {
            red: 255,
            green: 255,
            blue: 255,
        }))));
    }
    if dc.brush.style == 2 {
        let bg = if dc.bk_mode == 2 {
            Some(opaque_paint(dc.bk_color))
        } else {
            None
        };
        let tile = hatch_pattern_tile(dc.brush.hatch, opaque_paint(dc.brush.color), bg);
        account_pixels(total_pixel_bytes, tile.data.len())?;
        return Ok(Some(Fill::Pattern(Pattern {
            tile,
            area: Rect {
                x: 0.0,
                y: 0.0,
                width: 8.0 * PX96_TO_HWPUNIT,
                height: 8.0 * PX96_TO_HWPUNIT,
            },
        })));
    }
    if let Some(ref tile) = dc.brush.pattern {
        return Ok(Some(Fill::Pattern(Pattern {
            area: Rect {
                x: 0.0,
                y: 0.0,
                width: tile.width as f64 * PX96_TO_HWPUNIT,
                height: tile.height as f64 * PX96_TO_HWPUNIT,
            },
            tile: tile.clone(),
        })));
    }
    Ok(Some(Fill::Solid(opaque_paint(dc.brush.color))))
}

fn current_emf_stroke(dc: &EmfDc, canvas: &EmfCanvas) -> Option<Stroke> {
    if (dc.pen.style & 0x0F) == 5 {
        return None;
    }
    let color = match dc.rop2 {
        R2_BLACK => Color::BLACK,
        R2_WHITE => Color {
            red: 255,
            green: 255,
            blue: 255,
        },
        _ => dc.pen.color,
    };
    let scale = if dc.pen.is_geometric {
        let xf = logical_to_hwp(dc, canvas);
        (xf.a.hypot(xf.b) + xf.c.hypot(xf.d)) * 0.5
    } else {
        // PS_COSMETIC 펜 폭은 장치 픽셀 단위다.
        (canvas.device_to_hwp.a.abs() + canvas.device_to_hwp.d.abs()) * 0.5
    };
    let width = if dc.pen.width <= 0.0 { 0.0 } else { dc.pen.width * scale };
    let dash = if !dc.pen.dash.is_empty() {
        dc.pen.dash.iter().map(|&d| d * scale).collect()
    } else {
        pen_dash_pattern(dc.pen.style, width.max(scale))
    };
    Some(Stroke {
        paint: opaque_paint(color),
        width,
        cap: dc.pen.cap,
        join: dc.pen.join,
        dash,
    })
}

fn emit_emf_path(
    gdi_emitter: &mut ClipEmitter,
    emfplus: &mut EmfPlusPlayer,
    dc: &EmfDc,
    segments: Vec<Segment>,
    fill: Option<Fill>,
    stroke: Option<Stroke>,
) -> Result<(), Error> {
    if segments.is_empty() || (fill.is_none() && stroke.is_none()) {
        return Ok(());
    }
    let item = Item::Path(Path {
        segments,
        fill,
        rule: dc.poly_fill_mode,
        stroke,
    });
    push_gdi_item(gdi_emitter, emfplus, &dc.clip, item)
}

#[allow(clippy::too_many_arguments)]
fn handle_emf_exttextout(
    rec: &[u8],
    wide: bool,
    dc: &mut EmfDc,
    canvas: &EmfCanvas,
    gdi_emitter: &mut ClipEmitter,
    emfplus: &mut EmfPlusPlayer,
    next_clip_id: &mut u64,
    unsupported: &mut UnsupportedTracker,
) -> Result<(), Error> {
    if rec.len() < 76 {
        return Ok(());
    }
    let rtype = if wide { 84 } else { 83 };
    let graphics_mode = read_u32(rec, 24).unwrap_or(1);
    let ex_scale = read_f32(rec, 28).unwrap_or(1.0) as f64;
    let ey_scale = read_f32(rec, 32).unwrap_or(1.0) as f64;
    let ref_x = read_i32(rec, 36).unwrap_or(0) as f64;
    let ref_y = read_i32(rec, 40).unwrap_or(0) as f64;
    let n_chars = (read_u32(rec, 44).unwrap_or(0) as usize).min(MAX_TEXT_LEN);
    let off_str = read_u32(rec, 48).unwrap_or(0) as usize;
    let opts = read_u32(rec, 52).unwrap_or(0);
    let off_dx = read_u32(rec, 72).unwrap_or(0) as usize;

    let xf = logical_to_hwp(dc, canvas);
    let scale_x = xf.a.hypot(xf.b);
    let scale_y = xf.c.hypot(xf.d);
    let (dx_scale, font_sy) = if graphics_mode == 1 {
        let sx = if ex_scale.abs() > 1e-6 {
            ex_scale.abs() * HIMETRIC_TO_HWPUNIT
        } else {
            scale_x
        };
        let sy = if ey_scale.abs() > 1e-6 {
            ey_scale.abs() * HIMETRIC_TO_HWPUNIT
        } else {
            scale_y
        };
        (sx, sy)
    } else {
        (scale_x, scale_y)
    };

    let opt_rect = if (opts & (ETO_OPAQUE | ETO_CLIPPED)) != 0 {
        let l = read_i32(rec, 56).unwrap_or(0) as f64;
        let t = read_i32(rec, 60).unwrap_or(0) as f64;
        let r = read_i32(rec, 64).unwrap_or(0) as f64;
        let b = read_i32(rec, 68).unwrap_or(0) as f64;
        Some(rect_from_corners(
            xf.apply(Point { x: l, y: t }),
            xf.apply(Point { x: r, y: b }),
        ))
    } else {
        None
    };

    if (opts & ETO_OPAQUE) != 0
        && let Some(r) = opt_rect
    {
        let bg = make_filled_rect(r, Fill::Solid(opaque_paint(dc.bk_color)), None);
        push_gdi_item(gdi_emitter, emfplus, &dc.clip, bg)?;
    }

    if n_chars == 0 {
        return Ok(());
    }
    if (opts & ETO_GLYPH_INDEX) != 0 {
        unsupported.record(
            rtype,
            emf_record_name(rtype),
            "ETO_GLYPH_INDEX 글리프 번호는 글꼴 표 없이 문자로 바꿀 수 없다",
        );
        return Ok(());
    }
    if (opts & ETO_PDY) != 0 {
        unsupported.record(
            rtype,
            emf_record_name(rtype),
            "ETO_PDY(2차원 글자 간격)는 Drawing::Text에서 표현할 수 없다",
        );
    }
    if dc.font.underline || dc.font.strikeout {
        unsupported.record(
            rtype,
            emf_record_name(rtype),
            "밑줄·취소선 속성은 Drawing::Text에 대응 필드가 없다",
        );
    }
    if dc.bk_mode == 2 && (opts & ETO_OPAQUE) == 0 {
        unsupported.record(
            rtype,
            emf_record_name(rtype),
            "불투명 글자 배경(BkMode=OPAQUE)은 Drawing::Text에서 직접 표현할 수 없다",
        );
    }

    let byte_len = if wide { n_chars * 2 } else { n_chars };
    let Some(str_bytes) = rec.get(off_str..off_str.saturating_add(byte_len)) else {
        unsupported.record(rtype, emf_record_name(rtype), "문자열 영역이 기록 밖으로 잘렸다");
        return Ok(());
    };
    let text = if wide {
        decode_utf16le(str_bytes)
    } else {
        decode_gdi_bytes(str_bytes, dc.font.charset)
    };

    let mut dx_vals = Vec::new();
    let dx_stride = if (opts & ETO_PDY) != 0 { 8 } else { 4 };
    if off_dx > 0 && off_dx + n_chars * dx_stride <= rec.len() {
        for i in 0..n_chars {
            if let Ok(v) = read_i32(rec, off_dx + i * dx_stride) {
                dx_vals.push(v as f64 * dx_scale);
            }
        }
    }

    let font_size = if dc.font.height == 0 {
        12.0 * 100.0
    } else if dc.font.height < 0 {
        dc.font.height.unsigned_abs() as f64 * font_sy
    } else {
        dc.font.height as f64 * font_sy * 0.85
    };
    let advances = dx_to_advances(&dx_vals);
    let (lx, ly) = if (dc.text_align & TA_UPDATECP) != 0 {
        dc.cur_pos
    } else {
        (ref_x, ref_y)
    };
    let raw_origin = xf.apply(Point { x: lx, y: ly });
    let origin = adjust_text_origin(raw_origin, dc.text_align, font_size, &text, &advances);

    if (dc.text_align & TA_UPDATECP) != 0 && scale_x > 1e-9 {
        let total_w = estimate_text_width(&text, font_size, &advances);
        dc.cur_pos.0 += total_w / scale_x;
    }

    let mut item = Item::Text(Text {
        text,
        origin,
        font: dc.font.face_name.clone(),
        size: font_size,
        bold: dc.font.weight >= 600,
        italic: dc.font.italic,
        paint: opaque_paint(dc.text_color),
        advances,
    });
    if dc.font.escapement != 0 {
        let rot = rotation_around(raw_origin, escapement_to_radians(dc.font.escapement));
        item = Item::Group(Group {
            transform: rot,
            clip: None,
            items: vec![item],
        });
    }
    // 월드 변환에 회전·기울임이 있으면 텍스트를 Group 변환으로 감싼다.
    if xf.b.abs() > 1e-6 || xf.c.abs() > 1e-6 {
        let sx = scale_x.max(1e-9);
        let sy = scale_y.max(1e-9);
        let rot = Transform {
            a: xf.a / sx,
            b: xf.b / sx,
            c: xf.c / sy,
            d: xf.d / sy,
            tx: raw_origin.x - (xf.a / sx) * raw_origin.x - (xf.c / sy) * raw_origin.y,
            ty: raw_origin.y - (xf.b / sx) * raw_origin.x - (xf.d / sy) * raw_origin.y,
        };
        item = Item::Group(Group {
            transform: rot,
            clip: None,
            items: vec![item],
        });
    }

    if (opts & ETO_CLIPPED) != 0
        && let Some(r) = opt_rect
    {
        if emfplus.active && emfplus.get_dc_pending {
            let mut temp = dc.clip.clone();
            temp.push_include_rect(r, next_clip_id);
            emfplus.push_gdi_item(&temp, item.clone())?;
        }
        gdi_emitter.push_with_extra_rect(&dc.clip, r, item, next_clip_id)
    } else {
        push_gdi_item(gdi_emitter, emfplus, &dc.clip, item)
    }
}

fn handle_emf_smalltextout(
    rec: &[u8],
    dc: &EmfDc,
    canvas: &EmfCanvas,
    gdi_emitter: &mut ClipEmitter,
    emfplus: &mut EmfPlusPlayer,
) -> Result<(), Error> {
    if rec.len() < 36 {
        return Ok(());
    }
    let x = read_i32(rec, 8).unwrap_or(0) as f64;
    let y = read_i32(rec, 12).unwrap_or(0) as f64;
    let n_chars = (read_u32(rec, 16).unwrap_or(0) as usize).min(MAX_TEXT_LEN);
    let fu_opts = read_u32(rec, 20).unwrap_or(0);
    let no_rect = (fu_opts & 0x0100) != 0;
    let small_chars = (fu_opts & 0x0200) != 0;
    let str_off: usize = if no_rect { 36 } else { 52 };
    let byte_len = if small_chars { n_chars } else { n_chars * 2 };
    let Some(str_bytes) = rec.get(str_off..str_off.saturating_add(byte_len)) else {
        return Ok(());
    };
    let text = if small_chars {
        decode_gdi_bytes(str_bytes, dc.font.charset)
    } else {
        decode_utf16le(str_bytes)
    };
    let xf = logical_to_hwp(dc, canvas);
    let sy = xf.c.hypot(xf.d);
    let font_size = (dc.font.height.unsigned_abs().max(1) as f64) * sy;
    let raw_origin = xf.apply(Point { x, y });
    let origin = adjust_text_origin(raw_origin, dc.text_align, font_size, &text, &[]);
    let item = Item::Text(Text {
        text,
        origin,
        font: dc.font.face_name.clone(),
        size: font_size,
        bold: dc.font.weight >= 600,
        italic: dc.font.italic,
        paint: opaque_paint(dc.text_color),
        advances: Vec::new(),
    });
    push_gdi_item(gdi_emitter, emfplus, &dc.clip, item)
}

#[allow(clippy::too_many_arguments)]
fn handle_emf_stretchdibits(
    rec: &[u8],
    dc: &EmfDc,
    canvas: &EmfCanvas,
    gdi_emitter: &mut ClipEmitter,
    emfplus: &mut EmfPlusPlayer,
    pending_mask: &mut Option<EmfPendingMask>,
    total_pixel_bytes: &mut usize,
    unsupported: &mut UnsupportedTracker,
) -> Result<(), Error> {
    if rec.len() < 80 {
        return Ok(());
    }
    let x_dst = read_i32(rec, 24)? as f64;
    let y_dst = read_i32(rec, 28)? as f64;
    let x_src = read_i32(rec, 32)?;
    let y_src = read_i32(rec, 36)?;
    let cx_src = read_i32(rec, 40)?;
    let cy_src = read_i32(rec, 44)?;
    let off_bmi = read_u32(rec, 48)? as usize;
    let cb_bmi = read_u32(rec, 52)? as usize;
    let off_bits = read_u32(rec, 56)? as usize;
    let cb_bits = read_u32(rec, 60)? as usize;
    let rop = read_u32(rec, 68)?;
    let cx_dst = read_i32(rec, 72)? as f64;
    let cy_dst = read_i32(rec, 76)? as f64;

    if rop == ROP_NOP {
        return Ok(());
    }
    let Some(bmi) = rec.get(off_bmi..off_bmi.saturating_add(cb_bmi)) else {
        return Ok(());
    };
    let Some(bits) = rec.get(off_bits..off_bits.saturating_add(cb_bits)) else {
        return Ok(());
    };
    let Some(decoded) = decode_dib_split(bmi, bits) else {
        unsupported.record(81, "EMR_STRETCHDIBITS", "지원하지 않거나 손상된 DIB 비트맵이다");
        return Ok(());
    };
    account_pixels(total_pixel_bytes, decoded.rgba.len())?;

    let xf = logical_to_hwp(dc, canvas);
    let p0 = xf.apply(Point { x: x_dst, y: y_dst });
    let p1 = xf.apply(Point {
        x: x_dst + cx_dst,
        y: y_dst + cy_dst,
    });
    let flip_x = p1.x < p0.x;
    let flip_y = p1.y < p0.y;
    let dst_rect = rect_from_corners(p0, p1);

    let Some((pixels, uv)) = decoded.crop_to_pixels(x_src, y_src, cx_src, cy_src, true, flip_x, flip_y) else {
        return Ok(());
    };
    let eff_dst = sub_rect(dst_rect, uv);

    match rop {
        ROP_SRCCOPY => {
            if let Some(mask) = pending_mask.take() {
                flush_emf_mask(gdi_emitter, emfplus, mask, unsupported)?;
            }
            push_gdi_item(
                gdi_emitter,
                emfplus,
                &dc.clip,
                Item::Picture(Picture { area: eff_dst, pixels }),
            )
        }
        ROP_SRCAND => {
            if let Some(mask) = pending_mask.take() {
                if mask.rop == ROP_SRCPAINT && rects_approx_eq(mask.area, eff_dst) {
                    let merged = combine_mask_and_color(&mask.pixels, &pixels, false);
                    return push_gdi_item(
                        gdi_emitter,
                        emfplus,
                        &dc.clip,
                        Item::Picture(Picture {
                            area: eff_dst,
                            pixels: merged,
                        }),
                    );
                }
                flush_emf_mask(gdi_emitter, emfplus, mask, unsupported)?;
            }
            *pending_mask = Some(EmfPendingMask {
                rtype: 81,
                rop: ROP_SRCAND,
                area: eff_dst,
                pixels,
                clip: dc.clip.clone(),
            });
            Ok(())
        }
        ROP_SRCPAINT => {
            if let Some(mask) = pending_mask.take() {
                if mask.rop == ROP_SRCAND && rects_approx_eq(mask.area, eff_dst) {
                    let merged = combine_mask_and_color(&mask.pixels, &pixels, true);
                    return push_gdi_item(
                        gdi_emitter,
                        emfplus,
                        &dc.clip,
                        Item::Picture(Picture {
                            area: eff_dst,
                            pixels: merged,
                        }),
                    );
                }
                flush_emf_mask(gdi_emitter, emfplus, mask, unsupported)?;
            }
            *pending_mask = Some(EmfPendingMask {
                rtype: 81,
                rop: ROP_SRCPAINT,
                area: eff_dst,
                pixels,
                clip: dc.clip.clone(),
            });
            Ok(())
        }
        ROP_SRCINVERT => {
            if let Some(mask) = pending_mask.take() {
                if mask.rop == ROP_SRCAND && rects_approx_eq(mask.area, eff_dst) {
                    let (merged, had_xor) = combine_mask_and_color_xor(&mask.pixels, &pixels);
                    if had_xor {
                        unsupported.record(
                            81,
                            "EMR_STRETCHDIBITS",
                            "마스크 흰 영역의 배경 XOR 픽셀은 투명으로 근사했다",
                        );
                    }
                    return push_gdi_item(
                        gdi_emitter,
                        emfplus,
                        &dc.clip,
                        Item::Picture(Picture {
                            area: eff_dst,
                            pixels: merged,
                        }),
                    );
                }
                flush_emf_mask(gdi_emitter, emfplus, mask, unsupported)?;
            }
            unsupported.record(
                81,
                "EMR_STRETCHDIBITS",
                "XOR 비트맵 연산(SRCINVERT)은 Drawing에서 표현할 수 없다",
            );
            Ok(())
        }
        _ => {
            unsupported.record(81, "EMR_STRETCHDIBITS", "지원하지 않는 비트맵 ROP 연산이다");
            Ok(())
        }
    }
}

fn flush_emf_mask(
    gdi_emitter: &mut ClipEmitter,
    emfplus: &mut EmfPlusPlayer,
    mask: EmfPendingMask,
    unsupported: &mut UnsupportedTracker,
) -> Result<(), Error> {
    let mut out = mask.pixels.data.to_vec();
    for px in out.as_chunks_mut::<4>().0 {
        if (mask.rop == ROP_SRCAND && px[0] == 255 && px[1] == 255 && px[2] == 255)
            || (mask.rop == ROP_SRCPAINT && px[0] == 0 && px[1] == 0 && px[2] == 0)
        {
            px[3] = 0;
        }
    }
    unsupported.record(
        mask.rtype,
        emf_record_name(mask.rtype),
        "짝 없는 단독 SRCAND/SRCPAINT는 투명 근사로 그렸다",
    );
    push_gdi_item(
        gdi_emitter,
        emfplus,
        &mask.clip,
        Item::Picture(Picture {
            area: mask.area,
            pixels: Pixels {
                width: mask.pixels.width,
                height: mask.pixels.height,
                data: Arc::from(out),
            },
        }),
    )
}

#[allow(clippy::too_many_arguments)]
fn handle_emf_bitblt(
    rec: &[u8],
    rtype: u32,
    dc: &EmfDc,
    canvas: &EmfCanvas,
    gdi_emitter: &mut ClipEmitter,
    emfplus: &mut EmfPlusPlayer,
    total_pixel_bytes: &mut usize,
    unsupported: &mut UnsupportedTracker,
) -> Result<(), Error> {
    if rec.len() < 100 {
        return Ok(());
    }
    let x_dst = read_i32(rec, 24)? as f64;
    let y_dst = read_i32(rec, 28)? as f64;
    let cx_dst = read_i32(rec, 32)? as f64;
    let cy_dst = read_i32(rec, 36)? as f64;
    let rop = read_u32(rec, 40)?;
    let x_src = read_i32(rec, 44)?;
    let y_src = read_i32(rec, 48)?;
    let off_bmi = read_u32(rec, 84)? as usize;
    let cb_bmi = read_u32(rec, 88)? as usize;
    let off_bits = read_u32(rec, 92)? as usize;
    let cb_bits = read_u32(rec, 96)? as usize;

    let xf = logical_to_hwp(dc, canvas);
    let p0 = xf.apply(Point { x: x_dst, y: y_dst });
    let p1 = xf.apply(Point {
        x: x_dst + cx_dst,
        y: y_dst + cy_dst,
    });
    let flip_x = p1.x < p0.x;
    let flip_y = p1.y < p0.y;
    let area = rect_from_corners(p0, p1);

    if cb_bmi == 0 || cb_bits == 0 {
        match rop {
            ROP_NOP => {}
            ROP_PATCOPY => {
                if let Some(fill) = current_emf_fill(dc, total_pixel_bytes)? {
                    push_gdi_item(gdi_emitter, emfplus, &dc.clip, make_filled_rect(area, fill, None))?;
                }
            }
            ROP_BLACKNESS => {
                push_gdi_item(
                    gdi_emitter,
                    emfplus,
                    &dc.clip,
                    make_filled_rect(area, Fill::Solid(opaque_paint(Color::BLACK)), None),
                )?;
            }
            ROP_WHITENESS => {
                push_gdi_item(
                    gdi_emitter,
                    emfplus,
                    &dc.clip,
                    make_filled_rect(
                        area,
                        Fill::Solid(opaque_paint(Color {
                            red: 255,
                            green: 255,
                            blue: 255,
                        })),
                        None,
                    ),
                )?;
            }
            _ => {
                unsupported.record(
                    rtype,
                    emf_record_name(rtype),
                    "소스 비트맵 없는 특수 ROP 연산은 지원하지 않는다",
                );
            }
        }
        return Ok(());
    }

    if rop != ROP_SRCCOPY {
        unsupported.record(
            rtype,
            emf_record_name(rtype),
            "SRCCOPY 이외의 BitBlt ROP 연산은 지원하지 않는다",
        );
        return Ok(());
    }

    let Some(bmi) = rec.get(off_bmi..off_bmi.saturating_add(cb_bmi)) else {
        return Ok(());
    };
    let Some(bits) = rec.get(off_bits..off_bits.saturating_add(cb_bits)) else {
        return Ok(());
    };
    let Some(decoded) = decode_dib_split(bmi, bits) else {
        unsupported.record(rtype, emf_record_name(rtype), "지원하지 않거나 손상된 DIB 비트맵이다");
        return Ok(());
    };
    account_pixels(total_pixel_bytes, decoded.rgba.len())?;

    let (sw, sh) = if rtype == 77 && rec.len() >= 108 {
        (read_i32(rec, 100)?, read_i32(rec, 104)?)
    } else {
        (decoded.width as i32, decoded.height as i32)
    };
    let Some((pixels, uv)) = decoded.crop_to_pixels(x_src, y_src, sw, sh, false, flip_x, flip_y) else {
        return Ok(());
    };
    let eff_dst = sub_rect(area, uv);
    push_gdi_item(
        gdi_emitter,
        emfplus,
        &dc.clip,
        Item::Picture(Picture { area: eff_dst, pixels }),
    )
}

fn handle_emf_setdibits(
    rec: &[u8],
    dc: &EmfDc,
    canvas: &EmfCanvas,
    gdi_emitter: &mut ClipEmitter,
    emfplus: &mut EmfPlusPlayer,
    total_pixel_bytes: &mut usize,
    unsupported: &mut UnsupportedTracker,
) -> Result<(), Error> {
    if rec.len() < 76 {
        return Ok(());
    }
    let x_dst = read_i32(rec, 24)? as f64;
    let y_dst = read_i32(rec, 28)? as f64;
    let x_src = read_i32(rec, 32)?;
    let y_src = read_i32(rec, 36)?;
    let cx_src = read_i32(rec, 40)?;
    let cy_src = read_i32(rec, 44)?;
    let off_bmi = read_u32(rec, 48)? as usize;
    let cb_bmi = read_u32(rec, 52)? as usize;
    let off_bits = read_u32(rec, 56)? as usize;
    let cb_bits = read_u32(rec, 60)? as usize;

    let Some(bmi) = rec.get(off_bmi..off_bmi.saturating_add(cb_bmi)) else {
        return Ok(());
    };
    let Some(bits) = rec.get(off_bits..off_bits.saturating_add(cb_bits)) else {
        return Ok(());
    };
    let Some(decoded) = decode_dib_split(bmi, bits) else {
        unsupported.record(80, "EMR_SETDIBITSTODEVICE", "지원하지 않거나 손상된 DIB 비트맵이다");
        return Ok(());
    };
    account_pixels(total_pixel_bytes, decoded.rgba.len())?;

    let Some((pixels, uv)) = decoded.crop_to_pixels(x_src, y_src, cx_src, cy_src, true, false, false) else {
        return Ok(());
    };
    let xf = logical_to_hwp(dc, canvas);
    let area = rect_from_corners(
        xf.apply(Point { x: x_dst, y: y_dst }),
        xf.apply(Point {
            x: x_dst + cx_src as f64,
            y: y_dst + cy_src as f64,
        }),
    );
    push_gdi_item(
        gdi_emitter,
        emfplus,
        &dc.clip,
        Item::Picture(Picture {
            area: sub_rect(area, uv),
            pixels,
        }),
    )
}

fn select_stock_object(dc: &mut EmfDc, idx: u32) {
    match idx {
        0 => {
            dc.brush = EmfBrush {
                style: 0,
                color: Color {
                    red: 255,
                    green: 255,
                    blue: 255,
                },
                hatch: 0,
                pattern: None,
            };
        }
        1 => {
            dc.brush = EmfBrush {
                style: 0,
                color: Color {
                    red: 192,
                    green: 192,
                    blue: 192,
                },
                hatch: 0,
                pattern: None,
            };
        }
        2 => {
            dc.brush = EmfBrush {
                style: 0,
                color: Color {
                    red: 128,
                    green: 128,
                    blue: 128,
                },
                hatch: 0,
                pattern: None,
            };
        }
        3 => {
            dc.brush = EmfBrush {
                style: 0,
                color: Color {
                    red: 64,
                    green: 64,
                    blue: 64,
                },
                hatch: 0,
                pattern: None,
            };
        }
        4 => {
            dc.brush = EmfBrush {
                style: 0,
                color: Color::BLACK,
                hatch: 0,
                pattern: None,
            };
        }
        5 => {
            dc.brush = EmfBrush {
                style: 1,
                color: Color::BLACK,
                hatch: 0,
                pattern: None,
            };
        }
        6 => {
            dc.pen = EmfPen {
                style: 0,
                width: 1.0,
                is_geometric: true,
                color: Color {
                    red: 255,
                    green: 255,
                    blue: 255,
                },
                cap: Cap::Round,
                join: Join::Round,
                dash: Vec::new(),
            };
        }
        7 => dc.pen = EmfPen::default(),
        8 => {
            dc.pen = EmfPen {
                style: 5,
                ..EmfPen::default()
            };
        }
        10..=17 => dc.font = EmfFont::default(),
        _ => {}
    }
}

fn put_object(objects: &mut Vec<Option<EmfObject>>, ih: usize, obj: EmfObject) -> Result<(), Error> {
    if ih >= MAX_HANDLES {
        return Err(Error::LimitExceeded("EMF 핸들 번호 상한 초과"));
    }
    if ih >= objects.len() {
        objects.resize(ih + 1, None);
    }
    objects[ih] = Some(obj);
    Ok(())
}

fn read_emf_points(rec: &[u8], count_off: usize, is_16: bool) -> Vec<Point> {
    let Ok(count) = read_u32(rec, count_off) else {
        return Vec::new();
    };
    let n = (count as usize).min(MAX_POINTS_PER_RECORD);
    let step = if is_16 { 4 } else { 8 };
    let mut out = Vec::with_capacity(n.min(1024));
    let start = count_off + 4;
    for i in 0..n {
        let o = start + i * step;
        if o + step > rec.len() {
            break;
        }
        let (x, y) = if is_16 {
            let x = i16::from_le_bytes([rec[o], rec[o + 1]]) as f64;
            let y = i16::from_le_bytes([rec[o + 2], rec[o + 3]]) as f64;
            (x, y)
        } else {
            let x = i32::from_le_bytes([rec[o], rec[o + 1], rec[o + 2], rec[o + 3]]) as f64;
            let y = i32::from_le_bytes([rec[o + 4], rec[o + 5], rec[o + 6], rec[o + 7]]) as f64;
            (x, y)
        };
        out.push(Point { x, y });
    }
    out
}

fn read_emf_polypoly(rec: &[u8], is_16: bool, close: bool, xf: Transform) -> Vec<Segment> {
    let (Ok(num_polys), Ok(_total_pts)) = (read_u32(rec, 24), read_u32(rec, 28)) else {
        return Vec::new();
    };
    let n_polys = (num_polys as usize).min(MAX_POLYS_PER_RECORD);
    let mut counts = Vec::with_capacity(n_polys);
    let mut o = 32usize;
    for _ in 0..n_polys {
        let Ok(c) = read_u32(rec, o) else { break };
        counts.push(c as usize);
        o += 4;
    }
    let step = if is_16 { 4 } else { 8 };
    let mut segs = Vec::new();
    let mut total = 0usize;
    for c in counts {
        let mut first = true;
        for _ in 0..c {
            if total >= MAX_POINTS_PER_RECORD || o + step > rec.len() {
                break;
            }
            let (x, y) = if is_16 {
                let x = i16::from_le_bytes([rec[o], rec[o + 1]]) as f64;
                let y = i16::from_le_bytes([rec[o + 2], rec[o + 3]]) as f64;
                (x, y)
            } else {
                let x = i32::from_le_bytes([rec[o], rec[o + 1], rec[o + 2], rec[o + 3]]) as f64;
                let y = i32::from_le_bytes([rec[o + 4], rec[o + 5], rec[o + 6], rec[o + 7]]) as f64;
                (x, y)
            };
            o += step;
            total += 1;
            let p = xf.apply(Point { x, y });
            if first {
                segs.push(Segment::Move(p));
                first = false;
            } else {
                segs.push(Segment::Line(p));
            }
        }
        if !first && close {
            segs.push(Segment::Close);
        }
    }
    segs
}

fn apply_transform_segs(segs: &[Segment], xf: Transform) -> Vec<Segment> {
    segs.iter()
        .map(|&s| match s {
            Segment::Move(p) => Segment::Move(xf.apply(p)),
            Segment::Line(p) => Segment::Line(xf.apply(p)),
            Segment::Curve(c1, c2, e) => Segment::Curve(xf.apply(c1), xf.apply(c2), xf.apply(e)),
            Segment::Close => Segment::Close,
        })
        .collect()
}

fn read_xform(rec: &[u8], off: usize) -> Option<Transform> {
    Some(Transform {
        a: read_f32(rec, off).ok()? as f64,
        b: read_f32(rec, off + 4).ok()? as f64,
        c: read_f32(rec, off + 8).ok()? as f64,
        d: read_f32(rec, off + 12).ok()? as f64,
        tx: read_f32(rec, off + 16).ok()? as f64,
        ty: read_f32(rec, off + 20).ok()? as f64,
    })
}

fn read_u16(data: &[u8], off: usize) -> Result<u16, Error> {
    let b = data.get(off..off + 2).ok_or(Error::Truncated)?;
    Ok(u16::from_le_bytes([b[0], b[1]]))
}

fn read_u32(data: &[u8], off: usize) -> Result<u32, Error> {
    let b = data.get(off..off + 4).ok_or(Error::Truncated)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_i32(data: &[u8], off: usize) -> Result<i32, Error> {
    let b = data.get(off..off + 4).ok_or(Error::Truncated)?;
    Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_f32(data: &[u8], off: usize) -> Result<f32, Error> {
    let b = data.get(off..off + 4).ok_or(Error::Truncated)?;
    let v = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    if v.is_finite() {
        Ok(v)
    } else {
        Err(Error::InvalidHeader("비유한 부동소수점(NaN/Inf)"))
    }
}

fn emf_record_name(rtype: u32) -> &'static str {
    match rtype {
        1 => "EMR_HEADER",
        2 => "EMR_POLYBEZIER",
        3 => "EMR_POLYGON",
        4 => "EMR_POLYLINE",
        5 => "EMR_POLYBEZIERTO",
        6 => "EMR_POLYLINETO",
        7 => "EMR_POLYPOLYLINE",
        8 => "EMR_POLYPOLYGON",
        9 => "EMR_SETWINDOWEXTEX",
        10 => "EMR_SETWINDOWORGEX",
        11 => "EMR_SETVIEWPORTEXTEX",
        12 => "EMR_SETVIEWPORTORGEX",
        13 => "EMR_SETBRUSHORGEX",
        14 => "EMR_EOF",
        15 => "EMR_SETPIXELV",
        17 => "EMR_SETMAPMODE",
        18 => "EMR_SETBKMODE",
        19 => "EMR_SETPOLYFILLMODE",
        20 => "EMR_SETROP2",
        21 => "EMR_SETSTRETCHBLTMODE",
        22 => "EMR_SETTEXTALIGN",
        24 => "EMR_SETTEXTCOLOR",
        25 => "EMR_SETBKCOLOR",
        27 => "EMR_MOVETOEX",
        29 => "EMR_EXCLUDECLIPRECT",
        30 => "EMR_INTERSECTCLIPRECT",
        31 => "EMR_SCALEVIEWPORTEXTEX",
        32 => "EMR_SCALEWINDOWEXTEX",
        33 => "EMR_SAVEDC",
        34 => "EMR_RESTOREDC",
        35 => "EMR_SETWORLDTRANSFORM",
        36 => "EMR_MODIFYWORLDTRANSFORM",
        37 => "EMR_SELECTOBJECT",
        38 => "EMR_CREATEPEN",
        39 => "EMR_CREATEBRUSHINDIRECT",
        40 => "EMR_DELETEOBJECT",
        42 => "EMR_ELLIPSE",
        43 => "EMR_RECTANGLE",
        44 => "EMR_ROUNDRECT",
        45 => "EMR_ARC",
        46 => "EMR_CHORD",
        47 => "EMR_PIE",
        54 => "EMR_LINETO",
        55 => "EMR_ARCTO",
        57 => "EMR_SETARCDIRECTION",
        58 => "EMR_SETMITERLIMIT",
        59 => "EMR_BEGINPATH",
        60 => "EMR_ENDPATH",
        61 => "EMR_CLOSEFIGURE",
        62 => "EMR_FILLPATH",
        63 => "EMR_STROKEANDFILLPATH",
        64 => "EMR_STROKEPATH",
        67 => "EMR_SELECTCLIPPATH",
        68 => "EMR_ABORTPATH",
        70 => "EMR_COMMENT",
        75 => "EMR_EXTSELECTCLIPRGN",
        76 => "EMR_BITBLT",
        77 => "EMR_STRETCHBLT",
        78 => "EMR_MASKBLT",
        79 => "EMR_PLGBLT",
        80 => "EMR_SETDIBITSTODEVICE",
        81 => "EMR_STRETCHDIBITS",
        82 => "EMR_EXTCREATEFONTINDIRECTW",
        83 => "EMR_EXTTEXTOUTA",
        84 => "EMR_EXTTEXTOUTW",
        85 => "EMR_POLYBEZIER16",
        86 => "EMR_POLYGON16",
        87 => "EMR_POLYLINE16",
        88 => "EMR_POLYBEZIERTO16",
        89 => "EMR_POLYLINETO16",
        90 => "EMR_POLYPOLYLINE16",
        91 => "EMR_POLYPOLYGON16",
        93 => "EMR_CREATEMONOBRUSH",
        94 => "EMR_CREATEDIBPATTERNBRUSHPT",
        95 => "EMR_EXTCREATEPEN",
        98 => "EMR_SETICMMODE",
        108 => "EMR_SMALLTEXTOUT",
        114 => "EMR_ALPHABLEND",
        116 => "EMR_TRANSPARENTBLT",
        118 => "EMR_GRADIENTFILL",
        _ => "EMR_UNKNOWN",
    }
}
