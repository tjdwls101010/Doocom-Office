//! 문단 모양. 문단 머리(번호, 글머리표, 개요)는 `list` 명령이 따로 다룬다.

use super::{
    border::BorderFormat,
    names::{Alignment, BreakUnit, LatinBreak, LineKind, TabAlignment, VerticalAlignment, Wrap},
    value::{Distance, Length, OrNone, Within},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::style::{LineSpacing, Measure, ParaShape, Styles, TabStop, TabStops};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 문단 모양. 적은 것만 바뀌고 나머지는 그대로다.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ParaFormat {
    /// 정렬 방식
    pub alignment: Option<Alignment>,
    /// 첫 줄 들여쓰기. 음수면 내어쓰기다.
    pub indent: Option<Distance>,
    /// 왼쪽 여백
    pub margin_left: Option<Distance>,
    /// 오른쪽 여백
    pub margin_right: Option<Distance>,
    /// 문단 위 간격
    pub space_before: Option<Distance>,
    /// 문단 아래 간격
    pub space_after: Option<Distance>,
    /// 줄 간격
    pub line_spacing: Option<Spacing>,
    /// 한글 줄 나눔 기준
    pub hangul_break: Option<BreakUnit>,
    /// 영어 줄 나눔 기준
    pub latin_break: Option<LatinBreak>,
    /// 공백 최소값(%). 줄에 글자를 더 넣으려고 빈칸을 줄일 수 있는 정도다.
    pub condense: Option<Within<0, 75>>,
    /// 세로 정렬
    pub vertical_alignment: Option<VerticalAlignment>,
    /// 글꼴에 어울리는 줄 높이
    pub font_line_height: Option<bool>,
    /// 편집 용지의 줄 격자 사용
    pub snap_to_grid: Option<bool>,
    /// 한 줄로 입력: 글이 줄 폭을 넘칠 때
    pub wrap: Option<Wrap>,
    /// 한글과 영어 간격을 자동 조절
    pub space_hangul_latin: Option<bool>,
    /// 한글과 숫자 간격을 자동 조절
    pub space_hangul_digit: Option<bool>,
    /// 외톨이줄 보호
    pub widow_orphan: Option<bool>,
    /// 다음 문단과 함께
    pub keep_with_next: Option<bool>,
    /// 문단 보호
    pub keep_lines: Option<bool>,
    /// 문단 앞에서 항상 쪽 나눔
    pub page_break_before: Option<bool>,
    /// 탭 설정
    pub tabs: Option<TabsFormat>,
    /// 문단 테두리와 배경
    pub border: Option<BorderFormat>,
    /// 문단 테두리의 안 간격
    pub border_padding: Option<PaddingFormat>,
    /// 문단 테두리 연결: 같은 테두리가 이어지면 하나로 잇는다.
    pub border_connect: Option<bool>,
    /// 문단 여백 무시: 테두리를 여백까지 넓힌다.
    pub border_ignore_margin: Option<bool>,
}

/// 줄 간격. 넷 가운데 하나만 적는다: `{"percent": 160}`, `{"fixed": "20pt"}`, `{"between": "3pt"}`, `{"at_least": "15pt"}`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Spacing {
    /// 글자에 따라(%)
    Percent(Within<0, 500>),
    /// 고정 값
    Fixed(Length),
    /// 여백만 지정
    Between(Length),
    /// 최소
    AtLeast(Length),
}

/// 탭 설정
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TabsFormat {
    /// 탭 자리. 적으면 있던 것을 모두 바꾼다.
    #[schemars(length(max = MOST_TABS))]
    pub stops: Option<Vec<TabFormat>>,
    /// 내어쓰기용 자동 탭
    pub auto_left: Option<bool>,
    /// 문단 오른쪽 끝 자동 탭
    pub auto_right: Option<bool>,
}

const MOST_TABS: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TabFormat {
    /// 왼쪽 여백에서 잰 자리
    pub position: Distance,
    /// 적지 않으면 왼쪽
    pub alignment: Option<TabAlignment>,
    /// 채울 모양. 적지 않으면 채우지 않는다.
    pub leader: Option<OrNone<LineKind>>,
}

/// 네 변의 안쪽 간격
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PaddingFormat {
    pub left: Option<Length>,
    pub right: Option<Length>,
    pub top: Option<Length>,
    pub bottom: Option<Length>,
}

impl PaddingFormat {
    pub fn of(left: HwpUnit, right: HwpUnit, top: HwpUnit, bottom: HwpUnit) -> Self {
        let own = |length| Some(Length(length));
        PaddingFormat {
            left: own(left),
            right: own(right),
            top: own(top),
            bottom: own(bottom),
        }
    }

    /// 왼쪽, 오른쪽, 위, 아래. 음수는 거절한다.
    pub fn over(&self, now: [HwpUnit; 4]) -> Result<[HwpUnit; 4], String> {
        let mut out = now;
        for (given, side) in [self.left, self.right, self.top, self.bottom].into_iter().zip(&mut out) {
            *side = given.map_or(Ok(*side), |own| not_negative(own, "간격"))?;
        }
        Ok(out)
    }
}

pub fn not_negative(own: Length, name: &str) -> Result<HwpUnit, String> {
    let ok = own.0 >= HwpUnit::ZERO;
    ok.then_some(own.0)
        .ok_or_else(|| format!("{name} {}는 음수다. 0pt부터 쓸 수 있다", String::from(own)))
}

impl Spacing {
    fn of(own: LineSpacing) -> Self {
        match own {
            LineSpacing::Percent(percent) => Spacing::Percent(Within(percent)),
            LineSpacing::Fixed(length) => Spacing::Fixed(Length(length)),
            LineSpacing::BetweenLines(length) => Spacing::Between(Length(length)),
            LineSpacing::AtLeast(length) => Spacing::AtLeast(Length(length)),
        }
    }

    fn to_model(self) -> Result<LineSpacing, String> {
        Ok(match self {
            Spacing::Percent(percent) => LineSpacing::Percent(percent.0),
            Spacing::Fixed(length) => LineSpacing::Fixed(not_negative(length, "줄 간격")?),
            Spacing::Between(length) => LineSpacing::BetweenLines(not_negative(length, "줄 간격")?),
            Spacing::AtLeast(length) => LineSpacing::AtLeast(not_negative(length, "줄 간격")?),
        })
    }
}

impl ParaFormat {
    pub fn of(own: &ParaShape, styles: &Styles) -> Self {
        let tabs = styles.tab_stops(own.tab_stops).cloned().unwrap_or_default();
        let border = own.border.fill.and_then(|id| styles.border_fills.get(id.0));
        ParaFormat {
            alignment: Some(own.alignment.into()),
            indent: Some(Distance(own.indent)),
            margin_left: Some(Distance(own.margin_left)),
            margin_right: Some(Distance(own.margin_right)),
            space_before: Some(Distance(own.space_before)),
            space_after: Some(Distance(own.space_after)),
            line_spacing: Some(Spacing::of(own.line_spacing)),
            hangul_break: Some(own.hangul_break.into()),
            latin_break: Some(own.latin_break.into()),
            condense: Some(Within(own.condense.into())),
            vertical_alignment: Some(own.vertical_alignment.into()),
            font_line_height: Some(own.font_line_height),
            snap_to_grid: Some(own.snap_to_grid),
            wrap: Some(own.wrap.into()),
            space_hangul_latin: Some(own.space_hangul_latin),
            space_hangul_digit: Some(own.space_hangul_digit),
            widow_orphan: Some(own.widow_orphan),
            keep_with_next: Some(own.keep_with_next),
            keep_lines: Some(own.keep_lines),
            page_break_before: Some(own.page_break_before),
            tabs: Some(TabsFormat {
                stops: Some(tabs.stops.iter().map(TabFormat::of).collect()),
                auto_left: Some(tabs.auto_left),
                auto_right: Some(tabs.auto_right),
            }),
            border: Some(BorderFormat::of(&border.cloned().unwrap_or_default())),
            border_padding: Some(PaddingFormat::of(
                own.border.left,
                own.border.right,
                own.border.top,
                own.border.bottom,
            )),
            border_connect: Some(own.border.connect),
            border_ignore_margin: Some(own.border.ignore_margin),
        }
    }

    pub fn apply(&self, own: &ParaShape, styles: &mut Styles) -> Result<ParaShape, String> {
        let mut out = own.clone();
        macro_rules! set {
            ($($field:ident),*) => { $(if let Some(given) = self.$field { out.$field = given.into(); })* };
        }
        set!(
            alignment,
            hangul_break,
            latin_break,
            vertical_alignment,
            font_line_height,
            snap_to_grid,
            wrap,
            space_hangul_latin,
            space_hangul_digit,
            widow_orphan,
            keep_with_next,
            keep_lines,
            page_break_before
        );
        for (given, side) in [
            (self.indent, &mut out.indent),
            (self.margin_left, &mut out.margin_left),
            (self.margin_right, &mut out.margin_right),
            (self.space_before, &mut out.space_before),
            (self.space_after, &mut out.space_after),
        ] {
            *side = given.map_or(*side, |own| own.0);
        }
        for (name, given) in [
            ("왼쪽 여백", self.margin_left),
            ("오른쪽 여백", self.margin_right),
            ("문단 위 간격", self.space_before),
            ("문단 아래 간격", self.space_after),
        ] {
            let negative = |own: &Distance| match own.0 {
                Measure::Length(length) => length < HwpUnit::ZERO,
                Measure::Characters(count) => count < 0,
            };
            if let Some(own) = given.filter(negative) {
                return Err(format!("{name} {}는 음수다. 0부터 쓸 수 있다", String::from(own)));
            }
        }
        if let Some(spacing) = self.line_spacing {
            out.line_spacing = spacing.to_model()?;
        }
        out.condense = self.condense.map_or(out.condense, |own| own.0 as u8);
        if let Some(tabs) = &self.tabs {
            let now = styles.tab_stops(own.tab_stops).cloned().unwrap_or_default();
            let after = tabs.over(&now)?;
            if after != now {
                out.tab_stops = styles.intern_tab_stops(after);
            }
        }
        if let Some(border) = &self.border {
            let now = own.border.fill.and_then(|id| styles.border_fills.get(id.0));
            let before = now.cloned().unwrap_or_default();
            let mut after = before.clone();
            border.apply(&mut after);
            if after != before {
                out.border.fill = Some(styles.intern_border_fill(after));
            }
        }
        if let Some(padding) = &self.border_padding {
            let own = &mut out.border;
            [own.left, own.right, own.top, own.bottom] = padding.over([own.left, own.right, own.top, own.bottom])?;
        }
        out.border.connect = self.border_connect.unwrap_or(out.border.connect);
        out.border.ignore_margin = self.border_ignore_margin.unwrap_or(out.border.ignore_margin);
        Ok(out)
    }
}

impl TabFormat {
    fn of(own: &TabStop) -> Self {
        TabFormat {
            position: Distance(own.position),
            alignment: Some(own.alignment.into()),
            leader: Some(own.leader.map(Into::into).into()),
        }
    }
}

impl TabsFormat {
    fn over(&self, now: &TabStops) -> Result<TabStops, String> {
        let stops = match &self.stops {
            Some(stops) if stops.len() > MOST_TABS => {
                return Err(format!(
                    "탭은 {MOST_TABS}개까지 정할 수 있다. {}개를 적었다",
                    stops.len()
                ));
            }
            Some(stops) => stops
                .iter()
                .map(|own| TabStop {
                    position: own.position.0,
                    alignment: own.alignment.map_or_else(Default::default, Into::into),
                    leader: own.leader.and_then(OrNone::into_option).map(Into::into),
                })
                .collect(),
            None => now.stops.clone(),
        };
        Ok(TabStops {
            stops,
            auto_left: self.auto_left.unwrap_or(now.auto_left),
            auto_right: self.auto_right.unwrap_or(now.auto_right),
        })
    }
}

/// 지금 값에 더하는 만큼
#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ParaChange {
    /// 왼쪽 여백에 더할 길이
    pub margin_left: Option<Length>,
    /// 오른쪽 여백에 더할 길이
    pub margin_right: Option<Length>,
    /// 첫 줄 들여쓰기에 더할 길이
    pub indent: Option<Length>,
    /// 줄 간격에 더할 %. 줄 간격이 "글자에 따라"인 문단에만 쓴다.
    pub line_spacing: Option<Within<-500, 500>>,
}

impl ParaChange {
    /// 여백과 줄 간격은 0에서 멈춘다. 글자 수로 적은 길이는 `length`가 실제 길이로 바꾼다.
    pub fn apply(self, own: &ParaShape, length: impl Fn(Measure) -> HwpUnit) -> ParaShape {
        let mut out = own.clone();
        let sum = |given: Option<Length>, now: Measure, least: i32| {
            given.map_or(now, |by| Measure::Length(HwpUnit((length(now) + by.0).0.max(least))))
        };
        out.margin_left = sum(self.margin_left, own.margin_left, 0);
        out.margin_right = sum(self.margin_right, own.margin_right, 0);
        out.indent = sum(self.indent, own.indent, i32::MIN);
        if let (Some(Within(by)), LineSpacing::Percent(now)) = (self.line_spacing, own.line_spacing) {
            out.line_spacing = LineSpacing::Percent((now.saturating_add(by)).clamp(0, 500));
        }
        out
    }
}
