use super::{
    list::sha256,
    score::{Digest, Glyph, Page, Truth},
};
use anyhow::Result;
use pdf_extract::{Document, MediaBox, OutputDev, OutputError, Transform, decode_text_string};
use regex::bytes::{Captures, Regex};
use std::{
    fs,
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
};

/// 정답으로 쓸 수 있는 PDF인가. cairo나 PDFium이 다시 만든 PDF는 다른 엔진의 조판일 수 있다.
pub fn made_by_hancom(bytes: &[u8]) -> bool {
    let producer = || -> Option<String> {
        let document = Document::load_mem(bytes).ok()?;
        let (_, info) = document.dereference(document.trailer.get(b"Info").ok()?).ok()?;
        let (_, producer) = document.dereference(info.as_dict().ok()?.get(b"Producer").ok()?).ok()?;
        decode_text_string(producer).ok()
    };
    producer().is_some_and(|producer| producer.starts_with("Hancom PDF"))
}

/// 인쇄하면서 `이름.hwp 2026-11-20 오후 8:57 22쪽 중 1쪽` 같은 머리글을 찍은 PDF인가. 문서에 없는 글이라 어떤 엔진도 맞힐 수 없다.
pub fn has_print_header(bytes: &[u8]) -> bool {
    let Ok(stamp) = regex::Regex::new(r"\.hwpx?20\d\d-\d{1,2}-\d{1,2}(오[전후])?\d{1,2}:\d\d") else {
        return false;
    };
    let first_page = read(bytes)
        .ok()
        .and_then(|truth| truth.pages.into_iter().next())
        .unwrap_or_default();
    let text: String = first_page
        .iter()
        .flat_map(|glyph| glyph.text.chars())
        .filter(|c| !c.is_whitespace())
        .collect();
    stamp.is_match(&text)
}

/// 읽어 둔 정답이 있으면 그것을, 없으면 읽어서 남긴다. PDF 수천 개를 읽는 데 채점 시간의 대부분이 들기 때문이다. `name`은 `bytes`의 SHA-256이다.
pub fn remembered(bytes: &[u8], name: &str) -> Result<Truth> {
    // 읽거나 비교하는 코드와 라이브러리가 바뀌면 폴더의 이름이 달라져 새로 읽는다.
    let code = [
        include_str!("pdf.rs"),
        include_str!("score.rs"),
        include_str!("../../../Cargo.lock"),
    ];
    let code = sha256(code.concat().as_bytes());
    let file = PathBuf::from("target/corpus/truth")
        .join(&code[..12])
        .join(format!("{name}.json"));
    let known = fs::read(&file).ok().and_then(|own| serde_json::from_slice(&own).ok());
    if let Some(known) = known {
        return Ok(known);
    }
    let raw = read(bytes)?;
    let truth = Truth {
        pages: raw.pages.iter().map(Digest::of).collect(),
        unreadable: raw.unreadable,
    };
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
        // 쓰다 끊긴 파일을 다음에 읽지 않게 다 쓴 뒤에 제 이름을 준다.
        let mut own = tempfile::NamedTempFile::new_in(folder)?;
        serde_json::to_writer(&mut own, &truth)?;
        own.persist(&file)?;
    }
    Ok(truth)
}

/// PDF에서 읽은 그대로의 쪽들
pub struct Raw {
    pub pages: Vec<Page>,
    pub unreadable: Option<String>,
}

/// 쪽마다 그려진 글자와 자리
pub fn read(bytes: &[u8]) -> Result<Raw> {
    let document = Document::load_mem(&join_font_names(bytes)?)?;
    let count = document.get_pages().len();
    let mut collector = Collector {
        pages: vec![],
        height: 0.0,
        has_equations: has_equation_font(&document),
    };
    // 이 라이브러리는 드문 글꼴에서 패닉한다. 채점 전체를 멈추지 않고 그 문서의 실패로 바꾼다.
    let unreadable = match catch_unwind(AssertUnwindSafe(|| pdf_extract::output_doc(&document, &mut collector))) {
        Ok(Ok(())) if collector.pages.len() == count => {
            return Ok(Raw {
                pages: collector.pages,
                unreadable: None,
            });
        }
        Ok(Ok(())) => "글자를 읽은 쪽의 수가 쪽수와 다르다".to_owned(),
        Ok(Err(error)) => error.to_string(),
        Err(_) => "글꼴을 해석하다 패닉했다".to_owned(),
    };
    Ok(Raw {
        pages: vec![Page::new(); count],
        unreadable: Some(unreadable),
    })
}

/// 한글은 글꼴 이름의 공백을 `#20`으로 바꾸지 않고 `/BaseFont /HCI Poppy`처럼 적기도 한다. 문법에 어긋나 라이브러리가 그 객체를 버리고, 그 글꼴로 쓴 글자를 모두 잃는다.
/// 이름 안의 공백을 같은 길이의 다른 글자로 바꾼다. 길이가 같아야 xref의 위치가 맞는다.
fn join_font_names(bytes: &[u8]) -> Result<Vec<u8>> {
    let name = Regex::new(r"(?-u)/(?:BaseFont|FontName)\s*/[^\s/<>\[\]()]+(?: [^\s/<>\[\]()]+)+")?;
    let joined = name.replace_all(bytes, |found: &Captures| {
        let mut found = found[0].to_vec();
        let at = found.iter().rposition(|byte| *byte == b'/').unwrap_or(0);
        found[at..]
            .iter_mut()
            .filter(|byte| **byte == b' ')
            .for_each(|byte| *byte = b'_');
        found
    });
    Ok(joined.into_owned())
}

/// 한글의 수식 글꼴이 든 PDF인가
fn has_equation_font(document: &Document) -> bool {
    let names = document.objects.values().filter_map(|own| {
        let (_, own) = document.dereference(own.as_dict().ok()?.get(b"BaseFont").ok()?).ok()?;
        Some(String::from_utf8_lossy(own.as_name().ok()?).to_lowercase())
    });
    names
        .into_iter()
        .any(|name| name.contains("hyhwpeq") || name.contains("hancomeqn"))
}

/// 한글의 수식 글꼴이 전용 코드로 적은 글자의 뜻. 한글은 PDF에 뜻을 따로 적지 않는다. 수식 스크립트와 PDF의 글자를 짝지어 알아냈다. 분수선이나 괄호의 조각처럼 글자가 아닌 것은 전용 코드 그대로 두고, 비교할 때 빠진다.
fn equation_letter(c: char) -> char {
    const GREEK_CAPITALS: &str = "ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΣΤΥΦΧΨΩ";
    const GREEK: &str = "αβγδεζηθικλμνξοπρστυφχψω";
    let code = u32::from(c);
    let nth = |letters: &str, first: u32| letters.chars().nth((code - first) as usize);
    let known = match code {
        0xe000..=0xe019 => char::from_u32(code - 0xe000 + u32::from('A')),
        0xe0e5..=0xe0fe => char::from_u32(code - 0xe0e5 + u32::from('a')),
        0xe034..=0xe03d => nth("1234567890", 0xe034),
        0xe085..=0xe09c => nth(GREEK_CAPITALS, 0xe085),
        0xe09d..=0xe0b4 => nth(GREEK, 0xe09d),
        0xe03e => Some('!'),
        0xe042 => Some('%'),
        0xe044..=0xe04d => nth("()−=+[]{}|", 0xe044),
        0xe04f => Some(':'),
        0xe052..=0xe056 => nth(",./<>", 0xe052),
        0xe05b => Some('∫'),
        0xe067 => Some('∑'),
        0xe068 => Some('∏'),
        0xe0c8 => Some('°'),
        _ => None,
    };
    known.unwrap_or(c)
}

struct Collector {
    pages: Vec<Page>,
    height: f64,
    has_equations: bool,
}

impl OutputDev for Collector {
    fn begin_page(&mut self, _: u32, media_box: &MediaBox, _: Option<(f64, f64, f64, f64)>) -> Result<(), OutputError> {
        self.height = media_box.ury;
        self.pages.push(vec![]);
        Ok(())
    }

    fn output_character(
        &mut self,
        transform: &Transform,
        _: f64,
        _: f64,
        font_size: f64,
        text: &str,
    ) -> Result<(), OutputError> {
        if let Some(page) = self.pages.last_mut() {
            let vertical_scale = transform.m21.hypot(transform.m22);
            page.push(Glyph {
                x: transform.m31,
                y: self.height - transform.m32,
                size: font_size * vertical_scale,
                text: match self.has_equations {
                    true => text.chars().map(equation_letter).collect(),
                    false => text.to_owned(),
                },
                in_picture: false,
            });
        }
        Ok(())
    }

    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
}
