//! 개체의 크기와 배치, 도형의 선과 채우기

use super::{
    names::{Align, Area, CaptionSide, CellAlignment, LineKind, TextFlow, TextWrap},
    para::{PaddingFormat, not_negative},
    value::{Color, Length, OrNone, Within},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    frame::{Caption, Frame, Position},
    object::{Arrow, ArrowKind, Line, LineAlignment, LineCap},
    table::Sides,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 개체의 배치. 적은 것만 바뀐다.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ObjectFormat {
    /// 글자처럼 취급. 켜면 아래의 배치와 자리는 쓰이지 않는다.
    pub as_character: Option<bool>,
    /// 본문과의 배치
    pub wrap: Option<TextWrap>,
    /// 어울림에서 글이 흐르는 쪽
    pub flow: Option<TextFlow>,
    /// 가로 자리
    pub horizontal: Option<PlaceFormat>,
    /// 세로 자리. 기준으로 `column`은 쓸 수 없다.
    pub vertical: Option<PlaceFormat>,
    /// 바깥 여백
    pub margin: Option<PaddingFormat>,
    /// 쪽 영역 안으로 제한
    pub keep_in_page: Option<bool>,
    /// 서로 겹침 허용
    pub allow_overlap: Option<bool>,
    /// 개체와 조판 부호를 항상 같은 쪽에 놓기
    pub keep_with_anchor: Option<bool>,
    /// 클수록 앞에 그린다.
    pub z_order: Option<Within<0, 1_000_000>>,
}

/// 한 방향의 자리
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlaceFormat {
    /// 기준
    pub from: Option<Area>,
    /// 기준에서의 정렬
    pub align: Option<Align>,
    /// 정렬한 자리에서 떨어진 거리
    pub offset: Option<Length>,
}

impl PlaceFormat {
    fn of(own: Position) -> Self {
        PlaceFormat {
            from: Some(own.area.into()),
            align: Some(own.align.into()),
            offset: Some(Length(own.offset)),
        }
    }

    fn over(self, now: Position) -> Position {
        Position {
            area: self.from.map_or(now.area, Into::into),
            align: self.align.map_or(now.align, Into::into),
            offset: self.offset.map_or(now.offset, |own| own.0),
        }
    }
}

impl ObjectFormat {
    pub fn of(own: &Frame) -> Self {
        let Sides {
            left,
            right,
            top,
            bottom,
        } = own.margin;
        ObjectFormat {
            as_character: Some(own.as_character),
            wrap: Some(own.wrap.into()),
            flow: Some(own.flow.into()),
            horizontal: Some(PlaceFormat::of(own.horizontal)),
            vertical: Some(PlaceFormat::of(own.vertical)),
            margin: Some(PaddingFormat::of(left, right, top, bottom)),
            keep_in_page: Some(own.keep_in_page),
            allow_overlap: Some(own.allow_overlap),
            keep_with_anchor: Some(own.keep_with_anchor),
            z_order: (0..=1_000_000).contains(&own.z_order).then_some(Within(own.z_order)),
        }
    }

    pub fn apply(&self, own: &mut Frame) -> Result<(), String> {
        if self.vertical.is_some_and(|own| own.from == Some(Area::Column)) {
            return Err("세로 자리의 기준은 `paper`, `page`, `paragraph` 가운데 하나다. 단은 가로에만 쓴다".into());
        }
        own.as_character = self.as_character.unwrap_or(own.as_character);
        own.wrap = self.wrap.map_or(own.wrap, Into::into);
        own.flow = self.flow.map_or(own.flow, Into::into);
        own.horizontal = self
            .horizontal
            .map_or(own.horizontal, |given| given.over(own.horizontal));
        own.vertical = self.vertical.map_or(own.vertical, |given| given.over(own.vertical));
        if let Some(margin) = &self.margin {
            own.margin = sides(margin, own.margin)?;
        }
        own.keep_in_page = self.keep_in_page.unwrap_or(own.keep_in_page);
        own.allow_overlap = self.allow_overlap.unwrap_or(own.allow_overlap);
        own.keep_with_anchor = self.keep_with_anchor.unwrap_or(own.keep_with_anchor);
        own.z_order = self.z_order.map_or(own.z_order, |own| own.0);
        Ok(())
    }
}

pub fn sides(given: &PaddingFormat, now: Sides) -> Result<Sides, String> {
    let [left, right, top, bottom] = given.over([now.left, now.right, now.top, now.bottom])?;
    Ok(Sides {
        left,
        right,
        top,
        bottom,
    })
}

/// 캡션. 적지 않은 것은 지금 값을 두고, 캡션이 없던 개체면 표는 위, 다른 것은 아래에 3mm 떨어뜨려 놓는다.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CaptionFormat {
    pub side: Option<CaptionSide>,
    /// 개체와의 간격
    pub gap: Option<Length>,
    /// 캡션의 너비. 왼쪽이나 오른쪽에 놓을 때만 쓴다.
    pub width: Option<Length>,
    /// 여백 부분까지 너비 확대. 위나 아래에 놓을 때만 쓴다.
    pub over_margin: Option<bool>,
}

impl CaptionFormat {
    pub fn of(own: Caption) -> Self {
        CaptionFormat {
            side: Some(own.side.into()),
            gap: Some(Length(own.gap)),
            width: Some(Length(own.width)),
            over_margin: Some(own.over_margin),
        }
    }

    pub fn over(&self, now: Caption) -> Result<Caption, String> {
        let width = self.width.map(|own| not_negative(own, "캡션의 너비"));
        Ok(Caption {
            side: self.side.map_or(now.side, Into::into),
            gap: self.gap.map_or(now.gap, |own| own.0),
            width: width.transpose()?.unwrap_or(now.width),
            over_margin: self.over_margin.unwrap_or(now.over_margin),
            ..now
        })
    }
}

/// 도형의 모양. 적은 것만 바뀐다.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShapeFormat {
    /// 선
    pub line: Option<OrNone<ShapeLine>>,
    /// 채우기 색
    pub fill: Option<OrNone<Color>>,
    /// 사각형 모서리의 둥근 정도(%). 0이면 직각이고 50이면 반원이다.
    pub roundness: Option<Within<0, 50>>,
    /// 글상자의 안 여백
    pub padding: Option<PaddingFormat>,
    /// 글상자의 세로 정렬
    pub vertical_alignment: Option<CellAlignment>,
}

/// 도형의 선. 적지 않은 것은 지금 값을 두고, 선이 없던 도형이면 0.12mm 검은 실선에서 시작한다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShapeLine {
    pub kind: Option<LineKind>,
    /// 선의 굵기
    pub width: Option<Length>,
    pub color: Option<Color>,
    /// 시작하는 쪽의 화살표. 선에만 뜻이 있다.
    pub start_arrow: Option<bool>,
    /// 끝나는 쪽의 화살표
    pub end_arrow: Option<bool>,
}

/// 한글이 그리는 선의 기본값(0.12mm)
pub const PLAIN_LINE: Line = Line {
    kind: doocom_model::style::LineKind::Solid,
    width: HwpUnit(33),
    color: doocom_geom::color::Color::BLACK,
    cap: LineCap::Flat,
    alignment: LineAlignment::Center,
    start: None,
    end: None,
    alpha: 0,
};

impl ShapeLine {
    pub fn of(own: &Line) -> Self {
        ShapeLine {
            kind: Some(own.kind.into()),
            width: Some(Length(own.width)),
            color: Some(Color(own.color)),
            start_arrow: Some(own.start.is_some()),
            end_arrow: Some(own.end.is_some()),
        }
    }

    pub fn over(self, now: Option<Line>) -> Result<Line, String> {
        let now = now.unwrap_or(PLAIN_LINE);
        let arrow = |given: Option<bool>, now: Option<Arrow>| match given {
            Some(true) => now.or(Some(Arrow {
                kind: ArrowKind::Arrow,
                // 속을 채우는 것은 다이아몬드·원·네모에만 뜻이 있다.
                filled: false,
                width: Default::default(),
                length: Default::default(),
            })),
            Some(false) => None,
            None => now,
        };
        let width = self.width.map(|own| not_negative(own, "선의 굵기"));
        Ok(Line {
            kind: self.kind.map_or(now.kind, Into::into),
            width: width.transpose()?.unwrap_or(now.width),
            color: self.color.map_or(now.color, |own| own.0),
            start: arrow(self.start_arrow, now.start),
            end: arrow(self.end_arrow, now.end),
            ..now
        })
    }
}
