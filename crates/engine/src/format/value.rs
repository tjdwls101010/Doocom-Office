//! 명령의 인자에 적는 값의 꼴: 길이, 색, 범위가 있는 수, 끌 수 있는 값
//!
//! 글로 적고 다시 읽어도 같은 값이어야 한다. 읽은 모양을 그대로 다른 곳에 입히기 때문이다.

use doocom_geom::{color::Color as Rgb, unit::HwpUnit};
use doocom_model::style::{Measure, PerScript};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned, de::Error as _};
use serde_json::Value;
use std::borrow::Cow;

/// 이보다 긴 길이는 한글의 어떤 문서에도 없다(약 3.5m). 넘치는 셈을 막는다.
const LONGEST: f64 = 1_000_000.0;

/// 길이. 단위를 붙인 글이다: `"10pt"`, `"30mm"`, `"1.5cm"`, `"1in"`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String", extend("pattern" = r"^-?[0-9]+(\.[0-9]+)?(pt|mm|cm|in)$", "examples" = ["10pt", "30mm"]))]
pub struct Length(pub HwpUnit);

/// 길이. `"10pt"`, `"30mm"`처럼 적는다. 글자 수로도 적을 수 있다: `"2ch"`는 바탕글 글자 크기의 절반 둘이다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String", extend("pattern" = r"^-?[0-9]+(\.[0-9]+)?(pt|mm|cm|in|ch)$", "examples" = ["10pt", "30mm", "2ch"]))]
pub struct Distance(pub Measure);

/// 색. `"#RRGGBB"`로 적는다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String", extend("pattern" = "^#[0-9A-Fa-f]{6}$", "examples" = ["#FF0000"]))]
pub struct Color(pub Rgb);

fn split_unit(text: &str) -> Option<(f64, &str)> {
    let at = text.find(|c: char| c.is_ascii_alphabetic())?;
    let (number, unit) = text.split_at(at);
    let digits = number.strip_prefix('-').unwrap_or(number);
    let plain = !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit() || c == '.');
    plain
        .then(|| number.parse().ok())
        .flatten()
        .map(|number| (number, unit))
}

fn length(text: &str) -> Option<HwpUnit> {
    let (number, unit) = split_unit(text)?;
    let inch = f64::from(HwpUnit::PER_INCH);
    let own = number
        * match unit {
            "pt" => f64::from(HwpUnit::PER_POINT),
            "mm" => inch / 25.4,
            "cm" => inch / 2.54,
            "in" => inch,
            _ => return None,
        };
    (own.abs() <= LONGEST).then(|| HwpUnit(own.round() as i32))
}

/// 100분의 1까지 정확히 적는다.
fn hundredths(value: i32) -> String {
    let (sign, value) = (if value < 0 { "-" } else { "" }, value.unsigned_abs());
    match (value / 100, value % 100) {
        (whole, 0) => format!("{sign}{whole}"),
        (whole, rest) if rest % 10 == 0 => format!("{sign}{whole}.{}", rest / 10),
        (whole, rest) => format!("{sign}{whole}.{rest:02}"),
    }
}

impl TryFrom<String> for Length {
    type Error = String;
    fn try_from(text: String) -> Result<Self, String> {
        length(&text).map(Length).ok_or_else(|| {
            format!("길이 `{text}`를 읽을 수 없다. 단위를 붙여 \"10pt\", \"30mm\", \"1.5cm\", \"1in\"처럼 적는다. 10000pt까지다")
        })
    }
}

impl From<Length> for String {
    fn from(own: Length) -> String {
        format!("{}pt", hundredths(own.0.0))
    }
}

impl TryFrom<String> for Distance {
    type Error = String;
    fn try_from(text: String) -> Result<Self, String> {
        if let Some((count, "ch")) = split_unit(&text)
            && count.abs() <= 1000.0
        {
            return Ok(Distance(Measure::Characters((count * 100.0).round() as i32)));
        }
        let own = length(&text).map(|length| Distance(Measure::Length(length)));
        own.ok_or_else(|| {
            format!("길이 `{text}`를 읽을 수 없다. 단위를 붙여 \"10pt\", \"30mm\", \"2ch\"(글자 수)처럼 적는다. 10000pt, 1000ch까지다")
        })
    }
}

impl From<Distance> for String {
    fn from(own: Distance) -> String {
        match own.0 {
            Measure::Length(length) => Length(length).into(),
            Measure::Characters(count) => format!("{}ch", hundredths(count)),
        }
    }
}

impl TryFrom<String> for Color {
    type Error = String;
    fn try_from(text: String) -> Result<Self, String> {
        let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6);
        let digits = digits.filter(|digits| digits.bytes().all(|byte| byte.is_ascii_hexdigit()));
        let number = digits.and_then(|digits| u32::from_str_radix(digits, 16).ok());
        let [_, red, green, blue] = number
            .ok_or_else(|| format!("색 `{text}`을 읽을 수 없다. \"#FF0000\"처럼 #과 여섯 자리 16진수로 적는다"))?
            .to_be_bytes();
        Ok(Color(Rgb { red, green, blue }))
    }
}

impl From<Color> for String {
    fn from(Color(Rgb { red, green, blue }): Color) -> String {
        format!("#{red:02X}{green:02X}{blue:02X}")
    }
}

/// 두 끝을 포함한 범위의 정수
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Within<const LEAST: i32, const MOST: i32>(pub i32);

impl<'de, const LEAST: i32, const MOST: i32> Deserialize<'de> for Within<LEAST, MOST> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let number = i64::deserialize(deserializer)?;
        let own = i32::try_from(number).ok().filter(|own| (LEAST..=MOST).contains(own));
        own.map(Within)
            .ok_or_else(|| D::Error::custom(format!("{number}은 사용할 수 없다. {LEAST}에서 {MOST}까지의 정수다")))
    }
}

impl<const LEAST: i32, const MOST: i32> JsonSchema for Within<LEAST, MOST> {
    fn inline_schema() -> bool {
        true
    }
    fn schema_name() -> Cow<'static, str> {
        format!("Within_{LEAST}_{MOST}").into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "integer", "minimum": LEAST, "maximum": MOST })
    }
}

/// 끌 수 있는 값. 없애려면 `"none"`을 준다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrNone<T> {
    None,
    Some(T),
}

impl<T> OrNone<T> {
    pub fn into_option(self) -> Option<T> {
        match self {
            OrNone::None => None,
            OrNone::Some(own) => Some(own),
        }
    }
}

impl<T> From<Option<T>> for OrNone<T> {
    fn from(own: Option<T>) -> Self {
        own.map_or(OrNone::None, OrNone::Some)
    }
}

impl<T: Serialize> Serialize for OrNone<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            OrNone::None => serializer.serialize_str("none"),
            OrNone::Some(own) => own.serialize(serializer),
        }
    }
}

impl<'de, T: DeserializeOwned> Deserialize<'de> for OrNone<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        if value == "none" {
            return Ok(OrNone::None);
        }
        let own = serde_json::from_value(value).map(OrNone::Some);
        own.map_err(|error| D::Error::custom(format!("{error}. 없애려면 \"none\"을 준다")))
    }
}

impl<T: JsonSchema> JsonSchema for OrNone<T> {
    fn inline_schema() -> bool {
        true
    }
    fn schema_name() -> Cow<'static, str> {
        format!("{}_or_none", T::schema_name()).into()
    }
    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({ "anyOf": [{ "const": "none" }, generator.subschema_for::<T>()] })
    }
}

/// 언어 7칸. 값 하나를 주면 모두에 쓰고, 칸마다 다르게 하려면 칸의 이름을 적는다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scripts<T> {
    All(T),
    Each(Box<EachScript<T>>),
}

/// 언어 칸마다의 값. 적지 않은 칸은 그대로 둔다.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, bound(deserialize = "T: DeserializeOwned"))]
pub struct EachScript<T> {
    pub hangul: Option<T>,
    pub latin: Option<T>,
    pub hanja: Option<T>,
    pub japanese: Option<T>,
    pub other: Option<T>,
    pub symbol: Option<T>,
    pub user: Option<T>,
}

impl<T> Scripts<T> {
    pub fn each(own: [T; 7]) -> Self {
        Scripts::known(own.map(Some))
    }

    /// 모르는 칸은 적지 않는다.
    pub fn known(own: [Option<T>; 7]) -> Self {
        let [hangul, latin, hanja, japanese, other, symbol, user] = own;
        Scripts::Each(Box::new(EachScript {
            hangul,
            latin,
            hanja,
            japanese,
            other,
            symbol,
            user,
        }))
    }

    /// 언어 칸의 순서대로. 적지 않은 칸은 `None`이다.
    pub fn slots(&self) -> [Option<&T>; 7] {
        match self {
            Scripts::All(own) => [Some(own); 7],
            Scripts::Each(own) => [
                &own.hangul,
                &own.latin,
                &own.hanja,
                &own.japanese,
                &own.other,
                &own.symbol,
                &own.user,
            ]
            .map(Option::as_ref),
        }
    }

    pub fn write<U: Copy>(&self, slots: &mut PerScript<U>, value: impl Fn(&T) -> U) {
        for (slot, own) in slots.0.iter_mut().zip(self.slots()) {
            *slot = own.map_or(*slot, &value);
        }
    }
}

impl<T: Serialize> Serialize for Scripts<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Scripts::All(own) => own.serialize(serializer),
            Scripts::Each(own) => own.serialize(serializer),
        }
    }
}

impl<'de, T: DeserializeOwned> Deserialize<'de> for Scripts<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let own = match value.is_object() {
            true => serde_json::from_value(value).map(|own| Scripts::Each(Box::new(own))),
            false => serde_json::from_value(value).map(Scripts::All),
        };
        own.map_err(D::Error::custom)
    }
}

impl<T: JsonSchema> JsonSchema for Scripts<T> {
    fn inline_schema() -> bool {
        true
    }
    fn schema_name() -> Cow<'static, str> {
        format!("Scripts_{}", T::schema_name()).into()
    }
    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let all = generator.subschema_for::<T>();
        let each = generator.subschema_for::<EachScript<T>>();
        json_schema!({ "anyOf": [all, each] })
    }
}
