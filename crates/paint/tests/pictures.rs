//! 문서에 든 그림이 바른 자리, 방향, 부분으로 그려지는지 점의 색으로 본다. 기대하는 색은 그림에 적은 색이다.

#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used)]

use doocom_fonts::Fonts;
use doocom_geom::unit::HwpUnit;
use doocom_layout::{Layouter, Pages};
use doocom_model::{
    document::{Document, PageSetup, Section},
    frame::{Area, Extent, Frame, Position, TextWrap},
    object::{Crop, Equation, Object, Picture, Point, Shape, ShapeKind, Size},
    paragraph::{Control, ControlKind, Inline, Paragraph},
    resource::{Resource, ResourceData},
    source_token::SourceToken,
    stored_layout::StoredLayout,
    style::*,
};
use doocom_paint::{Painter, Resources};
use objc2_core_foundation::CGAffineTransform;
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo};
use std::sync::Arc;

/// 한 변이 100점인 화면이 쪽 하나다. HWPUNIT 100이 한 점이다.
const SIDE: usize = 100;

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const WHITE: [u8; 3] = [255; 3];

/// 왼쪽 위 빨강, 오른쪽 위 초록, 왼쪽 아래 파랑, 오른쪽 아래 검정인 2×2 그림(BMP). 줄은 아래에서 위로 적고 색은 파랑이 먼저다.
fn four_colors() -> Vec<u8> {
    let mut out = b"BM".to_vec();
    out.extend(70u32.to_le_bytes());
    out.extend([0; 4]);
    out.extend(54u32.to_le_bytes());
    out.extend(40u32.to_le_bytes());
    out.extend(2i32.to_le_bytes());
    out.extend(2i32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(24u16.to_le_bytes());
    out.extend([0; 24]);
    out.extend([255, 0, 0, 0, 0, 0, 0, 0]);
    out.extend([0, 0, 255, 0, 255, 0, 0, 0]);
    out
}

struct One(ResourceData);

impl Resources for One {
    fn data(&self, id: ResourceId) -> Option<&ResourceData> {
        (id == ResourceId(1)).then_some(&self.0)
    }

    fn stored(&self, _: SourceToken) -> Option<Vec<u8>> {
        None
    }
}

fn image() -> Image {
    Image {
        resource: ResourceId(1),
        brightness: 0,
        contrast: 0,
        effect: ImageEffect::Original,
    }
}

fn point(x: i32, y: i32) -> Point {
    Point {
        x: HwpUnit(x),
        y: HwpUnit(y),
    }
}

/// 쪽의 왼쪽 위에 놓인 한 변 8000의 도형을 그린 뒤 점의 색을 돌려주는 함수
fn drawn(shape: Shape, data: ResourceData) -> impl Fn(usize, usize) -> [u8; 3] {
    drawn_by(&mut Painter::new(&Fonts::installed().unwrap()), shape, data)
}

/// 쪽의 왼쪽 위에 한 변 8000의 개체를 놓은 쪽
fn page_with(object: Object, data: &ResourceData) -> Pages {
    placed(object, data, false)
}

fn placed(object: Object, data: &ResourceData, as_character: bool) -> Pages {
    let side = Extent::Length(HwpUnit(8000));
    let corner = Position {
        area: Area::Paper,
        ..Position::default()
    };
    let control = Control {
        kind: ControlKind::Shape,
        pair: None,
        source: None,
        lists: vec![],
        table: None,
        frame: Some(Box::new(Frame {
            width: side,
            height: side,
            as_character,
            wrap: TextWrap::InFrontOfText,
            horizontal: corner,
            vertical: corner,
            ..Frame::default()
        })),
        object: Some(Box::new(object)),
        setting: None,
    };
    let mut paragraph = Paragraph::new(ParaShapeId(0), StyleId(0), CharShapeId(0));
    paragraph.insert_inline(0, Inline::Control(Arc::new(control)), None);
    let section = Section {
        page: PageSetup {
            width: HwpUnit(10_000),
            height: HwpUnit(10_000),
            ..PageSetup::default()
        },
        outline: None,
        setup: Default::default(),
        paragraphs: vec![Arc::new(paragraph)],
        source: None,
    };
    let document = Document {
        sections: vec![Arc::new(section)],
        resources: Arc::new(
            vec![Resource {
                extension: "bmp".into(),
                data: data.clone(),
            }]
            .into(),
        ),
        ..Document::default()
    };
    let fonts = Fonts::installed().unwrap();
    Layouter::new(StoredLayout::default(), fonts).layout(&document, None)
}

fn drawn_by(painter: &mut Painter, shape: Shape, data: ResourceData) -> impl Fn(usize, usize) -> [u8; 3] + use<> {
    let pages = page_with(Object::Shape(shape), &data);
    let mut pixels = vec![255u8; SIDE * SIDE * 4];
    let space = CGColorSpace::new_device_rgb().unwrap();
    let info = CGImageAlphaInfo::PremultipliedLast.0;
    // SAFETY: 줄마다 `SIDE * 4`바이트씩 `SIDE`줄이 있고, 그리는 동안 `pixels`는 살아 있다.
    let context =
        unsafe { CGBitmapContextCreate(pixels.as_mut_ptr().cast(), SIDE, SIDE, 8, SIDE * 4, Some(&space), info) };
    let context = context.unwrap();
    let down = CGAffineTransform {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: -1.0,
        tx: 0.0,
        ty: SIDE as f64,
    };
    CGContext::concat_ctm(Some(&context), down);
    let page = pages.iter().next().unwrap();
    painter.draw(&context, page, &One(data));
    drop(context);
    move |x, y| {
        let at = (y * SIDE + x) * 4;
        [pixels[at], pixels[at + 1], pixels[at + 2]]
    }
}

fn new_picture() -> ResourceData {
    ResourceData::New(four_colors().into())
}

fn picture(change: impl FnOnce(&mut Picture)) -> Shape {
    let mut own = Picture {
        image: Some(image()),
        corners: [point(0, 0), point(8000, 0), point(8000, 8000), point(0, 8000)],
        ..Picture::default()
    };
    change(&mut own);
    Shape {
        kind: ShapeKind::Picture(Box::new(own)),
        original: Size {
            width: HwpUnit(8000),
            height: HwpUnit(8000),
        },
        ..Shape::default()
    }
}

#[test]
fn 그림은_바로_서서_제_네모를_채운다() {
    let at = drawn(picture(|_| {}), new_picture());
    // 점을 늘이며 섞는 가운데를 피해 귀퉁이를 본다.
    assert_eq!((at(5, 5), at(75, 5), at(5, 75)), (RED, GREEN, BLUE));
    assert_eq!((at(75, 75), at(90, 90)), ([0; 3], WHITE));
}

#[test]
fn 자른_부분만_네모에_늘여_보인다() {
    // 원본의 크기가 적혀 있지 않으면 한 화소가 75다. 아래 줄만 남긴다.
    let bottom = Crop::new(HwpUnit(0), HwpUnit(75), HwpUnit(150), HwpUnit(150));
    let at = drawn(picture(|own| own.crop = bottom), new_picture());
    assert_eq!((at(5, 70), at(75, 70), at(5, 90)), (BLUE, [0; 3], WHITE));
}

/// 파일이 작아도 점은 많을 수 있다. 1비트 그림 7000×7000은 6MB지만 풀면 196MB다. 줄여서 바꾸어도 자리와 색은 같다.
#[test]
fn 점이_아주_많은_그림도_밝기를_바꿔_그린다() {
    const SIDE: u32 = 7000;
    let row = SIDE.div_ceil(32) * 4;
    let mut out = b"BM".to_vec();
    for own in [62 + row * SIDE, 0, 62, 40, SIDE, SIDE] {
        out.extend(own.to_le_bytes());
    }
    out.extend([1, 0, 1, 0]);
    out.extend([0; 24]);
    // 색 둘: 검정과 빨강. 왼쪽 절반만 빨강이다.
    out.extend([0, 0, 0, 0, 0, 0, 255, 0]);
    let line: Vec<u8> = (0..row).map(|at| if at < row / 2 { 0xFF } else { 0 }).collect();
    (0..SIDE).for_each(|_| out.extend(&line));
    let shape = picture(|own| own.image.as_mut().unwrap().brightness = 20);
    let at = drawn(shape, ResourceData::New(out.into()));
    for y in [5, 75] {
        assert_eq!((at(5, y), at(75, y)), ([255, 51, 51], [51; 3]));
    }
}

#[test]
fn 회색조와_투명도를_입힌다() {
    let gray = drawn(
        picture(|own| own.image.as_mut().unwrap().effect = ImageEffect::Grayscale),
        new_picture(),
    );
    let [r, g, b] = gray(5, 5);
    // 빨강의 밝기는 255의 약 30%다.
    assert!(r == g && g == b && (70..=84).contains(&r), "{r} {g} {b}");
    let faint = drawn(picture(|own| own.alpha = 128), new_picture());
    let [r, g, _] = faint(5, 5);
    assert!(r == 255 && (125..=131).contains(&g), "{r} {g}");
}

/// 한글 PDF에 든 그림의 화소를 원본과 견준 식: 명암을 먼저 주고(128이 가운데) 밝기 1마다 2.55를 더한다. 회색조는 빨강·초록·파랑이 0.299·0.587·0.114이고, 흑백은 그것이 128 이상이면 희다.
#[test]
fn 밝기와_명암과_흑백은_한글과_같은_식이다() {
    let look = |change: fn(&mut Image)| {
        let own = picture(|own| change(own.image.as_mut().unwrap()));
        drawn(own, new_picture())
    };
    let near = |own: [u8; 3], expected: [i32; 3]| {
        let fits = own
            .iter()
            .zip(expected)
            .all(|(own, expected)| (i32::from(*own) - expected).abs() <= 2);
        assert!(fits, "{own:?} {expected:?}");
    };
    let brighter = look(|own| own.brightness = 20);
    near(brighter(5, 5), [255, 51, 51]);
    // 0 → (0 − 128) × 0.5 + 128 = 64, 255 → 191
    let softer = look(|own| own.contrast = -50);
    near(softer(5, 5), [191, 64, 64]);
    // 0 → (0 − 128) ÷ 0.6 + 128 − 25 × 2.55은 0보다 작고, 255 → 128 + 211.7 − 63.75는 255보다 크다.
    let both = look(|own| (own.contrast, own.brightness) = (40, -25));
    near(both(5, 5), [255, 0, 0]);
    // 초록(149.7)은 희고 빨강(76.2)과 파랑(29.1)은 검다.
    let black = look(|own| own.effect = ImageEffect::BlackWhite);
    assert_eq!((black(75, 5), black(5, 5), black(5, 75)), (WHITE, [0; 3], [0; 3]));
}

#[test]
fn 되돌리기_뒤에_번호가_같아도_새_그림을_그린다() {
    // 같은 번호에 다른 내용이 오는 것은 그림을 넣고, 되돌리고, 다른 그림을 넣을 때다.
    let mut other = four_colors();
    other[54..].fill(0);
    let mut painter = Painter::new(&Fonts::installed().unwrap());
    let first = drawn_by(&mut painter, picture(|_| {}), new_picture());
    let second = drawn_by(&mut painter, picture(|_| {}), ResourceData::New(other.into()));
    assert_eq!((first(5, 5), second(5, 5)), (RED, [0; 3]));
}

#[test]
fn 찾지_못한_그림은_빈_네모로_보인다() {
    for data in [
        ResourceData::Missing,
        ResourceData::Linked("/etc/passwd".into()),
        ResourceData::New(b"??".to_vec().into()),
    ] {
        let at = drawn(picture(|_| {}), data);
        assert_ne!(at(40, 40), WHITE, "가운데를 지나는 대각선");
        assert_eq!(at(40, 10), WHITE);
    }
}

/// 한글 PDF의 결재 문서에서 `binaryItemIDRef`가 빈 그림 자리는 비어 있다.
#[test]
fn 그림을_정하지_않은_자리는_비워_둔다() {
    let at = drawn(picture(|own| own.image = None), new_picture());
    assert!((0..100).all(|step| at(step, step) == WHITE));
}

fn filled(mode: u8) -> Shape {
    Shape {
        kind: ShapeKind::Rectangle {
            corners: [point(0, 0), point(8000, 0), point(8000, 8000), point(0, 8000)],
            roundness: 0,
        },
        original: Size {
            width: HwpUnit(8000),
            height: HwpUnit(8000),
        },
        fill: Fill {
            image: Some(ImageFill {
                image: image(),
                alpha: 0,
                mode,
            }),
            ..Fill::default()
        },
        ..Shape::default()
    }
}

#[test]
fn 면을_그림으로_채운다() {
    // 5: 크기에 맞추기
    let fit = drawn(filled(5), new_picture());
    assert_eq!(
        (fit(5, 5), fit(75, 5), fit(5, 75), fit(90, 5)),
        (RED, GREEN, BLUE, WHITE)
    );
    // 11: 왼쪽 아래에 한 장. 두 화소는 150(1.5점)이라 위쪽은 빈다.
    let corner = drawn(filled(11), new_picture());
    assert_eq!((corner(5, 5), corner(40, 79)), (WHITE, WHITE));
    assert_ne!(corner(0, 79), WHITE);
    // 6: 가운데. 면보다 큰 그림은 면에 맞춰 줄어든다.
    let center = drawn(filled(6), ResourceData::New(four_colors().into()));
    assert_eq!(center(5, 5), WHITE);
    assert_ne!(center(39, 39), WHITE);
    // 0: 바둑판. 어디에도 빈 곳이 없다.
    let tiled = drawn(filled(0), new_picture());
    assert!((0..79).all(|at| tiled(at, at) != WHITE && tiled(at, 78 - at) != WHITE));
    // 1: 위쪽 한 줄만
    let top = drawn(filled(1), new_picture());
    assert_ne!(top(60, 0), WHITE);
    assert_eq!(top(60, 40), WHITE);
}

#[test]
fn 수식의_글자도_놓인_자리와_함께_나온다() {
    let equation = Equation {
        script: "a over b".into(),
        size: HwpUnit(1000),
        color: doocom_geom::color::Color::BLACK,
        baseline: 50,
        whole_line: false,
        version: String::new(),
        font: String::new(),
    };
    let data = new_picture();
    let pages = page_with(Object::Equation(equation), &data);
    let mut painter = Painter::new(&Fonts::installed().unwrap());
    let own = painter.letters(pages.iter().next().unwrap(), &One(data));
    let [above, below] = &own[..] else { panic!("{own:?}") };
    // 분자는 분모의 위에 있고 둘 다 개체의 네모(0~8000) 안에 있다. 글자의 크기는 수식의 크기다.
    assert_eq!((above.character, below.character), ('a', 'b'));
    assert!(
        0.0 < above.y && above.y + 500.0 < below.y && below.y < 8000.0,
        "{own:?}"
    );
    assert!((above.size - 1000.0).abs() < 1.0, "{own:?}");
    assert!(!above.in_picture);
}

/// 수식 `script`의 글자마다의 자리. 크기는 900이고 네모의 높이는 8000이다.
fn equation_letters(script: &str, baseline: i16, as_character: bool) -> Vec<doocom_paint::Letter> {
    let equation = Equation {
        script: script.into(),
        size: HwpUnit(900),
        color: doocom_geom::color::Color::BLACK,
        baseline,
        whole_line: false,
        version: String::new(),
        font: "HYhwpEQ".into(),
    };
    let data = new_picture();
    let pages = placed(Object::Equation(equation), &data, as_character);
    let mut painter = Painter::new(&Fonts::installed().unwrap());
    painter.letters(pages.iter().next().unwrap(), &One(data))
}

#[test]
fn 줄_안의_수식은_적힌_기준선이_줄의_기준선에_온다() {
    // 한글의 PDF에서 줄 안에 놓인 수식의 글자는 네모의 (85% - 적힌 기준선)만큼 내려와 있고, 떠 있는 수식은 네모의 위에 그대로 있다.
    let y = |baseline, as_character| equation_letters("x", baseline, as_character)[0].y;
    assert!((y(50, true) - y(85, true) - 0.35 * 8000.0).abs() < 1.0);
    assert!((y(50, false) - y(85, false)).abs() < 1.0);
}

#[test]
fn 수식의_글자는_한글의_글꼴이_없어도_한글과_같은_자리에_놓인다() {
    // 한글이 저장한 '1`'의 너비 562에서 숫자는 450이고, '=1'의 1314에서 '='과 그 뒤의 간격은 864다. 앞의 간격은 189다.
    let own = equation_letters("1=1", 85, false);
    let [one, _, two] = &own[..] else { panic!("{own:?}") };
    assert!((two.x - one.x - (450.0 + 189.0 + 864.0)).abs() < 1.0, "{own:?}");
    // 네모(8000)가 훨씬 커도 늘이지 않는다.
    assert!((one.size - 900.0).abs() < 1.0);
}

/// 200×100 단위(1인치에 1440)의 WMF. 왼쪽 위 4분의 1에 빨간 네모가 있다.
fn quarter_metafile() -> Vec<u8> {
    let mut body = vec![];
    let mut record = |function: u16, params: &[i16]| {
        body.extend((3 + params.len() as u32).to_le_bytes());
        body.extend(function.to_le_bytes());
        params.iter().for_each(|own| body.extend(own.to_le_bytes()));
    };
    // 빨간 붓(COLORREF 0x000000FF)과 선 없는 펜을 만들어 쥐고, 아래·오른쪽·위·왼쪽 차례로 네모를 그린다.
    record(0x02FC, &[0, 0x00FF, 0, 0]);
    record(0x02FA, &[5, 0, 0, 0, 0]);
    record(0x012D, &[0]);
    record(0x012D, &[1]);
    record(0x041B, &[50, 100, 0, 0]);
    record(0, &[]);
    let mut out = 0x9AC6_CDD7u32.to_le_bytes().to_vec();
    for own in [0i16, 0, 0, 200, 100, 1440, 0, 0, 0] {
        out.extend(own.to_le_bytes());
    }
    for own in [1u16, 9, 0x0300] {
        out.extend(own.to_le_bytes());
    }
    out.extend((9 + body.len() as u32 / 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(20u32.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out.extend(body);
    out
}

#[test]
fn 옛_그림은_제_비율의_흰_바탕_png가_된다() {
    let mut painter = Painter::new(&Fonts::installed().unwrap());
    let png = painter.metafile_png(&quarter_metafile()).unwrap();
    let size = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    let (width, height) = (size(16), size(20));
    assert_eq!(
        (width >= 1000, width),
        (true, height * 2),
        "작게 적어 둔 그림도 흐리지 않게 크게 만든다"
    );
    // 만든 PNG를 도로 한 쪽에 가득 놓아 색을 본다.
    let at = drawn(picture(|_| {}), ResourceData::New(png.into()));
    assert_eq!(
        [at(20, 20), at(60, 20), at(20, 60), at(60, 60)],
        [RED, WHITE, WHITE, WHITE]
    );
    assert!(painter.metafile_png(&four_colors()).is_none());
}
