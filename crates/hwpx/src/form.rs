//! 양식 개체

use crate::{
    frame,
    header::{Names, bit, color_or_black, color_text, value},
    shell::{Pairs, Shell, named},
    xml::{Attributes, Element},
};
use doocom_model::{
    form::{Button, ButtonState, Edit, EditAlignment, Form, FormKind, ScrollBars},
    frame::Frame,
    style::CharShapeId,
};

const STATES: &Names<ButtonState> = &[
    ("UNCHECKED", ButtonState::Off),
    ("CHECKED", ButtonState::On),
    ("INDETERMINATE", ButtonState::Mixed),
];

const SCROLL_BARS: &Names<ScrollBars> = &[
    ("NONE", ScrollBars::None),
    ("VERTICAL", ScrollBars::Vertical),
    ("HORIZONTAL", ScrollBars::Horizontal),
    ("BOTH", ScrollBars::Both),
];

const ALIGNMENTS: &Names<EditAlignment> = &[
    ("LEFT", EditAlignment::Left),
    ("CENTER", EditAlignment::Center),
    ("RIGHT", EditAlignment::Right),
];

/// 문서에서 보지 못한 목록 상자와 스크롤 막대는 `None`이다.
pub fn read(element: &Element) -> Option<Form> {
    let text = |name: &str| element.attribute(name).unwrap_or_default().to_owned();
    let button = || Button {
        state: value(STATES, element, "value").unwrap_or_default(),
        radio_group: text("radioGroupName"),
        three_states: element.flag("triState"),
        opaque: element.attribute("backStyle") == Some("OPAQUE"),
    };
    let caption = || text("caption");
    let (kind, shown) = match element.name.as_str() {
        "btn" => (FormKind::PushButton(button()), caption()),
        "checkBtn" => (FormKind::CheckBox(button()), caption()),
        "radioBtn" => (FormKind::RadioButton(button()), caption()),
        "comboBox" => {
            let kind = FormKind::ComboBox {
                rows: element.number("listBoxRows"),
                width: element.number("listBoxWidth"),
                accepts_text: element.flag("editEnable"),
            };
            // 고른 것이 없으면 첫 항목에 보이는 글이 있다. 같은 문서의 HWP에는 이것이 `Text`다.
            let first = element.child("listItem").and_then(|own| own.attribute("value"));
            let chosen = text("selectedValue");
            let shown = if chosen.is_empty() {
                first.unwrap_or_default().to_owned()
            } else {
                chosen
            };
            (kind, shown)
        }
        "edit" => {
            let kind = FormKind::Edit(Edit {
                multiple_lines: element.flag("multiLine"),
                password: text("passwordChar"),
                max_length: element.number("maxLength"),
                scroll_bars: value(SCROLL_BARS, element, "scrollBars").unwrap_or_default(),
                inserts_tab: element.attribute("tabKeyBehavior") == Some("INSERT_TAB"),
                numbers_only: element.flag("numOnly"),
                read_only: element.flag("readOnly"),
                alignment: value(ALIGNMENTS, element, "alignText").unwrap_or_default(),
            });
            (kind, element.child("text").map(Element::own_text).unwrap_or_default())
        }
        _ => return None,
    };
    let letters = element.child("formCharPr");
    let letter = |name: &str| letters.is_some_and(|own| own.flag(name));
    Some(Form {
        kind,
        name: text("name"),
        group: text("groupName"),
        command: text("command"),
        text: shown,
        color: color_or_black(element, "foreColor"),
        background: color_or_black(element, "backColor"),
        char_shape: CharShapeId(letters.map_or(0, |own| own.number("charPrIDRef"))),
        follows_context: letter("followContext"),
        auto_size: letter("autoSz"),
        word_wrap: letter("wordWrap"),
        tab_stop: element.flag("tabStop"),
        tab_order: element.number("tabOrder"),
        enabled: element.flag("enabled"),
        editable: element.flag("editable"),
        printable: element.flag("printable"),
        draws_frame: element.flag("drawFrame"),
        border: element.number("borderTypeIDRef"),
    })
}

pub fn write(shell: &mut Shell, own: &Form, frame: Option<&Frame>) {
    let flag = |own: bool| bit(own).to_string();
    let button = |button: &Button| -> Pairs {
        let back = if button.opaque { "OPAQUE" } else { "TRANSPARENT" };
        vec![
            ("caption", own.text.clone()),
            ("value", named(STATES, &button.state, "UNCHECKED").into()),
            ("radioGroupName", button.radio_group.clone()),
            ("triState", flag(button.three_states)),
            ("backStyle", back.into()),
        ]
    };
    let (tag, mut attributes): (_, Pairs) = match &own.kind {
        FormKind::PushButton(kind) => ("hp:btn", button(kind)),
        FormKind::CheckBox(kind) => ("hp:checkBtn", button(kind)),
        FormKind::RadioButton(kind) => ("hp:radioBtn", button(kind)),
        FormKind::ComboBox {
            rows,
            width,
            accepts_text,
        } => {
            let attributes = vec![
                ("listBoxRows", rows.to_string()),
                ("listBoxWidth", width.to_string()),
                ("editEnable", flag(*accepts_text)),
                ("selectedValue", String::new()),
            ];
            ("hp:comboBox", attributes)
        }
        FormKind::Edit(edit) => {
            let tab = if edit.inserts_tab { "INSERT_TAB" } else { "NEXT_OBJECT" };
            let attributes = vec![
                ("multiLine", flag(edit.multiple_lines)),
                ("passwordChar", edit.password.clone()),
                ("maxLength", edit.max_length.to_string()),
                ("scrollBars", named(SCROLL_BARS, &edit.scroll_bars, "NONE").into()),
                ("tabKeyBehavior", tab.into()),
                ("numOnly", flag(edit.numbers_only)),
                ("readOnly", flag(edit.read_only)),
                ("alignText", named(ALIGNMENTS, &edit.alignment, "LEFT").into()),
            ];
            ("hp:edit", attributes)
        }
    };
    attributes.extend([
        ("name", own.name.clone()),
        ("foreColor", color_text(own.color)),
        ("backColor", color_text(own.background)),
        ("groupName", own.group.clone()),
        ("tabStop", flag(own.tab_stop)),
        ("editable", flag(own.editable)),
        ("tabOrder", own.tab_order.to_string()),
        ("enabled", flag(own.enabled)),
        ("borderTypeIDRef", own.border.to_string()),
        ("drawFrame", flag(own.draws_frame)),
        ("printable", flag(own.printable)),
        ("command", own.command.clone()),
    ]);
    shell.element_of(tag, &attributes, |shell| {
        let letters: Attributes<'_> = &[
            ("charPrIDRef", &own.char_shape.0),
            ("followContext", &bit(own.follows_context)),
            ("autoSz", &bit(own.auto_size)),
            ("wordWrap", &bit(own.word_wrap)),
        ];
        shell.leaf("hp:formCharPr", letters);
        match own.kind {
            FormKind::ComboBox { .. } => {
                shell.leaf("hp:listItem", &[("displayText", &""), ("value", &own.text)]);
            }
            FormKind::Edit(_) => shell.element("hp:text", &[], |shell| shell.writer.text(&own.text)),
            _ => {}
        }
        if let Some(frame) = frame {
            frame::write_place(shell, frame);
        }
    });
}
