//! 필드의 시작과 끝. 값은 두 형식이 함께 쓰는 명령 글에 있고, 한글은 거기서 푼 값을 이름 붙은 매개변수로 한 번 더 적는다.

use crate::{
    header::Names,
    shell::{Pairs, Shell},
    sub_list::TextFrame,
    xml::{Attributes, Element},
};
use doocom_model::{
    field::{Field, FieldKind, Link, LinkKind, Proofreading as Proof},
    information::Timestamp,
    paragraph::ListRole,
};

/// 갈래의 이름과, 한글이 `fieldid`에 적는 네 글자의 이름. HWP의 컨트롤 이름과 같다.
const KINDS: &Names<(FieldKind, &[u8; 4])> = &[
    ("CLICK_HERE", (FieldKind::ClickHere, b"%clk")),
    ("HYPERLINK", (FieldKind::Hyperlink, b"%hlk")),
    ("BOOKMARK", (FieldKind::Bookmark, b"%bmk")),
    ("FORMULA", (FieldKind::Formula, b"%fmu")),
    ("SUMMERY", (FieldKind::Summary, b"%smr")),
    ("USER_INFO", (FieldKind::UserInformation, b"%usr")),
    ("DATE", (FieldKind::Date, b"%dte")),
    ("DOC_DATE", (FieldKind::DocumentDate, b"%ddt")),
    ("PATH", (FieldKind::Path, b"%pat")),
    ("CROSSREF", (FieldKind::CrossReference, b"%xrf")),
    ("MAILMERGE", (FieldKind::MailMerge, b"%mmg")),
    ("MEMO", (FieldKind::Memo, b"%%me")),
    (
        "PROOFREADING_MARKS_CHANGE",
        (FieldKind::Proofreading(Proof::Change), b"%%mr"),
    ),
    (
        "PROOFREADING_MARKS_SIGN",
        (FieldKind::Proofreading(Proof::Sign), b"%sig"),
    ),
    (
        "PROOFREADING_MARKS_DELETE",
        (FieldKind::Proofreading(Proof::Delete), b"%%*d"),
    ),
    (
        "PROOFREADING_MARKS_ATTACH",
        (FieldKind::Proofreading(Proof::Attach), b"%%*a"),
    ),
    (
        "PROOFREADING_MARKS_CLIPPING",
        (FieldKind::Proofreading(Proof::Clipping), b"%%*C"),
    ),
    (
        "PROOFREADING_MARKS_SAWTOOTH",
        (FieldKind::Proofreading(Proof::Sawtooth), b"%%*S"),
    ),
    (
        "PROOFREADING_MARKS_THINKING",
        (FieldKind::Proofreading(Proof::Thinking), b"%%*T"),
    ),
    (
        "PROOFREADING_MARKS_PRAISE",
        (FieldKind::Proofreading(Proof::Praise), b"%%*P"),
    ),
    (
        "PROOFREADING_MARKS_LINE",
        (FieldKind::Proofreading(Proof::Line), b"%%*L"),
    ),
    (
        "PROOFREADING_MARKS_SIMPLECHANGE",
        (FieldKind::Proofreading(Proof::SimpleChange), b"%%*c"),
    ),
    (
        "PROOFREADING_MARKS_HYPERLINK",
        (FieldKind::Proofreading(Proof::Hyperlink), b"%%*h"),
    ),
    (
        "PROOFREADING_MARKS_LINEATTACH",
        (FieldKind::Proofreading(Proof::LineAttach), b"%%*A"),
    ),
    (
        "PROOFREADING_MARKS_LINELINK",
        (FieldKind::Proofreading(Proof::LineLink), b"%%*i"),
    ),
    (
        "PROOFREADING_MARKS_LINETRANSFER",
        (FieldKind::Proofreading(Proof::LineTransfer), b"%%*t"),
    ),
    (
        "PROOFREADING_MARKS_RIGHTMOVE",
        (FieldKind::Proofreading(Proof::RightMove), b"%%*r"),
    ),
    (
        "PROOFREADING_MARKS_LEFTMOVE",
        (FieldKind::Proofreading(Proof::LeftMove), b"%%*l"),
    ),
    (
        "PROOFREADING_MARKS_TRANSFER",
        (FieldKind::Proofreading(Proof::Transfer), b"%%*n"),
    ),
    (
        "PROOFREADING_MARKS_SPLIT",
        (FieldKind::Proofreading(Proof::Split), b"%spl"),
    ),
    (
        "PROOFREADING_MARKS_SIMPLEINSERT",
        (FieldKind::Proofreading(Proof::SimpleInsert), b"%%*e"),
    ),
    ("PRIVATE_INFO", (FieldKind::PrivateInformation, b"%cpr")),
    ("TABLEOFCONTENTS", (FieldKind::TableOfContents, b"%toc")),
    ("CITATION", (FieldKind::Citation, UNKNOWN)),
    ("BIBLIOGRAPHY", (FieldKind::Bibliography, UNKNOWN)),
    ("METADATA", (FieldKind::Metadata, UNKNOWN)),
];
const UNKNOWN: &[u8; 4] = b"%unk";
/// 한글은 메모를 단 때를 그 컴퓨터의 시각으로 적고 `Z`를 붙인다. `aift.hwpx`의 두 메모에서 명령 글의 시각(세계 표준시)보다 아홉 시간 뒤다.
///
/// 성진: 어느 시간대에서 만든 문서인지는 파일에 없어 한국 시각으로 본다. 정확한 때는 명령 글에 있다. 다른 시간대의 문서가 나오면 이 매개변수를 적지 않는다.
const KOREAN_TIME: i64 = 9 * 3_600;
/// 번호가 없는 필드의 `zorder`
const NO_NUMBER: i64 = -1;

pub fn read(element: &Element) -> Field {
    let own = element.attribute("type").unwrap_or_default();
    let kind = KINDS.iter().find(|(name, _)| *name == own);
    let parameters = element.child("parameters").into_iter().flat_map(Element::elements);
    let mut commands = parameters.filter(|own| own.attribute("name") == Some("Command"));
    Field {
        kind: kind.map_or(FieldKind::Unknown, |(_, (kind, _))| *kind),
        name: element.attribute("name").unwrap_or_default().to_owned(),
        command: commands.next().map(Element::own_text).unwrap_or_default(),
        form_editable: element.flag("editable"),
        modified: element.flag("dirty"),
        number: u32::try_from(element.number::<i64>("zorder")).unwrap_or(0),
    }
}

/// `fieldid`에 적는 수
pub fn id_of(kind: FieldKind) -> u32 {
    let own = KINDS.iter().find(|(_, (own, _))| *own == kind);
    u32::from_be_bytes(*own.map_or(UNKNOWN, |(_, (_, id))| id))
}

/// 매개변수 하나의 요소 이름, 이름, 값
type Parameter = (&'static str, &'static str, String);

fn text(name: &'static str, value: impl Into<String>) -> Parameter {
    ("hp:stringParam", name, value.into())
}

fn number(name: &'static str, value: u32) -> Parameter {
    ("hp:integerParam", name, value.to_string())
}

/// 명령 글에서 푼 값들. 한글이 적은 것을 본 갈래만 적는다. 옛 한글의 파일에는 명령 글만 있기도 해서 없어도 읽힌다.
fn parameters(own: &Field) -> Vec<Parameter> {
    let property = match own.kind {
        FieldKind::ClickHere => 9,
        FieldKind::Formula | FieldKind::UserInformation => 8,
        FieldKind::Bookmark => 2,
        _ => 0,
    };
    let mut out = vec![number("Prop", property)];
    if !own.command.is_empty() {
        out.push(text("Command", own.command.clone()));
    }
    if let Some(click) = own.as_click_here().filter(|_| own.command.starts_with("Clickhere:")) {
        let own = [("Direction", click.guide), ("HelpState", click.memo)];
        let own = own.into_iter().filter(|(_, value)| !value.is_empty());
        out.extend(own.map(|(name, value)| text(name, value)));
    }
    if let Some(Link {
        kind: LinkKind::Web,
        target,
    }) = own.as_link()
    {
        out.extend([
            text("Path", target),
            text("Category", "HWPHYPERLINK_TYPE_URL"),
            text("TargetType", "HWPHYPERLINK_TARGET_BOOKMARK"),
            text("DocOpenType", "HWPHYPERLINK_JUMP_CURRENTTAB"),
        ]);
    }
    if let Some((formula, rest)) = own.command.split_once("??").filter(|_| own.kind == FieldKind::Formula)
        && let Some((format, result)) = rest.split_once(";;")
    {
        out.extend([
            text("Formula", formula),
            text("ResultFormat", format),
            text("LastResult", result),
        ]);
    }
    if let Some(memo) = own.as_memo() {
        let shape = own.command.split('/').nth(1).unwrap_or_default();
        out.extend([
            text("ID", format!("memo{}", own.number)),
            number("Number", own.number),
            text("Author", memo.author),
            text("MemoShapeIDRef", shape),
        ]);
        out.extend(
            memo.created
                .map(|at| text("CreateDateTime", Timestamp(at.0 + KOREAN_TIME).to_string())),
        );
    }
    out
}

pub fn write(shell: &mut Shell, own: &Field) {
    let kind = KINDS.iter().find(|(_, (kind, _))| *kind == own.kind);
    let number = match own.number {
        0 => NO_NUMBER,
        number => number.into(),
    };
    let flag = |own: bool| u8::from(own).to_string();
    let attributes: Pairs = vec![
        ("id", shell.id.to_string()),
        ("type", kind.map_or("UNKNOWN", |(name, _)| name).into()),
        ("name", own.name.clone()),
        ("editable", flag(own.form_editable)),
        ("dirty", flag(own.modified)),
        ("zorder", number.to_string()),
        ("fieldid", id_of(own.kind).to_string()),
    ];
    let parameters = parameters(own);
    shell.element_of("hp:fieldBegin", &attributes, |shell| {
        let count = parameters.len();
        shell.element("hp:parameters", &[("cnt", &count), ("name", &"")], |shell| {
            for (tag, name, value) in &parameters {
                // 한글은 앞뒤나 가운데에 빈칸이 이어지는 글에만 이것을 적는다.
                let spaced = value.trim() != value || value.contains("  ");
                let mut attributes = vec![("name", name as &dyn std::fmt::Display)];
                if spaced {
                    attributes.push(("xml:space", &"preserve"));
                }
                shell.element(tag, &attributes, |shell| shell.writer.text(value));
            }
        });
        if let Some(list) = shell.list_of(ListRole::Memo, 0) {
            shell.list(TextFrame::default(), Some(list));
        }
    });
}

pub fn write_end(shell: &mut Shell, begin: u32, kind: FieldKind) {
    let attributes: Attributes<'_> = &[("beginIDRef", &begin), ("fieldid", &id_of(kind))];
    shell.leaf("hp:fieldEnd", attributes);
}
