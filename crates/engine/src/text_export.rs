//! 문서를 텍스트와 Markdown으로 내보낸다. 담지 못하는 것은 무엇을 몇 개 뺐는지 함께 돌려준다.

use crate::{
    address::Address,
    heads::Heads,
    report::{Affected, address},
    save_guard::{self, Expect, SaveError},
    session::Session,
};
use doocom_model::{
    document::Document,
    field::FieldKind,
    object::{Object, ShapeKind},
    paragraph::{Control, ControlKind, Inline, LINE_BREAK, ListRole, NoteKind, Paragraph, Setting, TAB},
    position::Position,
    protection::Protection,
    shown::{Shown, live, shown},
    style::{CharShape, Heading, ScriptPosition},
    table::Table,
};
use std::{collections::BTreeMap, path::Path, sync::Arc};

/// 내보낸 글
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextExport {
    pub text: String,
    /// 이 꼴에 담지 못해 뺀 것. "그림 3개"처럼 적는다.
    pub left_out: Vec<String>,
}

impl Session {
    /// 글만. 문단마다 한 줄이고, 표는 줄마다 한 줄에 칸을 탭으로 나눈다. 각주와 미주는 맨 뒤에 모은다.
    pub fn to_text(&self) -> TextExport {
        export(
            self.document(),
            self.document().sections.iter().flat_map(|own| &own.paragraphs),
            false,
        )
    }

    /// Markdown. 개요는 제목, 글머리표와 문단 번호는 목록, 표는 파이프 표가 된다. 합친 칸의 글은 첫 칸에만 있다.
    pub fn to_markdown(&self) -> TextExport {
        export(
            self.document(),
            self.document().sections.iter().flat_map(|own| &own.paragraphs),
            true,
        )
    }

    /// 글이나 Markdown에 담지 못하는 것마다의 주소와 이름. 문서에 나오는 차례다.
    pub fn left_out(&self, markdown: bool) -> Vec<Affected> {
        let document = self.document();
        let mut writer = Writer::new(document, markdown);
        let paragraphs = document.sections.iter().flat_map(|own| &own.paragraphs);
        writer.write(paragraphs);
        let mut left = writer.left;
        let mut out = vec![];
        let mut tell = |own: *const (), at: &dyn Fn() -> String| {
            while let Some(index) = left.iter().position(|(other, _)| *other == own) {
                let what = left.remove(index).1.to_owned();
                out.push(Affected { at: Some(at()), what });
            }
        };
        for (path, own) in document.every_paragraph() {
            tell(Arc::as_ptr(own).cast(), &|| Address::of(document, &path).to_string());
            for (offset, control) in own.controls() {
                let path = path.clone();
                tell(Arc::as_ptr(control).cast(), &|| {
                    address(
                        document,
                        &Position {
                            path: path.clone(),
                            offset,
                        },
                    )
                });
            }
        }
        out.extend(left.into_iter().map(|(_, what)| Affected {
            at: None,
            what: what.to_owned(),
        }));
        out
    }

    /// 글을 파일로. 담지 못하는 것이 있으면 `allow_loss`가 아닌 한 만들지 않고 무엇이 빠지는지 알린다. 뺀 것을 돌려준다. 암호 문서의 글에도 암호가 걸리지 않는다.
    pub fn export_text(
        &self,
        path: &Path,
        markdown: bool,
        overwrite: bool,
        allow_loss: bool,
    ) -> Result<Vec<String>, SaveError> {
        if matches!(self.document().protection, Protection::Distribution { .. }) {
            return Err(SaveError::Distribution);
        }
        let made = if markdown { self.to_markdown() } else { self.to_text() };
        if !made.left_out.is_empty() && !allow_loss {
            return Err(SaveError::WouldLose(made.left_out));
        }
        let expect = if overwrite { Expect::Anything } else { Expect::Nothing };
        let bytes = made.text.as_bytes();
        let same = |written: &[u8]| (written == bytes).then_some(()).ok_or("쓴 내용이 다르다".to_owned());
        save_guard::save(path, bytes, expect, same)?;
        Ok(made.left_out)
    }
}

/// 문단들을 글로. 클립보드에 일반 글을 놓을 때도 쓴다.
pub fn export<'d>(
    document: &'d Document,
    paragraphs: impl Iterator<Item = &'d Arc<Paragraph>>,
    markdown: bool,
) -> TextExport {
    let mut writer = Writer::new(document, markdown);
    let text = writer.write(paragraphs);
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    writer
        .left
        .iter()
        .for_each(|(_, name)| *counts.entry(name).or_default() += 1);
    let left_out = counts.iter().map(|(name, count)| format!("{name} {count}개"));
    TextExport {
        left_out: left_out.collect(),
        text,
    }
}

/// 문단이나 표 하나
struct Block {
    text: String,
    /// 목록의 항목. Markdown에서 이어진 항목 사이에는 빈 줄을 두지 않는다.
    item: bool,
}

fn joined(blocks: &[Block], markdown: bool) -> String {
    let mut out = String::new();
    let mut before: Option<&Block> = None;
    for own in blocks {
        if markdown && own.text.trim().is_empty() {
            continue;
        }
        if let Some(before) = before {
            let apart = markdown && !(before.item && own.item);
            out.push_str(if apart { "\n\n" } else { "\n" });
        }
        out.push_str(&own.text);
        before = Some(own);
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

struct Writer<'d> {
    document: &'d Document,
    heads: Heads,
    markdown: bool,
    notes: Vec<Arc<Control>>,
    /// 담지 못해 뺀 것마다, 그 컨트롤이나 문단이 놓인 메모리와 이름. 자리는 문서와 견주어 찾는다.
    left: Vec<(*const (), &'static str)>,
}

impl<'d> Writer<'d> {
    fn new(document: &'d Document, markdown: bool) -> Self {
        Writer {
            document,
            heads: Heads::of(document),
            markdown,
            notes: vec![],
            left: vec![],
        }
    }

    fn write<'p>(&mut self, paragraphs: impl Iterator<Item = &'p Arc<Paragraph>>) -> String {
        let mut blocks = vec![];
        paragraphs.for_each(|own| self.paragraph(own, &mut blocks));
        let mut at = 0;
        // 주석 안에 표가 있을 수 있어, 적는 동안에도 늘어난다.
        let mut notes = vec![];
        while at < self.notes.len() {
            let own = self.notes[at].clone();
            at += 1;
            let mut inside = vec![];
            let lists = own.lists.iter().flat_map(|list| &list.paragraphs);
            lists.for_each(|own| self.paragraph(own, &mut inside));
            let text = joined(&inside, self.markdown);
            notes.push(match self.markdown {
                true => format!("[^{at}]: {}", text.trim().replace('\n', "\n    ")),
                false => format!("{at}) {}", text.trim()),
            });
        }
        blocks.extend(notes.into_iter().map(|text| Block { text, item: false }));
        joined(&blocks, self.markdown)
    }

    fn leave<T>(&mut self, own: &T, name: &'static str) {
        self.left.push((std::ptr::from_ref(own).cast(), name));
    }

    fn paragraph(&mut self, own: &Arc<Paragraph>, out: &mut Vec<Block>) {
        let shape = self.document.styles.para_shape(own.para_shape);
        let heading = shape.map(|own| own.heading).unwrap_or_default();
        let level = match heading {
            Heading::None => 0,
            Heading::Outline { level } | Heading::Number { level, .. } | Heading::Bullet { level, .. } => {
                usize::from(level)
            }
        };
        let label = self.heads.of_paragraph(own);
        let (prefix, item) = match (self.markdown, heading) {
            (true, Heading::Outline { .. }) => {
                let label = label.map_or(String::new(), |own| format!("{} ", escaped(&own)));
                (format!("{} {label}", "#".repeat((level + 1).min(6))), false)
            }
            // 번호의 모양은 Markdown이 정한다.
            (true, Heading::Number { .. }) => (format!("{}1. ", "   ".repeat(level)), true),
            (true, Heading::Bullet { .. }) => (format!("{}- ", "   ".repeat(level)), true),
            (true, Heading::None) => (String::new(), false),
            (false, _) => (label.map_or(String::new(), |own| format!("{own} ")), false),
        };
        // 표는 문단 안의 글자지만 글에서는 따로 선 덩어리다. 표의 앞과 뒤의 글을 나눈다.
        let mut after = vec![];
        let text = self.inline(own, &mut after, matches!(heading, Heading::Outline { .. }));
        if !text.trim().is_empty() || after.is_empty() {
            let text = match self.markdown && prefix.is_empty() {
                true => start_escaped(&text),
                false => text,
            };
            out.push(Block {
                text: format!("{prefix}{text}"),
                item,
            });
        }
        out.append(&mut after);
    }

    /// 문단의 글. 표와 글상자의 글은 `after`에 덩어리로 놓는다.
    fn inline(&mut self, own: &Paragraph, after: &mut Vec<Block>, plain: bool) -> String {
        let mut out = String::new();
        if shown(own, false).contains(&Shown::Deleted) {
            self.leave(own, "변경 추적으로 지운 글");
        }
        let own = &*live(own);
        let mut inlines = own.inlines().iter();
        for (range, shape) in own.shapes_in(0..own.len()) {
            let mut run = String::new();
            let units = &own.units()[range];
            for character in char::decode_utf16(units.iter().copied()) {
                let character = character.unwrap_or(char::REPLACEMENT_CHARACTER);
                match character as u32 {
                    code if code == u32::from(TAB) => {
                        inlines.next();
                        run.push(if self.markdown { ' ' } else { '\t' });
                    }
                    code if code == u32::from(doocom_model::paragraph::OBJECT) => {
                        if let Some(Inline::Control(control)) = inlines.next() {
                            self.control(control, &mut run, after);
                        }
                    }
                    code if code == u32::from(LINE_BREAK) => run.push_str(if self.markdown { "<br>" } else { "\n" }),
                    // 묶음 빈칸과 고정폭 빈칸은 빈칸으로, 줄 끝에서만 보이는 하이픈은 없는 것으로
                    0xA0 | 0x2007 => run.push(' '),
                    0xAD => {}
                    _ if self.markdown => run.push_str(&escaped(&character.to_string())),
                    _ => run.push(character),
                }
            }
            let shape = self.document.styles.char_shape(shape).filter(|_| self.markdown);
            match shape {
                // 제목은 이미 굵게 보인다.
                Some(shape) => join(&mut out, &emphasized(&run, shape, plain)),
                None => out.push_str(&run),
            }
        }
        out
    }

    fn control(&mut self, own: &Arc<Control>, out: &mut String, after: &mut Vec<Block>) {
        let control = own;
        let captions = own.lists.iter().filter(|list| list.role == ListRole::Caption);
        let captions: Vec<_> = captions.flat_map(|list| &list.paragraphs).cloned().collect();
        match (&own.setting, own.kind) {
            (Some(Setting::Note(kind)), _) => {
                self.notes.push(own.clone());
                let number = self.notes.len();
                out.push_str(&match (self.markdown, kind) {
                    (true, _) => format!("[^{number}]"),
                    (false, NoteKind::Footnote | NoteKind::Endnote) => format!("{number})"),
                });
            }
            (Some(Setting::AutoNumber(_)), _) => out.push_str(&self.heads.of_number(own).unwrap_or_default()),
            (_, ControlKind::Table) => match own.table.as_deref() {
                Some(table) => {
                    let text = self.table(own, table);
                    after.push(Block { text, item: false });
                }
                None => own
                    .lists
                    .iter()
                    .filter(|list| list.role != ListRole::Caption)
                    .flat_map(|list| &list.paragraphs)
                    .for_each(|own| self.paragraph(own, after)),
            },
            (_, ControlKind::Equation) => {
                if let Some(Object::Equation(own)) = own.object.as_deref() {
                    let script = own.script.replace(['\n', '`'], " ");
                    out.push_str(&if self.markdown { format!("`{script}`") } else { script });
                }
            }
            (_, ControlKind::HeaderFooter) => self.leave(&**own, "머리말·꼬리말"),
            (_, ControlKind::Shape) => {
                let name = match own.object.as_deref() {
                    Some(Object::Shape(shape)) if matches!(shape.kind, ShapeKind::Picture(_)) => "그림",
                    Some(Object::Shape(shape)) if shape.text.is_some() => "글상자의 틀",
                    _ => "도형",
                };
                self.leave(&**own, name);
                let boxes = own.lists.iter().filter(|list| list.role == ListRole::TextBox);
                let boxes: Vec<_> = boxes.flat_map(|list| &list.paragraphs).cloned().collect();
                boxes.iter().for_each(|own| self.paragraph(own, after));
            }
            (Some(Setting::Ruby(ruby)), _) => match self.markdown {
                true => out.push_str(&escaped(&format!("{}({})", ruby.text, ruby.above))),
                false => out.push_str(&format!("{}({})", ruby.text, ruby.above)),
            },
            (Some(Setting::Overlap(own)), _) if self.markdown => out.push_str(&escaped(&own.text)),
            (Some(Setting::Overlap(own)), _) => out.push_str(&own.text),
            (Some(Setting::Field(own)), _) if own.kind == FieldKind::Memo => self.leave(&**control, "메모"),
            (_, ControlKind::HiddenComment) => self.leave(&**own, "숨은 설명"),
            (_, ControlKind::Form | ControlKind::Other) => self.leave(&**own, "양식 개체와 알 수 없는 개체"),
            _ => {}
        }
        captions.iter().for_each(|own| self.paragraph(own, after));
    }

    fn table(&mut self, own: &Control, table: &Table) -> String {
        /// 깨진 문서는 칸 하나로 65535×65535라고 적을 수 있다. 칸마다의 자리를 다 잡으면 100GB가 넘는다.
        const MOST_CELLS: usize = 1_000_000;
        let (rows, columns) = (usize::from(table.rows), usize::from(table.columns));
        let kept = rows.min(MOST_CELLS / columns.max(1));
        if kept < rows {
            self.leave(own, "너무 큰 표의 뒷줄");
        }
        let mut grid = vec![vec![String::new(); columns]; kept];
        for (cell, list) in table.cells.iter().zip(&own.lists) {
            let mut inside = vec![];
            list.paragraphs.iter().for_each(|own| self.paragraph(own, &mut inside));
            let texts: Vec<String> = inside.into_iter().map(|own| own.text).collect();
            let text = match self.markdown {
                true => texts
                    .join("<br>")
                    .replace("\n\n", "<br>")
                    .replace('\n', "<br>")
                    .replace('|', "\\|"),
                false => texts.join(" ").replace(['\n', '\t'], " "),
            };
            if let Some(place) = grid
                .get_mut(usize::from(cell.row))
                .and_then(|row| row.get_mut(usize::from(cell.column)))
            {
                *place = text;
            }
        }
        let rows = grid.into_iter().map(|row| match self.markdown {
            true => format!("| {} |", row.join(" | ")),
            false => row.join("\t"),
        });
        let mut rows: Vec<String> = rows.collect();
        if self.markdown {
            rows.insert(
                1.min(rows.len()),
                format!("|{}", " --- |".repeat(usize::from(table.columns))),
            );
        }
        rows.join("\n")
    }
}

/// Markdown이 표시로 읽는 글자를 글자로 남긴다.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        if matches!(character, '\\' | '*' | '_' | '`' | '[' | ']' | '<' | '~') {
            out.push('\\');
        }
        out.push(character);
    }
    out
}

/// 문단의 처음에서만 표시로 읽히는 것: 제목, 인용, 목록
fn start_escaped(text: &str) -> String {
    let body = text.trim_start();
    let digits = body.chars().take_while(char::is_ascii_digit).count();
    let numbered = (1..=9).contains(&digits) && body[digits..].starts_with(['.', ')']);
    if body.starts_with(['#', '>', '+', '-', '|', '=']) {
        return format!("\\{body}");
    }
    match numbered {
        true => format!("{}\\{}", &body[..digits], &body[digits..]),
        // 앞의 빈칸 넷은 코드가 된다.
        false => body.to_owned(),
    }
}

/// 이웃한 조각의 강조 표시가 맞붙으면, 둘에 함께 있는 표시는 닫았다 열지 않고 잇는다.
fn join(out: &mut String, next: &str) {
    // 굵게가 별 둘, 기울임이 별 하나라 별의 수가 곧 켜진 것이다. 글에 있던 별은 앞에 역빗금이 붙어 있어 세지 않는다.
    let text = out.trim_end_matches('*');
    let closing = out.len() - text.len() - usize::from(text.ends_with('\\') && text.len() < out.len());
    let opening = next.len() - next.trim_start_matches('*').len();
    let shared = closing & opening;
    out.truncate(out.len() - shared);
    let next = &next[shared..];
    // 취소선은 별의 안쪽에 있다.
    match (closing == opening).then(|| Some((out.strip_suffix("~~")?.len(), next.strip_prefix("~~")?))) {
        Some(Some((kept, rest))) => {
            out.truncate(kept);
            out.push_str(rest);
        }
        _ => out.push_str(next),
    }
}

/// 강조 표시는 빈칸과 맞닿으면 읽히지 않으므로 앞뒤 빈칸의 안쪽에 둔다.
fn emphasized(run: &str, shape: &CharShape, plain: bool) -> String {
    let body = run.trim();
    if body.is_empty() {
        return run.to_owned();
    }
    let start = run.len() - run.trim_start().len();
    let (before, after) = (&run[..start], &run[start + body.len()..]);
    let mut out = body.to_owned();
    match shape.script_position {
        Some(ScriptPosition::Superscript) => out = format!("<sup>{out}</sup>"),
        Some(ScriptPosition::Subscript) => out = format!("<sub>{out}</sub>"),
        None => {}
    }
    if shape.strike.is_some() {
        out = format!("~~{out}~~");
    }
    if shape.italic {
        out = format!("*{out}*");
    }
    if shape.bold && !plain {
        out = format!("**{out}**");
    }
    format!("{before}{out}{after}")
}
