//! 문서를 바꾸지 않고 들여다본다. CLI의 `inspect`가 내보내는 것을 여기서 만든다.

use crate::{address::Address, edit::has_objects, files::FileFormat, session::Session};
use doocom_model::{
    paragraph::{ControlKind, Inline, LINE_BREAK, Paragraph},
    position::ParagraphPath,
};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

/// 문서의 값싼 요약
#[derive(Debug, Serialize)]
pub struct Summary {
    pub format: &'static str,
    /// 파일 내용의 해시. 스크립트의 `rev`에 그대로 넣는다.
    pub rev: String,
    pub pages: usize,
    pub sections: usize,
    /// 본문의 문단 수. 표나 글상자 안의 문단은 세지 않는다.
    pub paragraphs: usize,
    /// 본문의 글자 수(빈칸 포함)
    pub characters: usize,
    /// 본문에 있는 개체의 종류와 수
    pub objects: BTreeMap<&'static str, usize>,
    pub warnings: Vec<String>,
}

/// 본문의 글 한 토막
#[derive(Debug, Serialize)]
pub struct TextPart {
    pub rev: String,
    pub paragraphs: Vec<TextParagraph>,
    /// 뒤가 더 있으면 이어 읽을 문단의 주소
    pub next: Option<Address>,
}

#[derive(Debug, Serialize)]
pub struct TextParagraph {
    pub at: Address,
    /// 이 문단이 시작하는 쪽
    pub page: Option<usize>,
    /// 주소의 글자 자리와 맞도록 컨트롤은 U+FFFC 한 글자로, 문단 안의 줄 나눔은 U+2028로 적는다.
    pub text: String,
    /// 개체가 있어 아직 글을 고칠 수 없으면 `false`다.
    pub editable: bool,
}

impl Session {
    pub fn summary(&mut self) -> Summary {
        let pages = self.pages().iter().len();
        let mut objects = BTreeMap::new();
        let mut characters = 0;
        let mut locked = 0;
        for (_, paragraph) in self.document().paragraphs() {
            characters += paragraph.plain_text().chars().count();
            locked += usize::from(has_objects(paragraph));
            for inline in paragraph.inlines() {
                if let Inline::Control(control) = inline
                    && let Some(name) = object_name(control.kind)
                {
                    *objects.entry(name).or_default() += 1;
                }
            }
        }
        let mut warnings = vec![];
        if locked > 0 {
            warnings.push(format!(
                "표나 그림 같은 개체가 있는 문단 {locked}개는 아직 배치를 계산하지 못한다. 쪽수가 실제와 다를 수 있고, 그 문단의 글은 고칠 수 없다"
            ));
        }
        Summary {
            format: match self.format() {
                FileFormat::Hwp => "hwp",
                FileFormat::Hwpx => "hwpx",
            },
            rev: self.revision().to_owned(),
            pages,
            sections: self.document().sections.len(),
            paragraphs: self.document().paragraphs().count(),
            characters,
            objects,
            warnings,
        }
    }

    /// `from`부터 문단 `limit`개의 글. `query`가 있으면 그 말이 든 문단만 센다.
    pub fn text(&mut self, from: Option<&ParagraphPath>, limit: usize, query: Option<&str>) -> TextPart {
        let mut starts: HashMap<ParagraphPath, usize> = HashMap::new();
        for (number, page) in self.pages().iter().enumerate() {
            for line in page.lines() {
                starts.entry(line.path.clone()).or_insert(number + 1);
            }
        }
        let matching = |paragraph: &Paragraph| query.is_none_or(|query| paragraph.plain_text().contains(query));
        let mut rest = self
            .document()
            .paragraphs()
            .filter(|(path, paragraph)| from.is_none_or(|from| path >= from) && matching(paragraph));
        let paragraphs = rest
            .by_ref()
            .take(limit)
            .map(|(path, paragraph)| TextParagraph {
                page: starts.get(&path).copied(),
                at: path.into(),
                text: addressable_text(paragraph),
                editable: !has_objects(paragraph),
            })
            .collect();
        TextPart {
            rev: self.revision().to_owned(),
            paragraphs,
            next: rest.next().map(|(path, _)| path.into()),
        }
    }
}

fn addressable_text(paragraph: &Paragraph) -> String {
    let units = paragraph
        .units()
        .iter()
        .map(|unit| if *unit == LINE_BREAK { 0x2028 } else { *unit });
    char::decode_utf16(units)
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

fn object_name(kind: ControlKind) -> Option<&'static str> {
    Some(match kind {
        ControlKind::Table => "표",
        ControlKind::Shape => "그림·도형",
        ControlKind::Equation => "수식",
        ControlKind::HeaderFooter => "머리말·꼬리말",
        ControlKind::Note => "각주·미주",
        ControlKind::FieldBegin => "필드",
        ControlKind::Form => "양식 개체",
        ControlKind::Bookmark => "책갈피",
        _ => return None,
    })
}
