//! 모양을 명령의 인자로 적는 꼴. 읽을 때도 같은 꼴이라, 읽은 것을 그대로 다른 곳에 줄 수 있다.
//!
//! 값마다 적지 않으면 "그대로 둔다"는 뜻이다. 그래서 바꿀 것만 적은 꾸러미가 되고, 여러 모양을 함께 읽을 때는 서로 같은 것만 적은 꾸러미가 된다.

pub mod border;
pub mod char;
pub mod names;
pub mod number;
pub mod object;
pub mod para;
pub mod value;

use serde::Serialize;
use serde_json::{Map, Value};

/// 적은 것만 남긴 JSON. 적지 않은 것은 열쇠도 없다.
pub fn json(own: &impl Serialize) -> Value {
    fn without_nulls(value: Value) -> Value {
        match value {
            Value::Object(own) => {
                let kept = own.into_iter().filter(|(_, value)| !value.is_null());
                Value::Object(kept.map(|(key, value)| (key, without_nulls(value))).collect())
            }
            other => other,
        }
    }
    without_nulls(serde_json::to_value(own).unwrap_or_default())
}

/// 여러 모양이 함께 갖는 값과, 서로 달라 "섞임"인 값의 이름. 이름은 `font.hangul`처럼 안쪽까지 적는다.
pub fn uniform(values: impl IntoIterator<Item = Value>) -> (Value, Vec<String>) {
    let mut values = values.into_iter();
    let mut same = values.next().unwrap_or_else(|| Value::Object(Map::new()));
    let mut mixed = vec![];
    values.for_each(|other| keep_same(&mut same, &other, "", &mut mixed));
    mixed.sort();
    mixed.dedup();
    (same, mixed)
}

fn keep_same(same: &mut Value, other: &Value, name: &str, mixed: &mut Vec<String>) {
    let (Value::Object(same), Value::Object(other)) = (same, other) else {
        return;
    };
    let full = |key: &str| match name {
        "" => key.to_owned(),
        _ => format!("{name}.{key}"),
    };
    // 한쪽에만 적힌 것도 서로 다른 것이다.
    mixed.extend(other.keys().filter(|key| !same.contains_key(*key)).map(|key| full(key)));
    same.retain(|key, own| {
        let Some(other) = other.get(key) else {
            mixed.push(full(key));
            return false;
        };
        if own.is_object() && other.is_object() {
            keep_same(own, other, &full(key), mixed);
            return true;
        }
        let equal = own == other;
        if !equal {
            mixed.push(full(key));
        }
        equal
    });
}

/// `old`가 `new`로 바뀔 때 `own`에서 함께 바뀔 것. `own`이 이미 `old`와 다르게 갖고 있던 값은 빠진다.
pub fn followed(old: &Value, new: &Value, own: &Value) -> Value {
    let (Value::Object(old), Value::Object(new)) = (old, new) else {
        return Value::Null;
    };
    let mut out = Map::new();
    for (key, new) in new {
        let (before, own) = (old.get(key), own.get(key));
        if before == Some(new) {
            continue;
        }
        if let (Some(before @ Value::Object(_)), Value::Object(_), Some(own @ Value::Object(_))) = (before, new, own) {
            let inside = followed(before, new, own);
            if inside.as_object().is_some_and(|inside| !inside.is_empty()) {
                out.insert(key.clone(), inside);
            }
        } else if before == own {
            out.insert(key.clone(), new.clone());
        }
    }
    Value::Object(out)
}
