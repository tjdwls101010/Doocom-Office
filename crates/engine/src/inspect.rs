//! 문서를 바꾸지 않고 들여다본다. CLI의 `inspect`가 내보내는 것을 여기서 만든다.

mod check;
mod contents;
mod formats;
mod laid_out;
mod lines;
mod scope;

use crate::{
    address::Address, files::FileFormat, format::value::Length, queries::kind_of, registry::CommandError,
    session::Session, templates::Unfilled,
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    paragraph::{Control, ControlKind, Inline, LINE_BREAK, Paragraph},
    position::ParagraphPath,
    protection::Protection,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::Path,
};

pub use check::{MissingFont, SubstitutedFont};
pub(crate) use formats::brief;
pub use laid_out::Overflow;
pub(crate) use laid_out::Whereabouts;
pub(crate) use lines::differing;
pub use scope::Scope;

/// `inspect`로 볼 수 있는 부분
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Text,
    Lines,
    Outline,
    Tables,
    Styles,
    Looks,
    Objects,
    Fields,
    Formats,
    Layout,
    Check,
}

impl Part {
    pub const ALL: [Part; 11] = [
        Part::Text,
        Part::Lines,
        Part::Outline,
        Part::Tables,
        Part::Styles,
        Part::Looks,
        Part::Objects,
        Part::Fields,
        Part::Formats,
        Part::Layout,
        Part::Check,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Part::Text => "text",
            Part::Lines => "lines",
            Part::Outline => "outline",
            Part::Tables => "tables",
            Part::Styles => "styles",
            Part::Looks => "looks",
            Part::Objects => "objects",
            Part::Fields => "fields",
            Part::Formats => "formats",
            Part::Layout => "layout",
            Part::Check => "check",
        }
    }

    /// 무엇이 나오는지. 도움말에 쓴다.
    pub fn describes(self) -> &'static str {
        match self {
            Part::Text => {
                "문단마다의 주소와 글. 표 칸, 글상자, 각주, 머리말 안의 문단까지. --query로 찾으면 문단마다 맞은 자리(matches의 from, to)가 있어 그 한 곳만 text.replace나 char.format에 줄 수 있고, 맨 위의 matches는 맞은 횟수다(total은 문단의 수)"
            }
            Part::Lines => {
                "문단마다 한 줄, 표는 줄마다 한 줄. [주소 · 그 문단의 사실들] 글. 쪽은 바뀔 때만, 스타일은 usual_style이 아닐 때만 적는다. 섞인 모양(자간과 장평만 다른 것은 빼고)과 글 사이의 것은 ⟦1⟧…⟦/1⟧, ⟦n1⟧로 적으며 text.rewrite에 그대로 돌려준다. 표의 줄에서 c1은 그 줄의 첫 칸이고 ¶는 그 칸의 다음 문단이다: [s1/p4/t1/r2]의 c3은 s1/p4/t1/r2c3/p1. 칸의 사실은 c3[번호 1.]: 글, ¶[번호 2.] 글처럼 글 앞의 대괄호에 있다. c3↓은 글에 |나 ¶가 있어 다음 줄에 따로 적은 칸이다. --limit과 상관없이 글이 1만 6천 자쯤이면 끊고 next를 준다"
            }
            Part::Looks => {
                "어느 모양이 어느 문단들에 있는지, 많은 것부터. 첫 모양은 온전하고 나머지는 그것과 다른 것만이다. char는 char.format의 set, para는 para.format의 set에 그대로 넣고, list는 list.number나 list.bullet로 만든다. 자간과 장평은 줄을 맞추려고 낱말마다 다르기도 해 뺐다. 문단 하나의 모양은 --part formats로 본다. alike는 같은 자리에서 같은 기호(1., □, ㅇ)로 시작하는데 글자 모양이 갈린 문단들이고, 뒤의 것은 첫 모양과 다른 것만 적는다. format.match가 고른 것들을 맞춘다"
            }
            Part::Outline => "개요 문단(제목)의 주소, 수준, 번호, 글",
            Part::Tables => {
                "표마다의 주소, 행과 열의 수, 칸마다의 주소와 글. 빈칸도 나온다. 합친 칸에는 덮는 행이나 열의 수(rows, columns)가 있다. at은 칸의 첫 문단이고, 문단이 여럿인 칸에는 그 수(paragraphs)가 있으며 text는 모든 문단을 이은 것이다. paragraphs가 3인 칸을 통째로 바꾸려면 text.delete의 from에 …/p1, to에 …/p3을 적어 지우고 …/p1에 text.insert로 넣는다. 그러면 첫 글자의 모양만 남으므로, 모양이 섞인 칸은 바꿀 말만 text.replace로 바꾼다"
            }
            Part::Styles => "스타일의 이름, 쓰인 문단의 수, 글자 크기. 글자 스타일은 쓰인 곳을 세지 못해 null이다",
            Part::Objects => "그림, 도형, 글상자, 수식, 차트의 주소, 종류, 크기. 차트와 OLE 개체의 kind는 embedded다",
            Part::Fields => {
                "누름틀, 하이퍼링크, 책갈피, 이름이 있는 칸, 메모와 그 밖의 필드. 이름, 순번, 지금 값, 주소와 같은 문단에서 앞뒤의 글(before, after)을 준다. 순번은 파일에 적힌 차례라 화면에 보이는 차례와 다를 수 있으니 앞뒤의 글로 가려낸다. 누름틀은 field.fill로 채우고, field에 name과 number를 그대로 적거나 이름이 없으면 at을 적는다"
            }
            Part::Formats => {
                "문단마다의 모양. 이름과 값의 꼴이 명령에 주는 것과 같아 그대로 넣는다. para는 para.format의 set, char는 문단의 모든 글자가 함께 갖는 char.format의 set이다. 한 문단에 글자 모양이 여럿이면 다른 것만 runs에 구간(from, to, 글의 앞 40자)마다 있고, 그 구간의 온전한 모양은 runs의 char를 문단의 char에 얹은 것이다. list는 번호나 글머리표다. 칸의 첫 문단에는 cell이 있다: set은 cell.format의 set(배경은 fill), border의 left·right·top·bottom은 cell.border의 line. 구역의 첫 문단에는 page가 있다: page.setup의 set(용지의 크기와 여백)"
            }
            Part::Layout => "쪽마다 놓인 본문 문단과, 종이나 칸을 넘친 곳(overflow)",
            Part::Check => "파일의 구조가 규칙에 어긋난 곳(findings)과, 이 컴퓨터에 없어 다른 것으로 그리는 글꼴",
        }
    }

    /// `--limit`을 적지 않으면 한 번에 볼 수. 문단, 칸, 쪽처럼 그 부분이 늘어놓는 것의 수다. 더 큰 수를 막지는 않는다.
    pub fn usual(self) -> usize {
        match self {
            Part::Tables => 300,
            Part::Formats | Part::Layout => 20,
            Part::Looks => 30,
            _ => 100,
        }
    }

    /// `--at`, `--pages`, `--query`마다 그것을 쓸 수 있는 부분. 도움말과 오류가 함께 쓴다.
    pub fn taking(option: &str) -> Vec<&'static str> {
        let index = NARROWING.iter().position(|own| *own == option);
        let takes = |part: &Part| index.is_some_and(|index| part.takes()[index]);
        Part::ALL.into_iter().filter(takes).map(Part::name).collect()
    }

    /// 범위를 좁히는 것 가운데 이 부분에 쓸 수 있는 것: `at`, `pages`, `query`
    fn takes(self) -> [bool; 3] {
        match self {
            Part::Text | Part::Lines | Part::Outline | Part::Tables | Part::Looks | Part::Fields | Part::Formats => {
                [true, true, true]
            }
            Part::Objects | Part::Layout => [true, true, false],
            Part::Styles => [false, false, true],
            Part::Check => [false, false, false],
        }
    }
}

/// 범위를 좁히는 옵션. `Part::takes`의 차례다.
const NARROWING: [&str; 3] = ["--at", "--pages", "--query"];

/// 한 부분에서 볼 범위
#[derive(Clone, Debug, Default)]
pub struct View {
    pub at: Option<Scope>,
    /// 1부터 센 쪽들. 비었으면 모든 쪽이다.
    pub pages: Vec<usize>,
    /// 이 말이 든 것만
    pub query: Option<String>,
    /// 앞 결과의 `next`
    pub cursor: Option<String>,
    /// 한 번에 볼 수. 문단, 칸, 쪽처럼 그 부분이 늘어놓는 것의 수다.
    pub limit: Option<usize>,
}

impl View {
    /// 이 쪽들에 보이는 것을 보여 줄 것인가
    fn shows(&self, pages: BTreeSet<usize>) -> bool {
        self.pages.is_empty() || self.pages.iter().any(|page| pages.contains(page))
    }

    fn has_words(&self, text: &str) -> bool {
        self.query.as_ref().is_none_or(|query| text.contains(&query[..]))
    }

    /// 이 부분에 쓸 수 없는 것을 말없이 무시하지 않는다.
    pub fn fits(&self, part: Part) -> Result<(), CommandError> {
        let given = [self.at.is_some(), !self.pages.is_empty(), self.query.is_some()];
        for (index, option) in NARROWING.into_iter().enumerate() {
            if given[index] && !part.takes()[index] {
                return Err(CommandError::BadParams(format!(
                    "--part {}에는 {option}을 쓰지 못한다. {option}을 쓸 수 있는 것: {}",
                    part.name(),
                    Part::taking(option).join(", ")
                )));
            }
        }
        Ok(())
    }
}

/// `next`에서부터 `limit`개까지 자른다. 자른 것과 전체의 수, 뒤가 더 있으면 이어 읽을 곳을 돌려준다.
fn cut<T>(
    mut items: Vec<T>,
    key: impl Fn(&T) -> String,
    view: &View,
    part: Part,
) -> Result<(Vec<T>, usize, Option<String>), CommandError> {
    let total = items.len();
    if let Some(cursor) = &view.cursor {
        let start = items.iter().position(|own| key(own) == *cursor).ok_or_else(|| {
            CommandError::BadParams(format!(
                "--cursor `{cursor}`에서 이어 읽을 것이 없다. 앞 결과의 next를 그대로 주고, --part와 범위도 그때와 같게 준다"
            ))
        })?;
        items.drain(..start);
    }
    let rest = items.split_off(view.limit.unwrap_or(part.usual()).min(items.len()));
    Ok((items, total, rest.first().map(key)))
}

fn length(own: HwpUnit) -> Length {
    Length(own)
}

/// 문서의 값싼 요약
#[derive(Debug, Serialize)]
pub struct Summary {
    pub format: &'static str,
    /// 파일 내용의 해시. 스크립트의 `rev`에 그대로 넣는다.
    pub rev: String,
    /// 걸린 보호. `password`면 저장해도 같은 암호가 걸리고, `distribution`이면 배포용이라 고칠 수 없다.
    pub protection: Option<&'static str>,
    pub pages: usize,
    pub sections: usize,
    /// 본문의 문단 수
    pub paragraphs: usize,
    /// 표 칸·글상자·각주처럼 본문의 문단에 놓인 것 안에 든 문단의 수
    pub paragraphs_inside: usize,
    /// 안에 든 것까지 모든 글자 수(빈칸 포함)
    pub characters: usize,
    /// 개체의 종류와 수. 표 칸 안의 것까지 센다. 종류는 `--part objects`의 `kind`와 같은 말이고, 거기 나오지 않는 표, 각주, 필드 따위도 든다.
    pub objects: BTreeMap<&'static str, usize>,
    /// 문단이 쓰는 스타일. 많이 쓴 것부터다.
    pub styles: Vec<StyleUse>,
    /// 템플릿에서 온 문서에 아직 남은 안내 문장, 빈 누름틀, 보기로 넣은 줄이 남은 표와 차트. 없으면 적지 않는다.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unfilled: Option<Unfilled>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct StyleUse {
    pub name: String,
    pub paragraphs: usize,
}

/// 글 한 토막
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
    /// 이 문단이 시작하는 쪽. 표 칸처럼 안에 든 문단의 쪽은 아직 모른다.
    pub page: Option<usize>,
    /// 주소의 글자 자리와 맞도록 컨트롤은 U+FFFC 한 글자로, 문단 안의 줄 나눔은 U+2028로 적는다.
    pub text: String,
    /// 배포용 문서라 고칠 수 없으면 `false`다.
    pub editable: bool,
}

impl Session {
    /// 종이나 칸을 넘친 곳들. 쪽의 차례다.
    pub fn overflows(&mut self) -> Vec<Overflow> {
        let pages = self.pages().clone();
        let own = pages.iter().flat_map(|page| laid_out::overflow(self.document(), page));
        own.collect()
    }

    pub fn summary(&mut self) -> Summary {
        let pages = self.pages().iter().len();
        let mut objects = BTreeMap::new();
        let mut characters = 0;
        let mut styles: BTreeMap<usize, usize> = BTreeMap::new();
        for (_, paragraph) in self.document().every_paragraph() {
            *styles.entry(paragraph.style.0 as usize).or_default() += 1;
            characters += paragraph.plain_text().chars().count();
            for inline in paragraph.inlines() {
                if let Inline::Control(control) = inline
                    && is_counted(control.kind)
                {
                    *objects.entry(word(control)).or_default() += 1;
                }
            }
        }
        Summary {
            format: match self.format() {
                FileFormat::Hwp => "hwp",
                FileFormat::Hwpx => "hwpx",
            },
            rev: self.revision().to_owned(),
            protection: match self.document().protection {
                Protection::None => None,
                Protection::Password(_) => Some("password"),
                Protection::Distribution { .. } => Some("distribution"),
            },
            pages,
            sections: self.document().sections.len(),
            paragraphs: self.document().paragraphs().count(),
            paragraphs_inside: self
                .document()
                .every_paragraph()
                .filter(|(path, _)| !path.is_body())
                .count(),
            characters,
            objects,
            styles: self.style_uses(styles),
            unfilled: self.unfilled().map(Unfilled::brief),
            warnings: self.warnings(),
        }
    }

    fn style_uses(&self, counts: BTreeMap<usize, usize>) -> Vec<StyleUse> {
        let named = &self.document().styles.named;
        let used = counts.into_iter().filter_map(|(index, paragraphs)| {
            let name = named.get(index)?.name.clone();
            Some(StyleUse { name, paragraphs })
        });
        let mut used: Vec<StyleUse> = used.collect();
        used.sort_by_key(|own| std::cmp::Reverse(own.paragraphs));
        used
    }

    fn warnings(&mut self) -> Vec<String> {
        let mut out = vec![];
        if matches!(self.document().protection, Protection::Distribution { .. }) {
            out.push("배포용 문서라 읽고 그릴 수만 있다. 고치거나 다른 형식으로 바꾸지 못한다".into());
        }
        let fonts: Vec<String> = self.substituted_fonts().into_iter().map(|own| own.font).collect();
        if !fonts.is_empty() {
            out.push(format!(
                "이 컴퓨터에 없는 글꼴은 비슷한 것으로 그린다. 문서에 적힌 이름은 그대로 남는다: {}",
                fonts.join(", ")
            ));
        }
        let pages = self.pages().clone();
        let over = laid_out::overflowing(self.document(), &pages);
        if !over.is_empty() {
            let shown: Vec<String> = over.iter().take(10).map(ToString::to_string).collect();
            let rest = if over.len() > shown.len() { " …" } else { "" };
            out.push(format!(
                "종이나 칸을 넘친 것이 있는 쪽: {}{rest}. 어디인지는 --part layout의 overflow에 있다",
                shown.join(", ")
            ));
        }
        out
    }

    /// 문서의 한 부분을 JSON으로. `file`은 연 파일이고, 구조를 검사할 때만 다시 읽는다.
    pub fn inspect(&mut self, part: Part, view: &View, file: &Path) -> Result<Value, CommandError> {
        Ok(self.inspect_read(part, view, file)?.0)
    }

    /// `page`쪽(1부터)에 보이는 문단들
    #[cfg(target_os = "macos")]
    pub(crate) fn paragraphs_on(&mut self, page: usize) -> Vec<ParagraphPath> {
        let places = laid_out::Whereabouts::of(self.pages());
        let every = self.document().every_paragraph().map(|(path, _)| path);
        every.filter(|path| places.of_paragraph(path).contains(&page)).collect()
    }

    /// `inspect`가 주는 것과, 거기 글이 든 문단들. 잘려서 주지 않은 것은 들지 않는다. 모양만 적는 부분과 CLI만 쓰는 부분은 비어 있다.
    pub(crate) fn inspect_read(
        &mut self,
        part: Part,
        view: &View,
        file: &Path,
    ) -> Result<(Value, Vec<ParagraphPath>), CommandError> {
        view.fits(part)?;
        let pages = self.pages().clone();
        let count = pages.iter().len();
        if let Some(missing) = view.pages.iter().find(|page| !(1..=count).contains(*page)) {
            return Err(CommandError::BadParams(format!(
                "{missing}쪽이 없다. 이 문서는 {count}쪽까지다"
            )));
        }
        let headings = if part == Part::Outline { self.outline() } else { vec![] };
        let document = self.document();
        let within = match &view.at {
            Some(scope) => scope.find(document)?,
            None => scope::Found::Everything,
        };
        let mut read = vec![];
        let own = if part == Part::Layout {
            laid_out::layout(document, &pages, &within, view)?
        } else if part == Part::Check {
            check::check(self, file, view)?
        } else {
            let looking = contents::Looking {
                document,
                part,
                places: laid_out::Whereabouts::of(&pages),
                within,
                view,
            };
            match part {
                Part::Lines => looking.lines(&mut read)?,
                Part::Looks => looking.looks()?,
                Part::Outline => looking.outline(headings, &mut read)?,
                Part::Tables => looking.tables()?,
                Part::Styles => looking.styles()?,
                Part::Objects => looking.objects(&mut read)?,
                Part::Fields => looking.fields(&mut read)?,
                Part::Formats => looking.formats(self)?,
                _ => looking.text()?,
            }
        };
        let mut out = json!({ "rev": self.revision() });
        if let (Some(out), Value::Object(own)) = (out.as_object_mut(), own) {
            out.extend(own);
        }
        Ok((out, read))
    }

    /// `from`부터 문단 `limit`개의 글. 표 칸과 글상자 안의 문단은 그것이 놓인 문단의 바로 뒤에 온다. `query`가 있으면 그 말이 든 문단만 센다.
    pub fn text(
        &mut self,
        from: Option<&Address>,
        limit: usize,
        query: Option<&str>,
    ) -> Result<TextPart, CommandError> {
        let from = from.map(|address| {
            address
                .resolve(self.document())
                .map_err(|reason| CommandError::BadAddress {
                    address: address.to_string(),
                    reason,
                })
        });
        let from = from.transpose()?;
        let mut starts: HashMap<ParagraphPath, usize> = HashMap::new();
        for (number, page) in self.pages().iter().enumerate() {
            for line in page.lines() {
                starts.entry(line.path.clone()).or_insert(number + 1);
            }
        }
        let matching = |paragraph: &Paragraph| query.is_none_or(|query| paragraph.plain_text().contains(query));
        let mut rest = self
            .document()
            .every_paragraph()
            .filter(|(path, paragraph)| from.as_ref().is_none_or(|from| path >= from) && matching(paragraph));
        let distributed = matches!(self.document().protection, Protection::Distribution { .. });
        let paragraphs = rest
            .by_ref()
            .take(limit)
            .map(|(path, paragraph)| TextParagraph {
                page: starts.get(&path).copied(),
                at: Address::of(self.document(), &path),
                text: addressable_text(paragraph),
                editable: !distributed,
            })
            .collect();
        Ok(TextPart {
            rev: self.revision().to_owned(),
            paragraphs,
            next: rest.next().map(|(path, _)| Address::of(self.document(), &path)),
        })
    }

    /// `first`쪽부터 `last`쪽까지(0부터) 줄이 놓인 문단들. 문서에 나오는 차례다. 고치는 중인 머리말의 문단도 든다. 화면에 보이는 것만 볼 때 쓰고, 나머지 쪽은 훑지 않는다.
    pub fn text_on(&mut self, (first, last): (usize, usize)) -> Vec<TextParagraph> {
        let mut shown: BTreeMap<ParagraphPath, usize> = BTreeMap::new();
        let count = last.saturating_add(1).saturating_sub(first);
        for pages in [self.pages().clone(), self.active_pages()] {
            for (number, page) in pages.iter().enumerate().skip(first).take(count) {
                for line in page.lines() {
                    shown.entry(line.path.clone()).or_insert(number + 1);
                }
            }
        }
        let document = self.document();
        let editable = !matches!(document.protection, Protection::Distribution { .. });
        let own = shown.into_iter().filter_map(|(path, page)| {
            Some(TextParagraph {
                page: Some(page),
                at: Address::of(document, &path),
                text: addressable_text(document.paragraph(&path)?),
                editable,
            })
        });
        own.collect()
    }
}

fn addressable_text(paragraph: &Paragraph) -> String {
    addressable(paragraph.units())
}

fn addressable(units: &[u16]) -> String {
    let units = units
        .iter()
        .map(|unit| if *unit == LINE_BREAK { 0x2028 } else { *unit });
    char::decode_utf16(units)
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

/// 컨트롤의 종류를 부르는 말. `--part objects`의 `kind`, 요약의 `objects`, 저장 보고가 함께 쓴다.
pub(crate) fn word(own: &Control) -> &'static str {
    match own.kind {
        ControlKind::Form => "form",
        ControlKind::Overlap => "overlapped_characters",
        ControlKind::Ruby => "ruby",
        ControlKind::HiddenComment => "hidden_comment",
        ControlKind::FieldBegin => "field",
        ControlKind::FieldEnd => "field_end",
        ControlKind::Bookmark => "bookmark",
        ControlKind::Mark => "mark",
        ControlKind::PageNumber => "page_number",
        ControlKind::Number => "number",
        ControlKind::SectionStart => "section",
        ControlKind::Columns => "columns",
        ControlKind::Other => "other",
        ControlKind::Table
        | ControlKind::Shape
        | ControlKind::Equation
        | ControlKind::HeaderFooter
        | ControlKind::Note => kind_of(own),
    }
}

/// 요약에서 세는 것인가. 짝의 끝이나 조판 부호는 사람이 하나로 세는 것이 아니다.
fn is_counted(kind: ControlKind) -> bool {
    use ControlKind::*;
    matches!(
        kind,
        Table | Shape | Equation | HeaderFooter | Note | FieldBegin | Form | Bookmark | Overlap | Ruby | HiddenComment
    )
}
