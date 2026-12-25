//! Windows DIB(Device-Independent Bitmap) 해석기.
//!
//! `BITMAPCOREHEADER`(12B), `BITMAPINFOHEADER`(40B), V4/V5 헤더와 1·4·8·16·24·32비트 깊이, `BI_RGB`·`BI_RLE8`·`BI_RLE4`·`BI_BITFIELDS` 압축을 RGBA8 `Pixels`로 풀어낸다.

use crate::limits::{MAX_IMAGE_DIM, MAX_IMAGE_PIXELS};
use doocom_geom::color::Color;
use doocom_geom::drawing::Pixels;
use std::sync::Arc;

const BI_RGB: u32 = 0;
const BI_RLE8: u32 = 1;
const BI_RLE4: u32 = 2;
const BI_BITFIELDS: u32 = 3;

/// 해석된 DIB 픽셀 데이터.
pub(crate) struct DecodedDib {
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// 원본 DIB가 위에서 아래로 저장되었는지(`biHeight < 0`).
    pub(crate) top_down: bool,
    /// 행 우선 RGBA8 (미리 곱하지 않은 알파).
    pub(crate) rgba: Vec<u8>,
}

impl DecodedDib {
    /// 원본 영역 `(sx, sy, sw, sh)`를 잘라 `Pixels`와 목적지 사각형 비율 `(u0, v0, u1, v1)`로 돌려준다.
    ///
    /// - `bottom_up_ysrc`가 참(`META_STRETCHDIB`, `EMR_STRETCHDIBITS` 등)이고 DIB가 bottom-up(`!top_down`)이면
    ///   `sy`는 DIB 왼쪽 아래 기준이다(MS-WMF 2.3.1.6, MS-EMF 2.3.1.7).
    /// - `sw`/`sh`가 음수이거나 `flip_x`/`flip_y`가 참이면 결과 픽셀을 좌우·상하 반전한다.
    /// - 원본 영역이 비트맵 밖으로 완전히 벗어나면 `None`을 돌려준다.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn crop_to_pixels(
        &self,
        sx: i32,
        sy: i32,
        sw: i32,
        sh: i32,
        bottom_up_ysrc: bool,
        flip_x: bool,
        flip_y: bool,
    ) -> Option<(Pixels, (f64, f64, f64, f64))> {
        let w = self.width as i32;
        let h = self.height as i32;
        if w <= 0 || h <= 0 || sw == 0 || sh == 0 {
            return None;
        }
        let eff_flip_x = flip_x ^ (sw < 0);
        let eff_flip_y = flip_y ^ (sh < 0);

        let rx0 = sx.min(sx.saturating_add(sw));
        let rx1 = sx.max(sx.saturating_add(sw));
        let (ry0, ry1) = if bottom_up_ysrc && !self.top_down {
            // bottom-up DIB에서 sy는 아래에서 위로 잰다: top_y = h - (sy + sh)
            let b0 = sy.min(sy.saturating_add(sh));
            let b1 = sy.max(sy.saturating_add(sh));
            (h.saturating_sub(b1), h.saturating_sub(b0))
        } else {
            (sy.min(sy.saturating_add(sh)), sy.max(sy.saturating_add(sh)))
        };

        let x0 = rx0.clamp(0, w);
        let y0 = ry0.clamp(0, h);
        let x1 = rx1.clamp(0, w);
        let y1 = ry1.clamp(0, h);
        let cw = (x1 - x0).max(0) as u32;
        let ch = (y1 - y0).max(0) as u32;
        if cw == 0 || ch == 0 {
            return None;
        }

        // 깨진 파일의 끝 값에서 뺄셈이 넘치지 않게 더 넓은 수로 뺀다.
        let apart = |to: i32, from: i32| (i64::from(to) - i64::from(from)) as f64;
        let req_w = apart(rx1, rx0);
        let req_h = apart(ry1, ry0);
        let mut u0 = apart(x0, rx0) / req_w;
        let mut u1 = apart(x1, rx0) / req_w;
        let mut v0 = apart(y0, ry0) / req_h;
        let mut v1 = apart(y1, ry0) / req_h;
        if eff_flip_x {
            let (nu0, nu1) = (1.0 - u1, 1.0 - u0);
            u0 = nu0;
            u1 = nu1;
        }
        if eff_flip_y {
            let (nv0, nv1) = (1.0 - v1, 1.0 - v0);
            v0 = nv0;
            v1 = nv1;
        }

        if x0 == 0 && y0 == 0 && cw == self.width && ch == self.height && !eff_flip_x && !eff_flip_y {
            return Some((
                Pixels {
                    width: self.width,
                    height: self.height,
                    data: Arc::from(self.rgba.as_slice()),
                },
                (0.0, 0.0, 1.0, 1.0),
            ));
        }

        let mut out = Vec::with_capacity((cw as usize) * (ch as usize) * 4);
        let stride = (self.width as usize) * 4;
        for dy in 0..(ch as usize) {
            let src_row = if eff_flip_y {
                (y1 as usize) - 1 - dy
            } else {
                (y0 as usize) + dy
            };
            let row_base = src_row * stride;
            if !eff_flip_x {
                let start = row_base + (x0 as usize) * 4;
                let end = start + (cw as usize) * 4;
                out.extend_from_slice(&self.rgba[start..end]);
            } else {
                for dx in 0..(cw as usize) {
                    let src_col = (x1 as usize) - 1 - dx;
                    let o = row_base + src_col * 4;
                    out.extend_from_slice(&self.rgba[o..o + 4]);
                }
            }
        }
        Some((
            Pixels {
                width: cw,
                height: ch,
                data: Arc::from(out),
            },
            (u0, v0, u1, v1),
        ))
    }
}

/// 헤더와 픽셀 데이터가 연속으로 붙어 있는 DIB(WMF 등)를 해석한다.
pub(crate) fn decode_dib(data: &[u8]) -> Option<DecodedDib> {
    let mut info = parse_dib_header(data)?;
    // 일부 WMF의 1비트 마스크 DIB는 팔레트(8바이트)를 생략하고 헤더(40바이트) 바로 뒤에 픽셀을 둔다.
    // 팔레트를 건너뛰면 픽셀 데이터가 모자라고, 헤더 직후부터 읽으면 정확히 행 크기가 맞을 때 팔레트 없음으로 처리한다.
    let mut omit_palette = false;
    if !info.is_core && info.compression == BI_RGB && info.bpp <= 8 && info.colors_used > 0 {
        let row_stride = (info.width as usize)
            .checked_mul(info.bpp as usize)?
            .div_ceil(32)
            .checked_mul(4)?;
        let expected_bits = row_stride.checked_mul(info.height as usize)?;
        if data.len() < info.pixel_offset.saturating_add(expected_bits)
            && data.len() >= info.header_size.saturating_add(expected_bits)
        {
            info.pixel_offset = info.header_size;
            info.colors_used = 0;
            omit_palette = true;
        }
    }
    let pixel_data = data.get(info.pixel_offset..)?;
    if omit_palette {
        decode_dib_with_info(&info, &[], pixel_data)
    } else {
        decode_dib_split(data, pixel_data)
    }
}

/// 헤더(BMI)와 픽셀 비트가 따로 떨어져 있는 DIB(EMF `EMR_STRETCHDIBITS` 등)를 해석한다.
pub(crate) fn decode_dib_split(bmi: &[u8], bits: &[u8]) -> Option<DecodedDib> {
    let info = parse_dib_header(bmi)?;
    decode_dib_with_info(&info, bmi, bits)
}

fn decode_dib_with_info(info: &DibInfo, bmi: &[u8], bits: &[u8]) -> Option<DecodedDib> {
    if info.width == 0 || info.height == 0 || info.width > MAX_IMAGE_DIM || info.height > MAX_IMAGE_DIM {
        return None;
    }
    let total_pixels = (info.width as usize).checked_mul(info.height as usize)?;
    if total_pixels > MAX_IMAGE_PIXELS {
        return None;
    }
    let palette = if bmi.is_empty() {
        Vec::new()
    } else {
        read_palette(bmi, info)
    };
    let mut rgba = vec![0u8; total_pixels * 4];

    match info.compression {
        BI_RGB => decode_rgb(info, &palette, bits, &mut rgba)?,
        BI_BITFIELDS => decode_bitfields(info, bmi, bits, &mut rgba)?,
        BI_RLE8 => decode_rle8(info, &palette, bits, &mut rgba)?,
        BI_RLE4 => decode_rle4(info, &palette, bits, &mut rgba)?,
        _ => return None,
    }

    Some(DecodedDib {
        width: info.width,
        height: info.height,
        top_down: info.top_down,
        rgba,
    })
}

/// 표준 Windows 아이콘 쌍(`SRCAND` 1비트 마스크 → `SRCINVERT` XOR 색)을 합친다.
///
/// 마스크가 흰색(1)인 곳에 색이 모두 검정(0)이면 배경 XOR 없이 정확한 투명 합성이 된다.
/// 두 번째 반환값은 마스크 흰색 위치에 0이 아닌 색이 있어 배경 XOR 근사가 필요했는지 여부다.
pub(crate) fn combine_mask_and_color_xor(mask: &Pixels, color: &Pixels) -> (Pixels, bool) {
    let w = color.width;
    let h = color.height;
    let mut out = color.data.to_vec();
    let mut had_nonblack_on_white = false;
    if mask.width == 0 || mask.height == 0 || w == 0 || h == 0 {
        return (color.clone(), false);
    }
    for y in 0..h {
        let my = ((y as u64) * (mask.height as u64) / (h as u64)) as usize;
        for x in 0..w {
            let mx = ((x as u64) * (mask.width as u64) / (w as u64)) as usize;
            let mi = (my * (mask.width as usize) + mx) * 4;
            let ci = ((y as usize) * (w as usize) + (x as usize)) * 4;
            if mi + 2 < mask.data.len() && ci + 3 < out.len() {
                let lum = mask.data[mi] as u16 + mask.data[mi + 1] as u16 + mask.data[mi + 2] as u16;
                if lum > 384 {
                    if out[ci] != 0 || out[ci + 1] != 0 || out[ci + 2] != 0 {
                        had_nonblack_on_white = true;
                    }
                    out[ci + 3] = 0;
                } else {
                    out[ci + 3] = 255;
                }
            }
        }
    }
    (
        Pixels {
            width: w,
            height: h,
            data: Arc::from(out),
        },
        had_nonblack_on_white,
    )
}

/// 1비트/흑백 무늬 타일의 어두운 점(마스크 0)을 `fg` 색으로, 밝은 점(마스크 1)을 `bg` 또는 투명으로 바꾼다.
pub(crate) fn recolor_monochrome_pattern(tile: &Pixels, fg: Color, bg: Option<Color>) -> Pixels {
    let mut out = vec![0u8; tile.data.len()];
    for (src, dst) in tile
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .zip(out.as_chunks_mut::<4>().0.iter_mut())
    {
        let lum = src[0] as u16 + src[1] as u16 + src[2] as u16;
        if lum <= 384 {
            *dst = [fg.red, fg.green, fg.blue, 255];
        } else if let Some(b) = bg {
            *dst = [b.red, b.green, b.blue, 255];
        } else {
            *dst = [0, 0, 0, 0];
        }
    }
    Pixels {
        width: tile.width,
        height: tile.height,
        data: Arc::from(out),
    }
}

/// GDI 투명 비트맵 쌍(`SRCAND`+`SRCPAINT` 또는 `SRCPAINT`+`SRCAND`)을 알파 채널이 있는 하나의 RGBA 이미지로 합친다.
///
/// `white_is_transparent`가 참이면(`SRCAND` 마스크→`SRCPAINT` 컬러) 마스크의 흰색이 투명,
/// 거짓이면(`SRCPAINT` 마스크→`SRCAND` 컬러) 마스크의 검은색이 투명이다.
pub(crate) fn combine_mask_and_color(mask: &Pixels, color: &Pixels, white_is_transparent: bool) -> Pixels {
    let w = color.width;
    let h = color.height;
    let mut out = color.data.to_vec();
    if mask.width == 0 || mask.height == 0 || w == 0 || h == 0 {
        return color.clone();
    }
    for y in 0..h {
        let my = ((y as u64) * (mask.height as u64) / (h as u64)) as usize;
        for x in 0..w {
            let mx = ((x as u64) * (mask.width as u64) / (w as u64)) as usize;
            let mi = (my * (mask.width as usize) + mx) * 4;
            let ci = ((y as usize) * (w as usize) + (x as usize)) * 4;
            if mi + 2 < mask.data.len() && ci + 3 < out.len() {
                let lum = mask.data[mi] as u16 + mask.data[mi + 1] as u16 + mask.data[mi + 2] as u16;
                let is_white = lum > 384;
                let transparent = if white_is_transparent { is_white } else { !is_white };
                out[ci + 3] = if transparent { 0 } else { 255 };
            }
        }
    }
    Pixels {
        width: w,
        height: h,
        data: Arc::from(out),
    }
}

struct DibInfo {
    header_size: usize,
    width: u32,
    height: u32,
    top_down: bool,
    bpp: u16,
    compression: u32,
    colors_used: usize,
    is_core: bool,
    pixel_offset: usize,
}

fn parse_dib_header(data: &[u8]) -> Option<DibInfo> {
    if data.len() < 12 {
        return None;
    }
    let header_size = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
    if header_size == 12 {
        // BITMAPCOREHEADER
        let width = u16::from_le_bytes([data[4], data[5]]) as u32;
        let height = u16::from_le_bytes([data[6], data[7]]) as u32;
        let bpp = u16::from_le_bytes([data[10], data[11]]);
        let colors_used = if bpp <= 8 { 1usize << bpp } else { 0 };
        let pixel_offset = 12 + colors_used * 3;
        return Some(DibInfo {
            header_size: 12,
            width,
            height,
            top_down: false,
            bpp,
            compression: BI_RGB,
            colors_used,
            is_core: true,
            pixel_offset,
        });
    }
    if header_size < 40 || data.len() < 40 {
        return None;
    }
    let raw_w = i32::from_le_bytes([data[4], data[5], data[6], data[7]]);
    let raw_h = i32::from_le_bytes([data[8], data[9], data[10], data[11]]);
    if raw_w <= 0 || raw_h == 0 || raw_h == i32::MIN {
        return None;
    }
    let width = raw_w as u32;
    let top_down = raw_h < 0;
    let height = raw_h.unsigned_abs();
    let bpp = u16::from_le_bytes([data[14], data[15]]);
    let compression = u32::from_le_bytes([data[16], data[17], data[18], data[19]]);
    let clr_used = u32::from_le_bytes([data[32], data[33], data[34], data[35]]) as usize;
    let colors_used = if clr_used > 0 {
        clr_used.min(256)
    } else if bpp <= 8 {
        1usize << bpp
    } else {
        0
    };
    let mask_extra = if header_size == 40 && compression == BI_BITFIELDS {
        12
    } else {
        0
    };
    let pixel_offset = header_size
        .checked_add(mask_extra)?
        .checked_add(colors_used.checked_mul(4)?)?;
    Some(DibInfo {
        header_size,
        width,
        height,
        top_down,
        bpp,
        compression,
        colors_used,
        is_core: false,
        pixel_offset,
    })
}

fn read_palette(bmi: &[u8], info: &DibInfo) -> Vec<[u8; 4]> {
    if info.colors_used == 0 {
        return Vec::new();
    }
    let entry_size = if info.is_core { 3 } else { 4 };
    let mut pal = Vec::with_capacity(info.colors_used);
    let mut off = info.header_size;
    for _ in 0..info.colors_used {
        if off + entry_size <= bmi.len() {
            let b = bmi[off];
            let g = bmi[off + 1];
            let r = bmi[off + 2];
            pal.push([r, g, b, 255]);
        } else {
            pal.push([0, 0, 0, 255]);
        }
        off += entry_size;
    }
    // 1비트 흑백 마스크 DIB에서 두 팔레트 항목이 모두 0으로 채워진 경우(GDI 기본 흑백 마스크)
    // 인덱스 0은 검정, 인덱스 1은 흰색으로 해석한다.
    if info.bpp == 1 && pal.len() >= 2 && pal[0] == pal[1] {
        pal[0] = [0, 0, 0, 255];
        pal[1] = [255, 255, 255, 255];
    }
    pal
}

fn decode_rgb(info: &DibInfo, palette: &[[u8; 4]], bits: &[u8], rgba: &mut [u8]) -> Option<()> {
    let w = info.width as usize;
    let h = info.height as usize;
    let bpp = info.bpp as usize;
    if !matches!(bpp, 1 | 4 | 8 | 16 | 24 | 32) {
        return None;
    }
    let row_bits = w.checked_mul(bpp)?;
    let row_stride = row_bits.div_ceil(32).checked_mul(4)?;

    // MS-WMF/Win32 규격: 32bpp BI_RGB의 네 번째 바이트는 미사용(예약)이므로 항상 불투명(255)이다.
    for src_y in 0..h {
        let dst_y = if info.top_down { src_y } else { h - 1 - src_y };
        let row_off = src_y.checked_mul(row_stride)?;
        let Some(row) = bits.get(row_off..) else {
            break;
        };
        let dst_row = dst_y * w * 4;
        match bpp {
            1 => {
                for x in 0..w {
                    let byte = *row.get(x / 8).unwrap_or(&0);
                    let idx = ((byte >> (7 - (x % 8))) & 1) as usize;
                    let c = palette.get(idx).copied().unwrap_or(if idx == 0 {
                        [0, 0, 0, 255]
                    } else {
                        [255, 255, 255, 255]
                    });
                    rgba[dst_row + x * 4..dst_row + x * 4 + 4].copy_from_slice(&c);
                }
            }
            4 => {
                for x in 0..w {
                    let byte = *row.get(x / 2).unwrap_or(&0);
                    let idx = if x % 2 == 0 { byte >> 4 } else { byte & 0x0F } as usize;
                    let c = palette.get(idx).copied().unwrap_or([0, 0, 0, 255]);
                    rgba[dst_row + x * 4..dst_row + x * 4 + 4].copy_from_slice(&c);
                }
            }
            8 => {
                for x in 0..w {
                    let idx = *row.get(x).unwrap_or(&0) as usize;
                    let c = palette.get(idx).copied().unwrap_or([0, 0, 0, 255]);
                    rgba[dst_row + x * 4..dst_row + x * 4 + 4].copy_from_slice(&c);
                }
            }
            16 => {
                for x in 0..w {
                    let o = x * 2;
                    if o + 1 >= row.len() {
                        break;
                    }
                    let v = u16::from_le_bytes([row[o], row[o + 1]]);
                    let r = (((v >> 10) & 0x1F) * 255 / 31) as u8;
                    let g = (((v >> 5) & 0x1F) * 255 / 31) as u8;
                    let b = ((v & 0x1F) * 255 / 31) as u8;
                    rgba[dst_row + x * 4..dst_row + x * 4 + 4].copy_from_slice(&[r, g, b, 255]);
                }
            }
            24 => {
                for x in 0..w {
                    let o = x * 3;
                    if o + 2 >= row.len() {
                        break;
                    }
                    rgba[dst_row + x * 4..dst_row + x * 4 + 4].copy_from_slice(&[row[o + 2], row[o + 1], row[o], 255]);
                }
            }
            32 => {
                for x in 0..w {
                    let o = x * 4;
                    if o + 3 >= row.len() {
                        break;
                    }
                    rgba[dst_row + x * 4..dst_row + x * 4 + 4].copy_from_slice(&[row[o + 2], row[o + 1], row[o], 255]);
                }
            }
            _ => return None,
        }
    }
    Some(())
}

fn decode_bitfields(info: &DibInfo, bmi: &[u8], bits: &[u8], rgba: &mut [u8]) -> Option<()> {
    let mask_off = if info.header_size >= 52 { 40 } else { info.header_size };
    if bmi.len() < mask_off + 12 {
        return None;
    }
    let rm = u32::from_le_bytes([bmi[mask_off], bmi[mask_off + 1], bmi[mask_off + 2], bmi[mask_off + 3]]);
    let gm = u32::from_le_bytes([
        bmi[mask_off + 4],
        bmi[mask_off + 5],
        bmi[mask_off + 6],
        bmi[mask_off + 7],
    ]);
    let bm = u32::from_le_bytes([
        bmi[mask_off + 8],
        bmi[mask_off + 9],
        bmi[mask_off + 10],
        bmi[mask_off + 11],
    ]);
    let am = if info.header_size >= 56 && bmi.len() >= mask_off + 16 {
        u32::from_le_bytes([
            bmi[mask_off + 12],
            bmi[mask_off + 13],
            bmi[mask_off + 14],
            bmi[mask_off + 15],
        ])
    } else {
        0
    };

    let w = info.width as usize;
    let h = info.height as usize;
    let bpp = info.bpp as usize;
    if bpp != 16 && bpp != 32 {
        return None;
    }
    let row_stride = w.checked_mul(bpp)?.div_ceil(32).checked_mul(4)?;

    for src_y in 0..h {
        let dst_y = if info.top_down { src_y } else { h - 1 - src_y };
        let Some(row) = bits.get(src_y * row_stride..) else {
            break;
        };
        let dst_row = dst_y * w * 4;
        for x in 0..w {
            let v = if bpp == 16 {
                let o = x * 2;
                if o + 1 >= row.len() {
                    break;
                }
                u16::from_le_bytes([row[o], row[o + 1]]) as u32
            } else {
                let o = x * 4;
                if o + 3 >= row.len() {
                    break;
                }
                u32::from_le_bytes([row[o], row[o + 1], row[o + 2], row[o + 3]])
            };
            let r = extract_channel(v, rm);
            let g = extract_channel(v, gm);
            let b = extract_channel(v, bm);
            let a = if am != 0 { extract_channel(v, am) } else { 255 };
            rgba[dst_row + x * 4..dst_row + x * 4 + 4].copy_from_slice(&[r, g, b, a]);
        }
    }
    Some(())
}

fn extract_channel(value: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max_val = mask >> shift;
    if max_val == 0 {
        return 0;
    }
    let extracted = (value & mask) >> shift;
    ((extracted as u64 * 255) / (max_val as u64)) as u8
}

fn decode_rle8(info: &DibInfo, palette: &[[u8; 4]], bits: &[u8], rgba: &mut [u8]) -> Option<()> {
    let w = info.width as usize;
    let h = info.height as usize;
    let mut x = 0usize;
    let mut y = 0usize;
    let mut i = 0usize;
    while i + 1 < bits.len() && y < h {
        let count = bits[i] as usize;
        let val = bits[i + 1];
        i += 2;
        if count > 0 {
            let c = palette.get(val as usize).copied().unwrap_or([0, 0, 0, 255]);
            for _ in 0..count {
                if x < w && y < h {
                    let dst_y = if info.top_down { y } else { h - 1 - y };
                    let o = (dst_y * w + x) * 4;
                    rgba[o..o + 4].copy_from_slice(&c);
                }
                x = x.saturating_add(1);
            }
        } else {
            match val {
                0 => {
                    x = 0;
                    y += 1;
                }
                1 => break,
                2 => {
                    if i + 1 >= bits.len() {
                        break;
                    }
                    x = x.saturating_add(bits[i] as usize);
                    y = y.saturating_add(bits[i + 1] as usize);
                    i += 2;
                }
                n => {
                    let n = n as usize;
                    for _ in 0..n {
                        if i >= bits.len() {
                            break;
                        }
                        let idx = bits[i] as usize;
                        i += 1;
                        if x < w && y < h {
                            let c = palette.get(idx).copied().unwrap_or([0, 0, 0, 255]);
                            let dst_y = if info.top_down { y } else { h - 1 - y };
                            let o = (dst_y * w + x) * 4;
                            rgba[o..o + 4].copy_from_slice(&c);
                        }
                        x = x.saturating_add(1);
                    }
                    if n % 2 == 1 {
                        i = i.saturating_add(1);
                    }
                }
            }
        }
    }
    Some(())
}

fn decode_rle4(info: &DibInfo, palette: &[[u8; 4]], bits: &[u8], rgba: &mut [u8]) -> Option<()> {
    let w = info.width as usize;
    let h = info.height as usize;
    let mut x = 0usize;
    let mut y = 0usize;
    let mut i = 0usize;
    while i + 1 < bits.len() && y < h {
        let count = bits[i] as usize;
        let val = bits[i + 1];
        i += 2;
        if count > 0 {
            let c0 = palette.get((val >> 4) as usize).copied().unwrap_or([0, 0, 0, 255]);
            let c1 = palette.get((val & 0x0F) as usize).copied().unwrap_or([0, 0, 0, 255]);
            for k in 0..count {
                if x < w && y < h {
                    let dst_y = if info.top_down { y } else { h - 1 - y };
                    let o = (dst_y * w + x) * 4;
                    rgba[o..o + 4].copy_from_slice(if k % 2 == 0 { &c0 } else { &c1 });
                }
                x = x.saturating_add(1);
            }
        } else {
            match val {
                0 => {
                    x = 0;
                    y += 1;
                }
                1 => break,
                2 => {
                    if i + 1 >= bits.len() {
                        break;
                    }
                    x = x.saturating_add(bits[i] as usize);
                    y = y.saturating_add(bits[i + 1] as usize);
                    i += 2;
                }
                n => {
                    let n = n as usize;
                    let byte_count = n.div_ceil(2);
                    for k in 0..n {
                        let bi = i + k / 2;
                        if bi >= bits.len() {
                            break;
                        }
                        let idx = if k % 2 == 0 {
                            (bits[bi] >> 4) as usize
                        } else {
                            (bits[bi] & 0x0F) as usize
                        };
                        if x < w && y < h {
                            let c = palette.get(idx).copied().unwrap_or([0, 0, 0, 255]);
                            let dst_y = if info.top_down { y } else { h - 1 - y };
                            let o = (dst_y * w + x) * 4;
                            rgba[o..o + 4].copy_from_slice(&c);
                        }
                        x = x.saturating_add(1);
                    }
                    i = i.saturating_add(byte_count);
                    if byte_count % 2 == 1 {
                        i = i.saturating_add(1);
                    }
                }
            }
        }
    }
    Some(())
}
