use crate::layout::{Align, Boxed, Class, Limits, Style};
use crate::symbols::{FUNCTIONS, glyph};
use crate::{Equation, FontMetrics};
use doocom_geom::color::Color;
use std::ops::Range;

const MAX_BYTES: usize = 32_768;
const MAX_TOKENS: usize = 4_096;
const MAX_DEPTH: usize = 32;
const MAX_SIZE: f64 = 65_536.0;
const MAX_FONT_NAME: usize = 256;

#[derive(Clone)]
struct Token<'a> {
    raw: &'a str,
    command: String,
    start: usize,
}

impl Token<'_> {
    // PDF의 'r^n-1', 'a+b OVER c+d', '(x OVER y)'는 빈칸과 '{'·'}' 묶음 경계까지 일반 기호·괄호를 한 항으로 잇는다.
    fn joins(&self, previous: &Self) -> bool {
        self.start == previous.range().end
            && !matches!(
                self.command.as_str(),
                "{" | "}"
                    | "~"
                    | "`"
                    | "&"
                    | "#"
                    | "left"
                    | "right"
                    | "^"
                    | "_"
                    | "sup"
                    | "sub"
                    | "lsup"
                    | "lsub"
                    | "from"
                    | "to"
                    | "over"
                    | "atop"
                    | "choose"
            )
            && !matches!(previous.command.as_str(), "}" | "~" | "`")
            && !self.raw.starts_with('"')
            && !previous.raw.starts_with('"')
    }

    fn range(&self) -> Range<usize> {
        self.start..self.start + self.raw.len()
    }
}

const COMMANDS: &[&str] = &[
    "rm",
    "it",
    "bold",
    "unbold",
    "scale",
    "color",
    "over",
    "atop",
    "choose",
    "binom",
    "sqrt",
    "root",
    "of",
    "sup",
    "sub",
    "from",
    "to",
    "lsup",
    "lsub",
    "left",
    "right",
    "bigg",
    "big",
    "not",
    "rel",
    "buildrel",
    "cases",
    "pile",
    "lpile",
    "rpile",
    "eqalign",
    "matrix",
    "pmatrix",
    "bmatrix",
    "dmatrix",
    "col",
    "lcol",
    "rcol",
    "ladder",
    "sladder",
    "longdiv",
    "acute",
    "grave",
    "dot",
    "ddot",
    "hat",
    "check",
    "tilde",
    "bar",
    "vec",
    "dyad",
    "under",
    "arch",
    "overline",
    "underline",
];

fn is_keyword_case(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.iter().all(u8::is_ascii_lowercase)
        || bytes.iter().all(u8::is_ascii_uppercase)
        || (bytes.first().is_some_and(u8::is_ascii_uppercase) && bytes[1..].iter().all(u8::is_ascii_lowercase))
}

// 한글 PDF의 'rmW simZ', 'F primeF', 'rmbar', 'triangleDAE', 'a OVERline b'는 소문자·대문자·첫글자 대문자(TitleCase)인 가장 긴 등록 이름을 토막 머리에서 읽는다. FOOBAR의 BAR처럼 일반 글자 뒤의 이름은 자동으로 떼지 않는다.
fn word_len(word: &str) -> usize {
    let lower = word.to_ascii_lowercase();
    for len in (2..=word.len().min(16)).rev() {
        let raw = &word[..len];
        if !is_keyword_case(raw) {
            continue;
        }
        let name = &lower[..len];
        let whole = len == word.len();
        let command = COMMANDS.contains(&name) && (whole || !matches!(name, "of" | "to" | "col" | "lcol" | "rcol"));
        let symbol = (FUNCTIONS.contains(&name) || glyph(raw).is_some())
            && (whole || len > 2 || !raw.bytes().all(|c| c.is_ascii_uppercase()));
        if command || symbol {
            return len;
        }
    }
    word.char_indices()
        .skip(1)
        .find(|&(i, _)| word[i..].starts_with("RIGHT") || word[i..].starts_with("LEFT"))
        .map_or(word.len(), |(i, _)| i)
}

fn lex(input: &str) -> (Vec<Token<'_>>, usize) {
    let end = input.floor_char_boundary(input.len().min(MAX_BYTES));
    let prefix = &input[..end];
    let mut tokens = Vec::new();
    let mut pos = 0;
    while pos < end && tokens.len() < MAX_TOKENS {
        let rest = &prefix[pos..];
        let Some(first) = rest.chars().next() else { break };
        if first.is_whitespace() {
            pos += first.len_utf8();
            continue;
        }
        let len = if first == '"' {
            rest[1..].find('"').map_or(rest.len(), |index| index + 2)
        } else if first == '\\' {
            let word = rest[1..].bytes().take_while(u8::is_ascii_alphabetic).count();
            if word == 0 {
                1 + rest[1..].chars().next().map_or(0, char::len_utf8)
            } else {
                1 + word
            }
        } else if first.is_ascii_alphabetic() {
            let word = rest.bytes().take(64).take_while(u8::is_ascii_alphabetic).count();
            // 명령 이름의 최대 길이만 살피면 붙여 쓴 긴 입력도 한 번씩만 훑는다.
            word_len(&rest[..word.min(64)])
        } else if first.is_ascii_digit() {
            let mut len = rest.bytes().take_while(u8::is_ascii_digit).count();
            let tail = &rest[len..];
            if tail.starts_with('.') && tail.as_bytes().get(1).is_some_and(u8::is_ascii_digit) {
                len += 1 + tail[1..].bytes().take_while(u8::is_ascii_digit).count();
            }
            len
        } else {
            [
                "<=>", "<->", "|->", "...", ">>>", "<<<", "->", "<-", "=>", "<=", ">=", "!=", "<>", "==", "<<", ">>",
                "+-", "-+", "||",
            ]
            .iter()
            .find(|s| rest.starts_with(**s))
            .map_or(first.len_utf8(), |s| s.len())
        };
        let raw = &prefix[pos..pos + len];
        let command = if raw.bytes().all(|c| c.is_ascii_alphabetic()) && !is_keyword_case(raw) {
            raw.to_owned()
        } else {
            raw.to_ascii_lowercase()
        };
        tokens.push(Token {
            raw,
            command,
            start: pos,
        });
        pos += len;
    }
    (tokens, pos)
}

pub(crate) fn render(input: &str, size: f64, color: Color, font: &str, metrics: &dyn FontMetrics) -> Equation {
    let (tokens, end) = lex(input);
    let size = if size.is_finite() {
        size.clamp(1.0, MAX_SIZE)
    } else {
        1.0
    };
    let style = Style::new(size, color);
    let font = &font[..font.floor_char_boundary(font.len().min(MAX_FONT_NAME))];
    let mut parser = Parser {
        tokens,
        next: 0,
        font,
        metrics,
        unparsed: Vec::new(),
        roman: false,
        bold: false,
    };
    let mut body = parser.lines(style, &[], 0, Align::Left);
    if end < input.len() {
        parser.unparsed.push(end..input.len());
        body = Boxed::row(vec![body, parser.text("…", style)], style.size);
    }
    if body.items.is_empty() {
        body = Boxed::row(vec![body, Boxed::empty(size)], style.size);
    }
    let (drawing, baseline) = body.finish();
    parser.unparsed.sort_unstable_by_key(|r| (r.start, r.end));
    parser.unparsed.dedup();
    Equation {
        drawing,
        baseline,
        unparsed: parser.unparsed,
    }
}

struct Parser<'a> {
    tokens: Vec<Token<'a>>,
    next: usize,
    font: &'a str,
    metrics: &'a dyn FontMetrics,
    unparsed: Vec<Range<usize>>,
    /// 지금의 글씨체. 'bar{rmPB}=k'의 k도 정체다. 묶음 안에서 바꾼 것이 묶음 밖까지 이어진다.
    roman: bool,
    bold: bool,
}

impl<'a> Parser<'a> {
    fn at(&self) -> &str {
        self.tokens.get(self.next).map_or("", |t| &t.command)
    }

    fn take(&mut self) -> Option<Token<'a>> {
        let token = self.tokens.get(self.next)?.clone();
        self.next += 1;
        Some(token)
    }

    fn eat(&mut self, command: &str) -> bool {
        if self.at() == command {
            self.next += 1;
            true
        } else {
            false
        }
    }

    fn text(&self, text: &str, style: Style) -> Boxed {
        Boxed::text(text, self.font, self.metrics, style)
    }

    fn bad(&mut self, token: &Token<'_>, style: Style) -> Boxed {
        self.unparsed.push(token.range());
        self.text(token.raw, Style { roman: true, ..style })
    }

    fn style(&mut self, style: &mut Style) -> bool {
        match self.at() {
            // 'boldrmFPP''의 글자는 굵게 재지 않는다. rm이 bold를 거둔다.
            "rm" => (self.roman, self.bold) = (true, false),
            "it" => self.roman = false,
            "bold" => self.bold = true,
            "unbold" => self.bold = false,
            "scale" => {
                let Some(scale) = self
                    .tokens
                    .get(self.next + 1)
                    .and_then(|t| t.raw.parse::<f64>().ok())
                    .filter(|own| !own.is_nan())
                else {
                    return false;
                };
                *style = style.scaled((scale.clamp(1.0, 400.0) / 100.0).min(MAX_SIZE / style.size));
                self.next += 1;
            }
            _ => return false,
        }
        self.next += 1;
        true
    }

    fn rows(&mut self, mut style: Style, stops: &[&str], depth: usize) -> Vec<Vec<Boxed>> {
        let mut rows = Vec::new();
        loop {
            let mut cells = Vec::new();
            loop {
                cells.push(self.cell(&mut style, stops, depth));
                if !self.eat("&") {
                    break;
                }
            }
            rows.push(cells);
            if !self.eat("#") {
                return rows;
            }
        }
    }

    fn lines(&mut self, style: Style, stops: &[&str], depth: usize, align: Align) -> Boxed {
        let mut rows = self.rows(style, stops, depth);
        if rows.len() == 1 && rows[0].len() == 1 {
            return rows.pop().and_then(|mut row| row.pop()).unwrap_or_default();
        }
        Boxed::grid(rows, &[], align, style)
    }

    fn cell(&mut self, style: &mut Style, stops: &[&str], depth: usize) -> Boxed {
        let mut pieces = Vec::<(Boxed, bool)>::new();
        let mut previous = None;
        let mut fractions = 0;
        while !self.at().is_empty() && !matches!(self.at(), "#" | "&") && !stops.contains(&self.at()) {
            if self.style(style) {
                // 'x=it -1'에서 '='의 뒤는 벌어지고 '-'의 앞은 붙는다. 글씨체를 바꾸는 명령이 빈 항처럼 사이에 놓인다.
                pieces.push((Boxed::default(), true));
                previous = None;
                continue;
            }
            let Some(token) = self.tokens.get(self.next).cloned() else {
                break;
            };
            if matches!(self.at(), "over" | "atop" | "choose") {
                self.next += 1;
                if pieces.is_empty() || !self.has_operand() || fractions >= 4 {
                    pieces.push((self.bad(&token, *style), false));
                } else {
                    let mut start = pieces.len() - 1;
                    while start > 0 && pieces[start].1 {
                        start -= 1;
                    }
                    let top = Boxed::row(pieces.drain(start..).map(|(b, _)| b).collect(), style.size);
                    let bottom = self.denominator(*style, depth);
                    let mut fraction = Boxed::fraction(top, bottom, token.command == "over", *style);
                    if token.command == "choose" {
                        fraction = self.fenced(fraction, "(", ")", *style);
                    }
                    pieces.push((fraction, false));
                    fractions += 1;
                }
                previous = None;
            } else {
                let attach = previous.is_some_and(|last| token.joins(&self.tokens[last]));
                let body = self.unit(style, depth);
                fractions = 0;
                pieces.push((body, attach));
                previous = Some(self.next - 1);
            }
        }
        if pieces.len() == 1 {
            return pieces.pop().map_or_else(Boxed::default, |(body, _)| body);
        }
        Boxed::row(pieces.into_iter().map(|(body, _)| body).collect(), style.size)
    }

    fn has_operand(&self) -> bool {
        !matches!(
            self.at(),
            "" | "}" | "right" | "#" | "&" | "over" | "atop" | "choose" | "^" | "_" | "sup" | "sub" | "from"
        )
    }

    fn denominator(&mut self, style: Style, depth: usize) -> Boxed {
        self.term(style, depth, true).unwrap_or_default()
    }

    fn term(&mut self, mut style: Style, depth: usize, postfix: bool) -> Option<Boxed> {
        while self.style(&mut style) {}
        if !self.has_operand() {
            return None;
        }
        let grouped = self.at() == "{";
        let mut parts = Vec::new();
        loop {
            parts.push(if postfix {
                self.unit(&mut style, depth)
            } else {
                self.atom(style, depth)
            });
            if grouped || !self.has_operand() || !self.tokens[self.next].joins(&self.tokens[self.next - 1]) {
                break;
            }
            if !postfix && matches!(self.at(), "prime" | "'") {
                break;
            }
            while self.style(&mut style) {}
            if !self.has_operand() {
                break;
            }
        }
        Some(if parts.len() == 1 {
            parts.pop().unwrap_or_default()
        } else {
            Boxed::row(parts, style.size)
        })
    }

    fn operand(&mut self, mut style: Style, depth: usize) -> Option<Boxed> {
        while self.style(&mut style) {}
        self.has_operand().then(|| self.atom(style, depth))
    }

    /// 장식을 받는 것. 'bar PF''의 선은 프라임까지, 'bar BH_1'의 선은 첨자까지 덮는다.
    fn decorated(&mut self, style: Style, depth: usize) -> Option<Boxed> {
        let mut style = style;
        while self.style(&mut style) {}
        if !self.has_operand() {
            return None;
        }
        let grouped = self.at() == "{";
        let mut parts = vec![if grouped {
            self.atom(style, depth)
        } else {
            self.unit(&mut style, depth)
        }];
        while !grouped
            && matches!(self.at(), "prime" | "'")
            && self.tokens[self.next].joins(&self.tokens[self.next - 1])
        {
            parts.push(self.atom(style, depth));
        }
        Some(Boxed::row(parts, style.size))
    }

    fn unit(&mut self, style: &mut Style, depth: usize) -> Boxed {
        let base_style = *style;
        let mut base = self.atom(base_style, depth);
        let big = !matches!(base.limits, Limits::Side);
        let [mut right_up, mut right_down, mut left_up, mut left_down] = [None, None, None, None];
        let mut has_right = false;
        let mut has_left = false;
        for _ in 0..4 {
            if depth >= MAX_DEPTH {
                break;
            }
            let saved = self.next;
            let mut script_style = *style;
            // 'rm C it _{r}'의 it는 앞 글자를 보존하고 첨자의 글씨체를 바꾼다.
            while self.style(&mut script_style) {}
            let slot = match self.at() {
                "^" | "sup" => &mut right_up,
                "_" | "sub" | "from" => &mut right_down,
                "to" if !matches!(base.limits, Limits::Side) => &mut right_up,
                "lsup" => &mut left_up,
                "lsub" => &mut left_down,
                _ => {
                    self.next = saved;
                    break;
                }
            };
            if slot.is_some() {
                self.next = saved;
                break;
            }
            let Some(marker) = self.take() else { break };
            *style = script_style;
            let small = script_style.script();
            *slot = Some(
                self.term(small, depth + 1, false)
                    .unwrap_or_else(|| self.bad(&marker, small)),
            );
            if matches!(marker.command.as_str(), "lsup" | "lsub") {
                has_left = true;
            } else {
                has_right = true;
            }
        }
        if has_right {
            base = Boxed::scripts(base, right_up, right_down, false, base_style);
        }
        if has_left {
            base = Boxed::scripts(base, left_up, left_down, true, base_style);
        }
        if big && self.at() == "{" && !matches!(self.after_operand(), Some("over" | "atop" | "choose")) {
            // 'lim _{n->inf} {b _{n}} =6'의 '=' 앞은 붙는다. 큰 기호 뒤의 묶음은 그 기호의 항이다.
            let term = self.unit(style, depth);
            base = Boxed::row(vec![base, term], base_style.size).closed();
        }
        base
    }

    fn atom(&mut self, style: Style, depth: usize) -> Boxed {
        let Some(token) = self.take() else {
            return Boxed::default();
        };
        if depth >= MAX_DEPTH {
            return self.bad(&token, style);
        }
        let inner = depth + 1;
        let style = Style {
            roman: self.roman,
            bold: self.bold,
            ..style
        };
        let name = token.command.as_str();
        match name {
            "{" => self.group(&token, style, inner),
            "left" => self.delimiters(&token, style, inner),
            // 'it _{7} rm P it _{4}'처럼 앞에 놓인 아래첨자가 있는 조합·순열 표기다.
            "_" | "sub" | "^" | "sup"
                if self.has_operand() && !(name == "^" && self.after_operand() == Some("sqrt")) =>
            {
                let script = self.term(style.script(), inner, false);
                let (upper, lower) = if matches!(name, "^" | "sup") {
                    (script, None)
                } else {
                    (None, script)
                };
                Boxed::scripts(Boxed::default().of(Class::Ordinary), upper, lower, false, style)
            }
            "sqrt" | "root" => self.root(&token, style, inner),
            "^" if self.after_operand() == Some("sqrt") => {
                let index = self.operand(style.scaled(0.504), inner);
                self.eat("sqrt");
                let body = self.operand(style, inner).unwrap_or_else(|| self.bad(&token, style));
                Boxed::radical(body, index, style)
            }
            "binom" => {
                let Some(top) = self.operand(style, inner) else {
                    return self.bad(&token, style);
                };
                let Some(bottom) = self.operand(style, inner) else {
                    return Boxed::row(vec![self.bad(&token, style), top], style.size);
                };
                self.fenced(Boxed::fraction(top, bottom, false, style), "(", ")", style)
            }
            "matrix" | "pmatrix" | "bmatrix" | "dmatrix" | "cases" | "pile" | "lpile" | "rpile" | "eqalign"
            | "ladder" | "sladder" => self.table(&token, style, inner),
            "box" if self.at() == "{" => self
                .operand(style, inner)
                .map_or_else(Boxed::default, |body| Boxed::frame(body, style)),
            "longdiv" => self.long_division(&token, style, inner),
            "bigg" | "big" if matches!(self.at(), "(" | ")" | "[" | "]" | "|" | "/") => {
                let printed = self.take().map_or("", |next| next.raw);
                self.text(printed, style)
            }
            "bigg" | "big" => self.operand(style, inner).unwrap_or_else(|| self.bad(&token, style)),
            "acute" | "grave" | "dot" | "ddot" | "hat" | "check" | "tilde" | "bar" | "vec" | "dyad" | "under"
            | "arch" | "not" | "overline" | "underline" => self.decorated(style, inner).map_or_else(
                || self.bad(&token, style),
                |body| {
                    body.accent(
                        match name {
                            "overline" => "bar",
                            "underline" => "under",
                            _ => name,
                        },
                        style,
                    )
                },
            ),
            "rel" | "buildrel" => {
                let Some(arrow) = self.relation_base(style, inner) else {
                    return self.bad(&token, style);
                };
                let Some(upper) = self.operand(style, inner) else {
                    return Boxed::row(vec![self.bad(&token, style), arrow], style.size);
                };
                let lower = if name == "rel" {
                    self.operand(style, inner)
                } else {
                    None
                };
                Boxed::relation(arrow, upper, lower, style)
            }
            "color" => self.color(&token, style, inner),
            "~" => Boxed::space(0.5 * style.size),
            "`" => Boxed::space(style.size / 8.0),
            "}" => {
                self.unparsed.push(token.range());
                Boxed::default()
            }
            "right" => {
                self.fence_glyph();
                self.unparsed.push(token.range());
                Boxed::default()
            }
            "scale" | "col" | "lcol" | "rcol" | "^" | "_" | "sup" | "sub" | "lsub" | "lsup" | "from" => {
                self.bad(&token, style)
            }
            "\u{e04d}" => self.text("|", style),
            _ => self.literal(&token, style),
        }
    }

    fn literal(&mut self, token: &Token<'_>, style: Style) -> Boxed {
        let name = token.command.as_str();
        if token.raw.starts_with('"') {
            if token.raw.len() > 1 && token.raw.ends_with('"') {
                return self.text(&token.raw[1..token.raw.len() - 1], Style { roman: true, ..style });
            }
            return self.bad(token, style);
        }
        if token.raw.starts_with('\\') {
            return match token.raw {
                "\\{" | "\\}" | "\\#" | "\\&" | "\\_" | "\\^" | "\\%" | "\\$" | "\\~" | "\\|" | "\\\\" => {
                    self.text(&token.raw[1..], style)
                }
                _ => self.bad(token, style),
            };
        }
        if token.raw != "\u{f0040}"
            && token.raw.chars().any(|ch| {
                ch.is_control()
                    || matches!(ch, '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{ffffd}' | '\u{100000}'..='\u{10fffd}')
            })
        {
            return self.bad(token, style);
        }
        if token.raw.len() > 3
            && token.raw.bytes().all(|b| b.is_ascii_alphabetic())
            && name != "of"
            && token.raw.bytes().any(|b| b.is_ascii_lowercase())
            && self.at() == "{"
            && !FUNCTIONS.contains(&name)
            && glyph(token.raw).is_none()
        {
            return self.bad(token, style);
        }
        if matches!(name, "'" | "prime") {
            return self.text("′", style);
        }
        let function = FUNCTIONS.contains(&name);
        if let Some(symbol) = glyph(token.raw).filter(|_| !function || name == "deg") {
            let limits = match name {
                "int" | "integral" | "oint" | "dint" | "tint" | "odint" | "otint" | "iint" | "iiint" | "oiint"
                | "oiiint" => Limits::Integral,
                "sum" | "prod" | "coprod" | "union" | "inter" => Limits::Center,
                _ => Limits::Side,
            };
            if name == "deg" {
                // '90DEG'의 도 기호는 글자로 적은 '90°'보다 넓은 틀을 쓴다.
                let mut body = self.text(symbol, style);
                body.widen(0.75 * style.size, style);
                return body;
            }
            if name.starts_with("small") {
                // 'smallprod _{3}'의 기호는 1em 틀을 쓴다.
                let mut body = self.text(symbol, style);
                body.widen(style.size, style);
                return body;
            }
            let body = if !matches!(limits, Limits::Side) {
                Boxed::big_operator(symbol, self.font, self.metrics, style, limits, MAX_SIZE)
            } else {
                self.text(symbol, style)
            };
            let body = body.of(class(name));
            return if on_axis(name) { body.centered(style) } else { body };
        }
        let limiting = matches!(name, "lim" | "limsup" | "liminf" | "max" | "min");
        // 한글은 'x le cos`y'처럼 이름으로 적은 기호 바로 뒤의 함수 이름을 함수로 읽지 않는다. 아래에 한계를 두는 lim은 읽는다.
        let after_symbol = !limiting
            && self.next.checked_sub(2).is_some_and(|before| {
                let before = self.tokens[before].raw;
                before.bytes().all(|own| own.is_ascii_alphabetic()) && glyph(before).is_some()
            });
        let em = style.size;
        let style = if matches!(name, "lim" | "limsup" | "liminf") {
            style.scaled((1.20_f64).min(MAX_SIZE / style.size))
        } else {
            style
        };
        // 명세의 내장 함수는 정체다. 등록되지 않은 영단어는 변수일 수도 있어 그대로 표시한다.
        let body = self.text(
            if function && token.raw != "Lim" && token.raw != "Pr" && token.raw != "Exp" {
                name
            } else {
                token.raw
            },
            Style {
                roman: (function && !after_symbol) || style.roman,
                ..style
            },
        );
        if limiting {
            return body.function(em);
        }
        let body = body.of(class(name));
        if matches!(name, "(" | ")" | "[" | "]" | "|") {
            return body.delimiter(style);
        }
        if on_axis(name) { body.centered(style) } else { body }
    }

    fn relation_base(&mut self, mut style: Style, depth: usize) -> Option<Boxed> {
        while self.style(&mut style) {}
        if let Some(token) = self.tokens.get(self.next)
            && let Some(symbol) = glyph(token.raw)
        {
            self.next += 1;
            return Some(self.text(symbol, style));
        }
        self.operand(style, depth)
    }

    fn group(&mut self, open: &Token<'_>, style: Style, depth: usize) -> Boxed {
        let body = self.lines(style, &["}", "right"], depth, Align::Left);
        if !self.eat("}") {
            self.unparsed.push(open.range());
        }
        body
    }

    fn fence_glyph(&mut self) -> Option<&'a str> {
        let token = self.tokens.get(self.next)?;
        let glyph = match token.raw {
            "(" | ")" | "[" | "]" | "{" | "}" | "|" | "||" | "<" | ">" | "." => token.raw,
            "\\{" => "{",
            "\\}" => "}",
            "\\|" => "‖",
            raw => glyph(raw).filter(|g| {
                matches!(
                    *g,
                    "(" | ")" | "[" | "]" | "{" | "}" | "|" | "‖" | "⟨" | "⟩" | "⌊" | "⌋" | "⌈" | "⌉"
                )
            })?,
        };
        self.next += 1;
        Some(glyph)
    }

    fn has_matching_right(&self) -> bool {
        let mut lefts = 0usize;
        let mut braces = 0usize;
        for token in self.tokens.iter().skip(self.next) {
            match token.command.as_str() {
                "{" => braces += 1,
                "}" if braces == 0 => return false,
                "}" => braces -= 1,
                "left" if braces == 0 => lefts += 1,
                "right" if braces == 0 && lefts == 0 => return true,
                "right" if braces == 0 => lefts -= 1,
                _ => {}
            }
        }
        false
    }

    fn delimiters(&mut self, open: &Token<'_>, style: Style, depth: usize) -> Boxed {
        let Some(left) = self.fence_glyph() else {
            return self.bad(open, style);
        };
        let implicit = if self.has_matching_right() {
            ""
        } else {
            match left {
                "(" => ")",
                "[" => "]",
                _ => "",
            }
        };
        let body = self.lines(style, &["right", "}", implicit], depth, Align::Left);
        if !implicit.is_empty() && self.eat(implicit) {
            // 'left(x,~y)'의 닫는 괄호는 짝을 맞춘 것이 아니라 그냥 글자라 앞이 벌어진다.
            let body = Boxed::row(vec![body, Boxed::space(0.07 * style.size)], style.size);
            return Boxed {
                last: Class::Close,
                ..self.fenced(body, left, implicit, style)
            };
        }
        if self.at() != "right" {
            self.unparsed.push(open.range());
            return self.fenced(body, left, ".", style);
        }
        let Some(right) = self.take() else { return body };
        if let Some(close) = self.fence_glyph() {
            self.fenced(body, left, close, style)
        } else {
            let missing = self.bad(&right, style);
            Boxed::row(vec![self.fenced(body, left, ".", style), missing], style.size)
        }
    }

    fn fenced(&self, body: Boxed, left: &str, right: &str, style: Style) -> Boxed {
        let delimiter = |ch| {
            let printed = match ch {
                "." => return Boxed::default(),
                "<" => "⟨",
                ">" => "⟩",
                "||" => "‖",
                _ => ch,
            };
            let mut own = self.text(printed, style).delimiter(style);
            // 'LEFT [ 1,~2 RIGHT ]', 'LEFT |  2k+3 RIGHT |', 'LEFT { a _{n} RIGHT }'의 괄호는 모두 0.5em이다. 둥근 괄호만 글꼴의 폭을 따른다.
            if !matches!(printed, "(" | ")") {
                own.widen(0.5 * style.size, style);
            }
            own
        };
        Boxed::fenced(body, delimiter(left), delimiter(right))
    }

    fn after_operand(&self) -> Option<&str> {
        let token = self.tokens.get(self.next)?;
        if token.raw == "{" {
            let mut level = 1;
            for (index, token) in self.tokens.iter().enumerate().skip(self.next + 1) {
                match token.command.as_str() {
                    "{" => level += 1,
                    "}" => level -= 1,
                    _ => continue,
                }
                if level == 0 {
                    return self.tokens.get(index + 1).map(|t| t.command.as_str());
                }
            }
            return None;
        }
        let mut end = self.next + 1;
        while let Some(next) = self.tokens.get(end)
            && next.joins(&self.tokens[end - 1])
        {
            end += 1;
        }
        self.tokens.get(end).map(|t| t.command.as_str())
    }

    fn root(&mut self, token: &Token<'_>, style: Style, depth: usize) -> Boxed {
        let index = if self.after_operand() == Some("of") {
            let index = self.term(style.scaled(0.504), depth, false);
            self.eat("of");
            index
        } else {
            None
        };
        if !self.has_operand() {
            return self.bad(token, style);
        }
        let body = if self.at() == "{" {
            self.atom(style, depth)
        } else {
            self.term(style, depth, true).unwrap_or_default()
        };
        Boxed::radical(body, index, style)
    }

    fn color(&mut self, token: &Token<'_>, style: Style, depth: usize) -> Boxed {
        if self.at() != "{" {
            return self.bad(token, style);
        }
        let channels = self.tokens.get(self.next + 1..self.next + 7).and_then(|t| {
            if [t[1].raw, t[3].raw, t[5].raw] != [",", ",", "}"] {
                return None;
            }
            Some(Color {
                red: t[0].raw.parse().ok()?,
                green: t[2].raw.parse().ok()?,
                blue: t[4].raw.parse().ok()?,
            })
        });
        let Some(color) = channels else {
            return self.bad(token, style);
        };
        let start = self.next;
        self.next += 7;
        self.operand(Style { color, ..style }, depth).unwrap_or_else(|| {
            self.next = start;
            self.bad(token, style)
        })
    }

    fn long_division(&mut self, token: &Token<'_>, mut style: Style, depth: usize) -> Boxed {
        let Some(divisor) = self.operand(style, depth) else {
            return self.bad(token, style);
        };
        let Some(quotient) = self.operand(style, depth) else {
            return Boxed::row(vec![self.bad(token, style), divisor], style.size);
        };
        if !self.eat("{") {
            return Boxed::row(vec![self.bad(token, style), divisor, quotient], style.size);
        }
        let mut rows = Vec::new();
        loop {
            let manual = matches!(self.at(), "~" | "`");
            rows.push((self.cell(&mut style, &["}", "right"], depth), manual));
            if !self.eat("#") {
                break;
            }
        }
        let body = Boxed::long_division(divisor, quotient, rows, style);
        if self.eat("}") {
            body
        } else {
            Boxed::row(vec![self.bad(token, style), body], style.size)
        }
    }

    fn table(&mut self, token: &Token<'_>, style: Style, depth: usize) -> Boxed {
        let grouped = self.eat("{");
        let column_form = matches!(self.at(), "col" | "lcol" | "rcol");
        if !grouped && !column_form {
            return self.bad(token, style);
        }
        let name = token.command.as_str();
        let mut body = if column_form {
            self.columns(style, depth)
        } else {
            let rows = self.rows(style, &["}", "right"], depth);
            let align = match name {
                "lpile" | "cases" | "eqalign" => Align::Left,
                "rpile" => Align::Right,
                _ => Align::Center,
            };
            if matches!(name, "ladder" | "sladder") {
                Boxed::ladder(rows, name == "sladder", style)
            } else if name == "eqalign" && rows.iter().any(|row| row.len() > 1) {
                Boxed::aligned_grid(rows, style)
            } else {
                Boxed::grid(rows, &[], align, style)
            }
        };
        if grouped && column_form {
            let tail = self.lines(style, &["}", "right"], depth, Align::Left);
            body = Boxed::row(vec![body, tail], style.size);
        }
        let body = match name {
            "pmatrix" => self.fenced(body, "(", ")", style),
            "bmatrix" => self.fenced(body, "[", "]", style),
            "dmatrix" => self.fenced(body, "|", "|", style),
            "cases" => self.fenced(body, "{", ".", style),
            _ => body,
        };
        if !grouped || self.eat("}") {
            body
        } else if name == "cases" {
            self.unparsed.push(token.range());
            body
        } else {
            Boxed::row(vec![self.bad(token, style), body], style.size)
        }
    }

    fn columns(&mut self, style: Style, depth: usize) -> Boxed {
        let mut aligns = Vec::new();
        let mut rows = Vec::<Vec<(usize, Boxed)>>::new();
        while matches!(self.at(), "col" | "lcol" | "rcol") {
            let Some(col) = self.take() else { break };
            let index = aligns.len();
            aligns.push(match col.command.as_str() {
                "lcol" => Align::Left,
                "rcol" => Align::Right,
                _ => Align::Center,
            });
            let column = if self.eat("{") {
                let mut column = self.rows(style, &["}", "right"], depth);
                if !self.eat("}") {
                    column.push(vec![self.bad(&col, style)]);
                }
                column
            } else {
                vec![vec![self.bad(&col, style)]]
            };
            // 열마다 행 수가 다른 입력도 실제 셀 수만큼만 저장한다.
            for (n, cells) in column.into_iter().enumerate() {
                if n == rows.len() {
                    rows.push(Vec::new());
                }
                rows[n].push((index, Boxed::row(cells, style.size)));
            }
        }
        Boxed::indexed_grid(rows, &aligns, Align::Center, style)
    }
}

/// 기호 양옆의 간격을 정하는 갈래. 한글이 저장한 너비로 확인한 것만 벌린다.
fn class(name: &str) -> Class {
    match name {
        "=" | "==" | "<=" | ">=" | "<" | ">" | "le" | "ge" | "leq" | "geq" | ":" | "equiv" | "cdots" | "subset" => {
            Class::Relation
        }
        "+" | "-" | "+-" | "-+" | "plusminus" | "minusplus" | "times" | "divide" | "div" | "!=" | "<>" | "ne"
        | "neq" | "sim" | "bullet" | "notin" => Class::Binary,
        "(" | "[" => Class::Open,
        ")" | "]" => Class::Close,
        "," => Class::Comma,
        _ => Class::Ordinary,
    }
}

fn on_axis(name: &str) -> bool {
    (matches!(class(name), Class::Binary | Class::Relation) && name != ":")
        || matches!(
            name,
            "->" | "<-" | "<->" | "=>" | "<=>" | "rarrow" | "larrow" | "to" | "inf" | "infinity" | "cdot"
        )
}
