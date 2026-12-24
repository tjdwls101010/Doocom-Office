//! 수식

use crate::{
    frame,
    header::{color_or_black, color_text},
    shell::Shell,
    xml::{Attributes, Element},
};
use doocom_model::{frame::Frame, object::Equation};

pub fn read(element: &Element) -> Equation {
    let text = |name: &str| element.attribute(name).unwrap_or_default().to_owned();
    let script = element.child("script").map(Element::own_text).unwrap_or_default();
    Equation {
        script: script.replace("\r\n", "\n").replace('\r', "\n"),
        size: element.length("baseUnit"),
        color: color_or_black(element, "textColor"),
        baseline: element.number("baseLine"),
        whole_line: element.attribute("lineMode") == Some("LINE"),
        version: text("version"),
        font: text("font"),
    }
}

pub fn write(shell: &mut Shell, own: &Equation, frame: Option<&Frame>) {
    let mut attributes = frame::attributes(frame, shell.id, "EQUATION");
    attributes.extend([
        ("version", own.version.clone()),
        ("baseLine", own.baseline.to_string()),
        ("textColor", color_text(own.color)),
        ("baseUnit", own.size.0.to_string()),
        ("lineMode", if own.whole_line { "LINE" } else { "CHAR" }.into()),
        ("font", own.font.clone()),
    ]);
    shell.element_of("hp:equation", &attributes, |shell| {
        if let Some(frame) = frame {
            frame::write_place(shell, frame);
            frame::write_caption(shell, frame, 0);
        }
        // 한글은 앞뒤에 빈칸이 있는 글에만 이것을 적는다.
        let spaced = own.script.trim() != own.script;
        let space: Attributes<'_> = &[("xml:space", &"preserve")];
        shell.element("hp:script", if spaced { space } else { &[] }, |shell| {
            shell.writer.text(&own.script);
        });
    });
}
