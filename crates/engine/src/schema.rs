//! 명령의 인자 스키마를 읽는 이에 맞게 줄인다. 엔진의 스키마는 Rust 타입을 그대로 옮긴 것이라 길고 되풀이가 많으며, 스크립트의 `$이름`을 모른다.

use crate::registry::CommandInfo;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// 이보다 긴 묶음은 열쇠마다 한 줄로 줄인다(JSON의 바이트).
const LONGEST: usize = 1_200;

impl CommandInfo {
    /// 읽는 이에 맞게 줄인 인자의 스키마. 줄여 적은 묶음에는 그것을 모두 펼치는 법(`how`에 묶음의 이름을 준 것)을 적는다.
    pub fn params(&self, how: &dyn Fn(&str) -> String) -> Value {
        let mut own = tidied(self.schema());
        let defs = take_defs(&mut own);
        if let Some(own) = own.as_object_mut() {
            own.shift_remove("description");
            let defs = needed(own.values(), &shortened(how, defs, None));
            own.insert("$defs".into(), defs.into());
        }
        own
    }

    /// 묶음 하나를 모두 펼친 것. 그런 묶음이 없으면 까닭과 펼칠 수 있는 것들의 이름을 준다.
    pub fn expanded(&self, name: &str, how: &dyn Fn(&str) -> String) -> Result<Value, String> {
        let defs = take_defs(&mut tidied(self.schema()));
        let Some(own) = defs.get(name).cloned() else {
            let short = shortened(how, defs, None).into_iter();
            let known: Vec<String> = short
                .filter(|(_, own)| own.get("expand").is_some())
                .map(|(name, _)| name)
                .collect();
            let known = match known.is_empty() {
                true => "이 명령의 스키마에는 줄여 적은 것이 없다".to_owned(),
                false => format!("펼칠 수 있는 것: {}", known.join(", ")),
            };
            return Err(format!("`{}`의 스키마에 `{name}`라는 묶음은 없다. {known}", self.id));
        };
        let mut out = needed([&own], &shortened(how, defs, Some(name)));
        out.insert(name.to_owned(), own);
        Ok(json!({ "$defs": out }))
    }

    /// 디스크의 파일을 여는 인자들의 이름. 스크립트의 상대 경로를 푸는 것과, AI가 문서 밖의 파일을 열지 못하게 막는 것이 이것을 본다.
    pub fn files(&self) -> Vec<String> {
        let schema = self.schema();
        let own = schema["properties"].as_object().into_iter().flatten();
        own.filter(|(_, own)| own.get("x-file").is_some())
            .map(|(name, _)| name.clone())
            .collect()
    }
}

fn take_defs(schema: &mut Value) -> Map<String, Value> {
    let defs = schema.as_object_mut().and_then(|own| own.shift_remove("$defs"));
    let Some(Value::Object(mut defs)) = defs else {
        return Map::new();
    };
    for name in ["Address", "ObjectAddress"] {
        if let Some(own) = defs.get_mut(name) {
            accept_names(own);
        }
    }
    defs
}

/// 엔진의 설명은 문법을 모두 적어 명령마다 되풀이하면 길다. 꼴은 예와 `pattern`이 말하므로, 예만으로 알 수 없는 것만 남긴다.
const PLACE_TOLD: &str = "문서의 한 곳. `@`는 글자 자리(0부터)이고, 구역의 첫 문단은 앞에 용지와 단의 설정이 U+FFFC로 들어 글이 `@0`이 아니라 그 뒤에서 시작한다. `@`를 적지 않은 처음은 늘 글의 처음이다.";
const OBJECT_TOLD: &str = "문단에 놓인 표, 그림, 도형 하나.";

/// 주소 자리에는 앞 명령이 붙인 이름도 온다. 이름은 스크립트의 것이라 엔진의 주소 타입은 모른다.
fn accept_names(address: &mut Value) {
    const PARAGRAPH: &str = "s[1-9][0-9]*/p[1-9][0-9]*";
    const PLACE: &str = "(/(r[1-9][0-9]*c[1-9][0-9]*|b[1-9][0-9]*|caption))?";
    const NAME: &str = r"\$[^/@$\s]+";
    let Some(rest) = address["pattern"]
        .as_str()
        .and_then(|own| own.strip_prefix(&format!("^{PARAGRAPH}")))
    else {
        return;
    };
    let is_object = !rest.contains('@');
    let alone = if is_object { format!("|^{NAME}$") } else { String::new() };
    let pattern = format!("^({PARAGRAPH}|{NAME}({PLACE}/p[1-9][0-9]*)?){rest}{alone}");
    let more = match is_object {
        true => "앞 명령이 `as`로 이름을 붙인 것은 `$이름`이다.",
        false => "앞 명령이 `as`로 이름을 붙인 것은 `$글/p2`, `$표/r2c3/p1`처럼 이름에서 시작한다.",
    };
    let told = if is_object { OBJECT_TOLD } else { PLACE_TOLD };
    address["description"] = json!(format!("{told} {more}"));
    address["pattern"] = json!(pattern);
}

/// 뜻이 같으면서 짧은 스키마: 적지 않아도 되는 인자의 `null`, 타입의 이름, 앱에서만 쓰는 인자를 뺀다.
fn tidied(schema: Value) -> Value {
    let Value::Object(own) = schema else { return schema };
    let mut out = Map::new();
    let mut choices = vec![];
    for (name, value) in own {
        let value = match (&name[..], value) {
            ("$schema" | "title" | "x-file", _) => continue,
            ("properties" | "$defs", Value::Object(own)) => {
                let kept = own.into_iter().filter(|(_, own)| own.get("x-app-only").is_none());
                merged(kept.map(|(name, own)| (name, tidied(own))).collect()).into()
            }
            ("anyOf" | "oneOf", Value::Array(own)) => {
                for own in own.into_iter().map(tidied) {
                    match own
                        .as_object()
                        .filter(|own| own.len() == 1)
                        .and_then(|own| own.get("anyOf"))
                    {
                        Some(Value::Array(inner)) => choices.extend(inner.iter().cloned()),
                        _ if own == json!({ "type": "null" }) => {}
                        _ => choices.push(own),
                    }
                }
                continue;
            }
            ("type", Value::Array(own)) => {
                let kept: Vec<Value> = own.into_iter().filter(|own| own != "null").collect();
                if kept.len() == 1 { kept[0].clone() } else { kept.into() }
            }
            ("items" | "additionalProperties", own) => tidied(own),
            (_, own) => own,
        };
        out.insert(name, value);
    }
    match (choices.len(), choices.pop()) {
        (1, Some(Value::Object(only))) => {
            for (name, value) in only {
                out.entry(name).or_insert(value);
            }
        }
        (_, Some(last)) => {
            choices.push(last);
            out.insert("anyOf".into(), choices.into());
        }
        _ => {}
    }
    out.into()
}

/// `EachScript`와 `EachScript2`처럼 값의 타입만 다른 정의를 하나로 합친다.
fn merged(defs: Map<String, Value>) -> Map<String, Value> {
    fn base(name: &str) -> &str {
        name.trim_end_matches(|c: char| c.is_ascii_digit())
    }
    let copies: Vec<String> = defs
        .iter()
        .filter(|(name, own)| {
            let first = defs.get(base(name));
            base(name) != &name[..] && first.is_some_and(|first| keys(first).is_some() && keys(first) == keys(own))
        })
        .map(|(name, _)| name.clone())
        .collect();
    let mut out = Map::new();
    for (name, mut own) in defs {
        if copies.contains(&name) {
            continue;
        }
        if copies.iter().any(|copy| base(copy) == name) {
            let told = own["description"].as_str().unwrap_or_default();
            own["description"] = json!(format!(
                "{told} 칸마다의 값은 이것을 가리키는 자리에 함께 적힌 꼴을 따른다."
            ));
            if let Some(keys) = own["properties"].as_object_mut() {
                keys.values_mut().for_each(|own| *own = json!({}));
            }
        }
        out.insert(name, own);
    }
    let mut out = Value::Object(out);
    rename(&mut out, &copies);
    match out {
        Value::Object(out) => out,
        _ => Map::new(),
    }
}

fn keys(own: &Value) -> Option<Vec<&String>> {
    Some(own["properties"].as_object()?.keys().collect())
}

fn rename(value: &mut Value, copies: &[String]) {
    match value {
        Value::Array(own) => own.iter_mut().for_each(|own| rename(own, copies)),
        Value::Object(own) => {
            if let Some(Value::String(to)) = own.get_mut("$ref")
                && copies.iter().any(|copy| to.strip_prefix("#/$defs/") == Some(copy))
            {
                *to = to.trim_end_matches(|c: char| c.is_ascii_digit()).to_owned();
            }
            own.values_mut().for_each(|own| rename(own, copies));
        }
        _ => {}
    }
}

/// 긴 묶음을 열쇠마다의 한 줄 설명으로 바꾼다. `except`는 그대로 둔다.
fn shortened(how: &dyn Fn(&str) -> String, defs: Map<String, Value>, except: Option<&str>) -> Map<String, Value> {
    let short = defs.iter().map(|(name, own)| {
        let is_long = own["properties"].is_object() && own.to_string().len() > LONGEST;
        if !is_long || except == Some(&name[..]) {
            return (name.clone(), own.clone());
        }
        let lines = own["properties"].as_object().into_iter().flatten().map(|(key, own)| {
            let told = own["description"].as_str().unwrap_or_default().replace('\n', " ");
            let gap = if told.is_empty() { "" } else { " " };
            (key.clone(), json!(format!("{told}{gap}({})", shape(own, &defs))))
        });
        let own = json!({
            "type": "object",
            "description": own["description"],
            "keys": lines.collect::<Map<_, _>>(),
            "expand": how(name),
        });
        (name.clone(), own)
    });
    short.collect()
}

/// 값의 꼴을 짧게: `"10pt"`, `true|false`, `50..200`, `left|center`
fn shape(own: &Value, defs: &Map<String, Value>) -> String {
    if let Some(name) = own["$ref"].as_str().and_then(|own| own.strip_prefix("#/$defs/")) {
        return defs.get(name).map_or_else(|| name.to_owned(), |own| shape(own, defs));
    }
    let joined = |own: &[Value]| own.iter().map(|own| shape(own, defs)).collect::<Vec<_>>().join("|");
    let word = |own: &Value| own.as_str().map_or_else(|| own.to_string(), str::to_owned);
    if let Some(own) = own["examples"].as_array().and_then(|own| own.first()) {
        return own.to_string();
    }
    if let Some(own) = own["anyOf"].as_array() {
        return joined(own);
    }
    if let Some(own) = own["enum"].as_array() {
        return own.iter().map(word).collect::<Vec<_>>().join("|");
    }
    if let Some(own) = own.get("const") {
        return word(own);
    }
    if let Some(own) = own["properties"].as_object() {
        return format!("{{{}}}", own.keys().cloned().collect::<Vec<_>>().join(", "));
    }
    match own["type"].as_str() {
        Some("boolean") => "true|false".to_owned(),
        Some("integer" | "number") => match (own.get("minimum"), own.get("maximum")) {
            (Some(least), Some(most)) => format!("{least}..{most}"),
            _ => "수".to_owned(),
        },
        Some("array") => format!("[{}, …]", shape(&own["items"], defs)),
        Some("string") => "글".to_owned(),
        _ => "…".to_owned(),
    }
}

/// `roots`에서 따라가 닿는 정의만
fn needed<'a>(roots: impl IntoIterator<Item = &'a Value>, defs: &Map<String, Value>) -> Map<String, Value> {
    fn collect(value: &Value, defs: &Map<String, Value>, seen: &mut BTreeSet<String>) {
        match value {
            Value::Array(own) => own.iter().for_each(|own| collect(own, defs, seen)),
            Value::Object(own) => {
                let name = own
                    .get("$ref")
                    .and_then(Value::as_str)
                    .and_then(|own| own.strip_prefix("#/$defs/"));
                if let Some(name) = name
                    && seen.insert(name.to_owned())
                    && let Some(own) = defs.get(name)
                {
                    collect(own, defs, seen);
                }
                own.values().for_each(|own| collect(own, defs, seen));
            }
            _ => {}
        }
    }
    let mut seen = BTreeSet::new();
    roots.into_iter().for_each(|own| collect(own, defs, &mut seen));
    let kept = defs.iter().filter(|(name, _)| seen.contains(&name[..]));
    kept.map(|(name, own)| (name.clone(), own.clone())).collect()
}
