use super::score::{Glyph, Page, Truth};
use anyhow::Result;
use pdf_extract::{Document, MediaBox, OutputDev, OutputError, Transform, decode_text_string};
use regex::bytes::{Captures, Regex};
use std::panic::{AssertUnwindSafe, catch_unwind};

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

/// 쪽마다 그려진 글자와 자리
pub fn read(bytes: &[u8]) -> Result<Truth> {
    let document = Document::load_mem(&join_font_names(bytes)?)?;
    let count = document.get_pages().len();
    let mut collector = Collector {
        pages: vec![],
        height: 0.0,
    };
    // 이 라이브러리는 드문 글꼴에서 패닉한다. 채점 전체를 멈추지 않고 그 문서의 실패로 바꾼다.
    let unreadable = match catch_unwind(AssertUnwindSafe(|| pdf_extract::output_doc(&document, &mut collector))) {
        Ok(Ok(())) if collector.pages.len() == count => {
            return Ok(Truth {
                pages: collector.pages,
                unreadable: None,
            });
        }
        Ok(Ok(())) => "글자를 읽은 쪽의 수가 쪽수와 다르다".to_owned(),
        Ok(Err(error)) => error.to_string(),
        Err(_) => "글꼴을 해석하다 패닉했다".to_owned(),
    };
    Ok(Truth {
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

struct Collector {
    pages: Vec<Page>,
    height: f64,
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
                text: text.to_owned(),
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
