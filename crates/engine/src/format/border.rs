//! 테두리와 배경. 문단, 글자, 칸이 함께 쓴다.

use super::{
    names::LineKind,
    value::{Color, OrNone},
};
use doocom_model::style::{Border, BorderFill, Fill, Hatch, SolidFill};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 명세의 굵기 번호 차례
const WIDTHS: [&str; 16] = [
    "0.1mm", "0.12mm", "0.15mm", "0.2mm", "0.25mm", "0.3mm", "0.4mm", "0.5mm", "0.6mm", "0.7mm", "1mm", "1.5mm", "2mm",
    "3mm", "4mm", "5mm",
];

/// 선의 굵기. 한글이 고르게 하는 값만 쓸 수 있다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String", extend("enum" = WIDTHS))]
pub struct LineWidth(u8);

impl TryFrom<String> for LineWidth {
    type Error = String;
    fn try_from(text: String) -> Result<Self, String> {
        let at = WIDTHS.iter().position(|own| *own == text);
        at.map(|at| LineWidth(at as u8))
            .ok_or_else(|| format!("선의 굵기 `{text}`는 없다. 쓸 수 있는 값: {}", WIDTHS.join(", ")))
    }
}

impl From<LineWidth> for String {
    fn from(own: LineWidth) -> String {
        WIDTHS[usize::from(own.0).min(WIDTHS.len() - 1)].to_owned()
    }
}

/// 선 하나. 적지 않은 것은 지금 값을 두고, 선이 없던 곳이면 0.12mm 검은 실선에서 시작한다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LineFormat {
    pub kind: Option<LineKind>,
    pub width: Option<LineWidth>,
    pub color: Option<Color>,
}

/// 한글이 새 표에 긋는 선. 개발용 문서의 칸 57,157개 가운데 가장 흔한 선이다.
pub const PLAIN: Border = Border {
    kind: doocom_model::style::LineKind::Solid,
    width: 1,
    color: doocom_geom::color::Color::BLACK,
};

impl LineFormat {
    pub fn of(own: Border) -> Self {
        LineFormat {
            kind: Some(own.kind.into()),
            width: Some(LineWidth(own.width)),
            color: Some(Color(own.color)),
        }
    }

    pub fn over(self, now: Option<Border>) -> Border {
        let now = now.unwrap_or(PLAIN);
        Border {
            kind: self.kind.map_or(now.kind, Into::into),
            width: self.width.map_or(now.width, |own| own.0),
            color: self.color.map_or(now.color, |own| own.0),
        }
    }
}

/// 네 변의 선과 배경색
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BorderFormat {
    pub left: Option<OrNone<LineFormat>>,
    pub right: Option<OrNone<LineFormat>>,
    pub top: Option<OrNone<LineFormat>>,
    pub bottom: Option<OrNone<LineFormat>>,
    /// 배경색. 그러데이션이나 그림이 있었으면 이 색으로 바뀐다.
    pub fill: Option<OrNone<Color>>,
}

pub fn line(own: Option<Border>) -> Option<OrNone<LineFormat>> {
    Some(own.map(LineFormat::of).into())
}

impl BorderFormat {
    pub fn of(own: &BorderFill) -> Self {
        BorderFormat {
            left: line(own.left),
            right: line(own.right),
            top: line(own.top),
            bottom: line(own.bottom),
            fill: fill_color(&own.fill),
        }
    }

    pub fn apply(&self, own: &mut BorderFill) {
        let sides = [
            (self.left, &mut own.left),
            (self.right, &mut own.right),
            (self.top, &mut own.top),
            (self.bottom, &mut own.bottom),
        ];
        for (given, side) in sides {
            if let Some(given) = given {
                *side = given.into_option().map(|line| line.over(*side));
            }
        }
        if let Some(color) = self.fill {
            set_fill_color(&mut own.fill, color);
        }
    }
}

/// 배경의 무늬. 명세의 무늬 번호 차례다: 가로줄, 세로줄, 내리는 빗금, 오르는 빗금, 십자, 빗금 십자
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HatchKind {
    Horizontal,
    Vertical,
    BackSlash,
    Slash,
    Cross,
    CrossDiagonal,
}

const HATCHES: [HatchKind; 6] = [
    HatchKind::Horizontal,
    HatchKind::Vertical,
    HatchKind::BackSlash,
    HatchKind::Slash,
    HatchKind::Cross,
    HatchKind::CrossDiagonal,
];

/// 배경의 무늬
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HatchFormat {
    pub kind: HatchKind,
    /// 무늬의 색. 적지 않으면 검정이다.
    pub color: Option<Color>,
}

pub fn hatch(own: &Fill) -> OrNone<HatchFormat> {
    let own = own.solid.and_then(|own| own.hatch);
    let own = own.and_then(|own| {
        Some(HatchFormat {
            kind: *HATCHES.get(usize::from(own.pattern).checked_sub(1)?)?,
            color: Some(Color(own.color)),
        })
    });
    own.into()
}

pub fn set_hatch(own: &mut Fill, given: OrNone<HatchFormat>) {
    if hatch(own) == given {
        return;
    }
    let pattern = |kind: HatchKind| HATCHES.iter().position(|own| *own == kind).map_or(0, |at| at as u8 + 1);
    let new = given.into_option().map(|given| Hatch {
        pattern: pattern(given.kind),
        color: given.color.map_or(doocom_geom::color::Color::BLACK, |own| own.0),
    });
    let now = own.solid.unwrap_or(SolidFill {
        color: None,
        hatch: None,
        alpha: 0,
    });
    let solid = SolidFill { hatch: new, ..now };
    own.solid = (solid.color.is_some() || solid.hatch.is_some()).then_some(solid);
}

/// 배경을 색 하나로 적은 것. 그러데이션이나 그림처럼 색 하나로 나타내지 못하면 적지 않는다. "none"이라고 하면 배경이 없다는 말이 된다.
pub fn fill_color(own: &Fill) -> Option<OrNone<Color>> {
    let plain = own.gradient.is_none() && own.image.is_none();
    let color = own.solid.and_then(|solid| solid.color);
    plain.then(|| color.map(Color).into())
}

/// 이미 그 색이면 무늬와 투명도까지 그대로 둔다.
pub fn set_fill_color(own: &mut Fill, color: OrNone<Color>) {
    if fill_color(own) == Some(color) {
        return;
    }
    let hatch = own.solid.and_then(|own| own.hatch);
    let color = color.into_option().map(|own| own.0);
    // 무늬는 배경색과 따로 고르는 것이라 남긴다.
    *own = Fill {
        solid: (color.is_some() || hatch.is_some()).then_some(SolidFill { color, hatch, alpha: 0 }),
        ..Fill::default()
    };
}
