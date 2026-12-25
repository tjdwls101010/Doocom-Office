//! 글상자와 기본 도형

use super::{
    object::{LEAST, after},
    picture::{new_shape, shape_control},
    table::{first_of, paragraphs_of_text, place_as, plain_paragraph},
};
use crate::{
    address::{Address, ObjectAddress},
    format::{
        border::set_fill_color,
        object::{PLAIN_LINE, ShapeFormat, sides},
        value::Length,
    },
    registry::{Command, CommandError, Context},
    target::bad_object,
};
use doocom_geom::{color::Color, unit::HwpUnit};
use doocom_model::{
    object::{ArcKind, Object, Point, Shape, ShapeKind, Size, TextBox},
    paragraph::{List, ListRole},
    position::Position,
    step::Side,
    style::{Fill, SolidFill, Wrap},
    table::{CellAlignment, TextDirection},
};
use schemars::JsonSchema;
use serde::Deserialize;

/// 도형의 종류
#[derive(Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Kind {
    /// 글상자
    TextBox,
    /// 직사각형
    Rectangle,
    /// 타원
    Ellipse,
    /// 직선: 왼쪽 위에서 오른쪽 아래로
    Line,
    /// 호: 왼쪽 위에서 오른쪽 아래로 휘는 4분의 1 타원
    Arc,
}

/// 도형 넣기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Insert {
    /// 넣을 자리. 글자 자리를 적지 않으면 문단 끝이다.
    at: Address,
    /// 도형의 종류
    kind: Kind,
    /// 너비. 직선은 0pt면 세로 선이다.
    width: Length,
    /// 높이. 직선은 0pt면 가로 선이다.
    height: Length,
    /// 글상자에 넣을 글. 줄바꿈(\n)마다 새 문단이 된다.
    text: Option<String>,
    /// 글자처럼 취급. 적지 않으면 그렇게 한다.
    as_character: Option<bool>,
}

impl Command for Insert {
    const ID: &'static str = "shape.insert";
    const TITLE: &'static str = "글상자·도형 넣기";
    const DESCRIPTION: &'static str = "글상자나 기본 도형을 글자처럼 취급하는 개체로 넣는다. 0.12mm 검은 선이고, 글상자·직사각형·타원은 흰색으로 채운다. 모양은 `shape.format`, 배치는 `object.format`으로 바꾼다.";
    const EXAMPLE: &'static str =
        r#"{"at": "s1/p2", "kind": "text_box", "width": "50pt", "height": "30pt", "text": "안내"}"#;
    const FAILURES: &'static [&'static str] = &[
        "너비나 높이가 너무 작으면 실패하고, 얼마부터인지 말한다.",
        "`kind`가 `text_box`가 아닌데 `text`를 적으면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = context.resolve(&self.at, Side::After, |length| length)?;
        let at = context.draft.open(at);
        let size = Size {
            width: self.width.0,
            height: self.height.0,
        };
        let (width, height) = (size.width, size.height);
        let line = self.kind == Kind::Line;
        let least = if line { HwpUnit::ZERO } else { LEAST };
        if width < least || height < least || line && width.max(height) < LEAST {
            return Err(CommandError::BadParams(format!(
                "{}pt × {}pt는 너무 작다. 너비와 높이는 {}pt부터이고, 직선만 하나가 0일 수 있다",
                width.to_points(),
                height.to_points(),
                LEAST.to_points()
            )));
        }
        if self.text.is_some() && self.kind != Kind::TextBox {
            return Err(CommandError::BadParams(
                "`text`는 `kind`가 `text_box`일 때만 적는다".into(),
            ));
        }
        let point = |x: HwpUnit, y: HwpUnit| Point { x, y };
        let zero = HwpUnit::ZERO;
        let half = |length: HwpUnit| HwpUnit(length.0 / 2);
        let kind = match self.kind {
            Kind::TextBox | Kind::Rectangle => ShapeKind::Rectangle {
                corners: [
                    point(zero, zero),
                    point(width, zero),
                    point(width, height),
                    point(zero, height),
                ],
                roundness: 0,
            },
            Kind::Ellipse => ShapeKind::Ellipse {
                center: point(half(width), half(height)),
                axes: [point(width, half(height)), point(half(width), height)],
                arc: None,
            },
            Kind::Line => ShapeKind::Line {
                start: point(zero, zero),
                end: point(width, height),
                reversed: false,
            },
            Kind::Arc => ShapeKind::Arc {
                kind: ArcKind::Open,
                center: point(zero, height),
                axes: [point(zero, zero), point(width, height)],
            },
        };
        let white = Color {
            red: 255,
            green: 255,
            blue: 255,
        };
        let solid = SolidFill {
            color: Some(white),
            hatch: None,
            alpha: 0,
        };
        let filled = matches!(self.kind, Kind::TextBox | Kind::Rectangle | Kind::Ellipse);
        let has_text = self.kind == Kind::TextBox;
        let shape = Shape {
            kind,
            line: Some(PLAIN_LINE),
            fill: Fill {
                solid: filled.then_some(solid),
                ..Fill::default()
            },
            text: has_text.then(|| TextBox {
                list: Some(0),
                margin: TextBox::MARGIN,
                width: (width - TextBox::MARGIN.left - TextBox::MARGIN.right).max(zero),
                vertical_alignment: CellAlignment::Center,
                direction: TextDirection::Horizontal,
                wrap: Wrap::Break,
            }),
            ..new_shape(&context.draft.document, size, size)
        };
        let mut control = shape_control(shape, size);
        place_as(&mut control, self.as_character);
        if has_text {
            let blank = plain_paragraph(&context.draft.document, &at.path);
            control.lists.push(List {
                role: ListRole::TextBox,
                paragraphs: paragraphs_of_text(&blank, &self.text.unwrap_or_default()),
            });
        }
        let end = context
            .draft
            .insert_control(&at, control)
            .map_err(CommandError::Refused)?;
        Ok(if has_text { first_of(&at, 0) } else { end })
    }
}

/// 도형 모양
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Format {
    /// 도형이나 글상자나 그림
    object: ObjectAddress,
    /// 바꿀 것만 적는다.
    set: ShapeFormat,
}

impl Command for Format {
    const ID: &'static str = "shape.format";
    const TITLE: &'static str = "도형 모양";
    const DESCRIPTION: &'static str =
        "도형의 선, 채우기, 모서리와 글상자의 안 여백, 세로 정렬을 바꾼다. 그림에서는 테두리 선만 바꿀 수 있다.";
    const EXAMPLE: &'static str = r##"{"object": "s1/p5/o2", "set": {"line": {"color": "#0000FF", "width": "1mm"}, "fill": "#FFFFCC", "roundness": 20}}"##;
    const FAILURES: &'static [&'static str] =
        &["도형이나 그림이 아니면 실패한다. 칸의 배경은 `cell.format`, 테두리는 `cell.border`로 바꾼다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = context.object(&self.object)?;
        let object = context.draft.control(&at).and_then(|own| own.object.as_deref());
        let Some(Object::Shape(shape)) = object else {
            return Err(bad_object(&self.object, "도형이나 그림이 아니다".into()));
        };
        let mut own = shape.clone();
        let refuse = |what: &str| Err(bad_object(&self.object, what.into()));
        if let Some(line) = self.set.line {
            let now = own.line;
            let line = line.into_option().map(|line| line.over(now)).transpose();
            own.line = line.map_err(CommandError::BadParams)?;
        }
        if let Some(color) = self.set.fill {
            if !matches!(
                own.kind,
                ShapeKind::Rectangle { .. }
                    | ShapeKind::Ellipse { .. }
                    | ShapeKind::Arc { .. }
                    | ShapeKind::Polygon(_)
                    | ShapeKind::Curve { .. }
            ) {
                return refuse("안을 채울 수 있는 도형이 아니다");
            }
            set_fill_color(&mut own.fill, color);
        }
        if let Some(given) = self.set.roundness {
            let ShapeKind::Rectangle { roundness, .. } = &mut own.kind else {
                return refuse("사각형이 아니라 모서리를 둥글게 할 수 없다");
            };
            *roundness = given.0 as u8;
        }
        if self.set.padding.is_some() || self.set.vertical_alignment.is_some() {
            let Some(text) = &mut own.text else {
                return refuse("글상자가 아니라 안 여백과 세로 정렬이 없다");
            };
            if let Some(padding) = &self.set.padding {
                let before = text.margin;
                text.margin = sides(padding, before).map_err(CommandError::BadParams)?;
                let grown = before.left + before.right - text.margin.left - text.margin.right;
                text.width = (text.width + grown).max(HwpUnit::ZERO);
            }
            text.vertical_alignment = self.set.vertical_alignment.map_or(text.vertical_alignment, Into::into);
        }
        context
            .draft
            .edit_control(&at, |control| control.object = Some(Box::new(Object::Shape(own))));
        Ok(after(&at))
    }
}
