//! 양식 개체의 내용 레코드. 값을 `이름:갈래:값` 꼴의 글 한 줄로 적는다. 명세에는 레코드의 이름만 있다.

use crate::{
    codes::Codes,
    parameters::string,
    record::{FORM_OBJECT, Record, u16_at, units},
    shape::below,
};
use doocom_geom::color::Color;
use doocom_model::{
    form::{Button, ButtonState, Edit, EditAlignment, Form, FormKind, ScrollBars},
    style::CharShapeId,
};
use std::fmt::Write;

/// 종류의 이름은 두 번 적혀 있고, 글자 수도 4바이트와 2바이트로 두 번 적혀 있다.
const NAME_LENGTH: usize = 4;
const COUNT_AT: usize = 8;
const TEXT_AT: usize = 12;

const STATES: Codes<ButtonState> = Codes(&[(0, ButtonState::Off), (1, ButtonState::On), (2, ButtonState::Mixed)]);
const SCROLL_BARS: Codes<ScrollBars> = Codes(&[
    (0, ScrollBars::None),
    (1, ScrollBars::Vertical),
    (2, ScrollBars::Horizontal),
    (3, ScrollBars::Both),
]);
const ALIGNMENTS: Codes<EditAlignment> = Codes(&[
    (0, EditAlignment::Left),
    (1, EditAlignment::Center),
    (2, EditAlignment::Right),
]);

/// `records`는 양식 컨트롤의 레코드 전부다. 문서에서 보지 못한 목록 상자와 스크롤 막대는 `None`이다.
pub fn read(stream: &[u8], records: &[Record]) -> Option<Form> {
    let own = below(records).find(|part| part[0].tag == FORM_OBJECT)?;
    read_record(&stream[own[0].data.clone()])
}

pub fn read_record(data: &[u8]) -> Option<Form> {
    let mut name = <[u8; NAME_LENGTH]>::try_from(data.get(..NAME_LENGTH)?).ok()?;
    name.reverse();
    let count = usize::from(u16_at(data, TEXT_AT)?);
    let text = units(data.get(TEXT_AT + 2..TEXT_AT + 2 + count * 2)?);
    let values = Values::parse(&String::from_utf16_lossy(&text));
    let button = || Button {
        state: STATES.read(values.number("Value") as u32).unwrap_or_default(),
        radio_group: values.text("RadioGroupName"),
        three_states: values.flag("TriState"),
        opaque: values.flag("BackStyle"),
    };
    let kind = match &name {
        b"+pbt" => FormKind::PushButton(button()),
        b"+cbt" => FormKind::CheckBox(button()),
        b"+rbt" => FormKind::RadioButton(button()),
        b"+cob" => FormKind::ComboBox {
            rows: values.number("ListBoxRows"),
            width: values.number("ListBoxWidth"),
            accepts_text: values.flag("EditEnable"),
        },
        b"+edt" => FormKind::Edit(Edit {
            multiple_lines: values.flag("MultiLine"),
            password: values.text("PasswordChar"),
            max_length: values.number("MaxLength").cast_unsigned(),
            scroll_bars: SCROLL_BARS.read(values.number("ScrollBars") as u32).unwrap_or_default(),
            inserts_tab: values.flag("TabKeyBehavior"),
            numbers_only: values.flag("Number"),
            read_only: values.flag("ReadOnly"),
            alignment: ALIGNMENTS.read(values.number("AlignText") as u32).unwrap_or_default(),
        }),
        _ => return None,
    };
    let color = |name: &str| {
        let [red, green, blue, _] = values.number(name).to_le_bytes();
        Color { red, green, blue }
    };
    let is_button = matches!(
        kind,
        FormKind::PushButton(_) | FormKind::CheckBox(_) | FormKind::RadioButton(_)
    );
    Some(Form {
        kind,
        name: values.text("Name"),
        group: values.text("GroupName"),
        command: values.text("Command"),
        text: values.text(if is_button { "Caption" } else { "Text" }),
        color: color("ForeColor"),
        background: color("BackColor"),
        char_shape: CharShapeId(values.number("CharShapeID").cast_unsigned()),
        follows_context: values.flag("FollowContext"),
        auto_size: values.flag("AutoSize"),
        word_wrap: values.flag("WordWrap"),
        tab_stop: values.flag("TabStop"),
        tab_order: values.number("TabOrder"),
        enabled: values.flag("Enabled"),
        editable: values.flag("Editable"),
        printable: values.flag("Printable"),
        draws_frame: values.flag("DrawFrame"),
        border: values.number("BorderType").cast_unsigned(),
    })
}

pub fn write(own: &Form) -> Vec<u8> {
    let name = match own.kind {
        FormKind::PushButton(_) => b"+pbt",
        FormKind::CheckBox(_) => b"+cbt",
        FormKind::RadioButton(_) => b"+rbt",
        FormKind::ComboBox { .. } => b"+cob",
        FormKind::Edit(_) => b"+edt",
    };
    let color = |own: Color| i32::from_le_bytes([own.red, own.green, own.blue, 0]);
    let mut out = String::new();
    put_set(&mut out, "CommonSet", |set| {
        put_text(set, "Name", &own.name);
        put_number(set, "ForeColor", color(own.color));
        put_number(set, "BackColor", color(own.background));
        put_text(set, "GroupName", &own.group);
        put_flag(set, "TabStop", own.tab_stop);
        put_number(set, "TabOrder", own.tab_order);
        put_flag(set, "Enabled", own.enabled);
        put_number(set, "BorderType", own.border.cast_signed());
        put_flag(set, "DrawFrame", own.draws_frame);
        put_text(set, "Command", &own.command);
        put_flag(set, "Editable", own.editable);
        put_flag(set, "Printable", own.printable);
    });
    put_set(&mut out, "CharShapeSet", |set| {
        put_number(set, "CharShapeID", own.char_shape.0.cast_signed());
        put_flag(set, "FollowContext", own.follows_context);
        put_flag(set, "AutoSize", own.auto_size);
        put_flag(set, "WordWrap", own.word_wrap);
    });
    let number = |code: u32| code.cast_signed();
    match &own.kind {
        // 명령 단추에는 글만 적혀 있다.
        FormKind::PushButton(button) if *button == Button::default() => {
            put_set(&mut out, "ButtonSet", |set| put_text(set, "Caption", &own.text));
        }
        FormKind::PushButton(button) | FormKind::CheckBox(button) | FormKind::RadioButton(button) => {
            put_set(&mut out, "ButtonSet", |set| {
                put_text(set, "Caption", &own.text);
                if matches!(own.kind, FormKind::RadioButton(_)) || !button.radio_group.is_empty() {
                    put_text(set, "RadioGroupName", &button.radio_group);
                }
                put_number(set, "Value", number(STATES.code(button.state)));
                put_flag(set, "TriState", button.three_states);
                put_number(set, "BackStyle", button.opaque.into());
            });
        }
        FormKind::ComboBox {
            rows,
            width,
            accepts_text,
        } => put_set(&mut out, "ComboBoxSet", |set| {
            put_number(set, "ListBoxRows", *rows);
            put_text(set, "Text", &own.text);
            put_number(set, "ListBoxWidth", *width);
            put_flag(set, "EditEnable", *accepts_text);
        }),
        FormKind::Edit(edit) => put_set(&mut out, "EditSet", |set| {
            put_text(set, "Text", &own.text);
            put_flag(set, "MultiLine", edit.multiple_lines);
            put_text(set, "PasswordChar", &edit.password);
            put_number(set, "MaxLength", edit.max_length.cast_signed());
            put_number(set, "ScrollBars", number(SCROLL_BARS.code(edit.scroll_bars)));
            put_number(set, "TabKeyBehavior", edit.inserts_tab.into());
            put_flag(set, "Number", edit.numbers_only);
            put_flag(set, "ReadOnly", edit.read_only);
            put_number(set, "AlignText", number(ALIGNMENTS.code(edit.alignment)));
        }),
    }
    let name: Vec<u8> = name.iter().rev().copied().collect();
    let count = out.encode_utf16().count() as u32;
    let mut data = [&name[..], &name[..]].concat();
    debug_assert_eq!(data.len(), COUNT_AT);
    data.extend(count.to_le_bytes());
    data.extend(string(&out));
    data
}

fn put_set(out: &mut String, name: &str, content: impl FnOnce(&mut String)) {
    let mut inside = String::new();
    content(&mut inside);
    let _ = write!(out, "{name}:set:{}:{inside} ", inside.encode_utf16().count());
}

fn put_text(out: &mut String, name: &str, text: &str) {
    let _ = write!(out, "{name}:wstring:{}:{text} ", text.encode_utf16().count());
}

fn put_number(out: &mut String, name: &str, value: i32) {
    let _ = write!(out, "{name}:int:{value} ");
}

fn put_flag(out: &mut String, name: &str, value: bool) {
    let _ = write!(out, "{name}:bool:{} ", u8::from(value));
}

/// 이름과 값. 묶음의 경계는 버린다. 이름이 묶음마다 다르다.
struct Values(Vec<(String, String)>);

impl Values {
    fn parse(text: &str) -> Values {
        let mut out = vec![];
        let mut rest = text.trim_start();
        while let Some((name, after)) = rest.split_once(':') {
            let Some((kind, after)) = after.split_once(':') else {
                break;
            };
            match kind {
                // 묶음의 길이만 건너뛰면 그 안의 값이 이어진다.
                "set" => {
                    let Some((_, after)) = after.split_once(':') else { break };
                    rest = after.trim_start();
                }
                "wstring" => {
                    let Some((count, after)) = after.split_once(':') else {
                        break;
                    };
                    let count = count.parse::<usize>().unwrap_or(0);
                    let mut units = 0;
                    let end = after.char_indices().find(|(_, own)| {
                        let is_past = units >= count;
                        units += own.len_utf16();
                        is_past
                    });
                    let (own, after) = after.split_at(end.map_or(after.len(), |(at, _)| at));
                    out.push((name.to_owned(), own.to_owned()));
                    rest = after.trim_start();
                }
                _ => {
                    let (own, after) = after.split_once(' ').unwrap_or((after, ""));
                    out.push((name.to_owned(), own.to_owned()));
                    rest = after.trim_start();
                }
            }
        }
        Values(out)
    }

    fn text(&self, name: &str) -> String {
        let own = self.0.iter().find(|(own, _)| own == name);
        own.map_or(String::new(), |(_, value)| value.clone())
    }

    fn number(&self, name: &str) -> i32 {
        self.text(name).parse().unwrap_or(0)
    }

    fn flag(&self, name: &str) -> bool {
        self.number(name) != 0
    }
}
