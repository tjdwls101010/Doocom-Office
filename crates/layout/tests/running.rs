//! 저절로 매기는 번호와 쪽마다 되풀이하는 것. 기대값은 `docs/layout-rules.md`의 규칙으로 손으로 계산한 것이다. 본문은 (1000, 2000)에서 10000×10000이고 한 줄은 1000 + 간격 600이라 한 쪽에 여섯 줄이다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_geom::unit::HwpUnit;
use doocom_layout::{Mark, Page, Pages as Laid};
use doocom_model::{
    document::Section,
    frame::{Align, Area, Caption, Frame, Position, TextWrap},
    number::*,
    paragraph::{Control, ControlKind, Inline, List, ListRole, NoteKind, Paragraph, Setting},
    position::ParagraphPath,
    section_setup::{Binding, NoteNumbering},
    stored_layout::Line,
    style::*,
    table::{Cell, CellAlignment, Sides, Table, TableBreak},
};
use std::sync::Arc;

fn control(kind: ControlKind, setting: Setting, lists: Vec<List>) -> Control {
    Control {
        kind,
        pair: None,
        source: None,
        lists,
        table: None,
        frame: None,
        object: None,
        setting: Some(setting),
    }
}

fn list(role: ListRole, paragraph: Paragraph) -> List {
    List {
        role,
        paragraphs: vec![Arc::new(paragraph)],
    }
}

fn text(own: &str) -> Paragraph {
    let mut paragraph = Paragraph::new(ParaShapeId(0), StyleId(0), CharShapeId(0));
    paragraph.insert_text(0, own, None);
    paragraph
}

fn automatic(kind: NumberKind) -> Inline {
    let own = AutoNumber {
        kind,
        ..AutoNumber::default()
    };
    Inline::Control(Arc::new(control(ControlKind::Number, Setting::AutoNumber(own), vec![])))
}

fn running(edge: PageEdge, pages: Pages, vertical_alignment: CellAlignment, own: Paragraph) -> Control {
    let setting = Setting::HeaderFooter(HeaderFooter {
        edge,
        pages,
        vertical_alignment,
    });
    control(
        ControlKind::HeaderFooter,
        setting,
        vec![list(ListRole::HeaderFooter, own)],
    )
}

/// 문단마다 앞에 컨트롤을 둔 문서. 두 쪽마다 하나가 아니라 여섯 문단이 한 쪽이다.
fn document(count: usize, controls: Vec<(usize, Control)>) -> Sample {
    (0..count).fold(Sample::new(), |sample, index| {
        sample.paragraph_with("가", vec![], |paragraph| {
            for (_, own) in controls.iter().filter(|(at, _)| *at == index) {
                paragraph.insert_inline(0, Inline::Control(Arc::new(own.clone())), None);
            }
        })
    })
}

/// 쪽에 보이는 글자와 (x, 기준선). 본문의 '가'는 뺀다.
fn shown(page: &Page) -> Vec<(char, i32, i32)> {
    let glyph = |mark| match mark {
        Mark::Glyph(own) if own.character != '가' => Some((own.character, own.x.round() as i32, own.y.round() as i32)),
        _ => None,
    };
    page.scene().into_iter().filter_map(glyph).collect()
}

fn letters(pages: &Laid) -> Vec<String> {
    pages
        .iter()
        .map(|page| shown(page).iter().map(|own| own.0).collect())
        .collect()
}

fn setup(sample: &mut Sample, change: impl FnOnce(&mut doocom_model::document::Section)) {
    change(Arc::make_mut(&mut sample.document.sections[0]));
}

#[test]
fn 머리말은_놓인_쪽부터_같은_갈래의_앞엣것을_대신한다() {
    let header = |pages, own| running(PageEdge::Top, pages, CellAlignment::Top, text(own));
    let sample = document(
        24,
        vec![(6, header(Pages::Every, "나")), (12, header(Pages::Odd, "다"))],
    );
    // 1쪽에는 아직 없고, 2쪽부터 양쪽의 것이, 3쪽부터 홀수 쪽만 새것이 온다.
    assert_eq!(letters(&sample.layout()), ["", "나", "다", "나"]);
}

#[test]
fn 꼬리말은_정렬에_따라_영역의_아래나_위에_붙는다() {
    let at = |alignment| {
        let sample = document(
            1,
            vec![(0, running(PageEdge::Bottom, Pages::Every, alignment, text("나")))],
        );
        shown(sample.layout().iter().next().unwrap())
    };
    // 종이 14000, 아래 여백 1500, 꼬리말 500이라 영역은 12000에서 12500까지다. 기준선은 줄의 위에서 850 아래다.
    assert_eq!(at(CellAlignment::Top), [('나', 1000, 12_850)]);
    assert_eq!(at(CellAlignment::Bottom), [('나', 1000, 12_500 - 1000 + 850)]);
}

fn page_number(align: Align, edge: PageEdge) -> Control {
    let own = PageNumber {
        place: Some(PageNumberPlace { edge, align }),
        number_kind: 0,
        dash: Some('-'),
    };
    control(ControlKind::PageNumber, Setting::PageNumber(own), vec![])
}

#[test]
fn 쪽_번호는_본문에_맞춰_놓이고_줄표를_한_칸씩_띄운다() {
    let sample = document(1, vec![(0, page_number(Align::Center, PageEdge::Bottom))]);
    let own = shown(sample.layout().iter().next().unwrap());
    assert_eq!(own.iter().map(|own| own.0).collect::<String>(), "- 1 -");
    // 줄표가 300, 빈칸과 숫자가 500이라 "- 1 -"는 2100이고, 본문(1000에서 11000)의 가운데면 4950에서 시작한다. 아래 끝이 14000 - 1500이다.
    assert_eq!(own[0], ('-', 4950, 12_500 - 150));
    assert_eq!(own[2], ('1', 5750, 12_500 - 150));
}

#[test]
fn 바깥쪽_쪽_번호와_맞쪽_여백은_짝수_쪽에서_뒤집힌다() {
    let mut sample = document(7, vec![(0, page_number(Align::Outside, PageEdge::Bottom))]);
    setup(&mut sample, |section| {
        section.setup.binding = Binding::Facing;
        (section.page.left, section.page.right) = (HwpUnit(1500), HwpUnit(500));
    });
    let pages = sample.layout();
    let first = |page: usize| shown(pages.iter().nth(page).unwrap())[0].1;
    // 홀수 쪽은 본문 1500~11500의 오른쪽 끝에서 2100 앞, 짝수 쪽은 본문 500~10500의 왼쪽 끝이다.
    assert_eq!((first(0), first(1)), (9400, 500));
    let body = |page: usize| pages.iter().nth(page).unwrap().frames()[0].left;
    assert_eq!((body(0), body(1)), (HwpUnit(1500), HwpUnit(500)));
}

#[test]
fn 쪽_번호의_값은_새_번호와_감추기를_따른다() {
    let number = NewNumber {
        kind: NumberKind::Page,
        number: 7,
    };
    let hidden = Hidden {
        page_number: true,
        ..Hidden::default()
    };
    let mut sample = document(
        24,
        vec![
            (0, page_number(Align::Start, PageEdge::Bottom)),
            (6, control(ControlKind::PageNumber, Setting::Hidden(hidden), vec![])),
            (12, control(ControlKind::Number, Setting::NewNumber(number), vec![])),
        ],
    );
    // 감춘 쪽도 센다.
    assert_eq!(letters(&sample.layout()), ["- 1 -", "", "- 7 -", "- 8 -"]);
    setup(&mut sample, |section| {
        section.setup.start_numbers.page = Some(4);
        section.setup.starts_on = Pages::Odd;
    });
    assert_eq!(letters(&sample.layout())[0], "- 5 -", "홀수로 맞추느라 하나를 건너뛴다");
}

/// 칸마다 '가'가 든 열네 줄짜리 표. 열셋째 줄의 칸에 `held`가 든다. 한 줄이 1000이라 열 줄이 첫 쪽에, 네 줄이 둘째 쪽에 놓인다.
fn table(held: Control) -> Control {
    let paragraph = |row: usize| {
        let mut own = text("가");
        if row == 12 {
            own.insert_inline(0, Inline::Control(Arc::new(held.clone())), None);
        }
        own
    };
    let cell = |row: u16| Cell {
        row,
        row_span: 1,
        column_span: 1,
        width: HwpUnit(5000),
        ..Cell::default()
    };
    Control {
        kind: ControlKind::Table,
        pair: None,
        source: None,
        lists: (0..14).map(|row| list(ListRole::Cell, paragraph(row))).collect(),
        table: Some(Box::new(Table {
            rows: 14,
            columns: 1,
            cells: (0..14).map(cell).collect(),
            spacing: HwpUnit::ZERO,
            padding: Sides::default(),
            border_fill: None,
            zones: vec![],
            page_break: TableBreak::BetweenCells,
            repeat_header: false,
            fixed: false,
            label: None,
        })),
        frame: Some(Box::new(Frame {
            wrap: TextWrap::TopAndBottom,
            ..Frame::default()
        })),
        object: None,
        setting: None,
    }
}

#[test]
fn 표_칸에_든_머리말은_저장된_줄을_그대로_둔다() {
    let mut sample = Sample::new();
    let mut own = text("나");
    sample.stored_inside(&mut own, vec![stored_line()]);
    let held = running(PageEdge::Top, Pages::Every, CellAlignment::Top, own);
    let sample = sample.paragraph_with("가", vec![], |paragraph| {
        paragraph.insert_inline(0, Inline::Control(Arc::new(table(held))), None);
    });
    let pages = sample.layout();
    assert_eq!(letters(&pages), ["", "나"]);
    let settled = pages.settled().lines.iter();
    // 머리말은 칸 안에 있어 주소가 두 단 깊다.
    let own = settled.filter(|(path, _)| path.owner().is_some_and(|(at, _)| at.path.owner().is_some()));
    assert_eq!(
        own.map(|(_, lines)| lines[0].baseline).collect::<Vec<_>>(),
        [HwpUnit(777)]
    );
}

/// `hwpx_sample2`와 `issue6031/3249937`은 떠 있는 표에 머리말이 있고 그 뒤의 글자처럼 놓인 표에 빈 머리말이 있다. 한글의 PDF에는 앞의 머리말이 어느 쪽에도 없다.
#[test]
fn 떠_있는_표에_든_머리말도_문서의_차례로_대신한다() {
    let held = |own: &str| {
        let mut own = table(running(PageEdge::Top, Pages::Every, CellAlignment::Top, text(own)));
        // 머리말이 든 칸만 남긴다.
        let table = own.table.as_mut().unwrap();
        (table.rows, table.cells) = (1, vec![table.cells[0].clone()]);
        own.lists = vec![own.lists[12].clone()];
        own
    };
    let mut in_line = held("뒤");
    in_line.frame.as_mut().unwrap().as_character = true;
    let sample = Sample::new()
        .paragraph_with("가", vec![], |own| {
            own.insert_inline(0, Inline::Control(Arc::new(held("앞"))), None)
        })
        .paragraph_with("나", vec![], |own| {
            own.insert_inline(0, Inline::Control(Arc::new(in_line)), None)
        });
    let first = &letters(&sample.layout())[0];
    assert!(first.contains('뒤') && !first.contains('앞'), "{first}");
}

#[test]
fn 표_칸에_든_새_번호와_감추기는_그_칸이_놓인_쪽에_쓰인다() {
    let with = |setting: Setting| {
        let held = control(ControlKind::Number, setting, vec![]);
        let controls = vec![(0, page_number(Align::Start, PageEdge::Bottom)), (0, table(held))];
        letters(&document(1, controls).layout())
    };
    let number = NewNumber {
        kind: NumberKind::Page,
        number: 7,
    };
    assert_eq!(with(Setting::NewNumber(number)), ["- 1 -", "- 7 -"]);
    let hidden = Hidden {
        page_number: true,
        ..Hidden::default()
    };
    assert_eq!(with(Setting::Hidden(hidden)), ["- 1 -", ""]);
}

/// 바탕쪽마다 글자 하나가 든 구역 정의
fn masters(own: &[(MasterPage, &str)]) -> Control {
    let lists = own.iter().map(|(_, text_of)| list(ListRole::MasterPage, text(text_of)));
    control(
        ControlKind::SectionStart,
        Setting::MasterPages(own.iter().map(|own| own.0).collect()),
        lists.collect(),
    )
}

fn on(pages: MasterPages) -> MasterPage {
    MasterPage {
        pages,
        ..MasterPage::default()
    }
}

#[test]
fn 바탕쪽의_개체는_세로는_종이에_가로는_문단에_맞출_수_있다() {
    // 두 단의 가운데 긋는 선처럼, 너비 1000인 것을 문단의 가운데에 맞췄다. 본문은 1000에서 시작하고 너비는 10000이다.
    let frame = Frame {
        wrap: TextWrap::BehindText,
        horizontal: Position {
            area: Area::Paragraph,
            align: Align::Center,
            ..Position::default()
        },
        vertical: Position {
            area: Area::Paper,
            offset: HwpUnit(300),
            ..Position::default()
        },
        ..Frame::default()
    };
    let mut own = table(control(ControlKind::Shape, Setting::Hidden(Hidden::default()), vec![]));
    own.lists = vec![list(ListRole::Cell, text("표"))];
    own.frame = Some(Box::new(frame));
    let inside = own.table.as_mut().unwrap();
    (inside.rows, inside.cells) = (1, vec![inside.cells[0].clone()]);
    inside.cells[0].width = HwpUnit(1000);
    let mut held = text("");
    held.insert_inline(0, Inline::Control(Arc::new(own)), None);
    let master = control(
        ControlKind::SectionStart,
        Setting::MasterPages(vec![MasterPage::default()]),
        vec![list(ListRole::MasterPage, held)],
    );
    let pages = document(1, vec![(0, master)]).layout();
    // 글자의 기준선은 칸의 위에서 850 아래다.
    assert_eq!(shown(pages.iter().next().unwrap()), [('표', 5500, 1150)]);
}

#[test]
fn 바탕쪽은_좁게_정한_것이_이기고_겹치라고_하면_함께_놓인다() {
    let over = MasterPage {
        overlaps: true,
        ..on(MasterPages::Last)
    };
    // 적힌 차례와 상관없이 임의 쪽(2) > 짝수·홀수 > 양쪽이다. 마지막(넷째) 쪽의 것은 짝수 쪽의 것 위에 겹친다.
    let own = [
        (over, "끝"),
        (on(MasterPages::Every), "늘"),
        (on(MasterPages::At(2)), "둘"),
        (on(MasterPages::Even), "짝"),
    ];
    let pages = document(24, vec![(0, masters(&own))]).layout();
    assert_eq!(letters(&pages), ["늘", "둘", "늘", "짝끝"]);
    // 글은 종이가 아니라 본문 영역의 왼쪽 위 끝에서 시작한다.
    let first = shown(pages.iter().next().unwrap());
    assert_eq!(first, [('늘', 1000, 2850)]);
}

#[test]
fn 새_구역이_정하지_않은_갈래의_바탕쪽은_앞_구역의_것이_이어진다() {
    let first = masters(&[(on(MasterPages::Even), "짝"), (on(MasterPages::Odd), "홀")]);
    let mut sample = document(12, vec![(0, first)]);
    let second = document(12, vec![(0, masters(&[(on(MasterPages::Odd), "새")]))]);
    sample.document.sections.push(second.document.sections[0].clone());
    assert_eq!(letters(&sample.layout()), ["홀", "짝", "새", "짝"]);
}

#[test]
fn 앞_구역의_바탕쪽을_좁은_구역이_이어_써도_파일의_줄은_그대로다() {
    // 바탕쪽의 열 자는 첫 구역의 너비(10000)에서 한 줄이고, 이어 쓰는 둘째 구역의 너비(5000)에서는 두 줄이다. 파일에 적는 줄은 바탕쪽이 든 구역의 것 하나다.
    let mut sample = Sample::new();
    let mut held = text(&hangul(10));
    sample.stored_inside(&mut held, vec![stored_line()]);
    let mut own = masters(&[(on(MasterPages::Every), "")]);
    own.lists = vec![list(ListRole::MasterPage, held)];
    let mut sample = sample
        .paragraph_with("가", vec![stored_line()], |paragraph| {
            paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        })
        .paragraph("나");
    let mut second = Section::clone(&sample.document.sections[0]);
    second.paragraphs.remove(0);
    second.page.right = HwpUnit(6000);
    Arc::make_mut(&mut sample.document.sections[0]).paragraphs.truncate(1);
    sample.document.sections.push(Arc::new(second));
    let pages = sample.layout();
    assert_eq!(letters(&pages).len(), 2);
    let owner = doocom_model::position::Position {
        path: ParagraphPath::body(0, 0),
        offset: 0,
    };
    let lines = &pages.settled().lines[&ParagraphPath::inside(&owner, 0, 0)];
    assert_eq!(lines[..], [stored_line()]);
}

#[test]
fn 본문_앞에_놓는_바탕쪽은_본문을_그린_뒤에_그린다() {
    let front = MasterPage {
        in_front: true,
        ..on(MasterPages::Every)
    };
    let sample = document(1, vec![(0, masters(&[(front, "앞")]))]);
    let pages = sample.layout();
    let marks = pages.iter().next().unwrap().scene();
    let own = marks.iter().filter_map(|mark| match mark {
        Mark::Glyph(own) => Some(own.character),
        _ => None,
    });
    assert_eq!(own.collect::<String>(), "가앞");
}

#[test]
fn 머리말_안의_쪽_번호는_쪽마다_다르다() {
    let mut own = text("/");
    own.insert_inline(0, automatic(NumberKind::Page), None);
    own.insert_inline(2, automatic(NumberKind::TotalPages), None);
    let sample = document(
        13,
        vec![(0, running(PageEdge::Top, Pages::Every, CellAlignment::Top, own))],
    );
    assert_eq!(letters(&sample.layout()), ["1/3", "2/3", "3/3"]);
}

fn note(own: &str) -> Control {
    let mut inside = text(own);
    inside.insert_inline(0, automatic(NumberKind::Footnote), None);
    control(
        ControlKind::Note,
        Setting::Note(NoteKind::Footnote),
        vec![list(ListRole::Note, inside)],
    )
}

#[test]
fn 각주의_번호는_본문에서_작게_올려_쓰고_내용의_앞에도_온다() {
    let sample = Sample::new().paragraph_with("가", vec![], |paragraph| {
        paragraph.insert_inline(1, Inline::Control(Arc::new(note("나"))), None);
    });
    let mut sample = sample;
    setup(&mut sample, |section| section.setup.footnotes.format.suffix = Some(')'));
    let pages = sample.layout();
    let own: Vec<_> = pages.iter().next().unwrap().glyphs();
    let find = |character, nth: usize| own.iter().filter(|own| own.character == character).nth(nth).unwrap();
    let reference = find('1', 0);
    // 본문 글자(1000)의 0.75배이고, 위 끝(2000)이 같으므로 기준선은 2000 + 750 × 0.85다. '가' 바로 뒤에 온다.
    assert_eq!((reference.size, reference.x), (750.0, 2000.0));
    assert!((reference.y - 2637.5).abs() < 1.0, "{}", reference.y);
    assert_eq!(find(')', 0).size, 750.0);
    assert_eq!(find('1', 1).size, 1000.0, "내용 앞의 번호는 제 크기다");
}

#[test]
fn 쪽마다_새로_세는_각주는_쪽이_바뀌면_처음부터다() {
    let mut sample = document(7, vec![(0, note("나")), (1, note("나")), (6, note("나"))]);
    let numbers = |sample: &Sample| -> Vec<String> {
        let digits = |own: String| own.chars().filter(char::is_ascii_digit).collect();
        letters(&sample.layout()).into_iter().map(digits).collect()
    };
    let continuous = numbers(&sample).concat();
    assert_eq!(
        continuous.chars().filter(|own| *own == '3').count(),
        2,
        "본문과 내용에 하나씩"
    );
    setup(&mut sample, |section| {
        section.setup.footnotes.numbering = NoteNumbering::EachPage
    });
    let each = numbers(&sample);
    assert!(!each.concat().contains('3'), "{each:?}");
    assert!(each.last().unwrap().contains('1'));
}

/// 수준마다 `formats`의 꼴을 쓰는 번호 목록과, 수준마다의 문단 모양
fn numbered(formats: &[&str]) -> Sample {
    let shapes = (0..formats.len()).map(|level| ParaShape {
        heading: Heading::Number {
            numbering: NumberingId(1),
            level: level as u8,
        },
        ..para_shape()
    });
    let shapes = [para_shape()].into_iter().chain(shapes).collect();
    let mut sample = Sample::with_shapes(vec![char_shape()], shapes);
    let levels = formats.iter().enumerate().map(|(level, format)| NumberingLevel {
        head: ParaHead {
            number_kind: if level == 1 { 8 } else { 0 },
            text_offset: TextOffset::Percent(50),
            auto_indent: true,
            ..ParaHead::default()
        },
        format: (*format).into(),
        start: 1,
    });
    Arc::make_mut(&mut sample.document.styles).numberings.push(Numbering {
        start: 1,
        levels: levels.collect(),
    });
    sample
}

#[test]
fn 문단_번호는_위_수준이_나오면_아래_수준을_처음부터_센다() {
    let levels = [1, 2, 2, 1, 2, 3];
    let sample = levels
        .iter()
        .fold(numbered(&["^1.", "(^2)", "^1-^2-^3)"]), |sample, level| {
            sample.paragraph_with("가", vec![], |paragraph| paragraph.para_shape = ParaShapeId(*level))
        });
    // 둘째 수준은 가, 나, 다로 센다. 본문의 '가'를 빼고 보므로 번호의 '가'도 빠진다.
    let own = &letters(&sample.layout())[0];
    assert_eq!(own, "1.()(나)2.()2--1)");
}

#[test]
fn 개요와_문단_번호가_같은_목록을_쓰면_함께_센다() {
    let mut sample = numbered(&["^1."]);
    let outline = ParaShape {
        heading: Heading::Outline { level: 0 },
        ..para_shape()
    };
    Arc::make_mut(&mut sample.document.styles).para_shapes.push(outline);
    setup(&mut sample, |section| section.outline = Some(NumberingId(1)));
    let sample = [2, 1, 2].into_iter().fold(sample, |sample, shape| {
        sample.paragraph_with("가", vec![], |own| own.para_shape = ParaShapeId(shape))
    });
    assert_eq!(letters(&sample.layout())[0], "1.2.3.");
}

#[test]
fn 번호의_폭과_거리만큼_본문이_물러난다() {
    let sample = numbered(&["^1."]).paragraph_with(&hangul(12), vec![], |paragraph| {
        paragraph.para_shape = ParaShapeId(1);
    });
    let pages = sample.layout();
    let page = pages.iter().next().unwrap();
    let first = |line: usize| {
        let glyphs = page.glyphs();
        let top = page.top_of(&page.lines()[line]) + 850.0;
        glyphs
            .iter()
            .filter(|own| (own.y - top).abs() < 1.0 && !"1.".contains(own.character))
            .map(|own| own.x)
            .fold(f64::MAX, f64::min)
    };
    // "1."은 500 + 300, 본문과의 거리는 글자 크기의 50%다. 자동 내어쓰기라 둘째 줄도 같은 자리에서 시작한다.
    assert_eq!((first(0), first(1)), (2300.0, 2300.0));
    assert_eq!(page.lines()[1].line.start, 8, "남은 너비 8700에 여덟 글자가 들어간다");
}

#[test]
fn 번호가_바뀌어도_폭이_같으면_저장된_줄을_그대로_쓴다() {
    let sample = numbered(&["^1."])
        .paragraph_with("가", vec![stored_line()], |own| own.para_shape = ParaShapeId(1))
        .paragraph_with("나", vec![stored_line()], |own| own.para_shape = ParaShapeId(1));
    let mut shorter = sample.document.clone();
    Arc::make_mut(&mut shorter.sections[0]).paragraphs.remove(0);
    let pages = sample.layouter().layout(&shorter, None);
    let page = pages.iter().next().unwrap();
    // 한글이 저장한 줄은 기준선이 777이다(우리는 850).
    assert_eq!(page.lines()[0].line.baseline, HwpUnit(777));
    assert!(page.glyphs().iter().any(|own| own.character == '1'), "이제 첫째다");
}

#[test]
fn 번호가_글보다_크면_첫_줄이_번호의_높이를_따른다() {
    let mut sample = numbered(&["^1."]);
    let styles = Arc::make_mut(&mut sample.document.styles);
    styles.char_shapes.push(CharShape {
        size: HwpUnit(2000),
        ..char_shape()
    });
    let numbering = styles.numberings.iter_mut().next().unwrap();
    numbering.levels[0].head.char_shape = Some(CharShapeId(1));
    let sample = sample.paragraph_with(&hangul(12), vec![], |own| own.para_shape = ParaShapeId(1));
    let pages = sample.layout();
    let lines = pages.iter().next().unwrap().lines().to_vec();
    let lines: Vec<_> = lines.iter().map(|own| (own.line.top.0, own.line.height.0)).collect();
    // 줄 간격은 줄 높이의 160%라 둘째 줄은 3200에서 시작한다.
    assert_eq!(lines, [(0, 2000), (3200, 1000)]);
}

#[test]
fn 번호의_폭이_바뀌어_다시_나눈_줄도_저장할_것에_든다() {
    let sample = (0..9).fold(numbered(&["^1."]), |sample, at| {
        let line = Line {
            top: HwpUnit(at * 1000),
            spacing: HwpUnit(0),
            ..stored_line()
        };
        sample.paragraph_with("가", vec![line], |own| own.para_shape = ParaShapeId(1))
    });
    // 맨 앞에 문단이 하나 끼면 아홉째의 번호가 "9."에서 "10."이 된다.
    let mut longer = sample.document.clone();
    let section = Arc::make_mut(&mut longer.sections[0]);
    let mut own = Paragraph::clone(&section.paragraphs[0]);
    own.source = None;
    section.paragraphs.insert(0, Arc::new(own));
    let pages = sample.layouter().layout(&longer, None);
    let last = ParagraphPath::body(0, 9);
    let placed = pages.iter().flat_map(|page| page.lines().to_vec());
    let placed: Vec<Line> = placed.filter(|own| own.path == last).map(|own| own.line).collect();
    assert_eq!(pages.settled().lines[&last][..], placed[..]);
}

#[test]
fn 캡션의_번호는_캡션이_없는_개체까지_센_순번이다() {
    let picture = |kind: NumberKind, caption: Option<Paragraph>| Control {
        frame: Some(Box::new(Frame {
            wrap: TextWrap::TopAndBottom,
            numbering: Some(kind),
            caption: caption.is_some().then(Caption::default),
            ..Frame::default()
        })),
        setting: None,
        ..control(
            ControlKind::Shape,
            Setting::Hidden(Hidden::default()),
            caption.into_iter().map(|own| list(ListRole::Caption, own)).collect(),
        )
    };
    let numbered = || {
        let mut own = text("가");
        // 그림의 캡션에 표의 번호를 넣은 문서도 그림의 순번을 보인다.
        own.insert_inline(0, automatic(NumberKind::Table), None);
        Some(own)
    };
    let sample = document(
        1,
        vec![
            (0, picture(NumberKind::Figure, numbered())),
            (0, picture(NumberKind::Table, None)),
            (0, picture(NumberKind::Figure, None)),
        ],
    );
    // 컨트롤은 앞에 끼워 넣어 거꾸로 놓인다: 그림, 표, 캡션이 있는 그림. 그래서 둘째 그림이다.
    assert_eq!(letters(&sample.layout()), ["2"]);
}

/// `issue265_object_number_ownership/picture-start7.hwpx`는 문서의 그림 시작 번호가 7이고 구역의 것은 0이다. 한글의 PDF에서 캡션이 없는 첫 그림이 7이라, 다음 그림의 캡션부터 8, 9, 10, 11이다.
#[test]
fn 번호는_문서의_시작_번호부터_센다() {
    use doocom_model::document_setup::FirstNumbers;
    let numbered = |kind| {
        let mut own = Paragraph::new(ParaShapeId(0), StyleId(0), CharShapeId(0));
        own.insert_inline(0, automatic(kind), None);
        own
    };
    let picture = |lists| Control {
        kind: ControlKind::Shape,
        frame: Some(Box::new(Frame {
            numbering: Some(NumberKind::Figure),
            caption: Some(Caption {
                width: HwpUnit(2000),
                ..Caption::default()
            }),
            ..Frame::default()
        })),
        setting: None,
        ..control(ControlKind::Shape, Setting::HiddenComment, lists)
    };
    let captioned = picture(vec![list(ListRole::Caption, numbered(NumberKind::Figure))]);
    let mut sample = document(1, vec![(0, captioned), (0, picture(vec![]))]);
    sample.document.setup.first_numbers.figure = 7;
    assert_eq!(letters(&sample.layout()), ["8"]);
    setup(&mut sample, |section| section.setup.start_numbers.figure = Some(3));
    assert_eq!(letters(&sample.layout()), ["4"], "구역이 정한 번호가 앞선다");

    // 쪽 번호와 각주도 문서의 번호부터다. 명세 표 14의 뜻이고, 이 둘이 1이 아닌 문서는 보지 못했다.
    let header = running(
        PageEdge::Top,
        Pages::Every,
        CellAlignment::Top,
        numbered(NumberKind::Page),
    );
    let mut sample = document(7, vec![(0, header)]);
    sample.document.setup.first_numbers = FirstNumbers {
        page: 4,
        ..FirstNumbers::default()
    };
    assert_eq!(letters(&sample.layout()), ["4", "5"]);
}
