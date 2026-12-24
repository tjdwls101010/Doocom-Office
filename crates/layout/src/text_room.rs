//! 글상자의 글이 놓이는 자리. 규칙은 `docs/layout-rules.md`의 「글상자의 안쪽」에 있다.

use crate::pages::Frame;
use doocom_geom::{drawing::Point, unit::HwpUnit};
use doocom_model::{
    object::{Object, Shape, ShapeKind, TextBox},
    paragraph::Control,
    style::Wrap,
    table::{CellAlignment, Sides, TextDirection},
};

/// 글상자 하나의 안쪽
#[derive(Clone, Copy, Debug)]
pub(crate) struct TextRoom {
    /// 여백을 뺀, 글이 놓이는 네모. 맨 바깥 개체의 왼쪽 위에서 잰다.
    pub area: Frame,
    pub alignment: CellAlignment,
    pub wrap: Wrap,
    pub direction: TextDirection,
}

impl TextRoom {
    /// `control`의 `list`번째 글이 놓이는 자리. `width`와 `height`는 개체의 크기다.
    pub fn of(control: &Control, list: usize, width: HwpUnit, height: HwpUnit) -> TextRoom {
        let found = match control.object.as_deref() {
            Some(Object::Shape(shape)) => find(shape, list),
            _ => None,
        };
        let whole = Frame {
            left: HwpUnit::ZERO,
            top: HwpUnit::ZERO,
            width,
            height,
        };
        let Some((shape, own, is_child)) = found else {
            return TextRoom {
                area: inside(whole, TextBox::MARGIN),
                alignment: CellAlignment::Top,
                wrap: Wrap::Break,
                direction: TextDirection::Horizontal,
            };
        };
        // 묶음 안의 글상자는 묶음이 아니라 제 네모에 놓인다.
        let area = if is_child { place(shape) } else { whole };
        TextRoom {
            area: inside(area, own.margin),
            alignment: own.vertical_alignment,
            wrap: own.wrap,
            direction: own.direction,
        }
    }

    /// 줄 하나의 너비. 세로로 쓰면 줄이 위에서 아래로 가므로 네모의 높이다.
    pub fn line_width(&self) -> HwpUnit {
        match self.direction {
            TextDirection::Horizontal => self.area.width,
            _ => self.area.height,
        }
    }

    /// 줄들의 높이를 더한 것이 `text`인 글을 정렬에 맞춰 놓은 네모. 세로로 쓰면 눕힌 네모다: 왼쪽 위는 그대로이고 너비가 줄의 길이다.
    ///
    /// 규칙 "세로쓰기": 첫 줄이 오른쪽이고, 글상자의 세로 정렬이 위면 오른쪽에, 아래면 왼쪽에 붙는다.
    pub fn aligned(&self, text: HwpUnit) -> Frame {
        if self.direction != TextDirection::Horizontal {
            let free = (self.area.width - text).max(HwpUnit::ZERO);
            return Frame {
                width: self.area.height,
                height: self.area.width - self.down(free),
                ..self.area
            };
        }
        let free = (self.area.height - text).max(HwpUnit::ZERO);
        let down = self.down(free);
        Frame {
            top: self.area.top + down,
            height: self.area.height - down,
            ..self.area
        }
    }

    fn down(&self, free: HwpUnit) -> HwpUnit {
        match self.alignment {
            CellAlignment::Top => HwpUnit::ZERO,
            CellAlignment::Center => HwpUnit(free.0 / 2),
            CellAlignment::Bottom => free,
        }
    }
}

/// 그 목록을 갖는 도형과, 그것이 묶음 안에 있는가
fn find(shape: &Shape, list: usize) -> Option<(&Shape, &TextBox, bool)> {
    if let Some(own) = shape.text.as_ref().filter(|own| own.list == Some(list)) {
        return Some((shape, own, false));
    }
    let ShapeKind::Group(children) = &shape.kind else {
        return None;
    };
    let mut own = children.iter().filter_map(|child| find(child, list));
    own.next().map(|(shape, own, _)| (shape, own, true))
}

/// 묶음 안의 도형이 차지하는 네모
fn place(shape: &Shape) -> Frame {
    let matrix = shape.placing.whole().transform();
    let (width, height) = (f64::from(shape.original.width.0), f64::from(shape.original.height.0));
    let corners = [(0.0, 0.0), (width, 0.0), (width, height), (0.0, height)].map(|(x, y)| matrix.apply(Point { x, y }));
    let edge = |own: fn(&Point) -> f64| {
        let all = corners.iter().map(own);
        let least = all.clone().fold(f64::INFINITY, f64::min);
        (
            HwpUnit(least.round() as i32),
            HwpUnit((all.fold(f64::NEG_INFINITY, f64::max) - least).round() as i32),
        )
    };
    let ((left, width), (top, height)) = (edge(|own| own.x), edge(|own| own.y));
    Frame {
        left,
        top,
        width,
        height,
    }
}

fn inside(area: Frame, margin: Sides) -> Frame {
    Frame {
        left: area.left + margin.left,
        top: area.top + margin.top,
        width: (area.width - margin.left - margin.right).max(HwpUnit::ZERO),
        height: (area.height - margin.top - margin.bottom).max(HwpUnit::ZERO),
    }
}
