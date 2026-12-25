//! WMF·EMF·EMF+ 공개 입구 시험.

#![allow(clippy::unwrap_used)]

use doocom_geom::color::Color;
use doocom_geom::drawing::{Fill, FillRule, GradientShape, Item, Point, Segment};
use doocom_metafile::{Error, Format, Output, parse};
use std::path::Path;

fn push_wmf_record(buf: &mut Vec<u8>, func: u16, params: &[u8]) {
    let padded_len = (params.len() + 1) & !1;
    let size_words = (3 + padded_len / 2) as u32;
    buf.extend_from_slice(&size_words.to_le_bytes());
    buf.extend_from_slice(&func.to_le_bytes());
    buf.extend_from_slice(params);
    if params.len() % 2 == 1 {
        buf.push(0);
    }
}

fn build_wmf(aldus: Option<(i16, i16, i16, i16, u16)>, records: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (func, params) in records {
        push_wmf_record(&mut body, *func, params);
    }
    push_wmf_record(&mut body, 0x0000, &[]); // META_EOF

    let mut out = Vec::new();
    if let Some((l, t, r, b, inch)) = aldus {
        out.extend_from_slice(&0x9AC6_CDD7u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&l.to_le_bytes());
        out.extend_from_slice(&t.to_le_bytes());
        out.extend_from_slice(&r.to_le_bytes());
        out.extend_from_slice(&b.to_le_bytes());
        out.extend_from_slice(&inch.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    let total_words = (9 + body.len() / 2) as u32;
    out.extend_from_slice(&1u16.to_le_bytes()); // mtType = memory
    out.extend_from_slice(&9u16.to_le_bytes()); // mtHeaderSize
    out.extend_from_slice(&0x0300u16.to_le_bytes()); // mtVersion
    out.extend_from_slice(&total_words.to_le_bytes());
    out.extend_from_slice(&8u16.to_le_bytes()); // mtNoObjects
    out.extend_from_slice(&64u32.to_le_bytes()); // mtMaxRecord
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&body);
    out
}

fn build_emf(
    bounds: (i32, i32, i32, i32),
    frame: (i32, i32, i32, i32),
    dev: (i32, i32),
    mm: (i32, i32),
    records: &[(u32, Vec<u8>)],
) -> Vec<u8> {
    let mut body = Vec::new();
    for (rtype, payload) in records {
        let mut padded = payload.clone();
        while padded.len() % 4 != 0 {
            padded.push(0);
        }
        let rsize = (8 + padded.len()) as u32;
        body.extend_from_slice(&rtype.to_le_bytes());
        body.extend_from_slice(&rsize.to_le_bytes());
        body.extend_from_slice(&padded);
    }
    // EMR_EOF (type 14, size 20)
    body.extend_from_slice(&14u32.to_le_bytes());
    body.extend_from_slice(&20u32.to_le_bytes());
    body.extend_from_slice(&0u32.to_le_bytes());
    body.extend_from_slice(&16u32.to_le_bytes());
    body.extend_from_slice(&20u32.to_le_bytes());

    let mut hdr = Vec::with_capacity(88);
    hdr.extend_from_slice(&1u32.to_le_bytes()); // EMR_HEADER
    hdr.extend_from_slice(&88u32.to_le_bytes());
    hdr.extend_from_slice(&bounds.0.to_le_bytes());
    hdr.extend_from_slice(&bounds.1.to_le_bytes());
    hdr.extend_from_slice(&bounds.2.to_le_bytes());
    hdr.extend_from_slice(&bounds.3.to_le_bytes());
    hdr.extend_from_slice(&frame.0.to_le_bytes());
    hdr.extend_from_slice(&frame.1.to_le_bytes());
    hdr.extend_from_slice(&frame.2.to_le_bytes());
    hdr.extend_from_slice(&frame.3.to_le_bytes());
    hdr.extend_from_slice(b" EMF");
    hdr.extend_from_slice(&0x0001_0000u32.to_le_bytes());
    hdr.extend_from_slice(&((88 + body.len()) as u32).to_le_bytes());
    hdr.extend_from_slice(&((records.len() + 2) as u32).to_le_bytes());
    hdr.extend_from_slice(&16u16.to_le_bytes()); // nHandles
    hdr.extend_from_slice(&0u16.to_le_bytes());
    hdr.extend_from_slice(&0u32.to_le_bytes()); // nDescription
    hdr.extend_from_slice(&0u32.to_le_bytes()); // offDescription
    hdr.extend_from_slice(&0u32.to_le_bytes()); // nPalEntries
    hdr.extend_from_slice(&dev.0.to_le_bytes());
    hdr.extend_from_slice(&dev.1.to_le_bytes());
    hdr.extend_from_slice(&mm.0.to_le_bytes());
    hdr.extend_from_slice(&mm.1.to_le_bytes());
    hdr.extend_from_slice(&body);
    hdr
}

#[test]
fn 빈_입력과_알_수_없는_형식은_오류를_돌려준다() {
    assert_eq!(parse(&[]), Err(Error::Empty));
    assert_eq!(parse(b"not a metafile"), Err(Error::UnknownFormat));
    assert_eq!(parse(&[0xD7, 0xCD, 0xC6, 0x9A, 0, 0]), Err(Error::UnknownFormat));
}

#[test]
fn wmf_aldus_좌표와_사각형_객체표_재사용을_해석한다() {
    // Inch=1440(twip)이면 1 논리 단위 = 7200/1440 = 5 HWPUNIT.
    // BoundingBox (0, 0, 200, 100) -> 1000 x 500 HWPUNIT.
    let mut pen0 = Vec::new();
    pen0.extend_from_slice(&0u16.to_le_bytes()); // PS_SOLID
    pen0.extend_from_slice(&2i16.to_le_bytes()); // width=2
    pen0.extend_from_slice(&0i16.to_le_bytes());
    pen0.extend_from_slice(&0x0000_00FFu32.to_le_bytes()); // 빨강 (COLORREF: BBGGRR)

    let mut brush1 = Vec::new();
    brush1.extend_from_slice(&0u16.to_le_bytes()); // BS_SOLID
    brush1.extend_from_slice(&0x00FF_0000u32.to_le_bytes()); // 파랑
    brush1.extend_from_slice(&0u16.to_le_bytes());

    // 슬롯 0 삭제 후 새 브러시를 만들면 MS-WMF 규칙대로 슬롯 0에 다시 들어간다.
    let mut brush0_new = Vec::new();
    brush0_new.extend_from_slice(&0u16.to_le_bytes());
    brush0_new.extend_from_slice(&0x0000_FF00u32.to_le_bytes()); // 초록
    brush0_new.extend_from_slice(&0u16.to_le_bytes());

    let mut rect_params = Vec::new();
    rect_params.extend_from_slice(&50i16.to_le_bytes()); // bottom
    rect_params.extend_from_slice(&100i16.to_le_bytes()); // right
    rect_params.extend_from_slice(&10i16.to_le_bytes()); // top
    rect_params.extend_from_slice(&20i16.to_le_bytes()); // left

    let wmf = build_wmf(
        Some((0, 0, 200, 100, 1440)),
        &[
            (0x02FA, pen0),                        // slot 0: 빨강 펜
            (0x02FC, brush1),                      // slot 1: 파랑 브러시
            (0x01F0, 0u16.to_le_bytes().to_vec()), // slot 0 삭제
            (0x02FC, brush0_new),                  // slot 0 재사용: 초록 브러시
            (0x012D, 0u16.to_le_bytes().to_vec()), // slot 0 선택
            (0x041B, rect_params),                 // Rectangle(20, 10, 100, 50)
        ],
    );

    let out = parse(&wmf).expect("WMF 해석 성공");
    assert_eq!(out.format, Format::Wmf);
    assert!((out.drawing.width - 1000.0).abs() < 1e-6);
    assert!((out.drawing.height - 500.0).abs() < 1e-6);
    assert!(out.unsupported.is_empty());
    assert_eq!(out.drawing.items.len(), 1);
    let Item::Path(path) = &out.drawing.items[0] else {
        panic!("사각형 경로가 나와야 한다");
    };
    let Some(Fill::Solid(fill)) = path.fill else {
        panic!("초록 단색 채우기");
    };
    assert_eq!(
        fill.color,
        Color {
            red: 0,
            green: 255,
            blue: 0
        }
    );
    assert_eq!(
        path.segments[0],
        Segment::Move(doocom_geom::drawing::Point { x: 100.0, y: 50.0 })
    );
}

#[test]
fn wmf_한국어_cp949_글자와_미지원_기록_보고를_확인한다() {
    // "한글" in CP949 = [0xC7, 0xD1, 0xB1, 0xDB]
    let mut font = vec![0u8; 24];
    font[0..2].copy_from_slice(&(-20i16).to_le_bytes()); // height = -20
    font[13] = 129; // HANGUL_CHARSET
    font[18..22].copy_from_slice(b"Dot\0");

    let mut eto = Vec::new();
    eto.extend_from_slice(&40i16.to_le_bytes()); // y
    eto.extend_from_slice(&10i16.to_le_bytes()); // x
    eto.extend_from_slice(&4i16.to_le_bytes()); // byte len = 4
    eto.extend_from_slice(&0u16.to_le_bytes()); // opts = 0
    eto.extend_from_slice(&[0xC7, 0xD1, 0xB1, 0xDB]); // "한글"

    // 미지원 기록(META_FLOODFILL = 0x0419) 2회 보고 확인
    let flood: Vec<u8> = [0u16, 0, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect();

    let wmf = build_wmf(
        Some((0, 0, 100, 100, 1440)),
        &[
            (0x0102, 1u16.to_le_bytes().to_vec()), // TRANSPARENT
            (0x02FB, font),
            (0x012D, 0u16.to_le_bytes().to_vec()),
            (0x012E, 24u16.to_le_bytes().to_vec()), // TA_BASELINE
            (0x0A32, eto),
            (0x0419, flood.clone()), // META_FLOODFILL x2
            (0x0419, flood),
        ],
    );

    let out = parse(&wmf).expect("WMF 해석 성공");
    assert_eq!(out.drawing.items.len(), 1);
    let Item::Text(t) = &out.drawing.items[0] else {
        panic!("텍스트 항목이 나와야 한다");
    };
    assert_eq!(t.text, "한글");
    assert_eq!(t.font, "Dot");
    assert!((t.origin.x - 50.0).abs() < 1e-6);
    assert!((t.origin.y - 200.0).abs() < 1e-6);

    assert_eq!(out.unsupported.len(), 1);
    assert_eq!(out.unsupported[0].code, 0x0419);
    assert_eq!(out.unsupported[0].name, "META_FLOODFILL");
    assert_eq!(out.unsupported[0].count, 2);
}

fn make_bmi_header(w: i32, h: i32, bpp: u16) -> Vec<u8> {
    let mut bmi = Vec::with_capacity(40);
    bmi.extend_from_slice(&40u32.to_le_bytes()); // biSize
    bmi.extend_from_slice(&w.to_le_bytes());
    bmi.extend_from_slice(&h.to_le_bytes());
    bmi.extend_from_slice(&1u16.to_le_bytes()); // planes
    bmi.extend_from_slice(&bpp.to_le_bytes());
    bmi.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    bmi.extend_from_slice(&0u32.to_le_bytes()); // biSizeImage
    bmi.extend_from_slice(&0i32.to_le_bytes());
    bmi.extend_from_slice(&0i32.to_le_bytes());
    bmi.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    bmi.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant
    bmi
}

#[test]
fn wmf_팔레트_없는_1비트_마스크가_밀리지_않고_합쳐진다() {
    // 8x2 1bpp 마스크(팔레트 8바이트 없이 바로 픽셀 8바이트 = 2행 * 4바이트 stride).
    // bottom-up: row0(아래 y=1) = 0x00(전부 투명), row1(위 y=0) = 0x80(x=0만 1=불투명).
    let mut mask_rec = Vec::new();
    mask_rec.extend_from_slice(&0x00EE_0086u32.to_le_bytes()); // SRCPAINT
    for v in [2i16, 8, 0, 0, 2, 8, 0, 0] {
        mask_rec.extend_from_slice(&v.to_le_bytes());
    }
    mask_rec.extend_from_slice(&make_bmi_header(8, 2, 1));
    // 팔레트 없이 바로 픽셀 데이터 (40 + 8 = 48바이트)
    mask_rec.extend_from_slice(&[0x00, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00, 0x00]);

    // 8x2 24bpp 컬러 DIB(전부 빨강: BGR = 0,0,255)
    let mut color_rec = Vec::new();
    color_rec.extend_from_slice(&0x0088_00C6u32.to_le_bytes()); // SRCAND
    for v in [2i16, 8, 0, 0, 2, 8, 0, 0] {
        color_rec.extend_from_slice(&v.to_le_bytes());
    }
    color_rec.extend_from_slice(&make_bmi_header(8, 2, 24));
    for _ in 0..2 {
        for _ in 0..8 {
            color_rec.extend_from_slice(&[0, 0, 255]);
        }
    }

    let wmf = build_wmf(Some((0, 0, 8, 2, 1440)), &[(0x0B41, mask_rec), (0x0B41, color_rec)]);
    let out = parse(&wmf).expect("WMF 해석 성공");
    assert_eq!(out.drawing.items.len(), 1);
    let Item::Picture(pic) = &out.drawing.items[0] else {
        panic!("합쳐진 그림 항목이어야 한다");
    };
    // y=0, x=0은 불투명(255), y=0, x=1은 투명(0), y=1, x=0은 투명(0)이어야 한다.
    assert_eq!(pic.pixels.data[3], 255, "y=0, x=0 불투명");
    assert_eq!(pic.pixels.data[7], 0, "y=0, x=1 투명");
    assert_eq!(pic.pixels.data[8 * 4 + 3], 0, "y=1, x=0 투명");
}

#[test]
fn wmf_빼기_자르기를_evenodd_클립으로_표현한다() {
    let excl: Vec<u8> = [60i16, 70, 20, 30].iter().flat_map(|v| v.to_le_bytes()).collect();
    let rect: Vec<u8> = [90i16, 90, 10, 10].iter().flat_map(|v| v.to_le_bytes()).collect();
    let wmf = build_wmf(Some((0, 0, 100, 100, 1440)), &[(0x0415, excl), (0x041B, rect)]);
    let out = parse(&wmf).expect("WMF 해석 성공");
    assert!(
        out.unsupported.is_empty(),
        "ExcludeClipRect는 미지원에 남지 않아야 한다"
    );
    assert_eq!(out.drawing.items.len(), 1);
    let Item::Group(g) = &out.drawing.items[0] else {
        panic!("자르기 그룹으로 감싸야 한다");
    };
    let Some((segs, rule)) = &g.clip else {
        panic!("클립 경로가 있어야 한다");
    };
    assert_eq!(*rule, FillRule::EvenOdd);
    assert!(segs.len() >= 10);
}

#[test]
fn wmf_빗금과_패턴_붓과_patinvert_dpa_투명_무늬를_pattern으로_그린다() {
    let mut hatch = Vec::new();
    hatch.extend_from_slice(&2u16.to_le_bytes());
    hatch.extend_from_slice(&0x0000_00FFu32.to_le_bytes()); // 빨강
    hatch.extend_from_slice(&5u16.to_le_bytes()); // HS_DIAGCROSS

    let rect1: Vec<u8> = [50i16, 50, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect();

    let mut green_brush = Vec::new();
    green_brush.extend_from_slice(&0u16.to_le_bytes());
    green_brush.extend_from_slice(&0x0000_FF00u32.to_le_bytes()); // 초록
    green_brush.extend_from_slice(&0u16.to_le_bytes());

    let mut pat_dib = Vec::new();
    pat_dib.extend_from_slice(&5u16.to_le_bytes()); // BS_DIBPATTERN
    pat_dib.extend_from_slice(&0u16.to_le_bytes()); // DIB_RGB_COLORS
    pat_dib.extend_from_slice(&make_bmi_header(8, 8, 1));
    pat_dib.extend_from_slice(&[0, 0, 0, 0, 255, 255, 255, 0]);
    for row in 0..8 {
        let byte = if row % 2 == 0 { 0xAA } else { 0x55 };
        pat_dib.extend_from_slice(&[byte, 0, 0, 0]);
    }

    let make_blt = |rop: u32| -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&rop.to_le_bytes());
        for v in [0i16, 0, 0, 40, 40, 10, 10] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b
    };

    let wmf = build_wmf(
        Some((0, 0, 100, 100, 1440)),
        &[
            (0x02FC, hatch),
            (0x012D, 0u16.to_le_bytes().to_vec()),
            (0x041B, rect1),
            (0x02FC, green_brush),
            (0x012D, 1u16.to_le_bytes().to_vec()),
            (0x0940, make_blt(0x005A_0049)), // PATINVERT 시작
            (0x0142, pat_dib),
            (0x012D, 2u16.to_le_bytes().to_vec()),
            (0x0940, make_blt(0x00A0_00C9)), // DPa
            (0x012D, 1u16.to_le_bytes().to_vec()),
            (0x0940, make_blt(0x005A_0049)), // PATINVERT 끝
        ],
    );
    let out = parse(&wmf).expect("WMF 해석 성공");
    assert!(
        out.unsupported.is_empty(),
        "빗금·무늬·PATINVERT+DPa 모두 지원: {:?}",
        out.unsupported
    );
    assert_eq!(out.drawing.items.len(), 2);
    let Item::Path(p0) = &out.drawing.items[0] else {
        panic!("빗금 사각형")
    };
    assert!(
        matches!(p0.fill, Some(Fill::Pattern(_))),
        "빗금은 Fill::Pattern이어야 한다"
    );
    let Item::Path(p1) = &out.drawing.items[1] else {
        panic!("무늬 사각형")
    };
    let Some(Fill::Pattern(pat)) = &p1.fill else {
        panic!("PATINVERT+DPa는 Fill::Pattern이어야 한다");
    };
    let has_green = pat.tile.data.as_chunks::<4>().0.iter().any(|p| p == &[0, 255, 0, 255]);
    let has_trans = pat.tile.data.as_chunks::<4>().0.iter().any(|p| p[3] == 0);
    assert!(has_green && has_trans);
}

#[test]
fn emfplus_선형_그러데이션_붓을_gradient로_그린다() {
    let mut ep = Vec::new();
    ep.extend_from_slice(&0x4001u16.to_le_bytes());
    ep.extend_from_slice(&0x0001u16.to_le_bytes());
    ep.extend_from_slice(&28u32.to_le_bytes());
    ep.extend_from_slice(&16u32.to_le_bytes());
    for v in [0xDBC0_1002u32, 1, 96, 96] {
        ep.extend_from_slice(&v.to_le_bytes());
    }

    let mut bdata = Vec::new();
    bdata.extend_from_slice(&0xDBC0_1002u32.to_le_bytes());
    bdata.extend_from_slice(&4u32.to_le_bytes()); // BrushTypeLinearGradient
    bdata.extend_from_slice(&0u32.to_le_bytes()); // BrushDataFlags
    bdata.extend_from_slice(&0i32.to_le_bytes()); // WrapMode
    for f in [0.0f32, 0.0, 100.0, 50.0] {
        bdata.extend_from_slice(&f.to_le_bytes());
    }
    bdata.extend_from_slice(&0xFFFF_0000u32.to_le_bytes()); // red
    bdata.extend_from_slice(&0xFF00_00FFu32.to_le_bytes()); // blue
    bdata.extend_from_slice(&0u32.to_le_bytes());
    bdata.extend_from_slice(&0u32.to_le_bytes());

    ep.extend_from_slice(&0x4008u16.to_le_bytes());
    ep.extend_from_slice(&(1u16 << 8).to_le_bytes());
    ep.extend_from_slice(&((12 + bdata.len()) as u32).to_le_bytes());
    ep.extend_from_slice(&(bdata.len() as u32).to_le_bytes());
    ep.extend_from_slice(&bdata);

    let mut rdata = Vec::new();
    rdata.extend_from_slice(&0u32.to_le_bytes());
    rdata.extend_from_slice(&1u32.to_le_bytes());
    for f in [0.0f32, 0.0, 100.0, 50.0] {
        rdata.extend_from_slice(&f.to_le_bytes());
    }
    ep.extend_from_slice(&0x400Au16.to_le_bytes());
    ep.extend_from_slice(&0u16.to_le_bytes());
    ep.extend_from_slice(&((12 + rdata.len()) as u32).to_le_bytes());
    ep.extend_from_slice(&(rdata.len() as u32).to_le_bytes());
    ep.extend_from_slice(&rdata);

    let mut comment = Vec::new();
    comment.extend_from_slice(&((4 + ep.len()) as u32).to_le_bytes());
    comment.extend_from_slice(b"EMF+");
    comment.extend_from_slice(&ep);

    let emf = build_emf(
        (0, 0, 100, 50),
        (0, 0, 2540, 1270),
        (100, 50),
        (25, 13),
        &[(70, comment)],
    );
    let out = parse(&emf).expect("EMF+ 해석 성공");
    assert_eq!(out.format, Format::EmfPlus);
    let Item::Path(p) = &out.drawing.items[0] else {
        panic!("사각형 경로")
    };
    let Some(Fill::Gradient(g)) = &p.fill else {
        panic!("선형 그러데이션이어야 한다");
    };
    assert!(matches!(g.shape, GradientShape::Linear { .. }));
    assert_eq!(g.stops.len(), 2);
}

#[test]
fn emf_물리_크기와_경로_그리기_월드변환을_해석한다() {
    // Frame 0..2540 x 0..1270 (0.01mm) = 1.0" x 0.5" = 7200 x 3600 HWPUNIT.
    // Device 100x50, MM 25.4x12.7 -> 1 device px = 72 HWPUNIT.
    let mut brush = Vec::new();
    brush.extend_from_slice(&1u32.to_le_bytes()); // ihBrush = 1
    brush.extend_from_slice(&0u32.to_le_bytes()); // BS_SOLID
    brush.extend_from_slice(&0x0010_2030u32.to_le_bytes()); // RGB(0x30, 0x20, 0x10)
    brush.extend_from_slice(&0u32.to_le_bytes());

    let mut xform = Vec::new();
    for f in [2.0f32, 0.0, 0.0, 2.0, 10.0, 5.0] {
        xform.extend_from_slice(&f.to_le_bytes());
    }

    let mut mv = Vec::new();
    mv.extend_from_slice(&0i32.to_le_bytes());
    mv.extend_from_slice(&0i32.to_le_bytes());

    let mut ln1 = Vec::new();
    ln1.extend_from_slice(&10i32.to_le_bytes());
    ln1.extend_from_slice(&0i32.to_le_bytes());

    let mut ln2 = Vec::new();
    ln2.extend_from_slice(&10i32.to_le_bytes());
    ln2.extend_from_slice(&10i32.to_le_bytes());

    let emf = build_emf(
        (0, 0, 100, 50),
        (0, 0, 2540, 1270),
        (1000, 500),
        (254, 127),
        &[
            (39, brush),
            (37, 1u32.to_le_bytes().to_vec()), // SelectObject(1)
            (19, 2u32.to_le_bytes().to_vec()), // WINDING -> NonZero
            (35, xform),                       // SetWorldTransform(scale 2, tx 10, ty 5)
            (59, Vec::new()),                  // BeginPath
            (27, mv),                          // MoveToEx(0, 0) -> dev (10, 5)
            (54, ln1),                         // LineTo(10, 0) -> dev (30, 5)
            (54, ln2),                         // LineTo(10, 10) -> dev (30, 25)
            (61, Vec::new()),                  // CloseFigure
            (60, Vec::new()),                  // EndPath
            (62, vec![0u8; 16]),               // FillPath (bounds 16B)
        ],
    );

    let out = parse(&emf).expect("EMF 해석 성공");
    assert_eq!(out.format, Format::Emf);
    assert!((out.drawing.width - 7200.0).abs() < 1e-3);
    assert!((out.drawing.height - 3600.0).abs() < 1e-3);
    assert_eq!(out.drawing.items.len(), 1);
    let Item::Path(path) = &out.drawing.items[0] else {
        panic!("경로 항목이 나와야 한다");
    };
    assert_eq!(path.rule, FillRule::NonZero);
    let Some(Fill::Solid(fill)) = path.fill else {
        panic!("단색 채우기");
    };
    assert_eq!(
        fill.color,
        Color {
            red: 0x30,
            green: 0x20,
            blue: 0x10
        }
    );
    // dev (10, 5) * (72000/1000 = 72.0 HWPUNIT/px) = (720.0, 360.0)
    let Segment::Move(p0) = path.segments[0] else {
        panic!("Move 세그먼트");
    };
    assert!((p0.x - 720.0).abs() < 1e-3);
    assert!((p0.y - 360.0).abs() < 1e-3);
}

#[test]
fn emfplus_이중모드_경로_채우기를_해석한다() {
    // EmfPlusHeader (DualMode) + EmfPlusObject(Path id=0) + EmfPlusFillPath(id=0, inline solid red)
    let mut ep = Vec::new();
    // EmfPlusHeader: type=0x4001, flags=0x0001(Dual), size=28, dataSize=16
    ep.extend_from_slice(&0x4001u16.to_le_bytes());
    ep.extend_from_slice(&0x0001u16.to_le_bytes());
    ep.extend_from_slice(&28u32.to_le_bytes());
    ep.extend_from_slice(&16u32.to_le_bytes());
    ep.extend_from_slice(&0xDBC0_1002u32.to_le_bytes()); // version
    ep.extend_from_slice(&1u32.to_le_bytes()); // flags
    ep.extend_from_slice(&96u32.to_le_bytes()); // dpiX
    ep.extend_from_slice(&96u32.to_le_bytes()); // dpiY

    // EmfPlusObject(Path id=0): 3 compressed i16 points
    let mut path_data = Vec::new();
    path_data.extend_from_slice(&0xDBC0_1002u32.to_le_bytes());
    path_data.extend_from_slice(&3u32.to_le_bytes()); // count=3
    path_data.extend_from_slice(&0x4000u32.to_le_bytes()); // compressed i16
    for (x, y) in [(0i16, 0i16), (10, 0), (10, 10)] {
        path_data.extend_from_slice(&x.to_le_bytes());
        path_data.extend_from_slice(&y.to_le_bytes());
    }
    path_data.extend_from_slice(&[0x00, 0x01, 0x81, 0x00]); // Start, Line, Line|Close, pad

    ep.extend_from_slice(&0x4008u16.to_le_bytes());
    ep.extend_from_slice(&(3u16 << 8).to_le_bytes()); // type=Path(3), id=0
    ep.extend_from_slice(&((12 + path_data.len()) as u32).to_le_bytes());
    ep.extend_from_slice(&(path_data.len() as u32).to_le_bytes());
    ep.extend_from_slice(&path_data);

    // EmfPlusFillPath(path_id=0, flags=0x8000 inline color=0xFFFF0000)
    ep.extend_from_slice(&0x4014u16.to_le_bytes());
    ep.extend_from_slice(&0x8000u16.to_le_bytes());
    ep.extend_from_slice(&16u32.to_le_bytes());
    ep.extend_from_slice(&4u32.to_le_bytes());
    ep.extend_from_slice(&0xFFFF_0000u32.to_le_bytes());

    let mut comment = Vec::new();
    comment.extend_from_slice(&((4 + ep.len()) as u32).to_le_bytes());
    comment.extend_from_slice(b"EMF+");
    comment.extend_from_slice(&ep);

    let emf = build_emf(
        (0, 0, 100, 100),
        (0, 0, 2540, 2540),
        (100, 100),
        (25, 25),
        &[(70, comment)],
    );

    let out = parse(&emf).expect("EMF+ 해석 성공");
    assert_eq!(out.format, Format::EmfPlus);
    assert_eq!(out.drawing.items.len(), 1);
    let Item::Path(p) = &out.drawing.items[0] else {
        panic!("EMF+ 경로 항목");
    };
    let Some(Fill::Solid(fill)) = p.fill else {
        panic!("빨강 단색 채우기");
    };
    assert_eq!(
        fill.color,
        Color {
            red: 255,
            green: 0,
            blue: 0
        }
    );
}

#[test]
fn 무작위_변형과_잘린_입력_수천_개에서_패닉하지_않는다() {
    let base_wmf = build_wmf(
        Some((0, 0, 100, 100, 1440)),
        &[(0x041B, vec![50, 0, 50, 0, 10, 0, 10, 0])],
    );
    let base_emf = build_emf(
        (0, 0, 100, 100),
        (0, 0, 2540, 2540),
        (100, 100),
        (25, 25),
        &[(43, vec![0; 16])],
    );

    let mut seed = 0x5EED_CAFE_1234_5678u64;
    let next_u64 = |s: &mut u64| -> u64 {
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        *s
    };

    // 잘린 접두어 전부
    for len in 0..=base_wmf.len() {
        let _ = parse(&base_wmf[..len]);
    }
    for len in 0..=base_emf.len() {
        let _ = parse(&base_emf[..len]);
    }

    // 바이트 변형 3,000건
    for i in 0..3_000 {
        let mut buf = if i % 2 == 0 { base_wmf.clone() } else { base_emf.clone() };
        let flips = (next_u64(&mut seed) % 8) + 1;
        for _ in 0..flips {
            let idx = (next_u64(&mut seed) as usize) % buf.len();
            buf[idx] = (next_u64(&mut seed) & 0xFF) as u8;
        }
        if next_u64(&mut seed) % 4 == 0 {
            let cut = (next_u64(&mut seed) as usize) % buf.len();
            buf.truncate(cut);
        }
        let _ = parse(&buf);
    }
}

#[test]
fn wmf_restoredc_최솟값에서_패닉하지_않는다() {
    // RESTOREDC(-32768)은 i16::MIN이라 단항 음수 연산 시 개발 빌드에서 패닉했었다.
    let wmf = build_wmf(
        Some((0, 0, 100, 100, 1440)),
        &[(0x001E, Vec::new()), (0x0127, i16::MIN.to_le_bytes().to_vec())],
    );
    let out = parse(&wmf).expect("패닉 없이 열려야 한다");
    assert_eq!(out.format, Format::Wmf);
}

#[test]
fn wmf_srcand_뒤_srcinvert_아이콘을_합친다() {
    // 2x1 1bpp SRCAND 마스크(x=0 검정=불투명, x=1 흰색=투명) + 2x1 24bpp SRCINVERT 색(x=0 흰색, x=1 검정)
    let mut mask_rec = Vec::new();
    mask_rec.extend_from_slice(&0x0088_00C6u32.to_le_bytes()); // SRCAND
    for v in [1i16, 2, 0, 0, 1, 2, 0, 0] {
        mask_rec.extend_from_slice(&v.to_le_bytes());
    }
    mask_rec.extend_from_slice(&make_bmi_header(2, 1, 1));
    mask_rec.extend_from_slice(&[0, 0, 0, 0, 255, 255, 255, 0]);
    mask_rec.extend_from_slice(&[0x40, 0x00, 0x00, 0x00]); // bit0=0(black), bit1=1(white)

    let mut color_rec = Vec::new();
    color_rec.extend_from_slice(&0x0066_0046u32.to_le_bytes()); // SRCINVERT
    for v in [1i16, 2, 0, 0, 1, 2, 0, 0] {
        color_rec.extend_from_slice(&v.to_le_bytes());
    }
    color_rec.extend_from_slice(&make_bmi_header(2, 1, 24));
    // x=0: white (255,255,255), x=1: black (0,0,0), 2B pad
    color_rec.extend_from_slice(&[255, 255, 255, 0, 0, 0, 0, 0]);

    let wmf = build_wmf(Some((0, 0, 2, 1, 1440)), &[(0x0B41, mask_rec), (0x0B41, color_rec)]);
    let out = parse(&wmf).expect("WMF 해석 성공");
    assert!(
        out.unsupported.is_empty(),
        "표준 아이콘 AND+XOR은 미지원이 없어야 한다: {:?}",
        out.unsupported
    );
    assert_eq!(out.drawing.items.len(), 1);
    let Item::Picture(pic) = &out.drawing.items[0] else {
        panic!("합쳐진 아이콘 그림이어야 한다");
    };
    assert_eq!(&pic.pixels.data[0..4], &[255, 255, 255, 255]); // x=0 흰색 불투명
    assert_eq!(pic.pixels.data[7], 0); // x=1 투명
}

#[test]
fn wmf_rop2_xorpen은_미지원으로_보고하고_덮어쓰지_않는다() {
    let rect: Vec<u8> = [50i16, 50, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
    let wmf = build_wmf(
        Some((0, 0, 100, 100, 1440)),
        &[
            (0x0104, 7u16.to_le_bytes().to_vec()), // R2_XORPEN
            (0x041B, rect),
        ],
    );
    let out = parse(&wmf).expect("WMF 해석 성공");
    assert!(out.drawing.items.is_empty(), "XORPEN을 일반 덮어쓰기로 그리면 안 된다");
    assert!(!out.unsupported.is_empty(), "R2_XORPEN을 unsupported로 보고해야 한다");
}

#[test]
fn wmf_겹친_제외_사각형은_중첩_그룹으로_교집합한다() {
    let ex1: Vec<u8> = [60i16, 60, 10, 10].iter().flat_map(|v| v.to_le_bytes()).collect();
    let ex2: Vec<u8> = [80i16, 80, 30, 30].iter().flat_map(|v| v.to_le_bytes()).collect();
    let rect: Vec<u8> = [100i16, 100, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
    let wmf = build_wmf(
        Some((0, 0, 100, 100, 1440)),
        &[(0x0415, ex1), (0x0415, ex2), (0x041B, rect)],
    );
    let out = parse(&wmf).expect("WMF 해석 성공");
    // 두 제외 사각형은 서로 중첩된 Group(교집합)이어야 겹친 부분이 다시 열리지 않는다.
    let Item::Group(outer) = &out.drawing.items[0] else {
        panic!("바깥 제외 그룹");
    };
    assert!(
        matches!(outer.items.first(), Some(Item::Group(_))),
        "두 번째 제외 사각형은 안쪽 Group으로 중첩되어야 한다"
    );
}

#[test]
fn wmf_음수_창_크기에서_이중_반전하지_않는다() {
    // WinOrg=(0,100), WinExt=(100,-100)이면 논리 y=100이 캔버스 맨 위(y=0)다.
    let mut worg = Vec::new();
    worg.extend_from_slice(&100i16.to_le_bytes()); // y=100
    worg.extend_from_slice(&0i16.to_le_bytes()); // x=0
    let mut wext = Vec::new();
    wext.extend_from_slice(&(-100i16).to_le_bytes()); // cy=-100
    wext.extend_from_slice(&100i16.to_le_bytes()); // cx=100
    let rect: Vec<u8> = [80i16, 50, 100, 0].iter().flat_map(|v| v.to_le_bytes()).collect(); // top=100, bottom=80
    let wmf = build_wmf(
        None,
        &[
            (0x0103, 8u16.to_le_bytes().to_vec()), // MM_ANISOTROPIC
            (0x020B, worg),
            (0x020C, wext),
            (0x041B, rect),
        ],
    );
    let out = parse(&wmf).expect("WMF 해석 성공");
    let Item::Path(p) = &out.drawing.items[0] else {
        panic!("사각형")
    };
    let Segment::Move(pt) = p.segments[0] else {
        panic!("Move")
    };
    assert!(
        pt.y.abs() < 1e-3,
        "논리 y=100은 캔버스 맨 위(0.0)여야 한다, got {}",
        pt.y
    );
}

/// `tests/fixtures`의 파일은 다른 검토자가 명세를 보고 만든 것이다.
fn fixture(name: &str) -> Output {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    parse(&std::fs::read(path).unwrap()).unwrap()
}

fn points(items: &[Item]) -> Vec<Point> {
    let of = |item: &Item| match item {
        Item::Path(path) => path
            .segments
            .iter()
            .flat_map(|segment| match *segment {
                Segment::Move(at) | Segment::Line(at) => vec![at],
                Segment::Curve(a, b, c) => vec![a, b, c],
                Segment::Close => vec![],
            })
            .collect(),
        Item::Group(group) => points(&group.items),
        _ => vec![],
    };
    items.iter().flat_map(of).collect()
}

#[test]
fn 수가_아닌_좌표는_그리지_않는다() {
    let out = fixture("e_nan.emf");
    assert!(
        points(&out.drawing.items)
            .iter()
            .all(|at| at.x.is_finite() && at.y.is_finite())
    );
}

/// 두 갈래를 함께 적은 파일에서 EMF+ 쪽을 못 그리면 옛 쪽을 그린다. 빈 그림이 되면 안 된다.
#[test]
fn 못_그리는_emfplus_대신_옛_기록을_그린다() {
    assert!(!fixture("p_dual_image_only.emf").drawing.items.is_empty());
}

/// 32비트 그림의 넷째 바이트는 뜻이 없다. 투명도로 읽으면 그림이 사라진다.
#[test]
fn 압축하지_않은_32비트_그림은_불투명하다() {
    let out = fixture("bpp32alpha.wmf");
    let Item::Picture(picture) = &out.drawing.items[0] else {
        panic!("그림이 아니다: {:?}", out.drawing.items[0]);
    };
    assert!(
        picture
            .pixels
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 255)
    );
}

/// 큰 무늬 붓을 수십 번 만드는 2KB짜리 파일이 예전에는 2.6GB를 썼다.
#[test]
fn 작은_파일이_메모리를_다_쓰지_못한다() {
    fn bytes(items: &[Item]) -> usize {
        let of = |item: &Item| match item {
            Item::Path(path) => match &path.fill {
                Some(Fill::Pattern(pattern)) => pattern.tile.data.len(),
                _ => 0,
            },
            Item::Picture(picture) => picture.pixels.data.len(),
            Item::Group(group) => bytes(&group.items),
            _ => 0,
        };
        items.iter().map(of).sum()
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pat40.wmf");
    // 상한을 넘었다고 거절하는 것도 옳다.
    if let Ok(out) = parse(&std::fs::read(path).unwrap()) {
        assert!(bytes(&out.drawing.items) <= 128 << 20);
    }
}

/// 음수 크기로 놓은 그림은 뒤집힌다. 한글 2024가 만든 PDF에서도 그렇다.
#[test]
fn 음수_크기의_그림을_뒤집는다() {
    let out = fixture("mirror.wmf");
    let Item::Picture(picture) = &out.drawing.items[0] else {
        panic!("그림이 아니다: {:?}", out.drawing.items[0]);
    };
    let rows: Vec<&[u8]> = picture.pixels.data.chunks(4).map(|pixel| &pixel[..3]).collect();
    // 파일에는 위에서부터 빨강, 초록, 파랑, 노랑으로 적혀 있고 높이가 음수다.
    assert_eq!(rows, [[255, 255, 0], [0, 0, 255], [0, 255, 0], [255, 0, 0]]);
}

/// 원본에서 보일 부분의 폭이 정수의 끝 값이면 뺄셈이 넘친다.
#[test]
fn 원본의_폭이_끝_값이어도_패닉하지_않는다() {
    for (x, width) in [
        (100, i32::MIN),
        (i32::MIN, i32::MAX),
        (i32::MAX, i32::MAX),
        (-1, i32::MIN),
    ] {
        // EMR_STRETCHDIBITS: 경계 16, 놓을 자리 8, 원본의 자리와 크기 16, 정보와 점의 자리 16, 쓰는 법 8, 놓을 크기 8
        let mut payload = vec![0; 16];
        let numbers = [0, 0, x, x, width, width, 80, 40, 120, 16, 0, 0x00CC_0020, 50, 50];
        numbers.iter().for_each(|own: &i32| payload.extend(own.to_le_bytes()));
        payload.extend(make_bmi_header(2, 2, 24));
        payload.resize(112, 0);
        payload.extend([255; 16]);
        let emf = build_emf(
            (0, 0, 100, 100),
            (0, 0, 2540, 2540),
            (1000, 1000),
            (254, 254),
            &[(81, payload)],
        );
        let out = parse(&emf).unwrap();
        for item in &out.drawing.items {
            if let Item::Picture(picture) = item {
                let area = picture.area;
                assert!(
                    [area.x, area.y, area.width, area.height]
                        .iter()
                        .all(|own| own.is_finite())
                );
            }
        }
    }
}

/// 도형을 그리지 않고 경로에 쌓기만 하면 도형의 수를 세는 상한에 걸리지 않는다.
#[test]
fn 경로에_끝없이_쌓지_못한다() {
    let mut polygon = vec![0; 16];
    polygon.extend(50_000u32.to_le_bytes());
    polygon.extend(vec![1; 200_000]);
    let mut records = vec![(59, vec![])];
    records.extend((0..60).map(|_| (86, polygon.clone())));
    records.push((62, vec![0; 16]));
    let emf = build_emf((0, 0, 100, 100), (0, 0, 2540, 2540), (1000, 1000), (254, 254), &records);
    assert!(matches!(parse(&emf), Err(Error::LimitExceeded(_))));
}
