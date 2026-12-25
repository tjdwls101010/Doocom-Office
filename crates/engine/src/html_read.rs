//! HTML을 읽는다. 브라우저, 워드, 엑셀이 클립보드에 놓는 것처럼 닫지 않은 태그와 어긋난 짝이 있어도 글을 잃지 않는다.
//!
//! 성진: `<style>`의 규칙(CSS 클래스)은 보지 않고 `style` 속성과 태그의 뜻만 쓴다. 엑셀은 칸의 모양을 클래스로 적으므로 글과 칸만 온다. 그 모양까지 필요하다는 요청이 오면 선택자 해석을 더한다.

use crate::format::{
    border::BorderFormat,
    char::{CharFormat, StrikeFormat, UnderlineFormat},
    names::{Alignment, ScriptPosition},
    value::{Color, Length, OrNone, Scripts},
};
use doocom_geom::{color::Color as Rgb, unit::HwpUnit};

/// 이보다 깊은 태그는 바깥 것으로 본다. 끝없이 겹친 글이 스택을 넘치게 하지 못한다.
const DEEPEST: usize = 100;

/// 읽은 덩어리
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Text(TextBlock),
    Table(HtmlTable),
}

#[derive(Clone, Debug, PartialEq)]
pub struct HtmlTable {
    pub rows: Vec<Vec<Cell>>,
    pub caption: Vec<Block>,
    pub caption_below: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextBlock {
    pub runs: Vec<Run>,
    pub alignment: Option<Alignment>,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Plain,
    /// `level`은 0부터
    Heading {
        level: u8,
    },
    Bullet {
        level: u8,
    },
    Number {
        level: u8,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Run {
    Text(String, CharFormat),
    /// base64로 든 그림과 적힌 크기
    Picture(String, Option<HwpUnit>, Option<HwpUnit>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub blocks: Vec<Block>,
    pub columns: u16,
    pub rows: u16,
    pub border: BorderFormat,
}

pub fn read(html: &str) -> Vec<Block> {
    // 윈도의 클립보드는 복사한 부분을 이 표시로 감싼다.
    let start = html
        .find("<!--StartFragment-->")
        .map(|at| at + "<!--StartFragment-->".len());
    let end = html.rfind("<!--EndFragment-->");
    let html = match (start, end) {
        (Some(start), Some(end)) if start <= end => &html[start..end],
        _ => html,
    };
    let mut reader = Reader {
        tokens: tokens(html),
        at: 0,
        open: vec![],
    };
    let mut builder = Builder::default();
    reader.inside(&mut builder, &Look::default(), None, 0);
    builder.finish()
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Text(String),
    Open(String, Vec<(String, String)>),
    Close(String),
}

/// 태그와 글로 자른다. `script`와 `style`의 속은 글이 아니다.
fn tokens(html: &str) -> Vec<Token> {
    let mut out = vec![];
    let mut rest = html;
    while !rest.is_empty() {
        let Some(at) = rest.find('<') else {
            out.push(Token::Text(decoded(rest)));
            break;
        };
        if at > 0 {
            out.push(Token::Text(decoded(&rest[..at])));
            rest = &rest[at..];
        }
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
            continue;
        }
        let named = rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?'));
        if !named {
            // 태그가 아닌 부등호
            out.push(Token::Text("<".into()));
            rest = &rest[1..];
            continue;
        }
        let end = tag_end(rest);
        let tag = rest[1..end].trim_end_matches('/');
        rest = rest.get(end + 1..).unwrap_or("");
        if let Some(name) = tag.strip_prefix('/') {
            out.push(Token::Close(name.trim().to_ascii_lowercase()));
            continue;
        }
        if tag.starts_with(['!', '?']) {
            continue;
        }
        let split = tag.find(|c: char| c.is_whitespace()).unwrap_or(tag.len());
        let name = tag[..split].to_ascii_lowercase();
        if ["script", "style", "title", "template"].contains(&&name[..]) {
            let close = format!("</{name}");
            let found = rest.to_ascii_lowercase().find(&close);
            rest = found.map_or("", |at| &rest[at..]);
        }
        out.push(Token::Open(name, attributes(&tag[split..])));
    }
    out
}

/// 따옴표 안의 `>`는 태그의 끝이 아니다.
fn tag_end(text: &str) -> usize {
    let mut quote = None;
    for (at, character) in text.char_indices() {
        match (quote, character) {
            (Some(open), own) if own == open => quote = None,
            (None, '"' | '\'') => quote = Some(character),
            (None, '>') => return at,
            _ => {}
        }
    }
    // 닫지 않은 따옴표면 처음 나오는 `>`에서 끝낸다.
    text.find('>').unwrap_or(text.len())
}

fn attributes(text: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let end = rest.find(|c: char| c == '=' || c.is_whitespace()).unwrap_or(rest.len());
        let name = rest[..end].to_ascii_lowercase();
        rest = rest[end..].trim_start();
        let mut value = "";
        if let Some(given) = rest.strip_prefix('=') {
            let given = given.trim_start();
            let quote = given.chars().next().filter(|own| matches!(own, '"' | '\''));
            let (body, stop) = match quote {
                Some(quote) => (&given[1..], given[1..].find(quote)),
                None => (given, given.find(char::is_whitespace)),
            };
            let stop = stop.unwrap_or(body.len());
            value = &body[..stop];
            rest = body.get(stop + usize::from(quote.is_some())..).unwrap_or("");
        } else if end == 0 {
            // 이름도 값도 아닌 글자
            rest = rest.get(rest.chars().next().map_or(1, char::len_utf8)..).unwrap_or("");
        }
        rest = rest.trim_start();
        if !name.is_empty() {
            out.push((name, decoded(value)));
        }
    }
    out
}

fn decoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest
            .char_indices()
            .take(12)
            .find(|(_, own)| *own == ';')
            .map(|(at, _)| at);
        let known = end.and_then(|end| entity(&rest[1..end]).map(|own| (own, end)));
        match known {
            Some((own, end)) => {
                out.push(own);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

fn entity(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        return char::from_u32(code);
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "middot" => '·',
        "bull" => '•',
        "hellip" => '…',
        "ndash" => '–',
        "mdash" => '—',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "copy" => '©',
        "reg" => '®',
        "times" => '×',
        "deg" => '°',
        _ => return None,
    })
}

/// 바깥에서 물려받은 모양
#[derive(Clone, Default)]
struct Look {
    char: CharFormat,
    alignment: Option<Alignment>,
    kind: Kind,
    /// 겹친 목록. `true`면 번호 목록이다.
    lists: Vec<bool>,
    /// 빈칸과 줄바꿈을 그대로 둔다.
    pre: bool,
}

#[derive(Default)]
struct Builder {
    blocks: Vec<Block>,
    open: Option<TextBlock>,
}

impl Builder {
    fn text(&mut self, text: &str, look: &Look) {
        let started = self.open.as_ref().is_some_and(|own| !own.runs.is_empty());
        let mut out = String::new();
        if look.pre {
            for (at, line) in text.split('\n').enumerate() {
                if at > 0 {
                    self.push(&std::mem::take(&mut out), look);
                    // 빈 줄은 글이 없어도 한 문단이다.
                    self.open.get_or_insert_with(|| TextBlock {
                        runs: vec![],
                        alignment: look.alignment,
                        kind: look.kind,
                    });
                    self.close();
                }
                out.push_str(line.trim_end_matches('\r'));
            }
        } else {
            // 이어진 빈칸은 하나로 준다. 줄 처음의 빈칸은 없는 것이다.
            let mut space = !started || self.ends_with_space();
            for character in text.chars() {
                let blank = matches!(character, ' ' | '\n' | '\r' | '\t');
                if !(blank && space) {
                    out.push(if blank { ' ' } else { character });
                }
                space = blank;
            }
        }
        self.push(&out, look);
    }

    fn ends_with_space(&self) -> bool {
        let last = self.open.as_ref().and_then(|own| own.runs.last());
        matches!(last, Some(Run::Text(text, _)) if text.ends_with([' ', '\u{2028}']))
    }

    fn push(&mut self, text: &str, look: &Look) {
        if !text.is_empty() {
            self.run(Run::Text(text.to_owned(), look.char.clone()), look);
        }
    }

    fn run(&mut self, run: Run, look: &Look) {
        let own = self.open.get_or_insert_with(|| TextBlock {
            runs: vec![],
            alignment: look.alignment,
            kind: look.kind,
        });
        match (own.runs.last_mut(), run) {
            (Some(Run::Text(before, shape)), Run::Text(text, own)) if *shape == own => before.push_str(&text),
            (_, run) => own.runs.push(run),
        }
    }

    fn close(&mut self) {
        let Some(mut own) = self.open.take() else { return };
        if let Some(Run::Text(text, _)) = own.runs.last_mut() {
            let kept = text.trim_end_matches(' ').len();
            text.truncate(kept);
        }
        own.runs
            .retain(|run| !matches!(run, Run::Text(text, _) if text.is_empty()));
        self.blocks.push(Block::Text(own));
    }

    fn finish(mut self) -> Vec<Block> {
        self.close();
        self.blocks
    }
}

struct Reader {
    tokens: Vec<Token>,
    at: usize,
    /// 지금 들어와 있는 태그들. 바깥에서부터다.
    open: Vec<String>,
}

const BLOCKS: [&str; 26] = [
    "p",
    "div",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "li",
    "ul",
    "ol",
    "blockquote",
    "pre",
    "address",
    "article",
    "section",
    "header",
    "footer",
    "main",
    "figure",
    "figcaption",
    "dl",
    "dt",
    "dd",
    "center",
    "hr",
];
const EMPTY: [&str; 12] = [
    "br", "img", "hr", "meta", "link", "input", "col", "wbr", "area", "base", "source", "embed",
];

impl Reader {
    /// `until`이 닫힐 때까지 읽는다. 닫지 않은 채 바깥의 태그가 닫히면 거기서 멈춘다.
    fn inside(&mut self, out: &mut Builder, look: &Look, until: Option<&str>, depth: usize) {
        while let Some(token) = self.tokens.get(self.at).cloned() {
            match token {
                Token::Text(text) => {
                    self.at += 1;
                    out.text(&text, look);
                }
                Token::Close(name) => {
                    let own = until == Some(&name[..]);
                    if !own && self.open.contains(&name) {
                        return;
                    }
                    // 짝이 없는 닫는 태그는 지나간다.
                    self.at += 1;
                    if own {
                        return;
                    }
                }
                Token::Open(name, attributes) => {
                    // 닫지 않은 문단과 항목은 다음 것이 시작하면 끝난다.
                    let ends = match until {
                        Some("li") => name == "li",
                        Some("p") => BLOCKS.contains(&&name[..]) || name == "table",
                        Some("td" | "th") => ["td", "th", "tr"].contains(&&name[..]),
                        Some("caption") => [
                            "tr", "td", "th", "thead", "tbody", "tfoot", "colgroup", "col", "caption",
                        ]
                        .contains(&&name[..]),
                        _ => false,
                    };
                    if ends {
                        return;
                    }
                    self.at += 1;
                    self.element(&name, &attributes, out, look, depth);
                }
            }
        }
    }

    fn element(&mut self, name: &str, attributes: &[(String, String)], out: &mut Builder, look: &Look, depth: usize) {
        let get = |key: &str| {
            attributes
                .iter()
                .find(|(own, _)| own == key)
                .map(|(_, value)| &value[..])
        };
        let block = BLOCKS.contains(&name);
        match name {
            "br" => {
                // 글이 없는 줄의 `br`은 빈 문단 하나다.
                return out.run(Run::Text("\u{2028}".into(), look.char.clone()), look);
            }
            "img" => {
                let styles = declarations(get("style").unwrap_or(""));
                let size = |key: &str| {
                    let own = styles.iter().find(|(name, _)| name == key).map(|(_, value)| &value[..]);
                    own.or(get(key)).and_then(css_length)
                };
                let data = get("src").and_then(|own| own.strip_prefix("data:")?.split_once(";base64,"));
                if let Some((_, data)) = data {
                    let data: String = data.chars().filter(|own| !own.is_whitespace()).collect();
                    out.run(Run::Picture(data, size("width"), size("height")), look);
                }
                return;
            }
            "hr" => return out.close(),
            "table" => {
                out.close();
                let table = self.table(look, depth);
                if !table.rows.is_empty() {
                    out.blocks.push(Block::Table(table));
                } else {
                    out.blocks.extend(table.caption);
                }
                return;
            }
            _ if EMPTY.contains(&name) => return,
            _ => {}
        }
        if block {
            out.close();
        }
        let mut own = look.clone();
        apply_tag(name, &mut own);
        if let Some(align) = get("align").and_then(alignment) {
            own.alignment = Some(align);
        }
        apply_style(get("style").unwrap_or(""), &mut own);
        if name == "font" {
            if let Some(color) = get("color").and_then(css_color) {
                own.char.color = Some(Color(color));
            }
            if let Some(face) = get("face") {
                own.char.font = font_name(face).map(Scripts::All);
            }
        }
        if depth >= DEEPEST {
            return;
        }
        let before = out.blocks.len();
        // HTML 규격대로 `<pre>` 바로 뒤의 첫 줄바꿈 하나는 태그 줄바꿈이라 본문 빈 줄이 아니다.
        if name == "pre"
            && let Some(Token::Text(text)) = self.tokens.get_mut(self.at)
            && let Some(rest) = text.strip_prefix("\r\n").or_else(|| text.strip_prefix('\n'))
        {
            *text = rest.to_owned();
        }
        self.open.push(name.to_owned());
        self.inside(out, &own, Some(name), depth + 1);
        self.open.pop();
        if block {
            // 글이 없는 `<p></p>`도 빈 문단이다. 목록이나 묶음은 아니다.
            if ["p", "li"].contains(&name) && out.open.is_none() && out.blocks.len() == before {
                out.open = Some(TextBlock {
                    runs: vec![],
                    alignment: own.alignment,
                    kind: own.kind,
                });
            }
            out.close();
        }
    }

    fn table(&mut self, look: &Look, depth: usize) -> HtmlTable {
        let mut rows: Vec<Vec<Cell>> = vec![];
        let mut caption: Vec<Block> = vec![];
        let mut caption_below = false;
        self.open.extend(["table".to_owned(), "tr".into()]);
        while let Some(token) = self.tokens.get(self.at).cloned() {
            self.at += 1;
            match token {
                Token::Close(name) if name == "table" => break,
                Token::Open(name, attributes) if name == "caption" => {
                    let get = |key: &str| {
                        attributes
                            .iter()
                            .find(|(own, _)| own == key)
                            .map(|(_, value)| &value[..])
                    };
                    let mut own = Look {
                        lists: vec![],
                        kind: Kind::Plain,
                        ..look.clone()
                    };
                    own.alignment = get("align").and_then(alignment).or(own.alignment);
                    let style = get("style").unwrap_or("");
                    apply_style(style, &mut own);
                    if get("align").is_some_and(|own| own.eq_ignore_ascii_case("bottom"))
                        || declarations(style)
                            .into_iter()
                            .any(|(key, value)| key == "caption-side" && value.eq_ignore_ascii_case("bottom"))
                    {
                        caption_below = true;
                    }
                    let mut inside = Builder::default();
                    if depth < DEEPEST {
                        self.open.push(name);
                        self.inside(&mut inside, &own, Some("caption"), depth + 1);
                        self.open.pop();
                    }
                    caption.extend(inside.finish());
                }
                Token::Open(name, _) if name == "tr" => rows.push(vec![]),
                Token::Open(name, attributes) if name == "td" || name == "th" => {
                    let get = |key: &str| {
                        attributes
                            .iter()
                            .find(|(own, _)| own == key)
                            .map(|(_, value)| &value[..])
                    };
                    let span = |key: &str, most: u16| {
                        let own = get(key).and_then(|own| own.trim().parse::<u16>().ok());
                        own.unwrap_or(1).clamp(1, most)
                    };
                    let mut own = Look {
                        lists: vec![],
                        kind: Kind::Plain,
                        ..look.clone()
                    };
                    apply_tag(&name, &mut own);
                    own.alignment = get("align").and_then(alignment).or(own.alignment);
                    let style = get("style").unwrap_or("");
                    // 칸의 배경은 글의 음영이 아니다.
                    let fill = declarations(style)
                        .into_iter()
                        .filter(|(own, _)| own.starts_with("background"));
                    let fill = fill.filter_map(|(_, value)| css_color(&value)).next_back();
                    let fill = fill.or(get("bgcolor").and_then(css_color));
                    apply_style(style, &mut own);
                    own.char.shade.clone_from(&look.char.shade);
                    let mut inside = Builder::default();
                    if depth < DEEPEST {
                        self.open.push(name.clone());
                        self.inside(&mut inside, &own, Some(&name), depth + 1);
                        self.open.pop();
                    }
                    let cell = Cell {
                        blocks: inside.finish(),
                        columns: span("colspan", 250),
                        rows: span("rowspan", 5000),
                        border: BorderFormat {
                            fill: fill.map(|color| OrNone::Some(Color(color))),
                            ..BorderFormat::default()
                        },
                    };
                    match rows.last_mut() {
                        Some(row) => row.push(cell),
                        None => rows.push(vec![cell]),
                    }
                }
                _ => {}
            }
        }
        self.open.truncate(self.open.len() - 2);
        HtmlTable {
            rows,
            caption,
            caption_below,
        }
    }
}

fn apply_tag(name: &str, own: &mut Look) {
    match name {
        "b" | "strong" | "th" => own.char.bold = Some(true),
        "i" | "em" | "cite" => own.char.italic = Some(true),
        "u" | "ins" => own.char.underline = Some(OrNone::Some(UnderlineFormat::default())),
        "s" | "strike" | "del" => own.char.strike = Some(OrNone::Some(StrikeFormat::default())),
        "sup" => own.char.script = Some(OrNone::Some(ScriptPosition::Superscript)),
        "sub" => own.char.script = Some(OrNone::Some(ScriptPosition::Subscript)),
        "pre" => own.pre = true,
        "center" => own.alignment = Some(Alignment::Center),
        "ul" | "ol" => own.lists.push(name == "ol"),
        "li" => {
            let level = own.lists.len().saturating_sub(1).min(9) as u8;
            own.kind = match own.lists.last() {
                Some(true) => Kind::Number { level },
                _ => Kind::Bullet { level },
            };
        }
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            own.kind = Kind::Heading {
                level: name.as_bytes()[1] - b'1',
            };
        }
        _ => {}
    }
}

fn declarations(style: &str) -> Vec<(String, String)> {
    let own = style.split(';').filter_map(|own| own.split_once(':'));
    own.map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
        .collect()
}

fn apply_style(style: &str, own: &mut Look) {
    for (name, value) in declarations(style) {
        let lower = value.to_ascii_lowercase();
        let char = &mut own.char;
        match &name[..] {
            "font-family" => char.font = font_name(&value).map(Scripts::All).or(char.font.take()),
            "font-size" => {
                let size = css_length(&lower).filter(|own| (100..=409_600).contains(&own.0));
                char.size = size.map(Length).or(char.size);
            }
            "color" => char.color = css_color(&lower).map(Color).or(char.color),
            "background-color" | "background" => {
                if let Some(color) = css_color(&lower) {
                    char.shade = Some(OrNone::Some(Color(color)));
                }
            }
            "font-weight" => {
                let heavy = lower.parse::<u32>().map_or(lower.starts_with("bold"), |own| own >= 600);
                char.bold = Some(heavy);
            }
            "font-style" => char.italic = Some(lower.starts_with("italic") || lower.starts_with("oblique")),
            "text-decoration" | "text-decoration-line" => {
                if lower.contains("underline") {
                    char.underline = Some(OrNone::Some(UnderlineFormat::default()));
                }
                if lower.contains("line-through") {
                    char.strike = Some(OrNone::Some(StrikeFormat::default()));
                }
                if lower.starts_with("none") {
                    (char.underline, char.strike) = (Some(OrNone::None), Some(OrNone::None));
                }
            }
            "vertical-align" => match &lower[..] {
                "super" => char.script = Some(OrNone::Some(ScriptPosition::Superscript)),
                "sub" => char.script = Some(OrNone::Some(ScriptPosition::Subscript)),
                _ => {}
            },
            "text-align" => own.alignment = alignment(&lower).or(own.alignment),
            "white-space" => own.pre = lower.starts_with("pre") && lower != "pre-line",
            _ => {}
        }
    }
}

fn alignment(own: &str) -> Option<Alignment> {
    Some(match &own.trim().to_ascii_lowercase()[..] {
        "left" | "start" => Alignment::Left,
        "right" | "end" => Alignment::Right,
        "center" => Alignment::Center,
        "justify" => Alignment::Justify,
        _ => return None,
    })
}

/// 첫 글꼴의 이름. `serif`처럼 글꼴이 아닌 것은 고르지 않는다.
fn font_name(own: &str) -> Option<String> {
    let names = own.split(',').map(|own| own.trim().trim_matches(['"', '\'']).trim());
    let generic = [
        "serif",
        "sans-serif",
        "monospace",
        "cursive",
        "fantasy",
        "system-ui",
        "inherit",
        "initial",
    ];
    let mut real = names
        .filter(|own| !own.is_empty() && !own.starts_with('-') && !generic.contains(&&own.to_ascii_lowercase()[..]));
    real.next().map(str::to_owned)
}

fn css_length(own: &str) -> Option<HwpUnit> {
    let own = own.trim();
    let at = own
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(own.len());
    let number: f64 = own[..at].parse().ok()?;
    let unit = match own[at..].trim() {
        "pt" => 100.0,
        // 96dpi
        "px" | "" => 75.0,
        "in" => 7200.0,
        "cm" => 7200.0 / 2.54,
        "mm" => 7200.0 / 25.4,
        "pc" => 1200.0,
        _ => return None,
    };
    let length = number * unit;
    (length > 0.0 && length <= 1_000_000.0).then(|| HwpUnit(length.round() as i32))
}

fn css_color(own: &str) -> Option<Rgb> {
    let own = own.trim().to_ascii_lowercase();
    let rgb = |red, green, blue| Some(Rgb { red, green, blue });
    if let Some(hex) = own.strip_prefix('#') {
        let digit = |at: usize, wide: usize| u8::from_str_radix(hex.get(at * wide..(at + 1) * wide)?, 16).ok();
        return match hex.len() {
            3 => rgb(digit(0, 1)? * 17, digit(1, 1)? * 17, digit(2, 1)? * 17),
            6 => rgb(digit(0, 2)?, digit(1, 2)?, digit(2, 2)?),
            _ => None,
        };
    }
    if let Some(inside) = own
        .strip_prefix("rgb")
        .and_then(|own| own.trim_start_matches('a').strip_prefix('('))
    {
        let inside = inside.trim_end_matches(')');
        let parts: Vec<f64> = inside
            .split([',', ' ', '/'])
            .filter_map(|own| own.trim().parse().ok())
            .collect();
        // 완전히 투명한 배경은 없는 것이다.
        return match parts[..] {
            [_, _, _, 0.0] => None,
            [red, green, blue, ..] => rgb(red as u8, green as u8, blue as u8),
            _ => None,
        };
    }
    match &own[..] {
        "black" => rgb(0, 0, 0),
        "white" => rgb(255, 255, 255),
        "red" => rgb(255, 0, 0),
        "green" => rgb(0, 128, 0),
        "blue" => rgb(0, 0, 255),
        "yellow" => rgb(255, 255, 0),
        "gray" | "grey" => rgb(128, 128, 128),
        "orange" => rgb(255, 165, 0),
        "purple" => rgb(128, 0, 128),
        "navy" => rgb(0, 0, 128),
        _ => None,
    }
}
