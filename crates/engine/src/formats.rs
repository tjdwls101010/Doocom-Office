//! 고른 곳의 모양을 읽는다. 명령에 주는 꼴 그대로라, 읽은 것을 다른 곳의 `set`에 넣으면 모양이 옮겨진다.

use crate::{
    address::{CellRange, ObjectAddress},
    cmd::table::border_of,
    edit::{Draft, Part},
    format::{
        border::{BorderFormat, hatch},
        char::CharFormat,
        json,
        object::{CaptionFormat, ObjectFormat, ShapeLine},
        para::{PaddingFormat, ParaFormat},
        uniform,
        value::{Color, Length},
    },
    queries::kind_of,
    registry::{CommandError, Context},
    repeated::RepeatedKind,
    session::Session,
    target::bad_object,
};
use doocom_model::{
    document::Document,
    frame::Extent,
    number::PageEdge,
    object::{Object, ShapeKind},
    paragraph::{Control, Setting},
    style::{CharShapeId, Heading, ParaShapeId, Styles},
    table::{Cell, Sides, Table},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// 고른 곳의 모양. 모두 같은 값만 `char`와 `para`에 있고, 섞인 값은 이름만 `mixed`에 있다.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Formats {
    /// `char.format`의 `set`에 줄 수 있는 꼴
    pub char: Value,
    /// 글자마다 다른 것의 이름. `size`, `font.hangul`
    pub char_mixed: Vec<String>,
    /// `para.format`의 `set`에 줄 수 있는 꼴
    pub para: Value,
    pub para_mixed: Vec<String>,
    /// 스타일의 이름. 섞였으면 `None`이고 `style_mixed`가 참이다.
    pub style: Option<String>,
    pub style_mixed: bool,
    /// 문단 머리. 섞였으면 `None`이고 `list_mixed`가 참이다.
    pub list: Option<ListFormat>,
    pub list_mixed: bool,
}

/// 문단 머리
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum ListFormat {
    None,
    Outline { level: u8 },
    Number { level: u8 },
    Bullet { level: u8, character: char },
}

impl Formats {
    pub(crate) fn of(document: &Document, parts: &[Part]) -> Formats {
        let styles = &document.styles;
        let (mut chars, mut paras, mut names, mut lists) = (BTreeSet::new(), BTreeSet::new(), vec![], vec![]);
        for part in parts {
            let Some(paragraph) = document.paragraph(&part.path) else {
                continue;
            };
            chars.extend(paragraph.shapes_in(part.range.clone()).map(|(_, id)| id));
            paras.insert(paragraph.para_shape);
            names.push(paragraph.style);
        }
        if let (true, Some(part)) = (chars.is_empty(), parts.first()) {
            // 글이 없으면 거기 넣을 글이 따를 모양이다.
            let own = document.paragraph(&part.path);
            chars.extend(own.map(|own| own.shape_at(part.range.start)));
        }
        let char = |id: CharShapeId| {
            json(&CharFormat::of(
                &styles.char_shape(id).cloned().unwrap_or_default(),
                styles,
            ))
        };
        let para = |id: ParaShapeId| {
            json(&ParaFormat::of(
                &styles.para_shape(id).cloned().unwrap_or_default(),
                styles,
            ))
        };
        lists.extend(paras.iter().map(|id| ListFormat::of(*id, styles)));
        let (char, char_mixed) = uniform(chars.into_iter().map(char));
        let (para, para_mixed) = uniform(paras.into_iter().map(para));
        let same = |own: &[_]| own.windows(2).all(|pair| pair[0] == pair[1]);
        let style = names.first().filter(|_| same(&names));
        Formats {
            char,
            char_mixed,
            para,
            para_mixed,
            style: style.and_then(|id| Some(styles.named.get(id.0 as usize)?.name.clone())),
            style_mixed: !same(&names),
            list_mixed: lists.windows(2).any(|pair| pair[0] != pair[1]),
            list: lists
                .first()
                .filter(|own| lists.iter().all(|other| other == *own))
                .cloned(),
        }
    }

    pub(crate) fn set_char(&mut self, styles: &Styles, shape: CharShapeId) {
        let own = styles.char_shape(shape).cloned().unwrap_or_default();
        (self.char, self.char_mixed) = (json(&CharFormat::of(&own, styles)), vec![]);
    }
}

impl ListFormat {
    /// 수준은 명령과 같이 1부터 센다.
    fn of(id: ParaShapeId, styles: &Styles) -> ListFormat {
        match styles.para_shape(id).map(|own| own.heading).unwrap_or_default() {
            Heading::None => ListFormat::None,
            Heading::Outline { level } => ListFormat::Outline { level: level + 1 },
            Heading::Number { level, .. } => ListFormat::Number { level: level + 1 },
            Heading::Bullet { bullet, level } => ListFormat::Bullet {
                level: level + 1,
                character: styles.bullets.get(bullet.0).map_or('\0', |own| own.character),
            },
        }
    }
}

/// 고른 칸들의 속성. 모두 같은 값만 `cells`에 있고, 섞인 값은 이름만 `mixed`에 있다.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CellFormats {
    /// `cell.format`의 `set`에 주는 이름들과, 너비와 높이(`width`, `height`), 네 변의 선(`left`, `right`, `top`, `bottom`)
    pub cells: Value,
    pub mixed: Vec<String>,
}

impl CellFormats {
    /// `cell.format`의 `set`에 그대로 줄 수 있는 것만
    pub(crate) fn settable(mut self) -> CellFormats {
        let settable = |name: &str| {
            let root = name.split('.').next().unwrap_or(name);
            !["width", "height", "left", "right", "top", "bottom", "own_padding"].contains(&root)
        };
        if let Some(set) = self.cells.as_object_mut() {
            // 표의 여백을 따르는 칸에 그 값을 되돌려주면 따로 정한 칸이 된다.
            if set.get("own_padding") == Some(&json!(false)) {
                set.insert("padding".into(), json!("none"));
            }
            set.retain(|name, _| settable(name));
        }
        self.mixed.retain(|name| settable(name));
        self
    }
}

impl Session {
    /// 칸들의 속성. 칸을 적지 않으면 표 전체다.
    pub fn cell_formats(&self, table: &ObjectAddress, cells: Option<CellRange>) -> Result<CellFormats, CommandError> {
        self.looking(|context| {
            let block = context.cells(table, cells)?;
            let (_, own) = context.table(table)?;
            let of = |list: usize| cell(self.document(), own, &own.cells[list]);
            let (cells, mixed) = uniform(own.cells_in(block).map(of));
            Ok(CellFormats { cells, mixed })
        })
    }

    /// 개체 하나의 속성. `kind`와, `object.format`의 `set`에 줄 수 있는 `format`과, 종류마다의 것(`table`, `picture`, `shape`)이 있다.
    pub fn object_formats(&self, object: &ObjectAddress) -> Result<Value, CommandError> {
        self.looking(|context| {
            let at = context.object(object)?;
            let control = context.draft.control(&at);
            control
                .map(|own| object_format(own))
                .ok_or_else(|| bad_object(object, "개체가 없다".into()))
        })
    }

    /// 문서를 바꾸지 않고 명령이 보는 눈으로 들여다본다.
    pub(crate) fn looking<T>(
        &self,
        look: impl FnOnce(&Context<'_>) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        let mut draft = Draft::new(self.document());
        look(&Context {
            draft: &mut draft,
            original: self.document(),
            done: &[],
            caret: self.caret(),
        })
    }
}

fn padding(own: Sides) -> PaddingFormat {
    PaddingFormat::of(own.left, own.right, own.top, own.bottom)
}

fn cell(document: &Document, table: &Table, own: &Cell) -> Value {
    use crate::format::names::{CellAlignment, TextDirection, Wrap};
    let border = border_of(document, own.border_fill);
    let (border, fill) = (json(&BorderFormat::of(&border)), border.fill);
    let mut out = json!({
        "width": Length(own.width),
        "height": Length(own.height),
        "own_padding": own.own_padding,
        "hatch": json(&hatch(&fill)),
        "padding": json(&padding(if own.own_padding { own.padding } else { table.padding })),
        "vertical_alignment": CellAlignment::from(own.vertical_alignment),
        "direction": TextDirection::from(own.direction),
        "wrap": Wrap::from(own.wrap),
        "header": own.header,
        "protected": own.protected,
        "editable": own.editable,
        "name": own.name,
    });
    if let (Some(out), Value::Object(border)) = (out.as_object_mut(), border) {
        out.extend(border);
    }
    out
}

fn object_format(own: &Control) -> Value {
    let mut out = json!({ "kind": kind_of(own) });
    if let Some(frame) = own.frame.as_deref() {
        let length = |extent: Extent| match extent {
            Extent::Length(length) => json!(Length(length)),
            Extent::Share { .. } => Value::Null,
        };
        out["format"] = json(&ObjectFormat::of(frame));
        (out["width"], out["height"]) = (length(frame.width), length(frame.height));
        out["caption"] = frame.caption.map_or(json!("none"), |own| json(&CaptionFormat::of(own)));
    }
    if let Some(Setting::HeaderFooter(running)) = &own.setting {
        // 화면이 이미 있는 머리말을 알아보는 데 쓴다. 이름은 `repeated`의 `kind`와 `page.header`의 `pages`다.
        let kind = match running.edge {
            PageEdge::Top => RepeatedKind::Header,
            PageEdge::Bottom => RepeatedKind::Footer,
        };
        out["running"] = json!({ "kind": kind, "pages": crate::format::names::Pages::from(running.pages) });
    }
    if let Some(table) = own.table.as_deref() {
        out["table"] = json!({
            "rows": table.rows,
            "columns": table.columns,
            "page_break": crate::format::names::TableBreak::from(table.page_break),
            "repeat_header": table.repeat_header,
            "spacing": Length(table.spacing),
            "padding": json(&padding(table.padding)),
            "fixed": table.fixed,
        });
    }
    if let Some(Object::Shape(shape)) = own.object.as_deref() {
        if let ShapeKind::Picture(picture) = &shape.kind {
            let source = picture
                .source
                .map(|own| json!({ "width": Length(own.width), "height": Length(own.height) }));
            let crop = picture.source.zip(picture.crop).map(|(whole, crop)| {
                json(&PaddingFormat::of(
                    crop.left,
                    whole.width - crop.right,
                    crop.top,
                    whole.height - crop.bottom,
                ))
            });
            out["picture"] = json!({ "source": source, "crop": crop });
        }
        let fillable = matches!(
            shape.kind,
            ShapeKind::Rectangle { .. }
                | ShapeKind::Ellipse { .. }
                | ShapeKind::Arc { .. }
                | ShapeKind::Polygon(_)
                | ShapeKind::Curve { .. }
        );
        let fill = fillable
            .then(|| crate::format::border::fill_color(&shape.fill))
            .flatten();
        let roundness = match shape.kind {
            ShapeKind::Rectangle { roundness, .. } => Some(roundness),
            _ => None,
        };
        let line = shape
            .line
            .as_ref()
            .map_or(json!("none"), |own| json(&ShapeLine::of(own)));
        out["shape"] = json!({
            "line": line,
            "fill": fill.map(|own| own.into_option().map_or(json!("none"), |own: Color| json!(own))),
            "roundness": roundness,
            "padding": shape.text.map(|own| json(&padding(own.margin))),
            "vertical_alignment": shape.text.map(|own| crate::format::names::CellAlignment::from(own.vertical_alignment)),
        });
    }
    out
}

pub fn shape_kind(kind: &ShapeKind) -> &'static str {
    match kind {
        ShapeKind::Line { .. } => "line",
        ShapeKind::Rectangle { .. } => "rectangle",
        ShapeKind::Ellipse { .. } => "ellipse",
        ShapeKind::Arc { .. } => "arc",
        ShapeKind::Polygon(_) => "polygon",
        ShapeKind::Curve { .. } => "curve",
        ShapeKind::Connector { .. } => "connector",
        ShapeKind::Picture(_) => "picture",
        ShapeKind::Embedded(_) => "embedded",
        ShapeKind::Group(_) => "group",
        ShapeKind::Unknown => "unknown",
    }
}
