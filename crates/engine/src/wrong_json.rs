//! 인자를 읽다 난 오류를 우리말로 옮긴다. `serde_json`의 문장은 영어이고, 이 저장소의 타입이 낸 문장은 이미 우리말이다.

use std::fmt::Write;

/// JSON을 읽지 못한 까닭. 인자의 이름과 값은 원문 그대로 백틱 안에 둔다. 아는 문장이 아니면 그대로 돌려준다.
///
/// 성진: `serde`와 `serde_json`의 문장을 글로 알아본다. 두 라이브러리가 문장을 바꾸면 영어가 새어 나오고, `tests/wording.rs`가 그것을 잡는다.
pub fn told(error: &serde_json::Error) -> String {
    let whole = error.to_string();
    let place = format!(" at line {} column {}", error.line(), error.column());
    let Some(own) = whole.strip_suffix(&place) else {
        return sentence(&whole);
    };
    format!("{}({}번째 줄, {}바이트째)", sentence(own), error.line(), error.column())
}

fn sentence(own: &str) -> String {
    let quoted = |rest: &str| rest.split('`').nth(1).unwrap_or(rest).to_owned();
    if let Some(rest) = own.strip_prefix("unknown field ") {
        return format!("`{}`라는 인자는 없다. {}", quoted(rest), choices(rest));
    }
    if let Some(rest) = own.strip_prefix("unknown variant ") {
        return format!("`{}`라는 값은 없다. {}", quoted(rest), choices(rest));
    }
    if let Some(rest) = own.strip_prefix("missing field ") {
        return format!("`{}`를 적지 않았다", quoted(rest));
    }
    if let Some(rest) = own.strip_prefix("duplicate field ") {
        return format!("`{}`를 두 번 적었다", quoted(rest));
    }
    for start in ["invalid type: ", "invalid value: ", "invalid length "] {
        let parts = own.strip_prefix(start).and_then(|rest| rest.rsplit_once(", expected "));
        if let Some((given, wanted)) = parts {
            let given = if start == "invalid length " {
                format!("{given}개")
            } else {
                given_value(given)
            };
            // `"none"`도 받는 값은 그렇다는 우리말이 뒤에 붙어 온다.
            let (wanted, more) = wanted.split_at(wanted.find(". ").unwrap_or(wanted.len()));
            let wanted = wanted_value(wanted);
            let (one, other) = (object(&wanted), object(&given));
            return format!("{wanted}{one} 적을 자리에 {given}{other} 적었다{more}");
        }
    }
    let syntax = [
        (
            "EOF while parsing",
            "JSON이 끝나지 않았는데 글이 끝났다. 닫는 괄호나 따옴표를 확인한다",
        ),
        ("trailing characters", "JSON이 끝난 뒤에 글이 더 있다"),
        ("trailing comma", "마지막 것 뒤에 쉼표가 있다"),
        ("key must be a string", "열쇠를 큰따옴표로 두르지 않았다"),
        (
            "control character",
            "글 안에 줄바꿈이나 탭이 그대로 있다. `\\n`, `\\t`로 적는다",
        ),
        ("invalid escape", "글 안의 역빗금이 틀렸다. 역빗금은 `\\\\`로 적는다"),
        ("invalid unicode code point", "글 안의 `\\u` 뒤의 번호가 틀렸다"),
        ("lone leading surrogate", "글 안의 `\\u` 뒤의 번호가 틀렸다"),
        ("unexpected end of hex escape", "글 안의 `\\u` 뒤의 번호가 틀렸다"),
        ("invalid number", "수의 꼴이 틀렸다"),
        ("number out of range", "수가 너무 크다"),
        ("recursion limit exceeded", "너무 깊이 겹쳤다"),
        ("expected value", "값이 올 자리에 값이 없다"),
        (
            "expected ident",
            "`true`, `false`, `null`이 아닌 낱말이 있다. 글이면 큰따옴표로 두른다",
        ),
    ];
    if let Some((_, own)) = syntax.iter().find(|(start, _)| own.starts_with(start)) {
        return (*own).to_owned();
    }
    match own.strip_prefix("expected ") {
        // expected `,` or `}`
        Some(rest) if rest.starts_with('`') => format!("{}가 올 자리다", rest.replace(" or ", "나 ")),
        _ => own.to_owned(),
    }
}

/// ``unknown field `a`, expected one of `b`, `c` ``에서 쓸 수 있는 것
fn choices(rest: &str) -> String {
    let Some((_, known)) = rest.split_once(", expected ") else {
        return "여기에는 적을 것이 없다".to_owned();
    };
    let known = known.strip_prefix("one of ").unwrap_or(known).replace(" or ", ", ");
    format!("쓸 수 있는 것: {known}")
}

/// 받은 값: ``integer `3` ``, `string "가"`, `sequence`
fn given_value(own: &str) -> String {
    let named = |name: &str| own.strip_prefix(name).map(str::trim);
    for number in ["integer", "floating point"] {
        if let Some(own) = named(number) {
            return format!("수 {own}");
        }
    }
    if let Some(own) = named("boolean") {
        return own.to_owned();
    }
    if let Some(own) = named("string").or_else(|| named("character")) {
        return format!("글 {own}");
    }
    match own {
        "null" | "unit value" | "Option value" => "`null`".to_owned(),
        "sequence" => "목록(`[…]`)".to_owned(),
        "map" => "묶음(`{…}`)".to_owned(),
        _ => own.to_owned(),
    }
}

/// 받으려던 값: `a string`, `struct Insert`, `u16`
fn wanted_value(own: &str) -> String {
    let is_number = |own: &str| {
        let digits = own.trim_start_matches(['u', 'i', 'f']);
        own.len() > digits.len() && (digits == "size" || digits.parse::<u8>().is_ok())
    };
    let own = own.strip_prefix("a nonzero ").unwrap_or(own);
    match own {
        "a string" | "string" | "a borrowed string" => "글".to_owned(),
        "a character" | "a char" => "글자 하나".to_owned(),
        "a boolean" => "`true`나 `false`".to_owned(),
        "a sequence" | "sequence" => "목록(`[…]`)".to_owned(),
        "map with a single key" => "열쇠가 하나인 묶음(`{…}`)".to_owned(),
        "string or map" => "글이나 묶음(`{…}`)".to_owned(),
        "variant identifier" | "field identifier" => "이름".to_owned(),
        own if is_number(own) => "수".to_owned(),
        own if ["a map", "map", "struct ", "internally tagged", "adjacently tagged"]
            .iter()
            .any(|start| own.starts_with(start)) =>
        {
            "묶음(`{…}`)".to_owned()
        }
        _ => own.to_owned(),
    }
}

/// 앞의 말에 붙는 "을"이나 "를". 괄호와 백틱은 읽지 않는다.
fn object(own: &str) -> &'static str {
    let mut text = String::new();
    let mut depth = 0;
    for letter in own.chars() {
        match letter {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ if depth == 0 => drop(text.write_char(letter)),
            _ => {}
        }
    }
    let last = text.trim_end_matches(['`', '"', ' ']).chars().last();
    match last {
        Some(last @ '가'..='힣') if !(last as u32 - '가' as u32).is_multiple_of(28) => "을",
        // 읽는 소리가 받침으로 끝나는 숫자: 영, 일, 삼, 육, 칠, 팔
        Some('0' | '1' | '3' | '6' | '7' | '8') => "을",
        Some('l' | 'L') => "을",
        _ => "를",
    }
}
