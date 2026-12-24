//! 테두리와 배경

use super::{Names, bit, color, color_or_black, color_or_none, color_text, name, value};
use crate::xml::{Attributes, Element, Writer};
use doocom_geom::color::Color;
use doocom_model::style::{
    Border, BorderFill, CenterLine, Diagonal, Fill, Gradient, GradientKind, Hatch, Image, ImageEffect, ImageFill,
    LineKind, ResourceId, SolidFill,
};

/// 테두리·밑줄·취소선·채움선이 함께 쓰는 이름. `NONE`은 선이 없는 것이다.
pub const LINE_KINDS: &Names<LineKind> = &[
    ("SOLID", LineKind::Solid),
    ("DOT", LineKind::Dot),
    ("DASH", LineKind::Dash),
    ("DASH_DOT", LineKind::DashDot),
    ("DASH_DOT_DOT", LineKind::DashDotDot),
    ("LONG_DASH", LineKind::LongDash),
    ("CIRCLE", LineKind::Circle),
    ("DOUBLE_SLIM", LineKind::Double),
    ("SLIM_THICK", LineKind::ThinThick),
    ("THICK_SLIM", LineKind::ThickThin),
    ("SLIM_THICK_SLIM", LineKind::ThinThickThin),
    ("WAVE", LineKind::Wave),
    ("DOUBLEWAVE", LineKind::DoubleWave),
    ("THICK3D", LineKind::Thick3d),
    ("THICKREV3D", LineKind::Thick3dReversed),
    ("3D", LineKind::Thin3d),
    ("REV3D", LineKind::Thin3dReversed),
];

/// 차례가 명세의 굵기 번호다.
const WIDTHS: [&str; 16] = [
    "0.1 mm", "0.12 mm", "0.15 mm", "0.2 mm", "0.25 mm", "0.3 mm", "0.4 mm", "0.5 mm", "0.6 mm", "0.7 mm", "1.0 mm",
    "1.5 mm", "2.0 mm", "3.0 mm", "4.0 mm", "5.0 mm",
];

/// 값은 명세의 세 비트다.
const DIAGONALS: &Names<u8> = &[
    ("NONE", 0b000),
    ("CENTER", 0b010),
    ("CENTER_BELOW", 0b011),
    ("CENTER_ABOVE", 0b110),
    ("ALL", 0b111),
];

const CENTER_LINES: &Names<CenterLine> = &[
    ("NONE", CenterLine::None),
    ("VERTICAL", CenterLine::Vertical),
    ("HORIZONTAL", CenterLine::Horizontal),
    ("CROSS", CenterLine::Cross),
];

/// 값은 명세의 무늬 번호다. 명세에서 3은 `\`, 4는 `/` 모양이라 이름과 반대로 보인다. 이름이 뜻하는 모양이 아니라 한글이 저장하는 차례를 따른다.
const HATCHES: &Names<u8> = &[
    ("HORIZONTAL", 1),
    ("VERTICAL", 2),
    ("SLASH", 3),
    ("BACK_SLASH", 4),
    ("CROSS", 5),
    ("CROSS_DIAGONAL", 6),
];

const GRADIENTS: &Names<GradientKind> = &[
    ("LINEAR", GradientKind::Linear),
    ("RADIAL", GradientKind::Radial),
    ("CONICAL", GradientKind::Conical),
    ("SQUARE", GradientKind::Square),
];

/// 값은 명세의 이미지 채우기 유형 번호다. `FIT`은 공개된 이름 목록에 없지만 옛 한글이 `TOTAL`(크기에 맞추어) 자리에 적는다.
const IMAGE_MODES: &Names<u8> = &[
    ("TILE", 0),
    ("TILE_HORZ_TOP", 1),
    ("TILE_HORZ_BOTTOM", 2),
    ("TILE_VERT_LEFT", 3),
    ("TILE_VERT_RIGHT", 4),
    ("TOTAL", 5),
    ("FIT", 5),
    ("CENTER", 6),
    ("CENTER_TOP", 7),
    ("CENTER_BOTTOM", 8),
    ("LEFT_CENTER", 9),
    ("LEFT_TOP", 10),
    ("LEFT_BOTTOM", 11),
    ("RIGHT_CENTER", 12),
    ("RIGHT_TOP", 13),
    ("RIGHT_BOTTOM", 14),
    ("ZOOM", 15),
];

/// 무늬 효과(`Pattern`)는 이 형식에 이름이 없다.
const IMAGE_EFFECTS: &Names<ImageEffect> = &[
    ("REAL_PIC", ImageEffect::Original),
    ("GRAY_SCALE", ImageEffect::Grayscale),
    ("BLACK_WHITE", ImageEffect::BlackWhite),
];

pub fn read(element: &Element, names: &ResourceNames) -> BorderFill {
    let line = |name: &str| element.child(name).and_then(border);
    let center_line = value(CENTER_LINES, element, "centerLine").unwrap_or_default();
    let diagonal = |name: &str| {
        let mut read = element.child(name).map(diagonal).unwrap_or_default();
        // 중심선은 HWP에서 꺾은선의 비트를 빌려 쓴다. 한글은 중심선을 이 형식으로 적을 때 그 비트를 꺾은선으로도 적는다.
        if center_line != CenterLine::None {
            read.crooked = 0;
        }
        read
    };
    BorderFill {
        left: line("leftBorder"),
        right: line("rightBorder"),
        top: line("topBorder"),
        bottom: line("bottomBorder"),
        diagonal: line("diagonal"),
        slash: diagonal("slash"),
        back_slash: diagonal("backSlash"),
        center_line,
        split_cell_line: element.flag("breakCellSeparateLine"),
        three_d: element.flag("threeD"),
        shadow: element.flag("shadow"),
        fill: element.child("fillBrush").map(|e| fill(e, names)).unwrap_or_default(),
    }
}

pub fn border(element: &Element) -> Option<Border> {
    Some(Border {
        kind: value(LINE_KINDS, element, "type")?,
        width: width(element.attribute("width").unwrap_or_default()),
        color: color_or_black(element, "color"),
    })
}

/// 소수점 아래를 `0.10 mm`처럼 다르게 적은 문서도 있어서 글자가 아니라 길이로 견준다.
fn width(text: &str) -> u8 {
    let millimeters = |text: &str| text.trim_end_matches("mm").trim().parse::<f32>().ok();
    let Some(wanted) = millimeters(text) else { return 0 };
    let distance = |known: &str| millimeters(known).map_or(f32::MAX, |known| (known - wanted).abs());
    let nearest = (0..WIDTHS.len()).min_by(|a, b| distance(WIDTHS[*a]).total_cmp(&distance(WIDTHS[*b])));
    nearest.unwrap_or(0) as u8
}

/// `width`를 거꾸로 한 값
pub fn width_text(width: u8) -> &'static str {
    WIDTHS[usize::from(width).min(WIDTHS.len() - 1)]
}

fn diagonal(element: &Element) -> Diagonal {
    // 옛 문서는 같은 값을 `isCrooked`로 적는다.
    let crooked = if element.attribute("Crooked").is_some() {
        "Crooked"
    } else {
        "isCrooked"
    };
    Diagonal {
        shape: value(DIAGONALS, element, "type").unwrap_or_default(),
        crooked: element.number(crooked),
        reversed: element.flag("isCounter"),
    }
}

pub fn fill(element: &Element, names: &ResourceNames) -> Fill {
    let image = element.child("imgBrush").and_then(|brush| {
        let picture = brush.child("img")?;
        Some(ImageFill {
            image: image(picture, names)?,
            alpha: alpha(picture),
            mode: value(IMAGE_MODES, brush, "mode").unwrap_or_default(),
        })
    });
    Fill {
        solid: element.child("winBrush").and_then(solid),
        gradient: element.child("gradation").map(gradient),
        image,
    }
}

/// 한글은 0에서 255까지의 정수로 적는다. 소수로 적은 것은 1을 다 비치는 것으로 센 값이다.
pub fn alpha(element: &Element) -> u8 {
    let text = element.attribute("alpha").unwrap_or_default();
    let scale = if text.contains('.') { 255.0 } else { 1.0 };
    text.parse::<f32>().map_or(0, |value| (value * scale).round() as u8)
}

/// 바탕색도 무늬도 없으면 채우지 않은 것이다. 한글은 채우지 않은 테두리에도 이런 요소를 남긴다.
fn solid(element: &Element) -> Option<SolidFill> {
    let color = element.attribute("faceColor").and_then(color);
    let hatch = value(HATCHES, element, "hatchStyle").map(|pattern| Hatch {
        pattern,
        color: color_or_black(element, "hatchColor"),
    });
    let alpha = alpha(element);
    (color.is_some() || hatch.is_some()).then_some(SolidFill { color, hatch, alpha })
}

/// 이 형식은 색이 셋 이상이어도 색이 놓이는 곳을 적지 않는다.
fn gradient(element: &Element) -> Gradient {
    let colors = element.elements().filter(|e| e.name == "color");
    Gradient {
        kind: value(GRADIENTS, element, "type").unwrap_or_default(),
        angle: element.number("angle"),
        center_x: element.number("centerX"),
        center_y: element.number("centerY"),
        steps: element.number("step"),
        step_center: element.number("stepCenter"),
        stops: colors.map(|e| (color_or_black(e, "value"), None)).collect(),
        alpha: alpha(element),
    }
}

/// 그림을 가리키는 이름과 `ResourceId`를 잇는다. 이름은 보통 `image3`이지만 정해진 꼴은 없다.
#[derive(Clone, Debug)]
pub enum ResourceNames {
    /// 목록이 없다. 이름에 든 수를 번호로 본다.
    Numbered,
    /// 목차에 적힌 이름들. 첫 이름이 1번이다.
    Listed(Vec<String>),
}

impl ResourceNames {
    /// 목록에 없는 이름이면 그릴 것이 없으므로 `None`이다.
    pub fn id(&self, name: &str) -> Option<ResourceId> {
        match self {
            ResourceNames::Numbered => {
                let digits = name.trim_start_matches(|c: char| !c.is_ascii_digit());
                Some(ResourceId(digits.parse().ok()?))
            }
            ResourceNames::Listed(names) => {
                let at = names.iter().position(|known| known == name)?;
                Some(ResourceId(u32::try_from(at + 1).ok()?))
            }
        }
    }

    /// 다음 번호의 자료에 `before`와 `after` 사이에 번호를 넣은 새 이름을 준다. `taken`은 목록 밖의 다른 것이 이미 쓰는 이름인가다.
    pub fn add(&mut self, before: &str, after: &str, taken: impl Fn(&String) -> bool) -> String {
        let ResourceNames::Listed(names) = self else {
            return String::new();
        };
        // 차트는 목차의 그림과 따로 센다.
        let first = if after.is_empty() { names.len() + 1 } else { 1 };
        let mut candidates = (first..).map(|number| format!("{before}{number}{after}"));
        let name = candidates.find(|name| !taken(name) && !names.contains(name));
        let name = name.unwrap_or_default();
        names.push(name.clone());
        name
    }

    /// 번호의 이름. 목록에 없는 번호면 `None`이다.
    pub fn listed(&self, id: ResourceId) -> Option<&str> {
        match self {
            ResourceNames::Numbered => None,
            ResourceNames::Listed(names) => (id.0 as usize)
                .checked_sub(1)
                .and_then(|at| names.get(at))
                .map(String::as_str),
        }
    }

    pub fn name(&self, id: ResourceId) -> String {
        self.listed(id).map_or_else(|| format!("image{}", id.0), str::to_owned)
    }
}

pub fn image(element: &Element, names: &ResourceNames) -> Option<Image> {
    Some(Image {
        resource: names.id(element.attribute("binaryItemIDRef")?)?,
        brightness: element.number("bright"),
        contrast: element.number("contrast"),
        effect: value(IMAGE_EFFECTS, element, "effect").unwrap_or_default(),
    })
}

pub fn write(writer: &mut Writer, id: usize, fill: &BorderFill, names: &ResourceNames) {
    let center_line = name(CENTER_LINES, &fill.center_line).unwrap_or("NONE");
    let attributes: Attributes<'_> = &[
        ("id", &id),
        ("threeD", &bit(fill.three_d)),
        ("shadow", &bit(fill.shadow)),
        ("centerLine", &center_line),
        ("breakCellSeparateLine", &bit(fill.split_cell_line)),
    ];
    writer.element("hh:borderFill", attributes, |writer| {
        let borrowed = |line: CenterLine, crooked: u8| match fill.center_line {
            CenterLine::None => crooked,
            used => u8::from(used == line || used == CenterLine::Cross),
        };
        let slash = Diagonal {
            crooked: borrowed(CenterLine::Vertical, fill.slash.crooked),
            ..fill.slash
        };
        let back_slash = Diagonal {
            crooked: borrowed(CenterLine::Horizontal, fill.back_slash.crooked),
            ..fill.back_slash
        };
        write_diagonal(writer, "hh:slash", slash);
        write_diagonal(writer, "hh:backSlash", back_slash);
        write_border(writer, "hh:leftBorder", fill.left);
        write_border(writer, "hh:rightBorder", fill.right);
        write_border(writer, "hh:topBorder", fill.top);
        write_border(writer, "hh:bottomBorder", fill.bottom);
        write_border(writer, "hh:diagonal", fill.diagonal);
        write_fill(writer, &fill.fill, names);
    });
}

fn write_diagonal(writer: &mut Writer, tag: &str, diagonal: Diagonal) {
    let shape = name(DIAGONALS, &diagonal.shape).unwrap_or("NONE");
    writer.leaf(
        tag,
        &[
            ("type", &shape),
            ("Crooked", &diagonal.crooked),
            ("isCounter", &bit(diagonal.reversed)),
        ],
    );
}

pub fn write_border(writer: &mut Writer, tag: &str, border: Option<Border>) {
    let kind = border.map_or("NONE", |border| name(LINE_KINDS, &border.kind).unwrap_or("SOLID"));
    let width = width_text(border.map_or(0, |border| border.width));
    let color = border.map_or(Color::BLACK, |border| border.color);
    writer.leaf(
        tag,
        &[("type", &kind), ("width", &width), ("color", &color_text(color))],
    );
}

pub fn write_fill(writer: &mut Writer, fill: &Fill, names: &ResourceNames) {
    if fill.solid.is_none() && fill.gradient.is_none() && fill.image.is_none() {
        return;
    }
    writer.element("hc:fillBrush", &[], |writer| {
        if let Some(solid) = fill.solid {
            write_solid(writer, solid);
        }
        if let Some(gradient) = &fill.gradient {
            write_gradient(writer, gradient);
        }
        if let Some(image) = fill.image {
            let mode = name(IMAGE_MODES, &image.mode).unwrap_or("TILE");
            writer.element("hc:imgBrush", &[("mode", &mode)], |writer| {
                write_image(writer, &names.name(image.image.resource), image.image, image.alpha);
            });
        }
    });
}

fn write_solid(writer: &mut Writer, solid: SolidFill) {
    let face = color_or_none(solid.color);
    let hatch = solid
        .hatch
        .and_then(|hatch| Some((name(HATCHES, &hatch.pattern)?, color_text(hatch.color))));
    match hatch {
        Some((style, color)) => writer.leaf(
            "hc:winBrush",
            &[
                ("faceColor", &face),
                ("hatchColor", &color),
                ("hatchStyle", &style),
                ("alpha", &solid.alpha),
            ],
        ),
        None => writer.leaf(
            "hc:winBrush",
            &[
                ("faceColor", &face),
                ("hatchColor", &color_text(Color::BLACK)),
                ("alpha", &solid.alpha),
            ],
        ),
    }
}

fn write_gradient(writer: &mut Writer, gradient: &Gradient) {
    let kind = name(GRADIENTS, &gradient.kind).unwrap_or("LINEAR");
    let attributes: Attributes<'_> = &[
        ("type", &kind),
        ("angle", &gradient.angle),
        ("centerX", &gradient.center_x),
        ("centerY", &gradient.center_y),
        ("step", &gradient.steps),
        ("colorNum", &gradient.stops.len()),
        ("stepCenter", &gradient.step_center),
        ("alpha", &gradient.alpha),
    ];
    writer.element("hc:gradation", attributes, |writer| {
        for (color, _) in &gradient.stops {
            writer.leaf("hc:color", &[("value", &color_text(*color))]);
        }
    });
}

/// `name`은 그림을 가리키는 이름이다.
pub fn write_image(writer: &mut Writer, name: &str, image: Image, alpha: u8) {
    let effect = super::name(IMAGE_EFFECTS, &image.effect).unwrap_or("REAL_PIC");
    writer.leaf(
        "hc:img",
        &[
            ("binaryItemIDRef", &name),
            ("bright", &image.brightness),
            ("contrast", &image.contrast),
            ("effect", &effect),
            ("alpha", &alpha),
        ],
    );
}
