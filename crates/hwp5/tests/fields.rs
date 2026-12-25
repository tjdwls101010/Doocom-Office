//! 필드, 책갈피, 메모, 변경 추적, 글자 겹침, 덧말, 찾아보기, 양식 개체, 개체의 하이퍼링크. 기대하는 바이트는 한글이 저장한 개발용 문서에서 떼어 온 것이다.

#![allow(clippy::unwrap_used)]

use doocom_geom::{color::Color, unit::HwpUnit};
use doocom_hwp5::{Opened, read, write};
use doocom_model::{
    document::{Document, PageSetup, Section},
    field::{ClickHere, Field, FieldKind, Link, LinkKind, Proofreading},
    form::{Button, ButtonState, Form, FormKind},
    frame::{Extent, Frame},
    information::Timestamp,
    mark::{ChangeKind, Overlap, Ruby, RubyAlign, RubyPlace, TrackedChange},
    number::Pages,
    object::{Object, Shape, ShapeKind},
    paragraph::{Control, ControlKind, Inline, List, ListRole, Paragraph, Setting},
    position::{ParagraphPath, Position},
    save::SaveReport,
    stored_layout::SettledLayout,
    style::{CharShapeId, StyleId},
};
use std::{
    io::{Cursor, Read},
    sync::Arc,
};

const RANGES: u32 = 70;
const CONTROL: u32 = 71;
const LIST: u32 = 72;
const DATA: u32 = 87;
const FORM: u32 = 91;
const MEMO: u32 = 93;
const CHANGE: u32 = 96;
const AUTHOR: u32 = 97;

fn hex(text: &str) -> Vec<u8> {
    let digits: Vec<u8> = text.bytes().filter(|own| !own.is_ascii_whitespace()).collect();
    let pairs = digits.chunks(2).map(|own| std::str::from_utf8(own).unwrap());
    pairs.map(|own| u8::from_str_radix(own, 16).unwrap()).collect()
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|own| own.to_le_bytes()).collect()
}

/// 태그와 수준과 내용
type Raw = (u32, u32, Vec<u8>);

fn records(file: &[u8], name: &str) -> Vec<Raw> {
    let mut file = cfb::CompoundFile::open(Cursor::new(file)).unwrap();
    let mut packed = vec![];
    file.open_stream(name).unwrap().read_to_end(&mut packed).unwrap();
    let mut bytes = vec![];
    flate2::read::DeflateDecoder::new(&packed[..])
        .read_to_end(&mut bytes)
        .unwrap();
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let (mut out, mut at) = (vec![], 0);
    while at < bytes.len() {
        let head = word(at);
        at += 4;
        let mut size = (head >> 20) as usize;
        if size == 0xFFF {
            size = word(at) as usize;
            at += 4;
        }
        out.push((head & 0x3FF, head >> 10 & 0x3FF, bytes[at..at + size].to_vec()));
        at += size;
    }
    out
}

fn body(file: &[u8]) -> Vec<Raw> {
    records(file, "/BodyText/Section0")
}

fn tagged(own: &[Raw], tag: u32) -> Vec<&[u8]> {
    let found = own.iter().filter(|(own, ..)| *own == tag);
    found.map(|(.., data)| &data[..]).collect()
}

/// 이름(거꾸로 적힌 네 글자)으로 찾은 컨트롤 머리의, 이름 뒤 내용
fn header<'a>(own: &'a [Raw], name: &[u8; 4]) -> &'a [u8] {
    let found = own
        .iter()
        .find(|(tag, _, data)| *tag == CONTROL && data.starts_with(name));
    &found.unwrap().2[4..]
}

fn text(own: &str) -> Paragraph {
    let mut out = Paragraph::new(Default::default(), Default::default(), CharShapeId(0));
    out.insert_text(0, own, None);
    out
}

fn put(paragraph: &mut Paragraph, at: usize, control: Control) {
    paragraph.insert_inline(at, Inline::Control(Arc::new(control)), None);
}

/// `range`를 두른다.
fn wrap(paragraph: &mut Paragraph, range: std::ops::Range<usize>, setting: Setting) {
    let [begin, end] = Control::new_pair(setting);
    put(paragraph, range.end, end);
    put(paragraph, range.start, begin);
}

fn document(paragraphs: Vec<Paragraph>) -> Document {
    let page = PageSetup {
        width: HwpUnit(59528),
        height: HwpUnit(84188),
        ..PageSetup::default()
    };
    Document {
        sections: vec![Arc::new(Section {
            page,
            outline: None,
            setup: Default::default(),
            paragraphs: paragraphs.into_iter().map(Arc::new).collect(),
            source: None,
        })],
        ..Document::default()
    }
}

/// 원본 없이 쓴 것과, 그것을 다시 읽은 것
fn written(document: &Document) -> (Vec<u8>, Opened) {
    let (file, report) = write(document, &SettledLayout::default(), None, None).unwrap();
    assert_eq!(report.lost, [""; 0]);
    let opened = read(&file).unwrap();
    (file, opened)
}

fn save(opened: &Opened, document: &Document) -> (Vec<u8>, SaveReport) {
    let (source, inventory) = (Some(&opened.source), Some(&opened.inventory));
    write(document, &SettledLayout::default(), source, inventory).unwrap()
}

/// 첫 문단의, 구역과 단의 정의를 뺀 컨트롤들
fn controls(document: &Document) -> Vec<Arc<Control>> {
    let own = document.sections[0].paragraphs[0].controls();
    let own = own.filter(|(_, own)| !matches!(own.kind, ControlKind::SectionStart | ControlKind::Columns));
    own.map(|(_, own)| own.clone()).collect()
}

fn settings(document: &Document) -> Vec<Setting> {
    controls(document)
        .iter()
        .filter_map(|own| own.setting.clone())
        .collect()
}

/// 첫 문단에 든 `kind`를 바꾼 문서
fn edited(opened: &Opened, kind: ControlKind, change: impl FnOnce(&mut Control)) -> Document {
    let mut document = opened.document.clone();
    let paragraph = Arc::make_mut(&mut Arc::make_mut(&mut document.sections[0]).paragraphs[0]);
    let at = paragraph.controls().find(|(_, own)| own.kind == kind).unwrap().0;
    change(paragraph.control_mut(at).unwrap());
    document
}

fn click_here() -> Field {
    let click = ClickHere {
        guide: "여기에 입력".into(),
        memo: String::new(),
    };
    Field::click_here("본문", &click, true)
}

/// `form-01.hwp`의 누름틀과 `2025 행정업무운영 편람(최종).hwp`의 이름이다.
#[test]
fn 누름틀을_한글과_같은_꼴로_적는다() {
    let mut own = text("여기에 입력");
    wrap(&mut own, 0..6, Setting::Field(click_here()));
    let (file, opened) = written(&document(vec![own]));
    assert_eq!(settings(&opened.document), [Setting::Field(click_here())]);
    let [begin, end] = &controls(&opened.document)[..] else {
        panic!()
    };
    assert_eq!((begin.kind, end.kind), (ControlKind::FieldBegin, ControlKind::FieldEnd));
    assert!(begin.pair.is_some() && begin.pair == end.pair);

    let own = body(&file);
    let field = header(&own, b"klc%");
    let command: Vec<u16> = click_here().command.encode_utf16().collect();
    let command: Vec<u8> = command.iter().flat_map(|own| own.to_le_bytes()).collect();
    // 속성, 기타 속성(누름틀은 9), 명령 글의 길이(66자)
    let head = [&hex("01000000 09 4200")[..], &command].concat();
    assert!(field.starts_with(&head), "{field:02x?}");
    // 고유 번호와, 메모가 아니면 0인 번호
    assert_eq!(field.len(), head.len() + 8);
    assert_eq!(tagged(&own, DATA), [hex("1b02 0100 0000 0040 0100 0200 f8bc38bb")]);
    // 끝 표시의 이름은 첫 글자 자리에 기타 속성이 들어 있다. 한글이 저장한 끝 표시 1,002개가 이 꼴이다.
    let units = tagged(&own, 67)[0];
    let end = hex("0400 6b6c 6309 0100 0000 0000 0000 0400");
    assert!(units.windows(16).any(|own| own == end), "{units:02x?}");
}

#[test]
fn 필드의_값을_바꾸면_그_컨트롤만_바뀐다() {
    let mut own = text("여기에 입력");
    wrap(&mut own, 0..6, Setting::Field(click_here()));
    let (file, opened) = written(&document(vec![own, text("다른 문단")]));
    let renamed = edited(&opened, ControlKind::FieldBegin, |own| {
        let Some(Setting::Field(own)) = &mut own.setting else {
            panic!()
        };
        (own.name, own.modified) = ("이름".into(), true);
    });
    let (saved, report) = save(&opened, &renamed);
    assert_eq!(report.lost, [""; 0]);
    let (before, after) = (body(&file), body(&saved));
    let changed: Vec<u32> = before
        .iter()
        .zip(&after)
        .filter(|(a, b)| a != b)
        .map(|(own, _)| own.0)
        .collect();
    assert_eq!((before.len(), changed), (after.len(), vec![CONTROL, DATA]));
    // 15번 비트가 내용을 고쳤다는 표시이고 고유 번호는 그대로다.
    let (old, new) = (header(&before, b"klc%"), header(&after, b"klc%"));
    assert_eq!((&new[..4], &new[4..]), (&hex("01800000")[..], &old[4..]));
    assert_eq!(settings(&read(&saved).unwrap().document), settings(&renamed));
}

/// `sample`의 하이퍼링크와 계산식과 상호 참조와 교정 부호. 교정 부호와 메모의 컨트롤 머리에는 `%unk`만 적힌다.
#[test]
fn 다른_필드도_갈래와_명령_글을_잃지_않는다() {
    let field = |kind, command: &str| Field {
        kind,
        command: command.into(),
        ..Field::default()
    };
    let link = Link {
        kind: LinkKind::Web,
        target: "http://www.korea.kr".into(),
    };
    let own = [
        Field::hyperlink(&link),
        field(FieldKind::Formula, "=SUM(?2:?5)??%g,;;4,319"),
        field(FieldKind::CrossReference, "?※ 대각선의 형태;6;1;1;0;"),
        Field {
            number: 1,
            ..field(FieldKind::Proofreading(Proofreading::Delete), "$RevisionDelete;")
        },
        field(FieldKind::UserInformation, "$Company"),
        Field {
            name: "보고 순서".into(),
            ..field(FieldKind::Bookmark, "")
        },
    ];
    let mut paragraph = text("가나다라마바");
    for (at, own) in own.iter().enumerate().rev() {
        wrap(&mut paragraph, at..at + 1, Setting::Field(own.clone()));
    }
    let (file, opened) = written(&document(vec![paragraph]));
    let own: Vec<Setting> = own.into_iter().map(Setting::Field).collect();
    assert_eq!(settings(&opened.document), own);
    let raw = body(&file);
    // 속성과 기타 속성
    assert_eq!(header(&raw, b"frx%")[..5], hex("02000000 00"));
    assert_eq!(header(&raw, b"umf%")[..5], hex("00000000 08"));
    assert_eq!(header(&raw, b"kmb%")[..5], hex("00000000 02"));
    let marked = header(&raw, b"knu%");
    assert!(marked.ends_with(&hex("01000000")), "{marked:02x?}");
    let name = b"d*%%";
    assert!(tagged(&raw, 67)[0].windows(4).any(|own| own == name));
}

/// 책갈피와 찾아보기와 홀짝 조정과 제목 차례 표시. `HWP5-nopassword-123456.hwp`의 "입력기"와 `143E433F503322BD33.hwp`의 "참조"다.
#[test]
fn 한_지점의_컨트롤들을_한글과_같은_꼴로_적는다() {
    let own = [
        (ControlKind::Bookmark, Setting::Bookmark("참조".into())),
        (
            ControlKind::Bookmark,
            Setting::IndexMark {
                first: "입력기".into(),
                second: String::new(),
            },
        ),
        (ControlKind::PageNumber, Setting::PageParity(Pages::Odd)),
        (ControlKind::Mark, Setting::TitleMark { listed: true }),
    ];
    let mut paragraph = text("글");
    for (kind, setting) in own.iter().rev() {
        put(&mut paragraph, 0, Control::of(*kind, Some(setting.clone())));
    }
    let (file, opened) = written(&document(vec![paragraph]));
    assert_eq!(settings(&opened.document), own.map(|(_, setting)| setting));
    let raw = body(&file);
    assert_eq!(header(&raw, b"mkob"), [0; 0]);
    assert_eq!(tagged(&raw, DATA), [hex("1b02 0100 0000 0040 0100 0200 38cc70c8")]);
    assert_eq!(header(&raw, b"mxdi"), hex("0300 85c725b830ae 0000 0000 0000"));
    assert_eq!(header(&raw, b"tcgp"), hex("02000000"));
    let title = hex("0800 7469 744d 0000 0000 0000 0000 0800");
    assert!(tagged(&raw, 67)[0].windows(16).any(|own| own == title));
}

/// 겹친 글자는 `156636617_240617 2024년 5월 월간 수출입 현황(확정치).hwp`의 것이다. 덧말의 차례는 명세(표 151)이고 `dutmal/hancom-mac-dutmal.hwp`와 맞는 것을 확인했다.
#[test]
fn 겹친_글자와_덧말을_적는다() {
    let overlap = Overlap {
        text: "\u{F02B1}".into(),
        size: -4,
        spread: false,
        shapes: vec![Some(CharShapeId(0x113))],
        ..Overlap::default()
    };
    let ruby = Ruby {
        text: "漢字".into(),
        above: "한자".into(),
        place: RubyPlace::Bottom,
        size: 50,
        option: 0,
        style: StyleId(3),
        align: RubyAlign::Center,
    };
    let mut paragraph = text("글");
    put(
        &mut paragraph,
        0,
        Control::of(ControlKind::Ruby, Some(Setting::Ruby(ruby.clone()))),
    );
    put(
        &mut paragraph,
        0,
        Control::of(ControlKind::Overlap, Some(Setting::Overlap(overlap.clone()))),
    );
    let (file, opened) = written(&document(vec![paragraph]));
    assert_eq!(
        settings(&opened.document),
        [Setting::Overlap(overlap), Setting::Ruby(ruby)]
    );
    let raw = body(&file);
    let empty = "ffffffff".repeat(9);
    assert_eq!(
        header(&raw, b"spct"),
        hex(&format!("0200 80dbb1de 00 fc 01 0a 13010000 {empty}"))
    );
    let ruby = [hex("0200 226f575b 0200 5cd590c7"), words(&[1, 50, 0, 3, 3])].concat();
    assert_eq!(header(&raw, b"tudt"), ruby);
}

/// 옛 판은 겹친 글자에 글만 적는다. `issue10187/pps_design_eval_guideline_comparison.hwp`의 141개가 그렇다.
#[test]
fn 글만_적힌_겹친_글자도_읽는다() {
    let own = Overlap {
        text: "①".into(),
        spread: false,
        ..Overlap::default()
    };
    let mut paragraph = text("글");
    put(
        &mut paragraph,
        0,
        Control::of(ControlKind::Overlap, Some(Setting::Overlap(own))),
    );
    let (_, opened) = written(&document(vec![paragraph]));
    let [Setting::Overlap(own)] = &settings(&opened.document)[..] else {
        panic!()
    };
    assert_eq!((own.text.as_str(), own.shapes.len()), ("①", 0));
}

fn memo(number: u32, body: &str) -> Control {
    let field = Field {
        kind: FieldKind::Memo,
        command: format!("MEMO/65535/{number}/1517431184/31247371/user/\\;;"),
        form_editable: true,
        modified: true,
        number,
        ..Field::default()
    };
    let [begin, _] = Control::new_pair(Setting::Field(field));
    Control {
        lists: vec![List {
            role: ListRole::Memo,
            paragraphs: vec![Arc::new(text(body))],
        }],
        ..begin
    }
}

fn with_memos(own: &[(u32, &str)]) -> Document {
    let mut paragraph = text(&"글".repeat(own.len()));
    for (at, (number, body)) in own.iter().enumerate().rev() {
        let begin = memo(*number, body);
        let end = Control {
            pair: begin.pair,
            ..Control::of(ControlKind::FieldEnd, None)
        };
        put(&mut paragraph, at + 1, end);
        put(&mut paragraph, at, begin);
    }
    document(vec![paragraph])
}

/// 문서 순서대로의 메모의 글
fn memos(document: &Document) -> Vec<String> {
    let own = document.every_paragraph();
    let own = own.flat_map(|(_, own)| own.controls().map(|(_, own)| own.clone()).collect::<Vec<_>>());
    let lists = own.flat_map(|own| own.lists.clone());
    let lists = lists.filter(|own| own.role == ListRole::Memo);
    lists
        .flat_map(|own| own.paragraphs)
        .map(|own| own.plain_text())
        .collect()
}

/// 메모의 글은 본문이 아니라 마지막 구역의 끝에 모여 있다.
#[test]
fn 메모의_글을_구역_끝에_적고_그_필드의_글로_읽는다() {
    let (file, opened) = written(&with_memos(&[(1, "첫 메모"), (2, "둘째 메모")]));
    assert_eq!(memos(&opened.document), ["첫 메모", "둘째 메모"]);
    let raw = body(&file);
    assert_eq!(tagged(&raw, MEMO), [words(&[1]), words(&[2])]);
    assert_eq!(
        tagged(&raw, LIST).last().unwrap(),
        &hex(&format!("0100{}", "00".repeat(14)))
    );
    // 고치지 않으면 파일이 같다.
    assert_eq!(save(&opened, &opened.document).0, file);
    let left: Vec<String> = opened.inventory.left_behind().collect();
    assert_eq!(left, [""; 0]);
}

#[test]
fn 메모를_고치고_지우면_구역_끝에도_그대로_된다() {
    let (_, opened) = written(&with_memos(&[(1, "첫 메모"), (2, "둘째 메모")]));
    let first = edited(&opened, ControlKind::FieldBegin, |own| {
        Arc::make_mut(&mut own.lists[0].paragraphs[0]).insert_text(0, "고친 ", None);
    });
    let (saved, report) = save(&opened, &first);
    assert_eq!(report.lost, [""; 0]);
    assert_eq!(memos(&read(&saved).unwrap().document), ["고친 첫 메모", "둘째 메모"]);

    let mut without = opened.document.clone();
    let own = Arc::make_mut(&mut Arc::make_mut(&mut without.sections[0]).paragraphs[0]);
    let fields = own.controls().filter(|(_, own)| own.pair.is_some());
    let places: Vec<usize> = fields.map(|(at, _)| at).take(2).collect();
    places.into_iter().rev().for_each(|at| own.remove(at..at + 1));
    let (saved, report) = save(&opened, &without);
    assert_eq!(report.lost, [""; 0]);
    assert_eq!(memos(&read(&saved).unwrap().document), ["둘째 메모"]);
    assert_eq!(tagged(&body(&saved), MEMO), [words(&[2])]);
}

/// 문단 끝까지 덮던 변경 뒤에 다른 문단을 이어 붙이면 그 끝은 글의 가운데가 된다. 뒤의 글까지 지운 글이 되면 안 된다.
#[test]
fn 이어_붙인_글은_앞의_변경_추적에_들지_않는다() {
    let deleted = TrackedChange {
        covers_break: true,
        ..TrackedChange::unrecorded(ChangeKind::Deleted)
    };
    let covered = |rest: &str| {
        let mut own = text("지움");
        wrap(&mut own, 0..2, Setting::Tracked(deleted.clone()));
        let end = own.len();
        own.insert_text(end, rest, None);
        let (file, _) = written(&document(vec![own]));
        let own = body(&file);
        let range = tagged(&own, RANGES)[0].to_vec();
        [0, 4].map(|at| u32::from_le_bytes(range[at..at + 4].try_into().unwrap()))
    };
    // 첫 문단에는 구역 정의와 단 설정이 여덟 칸씩 앞에 있다. 문단 끝 표시는 한 칸이다.
    assert_eq!(covered(""), [16, 16 + 3]);
    assert_eq!(covered("산 글"), [16, 16 + 2]);
}

/// 기록은 `issue7587/track_change_deleted_sections_no_scripts.hwp`의 꼴이고, 그 문서의 아이디 매핑에서 16번과 17번 칸이 기록과 만든 이의 수였다.
#[test]
fn 변경_추적의_기록과_만든_이를_적는다() {
    let at = "2019-09-11T13:35:00Z".parse::<Timestamp>().unwrap();
    let change = |kind, hidden| {
        Setting::Tracked(TrackedChange {
            kind,
            author: "User".into(),
            at: Some(at),
            hidden,
            covers_break: false,
        })
    };
    let own = [
        change(ChangeKind::Inserted, false),
        change(ChangeKind::Deleted, true),
        change(ChangeKind::CharShape(CharShapeId(0)), false),
        // 앞의 것과 같은 때 넣은 다른 곳은 같은 기록을 가리킨다.
        change(ChangeKind::Inserted, false),
        Setting::Highlight(Color {
            red: 255,
            green: 255,
            blue: 0,
        }),
        Setting::CharStyle(StyleId(30)),
    ];
    let mut paragraph = text("가나다라마바");
    for (at, own) in own.iter().enumerate().rev() {
        wrap(&mut paragraph, at..at + 1, own.clone());
    }
    let (file, opened) = written(&document(vec![paragraph]));
    assert_eq!(settings(&opened.document), own);
    let info = records(&file, "/DocInfo");
    let when = "e307 0900 0b00 0d00 2300 01000000";
    let expected = [
        format!("10000000 {when} 00000000 00000000"),
        format!("11000000 {when} 00000000 01000000"),
        format!("12000000 {when} 04000000 00000000 00000000"),
    ];
    assert_eq!(tagged(&info, CHANGE), expected.map(|own| hex(&own)));
    assert_eq!(
        tagged(&info, AUTHOR),
        [hex("04000000 5500730065007200 01000000 00000000")]
    );
    let counts = tagged(&info, 17)[0];
    assert_eq!(counts[64..72], words(&[3, 1]));
    // 한글이 적은 아홉 문서가 모두 만든 이, 기록, 금칙 글자(94) 차례다. 표들의 끝(30, 31) 뒤에 두면 한컴 뷰어가 손상된 파일이라고 한다.
    let mut order: Vec<u32> = info.iter().map(|own| own.0).filter(|tag| *tag > 26).collect();
    order.dedup();
    assert_eq!(order[..4], [AUTHOR, CHANGE, 94, 30]);
    let tags: Vec<u8> = tagged(&body(&file), RANGES)[0]
        .chunks(12)
        .flat_map(|own| &own[8..])
        .copied()
        .collect();
    let expected = [
        0x1000_0001,
        0x1100_0002,
        0x1200_0003,
        0x1000_0001,
        0x0200_FFFF,
        0x0100_001E,
    ];
    assert_eq!(tags, words(&expected));
}

fn check_box() -> Form {
    Form {
        kind: FormKind::CheckBox(Button {
            state: ButtonState::On,
            opaque: true,
            ..Button::default()
        }),
        name: "CheckBox".into(),
        group: String::new(),
        command: String::new(),
        text: "선택 상자".into(),
        color: Color::BLACK,
        background: Color {
            red: 255,
            green: 255,
            blue: 255,
        },
        char_shape: CharShapeId(0),
        follows_context: false,
        auto_size: false,
        word_wrap: false,
        tab_stop: true,
        tab_order: 2,
        enabled: true,
        editable: true,
        printable: true,
        draws_frame: true,
        border: 0,
    }
}

fn framed(object: Object, kind: ControlKind) -> Control {
    let length = |own| Extent::Length(HwpUnit(own));
    Control {
        frame: Some(Box::new(Frame {
            width: length(6519),
            height: length(1700),
            as_character: true,
            ..Frame::default()
        })),
        object: Some(Box::new(object)),
        ..Control::of(kind, None)
    }
}

/// `form-01.hwp`의 선택 상자
#[test]
fn 양식_개체의_글을_한글과_똑같이_적는다() {
    let mut paragraph = text("글");
    put(&mut paragraph, 0, framed(Object::Form(check_box()), ControlKind::Form));
    let (file, opened) = written(&document(vec![paragraph]));
    let [own] = &controls(&opened.document)[..] else {
        panic!()
    };
    assert_eq!(own.object.as_deref(), Some(&Object::Form(check_box())));
    let expected = "CommonSet:set:215:Name:wstring:8:CheckBox ForeColor:int:0 BackColor:int:16777215 GroupName:wstring:0: TabStop:bool:1 TabOrder:int:2 Enabled:bool:1 BorderType:int:0 DrawFrame:bool:1 Command:wstring:0: Editable:bool:1 Printable:bool:1  CharShapeSet:set:71:CharShapeID:int:0 FollowContext:bool:0 AutoSize:bool:0 WordWrap:bool:0  ButtonSet:set:68:Caption:wstring:5:선택 상자 Value:int:1 TriState:bool:0 BackStyle:int:1  ";
    let raw = body(&file);
    let own = tagged(&raw, FORM)[0];
    assert_eq!(own[..14], hex("7462632b 7462632b 9c010000 9c01"));
    let units: Vec<u16> = own[14..]
        .chunks(2)
        .map(|own| u16::from_le_bytes([own[0], own[1]]))
        .collect();
    assert_eq!(String::from_utf16(&units).unwrap(), expected);
}

/// 매개변수의 번호는 `156636617_240617 2024년 5월 월간 수출입 현황(확정치).hwp`의 것이다.
#[test]
fn 개체에_건_하이퍼링크를_적고_고친다() {
    let shape = Shape {
        kind: ShapeKind::Rectangle {
            corners: Default::default(),
            roundness: 0,
        },
        link: Some("http\\://www.korea.kr;1;0;0;".into()),
        ..Shape::default()
    };
    let mut paragraph = text("글");
    put(&mut paragraph, 0, framed(Object::Shape(shape), ControlKind::Shape));
    let (file, opened) = written(&document(vec![paragraph]));
    let link = |document: &Document| match controls(document)[0].object.as_deref() {
        Some(Object::Shape(own)) => own.link.clone(),
        _ => panic!(),
    };
    assert_eq!(link(&opened.document).as_deref(), Some("http\\://www.korea.kr;1;0;0;"));
    let raw = body(&file);
    let data = tagged(&raw, DATA);
    assert!(data[0].starts_with(&hex("1b02 0100 0000 6f02 0080 6f02 0100 0000 6502 0100 1b00 6800")));
    let set = |to: Option<&str>| {
        edited(&opened, ControlKind::Shape, |own| {
            let Some(Object::Shape(own)) = own.object.as_deref_mut() else {
                panic!()
            };
            own.link = to.map(str::to_owned);
        })
    };
    for to in [None, Some("?참조;0;0;0;")] {
        let (saved, report) = save(&opened, &set(to));
        assert_eq!(report.lost, [""; 0]);
        assert_eq!(link(&read(&saved).unwrap().document).as_deref(), to);
        assert_eq!(tagged(&body(&saved), DATA).len(), usize::from(to.is_some()));
    }
}

/// 메모의 글도 다른 글처럼 주소로 가리킨다.
#[test]
fn 메모의_글에는_필드의_목록으로_간다() {
    let (_, opened) = written(&with_memos(&[(1, "메모")]));
    let path = ParagraphPath::body(0, 0);
    let paragraph = opened.document.paragraph(&path).unwrap();
    let (offset, _) = paragraph
        .controls()
        .find(|(_, own)| own.kind == ControlKind::FieldBegin)
        .unwrap();
    let inside = ParagraphPath::inside(&Position { path, offset }, 0, 0);
    assert_eq!(opened.document.paragraph(&inside).unwrap().plain_text(), "메모");
}

/// 문단 머리의 22바이트째가 명세의 "변경추적 병합 문단여부"다. `issue9026`에서 hwpx의 `merged="1"`인 문단들과 같다.
#[test]
fn 앞_문단에_이어진_문단의_표시를_읽고_적는다() {
    const PARAGRAPH: u32 = 66;
    let mut below = text("나");
    below.merged = true;
    let (file, opened) = written(&document(vec![text("가"), below]));
    let marks = |file: &[u8]| -> Vec<u8> {
        let own = body(file);
        tagged(&own, PARAGRAPH).iter().map(|own| own[22]).collect()
    };
    assert_eq!(marks(&file), [0, 1]);
    let own = &opened.document.sections[0].paragraphs;
    assert_eq!((own[0].merged, own[1].merged), (false, true));
    let mut document = opened.document.clone();
    let own = &mut Arc::make_mut(&mut document.sections[0]).paragraphs;
    Arc::make_mut(&mut own[1]).merged = false;
    let (file, report) = save(&opened, &document);
    assert_eq!((marks(&file), report.lost), (vec![0, 0], vec![]));
}

/// 이 형식의 변경 기록에는 분까지만 있다.
#[test]
fn 변경_추적_시각의_초를_잃으면_한_번만_말한다() {
    let change = |at: &str| {
        Setting::Tracked(TrackedChange {
            at: Some(at.parse().unwrap()),
            ..TrackedChange::unrecorded(ChangeKind::Deleted)
        })
    };
    let lost = |times: &[&str]| {
        let mut own = text("가나다");
        for (at, time) in times.iter().enumerate().rev() {
            wrap(&mut own, at..at + 1, change(time));
        }
        let (_, report) = write(&document(vec![own]), &SettledLayout::default(), None, None).unwrap();
        report.lost
    };
    let own = lost(&["2026-09-01T04:42:35Z", "2026-09-01T04:43:01Z", "2026-09-01T04:44:00Z"]);
    assert_eq!(own.len(), 1, "{own:?}");
    assert!(own[0].contains("변경 추적") && own[0].contains('초'), "{own:?}");
    assert_eq!(lost(&["2026-09-01T04:42:00Z"]), [""; 0]);
}

#[test]
fn 너무_긴_글을_잘라도_글자를_반으로_자르지_않는다() {
    let name = format!("{}😀", "a".repeat(65_534));
    let mut own = text("글");
    put(
        &mut own,
        0,
        Control::of(ControlKind::Bookmark, Some(Setting::Bookmark(name))),
    );
    let field = Field {
        kind: FieldKind::UserInformation,
        command: "😀".repeat(32_768),
        ..Field::default()
    };
    wrap(&mut own, 1..2, Setting::Field(field));
    let mut document = document(vec![own]);
    let font = doocom_model::style::FontFace {
        name: format!("{}😀", "가".repeat(65_534)),
        ..Default::default()
    };
    let styles = Arc::make_mut(&mut document.styles);
    styles.fonts = doocom_model::style::PerScript(std::array::from_fn(|_| vec![font.clone()]));
    let (file, report) = write(&document, &SettledLayout::default(), None, None).unwrap();
    assert!(!report.lost.is_empty());
    let opened = read(&file).unwrap().document;
    let [Setting::Bookmark(name), Setting::Field(field)] = &settings(&opened)[..] else {
        panic!()
    };
    assert_eq!(*name, "a".repeat(65_534));
    assert_eq!(field.command, "😀".repeat(32_767));
    let fonts = &opened.styles.fonts[doocom_model::style::Script::Hangul];
    assert!(fonts.iter().any(|own| own.name == "가".repeat(65_534)));
}
