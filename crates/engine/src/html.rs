//! 문서 조각을 HTML로 적는다. 다른 프로그램에 붙일 때 쓴다. 모양은 모두 `style` 속성에 적어 그것만으로 읽힌다.

use crate::{format::value::Color as HexColor, heads::Heads};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    document::Document,
    object::{Object, ShapeKind},
    paragraph::{Control, ControlKind, Inline, LINE_BREAK, ListRole, OBJECT, Paragraph, Setting, TAB},
    resource::ResourceData,
    shown::live,
    style::{Alignment, CharShape, Heading, LineSpacing, ResourceId, Script, ScriptPosition},
    table::{CellAlignment, Table},
};
use std::{fmt::Write as _, sync::Arc};

pub fn write(document: &Document, paragraphs: &[Arc<Paragraph>]) -> String {
    // 개요 번호는 조각의 첫 구역이 정한 것을 쓴다.
    let mut counted = document.clone();
    if let Some(first) = counted.sections.first_mut() {
        Arc::make_mut(first).paragraphs = paragraphs.to_vec();
    }
    let mut writer = Writer {
        document,
        heads: Heads::of(&counted),
        notes: vec![],
        out: String::new(),
    };
    writer.paragraphs(paragraphs);
    let mut at = 0;
    while at < writer.notes.len() {
        let own = writer.notes[at].clone();
        at += 1;
        let _ = write!(writer.out, "<div><sup>{at})</sup>");
        for list in &own.lists {
            writer.paragraphs(&list.paragraphs);
        }
        writer.out.push_str("</div>");
    }
    format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"></head><body>{}</body></html>",
        writer.out
    )
}

struct Writer<'d> {
    document: &'d Document,
    heads: Heads,
    notes: Vec<Arc<Control>>,
    out: String,
}

fn points(length: HwpUnit) -> String {
    let text = format!("{:.2}", length.to_points());
    format!("{}pt", text.trim_end_matches('0').trim_end_matches('.'))
}

pub fn escape(text: &str, out: &mut String) {
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(character),
        }
    }
}

impl Writer<'_> {
    fn paragraphs(&mut self, own: &[Arc<Paragraph>]) {
        // 이어진 글머리표와 번호 문단은 겹친 목록이 된다.
        let mut open: Vec<&'static str> = vec![];
        for paragraph in own {
            let shape = self.document.styles.para_shape(paragraph.para_shape);
            let list = match shape.map(|own| own.heading) {
                Some(Heading::Bullet { level, .. }) => Some(("ul", usize::from(level) + 1)),
                Some(Heading::Number { level, .. }) => Some(("ol", usize::from(level) + 1)),
                _ => None,
            };
            let depth = list.map_or(0, |(_, depth)| depth);
            while open.len() > depth
                || depth > 0 && open.len() == depth && open.last().copied() != list.map(|own| own.0)
            {
                let _ = open.pop().map(|name| write!(self.out, "</{name}>"));
            }
            while let Some((name, _)) = list.filter(|_| open.len() < depth) {
                let _ = write!(self.out, "<{name}>");
                open.push(name);
            }
            self.paragraph(paragraph, list.is_some());
        }
        while let Some(name) = open.pop() {
            let _ = write!(self.out, "</{name}>");
        }
    }

    fn paragraph(&mut self, own: &Arc<Paragraph>, item: bool) {
        let shape = self
            .document
            .styles
            .para_shape(own.para_shape)
            .cloned()
            .unwrap_or_default();
        let name = match shape.heading {
            Heading::Outline { level } => format!("h{}", (level + 1).min(6)),
            _ if item => "li".to_owned(),
            _ => "p".to_owned(),
        };
        let align = match shape.alignment {
            Alignment::Left => "left",
            Alignment::Right => "right",
            Alignment::Center => "center",
            Alignment::Justify | Alignment::Distribute | Alignment::DistributeWords => "justify",
        };
        let length = |own| points(self.document.styles.length(own));
        let spacing = match shape.line_spacing {
            LineSpacing::Percent(percent) => format!("{percent}%"),
            LineSpacing::Fixed(length) | LineSpacing::AtLeast(length) => points(length),
            LineSpacing::BetweenLines(_) => "normal".to_owned(),
        };
        let _ = write!(
            self.out,
            r#"<{name} style="text-align:{align};margin:{} {} {} {};text-indent:{};line-height:{spacing}">"#,
            length(shape.space_before),
            length(shape.margin_right),
            length(shape.space_after),
            length(shape.margin_left),
            length(shape.indent),
        );
        if let (Heading::Outline { .. }, Some(label)) = (shape.heading, self.heads.of_paragraph(own)) {
            escape(&format!("{label} "), &mut self.out);
        }
        // 표는 `p` 안에 들 수 없다. 표를 만나면 문단을 닫고 다시 연다.
        let open = format!("<{name}>");
        let own = &*live(own);
        let mut inlines = own.inlines().iter();
        let mut empty = true;
        for (range, id) in own.shapes_in(0..own.len()) {
            let shape = self.document.styles.char_shape(id).cloned().unwrap_or_default();
            let mut text = String::new();
            for unit in char::decode_utf16(own.units()[range].iter().copied()) {
                let character = unit.unwrap_or(char::REPLACEMENT_CHARACTER);
                match u16::try_from(character as u32) {
                    Ok(TAB) => {
                        inlines.next();
                        text.push('\t');
                    }
                    Ok(LINE_BREAK) => text.push('\n'),
                    Ok(OBJECT) => {
                        self.run(&std::mem::take(&mut text), &shape);
                        if let Some(Inline::Control(control)) = inlines.next() {
                            let block = control.table.is_some();
                            if block {
                                let _ = write!(self.out, "</{name}>");
                            }
                            self.control(control);
                            if block {
                                self.out.push_str(&open);
                            }
                        }
                        empty = false;
                    }
                    _ => text.push(character),
                }
            }
            empty &= text.is_empty();
            self.run(&text, &shape);
        }
        if empty {
            self.out.push_str("<br>");
        }
        let _ = write!(self.out, "</{name}>");
        // 표만 든 문단에 남은 빈 껍데기
        let shell = format!("{open}</{name}>");
        if self.out.ends_with(&shell) {
            self.out.truncate(self.out.len() - shell.len());
        }
    }

    fn run(&mut self, text: &str, shape: &CharShape) {
        if text.is_empty() {
            return;
        }
        let mut style = String::new();
        let font = self.document.styles.fonts[Script::Hangul].get(usize::from(shape.font[Script::Hangul]));
        if let Some(font) = font {
            let _ = write!(style, "font-family:'{}';", font.name.replace(['\'', '\\'], ""));
        }
        let _ = write!(
            style,
            "font-size:{};color:{};",
            points(shape.size),
            String::from(HexColor(shape.color))
        );
        if let Some(shade) = shape.shade {
            let _ = write!(style, "background-color:{};", String::from(HexColor(shade)));
        }
        for (on, own) in [(shape.bold, "font-weight:bold;"), (shape.italic, "font-style:italic;")] {
            style.push_str(if on { own } else { "" });
        }
        let lines = match (shape.underline.is_some(), shape.strike.is_some()) {
            (true, true) => "text-decoration:underline line-through;",
            (true, false) => "text-decoration:underline;",
            (false, true) => "text-decoration:line-through;",
            (false, false) => "",
        };
        style.push_str(lines);
        style.push_str(match shape.script_position {
            Some(ScriptPosition::Superscript) => "vertical-align:super;",
            Some(ScriptPosition::Subscript) => "vertical-align:sub;",
            None => "",
        });
        // 빈칸이 이어지거나 탭이 있으면 HTML이 하나로 줄인다.
        if text.contains(['\t']) || text.contains("  ") || text.starts_with(' ') || text.ends_with(' ') {
            style.push_str("white-space:pre-wrap;");
        }
        let _ = write!(self.out, r#"<span style="{style}">"#);
        for (at, line) in text.split('\n').enumerate() {
            self.out.push_str(if at > 0 { "<br>" } else { "" });
            escape(line, &mut self.out);
        }
        self.out.push_str("</span>");
    }

    fn control(&mut self, own: &Arc<Control>) {
        match (&own.setting, own.kind) {
            (Some(Setting::Note(_)), _) => {
                self.notes.push(own.clone());
                let _ = write!(self.out, "<sup>{})</sup>", self.notes.len());
                return;
            }
            (Some(Setting::AutoNumber(_)), _) => {
                let text = self.heads.of_number(own).unwrap_or_default();
                escape(&text, &mut self.out);
                return;
            }
            (Some(Setting::Overlap(own)), _) => return escape(&own.text, &mut self.out),
            (Some(Setting::Ruby(own)), _) => {
                self.out.push_str("<ruby>");
                escape(&own.text, &mut self.out);
                self.out.push_str("<rt>");
                escape(&own.above, &mut self.out);
                self.out.push_str("</rt></ruby>");
                return;
            }
            (_, ControlKind::HiddenComment) => return,
            _ => {}
        }
        match (own.kind, own.table.as_deref(), own.object.as_deref()) {
            (ControlKind::Table, Some(table), _) => self.table(own, table),
            (_, _, Some(Object::Equation(own))) => {
                self.out.push_str("<code>");
                escape(&own.script, &mut self.out);
                self.out.push_str("</code>");
            }
            (_, _, Some(Object::Shape(shape))) => {
                if let ShapeKind::Picture(picture) = &shape.kind {
                    let resource = picture.image.map(|own| own.resource);
                    self.picture(resource, own);
                }
                self.texts(own, ListRole::TextBox);
            }
            _ => self.texts(own, ListRole::Other),
        }
        self.texts(own, ListRole::Caption);
    }

    /// 글상자나 캡션의 글. 문단 안이라 `span`에 이어 적는다.
    fn texts(&mut self, own: &Control, role: ListRole) {
        for list in own.lists.iter().filter(|list| list.role == role) {
            for paragraph in &list.paragraphs {
                let shape = paragraph.shape_at(0);
                let shape = self.document.styles.char_shape(shape).cloned().unwrap_or_default();
                self.run(&format!(" {}", live(paragraph).plain_text()), &shape);
            }
        }
    }

    fn picture(&mut self, id: Option<ResourceId>, own: &Control) {
        let resource = id.and_then(|id| self.document.resources.get(id.0));
        let Some((resource, ResourceData::New(bytes))) = resource.map(|own| (own, &own.data)) else {
            return;
        };
        let kind = match resource.extension.as_str() {
            "jpg" | "jpeg" => "jpeg",
            "gif" => "gif",
            "bmp" => "bmp",
            _ => "png",
        };
        let size = crate::cmd::object::size_of(own);
        let size = size.map_or(String::new(), |(width, height)| {
            format!(r#" style="width:{};height:{}""#, points(width), points(height))
        });
        let _ = write!(
            self.out,
            r#"<img src="data:image/{kind};base64,{}"{size}>"#,
            STANDARD.encode(bytes)
        );
    }

    fn table(&mut self, own: &Control, table: &Table) {
        self.out.push_str(r#"<table style="border-collapse:collapse">"#);
        for row in 0..table.rows {
            self.out.push_str("<tr>");
            for (cell, list) in table.cells.iter().zip(&own.lists).filter(|(cell, _)| cell.row == row) {
                self.out.push_str("<td");
                for (name, span) in [("colspan", cell.column_span), ("rowspan", cell.row_span)] {
                    if span > 1 {
                        let _ = write!(self.out, r#" {name}="{span}""#);
                    }
                }
                let align = match cell.vertical_alignment {
                    CellAlignment::Top => "top",
                    CellAlignment::Center => "middle",
                    CellAlignment::Bottom => "bottom",
                };
                let fill = cell
                    .border_fill
                    .and_then(|id| self.document.styles.border_fills.get(id.0));
                let line = fill.is_some_and(|own| own.top.is_some() || own.left.is_some());
                let color = fill.and_then(|own| own.fill.solid?.color);
                let _ = write!(
                    self.out,
                    r#" style="width:{};vertical-align:{align};"#,
                    points(cell.width)
                );
                if line {
                    self.out.push_str("border:0.5pt solid #000000;");
                }
                if let Some(color) = color {
                    let _ = write!(self.out, "background-color:{};", String::from(HexColor(color)));
                }
                self.out.push_str("\">");
                self.paragraphs(&list.paragraphs);
                self.out.push_str("</td>");
            }
            self.out.push_str("</tr>");
        }
        self.out.push_str("</table>");
    }
}
