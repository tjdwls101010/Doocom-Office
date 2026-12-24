//! WMF(Windows Metafile, MS-WMF) 파서와 그리기 해석기.

use crate::charset::{decode_cstr, decode_gdi_bytes};
use crate::clip::{ClipEmitter, ClipStack};
use crate::dib::{combine_mask_and_color, combine_mask_and_color_xor, decode_dib, recolor_monochrome_pattern};
use crate::error::{Error, Format, Output, UnsupportedTracker};
use crate::gdi::{
    GdiArcMode, HIMETRIC_TO_HWPUNIT, PX96_TO_HWPUNIT, adjust_text_origin, color_from_colorref, dx_to_advances,
    ellipse_segments, escapement_to_radians, estimate_text_width, gdi_arc_segments, hatch_pattern_tile,
    make_filled_rect, opaque_paint, pen_dash_pattern, rect_from_corners, rects_approx_eq, rotation_around,
    round_rect_segments, sub_rect,
};
use crate::limits::{
    MAX_DC_DEPTH, MAX_HANDLES, MAX_POINTS_PER_RECORD, MAX_POLYS_PER_RECORD, MAX_RECORDS, MAX_TEXT_LEN,
    MAX_TOTAL_PIXEL_BYTES,
};
use doocom_geom::color::Color;
use doocom_geom::drawing::{
    Cap, Drawing, Fill, FillRule, Group, Item, Join, Path, Pattern, Picture, Pixels, Point, Rect, Segment, Stroke, Text,
};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

// WMF 매핑 모드
const MM_TEXT: u16 = 1;
const MM_LOMETRIC: u16 = 2;
const MM_HIMETRIC: u16 = 3;
const MM_LOENGLISH: u16 = 4;
const MM_HIENGLISH: u16 = 5;
const MM_TWIPS: u16 = 6;

// ROP2 (MS-WMF 2.1.1.2)
const R2_BLACK: u16 = 1;
const R2_MASKPEN: u16 = 9;
const R2_NOP: u16 = 11;
const R2_COPYPEN: u16 = 13;
const R2_WHITE: u16 = 16;

// 삼항 ROP
const ROP_SRCCOPY: u32 = 0x00CC_0020;
const ROP_SRCPAINT: u32 = 0x00EE_0086;
const ROP_SRCAND: u32 = 0x0088_00C6;
const ROP_SRCINVERT: u32 = 0x0066_0046;
const ROP_PATCOPY: u32 = 0x00F0_0021;
const ROP_PATINVERT: u32 = 0x005A_0049;
const ROP_BLACKNESS: u32 = 0x0000_0042;
const ROP_WHITENESS: u32 = 0x00FF_0062;
const ROP_NOP: u32 = 0x00AA_0029;

// ETO 플래그
const ETO_OPAQUE: u16 = 0x0002;
const ETO_CLIPPED: u16 = 0x0004;
const ETO_GLYPH_INDEX: u16 = 0x0010;

// TextAlign 플래그
const TA_UPDATECP: u16 = 0x0001;

// WMF 이스케이프 코드
const ESCAPE_MFCOMMENT: u16 = 0x000F;

#[derive(Clone, Debug)]
struct WmfPen {
    style: u16,
    width: i16,
    color: Color,
}

impl Default for WmfPen {
    fn default() -> Self {
        Self {
            style: 0, // PS_SOLID
            width: 1,
            color: Color::BLACK,
        }
    }
}

#[derive(Clone, Debug)]
struct WmfBrush {
    style: u16,
    color: Color,
    hatch: u16,
    pattern_id: usize,
    pattern: Option<Pixels>,
}

impl Default for WmfBrush {
    fn default() -> Self {
        Self {
            style: 0, // BS_SOLID
            color: Color {
                red: 255,
                green: 255,
                blue: 255,
            },
            hatch: 0,
            pattern_id: 0,
            pattern: None,
        }
    }
}

#[derive(Clone, Debug)]
struct WmfFont {
    height: i16,
    escapement: i16,
    weight: i16,
    italic: bool,
    underline: bool,
    strikeout: bool,
    charset: u8,
    face_name: String,
}

impl Default for WmfFont {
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

#[derive(Clone, Debug)]
enum WmfObject {
    Pen(WmfPen),
    Brush(WmfBrush),
    Font(WmfFont),
    Palette,
    Region,
}

#[derive(Clone)]
struct WmfDc {
    map_mode: u16,
    win_org: (f64, f64),
    win_ext: (f64, f64),
    vp_org: (f64, f64),
    vp_ext: (f64, f64),
    has_win_ext: bool,
    has_vp_ext: bool,
    pen: WmfPen,
    brush: WmfBrush,
    font: WmfFont,
    text_color: Color,
    bk_color: Color,
    bk_mode: u16, // 1=TRANSPARENT, 2=OPAQUE
    poly_fill_mode: FillRule,
    text_align: u16,
    rop2: u16,
    cur_pos: (f64, f64),
    clip: ClipStack,
    /// `PATINVERT(C) ... (R2_MASKPEN/DPa) ... PATINVERT(C)` 투명 무늬 구간에서 활성화된 전경색과 사용 여부.
    xor_mask: Option<(Color, bool)>,
}

impl Default for WmfDc {
    fn default() -> Self {
        Self {
            map_mode: MM_TEXT,
            win_org: (0.0, 0.0),
            win_ext: (1.0, 1.0),
            vp_org: (0.0, 0.0),
            vp_ext: (1.0, 1.0),
            has_win_ext: false,
            has_vp_ext: false,
            pen: WmfPen::default(),
            brush: WmfBrush::default(),
            font: WmfFont::default(),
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
            cur_pos: (0.0, 0.0),
            clip: ClipStack::default(),
            xor_mask: None,
        }
    }
}

struct PendingMask {
    func: u16,
    rop: u32,
    area: Rect,
    pixels: Pixels,
    clip: ClipStack,
}

struct WmfCanvas {
    origin_x: f64,
    origin_y: f64,
    scale_x: f64,
    scale_y: f64,
    width: f64,
    height: f64,
    base_vp_ext: (f64, f64),
}

struct ObjectTable {
    slots: Vec<Option<WmfObject>>,
    free: BTreeSet<usize>,
}

impl ObjectTable {
    fn new() -> Self {
        Self {
            slots: Vec::new(),
            free: BTreeSet::new(),
        }
    }

    fn insert(&mut self, obj: WmfObject) -> Result<(), Error> {
        // MS-WMF 1.3.2: 비어 있는 가장 낮은 번호의 슬롯에 O(log n)으로 넣는다.
        if let Some(&idx) = self.free.first() {
            self.free.remove(&idx);
            self.slots[idx] = Some(obj);
            return Ok(());
        }
        if self.slots.len() >= MAX_HANDLES {
            return Err(Error::LimitExceeded("WMF 객체 표 상한 초과"));
        }
        self.slots.push(Some(obj));
        Ok(())
    }

    fn get(&self, idx: usize) -> Option<&WmfObject> {
        self.slots.get(idx).and_then(|s| s.as_ref())
    }

    fn delete(&mut self, idx: usize) {
        if let Some(slot) = self.slots.get_mut(idx)
            && slot.is_some()
        {
            *slot = None;
            self.free.insert(idx);
        }
    }
}

struct PatternCache {
    next_id: usize,
    recolored: HashMap<(usize, Color), Pixels>,
    hatched: HashMap<(u16, Color, Option<Color>), Pixels>,
}

impl PatternCache {
    fn new() -> Self {
        Self {
            next_id: 1,
            recolored: HashMap::new(),
            hatched: HashMap::new(),
        }
    }

    fn alloc_id(&mut self) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn get_recolored(
        &mut self,
        pattern_id: usize,
        tile: &Pixels,
        fg: Color,
        total_pixel_bytes: &mut usize,
    ) -> Result<Pixels, Error> {
        if let Some(cached) = self.recolored.get(&(pattern_id, fg)) {
            return Ok(cached.clone());
        }
        let out = recolor_monochrome_pattern(tile, fg, None);
        account_pixels(total_pixel_bytes, out.data.len())?;
        self.recolored.insert((pattern_id, fg), out.clone());
        Ok(out)
    }

    fn get_hatched(
        &mut self,
        hatch: u16,
        fg: Color,
        bg: Option<Color>,
        total_pixel_bytes: &mut usize,
    ) -> Result<Pixels, Error> {
        if let Some(cached) = self.hatched.get(&(hatch, fg, bg)) {
            return Ok(cached.clone());
        }
        let tile = hatch_pattern_tile(hatch as u32, opaque_paint(fg), bg.map(opaque_paint));
        account_pixels(total_pixel_bytes, tile.data.len())?;
        self.hatched.insert((hatch, fg, bg), tile.clone());
        Ok(tile)
    }
}

fn account_pixels(total: &mut usize, bytes: usize) -> Result<(), Error> {
    *total = total.saturating_add(bytes);
    if *total > MAX_TOTAL_PIXEL_BYTES {
        return Err(Error::LimitExceeded("비트맵·무늬 누적 메모리 상한 초과"));
    }
    Ok(())
}

/// WMF 바이트를 해석해 `Output`으로 돌려준다.
pub(crate) fn parse_wmf(data: &[u8]) -> Result<Output, Error> {
    let mut off = 0usize;
    let aldus = if data.len() >= 22 && data[0..4] == [0xD7, 0xCD, 0xC6, 0x9A] {
        let left = read_i16(data, 6)?;
        let top = read_i16(data, 8)?;
        let right = read_i16(data, 10)?;
        let bottom = read_i16(data, 12)?;
        let inch = read_u16(data, 14)?;
        off = 22;
        Some((left, top, right, bottom, inch))
    } else {
        None
    };

    if off + 18 > data.len() {
        return Err(Error::Truncated);
    }
    let mt_type = read_u16(data, off)?;
    let hdr_size_words = read_u16(data, off + 2)? as usize;
    let version = read_u16(data, off + 4)?;
    if !matches!(mt_type, 1 | 2) || hdr_size_words < 9 || !matches!(version, 0x0100 | 0x0300) {
        return Err(Error::InvalidHeader("WMF 표준 헤더 값이 규격에 어긋난다"));
    }
    let hdr_bytes = hdr_size_words.saturating_mul(2);
    if off + hdr_bytes > data.len() {
        return Err(Error::Truncated);
    }
    let records_start = off + hdr_bytes;

    let canvas = determine_canvas(data, records_start, aldus);
    let canvas_rect = Rect {
        x: 0.0,
        y: 0.0,
        width: canvas.width,
        height: canvas.height,
    };

    let mut dc = WmfDc::default();
    if let Some((l, t, r, b, _)) = aldus {
        dc.win_org = (l as f64, t as f64);
        let raw_w = r as f64 - l as f64;
        let raw_h = b as f64 - t as f64;
        let wx = if raw_w.abs() < 1e-9 { 1.0 } else { raw_w };
        let wy = if raw_h.abs() < 1e-9 { 1.0 } else { raw_h };
        dc.win_ext = (wx, wy);
        dc.vp_ext = (wx.abs(), wy.abs());
        dc.has_win_ext = true;
    } else {
        dc.vp_ext = canvas.base_vp_ext;
    }

    let mut dc_stack: Vec<WmfDc> = Vec::new();
    let mut objects = ObjectTable::new();
    let mut pat_cache = PatternCache::new();
    let mut emitter = ClipEmitter::new(canvas_rect);
    let mut unsupported = UnsupportedTracker::default();
    let mut pending_mask: Option<PendingMask> = None;
    let mut total_pixel_bytes = 0usize;
    let mut next_clip_id = 1u64;

    let mut pos = records_start;
    let mut rec_count = 0usize;

    while pos + 6 <= data.len() {
        rec_count += 1;
        if rec_count > MAX_RECORDS {
            return Err(Error::LimitExceeded("WMF 기록 수 상한 초과"));
        }
        let size_words = read_u32(data, pos)? as usize;
        let func = read_u16(data, pos + 4)?;
        if size_words < 3 {
            unsupported.record(
                func as u32,
                wmf_record_name(func),
                "기록 길이가 규격(3워드) 미만이라 중단했다",
            );
            break;
        }
        let Some(rec_bytes) = size_words.checked_mul(2) else {
            unsupported.record(func as u32, wmf_record_name(func), "기록 길이가 오버플로되어 중단했다");
            break;
        };
        if pos + rec_bytes > data.len() {
            unsupported.record(
                func as u32,
                wmf_record_name(func),
                "파일 끝에서 기록이 중간에 잘려 나머지를 읽지 못했다",
            );
            break;
        }
        let params = &data[pos + 6..pos + rec_bytes];
        pos += rec_bytes;

        if func == 0x0000 {
            break;
        }

        if !matches!(func, 0x0B41 | 0x0940 | 0x0F43 | 0x0107)
            && let Some(mask) = pending_mask.take()
        {
            flush_mask_only(&mut emitter, mask, &mut unsupported)?;
        }

        match func {
            0x001E => {
                // META_SAVEDC
                if dc_stack.len() < MAX_DC_DEPTH {
                    dc_stack.push(dc.clone());
                }
            }
            0x0127 => {
                // META_RESTOREDC (MS-WMF 2.3.5.10: n==0이거나 스택 깊이 초과 시 실패하며 상태 유지)
                let n = read_i16(params, 0).unwrap_or(-1);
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
            0x0103 => {
                // META_SETMAPMODE
                if let Ok(mm) = read_u16(params, 0) {
                    dc.map_mode = mm;
                }
            }
            0x020B => {
                // META_SETWINDOWORG (y, x)
                if let (Ok(y), Ok(x)) = (read_i16(params, 0), read_i16(params, 2)) {
                    dc.win_org = (x as f64, y as f64);
                }
            }
            0x020C => {
                // META_SETWINDOWEXT (y, x)
                if let (Ok(y), Ok(x)) = (read_i16(params, 0), read_i16(params, 2))
                    && x != 0
                    && y != 0
                {
                    dc.win_ext = (x as f64, y as f64);
                    dc.has_win_ext = true;
                    if !dc.has_vp_ext && canvas.base_vp_ext == (1.0, 1.0) {
                        dc.vp_ext = ((x as f64).abs(), (y as f64).abs());
                    }
                }
            }
            0x020D => {
                // META_SETVIEWPORTORG (y, x)
                if let (Ok(y), Ok(x)) = (read_i16(params, 0), read_i16(params, 2)) {
                    dc.vp_org = (x as f64, y as f64);
                }
            }
            0x020E => {
                // META_SETVIEWPORTEXT (y, x)
                if let (Ok(y), Ok(x)) = (read_i16(params, 0), read_i16(params, 2))
                    && x != 0
                    && y != 0
                {
                    dc.vp_ext = (x as f64, y as f64);
                    dc.has_vp_ext = true;
                }
            }
            0x020F => {
                // META_OFFSETWINDOWORG (y, x)
                if let (Ok(dy), Ok(dx)) = (read_i16(params, 0), read_i16(params, 2)) {
                    dc.win_org.0 += dx as f64;
                    dc.win_org.1 += dy as f64;
                }
            }
            0x0211 => {
                // META_OFFSETVIEWPORTORG (y, x)
                if let (Ok(dy), Ok(dx)) = (read_i16(params, 0), read_i16(params, 2)) {
                    dc.vp_org.0 += dx as f64;
                    dc.vp_org.1 += dy as f64;
                }
            }
            0x0410 => {
                // META_SCALEWINDOWEXT (y_denom, y_num, x_denom, x_num)
                if let (Ok(yd), Ok(yn), Ok(xd), Ok(xn)) = (
                    read_i16(params, 0),
                    read_i16(params, 2),
                    read_i16(params, 4),
                    read_i16(params, 6),
                ) && xd != 0
                    && yd != 0
                    && xn != 0
                    && yn != 0
                {
                    dc.win_ext.0 *= xn as f64 / xd as f64;
                    dc.win_ext.1 *= yn as f64 / yd as f64;
                }
            }
            0x0412 => {
                // META_SCALEVIEWPORTEXT (y_denom, y_num, x_denom, x_num)
                if let (Ok(yd), Ok(yn), Ok(xd), Ok(xn)) = (
                    read_i16(params, 0),
                    read_i16(params, 2),
                    read_i16(params, 4),
                    read_i16(params, 6),
                ) && xd != 0
                    && yd != 0
                    && xn != 0
                    && yn != 0
                {
                    dc.vp_ext.0 *= xn as f64 / xd as f64;
                    dc.vp_ext.1 *= yn as f64 / yd as f64;
                }
            }
            0x0102 => {
                if let Ok(m) = read_u16(params, 0) {
                    dc.bk_mode = m;
                }
            }
            0x0201 => {
                if let Ok(cr) = read_u32(params, 0) {
                    dc.bk_color = color_from_colorref(cr);
                }
            }
            0x0209 => {
                if let Ok(cr) = read_u32(params, 0) {
                    dc.text_color = color_from_colorref(cr);
                }
            }
            0x012E => {
                if let Ok(ta) = read_u16(params, 0) {
                    dc.text_align = ta;
                }
            }
            0x0106 => {
                if let Ok(m) = read_u16(params, 0) {
                    dc.poly_fill_mode = if m == 2 { FillRule::NonZero } else { FillRule::EvenOdd };
                }
            }
            0x0104 => {
                if let Ok(r) = read_u16(params, 0) {
                    dc.rop2 = r;
                }
            }
            0x0107 | 0x0105 | 0x0108 | 0x020A | 0x0231 | 0x0035 | 0x0037 | 0x0139 | 0x0234 => {
                if matches!(func, 0x0108 | 0x020A) {
                    unsupported.record(
                        func as u32,
                        wmf_record_name(func),
                        "글자 간격/양쪽 맞춤 힌트는 Drawing에 대응 필드가 없다",
                    );
                }
            }
            0x02FA => {
                // META_CREATEPENINDIRECT
                let style = read_u16(params, 0).unwrap_or(0);
                let width = read_i16(params, 2).unwrap_or(1);
                let color = read_u32(params, 6).map(color_from_colorref).unwrap_or(Color::BLACK);
                objects.insert(WmfObject::Pen(WmfPen { style, width, color }))?;
            }
            0x02FC => {
                // META_CREATEBRUSHINDIRECT
                let style = read_u16(params, 0).unwrap_or(0);
                let color = read_u32(params, 2).map(color_from_colorref).unwrap_or(Color::BLACK);
                let hatch = read_u16(params, 6).unwrap_or(0);
                objects.insert(WmfObject::Brush(WmfBrush {
                    style,
                    color,
                    hatch,
                    pattern_id: 0,
                    pattern: None,
                }))?;
            }
            0x02FB => {
                // META_CREATEFONTINDIRECT
                let height = read_i16(params, 0).unwrap_or(-12);
                let escapement = read_i16(params, 4).unwrap_or(0);
                let weight = read_i16(params, 8).unwrap_or(400);
                let italic = params.get(10).copied().unwrap_or(0) != 0;
                let underline = params.get(11).copied().unwrap_or(0) != 0;
                let strikeout = params.get(12).copied().unwrap_or(0) != 0;
                let charset = params.get(13).copied().unwrap_or(0);
                let face_name = params.get(18..).map(|b| decode_cstr(b, charset)).unwrap_or_default();
                objects.insert(WmfObject::Font(WmfFont {
                    height,
                    escapement,
                    weight,
                    italic,
                    underline,
                    strikeout,
                    charset,
                    face_name,
                }))?;
            }
            0x00F7 => {
                objects.insert(WmfObject::Palette)?;
            }
            0x0142 | 0x01F9 => {
                // META_DIBCREATEPATTERNBRUSH / META_CREATEPATTERNBRUSH
                if let Some(d) = params.get(4..).and_then(decode_dib) {
                    account_pixels(&mut total_pixel_bytes, d.rgba.len())?;
                    let tile = Pixels {
                        width: d.width,
                        height: d.height,
                        data: Arc::from(d.rgba),
                    };
                    let pattern_id = pat_cache.alloc_id();
                    objects.insert(WmfObject::Brush(WmfBrush {
                        style: 5,
                        color: dc.text_color,
                        hatch: 0,
                        pattern_id,
                        pattern: Some(tile),
                    }))?;
                } else {
                    objects.insert(WmfObject::Brush(WmfBrush {
                        style: 0,
                        color: dc.bk_color,
                        hatch: 0,
                        pattern_id: 0,
                        pattern: None,
                    }))?;
                    unsupported.record(func as u32, wmf_record_name(func), "패턴 브러시 DIB를 해석할 수 없다");
                }
            }
            0x06FF => {
                objects.insert(WmfObject::Region)?;
            }
            0x012D => {
                // META_SELECTOBJECT
                if let Ok(idx) = read_u16(params, 0)
                    && let Some(obj) = objects.get(idx as usize)
                {
                    match obj {
                        WmfObject::Pen(p) => dc.pen = p.clone(),
                        WmfObject::Brush(b) => dc.brush = b.clone(),
                        WmfObject::Font(f) => dc.font = f.clone(),
                        WmfObject::Palette => {}
                        WmfObject::Region => {
                            unsupported.record(
                                func as u32,
                                wmf_record_name(func),
                                "영역(Region) 객체 선택 자르기는 지원하지 않는다",
                            );
                        }
                    }
                }
            }
            0x01F0 => {
                if let Ok(idx) = read_u16(params, 0) {
                    objects.delete(idx as usize);
                }
            }
            0x0416 => {
                // META_INTERSECTCLIPRECT (bottom, right, top, left)
                if let (Ok(b), Ok(r), Ok(t), Ok(l)) = (
                    read_i16(params, 0),
                    read_i16(params, 2),
                    read_i16(params, 4),
                    read_i16(params, 6),
                ) {
                    let rect = rect_from_corners(
                        map_point(&dc, &canvas, l as f64, t as f64),
                        map_point(&dc, &canvas, r as f64, b as f64),
                    );
                    dc.clip.push_include_rect(rect, &mut next_clip_id);
                }
            }
            0x012C => {
                // META_SELECTCLIPREGION (핸들 0은 자르기 해제)
                let handle = read_u16(params, 0).unwrap_or(0);
                if handle == 0 {
                    dc.clip.reset(&mut next_clip_id);
                } else {
                    unsupported.record(
                        func as u32,
                        wmf_record_name(func),
                        "임의 영역 객체 자르기는 지원하지 않는다",
                    );
                }
            }
            0x0415 => {
                // META_EXCLUDECLIPRECT (bottom, right, top, left) -> 중첩 EvenOdd Group으로 진짜 차집합
                if let (Ok(b), Ok(r), Ok(t), Ok(l)) = (
                    read_i16(params, 0),
                    read_i16(params, 2),
                    read_i16(params, 4),
                    read_i16(params, 6),
                ) {
                    let rect = rect_from_corners(
                        map_point(&dc, &canvas, l as f64, t as f64),
                        map_point(&dc, &canvas, r as f64, b as f64),
                    );
                    dc.clip.push_exclude_rect(rect, &mut next_clip_id);
                }
            }
            0x0214 => {
                if let (Ok(y), Ok(x)) = (read_i16(params, 0), read_i16(params, 2)) {
                    dc.cur_pos = (x as f64, y as f64);
                }
            }
            0x0213 => {
                // META_LINETO (y, x)
                if let (Ok(y), Ok(x)) = (read_i16(params, 0), read_i16(params, 2)) {
                    let p0 = map_point(&dc, &canvas, dc.cur_pos.0, dc.cur_pos.1);
                    let p1 = map_point(&dc, &canvas, x as f64, y as f64);
                    dc.cur_pos = (x as f64, y as f64);
                    if rop2_allows_draw(&dc, func, &mut unsupported)
                        && let Some(stroke) = current_stroke(&dc, &canvas)
                    {
                        emit_path(
                            &mut emitter,
                            &dc,
                            vec![Segment::Move(p0), Segment::Line(p1)],
                            None,
                            Some(stroke),
                        )?;
                    }
                }
            }
            0x041B => {
                // META_RECTANGLE (bottom, right, top, left)
                if let (Ok(b), Ok(r), Ok(t), Ok(l)) = (
                    read_i16(params, 0),
                    read_i16(params, 2),
                    read_i16(params, 4),
                    read_i16(params, 6),
                ) && rop2_allows_draw(&dc, func, &mut unsupported)
                {
                    let rect = rect_from_corners(
                        map_point(&dc, &canvas, l as f64, t as f64),
                        map_point(&dc, &canvas, r as f64, b as f64),
                    );
                    let fill = current_fill(&mut dc, &canvas, &mut pat_cache, &mut total_pixel_bytes)?;
                    let stroke = current_stroke(&dc, &canvas);
                    emit_path(&mut emitter, &dc, crate::gdi::rect_segments(rect), fill, stroke)?;
                }
            }
            0x0418 => {
                // META_ELLIPSE (bottom, right, top, left)
                if let (Ok(b), Ok(r), Ok(t), Ok(l)) = (
                    read_i16(params, 0),
                    read_i16(params, 2),
                    read_i16(params, 4),
                    read_i16(params, 6),
                ) && rop2_allows_draw(&dc, func, &mut unsupported)
                {
                    let rect = rect_from_corners(
                        map_point(&dc, &canvas, l as f64, t as f64),
                        map_point(&dc, &canvas, r as f64, b as f64),
                    );
                    let fill = current_fill(&mut dc, &canvas, &mut pat_cache, &mut total_pixel_bytes)?;
                    let stroke = current_stroke(&dc, &canvas);
                    emit_path(&mut emitter, &dc, ellipse_segments(rect), fill, stroke)?;
                }
            }
            0x061C => {
                // META_ROUNDRECT (eh, ew, bottom, right, top, left)
                if let (Ok(eh), Ok(ew), Ok(b), Ok(r), Ok(t), Ok(l)) = (
                    read_i16(params, 0),
                    read_i16(params, 2),
                    read_i16(params, 4),
                    read_i16(params, 6),
                    read_i16(params, 8),
                    read_i16(params, 10),
                ) && rop2_allows_draw(&dc, func, &mut unsupported)
                {
                    let rect = rect_from_corners(
                        map_point(&dc, &canvas, l as f64, t as f64),
                        map_point(&dc, &canvas, r as f64, b as f64),
                    );
                    let (sx, sy) = current_scale(&dc, &canvas);
                    let rx = (ew as f64 * sx).abs() * 0.5;
                    let ry = (eh as f64 * sy).abs() * 0.5;
                    let fill = current_fill(&mut dc, &canvas, &mut pat_cache, &mut total_pixel_bytes)?;
                    let stroke = current_stroke(&dc, &canvas);
                    emit_path(&mut emitter, &dc, round_rect_segments(rect, rx, ry), fill, stroke)?;
                }
            }
            0x0817 | 0x081A | 0x0830 => {
                // META_ARC / META_PIE / META_CHORD
                if let (Ok(ye), Ok(xe), Ok(ys), Ok(xs), Ok(b), Ok(r), Ok(t), Ok(l)) = (
                    read_i16(params, 0),
                    read_i16(params, 2),
                    read_i16(params, 4),
                    read_i16(params, 6),
                    read_i16(params, 8),
                    read_i16(params, 10),
                    read_i16(params, 12),
                    read_i16(params, 14),
                ) && rop2_allows_draw(&dc, func, &mut unsupported)
                {
                    let rect = rect_from_corners(
                        map_point(&dc, &canvas, l as f64, t as f64),
                        map_point(&dc, &canvas, r as f64, b as f64),
                    );
                    let ps = map_point(&dc, &canvas, xs as f64, ys as f64);
                    let pe = map_point(&dc, &canvas, xe as f64, ye as f64);
                    let mode = match func {
                        0x0817 => GdiArcMode::Arc,
                        0x081A => GdiArcMode::Pie,
                        _ => GdiArcMode::Chord,
                    };
                    let segs = gdi_arc_segments(rect, ps, pe, true, mode);
                    let fill = if func == 0x0817 {
                        None
                    } else {
                        current_fill(&mut dc, &canvas, &mut pat_cache, &mut total_pixel_bytes)?
                    };
                    let stroke = current_stroke(&dc, &canvas);
                    emit_path(&mut emitter, &dc, segs, fill, stroke)?;
                }
            }
            0x0324 => {
                // META_POLYGON
                if let Ok(count) = read_i16(params, 0)
                    && count >= 2
                    && rop2_allows_draw(&dc, func, &mut unsupported)
                {
                    let n = (count as usize).min(MAX_POINTS_PER_RECORD);
                    let mut segs = Vec::with_capacity(n + 1);
                    for i in 0..n {
                        let o = 2 + i * 4;
                        if o + 4 > params.len() {
                            break;
                        }
                        let x = read_i16(params, o)?;
                        let y = read_i16(params, o + 2)?;
                        let pt = map_point(&dc, &canvas, x as f64, y as f64);
                        if i == 0 {
                            segs.push(Segment::Move(pt));
                        } else {
                            segs.push(Segment::Line(pt));
                        }
                    }
                    if segs.len() >= 2 {
                        segs.push(Segment::Close);
                        let fill = current_fill(&mut dc, &canvas, &mut pat_cache, &mut total_pixel_bytes)?;
                        let stroke = current_stroke(&dc, &canvas);
                        emit_path(&mut emitter, &dc, segs, fill, stroke)?;
                    }
                }
            }
            0x0325 => {
                // META_POLYLINE
                if let Ok(count) = read_i16(params, 0)
                    && count >= 2
                    && rop2_allows_draw(&dc, func, &mut unsupported)
                    && let Some(stroke) = current_stroke(&dc, &canvas)
                {
                    let n = (count as usize).min(MAX_POINTS_PER_RECORD);
                    let mut segs = Vec::with_capacity(n);
                    for i in 0..n {
                        let o = 2 + i * 4;
                        if o + 4 > params.len() {
                            break;
                        }
                        let x = read_i16(params, o)?;
                        let y = read_i16(params, o + 2)?;
                        let pt = map_point(&dc, &canvas, x as f64, y as f64);
                        if i == 0 {
                            segs.push(Segment::Move(pt));
                        } else {
                            segs.push(Segment::Line(pt));
                        }
                    }
                    if segs.len() >= 2 {
                        emit_path(&mut emitter, &dc, segs, None, Some(stroke))?;
                    }
                }
            }
            0x0538 => {
                // META_POLYPOLYGON
                if let Ok(num_polys) = read_u16(params, 0)
                    && num_polys > 0
                    && (num_polys as usize) <= MAX_POLYS_PER_RECORD
                    && rop2_allows_draw(&dc, func, &mut unsupported)
                {
                    let num = num_polys as usize;
                    let mut counts = Vec::with_capacity(num);
                    let mut o = 2usize;
                    for _ in 0..num {
                        if o + 2 > params.len() {
                            break;
                        }
                        counts.push(read_u16(params, o)? as usize);
                        o += 2;
                    }
                    let mut segs = Vec::new();
                    let mut total_pts = 0usize;
                    for cnt in counts {
                        let mut first = true;
                        for _ in 0..cnt {
                            if total_pts >= MAX_POINTS_PER_RECORD || o + 4 > params.len() {
                                break;
                            }
                            let x = read_i16(params, o)?;
                            let y = read_i16(params, o + 2)?;
                            o += 4;
                            total_pts += 1;
                            let pt = map_point(&dc, &canvas, x as f64, y as f64);
                            if first {
                                segs.push(Segment::Move(pt));
                                first = false;
                            } else {
                                segs.push(Segment::Line(pt));
                            }
                        }
                        if !first {
                            segs.push(Segment::Close);
                        }
                    }
                    if !segs.is_empty() {
                        let fill = current_fill(&mut dc, &canvas, &mut pat_cache, &mut total_pixel_bytes)?;
                        let stroke = current_stroke(&dc, &canvas);
                        emit_path(&mut emitter, &dc, segs, fill, stroke)?;
                    }
                }
            }
            0x0A32 => {
                handle_exttextout(
                    params,
                    &mut dc,
                    &canvas,
                    &mut emitter,
                    &mut next_clip_id,
                    &mut unsupported,
                )?;
            }
            0x0521 => {
                handle_textout(params, &mut dc, &canvas, &mut emitter, &mut unsupported)?;
            }
            0x061D => {
                // META_PATBLT (rop: u32, h: i16, w: i16, y: i16, x: i16)
                if let (Ok(rop), Ok(h), Ok(w), Ok(y), Ok(x)) = (
                    read_u32(params, 0),
                    read_i16(params, 4),
                    read_i16(params, 6),
                    read_i16(params, 8),
                    read_i16(params, 10),
                ) {
                    let rect = rect_from_corners(
                        map_point(&dc, &canvas, x as f64, y as f64),
                        map_point(&dc, &canvas, (x as f64) + (w as f64), (y as f64) + (h as f64)),
                    );
                    handle_sourceless_rop(
                        rop,
                        rect,
                        &mut dc,
                        &canvas,
                        &mut emitter,
                        &mut pat_cache,
                        &mut total_pixel_bytes,
                        &mut unsupported,
                        func,
                    )?;
                }
            }
            0x0B41 => {
                handle_dib_stretch_blt(
                    params,
                    &mut dc,
                    &canvas,
                    &mut emitter,
                    &mut pat_cache,
                    &mut pending_mask,
                    &mut total_pixel_bytes,
                    &mut unsupported,
                )?;
            }
            0x0940 => {
                handle_dib_bit_blt(
                    params,
                    &mut dc,
                    &canvas,
                    &mut emitter,
                    &mut pat_cache,
                    &mut pending_mask,
                    &mut total_pixel_bytes,
                    &mut unsupported,
                )?;
            }
            0x0F43 => {
                handle_stretch_dib(
                    params,
                    &dc,
                    &canvas,
                    &mut emitter,
                    &mut pending_mask,
                    &mut total_pixel_bytes,
                    &mut unsupported,
                )?;
            }
            0x0626 => {
                let esc_fn = read_u16(params, 0).unwrap_or(0);
                if esc_fn != ESCAPE_MFCOMMENT {
                    unsupported.record(
                        func as u32,
                        wmf_record_name(func),
                        "프린터·장치 전용 이스케이프 명령이다",
                    );
                }
            }
            _ => {
                unsupported.record(func as u32, wmf_record_name(func), "지원하지 않는 WMF 기록이다");
            }
        }
    }

    if let Some(mask) = pending_mask.take() {
        flush_mask_only(&mut emitter, mask, &mut unsupported)?;
    }
    if dc.xor_mask.is_some() {
        unsupported.record(
            0x0940,
            "META_DIBBITBLT",
            "짝이 없는 단독 PATINVERT는 배경 픽셀과의 XOR이라 표현할 수 없다",
        );
    }

    Ok(Output {
        format: Format::Wmf,
        drawing: Drawing {
            width: canvas.width,
            height: canvas.height,
            items: emitter.finish()?,
        },
        unsupported: unsupported.into_vec(),
    })
}

fn rop2_allows_draw(dc: &WmfDc, func: u16, unsupported: &mut UnsupportedTracker) -> bool {
    match dc.rop2 {
        R2_COPYPEN | R2_BLACK | R2_WHITE => true,
        R2_NOP => false,
        R2_MASKPEN if dc.xor_mask.is_some() => true,
        _ => {
            unsupported.record(
                func as u32,
                wmf_record_name(func),
                "배경 픽셀과 섞는 ROP2 연산은 Drawing에서 표현할 수 없다",
            );
            false
        }
    }
}

fn determine_canvas(data: &[u8], records_start: usize, aldus: Option<(i16, i16, i16, i16, u16)>) -> WmfCanvas {
    if let Some((l, t, r, b, inch)) = aldus {
        let units_per_inch = if inch == 0 { 1440.0 } else { inch as f64 };
        let scale = 7200.0 / units_per_inch;
        let w_log = (r as f64 - l as f64).abs().max(1.0);
        let h_log = (b as f64 - t as f64).abs().max(1.0);
        return WmfCanvas {
            origin_x: 0.0,
            origin_y: 0.0,
            scale_x: scale,
            scale_y: scale,
            width: w_log * scale,
            height: h_log * scale,
            base_vp_ext: (w_log, h_log),
        };
    }

    let mut map_mode = MM_TEXT;
    let mut win_org: Option<(f64, f64)> = None;
    let mut win_ext: Option<(f64, f64)> = None;
    let mut vp_org: Option<(f64, f64)> = None;
    let mut vp_ext: Option<(f64, f64)> = None;

    let mut pos = records_start;
    let mut scanned = 0usize;
    while pos + 6 <= data.len() && scanned < 2000 {
        scanned += 1;
        let Ok(sz) = read_u32(data, pos) else { break };
        let Ok(func) = read_u16(data, pos + 4) else { break };
        if sz < 3 {
            break;
        }
        let rec_bytes = (sz as usize).saturating_mul(2);
        if pos + rec_bytes > data.len() {
            break;
        }
        let params = &data[pos + 6..pos + rec_bytes];
        pos += rec_bytes;
        match func {
            0x0000 => break,
            0x0103 if map_mode == MM_TEXT => {
                if let Ok(m) = read_u16(params, 0) {
                    map_mode = m;
                }
            }
            0x020B if win_org.is_none() => {
                if let (Ok(y), Ok(x)) = (read_i16(params, 0), read_i16(params, 2)) {
                    win_org = Some((x as f64, y as f64));
                }
            }
            0x020C if win_ext.is_none() => {
                if let (Ok(y), Ok(x)) = (read_i16(params, 0), read_i16(params, 2))
                    && x != 0
                    && y != 0
                {
                    win_ext = Some((x as f64, y as f64));
                }
            }
            0x020D if vp_org.is_none() => {
                if let (Ok(y), Ok(x)) = (read_i16(params, 0), read_i16(params, 2)) {
                    vp_org = Some((x as f64, y as f64));
                }
            }
            0x020E if vp_ext.is_none() => {
                if let (Ok(y), Ok(x)) = (read_i16(params, 0), read_i16(params, 2))
                    && x != 0
                    && y != 0
                {
                    vp_ext = Some((x as f64, y as f64));
                }
            }
            _ => {}
        }
        if win_org.is_some() && win_ext.is_some() {
            break;
        }
    }

    let unit_scale = match map_mode {
        MM_LOMETRIC => HIMETRIC_TO_HWPUNIT * 10.0,
        MM_HIMETRIC => HIMETRIC_TO_HWPUNIT,
        MM_LOENGLISH => 72.0,
        MM_HIENGLISH => 7.2,
        MM_TWIPS => 5.0,
        _ => PX96_TO_HWPUNIT,
    };

    let (w_base, h_base) = match (vp_ext, win_ext) {
        (Some((vx, vy)), _) => (vx.abs().max(1.0), vy.abs().max(1.0)),
        (None, Some((wx, wy))) => (wx.abs().max(1.0), wy.abs().max(1.0)),
        (None, None) => (100.0, 100.0),
    };
    let (ox, oy) = vp_org.unwrap_or((0.0, 0.0));
    WmfCanvas {
        origin_x: ox,
        origin_y: oy,
        scale_x: unit_scale,
        scale_y: unit_scale,
        width: w_base * unit_scale,
        height: h_base * unit_scale,
        base_vp_ext: (w_base, h_base),
    }
}

fn current_scale(dc: &WmfDc, canvas: &WmfCanvas) -> (f64, f64) {
    let sx = if dc.has_win_ext && dc.win_ext.0.abs() > 1e-9 {
        (dc.vp_ext.0 / dc.win_ext.0) * canvas.scale_x
    } else {
        canvas.scale_x
    };
    let sy = if dc.has_win_ext && dc.win_ext.1.abs() > 1e-9 {
        let sign = if matches!(
            dc.map_mode,
            MM_LOMETRIC | MM_HIMETRIC | MM_LOENGLISH | MM_HIENGLISH | MM_TWIPS
        ) {
            -1.0
        } else {
            1.0
        };
        sign * (dc.vp_ext.1 / dc.win_ext.1) * canvas.scale_y
    } else if matches!(
        dc.map_mode,
        MM_LOMETRIC | MM_HIMETRIC | MM_LOENGLISH | MM_HIENGLISH | MM_TWIPS
    ) {
        -canvas.scale_y
    } else {
        canvas.scale_y
    };
    (sx, sy)
}

fn map_point(dc: &WmfDc, canvas: &WmfCanvas, lx: f64, ly: f64) -> Point {
    // MS-WMF 2.1.1.16: dx = (lx - win_org.x) * (vp_ext.x / win_ext.x) + vp_org.x
    // win_ext 부호에 따른 반전은 vp_ext / win_ext에서 이미 반영된다(이중 반전 금지).
    let dx = if dc.has_win_ext && dc.win_ext.0.abs() > 1e-9 {
        (lx - dc.win_org.0) * (dc.vp_ext.0 / dc.win_ext.0) + dc.vp_org.0
    } else {
        lx - dc.win_org.0 + dc.vp_org.0
    };
    let dy = if dc.has_win_ext && dc.win_ext.1.abs() > 1e-9 {
        let mut y = (ly - dc.win_org.1) * (dc.vp_ext.1 / dc.win_ext.1) + dc.vp_org.1;
        if matches!(
            dc.map_mode,
            MM_LOMETRIC | MM_HIMETRIC | MM_LOENGLISH | MM_HIENGLISH | MM_TWIPS
        ) {
            y = -y;
        }
        y
    } else {
        let mut y = ly - dc.win_org.1 + dc.vp_org.1;
        if matches!(
            dc.map_mode,
            MM_LOMETRIC | MM_HIMETRIC | MM_LOENGLISH | MM_HIENGLISH | MM_TWIPS
        ) {
            y = -y;
        }
        y
    };
    Point {
        x: (dx - canvas.origin_x) * canvas.scale_x,
        y: (dy - canvas.origin_y) * canvas.scale_y,
    }
}

fn current_fill(
    dc: &mut WmfDc,
    canvas: &WmfCanvas,
    pat_cache: &mut PatternCache,
    total_pixel_bytes: &mut usize,
) -> Result<Option<Fill>, Error> {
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
    let (sx, sy) = current_scale(dc, canvas);
    let ux = sx.abs().max(1.0);
    let uy = sy.abs().max(1.0);
    if let Some((xor_color, ref mut used)) = dc.xor_mask
        && dc.rop2 == R2_MASKPEN
    {
        *used = true;
        if let Some(ref tile) = dc.brush.pattern {
            let recolored = pat_cache.get_recolored(dc.brush.pattern_id, tile, xor_color, total_pixel_bytes)?;
            return Ok(Some(Fill::Pattern(Pattern {
                area: Rect {
                    x: 0.0,
                    y: 0.0,
                    width: recolored.width as f64 * ux,
                    height: recolored.height as f64 * uy,
                },
                tile: recolored,
            })));
        }
        return Ok(Some(Fill::Solid(opaque_paint(xor_color))));
    }
    match dc.brush.style {
        2 => {
            let bg = if dc.bk_mode == 2 { Some(dc.bk_color) } else { None };
            let tile = pat_cache.get_hatched(dc.brush.hatch, dc.brush.color, bg, total_pixel_bytes)?;
            Ok(Some(Fill::Pattern(Pattern {
                area: Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 8.0 * ux,
                    height: 8.0 * uy,
                },
                tile,
            })))
        }
        3 | 5 => {
            if let Some(ref tile) = dc.brush.pattern {
                Ok(Some(Fill::Pattern(Pattern {
                    area: Rect {
                        x: 0.0,
                        y: 0.0,
                        width: tile.width as f64 * ux,
                        height: tile.height as f64 * uy,
                    },
                    tile: tile.clone(),
                })))
            } else {
                Ok(Some(Fill::Solid(opaque_paint(dc.brush.color))))
            }
        }
        _ => Ok(Some(Fill::Solid(opaque_paint(dc.brush.color)))),
    }
}

fn current_stroke(dc: &WmfDc, canvas: &WmfCanvas) -> Option<Stroke> {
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
    let (sx, sy) = current_scale(dc, canvas);
    let scale = (sx.abs() + sy.abs()) * 0.5;
    let width = if dc.pen.width == 0 {
        0.0
    } else {
        (dc.pen.width.unsigned_abs() as f64) * scale
    };
    Some(Stroke {
        paint: opaque_paint(color),
        width,
        cap: Cap::Round,
        join: Join::Round,
        dash: pen_dash_pattern(dc.pen.style as u32, width.max(scale)),
    })
}

fn emit_path(
    emitter: &mut ClipEmitter,
    dc: &WmfDc,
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
    emitter.push(&dc.clip, item)
}

fn handle_exttextout(
    params: &[u8],
    dc: &mut WmfDc,
    canvas: &WmfCanvas,
    emitter: &mut ClipEmitter,
    next_clip_id: &mut u64,
    unsupported: &mut UnsupportedTracker,
) -> Result<(), Error> {
    let (Ok(y), Ok(x), Ok(len_i16), Ok(opts)) = (
        read_i16(params, 0),
        read_i16(params, 2),
        read_i16(params, 4),
        read_u16(params, 6),
    ) else {
        return Ok(());
    };
    let mut o = 8usize;
    let opt_rect = if (opts & (ETO_OPAQUE | ETO_CLIPPED)) != 0 {
        if o + 8 > params.len() {
            unsupported.record(0x0A32, "META_EXTTEXTOUT", "선택 사각형이 잘렸다");
            return Ok(());
        }
        let l = read_i16(params, o).unwrap_or(0);
        let t = read_i16(params, o + 2).unwrap_or(0);
        let r = read_i16(params, o + 4).unwrap_or(0);
        let b = read_i16(params, o + 6).unwrap_or(0);
        o += 8;
        Some(rect_from_corners(
            map_point(dc, canvas, l as f64, t as f64),
            map_point(dc, canvas, r as f64, b as f64),
        ))
    } else {
        None
    };

    if (opts & ETO_OPAQUE) != 0
        && let Some(r) = opt_rect
    {
        let bg = make_filled_rect(r, Fill::Solid(opaque_paint(dc.bk_color)), None);
        emitter.push(&dc.clip, bg)?;
    }

    if len_i16 <= 0 {
        return Ok(());
    }
    if (opts & ETO_GLYPH_INDEX) != 0 {
        unsupported.record(
            0x0A32,
            "META_EXTTEXTOUT",
            "ETO_GLYPH_INDEX 글리프 번호는 글꼴 표 없이 문자로 바꿀 수 없다",
        );
        return Ok(());
    }
    let str_len = (len_i16 as usize).min(MAX_TEXT_LEN);
    if o + str_len > params.len() {
        unsupported.record(
            0x0A32,
            "META_EXTTEXTOUT",
            "문자열 길이가 기록 크기보다 길어 텍스트가 잘렸다",
        );
        return Ok(());
    }
    if dc.font.underline || dc.font.strikeout {
        unsupported.record(
            0x0A32,
            "META_EXTTEXTOUT",
            "밑줄·취소선 속성은 Drawing::Text에 대응 필드가 없다",
        );
    }
    if dc.bk_mode == 2 && (opts & ETO_OPAQUE) == 0 {
        unsupported.record(
            0x0A32,
            "META_EXTTEXTOUT",
            "불투명 글자 배경(BkMode=OPAQUE)은 Drawing::Text에서 직접 표현할 수 없다",
        );
    }

    let raw_str = &params[o..o + str_len];
    let text = decode_gdi_bytes(raw_str, dc.font.charset);
    let padded_len = (str_len + 1) & !1;
    let dx_off = o + padded_len;

    let (sx, sy) = current_scale(dc, canvas);
    let mut dx_scaled = Vec::new();
    let char_count = text.chars().count();
    if dx_off + 2 <= params.len() {
        let mut dpos = dx_off;
        let avail_dx = (params.len() - dx_off) / 2;
        if avail_dx >= str_len && str_len > char_count {
            let mut bi = 0usize;
            for ch in text.chars() {
                let bcount = if ch.is_ascii() { 1 } else { 2 };
                let mut sum = 0.0;
                for _ in 0..bcount {
                    if bi < avail_dx
                        && let Ok(v) = read_i16(params, dpos)
                    {
                        sum += v as f64 * sx.abs();
                        dpos += 2;
                        bi += 1;
                    }
                }
                dx_scaled.push(sum);
            }
        } else {
            for _ in 0..char_count.min(avail_dx) {
                if let Ok(v) = read_i16(params, dpos) {
                    dx_scaled.push(v as f64 * sx.abs());
                    dpos += 2;
                }
            }
        }
    }

    let font_size = font_height_hwpunit(&dc.font, sy.abs());
    let advances = dx_to_advances(&dx_scaled);
    let (lx, ly) = if (dc.text_align & TA_UPDATECP) != 0 {
        dc.cur_pos
    } else {
        (x as f64, y as f64)
    };
    let raw_origin = map_point(dc, canvas, lx, ly);
    let origin = adjust_text_origin(raw_origin, dc.text_align as u32, font_size, &text, &advances);

    if (dc.text_align & TA_UPDATECP) != 0 && sx.abs() > 1e-9 {
        let total_w = estimate_text_width(&text, font_size, &advances);
        dc.cur_pos.0 += total_w / sx.abs();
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
        let rot = rotation_around(raw_origin, escapement_to_radians(dc.font.escapement as i32));
        item = Item::Group(Group {
            transform: rot,
            clip: None,
            items: vec![item],
        });
    }

    if (opts & ETO_CLIPPED) != 0
        && let Some(r) = opt_rect
    {
        emitter.push_with_extra_rect(&dc.clip, r, item, next_clip_id)
    } else {
        emitter.push(&dc.clip, item)
    }
}

fn handle_textout(
    params: &[u8],
    dc: &mut WmfDc,
    canvas: &WmfCanvas,
    emitter: &mut ClipEmitter,
    unsupported: &mut UnsupportedTracker,
) -> Result<(), Error> {
    let Ok(len_i16) = read_i16(params, 0) else {
        return Ok(());
    };
    if len_i16 <= 0 {
        return Ok(());
    }
    let str_len = (len_i16 as usize).min(MAX_TEXT_LEN);
    let padded = (str_len + 1) & !1;
    if 2 + padded + 4 > params.len() {
        unsupported.record(0x0521, "META_TEXTOUT", "문자열이 기록 끝에서 잘렸다");
        return Ok(());
    }
    if dc.font.underline || dc.font.strikeout {
        unsupported.record(
            0x0521,
            "META_TEXTOUT",
            "밑줄·취소선 속성은 Drawing::Text에 대응 필드가 없다",
        );
    }
    if dc.bk_mode == 2 {
        unsupported.record(
            0x0521,
            "META_TEXTOUT",
            "불투명 글자 배경(BkMode=OPAQUE)은 Drawing::Text에서 직접 표현할 수 없다",
        );
    }
    let raw_str = &params[2..2 + str_len];
    let y = read_i16(params, 2 + padded).unwrap_or(0);
    let x = read_i16(params, 2 + padded + 2).unwrap_or(0);
    let text = decode_gdi_bytes(raw_str, dc.font.charset);
    let (sx, sy) = current_scale(dc, canvas);
    let font_size = font_height_hwpunit(&dc.font, sy.abs());
    let (lx, ly) = if (dc.text_align & TA_UPDATECP) != 0 {
        dc.cur_pos
    } else {
        (x as f64, y as f64)
    };
    let raw_origin = map_point(dc, canvas, lx, ly);
    let origin = adjust_text_origin(raw_origin, dc.text_align as u32, font_size, &text, &[]);

    if (dc.text_align & TA_UPDATECP) != 0 && sx.abs() > 1e-9 {
        let total_w = estimate_text_width(&text, font_size, &[]);
        dc.cur_pos.0 += total_w / sx.abs();
    }

    let mut item = Item::Text(Text {
        text,
        origin,
        font: dc.font.face_name.clone(),
        size: font_size,
        bold: dc.font.weight >= 600,
        italic: dc.font.italic,
        paint: opaque_paint(dc.text_color),
        advances: Vec::new(),
    });
    if dc.font.escapement != 0 {
        let rot = rotation_around(raw_origin, escapement_to_radians(dc.font.escapement as i32));
        item = Item::Group(Group {
            transform: rot,
            clip: None,
            items: vec![item],
        });
    }
    emitter.push(&dc.clip, item)
}

fn font_height_hwpunit(font: &WmfFont, sy: f64) -> f64 {
    if font.height == 0 {
        12.0 * 100.0
    } else if font.height < 0 {
        (font.height.unsigned_abs() as f64) * sy
    } else {
        (font.height as f64) * sy * 0.85
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_sourceless_rop(
    rop: u32,
    rect: Rect,
    dc: &mut WmfDc,
    canvas: &WmfCanvas,
    emitter: &mut ClipEmitter,
    pat_cache: &mut PatternCache,
    total_pixel_bytes: &mut usize,
    unsupported: &mut UnsupportedTracker,
    func: u16,
) -> Result<(), Error> {
    match rop {
        ROP_NOP => {}
        ROP_PATCOPY => {
            if let Some(fill) = current_fill(dc, canvas, pat_cache, total_pixel_bytes)? {
                let item = make_filled_rect(rect, fill, None);
                emitter.push(&dc.clip, item)?;
            }
        }
        ROP_BLACKNESS => {
            let item = make_filled_rect(rect, Fill::Solid(opaque_paint(Color::BLACK)), None);
            emitter.push(&dc.clip, item)?;
        }
        ROP_WHITENESS => {
            let white = Color {
                red: 255,
                green: 255,
                blue: 255,
            };
            let item = make_filled_rect(rect, Fill::Solid(opaque_paint(white)), None);
            emitter.push(&dc.clip, item)?;
        }
        ROP_PATINVERT => {
            if let Some((_, used)) = dc.xor_mask.take() {
                if !used {
                    unsupported.record(
                        func as u32,
                        wmf_record_name(func),
                        "마스크 그리기 없는 PATINVERT 쌍은 배경 XOR이라 표현할 수 없다",
                    );
                }
            } else {
                dc.xor_mask = Some((dc.brush.color, false));
            }
        }
        0x00A0_00C9 => {
            if let Some((xor_color, ref mut used)) = dc.xor_mask {
                *used = true;
                let (sx, sy) = current_scale(dc, canvas);
                let ux = sx.abs().max(1.0);
                let uy = sy.abs().max(1.0);
                let fill = if let Some(ref tile) = dc.brush.pattern {
                    let recolored = pat_cache.get_recolored(dc.brush.pattern_id, tile, xor_color, total_pixel_bytes)?;
                    Fill::Pattern(Pattern {
                        area: Rect {
                            x: rect.x,
                            y: rect.y,
                            width: recolored.width as f64 * ux,
                            height: recolored.height as f64 * uy,
                        },
                        tile: recolored,
                    })
                } else {
                    Fill::Solid(opaque_paint(xor_color))
                };
                let item = make_filled_rect(rect, fill, None);
                emitter.push(&dc.clip, item)?;
            } else {
                unsupported.record(
                    func as u32,
                    wmf_record_name(func),
                    "배경 픽셀과의 비트 연산(ROP)은 Drawing에서 표현할 수 없다",
                );
            }
        }
        _ => {
            unsupported.record(func as u32, wmf_record_name(func), "지원하지 않는 삼항 ROP 연산이다");
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn handle_dib_stretch_blt(
    params: &[u8],
    dc: &mut WmfDc,
    canvas: &WmfCanvas,
    emitter: &mut ClipEmitter,
    pat_cache: &mut PatternCache,
    pending_mask: &mut Option<PendingMask>,
    total_pixel_bytes: &mut usize,
    unsupported: &mut UnsupportedTracker,
) -> Result<(), Error> {
    if params.len() < 20 {
        return Ok(());
    }
    let rop = read_u32(params, 0)?;
    if params.len() <= 22 {
        let dst_h = read_i16(params, 14).unwrap_or(0);
        let dst_w = read_i16(params, 16).unwrap_or(0);
        let y_dst = read_i16(params, 18).unwrap_or(0);
        let x_dst = read_i16(params, 20).unwrap_or(0);
        let rect = rect_from_corners(
            map_point(dc, canvas, x_dst as f64, y_dst as f64),
            map_point(
                dc,
                canvas,
                (x_dst as f64) + (dst_w as f64),
                (y_dst as f64) + (dst_h as f64),
            ),
        );
        return handle_sourceless_rop(
            rop,
            rect,
            dc,
            canvas,
            emitter,
            pat_cache,
            total_pixel_bytes,
            unsupported,
            0x0B41,
        );
    }
    let src_h = read_i16(params, 4)?;
    let src_w = read_i16(params, 6)?;
    let y_src = read_i16(params, 8)?;
    let x_src = read_i16(params, 10)?;
    let dst_h = read_i16(params, 12)?;
    let dst_w = read_i16(params, 14)?;
    let y_dst = read_i16(params, 16)?;
    let x_dst = read_i16(params, 18)?;
    let dib_bytes = &params[20..];

    let p0 = map_point(dc, canvas, x_dst as f64, y_dst as f64);
    let p1 = map_point(
        dc,
        canvas,
        (x_dst as f64) + (dst_w as f64),
        (y_dst as f64) + (dst_h as f64),
    );
    let flip_x = p1.x < p0.x;
    let flip_y = p1.y < p0.y;
    let rect = rect_from_corners(p0, p1);
    emit_dib_rop(
        0x0B41,
        rop,
        dib_bytes,
        (x_src as i32, y_src as i32, src_w as i32, src_h as i32),
        false,
        flip_x,
        flip_y,
        rect,
        dc,
        emitter,
        pending_mask,
        total_pixel_bytes,
        unsupported,
    )
}

#[allow(clippy::too_many_arguments)]
fn handle_dib_bit_blt(
    params: &[u8],
    dc: &mut WmfDc,
    canvas: &WmfCanvas,
    emitter: &mut ClipEmitter,
    pat_cache: &mut PatternCache,
    pending_mask: &mut Option<PendingMask>,
    total_pixel_bytes: &mut usize,
    unsupported: &mut UnsupportedTracker,
) -> Result<(), Error> {
    if params.len() < 16 {
        return Ok(());
    }
    let rop = read_u32(params, 0)?;
    if params.len() <= 18 {
        let h = read_i16(params, 10).unwrap_or(0);
        let w = read_i16(params, 12).unwrap_or(0);
        let y_dst = read_i16(params, 14).unwrap_or(0);
        let x_dst = read_i16(params, 16).unwrap_or(0);
        let rect = rect_from_corners(
            map_point(dc, canvas, x_dst as f64, y_dst as f64),
            map_point(dc, canvas, (x_dst as f64) + (w as f64), (y_dst as f64) + (h as f64)),
        );
        return handle_sourceless_rop(
            rop,
            rect,
            dc,
            canvas,
            emitter,
            pat_cache,
            total_pixel_bytes,
            unsupported,
            0x0940,
        );
    }
    let y_src = read_i16(params, 4)?;
    let x_src = read_i16(params, 6)?;
    let h = read_i16(params, 8)?;
    let w = read_i16(params, 10)?;
    let y_dst = read_i16(params, 12)?;
    let x_dst = read_i16(params, 14)?;
    let dib_bytes = &params[16..];

    let p0 = map_point(dc, canvas, x_dst as f64, y_dst as f64);
    let p1 = map_point(dc, canvas, (x_dst as f64) + (w as f64), (y_dst as f64) + (h as f64));
    let flip_x = p1.x < p0.x;
    let flip_y = p1.y < p0.y;
    let rect = rect_from_corners(p0, p1);
    emit_dib_rop(
        0x0940,
        rop,
        dib_bytes,
        (x_src as i32, y_src as i32, w as i32, h as i32),
        false,
        flip_x,
        flip_y,
        rect,
        dc,
        emitter,
        pending_mask,
        total_pixel_bytes,
        unsupported,
    )
}

#[allow(clippy::too_many_arguments)]
fn handle_stretch_dib(
    params: &[u8],
    dc: &WmfDc,
    canvas: &WmfCanvas,
    emitter: &mut ClipEmitter,
    pending_mask: &mut Option<PendingMask>,
    total_pixel_bytes: &mut usize,
    unsupported: &mut UnsupportedTracker,
) -> Result<(), Error> {
    if params.len() < 22 {
        return Ok(());
    }
    let rop = read_u32(params, 0)?;
    let src_h = read_i16(params, 6)?;
    let src_w = read_i16(params, 8)?;
    let y_src = read_i16(params, 10)?;
    let x_src = read_i16(params, 12)?;
    let dst_h = read_i16(params, 14)?;
    let dst_w = read_i16(params, 16)?;
    let y_dst = read_i16(params, 18)?;
    let x_dst = read_i16(params, 20)?;
    let dib_bytes = &params[22..];

    let p0 = map_point(dc, canvas, x_dst as f64, y_dst as f64);
    let p1 = map_point(
        dc,
        canvas,
        (x_dst as f64) + (dst_w as f64),
        (y_dst as f64) + (dst_h as f64),
    );
    let flip_x = p1.x < p0.x;
    let flip_y = p1.y < p0.y;
    let rect = rect_from_corners(p0, p1);
    emit_dib_rop(
        0x0F43,
        rop,
        dib_bytes,
        (x_src as i32, y_src as i32, src_w as i32, src_h as i32),
        true,
        flip_x,
        flip_y,
        rect,
        dc,
        emitter,
        pending_mask,
        total_pixel_bytes,
        unsupported,
    )
}

#[allow(clippy::too_many_arguments)]
fn emit_dib_rop(
    func: u16,
    rop: u32,
    dib_bytes: &[u8],
    src_rect: (i32, i32, i32, i32),
    bottom_up_ysrc: bool,
    flip_x: bool,
    flip_y: bool,
    dst_rect: Rect,
    dc: &WmfDc,
    emitter: &mut ClipEmitter,
    pending_mask: &mut Option<PendingMask>,
    total_pixel_bytes: &mut usize,
    unsupported: &mut UnsupportedTracker,
) -> Result<(), Error> {
    if rop == ROP_NOP {
        return Ok(());
    }
    let Some(decoded) = decode_dib(dib_bytes) else {
        unsupported.record(
            func as u32,
            wmf_record_name(func),
            "지원하지 않거나 손상된 DIB 비트맵이다",
        );
        return Ok(());
    };
    // 자르기 전에 디코딩에 쓴 전체 픽셀 크기를 누적 상한에 반영한다(rle400 등 DoS 방지).
    account_pixels(total_pixel_bytes, decoded.rgba.len())?;

    let Some((pixels, uv)) = decoded.crop_to_pixels(
        src_rect.0,
        src_rect.1,
        src_rect.2,
        src_rect.3,
        bottom_up_ysrc,
        flip_x,
        flip_y,
    ) else {
        return Ok(());
    };
    let eff_dst = sub_rect(dst_rect, uv);

    match rop {
        ROP_SRCCOPY => {
            if let Some(mask) = pending_mask.take() {
                flush_mask_only(emitter, mask, unsupported)?;
            }
            emitter.push(&dc.clip, Item::Picture(Picture { area: eff_dst, pixels }))
        }
        ROP_SRCAND => {
            if let Some(mask) = pending_mask.take() {
                if mask.rop == ROP_SRCPAINT && rects_approx_eq(mask.area, eff_dst) {
                    let merged = combine_mask_and_color(&mask.pixels, &pixels, false);
                    return emitter.push(
                        &dc.clip,
                        Item::Picture(Picture {
                            area: eff_dst,
                            pixels: merged,
                        }),
                    );
                }
                flush_mask_only(emitter, mask, unsupported)?;
            }
            *pending_mask = Some(PendingMask {
                func,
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
                    return emitter.push(
                        &dc.clip,
                        Item::Picture(Picture {
                            area: eff_dst,
                            pixels: merged,
                        }),
                    );
                }
                flush_mask_only(emitter, mask, unsupported)?;
            }
            *pending_mask = Some(PendingMask {
                func,
                rop: ROP_SRCPAINT,
                area: eff_dst,
                pixels,
                clip: dc.clip.clone(),
            });
            Ok(())
        }
        ROP_SRCINVERT => {
            // 표준 Windows 아이콘 그리기: 같은 자리의 SRCAND 마스크 뒤 SRCINVERT 색
            if let Some(mask) = pending_mask.take() {
                if mask.rop == ROP_SRCAND && rects_approx_eq(mask.area, eff_dst) {
                    let (merged, had_xor) = combine_mask_and_color_xor(&mask.pixels, &pixels);
                    if had_xor {
                        unsupported.record(
                            func as u32,
                            wmf_record_name(func),
                            "마스크 흰 영역의 배경 XOR 픽셀은 투명으로 근사했다",
                        );
                    }
                    return emitter.push(
                        &dc.clip,
                        Item::Picture(Picture {
                            area: eff_dst,
                            pixels: merged,
                        }),
                    );
                }
                flush_mask_only(emitter, mask, unsupported)?;
            }
            unsupported.record(
                func as u32,
                wmf_record_name(func),
                "XOR 비트맵 연산(SRCINVERT)은 Drawing에서 표현할 수 없다",
            );
            Ok(())
        }
        _ => {
            unsupported.record(func as u32, wmf_record_name(func), "지원하지 않는 비트맵 ROP 연산이다");
            Ok(())
        }
    }
}

fn flush_mask_only(
    emitter: &mut ClipEmitter,
    mask: PendingMask,
    unsupported: &mut UnsupportedTracker,
) -> Result<(), Error> {
    // 짝이 없는 단독 SRCAND/SRCPAINT: 순수 흰색(SRCAND) 또는 순수 검정(SRCPAINT)만 투명 처리해
    // 노랑·하늘색 같은 밝은 색이 사라지지 않게 하고, 근사했음을 unsupported에 남긴다.
    let mut out = mask.pixels.data.to_vec();
    for px in out.as_chunks_mut::<4>().0 {
        if (mask.rop == ROP_SRCAND && px[0] == 255 && px[1] == 255 && px[2] == 255)
            || (mask.rop == ROP_SRCPAINT && px[0] == 0 && px[1] == 0 && px[2] == 0)
        {
            px[3] = 0;
        }
    }
    unsupported.record(
        mask.func as u32,
        wmf_record_name(mask.func),
        "짝 없는 단독 SRCAND/SRCPAINT는 배경과의 비트 합성 대신 투명 근사로 그렸다",
    );
    emitter.push(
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

fn read_u16(data: &[u8], off: usize) -> Result<u16, Error> {
    let b = data.get(off..off + 2).ok_or(Error::Truncated)?;
    Ok(u16::from_le_bytes([b[0], b[1]]))
}

fn read_i16(data: &[u8], off: usize) -> Result<i16, Error> {
    let b = data.get(off..off + 2).ok_or(Error::Truncated)?;
    Ok(i16::from_le_bytes([b[0], b[1]]))
}

fn read_u32(data: &[u8], off: usize) -> Result<u32, Error> {
    let b = data.get(off..off + 4).ok_or(Error::Truncated)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn wmf_record_name(func: u16) -> &'static str {
    match func {
        0x0000 => "META_EOF",
        0x001E => "META_SAVEDC",
        0x0035 => "META_REALIZEPALETTE",
        0x0037 => "META_SETPALENTRIES",
        0x00F7 => "META_CREATEPALETTE",
        0x0102 => "META_SETBKMODE",
        0x0103 => "META_SETMAPMODE",
        0x0104 => "META_SETROP2",
        0x0105 => "META_SETRELABS",
        0x0106 => "META_SETPOLYFILLMODE",
        0x0107 => "META_SETSTRETCHBLTMODE",
        0x0108 => "META_SETTEXTCHAREXTRA",
        0x0127 => "META_RESTOREDC",
        0x012A => "META_INVERTREGION",
        0x012B => "META_PAINTREGION",
        0x012C => "META_SELECTCLIPREGION",
        0x012D => "META_SELECTOBJECT",
        0x012E => "META_SETTEXTALIGN",
        0x0139 => "META_RESIZEPALETTE",
        0x0142 => "META_DIBCREATEPATTERNBRUSH",
        0x0149 => "META_SETLAYOUT",
        0x01F0 => "META_DELETEOBJECT",
        0x01F9 => "META_CREATEPATTERNBRUSH",
        0x0201 => "META_SETBKCOLOR",
        0x0209 => "META_SETTEXTCOLOR",
        0x020A => "META_SETTEXTJUSTIFICATION",
        0x020B => "META_SETWINDOWORG",
        0x020C => "META_SETWINDOWEXT",
        0x020D => "META_SETVIEWPORTORG",
        0x020E => "META_SETVIEWPORTEXT",
        0x020F => "META_OFFSETWINDOWORG",
        0x0211 => "META_OFFSETVIEWPORTORG",
        0x0213 => "META_LINETO",
        0x0214 => "META_MOVETO",
        0x0220 => "META_OFFSETCLIPRGN",
        0x0228 => "META_FILLREGION",
        0x0231 => "META_SETMAPPERFLAGS",
        0x0234 => "META_SELECTPALETTE",
        0x02FA => "META_CREATEPENINDIRECT",
        0x02FB => "META_CREATEFONTINDIRECT",
        0x02FC => "META_CREATEBRUSHINDIRECT",
        0x0324 => "META_POLYGON",
        0x0325 => "META_POLYLINE",
        0x0410 => "META_SCALEWINDOWEXT",
        0x0412 => "META_SCALEVIEWPORTEXT",
        0x0415 => "META_EXCLUDECLIPRECT",
        0x0416 => "META_INTERSECTCLIPRECT",
        0x0418 => "META_ELLIPSE",
        0x0419 => "META_FLOODFILL",
        0x041B => "META_RECTANGLE",
        0x041F => "META_SETPIXEL",
        0x0429 => "META_FRAMEREGION",
        0x0436 => "META_ANIMATEPALETTE",
        0x0521 => "META_TEXTOUT",
        0x0538 => "META_POLYPOLYGON",
        0x0548 => "META_EXTFLOODFILL",
        0x061C => "META_ROUNDRECT",
        0x061D => "META_PATBLT",
        0x0626 => "META_ESCAPE",
        0x06FF => "META_CREATEREGION",
        0x0817 => "META_ARC",
        0x081A => "META_PIE",
        0x0830 => "META_CHORD",
        0x0922 => "META_BITBLT",
        0x0940 => "META_DIBBITBLT",
        0x0A32 => "META_EXTTEXTOUT",
        0x0B23 => "META_STRETCHBLT",
        0x0B41 => "META_DIBSTRETCHBLT",
        0x0D33 => "META_SETDIBTODEV",
        0x0F43 => "META_STRETCHDIB",
        _ => "META_UNKNOWN",
    }
}
