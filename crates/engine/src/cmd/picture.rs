//! 그림을 넣고 자르는 명령

use super::{
    object::{add_caption, after, caption_text, size_of},
    table::place_as,
};
use crate::{
    address::{Address, ObjectAddress},
    format::{
        names::ImageEffect as Effect,
        value::{Length, Within},
    },
    registry::{Command, CommandError, Context},
    target::{bad_object, room},
};
use crate::{files::unread, quote::quoted};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    document::Document,
    frame::{Extent, Frame, TextWrap},
    number::NumberKind,
    object::{Crop, Flip, Matrix, Object, Picture, Placing, Point, Shape, ShapeKind, Size, Step},
    paragraph::{Control, ControlKind},
    position::{ParagraphPath, Position},
    resource::{Resource, ResourceData},
    save,
    step::Side,
    style::{Image, ImageEffect, ResourceId},
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::path::PathBuf;

/// 그림 넣기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Insert {
    /// 넣을 자리. 글자 자리를 적지 않으면 문단 끝이다.
    at: Address,
    /// 그림 파일의 경로. `data`와 둘 가운데 하나만 적는다.
    #[schemars(extend("x-file" = true))]
    file: Option<PathBuf>,
    /// 그림 파일의 내용을 base64로 적은 글
    data: Option<String>,
    /// 너비. 높이만 적으면 비율을 지켜 정한다. 둘 다 적지 않으면 그림의 원래 크기고, 글이 놓이는 너비를 넘으면 거기에 맞춘다.
    width: Option<Length>,
    /// 높이
    height: Option<Length>,
    /// `width`와 `height`를 적지 않았을 때 글이 놓이는 너비를 넘으면 줄인다. 적지 않으면 줄인다.
    fit: Option<bool>,
    /// 글자처럼 취급. 적지 않으면 그렇게 한다.
    as_character: Option<bool>,
    /// 그림 아래에 달 캡션의 글. 번호(`그림 1`)는 저절로 앞에 붙는다.
    caption: Option<String>,
}

impl Command for Insert {
    const ID: &'static str = "picture.insert";
    const TITLE: &'static str = "그림 넣기";
    const DESCRIPTION: &'static str =
        "PNG, JPEG, GIF, BMP 그림을 글자처럼 취급하는 개체로 넣는다. 그림은 문서 안에 저장된다.";
    const EXAMPLE: &'static str = r#"{"at": "s1/p2", "data": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==", "width": "30mm"}"#;
    const FAILURES: &'static [&'static str] = &[
        "그림 파일이 없으면 실패하고, 어디에서 찾았는지 말한다. 상대 경로는 스크립트 파일이 있는 폴더가 기준이다.",
        "PNG, JPEG, GIF, BMP가 아니면 실패한다.",
        "`file`과 `data`를 함께 적거나 둘 다 적지 않으면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = context.resolve(&self.at, Side::After, |length| length)?;
        let at = context.draft.open(at);
        let bytes = match (&self.file, &self.data) {
            (Some(file), None) => std::fs::read(file).map_err(|error| {
                CommandError::Refused(format!(
                    "그림 {}을 읽을 수 없다: {}",
                    quoted(file.display()),
                    unread(&error)
                ))
            })?,
            (None, Some(data)) => STANDARD
                .decode(data)
                .map_err(|_| CommandError::BadParams("`data`가 base64가 아니다".into()))?,
            _ => {
                return Err(CommandError::BadParams(
                    "`file`과 `data` 가운데 하나만 적어야 한다".into(),
                ));
            }
        };
        let fit = self.fit.unwrap_or(true);
        let mut control = picture(context, &at.path, bytes, (self.width, self.height), fit)?;
        place_as(&mut control, self.as_character);
        if let Some(text) = &self.caption {
            let paragraphs = caption_text(&context.draft.document, &at, NumberKind::Figure, text);
            add_caption(&mut control, paragraphs);
        }
        context
            .draft
            .insert_control(&at, control)
            .map_err(CommandError::Refused)
    }
}

/// 규칙 "그림의 화소": 원래 크기가 적혀 있지 않은 그림의 한 화소는 75(96dpi)다.
const PIXEL: i64 = 75;

/// 그림 하나를 문서에 더하고, 그것을 보여 주는 개체를 만든다.
pub fn picture(
    context: &mut Context<'_>,
    path: &ParagraphPath,
    bytes: Vec<u8>,
    (width, height): (Option<Length>, Option<Length>),
    fit: bool,
) -> Result<Control, CommandError> {
    let extension = match imagesize::image_type(&bytes) {
        Ok(imagesize::ImageType::Png) => "png",
        Ok(imagesize::ImageType::Jpeg) => "jpg",
        Ok(imagesize::ImageType::Gif) => "gif",
        Ok(imagesize::ImageType::Bmp) => "bmp",
        _ => return Err(CommandError::BadParams("PNG, JPEG, GIF, BMP 그림이 아니다".into())),
    };
    let pixels = imagesize::blob_size(&bytes)
        .map_err(|error| CommandError::BadParams(format!("그림의 크기를 읽을 수 없다: {error}")))?;
    let natural = |pixels: usize| {
        let own = i64::try_from(pixels).unwrap_or(i64::MAX).saturating_mul(PIXEL);
        HwpUnit(own.clamp(1, 100_000_000) as i32)
    };
    let source = Size {
        width: natural(pixels.width),
        height: natural(pixels.height),
    };
    // 사진기는 돌려 찍은 사진을 누인 채로 두고 방향만 적는다. 한글은 그것을 보지 않으므로 여기서 돌려 놓아야 어디서나 바로 보인다.
    let (degrees, flip) = upright(&bytes);
    let is_lying = degrees % 180 != 0;
    let seen = if is_lying { across(source) } else { source };
    let room = if fit {
        room(&context.draft.document, path)
    } else {
        HwpUnit(i32::MAX)
    };
    let whole = placed(seen, width, height, room)?;
    let size = if is_lying { across(whole) } else { whole };
    let resource = add(&mut context.draft.document, extension, bytes);
    let point = |x, y| Point { x, y };
    let zero = HwpUnit::ZERO;
    let own = Picture {
        image: Some(Image {
            resource,
            brightness: 0,
            contrast: 0,
            effect: ImageEffect::Original,
        }),
        corners: [
            point(zero, zero),
            point(source.width, zero),
            point(source.width, source.height),
            point(zero, source.height),
        ],
        crop: Crop::new(zero, zero, source.width, source.height),
        source: Some(source),
        ..Picture::default()
    };
    let shape = Shape {
        kind: ShapeKind::Picture(Box::new(own)),
        ..new_shape(&context.draft.document, source, size)
    };
    let turned = shape
        .turned(size, degrees, flip)
        .filter(|_| (degrees, flip) != (0, Flip::default()));
    let (shape, size) = turned.unwrap_or((shape, size));
    Ok(shape_control(shape, size))
}

fn across(own: Size) -> Size {
    Size {
        width: own.height,
        height: own.width,
    }
}

/// JPEG에 적힌 방향(EXIF 0x0112)대로 바로 세우려면 어떻게 뒤집은 다음 시계 방향으로 몇 도 돌려야 하는가. 적혀 있지 않으면 그대로다.
fn upright(bytes: &[u8]) -> (i32, Flip) {
    let mirrored = Flip {
        horizontal: true,
        vertical: false,
    };
    match orientation(bytes) {
        Some(2) => (0, mirrored),
        Some(3) => (180, Flip::default()),
        Some(4) => (180, mirrored),
        Some(5) => (270, mirrored),
        Some(6) => (90, Flip::default()),
        Some(7) => (90, mirrored),
        Some(8) => (270, Flip::default()),
        _ => (0, Flip::default()),
    }
}

fn orientation(bytes: &[u8]) -> Option<u16> {
    let mut rest = bytes.strip_prefix(&[0xFF, 0xD8])?;
    // 조각마다 표시(FF xx)와, 자기까지 센 길이가 있다. 그림의 내용(DA)이 시작되면 더 없다.
    let tiff = loop {
        let [0xFF, mark, high, low, ..] = *rest else {
            return None;
        };
        let own = rest.get(4..2 + usize::from(u16::from_be_bytes([high, low])))?;
        match own.strip_prefix(b"Exif\0\0") {
            Some(tiff) if mark == 0xE1 => break tiff,
            _ if mark == 0xDA => return None,
            _ => rest = &rest[4 + own.len()..],
        }
    };
    let little = tiff.starts_with(b"II");
    let short = |at: usize| {
        let own = [*tiff.get(at)?, *tiff.get(at + 1)?];
        Some(if little {
            u16::from_le_bytes(own)
        } else {
            u16::from_be_bytes(own)
        })
    };
    let (low, high) = if little { (4, 6) } else { (6, 4) };
    let first = usize::from(short(low)?) | usize::from(short(high)?) << 16;
    let entries = (0..usize::from(short(first)?)).map(|index| first + 2 + index * 12);
    entries
        .into_iter()
        .find(|at| short(*at) == Some(0x0112))
        .and_then(|at| short(at + 8))
}

/// 만들 때의 크기가 `original`이고 `size`로 놓은 도형의 뼈대. 행렬이 항등이면 그릴 때 `size`로 늘어난다. 한글은 항등이어도 늘이기와 돌리기의 짝 하나를 적는다.
pub fn new_shape(document: &Document, original: Size, size: Size) -> Shape {
    let mut used: Vec<u32> = vec![0];
    for (_, paragraph) in document.every_paragraph() {
        for (_, control) in paragraph.controls() {
            if let Some(Object::Shape(own)) = control.object.as_deref() {
                used.push(own.id);
            }
        }
    }
    let highest = used.iter().max().copied().unwrap_or(0);
    let free = || (1..).find(|id| !used.contains(id)).unwrap_or(0);
    let half = |length: HwpUnit| HwpUnit(length.0 / 2);
    Shape {
        id: highest.checked_add(1).unwrap_or_else(free),
        original,
        current: size,
        rotation: doocom_model::object::Rotation {
            degrees: 0,
            center: Point {
                x: half(size.width),
                y: half(size.height),
            },
            ..Default::default()
        },
        placing: Placing::new(Matrix::default(), vec![Step::default()]).unwrap_or_default(),
        ..Shape::default()
    }
}

/// 글자처럼 취급하는 개체. 개발용 hwpx의 그림 1,154개 가운데 가장 흔한 배치다.
pub fn shape_control(shape: Shape, size: Size) -> Control {
    let frame = Frame {
        width: Extent::Length(size.width),
        height: Extent::Length(size.height),
        as_character: true,
        wrap: TextWrap::TopAndBottom,
        keep_in_page: true,
        numbering: Some(NumberKind::Figure),
        ..Frame::default()
    };
    Control {
        kind: ControlKind::Shape,
        pair: None,
        source: None,
        lists: vec![],
        table: None,
        frame: Some(Box::new(frame)),
        object: Some(Box::new(Object::Shape(shape))),
        setting: None,
    }
}

fn placed(source: Size, width: Option<Length>, height: Option<Length>, room: HwpUnit) -> Result<Size, CommandError> {
    let along = |given: HwpUnit, own: HwpUnit, other: HwpUnit| {
        let own = i64::from(other.0) * i64::from(given.0) / i64::from(own.0.max(1));
        HwpUnit(own.clamp(1, 1_000_000) as i32)
    };
    let size = match (width, height) {
        (Some(width), Some(height)) => (width.0, height.0),
        (Some(width), None) => (width.0, along(width.0, source.width, source.height)),
        (None, Some(height)) => (along(height.0, source.height, source.width), height.0),
        (None, None) if source.width > room => (room, along(room, source.width, source.height)),
        (None, None) => (source.width, source.height),
    };
    if size.0 <= HwpUnit::ZERO || size.1 <= HwpUnit::ZERO {
        return Err(CommandError::BadParams("그림의 너비와 높이는 0보다 커야 한다".into()));
    }
    Ok(Size {
        width: size.0,
        height: size.1,
    })
}

/// 같은 그림이 이미 있으면 그것을 쓴다.
fn add(document: &mut Document, extension: &str, bytes: Vec<u8>) -> ResourceId {
    let same = |own: &Resource| matches!(&own.data, ResourceData::New(known) if **known == *bytes);
    if let Some(at) = document.resources.as_slice().iter().position(same) {
        return ResourceId(at as u32 + 1);
    }
    let own = Resource {
        extension: extension.to_owned(),
        data: ResourceData::New(bytes.into()),
    };
    save::add_resource(document, own)
}

/// 그림 자르기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CropPicture {
    /// 그림
    object: ObjectAddress,
    /// 왼쪽에서 잘라 낼 길이. 그림의 원래 크기에서 재고, 적지 않으면 지금 값이다. 모두 0pt면 자르지 않은 그림으로 돌아간다.
    left: Option<Length>,
    /// 오른쪽에서 잘라 낼 길이
    right: Option<Length>,
    /// 위에서 잘라 낼 길이
    top: Option<Length>,
    /// 아래에서 잘라 낼 길이
    bottom: Option<Length>,
    /// 보이는 크기를 지킨다. 적지 않으면 잘라 낸 만큼 작아진다.
    #[serde(default)]
    keep_size: bool,
}

impl Command for CropPicture {
    const ID: &'static str = "picture.crop";
    const TITLE: &'static str = "그림 자르기";
    const DESCRIPTION: &'static str =
        "그림의 네 변에서 보이지 않게 할 길이를 정한다. 그림 자체는 줄지 않아, 나중에 되살릴 수 있다.";
    const EXAMPLE: &'static str = r#"{"object": "s1/p5/o1", "left": "5pt", "top": "2pt"}"#;
    const FAILURES: &'static [&'static str] = &[
        "잘라 낼 길이가 그림을 벗어나거나 음수면 실패하고, 그림의 원래 크기를 말한다.",
        "그림이 아니면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = context.object(&self.object)?;
        let control = context.draft.control(&at).cloned();
        let not_picture = || bad_object(&self.object, "그림이 아니다".into());
        let control = control.ok_or_else(not_picture)?;
        let Some(Object::Shape(shape)) = control.object.as_deref() else {
            return Err(not_picture());
        };
        let ShapeKind::Picture(own) = &shape.kind else {
            return Err(not_picture());
        };
        let source = own.source.ok_or_else(|| {
            bad_object(
                &self.object,
                "그림의 원래 크기가 적혀 있지 않아 자를 수 없다. 그림을 다시 넣는다".into(),
            )
        })?;
        let whole = Crop {
            left: HwpUnit::ZERO,
            top: HwpUnit::ZERO,
            right: source.width,
            bottom: source.height,
        };
        let now = own.crop.unwrap_or(whole);
        let crop = Crop::new(
            self.left.map_or(now.left, |own| own.0),
            self.top.map_or(now.top, |own| own.0),
            self.right.map_or(now.right, |own| source.width - own.0),
            self.bottom.map_or(now.bottom, |own| source.height - own.0),
        );
        let inside = |crop: &Crop| {
            crop.left >= HwpUnit::ZERO
                && crop.top >= HwpUnit::ZERO
                && crop.right <= source.width
                && crop.bottom <= source.height
        };
        let crop = crop.filter(inside).ok_or_else(|| {
            CommandError::BadParams(format!(
                "잘라 낼 길이가 그림을 벗어나거나 남는 것이 없다. 그림의 원래 크기는 {}pt × {}pt이고 음수는 사용할 수 없다",
                source.width.to_points(),
                source.height.to_points()
            ))
        })?;
        let mut picture = own.clone();
        picture.crop = Some(crop);
        let mut shape = Shape {
            kind: ShapeKind::Picture(picture),
            ..shape.clone()
        };
        let mut size = size_of(&control);
        if let Some((width, height)) = size.as_mut().filter(|_| !self.keep_size) {
            let ratio = |now: HwpUnit, before: HwpUnit| f64::from(now.0) / f64::from(before.0.max(1));
            let x = ratio(crop.right - crop.left, now.right - now.left);
            let y = ratio(crop.bottom - crop.top, now.bottom - now.top);
            // 돌린 그림은 보이는 크기를 지킨다. 가로와 세로를 따로 줄이면 일그러진다.
            if let Some(own) = shape.stretched(x, y) {
                shape = own;
                let scaled = |own: HwpUnit, by: f64| HwpUnit((f64::from(own.0) * by).round().max(1.0) as i32);
                (*width, *height) = (scaled(*width, x), scaled(*height, y));
            }
        }
        context.draft.edit_control(&at, |own| {
            own.object = Some(Box::new(Object::Shape(shape)));
            if let (Some(frame), Some((width, height))) = (&mut own.frame, size) {
                (frame.width, frame.height) = (Extent::Length(width), Extent::Length(height));
            }
        });
        Ok(after(&at))
    }
}

/// 그림의 모습. 적은 것만 바뀐다.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PictureFormat {
    /// 밝기(%)
    brightness: Option<Within<-100, 100>>,
    /// 대비(%)
    contrast: Option<Within<-100, 100>>,
    /// 불투명도(%). 100이면 비치지 않는다.
    opacity: Option<Within<0, 100>>,
    /// 그림 효과
    effect: Option<Effect>,
}

/// 그림 속성
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Format {
    /// 그림
    object: ObjectAddress,
    /// 바꿀 것만 적는다.
    set: PictureFormat,
}

impl Command for Format {
    const ID: &'static str = "picture.format";
    const TITLE: &'static str = "그림 속성";
    const DESCRIPTION: &'static str = "그림의 밝기, 대비, 불투명도, 효과를 바꾼다. 그림 자체는 바뀌지 않는다.";
    const EXAMPLE: &'static str =
        r#"{"object": "s1/p5/o1", "set": {"brightness": 10, "opacity": 50, "effect": "grayscale"}}"#;
    const FAILURES: &'static [&'static str] = &["그림이 아니면 실패한다. 도형의 모양은 `shape.format`으로 바꾼다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = context.object(&self.object)?;
        let object = context.draft.control(&at).and_then(|own| own.object.as_deref());
        let mut object = object.cloned();
        let Some(Object::Shape(Shape {
            kind: ShapeKind::Picture(own),
            ..
        })) = &mut object
        else {
            return Err(bad_object(&self.object, "그림이 아니다".into()));
        };
        if let Some(image) = &mut own.image {
            image.brightness = self.set.brightness.map_or(image.brightness, |own| own.0 as i8);
            image.contrast = self.set.contrast.map_or(image.contrast, |own| own.0 as i8);
            image.effect = self.set.effect.map_or(image.effect, Into::into);
        }
        own.alpha = self.set.opacity.map_or(own.alpha, |own| alpha(own.0));
        context.draft.edit_control(&at, |own| own.object = object.map(Box::new));
        Ok(after(&at))
    }
}

/// 투명도 번호는 0이 불투명, 255가 투명이다.
fn alpha(opacity: i32) -> u8 {
    ((100 - opacity) * 255 / 100) as u8
}

pub fn opacity(alpha: u8) -> i32 {
    100 - (i32::from(alpha) * 100 + 127) / 255
}
