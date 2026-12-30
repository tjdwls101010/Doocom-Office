//! 화면이 문서에게 묻는 것. 문서를 바꾸지 않는다. 값의 꼴과 주소는 명령에 주는 것과 같아, 답을 고쳐 그대로 명령에 줄 수 있다.

use crate::{
    address::{Address, CellRange, ObjectAddress},
    cell_name::CellName,
    cmd::{
        document::InformationFormat,
        page::{ColumnFormat, NumberPlace, PageFormat},
        picture::opacity,
        section::{NoteFormat, SectionFormat},
        table::border_of,
    },
    format::{
        border::line,
        json,
        names::{ImageEffect, NoteKind},
        number::NumberShape,
        value::{Color, Length, OrNone},
    },
    heads::Heads,
    picked::Selected,
    registry::CommandError,
    search::Query,
    session::Session,
    target::bad_object,
    templates::is_blank,
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    columns::Columns,
    document::Document,
    frame::TextWrap,
    number::{Hidden, PageNumber},
    object::{Object, ShapeKind},
    paragraph::{Control, ControlKind, List, Setting},
    position::{ParagraphPath, Position},
    shown::blanks,
    style::{Border, Heading as ParaHeading, Script, StyleKind},
    table::Block,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// 명령 하나의 인자에 지금 값을 채운 것
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Properties {
    /// 그 명령에 그대로 줄 수 있는 인자. 고른 곳의 주소가 들어 있고, 섞인 값은 빠져 있다.
    pub params: Value,
    /// 고른 곳에서 서로 다른 값의 이름. `size`, `font.hangul`
    pub mixed: Vec<String>,
    /// 명령 인자와 꼴이 다른 지금 값. `cell.border`의 변별 선(`lines`)처럼 화면이 보여 주는 데 쓴다.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

/// 커서와 고른 것이 무엇인가. 어느 단추를 켤지 정하는 데 쓴다.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Around {
    pub selected: Selected,
    /// 커서를 품은 가장 안쪽 표
    pub table: Option<ObjectAddress>,
    /// 그 표에서 커서가 있는 칸
    pub cell: Option<CellRange>,
    /// 그 칸의 줄과 칸의 이름
    pub cell_name: Option<CellName>,
    /// 셀 블록이면 그 줄 수와 칸 수
    pub cells: Option<(usize, usize)>,
    /// 고른 개체나, 커서를 품은 글상자
    pub object: Option<PickedObject>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PickedObject {
    pub object: ObjectAddress,
    /// `table`, `equation`, `picture`, `text_box`, `embedded`(OLE와 차트), `rectangle`처럼 `object_formats`의 `kind`와 같다.
    pub kind: &'static str,
}

/// 개요 문단 하나
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Heading {
    pub at: Address,
    /// 1부터
    pub level: u8,
    /// 저절로 매겨진 번호. `1.`, `가.`
    pub label: Option<String>,
    pub text: String,
    pub page: Option<usize>,
}

/// 스타일 하나와 그 모양의 요약
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StyleEntry {
    pub name: String,
    pub english_name: String,
    /// `paragraph`나 `character`
    pub kind: &'static str,
    /// 한글 글꼴
    pub font: Option<String>,
    pub size: Length,
    pub bold: bool,
    pub italic: bool,
    pub color: Color,
    /// 다음 문단에 쓸 스타일
    pub next: Option<String>,
}

/// 쪽 하나에 놓인 표의 선과 개체의 네모. 길이는 쪽의 왼쪽 위에서 잰 포인트다.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Geometry {
    pub tables: Vec<TableLines>,
    pub objects: Vec<ObjectPlace>,
    /// 표 안과 표에 가까운 줄마다 글이 덮는 네모. 누른 곳이 글인지 표의 선인지 가르는 데 쓴다.
    pub text: Vec<TextPlace>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct TextPlace {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TableLines {
    pub table: ObjectAddress,
    /// 이 쪽에 보이는 세로 경계들의 (`table.move_border`의 `border`, 자리). 0번은 표의 왼쪽 끝이라 옮길 수 없다.
    pub columns: Vec<(u16, f64)>,
    /// 이 쪽에 보이는 가로 경계들
    pub rows: Vec<(u16, f64)>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ObjectPlace {
    pub object: ObjectAddress,
    pub kind: &'static str,
    /// 글 뒤에 깔렸다. 그 위의 글과 표가 먼저 눌린다.
    pub behind: bool,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// 글 뒤에 깔린 개체인가
pub(crate) fn is_behind(control: &Control) -> bool {
    let frame = control.frame.as_deref();
    frame.is_some_and(|own| !own.as_character && own.wrap == TextWrap::BehindText)
}

/// 문서의 통계
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Statistics {
    /// 빈칸을 넣은 글자 수. 표와 각주 안의 글도 센다.
    pub characters: usize,
    pub characters_without_spaces: usize,
    /// 빈칸으로 나눈 낱말 수
    pub words: usize,
    /// 본문의 문단 수
    pub paragraphs: usize,
    /// 안에 든 것까지의 문단 수
    pub every_paragraph: usize,
    pub sections: usize,
    pub pages: usize,
    pub tables: usize,
    pub pictures: usize,
}

/// 붙임판에 놓을 것
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Copied {
    /// `text.paste`의 `native`에 줄 이름표
    pub native: String,
    pub html: String,
    pub text: String,
}

/// 쓰는 일의 어디쯤인 문서인가
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// 글도 보이는 것도 없다.
    Blank,
    /// 앱의 템플릿을 채우는 중이다.
    Template,
    /// 채우라고 비워 둔 곳이 많은, 받은 양식이다.
    Form,
    Written,
}

/// 물음의 이름들
const QUERIES: [&str; 28] = [
    "summary",
    "text",
    "fields",
    "field",
    "properties",
    "context",
    "outline",
    "styles",
    "fonts",
    "find",
    "matches",
    "geometry",
    "statistics",
    "selection_count",
    "copy",
    "notes",
    "object",
    "cells",
    "export",
    "running",
    "missing_fonts",
    "marks",
    "printed_numbers",
    "review",
    "chosen",
    "stage",
    "alike",
    "unfilled",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AskText {
    from: Option<Address>,
    limit: Option<usize>,
    query: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AskProperties {
    command: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AskFind {
    find: Query,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AskRunning {
    page: usize,
    at: Option<Address>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AskPage {
    page: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AskAlike {
    gaps: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AskObject {
    object: ObjectAddress,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AskCells {
    table: ObjectAddress,
    cells: Option<CellRange>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AskExport {
    markdown: bool,
}

impl Session {
    /// 이름과 JSON으로 묻는다. 아래의 질의들을 그대로 부른다. `ffi`처럼 글로만 주고받는 곳에서 쓴다.
    ///
    /// - `summary`, `outline`, `styles`, `fonts`, `statistics`, `context`: 인자가 없다.
    /// - `printed_numbers`: 쪽마다 실제로 찍히는 쪽 번호. 없거나 감춘 쪽은 `null`이다.
    /// - `text` `{"from"?, "limit"?, "query"?}`
    /// - `fields` `{"from"?, "limit"?, "query"?}`
    /// - `field`: 커서를 품은 필드 하나. `fields`의 것에서 순번(`number`)이 빠진다. 없으면 `null`
    /// - `properties` `{"command": "char.format"}`
    /// - `find` `{"find": {"text": "…", "regex"?, "match_case"?, "whole_word"?, "char"?, "para"?, "style"?}, "limit"?}`. `matches`도 같고, 모두 몇 곳인지와 지금 고른 것이 몇 번째인지를 함께 답한다
    /// - `geometry` `{"page": 0}`
    /// - `object` `{"object": "s1/p5/o1"}`, `cells` `{"table": "s1/p4/t1", "cells"?: "r1c1:r2c2"}`
    /// - `copy`: 고른 것이 없으면 `null`
    /// - `notes`: 각주와 미주의 `note.format` 인자를 함께
    /// - `review`: 아직 확인하지 않은 AI의 고침들. 없으면 `null`이다
    /// - `chosen`: 고른 것이 걸친 문단들의 주소
    /// - `selection_count`: 고른 글의 글자 수(`Count`). 글을 고르지 않았으면 `null`이다
    /// - `stage`: 쓰는 일의 어디쯤인가(`Stage`)
    /// - `unfilled`: 템플릿에서 온 문서면 아직 채우지 않은 곳들(`Unfilled`). 아니면 `null`이다
    /// - `alike` `{"gaps": false}`: 같은 기호로 시작하는 문단들과 그 모양들(`Alike`)
    /// - `export` `{"markdown": true}`
    pub fn query(&mut self, name: &str, params: Value) -> Result<Value, CommandError> {
        fn read<T: DeserializeOwned>(params: Value) -> Result<T, CommandError> {
            serde_json::from_value(params).map_err(|error| CommandError::BadParams(error.to_string()))
        }
        Ok(match name {
            "summary" => json!(self.summary()),
            "text" => {
                let own: AskText = read(params)?;
                json!(self.text(own.from.as_ref(), own.limit.unwrap_or(usize::MAX), own.query.as_deref())?)
            }
            "fields" => {
                let own: AskText = read(params)?;
                json!(self.fields(own.from.as_ref(), own.limit.unwrap_or(usize::MAX), own.query.as_deref())?)
            }
            "field" => json!(self.field_here()),
            "properties" => {
                let command = read::<AskProperties>(params)?.command;
                // 지금 쪽에 놓인 문단을 가려야 하는 것들이라 배치가 없으면 먼저 만든다.
                if ["page.hide", "number.restart"].contains(&command.as_str()) {
                    self.pages();
                }
                json!(self.properties(&command)?)
            }
            "context" => json!(self.around()),
            "outline" => json!(self.outline()),
            "styles" => json!(self.styles()),
            "fonts" => json!(self.fonts_in_use()),
            "find" => {
                let own: AskFind = read(params)?;
                json!(self.find(&own.find, own.limit.unwrap_or(usize::MAX))?)
            }
            "matches" => {
                let own: AskFind = read(params)?;
                json!(self.matches(&own.find, own.limit.unwrap_or(usize::MAX))?)
            }
            "geometry" => json!(self.geometry(read::<AskPage>(params)?.page)),
            "statistics" => json!(self.statistics()),
            "missing_fonts" => json!(self.missing_fonts()),
            "printed_numbers" => json!(self.printed_numbers()),
            "review" => json!(self.review()),
            "chosen" => json!(self.chosen_paragraphs()),
            "selection_count" => json!(self.selection_count()),
            "stage" => json!(self.stage()),
            "alike" => json!(self.alike(read::<AskAlike>(params)?.gaps)),
            "unfilled" => json!(self.unfilled()),
            "marks" => json!(self.marks(read::<AskPage>(params)?.page)),
            "running" => {
                let own: AskRunning = read(params)?;
                json!(self.running_on(own.page, own.at.as_ref()))
            }
            "copy" => json!(self.copied()),
            "notes" => {
                let own = |kind| self.note_properties(kind);
                json!({ "footnote": own(NoteKind::Footnote), "endnote": own(NoteKind::Endnote) })
            }
            "object" => self.object_formats(&read::<AskObject>(params)?.object)?,
            "cells" => {
                let own: AskCells = read(params)?;
                json!(self.cell_formats(&own.table, own.cells)?)
            }
            "export" => {
                let own = match read::<AskExport>(params)?.markdown {
                    true => self.to_markdown(),
                    false => self.to_text(),
                };
                json!({ "text": own.text, "left_out": own.left_out })
            }
            _ => {
                return Err(CommandError::BadParams(format!(
                    "`{name}`라는 물음은 없다. 있는 물음: {}",
                    QUERIES.join(", ")
                )));
            }
        })
    }

    /// 고른 것을 붙임판에 놓을 세 꼴로. 고른 것이 없으면 `None`이다.
    pub fn copied(&mut self) -> Option<Copied> {
        let own = self.copy()?;
        Some(Copied {
            html: own.html(),
            text: own.text(),
            native: own.name(),
        })
    }

    pub fn around(&self) -> Around {
        let document = self.document();
        let selected = self.selected();
        let owners = std::iter::successors(self.caret().path.owner(), |(owner, _)| owner.path.owner());
        let owners: Vec<_> = owners
            .filter_map(|(owner, list)| Some((control(document, &owner)?, owner, list)))
            .collect();
        let table = owners.iter().find(|(own, _, _)| own.table.is_some());
        let cell = table.and_then(|(own, _, list)| own.table.as_deref()?.cells.get(*list));
        let place = |object: &ObjectAddress| {
            let at = object.resolve(document).ok()?;
            Some(PickedObject {
                object: object.clone(),
                kind: kind_of(control(document, &at)?),
            })
        };
        let text_box = owners.iter().find(|(own, _, _)| own.kind == ControlKind::Shape);
        Around {
            table: table.and_then(|(_, owner, _)| ObjectAddress::of(document, owner)),
            cell: cell.map(|own| {
                let corner = (usize::from(own.row), usize::from(own.column));
                CellRange {
                    first: corner,
                    last: corner,
                }
            }),
            cell_name: CellName::of(document, &self.caret().path),
            cells: match &selected {
                Selected::Cells { cells, .. } => {
                    Some((cells.last.0 - cells.first.0 + 1, cells.last.1 - cells.first.1 + 1))
                }
                _ => None,
            },
            object: match &selected {
                Selected::Object { object } => place(object),
                _ => text_box
                    .and_then(|(_, owner, _)| ObjectAddress::of(document, owner))
                    .and_then(|own| place(&own)),
            },
            selected,
        }
    }

    /// 명령 하나의 인자에 고른 곳의 지금 값을 채운다. 커서가 움직일 때마다 불러도 될 만큼 싸다.
    pub fn properties(&self, command: &str) -> Result<Properties, CommandError> {
        let document = self.document();
        let (from, to) = self.span_addresses();
        let section = &document.sections[self.caret().path.section()];
        let here = Address::of(document, &self.caret().path);
        let plain = |params: Value| {
            Ok(Properties {
                params,
                mixed: vec![],
                details: None,
            })
        };
        match command {
            "char.format" => {
                let own = self.selected_formats();
                let params = json!({ "from": from, "to": to, "set": own.char });
                Ok(Properties {
                    params,
                    mixed: own.char_mixed,
                    details: None,
                })
            }
            "para.format" => {
                let own = self.selected_formats();
                let params = json!({ "from": from, "to": to, "set": own.para });
                let is_mixed = own.para_mixed.iter().any(|own| own.starts_with("border"));
                Ok(Properties {
                    params,
                    mixed: own.para_mixed,
                    details: is_mixed.then(|| json!({ "drawn": own.drawn })),
                })
            }
            "style.apply" => {
                let own = self.selected_formats();
                let Some(name) = own.style else {
                    return Err(CommandError::Refused(
                        "고른 문단들의 스타일이 서로 다르거나 이름이 없어 하나로 답할 수 없다".into(),
                    ));
                };
                if !self.matches_style(&from, &to, &name)? {
                    return Err(CommandError::Refused(format!(
                        "`{name}` 스타일 위에 따로 바꾼 모양이 있어 그대로 입히면 모양이 바뀐다"
                    )));
                }
                plain(json!({ "from": from, "to": to, "style": name }))
            }
            "field.format" => {
                let at = Address::at(document, self.caret());
                let own = self.fields_at(&at)?;
                let has_name = own.link.is_none() && own.command.is_none() && own.author.is_none();
                let set = json!({
                    "name": has_name.then_some(&own.name),
                    "guide": own.guide, "memo": own.memo, "form_editable": own.form_editable,
                    "kind": own.link, "target": own.target,
                });
                plain(json!({ "field": { "at": own.at }, "set": without_nulls(&set) }))
            }
            "list.bullet" | "list.number" | "list.outline" => self.list_properties(command, &from, &to),
            "table.format" | "table.resize" => {
                let table = self.chosen_table()?;
                let own = self.object_formats(&table)?;
                if command == "table.resize" {
                    let params =
                        without_nulls(&json!({ "table": table, "width": own["width"], "height": own["height"] }));
                    if params.get("width").is_none() && params.get("height").is_none() {
                        return Err(CommandError::Refused(
                            "표의 크기가 비율로 정해져 있어 길이로 답할 수 없다".into(),
                        ));
                    }
                    return plain(params);
                }
                let mut set = own["table"].clone();
                if let Some(set) = set.as_object_mut() {
                    ["rows", "columns"].iter().for_each(|key| drop(set.remove(*key)));
                }
                plain(json!({ "table": table, "set": set }))
            }
            "cell.format" => {
                let (table, cells) = self.chosen_cells()?;
                let own = self.cell_formats(&table, Some(cells))?.settable();
                Ok(Properties {
                    params: json!({ "table": table, "cells": cells, "set": own.cells }),
                    mixed: own.mixed,
                    details: None,
                })
            }
            "cell.border" => self.border_properties(),
            "table.resize_columns" | "table.resize_rows" => {
                let (table, cells) = self.chosen_cells()?;
                let at = table.resolve(document).map_err(|reason| bad_object(&table, reason))?;
                let own = control(document, &at).and_then(|own| own.table.as_deref());
                let own = own.ok_or_else(|| bad_object(&table, "칸의 자리를 읽지 못한 표다".into()))?;
                let block = self.looking(|context| context.cells(&table, Some(cells)))?;
                // 합친 칸 하나면 그 칸이 덮는 줄(열)을 모두 합친 것이 그 칸의 크기다.
                let mut inside = own.cells_in(block);
                let is_one = inside.next().is_some() && inside.next().is_none();
                let (name, lines, sizes) = match command {
                    "table.resize_columns" => ("width", block.left..block.right, own.column_widths()),
                    _ => ("height", block.top..block.bottom, own.row_heights()),
                };
                let (from, to) = (usize::from(lines.start), usize::from(lines.end) - 1);
                let chosen = sizes.get(from..=to).unwrap_or(&[]);
                if is_one && chosen.len() > 1 {
                    let whole: HwpUnit = chosen.iter().copied().sum();
                    let params =
                        json!({ "table": table, "from": from + 1, "to": to + 1, name: Length(whole), "whole": true });
                    return plain(params);
                }
                let Some(&first) = chosen.first() else {
                    return Err(bad_object(&table, "고른 줄(열)이 표의 범위를 벗어난다".into()));
                };
                if !chosen.iter().all(|&size| size == first) {
                    return Err(CommandError::Refused(
                        "고른 줄(열)의 크기가 서로 달라 하나의 값으로 답할 수 없다".into(),
                    ));
                }
                if first < doocom_model::table::Table::LEAST {
                    return Err(CommandError::Refused(
                        "줄(열)의 크기가 1mm보다 작아 그대로 부를 수 없다".into(),
                    ));
                }
                plain(json!({ "table": table, "from": from + 1, "to": to + 1, name: Length(first) }))
            }
            "object.format" | "object.resize" | "object.turn" | "object.caption" | "shape.format"
            | "picture.format" | "picture.crop" => plain(self.object_properties(command)?),
            "page.setup" => plain(json!({ "at": here, "set": json(&PageFormat::of(section)) })),
            "section.format" => plain(json!({ "at": here, "set": json(&SectionFormat::of(&section.setup)) })),
            "note.format" => {
                // 커서가 미주 안이면 미주의 모양이다.
                let owner = self
                    .caret()
                    .path
                    .owner()
                    .and_then(|(owner, _)| control(document, &owner));
                let endnote = matches!(
                    owner.and_then(|own| own.setting.as_ref()),
                    Some(Setting::Note(doocom_model::paragraph::NoteKind::Endnote))
                );
                let kind = if endnote { NoteKind::Endnote } else { NoteKind::Footnote };
                plain(self.note_properties(kind))
            }
            "column.format" => {
                let (at, own) = self.effective(|own| match own {
                    Setting::Columns(own) => Some(own.clone()),
                    _ => None,
                });
                let own = own.unwrap_or_else(Columns::default);
                plain(json!({ "at": at, "set": json(&ColumnFormat::of(&own)) }))
            }
            "page.number" => {
                let (at, own) = self.effective(|own| match own {
                    Setting::PageNumber(own) => Some(*own),
                    _ => None,
                });
                let own = own.unwrap_or(PageNumber::default());
                let place = own.place.map(|own| NumberPlace {
                    edge: own.edge.into(),
                    align: own.align.into(),
                });
                plain(json!({
                    "at": at,
                    "place": json(&OrNone::from(place)),
                    "number": NumberShape::of(own.number_kind).unwrap_or_default(),
                    "dash": own.dash.is_some(),
                }))
            }
            "page.hide" => plain(self.hide_properties()?),
            "number.restart" => {
                let (params, every) = self.restart_properties()?;
                let details = (every.len() > 1).then(|| json!({ "every": every }));
                Ok(Properties {
                    params,
                    mixed: vec![],
                    details,
                })
            }
            "document.information" => plain(json!({ "set": json(&InformationFormat::of(&document.information)) })),
            _ => Err(CommandError::BadParams(format!(
                "`{command}`의 지금 값은 물을 수 없다. 물을 수 있는 명령: {}",
                WITH_PROPERTIES.join(", ")
            ))),
        }
    }

    /// 이 종류의 주석 모양
    fn note_properties(&self, kind: NoteKind) -> Value {
        let setup = &self.document().sections[self.caret().path.section()].setup;
        let own = match kind {
            NoteKind::Footnote => &setup.footnotes,
            NoteKind::Endnote => &setup.endnotes,
        };
        let here = Address::of(self.document(), &self.caret().path);
        json!({ "at": here, "kind": kind, "set": json(&NoteFormat::of(own)) })
    }

    /// 고른 글의 두 끝. 고른 것이 없으면 둘 다 커서다.
    fn span_addresses(&self) -> (Address, Address) {
        match self.selected() {
            Selected::Text { from, to } | Selected::Cells { from, to, .. } => (from, to),
            Selected::Caret { at } => (at.clone(), at),
            Selected::Object { .. } => {
                let at = Address::at(self.document(), self.caret());
                (at.clone(), at)
            }
        }
    }

    fn matches_style(&self, from: &Address, to: &Address, name: &str) -> Result<bool, CommandError> {
        let styles = &self.document().styles;
        let id = crate::cmd::style::find(styles, name)?;
        let style = &styles.named[id.0 as usize];
        let parts = self.looking(|context| context.span(from, to, false))?;
        Ok(parts.iter().all(|part| {
            let Some(own) = self.document().paragraph(&part.path) else {
                return false;
            };
            match style.kind {
                StyleKind::Paragraph => {
                    own.style == id
                        && own.para_shape == style.para_shape
                        && own.shape_at(own.len()) == style.char_shape
                        && own
                            .shapes_in(own.text_start()..own.len())
                            .all(|(_, shape)| shape == style.char_shape)
                }
                StyleKind::Character => {
                    own.shapes_in(part.range.clone())
                        .all(|(_, shape)| shape == style.char_shape)
                        && (!part.to_end || own.shape_at(own.len()) == style.char_shape)
                }
            }
        }))
    }

    /// 수준만 섞였으면 나머지를 답한다. `level`을 적지 않은 명령은 문단마다 지금 수준을 지킨다.
    fn list_properties(&self, command: &str, from: &Address, to: &Address) -> Result<Properties, CommandError> {
        let refused = |reason: &str| Err(CommandError::Refused(reason.into()));
        let styles = &self.document().styles;
        let parts = self.looking(|context| context.span(from, to, false))?;
        let headings: Vec<ParaHeading> = parts
            .iter()
            .map(|part| {
                let own = self.document().paragraph(&part.path);
                let shape = own.and_then(|own| styles.para_shape(own.para_shape));
                shape.map(|own| own.heading).unwrap_or_default()
            })
            .collect();
        let mut params = json!({ "from": from, "to": to });
        let (mut levels, mut bullets, mut numberings) = (vec![], vec![], vec![]);
        for own in &headings {
            match (command, own) {
                ("list.bullet", ParaHeading::Bullet { bullet, level }) => {
                    levels.push(*level);
                    bullets.push(styles.bullets.get(bullet.0).map_or('\0', |own| own.character));
                }
                ("list.number", ParaHeading::Number { numbering, level }) => {
                    levels.push(*level);
                    numberings.push(*numbering);
                }
                ("list.outline", ParaHeading::Outline { level }) => levels.push(*level),
                ("list.bullet", _) => return refused("글머리표가 있는 문단이 아니거나 모양이 섞여 있다"),
                ("list.number", _) => return refused("문단 번호가 있는 문단이 아닌 것이 섞여 있다"),
                _ => return refused("개요 문단이 아닌 것이 섞여 있다"),
            }
        }
        if let Some(&character) = bullets.first() {
            if bullets.iter().any(|own| *own != character) {
                return refused("고른 문단들의 글머리표가 서로 달라 하나로 답할 수 없다");
            }
            if character.is_control() || character.is_whitespace() {
                return refused("보이는 글자 글머리표가 아니라 그대로 부를 수 없다");
            }
            params["character"] = json!(character);
        }
        if let Some(&first) = numberings.first() {
            if numberings.iter().any(|own| *own != first) {
                return refused("고른 문단들이 서로 다른 번호 목록이라 하나로 답할 수 없다");
            }
            let Some(numbering) = styles.numberings.get(first.0) else {
                return refused("문단 번호 정의를 찾지 못했다");
            };
            params["start"] = json!(numbering.levels.first().map_or(1, |own| own.start.max(1)));
            let levels = numbering.levels.iter().map(|own| {
                let number = NumberShape::of(own.head.number_kind).unwrap_or_default();
                json!({ "format": own.format, "number": number })
            });
            params["levels"] = levels.collect();
            // `start`나 `levels`만 적으면 새 목록을 시작하므로, 지금 목록을 지킨다는 뜻을 함께 적는다.
            params["restart"] = json!(false);
        }
        if command == "list.outline" && self.document().sections[self.caret().path.section()].outline.is_none() {
            return refused("구역에 개요 번호 정의가 없어 그대로 부르면 개요 정의가 새로 생긴다");
        }
        let mixed = levels.windows(2).any(|pair| pair[0] != pair[1]);
        if let (false, Some(level)) = (mixed, levels.first()) {
            params["level"] = json!(level + 1);
        }
        Ok(Properties {
            params,
            mixed: if mixed { vec!["level".into()] } else { vec![] },
            details: None,
        })
    }

    /// 명령을 받을 표: 고른 칸의 표, 고른 표, 커서를 품은 가장 안쪽 표
    fn chosen_table(&self) -> Result<ObjectAddress, CommandError> {
        let own = self.around();
        let picked = own.object.filter(|own| own.kind == "table").map(|own| own.object);
        let cells = match own.selected {
            Selected::Cells { table, .. } => Some(table),
            _ => None,
        };
        let chosen = cells.or(picked).or(own.table);
        chosen.ok_or_else(|| CommandError::Refused("커서가 표 안에 있지 않고 고른 표도 없다".into()))
    }

    fn chosen_cells(&self) -> Result<(ObjectAddress, CellRange), CommandError> {
        let table = self.chosen_table()?;
        let own = self.around();
        let cells = match own.selected {
            Selected::Cells { cells, .. } => Some(cells),
            _ => own.cell.filter(|_| own.table.as_ref() == Some(&table)),
        };
        // 표를 통째로 골랐으면 모든 칸이다.
        let whole = || {
            let at = table
                .resolve(self.document())
                .map_err(|reason| bad_object(&table, reason))?;
            let own = control(self.document(), &at).and_then(|own| own.table.as_deref());
            let own = own.ok_or_else(|| bad_object(&table, "칸의 자리를 읽지 못한 표다".into()))?;
            Ok::<_, CommandError>(CellRange {
                first: (0, 0),
                last: (usize::from(own.rows) - 1, usize::from(own.columns) - 1),
            })
        };
        let cells = cells.map_or_else(whole, Ok)?;
        Ok((table, cells))
    }

    /// 고른 칸들의 네 바깥 변과 안쪽 선, 대각선의 지금 선. `lines`의 이름은 `cell.border`의 `edges`에 적는 이름이다. `drawn`은 칸마다 선이 있는 변이다. 선이 서로 달라 `lines`에 없는 변도 굵기만 바꿀 수 있는지 안다.
    fn border_properties(&self) -> Result<Properties, CommandError> {
        let (table, cells) = self.chosen_cells()?;
        let at = table
            .resolve(self.document())
            .map_err(|reason| bad_object(&table, reason))?;
        let own = control(self.document(), &at).and_then(|own| own.table.as_deref());
        let own = own.ok_or_else(|| bad_object(&table, "칸의 자리를 읽지 못한 표다".into()))?;
        let block = self.looking(|context| context.cells(&table, Some(cells)))?;
        let mut found: BTreeMap<&str, Vec<Option<Border>>> = BTreeMap::new();
        for list in own.cells_in(block) {
            let cell = own.cells[list].block();
            let border = border_of(self.document(), own.cells[list].border_fill);
            let crossed = |shape: u8| border.diagonal.filter(|_| shape != 0);
            for (name, line) in [
                (
                    if cell.left == block.left {
                        "left"
                    } else {
                        "inside_vertical"
                    },
                    border.left,
                ),
                (
                    if cell.right == block.right {
                        "right"
                    } else {
                        "inside_vertical"
                    },
                    border.right,
                ),
                (
                    if cell.top == block.top {
                        "top"
                    } else {
                        "inside_horizontal"
                    },
                    border.top,
                ),
                (
                    if cell.bottom == block.bottom {
                        "bottom"
                    } else {
                        "inside_horizontal"
                    },
                    border.bottom,
                ),
                ("diagonal_down", crossed(border.back_slash.shape)),
                ("diagonal_up", crossed(border.slash.shape)),
            ] {
                found.entry(name).or_default().push(line);
            }
        }
        let (mut lines, mut mixed, mut drawn) = (Map::new(), vec![], vec![]);
        for (name, own) in found {
            if own.iter().all(Option::is_some) {
                drawn.push(name);
            }
            match own.windows(2).all(|pair| pair[0] == pair[1]) {
                true => drop(lines.insert(name.into(), json(&own.first().copied().and_then(line)))),
                false => mixed.push(name.to_owned()),
            }
        }
        let preferred = [
            "left",
            "right",
            "top",
            "bottom",
            "inside_horizontal",
            "inside_vertical",
            "diagonal_down",
            "diagonal_up",
        ];
        let sample = preferred
            .iter()
            .find_map(|edge| lines.get(*edge).map(|line| (*edge, line.clone())));
        let Some((edge, sample_line)) = sample else {
            return Err(CommandError::Refused(
                "고른 칸들의 테두리가 변마다 서로 달라 하나의 값으로 답할 수 없다".into(),
            ));
        };
        Ok(Properties {
            params: json!({ "table": table, "cells": cells, "edges": [edge], "line": sample_line }),
            mixed,
            details: Some(json!({ "lines": lines, "drawn": drawn })),
        })
    }

    fn object_properties(&self, command: &str) -> Result<Value, CommandError> {
        let own = self.around();
        let picked = own.object.map(|own| own.object).or(own.table);
        let object = picked.ok_or_else(|| CommandError::Refused("고른 개체가 없다".into()))?;
        let own = self.object_formats(&object)?;
        let at = object
            .resolve(self.document())
            .map_err(|reason| bad_object(&object, reason))?;
        let shape = control(self.document(), &at).and_then(|own| match own.object.as_deref() {
            Some(Object::Shape(own)) => Some(own),
            _ => None,
        });
        let missing = |what: &str| bad_object(&object, format!("{what}이 아니다"));
        let picture = shape.and_then(|own| match &own.kind {
            ShapeKind::Picture(own) => Some(own),
            _ => None,
        });
        Ok(match command {
            "object.format" => json!({ "object": object, "set": own["format"] }),
            "object.resize" => {
                shape.ok_or_else(|| missing("그림이나 도형"))?;
                if own["width"].is_null() || own["height"].is_null() {
                    return Err(bad_object(
                        &object,
                        "크기를 쪽이나 단에 대한 비율로 정한 개체라 길이로 답할 수 없다".into(),
                    ));
                }
                json!({ "object": object, "width": own["width"], "height": own["height"] })
            }
            "object.caption" => json!({ "object": object, "caption": own["caption"] }),
            "object.turn" => {
                let own = shape.ok_or_else(|| missing("그림이나 도형"))?;
                if matches!(own.kind, ShapeKind::Group(_)) {
                    return Err(bad_object(&object, "묶은 개체라 돌릴 수 없다".into()));
                }
                json!({
                    "object": object,
                    "degrees": own.rotation.degrees % 360,
                    "flip_horizontal": own.flip.horizontal,
                    "flip_vertical": own.flip.vertical,
                })
            }
            "shape.format" => {
                shape.ok_or_else(|| missing("도형"))?;
                json!({ "object": object, "set": without_nulls(&own["shape"]) })
            }
            "picture.crop" => {
                let picture = picture.ok_or_else(|| missing("그림"))?;
                if picture.source.is_none() {
                    return Err(bad_object(
                        &object,
                        "그림의 원래 크기가 적혀 있지 않아 자를 수 없다".into(),
                    ));
                }
                let mut params = without_nulls(&own["picture"]["crop"]);
                params["object"] = json!(object);
                params
            }
            _ => {
                let picture = picture.ok_or_else(|| missing("그림"))?;
                let image = picture.image.as_ref();
                json!({ "object": object, "set": {
                    "brightness": image.map_or(0, |own| own.brightness),
                    "contrast": image.map_or(0, |own| own.contrast),
                    "opacity": opacity(picture.alpha),
                    "effect": ImageEffect::from(image.map(|own| own.effect).unwrap_or_default()),
                }})
            }
        })
    }

    /// 커서가 있는 쪽. 배치가 아직 없으면 모른다.
    fn page_here(&self) -> Option<&doocom_layout::Page> {
        let caret = self.caret();
        let body_path = ParagraphPath::body(caret.path.section(), caret.path.body_index());
        let pages = self.cached_pages()?;
        // 본문 밖(표 칸·글상자·주석)에 커서가 있으면 그것을 품은 본문 자리로 쪽을 찾는다.
        let body_pos = std::iter::successors(Some(caret.clone()), |own| own.path.owner().map(|(owner, _)| owner))
            .last()
            .unwrap_or_else(|| Position {
                path: body_path.clone(),
                offset: 0,
            });
        let spot = doocom_layout::Spot {
            position: body_pos,
            line_end: false,
        };
        let index = pages.line_of(&spot).map(|(page, _)| page).or_else(|| {
            pages.iter().position(|page| {
                page.lines().iter().any(|line| line.path == body_path)
                    || page.objects().iter().any(|own| own.owner.path == body_path)
            })
        });
        pages.iter().nth(index?).map(|own| &**own)
    }

    /// 이 쪽부터 듣는 설정을 새로 달 본문 문단: 커서의 문단이 이 쪽에서 시작하면 그것, 앞쪽에서 이어진 것이면 이 쪽에서 시작하는 첫 문단. 앞쪽에서 이어진 문단에 달면 앞쪽부터 듣는다.
    fn starting_here(&self) -> Result<ParagraphPath, CommandError> {
        let path = ParagraphPath::body(self.caret().path.section(), self.caret().path.body_index());
        let Some(page) = self.page_here() else { return Ok(path) };
        let starts = || {
            let own = page.lines().iter();
            own.filter(|line| line.first && line.path.is_body() && line.path.section() == path.section())
        };
        if starts().any(|line| line.path == path) {
            return Ok(path);
        }
        let first = starts().next().map(|line| line.path.clone());
        first.ok_or_else(|| {
            CommandError::Refused("이 쪽에서 시작하는 문단이 없다. 앞쪽에서 이어진 문단에 달면 앞쪽부터 바뀐다".into())
        })
    }

    /// 커서가 있는 쪽에 놓인 본문 문단들의 설정. 한 쪽에만 듣는 것(감추기)이나 그 쪽부터 듣는 것(새 번호)은 커서의 문단이 아니라 같은 쪽의 다른 문단에 있을 수 있다.
    fn settings_on_page(&self) -> Vec<(ParagraphPath, Setting)> {
        let document = self.document();
        let caret = self.caret();
        let section_index = caret.path.section();
        let body_index = caret.path.body_index();
        let body_path = ParagraphPath::body(section_index, body_index);
        let mut out = vec![];
        let mut collect = |path: &ParagraphPath, start: usize, end: usize, first: bool, last: bool| {
            let Some(paragraph) = document.paragraph(path) else {
                return;
            };
            for (offset, control) in paragraph.controls() {
                if (!first && offset < start) || (!last && offset >= end) {
                    continue;
                }
                out.extend(control.setting.clone().map(|own| (path.clone(), own)));
            }
        };
        if self.cached_pages().is_some() {
            if let Some(page) = self.page_here() {
                for line in page.lines() {
                    if line.path.is_body() && line.path.section() == section_index {
                        collect(&line.path, line.line.start, line.end, line.first, line.last);
                    }
                }
            } else {
                collect(&body_path, 0, usize::MAX, true, true);
            }
        } else {
            // 배치가 아직 없으면 같은 구역에서 명시적 쪽 나눔 사이만 본다.
            let section = &document.sections[section_index];
            let starts_page = |index: usize| {
                let own = &section.paragraphs[index];
                own.breaks.page
                    || document
                        .styles
                        .para_shape(own.para_shape)
                        .is_some_and(|shape| shape.page_break_before)
            };
            let mut from = body_index;
            while from > 0 && !starts_page(from) {
                from -= 1;
            }
            let mut to = body_index;
            while to + 1 < section.paragraphs.len() && !starts_page(to + 1) {
                to += 1;
            }
            for index in from..=to {
                collect(&ParagraphPath::body(section_index, index), 0, usize::MAX, true, true);
            }
        }
        out
    }

    /// 지금 쪽에서 `page.hide`로 감춘 것들과, 그 설정이 놓인 본문 문단
    fn hide_properties(&self) -> Result<Value, CommandError> {
        let mut hidden = Hidden::default();
        let mut owner = None;
        for (path, own) in self.settings_on_page() {
            let Setting::Hidden(own) = own else { continue };
            if own != Hidden::default() && owner.is_none() {
                owner = Some(path);
            }
            hidden.header |= own.header;
            hidden.footer |= own.footer;
            hidden.master_page |= own.master_page;
            hidden.border |= own.border;
            hidden.background |= own.background;
            hidden.page_number |= own.page_number;
        }
        let at = owner.map_or_else(|| self.starting_here(), Ok)?;
        let at = Address::of(self.document(), &at);
        Ok(json!({
            "at": at,
            "header": hidden.header,
            "footer": hidden.footer,
            "master_page": hidden.master_page,
            "border": hidden.border,
            "background": hidden.background,
            "page_number": hidden.page_number,
        }))
    }

    /// 지금 쪽의 번호를 새로 시작하는가, 그리고 이 쪽에서 새 번호가 놓인 모든 문단. 한 쪽에 여럿이면 마지막 것이 듣고, 그것만 없애면 앞의 것이 듣는다.
    fn restart_properties(&self) -> Result<(Value, Vec<Address>), CommandError> {
        let news = self.settings_on_page().into_iter().filter_map(|(path, own)| match own {
            Setting::NewNumber(own) if own.kind == doocom_model::number::NumberKind::Page => Some((path, own.number)),
            _ => None,
        });
        let mut news: Vec<_> = news.collect();
        let every = news
            .iter()
            .map(|(path, _)| Address::of(self.document(), path))
            .collect();
        let last = news.pop();
        let number = last.as_ref().map_or(json!("none"), |(_, own)| json!(own));
        let at = last.map_or_else(|| self.starting_here(), |(path, _)| Ok(path))?;
        let at = Address::of(self.document(), &at);
        Ok((json!({ "at": at, "kind": "page", "number": number }), every))
    }

    /// 커서가 있는 문단에서 쓰이고 있는 설정과, 그것이 놓인 문단. 커서의 문단까지 마지막에 놓인 것이다. 없으면 커서의 문단이다.
    fn effective<T>(&self, pick: impl Fn(&Setting) -> Option<T>) -> (Address, Option<T>) {
        let caret = &self.caret().path;
        let section = &self.document().sections[caret.section()];
        let until = section.paragraphs.iter().enumerate().take(caret.body_index() + 1);
        let settings = until.flat_map(|(index, own)| own.controls().map(move |(_, own)| (index, own)));
        let found = settings
            .filter_map(|(index, own)| Some((index, pick(own.setting.as_ref()?)?)))
            .last();
        let (index, own) = found.map_or((caret.body_index(), None), |(index, own)| (index, Some(own)));
        let path = ParagraphPath::body(caret.section(), index);
        (Address::of(self.document(), &path), own)
    }

    /// 쪽마다 실제로 찍히는 쪽 번호. 없거나 감춘 쪽은 비어 있다.
    pub fn printed_numbers(&mut self) -> Vec<Option<String>> {
        let own = |page: &std::sync::Arc<doocom_layout::Page>| page.printed_number().map(str::to_owned);
        self.pages().iter().map(own).collect()
    }

    /// 개요 문단들. 표와 글상자 안의 것도 든다.
    pub fn outline(&mut self) -> Vec<Heading> {
        let starts = self.page_starts();
        let document = self.document();
        let heads = Heads::of(document);
        let mut out = vec![];
        for (path, own) in document.every_paragraph() {
            let shape = document.styles.para_shape(own.para_shape);
            if let Some(ParaHeading::Outline { level }) = shape.map(|own| own.heading) {
                out.push(Heading {
                    page: page_of(&starts, &path, own.text_start()),
                    at: Address::of(document, &path),
                    level: level + 1,
                    label: heads.of_paragraph(own),
                    text: own.plain_text().replace(['\n', '\t'], " ").trim().to_owned(),
                });
            }
        }
        out
    }

    /// 문서의 스타일들. 문서에 적힌 차례다.
    pub fn styles(&self) -> Vec<StyleEntry> {
        let styles = &self.document().styles;
        let entry = |own: &doocom_model::style::NamedStyle| {
            let shape = styles.char_shape(own.char_shape).cloned().unwrap_or_default();
            let font = styles.fonts[Script::Hangul].get(usize::from(shape.font[Script::Hangul]));
            StyleEntry {
                name: own.name.clone(),
                english_name: own.english_name.clone(),
                kind: match own.kind {
                    StyleKind::Paragraph => "paragraph",
                    StyleKind::Character => "character",
                },
                font: font.map(|own| own.name.clone()),
                size: Length(shape.size),
                bold: shape.bold,
                italic: shape.italic,
                color: Color(shape.color),
                next: styles.named.get(own.next.0 as usize).map(|own| own.name.clone()),
            }
        };
        styles.named.iter().map(entry).collect()
    }

    /// 문서의 글자 모양이 쓰는 글꼴의 이름들. 가나다차례다.
    pub fn fonts_in_use(&self) -> Vec<String> {
        let styles = &self.document().styles;
        let names = styles.char_shapes.iter().flat_map(|own| {
            Script::ALL
                .into_iter()
                .filter_map(|script| styles.fonts[script].get(usize::from(own.font[script])))
        });
        let names: BTreeSet<&String> = names.map(|own| &own.name).collect();
        names.into_iter().filter(|own| !own.is_empty()).cloned().collect()
    }

    /// 쪽 하나(0부터)에 놓인 표의 선과 개체의 네모. 칸 경계 끌기와 그림의 손잡이가 쓴다. 머리말처럼 되풀이하는 글을 고치는 중이면 그 안의 것만이다.
    pub fn geometry(&mut self, page: usize) -> Geometry {
        let pages = self.active_pages();
        let document = self.document();
        let mut out = Geometry::default();
        let Some(page) = pages.iter().nth(page) else { return out };
        let points = |length: HwpUnit| f64::from(length.0) / 100.0;
        for own in page.objects() {
            let Some(address) = ObjectAddress::of(document, &own.owner) else {
                continue;
            };
            if let Some(table) = own.control.table.as_deref() {
                let (mut columns, mut rows) = (BTreeMap::new(), BTreeMap::new());
                for (cell, area) in &own.cells {
                    let Some(cell) = table.cells.get(*cell) else { continue };
                    let Block {
                        top,
                        left,
                        bottom,
                        right,
                    } = cell.block();
                    columns.insert(left, points(area.left));
                    columns.insert(right, points(area.left + area.width));
                    rows.insert(top, points(area.top));
                    rows.insert(bottom, points(area.top + area.height));
                }
                out.tables.push(TableLines {
                    table: address.clone(),
                    columns: columns.into_iter().collect(),
                    rows: rows.into_iter().collect(),
                });
            }
            out.objects.push(ObjectPlace {
                object: address,
                kind: kind_of(&own.control),
                behind: is_behind(&own.control),
                x: points(own.area.left),
                y: points(own.area.top),
                width: points(own.area.width),
                height: points(own.area.height),
            });
        }
        if !out.tables.is_empty() {
            /// 화면에서 경계를 잡는 거리는 4pt이고, 가장 작은 배율(25%)이면 종이에서 16pt다.
            const NEAR: HwpUnit = HwpUnit(1600);
            let text = page.text_by_tables(NEAR).into_iter().map(|own| TextPlace {
                x: points(own.left),
                y: points(own.top),
                width: points(own.width),
                height: points(own.height),
            });
            out.text = text.collect();
        }
        out
    }

    pub fn statistics(&mut self) -> Statistics {
        let pages = self.pages().iter().len();
        let document = self.document();
        let mut out = Statistics {
            characters: 0,
            characters_without_spaces: 0,
            words: 0,
            paragraphs: document.paragraphs().count(),
            every_paragraph: 0,
            sections: document.sections.len(),
            pages,
            tables: 0,
            pictures: 0,
        };
        for (_, own) in document.every_paragraph() {
            let text = own.plain_text();
            out.every_paragraph += 1;
            out.characters += text.chars().count();
            out.characters_without_spaces += text.chars().filter(|own| !own.is_whitespace()).count();
            out.words += text.split_whitespace().count();
            for (_, own) in own.controls() {
                out.tables += usize::from(own.kind == ControlKind::Table);
                out.pictures += usize::from(kind_of(own) == "picture");
            }
        }
        out
    }

    /// 쓰는 일의 어디쯤인 문서인가. 두컴 AI가 무엇을 권할지 정한다.
    pub fn stage(&self) -> Stage {
        if is_blank(self.document()) {
            Stage::Blank
        } else if self.unfilled().is_some() {
            Stage::Template
        } else if self.has_blanks() {
            Stage::Form
        } else {
            Stage::Written
        }
    }

    /// 채우라고 비워 둔 곳이 많은 문서인가: 채우지 않은 누름틀이 있거나, 왼쪽 칸에 글이 있는 빈칸이 다섯 이상이다.
    fn has_blanks(&self) -> bool {
        const MANY: usize = 5;
        let is_empty = |own: &List| own.paragraphs.iter().all(|own| own.plain_text().trim().is_empty());
        let mut count = 0;
        for (_, own) in self.document().every_paragraph() {
            if !blanks(own).is_empty() {
                return true;
            }
            for (_, own) in own.controls() {
                let Some(table) = own.table.as_deref() else { continue };
                // 칸은 줄마다 왼쪽부터 놓여 있다.
                let cells = table.cells.iter().zip(&own.lists);
                let mut before: Option<(u16, bool)> = None;
                for (cell, list) in cells {
                    let is_blank = is_empty(list);
                    let after_name = before.is_some_and(|(row, is_blank)| row == cell.row && !is_blank);
                    count += usize::from(is_blank && after_name);
                    before = Some((cell.row, is_blank));
                }
                if count >= MANY {
                    return true;
                }
            }
        }
        false
    }

    /// 이 자리가 보이는 쪽. 1부터 센다.
    pub fn page_at(&mut self, at: &Address) -> Option<usize> {
        let path = at.resolve(self.document()).ok()?;
        page_of(&self.page_starts(), &path, at.offset.unwrap_or(0))
    }

    pub(crate) fn page_starts(&mut self) -> HashMap<ParagraphPath, Vec<(usize, usize)>> {
        page_starts(self.pages())
    }
}

/// 본문과 안쪽 문단마다의, 줄이 시작하는 자리와 쪽
pub(crate) fn page_starts(pages: &doocom_layout::Pages) -> HashMap<ParagraphPath, Vec<(usize, usize)>> {
    let mut starts: HashMap<ParagraphPath, Vec<(usize, usize)>> = HashMap::new();
    let mut without: HashMap<ParagraphPath, usize> = HashMap::new();
    for (number, page) in pages.iter().enumerate() {
        for line in page.lines() {
            starts
                .entry(line.path.clone())
                .or_default()
                .push((line.line.start, number + 1));
        }
        for own in page.objects() {
            // 칸의 글은 줄에 없을 수 있어, 그때는 품은 개체가 처음 놓인 쪽을 쓴다.
            let lists = 0..own.control.lists.len();
            for list in lists {
                let inside = ParagraphPath::inside(&own.owner, list, 0);
                without.entry(inside).or_insert(number + 1);
            }
        }
    }
    for (path, page) in without {
        starts.entry(path).or_insert_with(|| vec![(0, page)]);
    }
    starts
}

/// 문단의 한 자리가 놓인 쪽
pub(crate) fn page_of(
    starts: &HashMap<ParagraphPath, Vec<(usize, usize)>>,
    path: &ParagraphPath,
    offset: usize,
) -> Option<usize> {
    if let Some(own) = starts.get(path) {
        let before = own
            .iter()
            .filter(|(start, _)| *start <= offset)
            .max_by_key(|(start, _)| *start);
        return before.or(own.first()).map(|(_, page)| *page);
    }
    if let Some(own) = starts.get(&path.with_index(0)).filter(|_| !path.is_body()) {
        return own.first().map(|(_, page)| *page);
    }
    let (owner, _) = path.owner()?;
    page_of(starts, &owner.path, owner.offset)
}

/// 지금 값을 물을 수 있는 명령들
const WITH_PROPERTIES: [&str; 27] = [
    "char.format",
    "para.format",
    "style.apply",
    "list.bullet",
    "list.number",
    "list.outline",
    "table.format",
    "table.resize",
    "table.resize_columns",
    "table.resize_rows",
    "cell.format",
    "cell.border",
    "object.format",
    "object.resize",
    "object.turn",
    "object.caption",
    "shape.format",
    "picture.format",
    "picture.crop",
    "page.setup",
    "section.format",
    "column.format",
    "page.number",
    "page.hide",
    "number.restart",
    "note.format",
    "document.information",
];

fn control<'d>(document: &'d Document, at: &Position) -> Option<&'d Control> {
    let paragraph = document.paragraph(&at.path)?;
    let found = paragraph.controls().find(|(offset, _)| *offset == at.offset);
    found.map(|(_, own)| &**own)
}

fn without_nulls(own: &Value) -> Value {
    json(own)
}

/// 개체의 종류. 글상자는 글이 든 사각형이라 따로 부른다.
pub(crate) fn kind_of(own: &Control) -> &'static str {
    match (own.kind, own.object.as_deref()) {
        (ControlKind::Table, _) => "table",
        (ControlKind::Equation, _) => "equation",
        (ControlKind::Note, _) => "note",
        (ControlKind::HeaderFooter, _) => "header_footer",
        (ControlKind::Shape, Some(Object::Shape(own))) if own.text.is_some() => "text_box",
        (ControlKind::Shape, Some(Object::Shape(own))) => crate::formats::shape_kind(&own.kind),
        _ => "unknown",
    }
}
