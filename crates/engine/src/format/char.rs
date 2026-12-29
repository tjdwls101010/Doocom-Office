//! 글자 모양

use super::{
    border::BorderFormat,
    names::{LineKind, Outline, Relief, ScriptPosition, UnderlinePlace},
    value::{Color, Length, OrNone, Scripts, Within},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::style::{self, CharShape, FontFace, FontKind, Script, Styles};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 글자 모양. 적은 것만 바뀌고 나머지는 그대로다.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CharFormat {
    /// 글꼴 이름
    pub font: Option<Scripts<String>>,
    /// 글자 크기. 1pt에서 4096pt까지
    pub size: Option<Length>,
    /// 장평(%)
    pub ratio: Option<Scripts<Within<50, 200>>>,
    /// 자간(글자 크기의 %)
    pub spacing: Option<Scripts<Within<-50, 50>>>,
    /// 상대 크기(%)
    pub relative_size: Option<Scripts<Within<10, 250>>>,
    /// 글자 위치(글자 크기의 %). 양수면 내려간다.
    pub offset: Option<Scripts<Within<-100, 100>>>,
    /// 진하게
    pub bold: Option<bool>,
    /// 기울임
    pub italic: Option<bool>,
    /// 글자 색
    pub color: Option<Color>,
    /// 음영 색
    pub shade: Option<OrNone<Color>>,
    /// 밑줄
    pub underline: Option<OrNone<UnderlineFormat>>,
    /// 취소선
    pub strike: Option<OrNone<StrikeFormat>>,
    /// 외곽선
    pub outline: Option<OrNone<Outline>>,
    /// 그림자
    pub shadow: Option<OrNone<ShadowFormat>>,
    /// 양각과 음각
    pub relief: Option<OrNone<Relief>>,
    /// 첨자
    pub script: Option<OrNone<ScriptPosition>>,
    /// 강조점의 번호. 0이면 없다.
    pub emphasis: Option<Within<0, 12>>,
    /// 글꼴에 어울리는 빈칸
    pub font_space: Option<bool>,
    /// 커닝
    pub kerning: Option<bool>,
    /// 글자 테두리와 배경
    pub border: Option<BorderFormat>,
}

/// 밑줄. 적지 않은 것은 지금 값을 두고, 밑줄이 없던 글자면 글자 아래의 실선이고 색은 글자 색이다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UnderlineFormat {
    pub place: Option<UnderlinePlace>,
    pub kind: Option<LineKind>,
    pub color: Option<Color>,
}

/// 취소선. 적지 않은 것은 지금 값을 두고, 없던 글자면 실선이고 색은 글자 색이다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StrikeFormat {
    pub kind: Option<LineKind>,
    pub color: Option<Color>,
}

/// 그림자. 적지 않은 것은 지금 값을 두고, 없던 글자면 오른쪽 아래로 10%인 회색(#B2B2B2)이다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShadowFormat {
    /// 글자에서 그림자까지 이어서 칠한다.
    pub continuous: Option<bool>,
    /// 글자 크기의 %
    pub x: Option<Within<-48, 48>>,
    pub y: Option<Within<-48, 48>>,
    pub color: Option<Color>,
}

const SIZES: std::ops::RangeInclusive<i32> = 100..=409_600;

impl CharFormat {
    pub fn of(own: &CharShape, styles: &Styles) -> Self {
        let font = Script::ALL.map(|script| {
            let font = styles.fonts[script].get(usize::from(own.font[script]));
            font.map(|font| font.name.clone())
        });
        let border = own.border_fill.and_then(|id| styles.border_fills.get(id.0));
        CharFormat {
            font: Some(Scripts::known(font)),
            size: Some(Length(own.size)),
            ratio: Some(Scripts::each(own.ratio.0.map(|own| Within(own.into())))),
            spacing: Some(Scripts::each(own.spacing.0.map(|own| Within(own.into())))),
            relative_size: Some(Scripts::each(own.relative_size.0.map(|own| Within(own.into())))),
            offset: Some(Scripts::each(own.offset.0.map(|own| Within(own.into())))),
            bold: Some(own.bold),
            italic: Some(own.italic),
            color: Some(Color(own.color)),
            shade: Some(own.shade.map(Color).into()),
            underline: Some(own.underline.map(UnderlineFormat::of).into()),
            strike: Some(own.strike.map(StrikeFormat::of).into()),
            outline: Some(own.outline.map(Into::into).into()),
            shadow: Some(own.shadow.map(ShadowFormat::of).into()),
            relief: Some(own.relief.map(Into::into).into()),
            script: Some(own.script_position.map(Into::into).into()),
            emphasis: Some(Within(own.emphasis.into())),
            font_space: Some(own.font_space),
            kerning: Some(own.kerning),
            border: Some(BorderFormat::of(&border.cloned().unwrap_or_default())),
        }
    }

    /// 둘레의 글이 `old`에서 `new`로 바뀔 때 이 글이 따라 바꿀 것. `old`와 같던 값만 따라가고, 다르던 값은 강조라 남긴다.
    pub(crate) fn following(&self, old: &Self, new: &Self) -> Self {
        macro_rules! follow {
            ($($field:ident),*) => {
                CharFormat { $($field: new.$field.clone().filter(|_| self.$field == old.$field),)* ..CharFormat::default() }
            };
        }
        follow!(
            font,
            size,
            relative_size,
            offset,
            bold,
            italic,
            color,
            shade,
            underline,
            strike,
            outline,
            shadow,
            relief,
            script,
            emphasis,
            font_space,
            kerning,
            border
        )
    }

    /// 새 글꼴과 테두리는 표에 더한다.
    pub fn apply(&self, own: &CharShape, styles: &mut Styles) -> Result<CharShape, String> {
        let mut out = own.clone();
        if let Some(size) = self.size {
            if !SIZES.contains(&size.0.0) {
                return Err(format!(
                    "글자 크기 {}는 사용할 수 없다. 1pt에서 4096pt까지다",
                    String::from(size)
                ));
            }
            out.size = size.0;
        }
        if let Some(fonts) = &self.font {
            for (script, name) in Script::ALL.into_iter().zip(fonts.slots()) {
                let now = styles.fonts[script].get(usize::from(own.font[script]));
                // 이름이 같은 글꼴이 한 언어 칸에 둘 이상인 문서가 개발용 1,710개 가운데 96개다. 이름이 그대로면 쓰던 것을 둔다.
                if let Some(name) = name.filter(|name| now.is_none_or(|now| now.name != **name)) {
                    out.font.0[script as usize] = font(name, script, styles)?;
                }
            }
        }
        // 범위를 이미 확인한 값이라 넘치지 않는다.
        macro_rules! write {
            ($($field:ident: $type:ty),*) => {
                $(if let Some(given) = &self.$field { given.write(&mut out.$field, |own| own.0 as $type); })*
            };
        }
        write!(ratio: u8, relative_size: u8, spacing: i8, offset: i8);
        out.bold = self.bold.unwrap_or(out.bold);
        out.italic = self.italic.unwrap_or(out.italic);
        out.color = self.color.map_or(out.color, |own| own.0);
        out.font_space = self.font_space.unwrap_or(out.font_space);
        out.kerning = self.kerning.unwrap_or(out.kerning);
        out.emphasis = self.emphasis.map_or(out.emphasis, |own| own.0 as u8);
        if let Some(shade) = self.shade {
            out.shade = shade.into_option().map(|own| own.0);
        }
        if let Some(given) = self.underline {
            out.underline = given.into_option().map(|given| given.over(&out));
        }
        if let Some(given) = self.strike {
            out.strike = given.into_option().map(|given| given.over(&out));
        }
        if let Some(given) = self.shadow {
            out.shadow = given.into_option().map(|given| given.over(out.shadow));
        }
        if let Some(given) = self.outline {
            out.outline = given.into_option().map(Into::into);
        }
        if let Some(given) = self.relief {
            out.relief = given.into_option().map(Into::into);
        }
        if let Some(given) = self.script {
            out.script_position = given.into_option().map(Into::into);
        }
        if let Some(border) = &self.border {
            let now = own.border_fill.and_then(|id| styles.border_fills.get(id.0));
            let before = now.cloned().unwrap_or_default();
            let mut after = before.clone();
            border.apply(&mut after);
            if after != before {
                out.border_fill = Some(styles.intern_border_fill(after));
            }
        }
        Ok(out)
    }
}

/// 한글이 새 문서에 쓰는 글꼴
pub(crate) const DEFAULT_FONT: &str = "함초롬바탕";

/// 이 언어 칸에서 이름이 같은 글꼴. 없으면 더한다.
fn font(name: &str, script: Script, styles: &mut Styles) -> Result<u16, String> {
    let known = styles.fonts[script].iter().position(|own| own.name == name);
    if let Some(known) = known.and_then(|at| u16::try_from(at).ok()) {
        return Ok(known);
    }
    if name.trim().is_empty() {
        return Err("글꼴 이름이 비었다. 바꾸지 않을 언어는 적지 않는다".into());
    }
    let font = |name: &str| FontFace {
        name: name.to_owned(),
        kind: FontKind::TrueType,
        substitute: None,
    };
    if styles.fonts[script].is_empty() {
        // 목록이 빈 언어 칸의 글은 모두 없는 0번을 가리킨다. 새 글꼴이 그 자리에 들어가면 그 글이 모두 새 글꼴이 된다.
        styles.intern_font(script, font(DEFAULT_FONT));
    }
    let added = styles.intern_font(script, font(name));
    added.ok_or_else(|| "이 문서에는 글꼴을 더 넣을 수 없다".into())
}

impl UnderlineFormat {
    fn of(own: style::Underline) -> Self {
        UnderlineFormat {
            place: Some(own.place.into()),
            kind: Some(own.kind.into()),
            color: Some(Color(own.color)),
        }
    }

    fn over(self, shape: &CharShape) -> style::Underline {
        let now = shape.underline.unwrap_or(style::Underline {
            place: style::UnderlinePlace::Below,
            kind: style::LineKind::Solid,
            color: shape.color,
        });
        style::Underline {
            place: self.place.map_or(now.place, Into::into),
            kind: self.kind.map_or(now.kind, Into::into),
            color: self.color.map_or(now.color, |own| own.0),
        }
    }
}

impl StrikeFormat {
    fn of(own: style::Strike) -> Self {
        StrikeFormat {
            kind: Some(own.kind.into()),
            color: Some(Color(own.color)),
        }
    }

    fn over(self, shape: &CharShape) -> style::Strike {
        let now = shape.strike.unwrap_or(style::Strike {
            kind: style::LineKind::Solid,
            color: shape.color,
        });
        style::Strike {
            kind: self.kind.map_or(now.kind, Into::into),
            color: self.color.map_or(now.color, |own| own.0),
        }
    }
}

impl ShadowFormat {
    fn of(own: style::Shadow) -> Self {
        ShadowFormat {
            continuous: Some(own.continuous),
            x: Some(Within(own.x.into())),
            y: Some(Within(own.y.into())),
            color: Some(Color(own.color)),
        }
    }

    fn over(self, now: Option<style::Shadow>) -> style::Shadow {
        const GRAY: doocom_geom::color::Color = doocom_geom::color::Color {
            red: 0xB2,
            green: 0xB2,
            blue: 0xB2,
        };
        let now = now.unwrap_or(style::Shadow {
            continuous: false,
            x: 10,
            y: 10,
            color: GRAY,
        });
        style::Shadow {
            continuous: self.continuous.unwrap_or(now.continuous),
            x: self.x.map_or(now.x, |own| own.0 as i8),
            y: self.y.map_or(now.y, |own| own.0 as i8),
            color: self.color.map_or(now.color, |own| own.0),
        }
    }
}

/// 지금 값에 더하는 만큼. 크기와 장평이 섞인 글도 저마다의 값에서 바뀐다.
#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CharChange {
    /// 글자 크기에 더할 길이. `"1pt"`, `"-1pt"`
    pub size: Option<Length>,
    /// 장평에 더할 %
    pub ratio: Option<Within<-150, 150>>,
    /// 자간에 더할 %
    pub spacing: Option<Within<-100, 100>>,
}

impl CharChange {
    /// 쓸 수 있는 끝값에서 멈춘다. 단축키를 거듭 눌러도 오류가 되지 않는다.
    pub fn apply(self, own: &CharShape) -> CharShape {
        let mut out = own.clone();
        if let Some(by) = self.size {
            let size = own.size + by.0;
            out.size = HwpUnit(size.0.clamp(*SIZES.start(), *SIZES.end()));
        }
        let by = |given: i32, now: i32, least: i32, most: i32| (now + given).clamp(least, most);
        if let Some(Within(given)) = self.ratio {
            out.ratio = style::PerScript(own.ratio.0.map(|now| by(given, now.into(), 50, 200) as u8));
        }
        if let Some(Within(given)) = self.spacing {
            out.spacing = style::PerScript(own.spacing.0.map(|now| by(given, now.into(), -50, 50) as i8));
        }
        out
    }
}
