//! 표·그림·단·각주의 배치. 기대값은 `common`의 문서(본문 10000×10000, 줄 1000 + 간격 600)로 손으로 계산한 것이다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_geom::unit::HwpUnit;
use doocom_layout::{Layouter, Pages, Spot};
use doocom_model::{
    columns::{ColumnKind, ColumnWidths, Columns},
    document::{Document, PageSetup},
    frame::{Align, Area, Caption, CaptionSide, Extent, Frame, Position as Place, TextWrap},
    object::{Object, Shape, TextBox},
    paragraph::{Control, ControlKind, Inline, List, ListRole, NoteKind, Paragraph, Setting},
    position::{ParagraphPath, Position},
    stored_layout::{Line, StoredLayout},
    style::{CharShapeId, LineSpacing, ParaShape, ParaShapeId, StyleId, VerticalAlignment, Wrap},
    table::{Cell, CellAlignment, Sides, Table, TableBreak, TextDirection},
};
use std::sync::Arc;

fn text(text: &str) -> Arc<Paragraph> {
    let mut paragraph = Paragraph::new(ParaShapeId(0), StyleId(0), CharShapeId(0));
    paragraph.insert_text(0, text, None);
    Arc::new(paragraph)
}

fn list(role: ListRole, texts: &[&str]) -> List {
    List {
        role,
        paragraphs: texts.iter().map(|own| text(own)).collect(),
    }
}

fn control(kind: ControlKind) -> Control {
    Control {
        kind,
        pair: None,
        source: None,
        lists: vec![],
        table: None,
        frame: None,
        object: None,
        setting: None,
    }
}

fn frame(wrap: TextWrap) -> Frame {
    Frame {
        wrap,
        keep_in_page: true,
        horizontal: Place {
            area: Area::Column,
            ..Place::default()
        },
        ..Frame::default()
    }
}

/// 칸마다 문단들이 든 한 칸짜리 줄의 표. 너비 5000, 안 여백 없음
fn table(rows: &[&[&str]], page_break: TableBreak, repeat_header: bool) -> Control {
    let cell = |row: usize| Cell {
        row: row as u16,
        row_span: 1,
        column_span: 1,
        width: HwpUnit(5000),
        header: row == 0 && repeat_header,
        ..Cell::default()
    };
    Control {
        lists: rows.iter().map(|texts| list(ListRole::Cell, texts)).collect(),
        table: Some(Box::new(Table {
            rows: rows.len() as u16,
            columns: 1,
            cells: (0..rows.len()).map(cell).collect(),
            spacing: HwpUnit::ZERO,
            padding: Sides::default(),
            border_fill: None,
            zones: vec![],
            page_break,
            repeat_header,
            fixed: false,
            label: None,
        })),
        frame: Some(Box::new(frame(TextWrap::TopAndBottom))),
        ..control(ControlKind::Table)
    }
}

fn picture(width: i32, height: i32, wrap: TextWrap) -> Control {
    Control {
        frame: Some(Box::new(Frame {
            width: Extent::Length(HwpUnit(width)),
            height: Extent::Length(HwpUnit(height)),
            ..frame(wrap)
        })),
        ..control(ControlKind::Shape)
    }
}

fn holding(sample: Sample, words: &str, own: Control) -> Sample {
    sample.paragraph_with(words, vec![], |paragraph| {
        paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
    })
}

/// 쪽마다 본문 줄의 (문단, 시작 자리, 본문 위 끝에서 잰 자리)
fn body(pages: &Pages) -> Vec<Vec<(usize, usize, i32)>> {
    let of_page = |page: &Arc<doocom_layout::Page>| {
        let own = page.lines().iter().filter(|line| line.path.is_body());
        own.map(|line| (line.path.index(), line.line.start, page.top_of(line) as i32 - 2000))
            .collect()
    };
    pages.iter().map(of_page).collect()
}

/// 쪽마다 칸 안의 줄: (칸, 문단, 본문 위 끝에서 잰 자리)
fn inside(pages: &Pages) -> Vec<Vec<(usize, usize, i32)>> {
    let of_page = |page: &Arc<doocom_layout::Page>| {
        let own = page
            .lines()
            .iter()
            .filter_map(|line| Some((line.path.owner()?.1, line)));
        own.map(|(list, line)| (list, line.path.index(), page.top_of(line) as i32 - 2000))
            .collect()
    };
    pages.iter().map(of_page).collect()
}

#[test]
fn 글상자는_글이_넘치면_글과_여백을_담을_만큼_늘어난다() {
    // 글은 세 줄(1600 + 1600 + 1000)이고 위아래 여백은 100과 200이라 4500이 든다.
    let below = |height: i32, direction: TextDirection| {
        let margin = Sides {
            top: HwpUnit(100),
            bottom: HwpUnit(200),
            ..Sides::default()
        };
        let shape = Shape {
            text: Some(TextBox {
                list: Some(0),
                margin,
                width: HwpUnit(5000),
                vertical_alignment: CellAlignment::Top,
                direction,
                wrap: Wrap::Break,
            }),
            ..Shape::default()
        };
        let own = Control {
            lists: vec![list(ListRole::TextBox, &["가", "나", "다"])],
            object: Some(Box::new(Object::Shape(shape))),
            ..picture(5000, height, TextWrap::TopAndBottom)
        };
        let pages = holding(Sample::new(), "", own).paragraph("뒤").layout();
        body(&pages)[0].iter().find(|line| line.0 == 1).unwrap().2
    };
    assert_eq!(below(2000, TextDirection::Horizontal), 4500);
    assert_eq!(below(6000, TextDirection::Horizontal), 6000);
    // 세로로 쓴 글은 옆으로 나아가므로 높이를 바꾸지 않는다.
    assert_eq!(below(2000, TextDirection::Vertical), 2000);
}

#[test]
fn 자리를_차지하는_표는_뒤의_글을_그_높이만큼_민다() {
    // 두 줄짜리 칸(1600 + 1000)과 한 줄짜리 칸(1000)이라 표의 높이는 3600이다.
    let own = table(&[&["가", "나"], &["다"]], TableBreak::InsideCells, false);
    let pages = holding(Sample::new(), "", own).paragraph("뒤").layout();
    assert_eq!(inside(&pages), [[(0, 0, 0), (0, 1, 1600), (1, 0, 2600)]]);
    let after = body(&pages)[0].iter().find(|line| line.0 == 1).copied();
    assert_eq!(after, Some((1, 0, 3600)));
    let object = &pages.iter().next().unwrap().objects()[0];
    assert_eq!((object.area.height, object.area.width), (HwpUnit(3600), HwpUnit(5000)));
    assert_eq!(object.cells.len(), 2);
}

#[test]
fn 표는_칸_안의_줄_사이에서_쪽을_넘고_제목_줄을_되풀이한다() {
    // 제목 1000 + 한 칸에 여덟 문단(1600씩). 쪽에 남는 자리는 10000 - 101이라 첫 쪽에 5줄(1000 + 7400), 다음 쪽에 제목과 3줄이다.
    let long = ["1", "2", "3", "4", "5", "6", "7", "8"];
    let own = table(&[&["제목"], &long], TableBreak::InsideCells, true);
    let pages = holding(Sample::new(), "", own).layout();
    let lines = inside(&pages);
    assert_eq!(lines.len(), 2);
    let tops = |page: usize, cell: usize| -> Vec<(usize, i32)> {
        lines[page]
            .iter()
            .filter(|own| own.0 == cell)
            .map(|own| (own.1, own.2))
            .collect()
    };
    assert_eq!(tops(0, 1), [(0, 1000), (1, 2600), (2, 4200), (3, 5800), (4, 7400)]);
    assert_eq!(tops(1, 0), [(0, 0)]);
    assert_eq!(tops(1, 1), [(5, 1000), (6, 2600), (7, 4200)]);
}

#[test]
fn 저장된_줄이_제_표보다_위에_있으면_표는_앞_쪽에서_시작한다() {
    // 3200에서 시작한 표의 일곱 줄 가운데 넷이 첫 쪽에, 셋(4200)이 둘째 쪽에 놓이고 딸린 줄은 그 밑이다. 표가 통째로 넘어갔으면 줄은 10600에 있었을 것이다.
    let own = table(&[&["칸"; 7]], TableBreak::InsideCells, false);
    let stored = |top: i32| Line {
        top: HwpUnit(top),
        ..stored_line()
    };
    let sample = Sample::new()
        .stored_paragraph("가", &[(0, 0)])
        .stored_paragraph("나", &[(0, 1600)])
        .paragraph_with("다", vec![stored(4200)], |paragraph| {
            paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        });
    let pages = sample.layout();
    assert_eq!(body(&pages), [vec![(0, 0, 0), (1, 0, 1600)], vec![(2, 0, 4200)]]);
    let first: Vec<_> = (0..4).map(|line| (0, line, 3200 + 1600 * line as i32)).collect();
    let rest: Vec<_> = (0..3).map(|line| (0, line + 4, 1600 * line as i32)).collect();
    assert_eq!(inside(&pages), [first, rest]);
}

#[test]
fn 세_쪽에_걸친_표에_딸린_줄은_표가_끝나는_쪽에_놓인다() {
    // 열다섯 줄짜리 칸이라 여섯 줄씩 두 쪽을 채우고 셋이 남는다.
    let own = table(&[&["칸"; 15]], TableBreak::InsideCells, false);
    let sample = holding(Sample::new(), "가", own);
    assert_eq!(body(&sample.layout()), [vec![], vec![], vec![(0, 0, 4200)]]);
}

#[test]
fn 앞_문단의_표가_막은_곳에_적힌_빈_줄은_표가_끝난_쪽에_놓인다() {
    // 첫 문단의 표는 아홉 줄 가운데 여섯이 첫 쪽에, 셋(4200)이 둘째 쪽에 있다. 빈 문단이 적힌 4200은 첫 쪽에서는 표의 자리다.
    let own = table(&[&["칸"; 9]], TableBreak::InsideCells, false);
    let sample = Sample::new()
        .paragraph_with("", vec![stored_line()], |paragraph| {
            paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        })
        .stored_paragraph("", &[(0, 4200)])
        .stored_paragraph("뒤", &[(0, 5800)]);
    assert_eq!(
        body(&sample.layout()),
        [vec![(0, 0, 0)], vec![(1, 0, 4200), (2, 0, 5800)]]
    );
}

#[test]
fn 앞줄의_상자_안에_적힌_줄은_다음_쪽의_것이다() {
    // 9500짜리 표가 글자처럼 든 줄이 쪽을 채운다. 다음 문단의 자리 800은 그 줄의 안이라 새 쪽에서 잰 것이다(앞 간격 800).
    let mut own = table(&[&["칸"]], TableBreak::None, false);
    let frame = own.frame.as_mut().unwrap();
    frame.as_character = true;
    own.table.as_mut().unwrap().cells[0].height = HwpUnit(9500);
    let tall = Line {
        height: HwpUnit(9500),
        text_height: HwpUnit(9500),
        baseline: HwpUnit(8075),
        ..stored_line()
    };
    let sample = Sample::new()
        .paragraph_with("", vec![tall], |paragraph| {
            paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        })
        .stored_paragraph("뒤", &[(0, 800)]);
    assert_eq!(body(&sample.layout()), [vec![(0, 0, 0)], vec![(1, 0, 800)]]);
}

#[test]
fn 쪽보다_큰_줄도_제_표가_끝난_뒤의_쪽에_놓고_끝난다() {
    // 한 문단에 두 쪽에 걸친 표(일곱 줄)와, 쪽보다 큰 표(11000)가 글자처럼 든 줄이 함께 있다. 줄은 어느 쪽에도 다 들어가지 않지만 끝없이 넘기지는 않는다.
    let mut tall = table(&[&["칸"]], TableBreak::None, false);
    tall.table.as_mut().unwrap().cells[0].height = HwpUnit(11_000);
    tall.frame.as_mut().unwrap().as_character = true;
    let split = table(&[&["칸"; 7]], TableBreak::InsideCells, false);
    let sample = Sample::new().paragraph_with("가", vec![], |paragraph| {
        paragraph.insert_inline(0, Inline::Control(Arc::new(tall)), None);
        paragraph.insert_inline(0, Inline::Control(Arc::new(split)), None);
    });
    let pages = sample.layout();
    let objects: Vec<_> = pages.iter().map(|page| page.objects().len()).collect();
    assert_eq!(objects, [1, 1, 1]);
}

#[test]
fn 나뉜_표의_위_캡션은_첫_조각에만_자리를_차지한다() {
    let mut own = table(&[&["칸"; 9]], TableBreak::InsideCells, false);
    own.lists.push(list(ListRole::Caption, &["말"]));
    own.frame.as_mut().unwrap().caption = Some(Caption {
        side: CaptionSide::Top,
        width: HwpUnit(5000),
        gap: HwpUnit(200),
        ..Caption::default()
    });
    let pages = holding(Sample::new(), "", own).layout();
    let tops: Vec<_> = pages.iter().map(|page| page.objects()[0].area.top.0 - 2000).collect();
    // 첫 조각은 캡션 한 줄(1000)과 간격 200의 아래에서, 이어진 조각은 쪽의 맨 위에서 시작한다.
    assert_eq!(tops, [1200, 0]);
}

#[test]
fn 제_표가_놓이기_전의_자리에_적힌_줄은_그_자리에_남는다() {
    // 둘째 문단의 줄은 표가 시작하는 자리(1600)에 적혀 있다. 표가 다음 쪽으로 이어져도 줄은 첫 쪽에 있고, 셋째 문단(0)이 새 쪽의 맨 위다.
    let own = table(&[&["칸"; 7]], TableBreak::InsideCells, false);
    let line = Line {
        top: HwpUnit(1600),
        ..stored_line()
    };
    let sample = Sample::new()
        .stored_paragraph("가", &[(0, 0)])
        .paragraph_with("나", vec![line], |paragraph| {
            paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        })
        .paragraph_with("다", vec![stored_line()], |own| own.breaks.page = true);
    let first = vec![(0, 0, 0), (1, 0, 1600)];
    assert_eq!(body(&sample.layout()), [first, vec![], vec![(2, 0, 0)]]);
}

#[test]
fn 칸_안의_표도_그_안의_글_사이에서_나뉜다() {
    // 바깥 표의 한 칸에 한 칸짜리 표가 들어 있고 그 안에 아홉 줄이 있다. 여섯 줄이 첫 쪽에, 셋이 둘째 쪽에 놓인다.
    let inner = table(&[&["칸"; 9]], TableBreak::InsideCells, false);
    let mut outer = table(&[&[""]], TableBreak::InsideCells, false);
    let host = Arc::make_mut(&mut outer.lists[0].paragraphs[0]);
    host.insert_inline(0, Inline::Control(Arc::new(inner)), None);
    let pages = holding(Sample::new(), "", outer).layout();
    let deep = |page: &Arc<doocom_layout::Page>| {
        let lines = page.lines().iter().filter(|line| {
            let own = line.path.owner();
            own.is_some_and(|(at, _)| !at.path.is_body())
        });
        let own = lines.map(|line| (line.path.index(), page.top_of(line) as i32 - 2000));
        own.collect::<Vec<_>>()
    };
    let own: Vec<_> = pages.iter().map(deep).collect();
    let rows = |from: usize, count: usize| (0..count).map(|at| (from + at, at as i32 * 1600)).collect::<Vec<_>>();
    assert_eq!(own, [rows(0, 6), rows(6, 3)]);
}

#[test]
fn 줄이_제자리에_남은_긴_표는_그_줄에서_시작하고_다시_놓아도_같다() {
    // 열다섯 줄짜리 표가 세 쪽에 걸친다. 딸린 줄은 표를 놓기 전의 자리(1600)에 적혀 있고 뒤의 문단은 쪽 나누기로 새 쪽에서 시작한다.
    let own = table(&[&["칸"; 15]], TableBreak::InsideCells, false);
    let line = Line {
        top: HwpUnit(1600),
        ..stored_line()
    };
    let sample = Sample::new()
        .stored_paragraph("가", &[(0, 0)])
        .paragraph_with("나", vec![line], |paragraph| {
            paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        })
        .paragraph_with("다", vec![stored_line()], |own| own.breaks.page = true);
    let pages = sample.layout();
    let first = vec![(0, 0, 0), (1, 0, 1600)];
    // 8400에 다섯 줄, 둘째 쪽에 여섯, 셋째 쪽에 넷이고 뒤의 문단은 그다음 쪽이다.
    assert_eq!(body(&pages), [first, vec![], vec![], vec![(2, 0, 0)]]);
    // 줄이 밀리지 않아도 표는 위로 끌려 올라가지 않는다.
    assert_eq!(pages.iter().next().unwrap().objects()[0].area.top, HwpUnit(2000 + 1600));
    // 고치지 않았으므로 파일에 적을 줄도 적혀 있던 그대로다.
    let tops: Vec<_> = (0..3)
        .map(|index| pages.settled().lines[&at(index, 0).path][0].top.0)
        .collect();
    assert_eq!(tops, [0, 1600, 0]);
}

#[test]
fn 옆에_자리가_없는_어울림_표도_앞_쪽에서_시작해_나뉜다() {
    // 본문 너비를 다 쓰는 어울림 표다. 줄은 새 쪽에서 표의 나머지(4200) 밑에 적혀 있다.
    let mut own = table(&[&["칸"; 7]], TableBreak::InsideCells, false);
    own.table.as_mut().unwrap().cells[0].width = HwpUnit(10_000);
    own.frame.as_mut().unwrap().wrap = TextWrap::Square;
    let line = Line {
        top: HwpUnit(4200),
        ..stored_line()
    };
    let sample = Sample::new()
        .stored_paragraph("가", &[(0, 0)])
        .stored_paragraph("나", &[(0, 1600)])
        .paragraph_with("다", vec![line], |paragraph| {
            paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        });
    let pages = sample.layout();
    assert_eq!(body(&pages), [vec![(0, 0, 0), (1, 0, 1600)], vec![(2, 0, 4200)]]);
    assert_eq!(
        pages.iter().next().unwrap().objects().len(),
        1,
        "표는 첫 쪽에서 시작한다"
    );
}

#[test]
fn 문단이_통째로_넘어가면_시작했던_표도_한_번만_놓인다() {
    // 앞의 세 줄 밑(4800)에서 시작한 표의 첫 조각은 이 쪽에 들어가지만, 글자처럼 든 표(8000) 때문에 줄은 들어가지 않는다. 문단이 표를 데리고 새 쪽으로 간다.
    // 외톨이줄을 보호하는 문단은 표를 먼저 놓아 본 뒤에 넘길지를 정한다.
    let shape = ParaShape {
        widow_orphan: true,
        ..para_shape()
    };
    let sample = Sample::with_shapes(vec![char_shape()], vec![shape]);
    let three = (0..3).fold(sample, |sample, _| sample.paragraph("가"));
    let mut tall = table(&[&["칸"]], TableBreak::None, false);
    tall.table.as_mut().unwrap().cells[0].height = HwpUnit(8000);
    tall.frame.as_mut().unwrap().as_character = true;
    let split = table(&[&["칸"; 7]], TableBreak::InsideCells, false);
    let sample = three.paragraph_with("나", vec![], |paragraph| {
        paragraph.insert_inline(0, Inline::Control(Arc::new(tall)), None);
        paragraph.insert_inline(0, Inline::Control(Arc::new(split)), None);
    });
    // 두 표의 칸에 든 줄은 모두 여덟이다. 두 번 놓으면 늘어난다.
    assert_eq!(inside(&sample.layout()).concat().len(), 8);
}

#[test]
fn 이어진_표만_있는_쪽에서도_쪽_나누기를_따른다() {
    let own = table(&[&["가"; 9]], TableBreak::InsideCells, false);
    let sample = holding(Sample::new(), "", own).paragraph_with("나", vec![], |own| own.breaks.page = true);
    // 표의 뒷부분만 둘째 쪽에 있다. 뒤의 문단은 그 밑이 아니라 셋째 쪽의 맨 위에서 시작한다.
    assert_eq!(body(&sample.layout()), [vec![(0, 0, 0)], vec![], vec![(1, 0, 0)]]);
}

#[test]
fn 각주_위까지_찬_표의_밑에_적힌_빈_문단은_표의_나머지를_따라간다() {
    let note = Control {
        lists: vec![list(ListRole::Note, &["주석"])],
        setting: Some(Setting::Note(NoteKind::Footnote)),
        ..control(ControlKind::Note)
    };
    let line = |top| Line {
        top: HwpUnit(top),
        ..stored_line()
    };
    let put = |own: Control| {
        move |paragraph: &mut Paragraph| paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None)
    };
    // 각주가 있어 첫 쪽의 본문은 7583까지다. 표는 1600부터 네 줄이 들어가고 나머지 여섯 줄이 둘째 쪽의 9000까지 온다.
    let own = table(&[&["가"; 10]], TableBreak::InsideCells, false);
    let sample = Sample::new()
        .paragraph_with("글", vec![line(0)], put(note))
        .paragraph_with("", vec![line(1600)], put(own))
        .stored_paragraph("", &[(0, 9000)])
        .stored_paragraph("뒤", &[(0, 0)]);
    let rows = body(&sample.layout());
    assert_eq!(
        rows,
        [vec![(0, 0, 0), (1, 0, 1600)], vec![(2, 0, 9000)], vec![(3, 0, 0)]]
    );
}

#[test]
fn 줄보다_조금_밑에서_시작하는_표는_앞_쪽에서_이어진_것이_아니다() {
    let mut own = table(&[&["가", "나", "다"]], TableBreak::InsideCells, false);
    own.frame.as_mut().unwrap().vertical.offset = HwpUnit(1500);
    let three = (0..3).fold(Sample::new(), |sample, at| {
        sample.stored_paragraph("가", &[(0, at * 1600)])
    });
    // 줄은 1000에서 끝나고 표는 1500에서 시작한다. 한 줄이 더 들어갈 자리가 없을 뿐 줄이 표와 겹치지는 않는다.
    let sample = three.paragraph_with("나", vec![stored_line()], |paragraph| {
        paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
    });
    let rows = inside(&sample.layout());
    assert_eq!(rows, [vec![], vec![(0, 0, 1500), (0, 1, 3100), (0, 2, 4700)]]);
}

#[test]
fn 떠_있는_개체의_높이를_적은_줄은_믿지_않는다() {
    let own = picture(3000, 4000, TextWrap::InFrontOfText);
    let tall = Line {
        height: HwpUnit(4000),
        text_height: HwpUnit(4000),
        ..stored_line()
    };
    let sample = Sample::new().paragraph_with("가", vec![tall], |paragraph| {
        paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
    });
    // 글자는 1000이다. 한글은 떠 있는 개체를 줄의 높이에 넣지 않는다.
    assert_eq!(
        sample.layout().iter().next().unwrap().lines()[0].line.height,
        HwpUnit(1000)
    );
}

#[test]
fn 이어진_표만_있는_단에서는_단_나누기로_다시_넘기지_않는다() {
    // 열 줄짜리 칸이 첫 쪽에 여섯(9000 가까이), 둘째 쪽에 넷(3 × 1600 + 1000) 놓인다. 표의 나머지가 넘어온 단이 이미 새 단이다.
    let long = table(&[&["칸"; 10]], TableBreak::InsideCells, false);
    let pages = holding(Sample::new(), "", long)
        .paragraph_with("나", vec![], |own| own.breaks.column = true)
        .layout();
    assert_eq!(body(&pages), [vec![(0, 0, 0)], vec![(1, 0, 5800)]]);
}

#[test]
fn 나누지_않는_표는_통째로_다음_쪽으로_간다() {
    let rows: [&[&str]; 1] = [&["1", "2", "3", "4"]];
    let sample = (0..4).fold(Sample::new(), |sample, _| sample.paragraph("앞"));
    let pages = holding(sample, "", table(&rows, TableBreak::None, false)).layout();
    let lines = inside(&pages);
    assert!(lines[0].is_empty());
    assert_eq!(lines[1], [(0, 0, 0), (0, 1, 1600), (0, 2, 3200), (0, 3, 4800)]);
}

#[test]
fn 칸_안을_누르면_칸의_글에_커서가_선다() {
    let own = table(&[&["가나다"], &["라마바"]], TableBreak::InsideCells, false);
    let pages = holding(Sample::new(), "", own).layout();
    // 둘째 칸은 1000에서 시작하고, 본문은 종이에서 (1000, 2000)에 있다. 글자의 폭은 1000이다.
    let spot = pages.hit(0, 1000.0 + 1100.0, 2000.0 + 1500.0).unwrap();
    let owner = Position {
        path: ParagraphPath::body(0, 0),
        offset: 0,
    };
    let expected = Position {
        path: ParagraphPath::inside(&owner, 1, 0),
        offset: 1,
    };
    assert_eq!(spot.position, expected);
    let caret = pages
        .caret(&Spot {
            line_end: false,
            ..spot
        })
        .unwrap();
    assert_eq!((caret.x, caret.top), (2000.0, 3000.0));
}

#[test]
fn 어울리는_그림_옆에서는_남은_폭으로_줄을_나눈다() {
    // 그림이 왼쪽 4000과 위의 두 줄(3000)을 차지한다. 옆에는 여섯 자씩, 그 아래에는 열 자씩 들어간다.
    let pages = holding(Sample::new(), &hangul(30), picture(4000, 3000, TextWrap::Square)).layout();
    let page = pages.iter().next().unwrap();
    let lines: Vec<_> = page
        .lines()
        .iter()
        .map(|line| (line.line.start, line.line.left.0, line.line.top.0))
        .collect();
    assert_eq!(lines, [(0, 4000, 0), (7, 4000, 1600), (13, 0, 3200), (23, 0, 4800)]);
}

#[test]
fn 다단은_단을_차례로_채우고_다음_쪽으로_간다() {
    let columns = Columns {
        count: 2,
        widths: ColumnWidths::Equal { gap: HwpUnit(1000) },
        ..Columns::default()
    };
    let setting = Control {
        setting: Some(Setting::Columns(columns)),
        ..control(ControlKind::Columns)
    };
    // 한 단에 여섯 줄씩이라 열넷째 줄은 둘째 쪽 첫 단에 온다.
    let sample = holding(Sample::new(), "첫", setting);
    let pages = (1..14).fold(sample, |sample, _| sample.paragraph("글")).layout();
    let frames: Vec<Vec<i32>> = pages
        .iter()
        .map(|page| page.frames().iter().map(|frame| frame.left.0).collect())
        .collect();
    assert_eq!(frames, [vec![1000, 6500], vec![1000]]);
    let of = |page: usize, frame: usize| {
        let page = pages.iter().nth(page).unwrap();
        page.lines().iter().filter(|line| line.frame == frame).count()
    };
    assert_eq!((of(0, 0), of(0, 1), of(1, 0)), (6, 6, 2));
}

#[test]
fn 각주는_쪽의_아래에_놓이고_본문의_자리를_줄인다() {
    let note = Control {
        lists: vec![list(ListRole::Note, &["주석"])],
        setting: Some(Setting::Note(NoteKind::Footnote)),
        ..control(ControlKind::Note)
    };
    // 한글의 기본값(선 위 850, 아래 567)에 주석 한 줄 1000을 더한 2417이 빠져 본문은 7583까지다. 넷째 줄은 5800에서, 다섯째 줄은 7400에서 끝난다.
    let sample = holding(Sample::new(), "글", note);
    let pages = (1..6).fold(sample, |sample, _| sample.paragraph("글")).layout();
    let rows = body(&pages);
    assert_eq!((rows[0].len(), rows[1].len()), (5, 1));
    assert_eq!(inside(&pages)[0], [(0, 0, 9000)]);
}

#[test]
fn 글을_다_놓은_줄은_남은_높이를_다음_쪽으로_넘기지_않는다() {
    // 한 줄짜리 글이 든, 높이를 11000으로 적은 칸. 본문은 10000이다.
    let mut own = table(&[&["글"]], TableBreak::InsideCells, false);
    own.table.as_mut().unwrap().cells[0].height = HwpUnit(11_000);
    let pages = holding(Sample::new(), "", own).layout();
    assert_eq!(pages.iter().len(), 1);
    let page = pages.iter().next().unwrap();
    // 칸은 여유(101)만 남기고 쪽 끝까지 찬다.
    assert_eq!(page.objects()[0].area.height, HwpUnit(9899));
}

#[test]
fn 글을_다_놓은_줄의_나머지가_빈_줄보다_크면_다음_쪽에_빈_조각이_놓인다() {
    // 쪽 끝에 101을 비우므로 첫 조각은 9899다. 적힌 높이에서 남는 것이 1282면 버리고 그보다 크면 다음 쪽에 놓는다.
    let pages = |height: i32| {
        let mut own = table(&[&["칸"]], TableBreak::InsideCells, false);
        own.table.as_mut().unwrap().cells[0].height = HwpUnit(height);
        let pages = holding(Sample::new(), "", own).layout();
        let heights = pages
            .iter()
            .map(|page| page.objects().iter().map(|own| own.area.height.0).collect::<Vec<_>>());
        heights.collect::<Vec<_>>()
    };
    assert_eq!(pages(9899 + 1282), [[9899]]);
    assert_eq!(pages(9899 + 1303), [[9899], [1303]]);
}

#[test]
fn 글_앞의_그림도_쪽을_넘으면_다음_쪽으로_간다() {
    let sample = (0..4).fold(Sample::new(), |sample, _| sample.paragraph("앞"));
    let pages = holding(sample, "글", picture(3000, 5000, TextWrap::InFrontOfText))
        .paragraph("뒤")
        .layout();
    let objects: Vec<usize> = pages.iter().map(|page| page.objects().len()).collect();
    assert_eq!(objects, [0, 1]);
    // 글은 밀리지 않는다.
    assert_eq!(body(&pages)[0].len(), 6);
}

#[test]
fn 옆에_놓인_그림은_아래로_쌓이지_않는다() {
    let beside = |left| {
        let mut own = picture(3000, 4000, TextWrap::TopAndBottom);
        own.frame.as_mut().unwrap().horizontal.offset = HwpUnit(left);
        Inline::Control(Arc::new(own))
    };
    let tops = |second: i32| -> Vec<i32> {
        let sample = Sample::new().paragraph_with("", vec![], |paragraph| {
            paragraph.insert_inline(0, beside(0), None);
            paragraph.insert_inline(1, beside(second), None);
        });
        let pages = sample.layout();
        let page = pages.iter().next().unwrap();
        page.objects().iter().map(|object| object.area.top.0 - 2000).collect()
    };
    assert_eq!(tops(5000), [0, 0]);
    assert_eq!(tops(1000), [0, 4000]);
}

#[test]
fn 한_쪽보다_긴_묶음은_문단마다_쪽을_넘기지_않는다() {
    let mut keep = para_shape();
    keep.keep_with_next = true;
    // 열 문단이 모두 다음 문단과 묶여 있다. 한 쪽에는 여섯 줄이 들어간다.
    let sample = (0..10).fold(Sample::with_shapes(vec![char_shape()], vec![keep]), |sample, _| {
        sample.paragraph("글")
    });
    let rows: Vec<usize> = body(&sample.layout()).iter().map(Vec::len).collect();
    assert_eq!(rows, [6, 4]);
}

#[test]
fn 끝없이_묶인_문단도_놓는다() {
    let mut keep = para_shape();
    keep.keep_with_next = true;
    let sample = (0..20_000).fold(Sample::with_shapes(vec![char_shape()], vec![keep]), |sample, _| {
        sample.paragraph("글")
    });
    assert_eq!(sample.layout().iter().len(), 20_000_usize.div_ceil(6));
}

#[test]
fn 글자처럼_든_개체도_문단의_세로_정렬을_따른다() {
    // 큰 그림(3000)이 줄의 높이를 정하고 작은 그림(1000)이 정렬을 따른다: 85% 자리는 2550 - 850, 가운데는 1500 - 500이다.
    let tops = |vertical_alignment| {
        let shape = ParaShape {
            vertical_alignment,
            ..para_shape()
        };
        let sample = Sample::with_shapes(vec![char_shape()], vec![shape]).paragraph_with("", vec![], |paragraph| {
            for height in [1000, 3000] {
                let mut own = picture(1000, height, TextWrap::TopAndBottom);
                own.frame.as_mut().unwrap().as_character = true;
                paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
            }
        });
        let pages = sample.layout();
        let objects = pages.iter().next().unwrap().objects().to_vec();
        objects.iter().map(|own| own.area.top.0 - 2000).collect::<Vec<_>>()
    };
    assert_eq!(tops(VerticalAlignment::Baseline), [0, 1700]);
    assert_eq!(tops(VerticalAlignment::Center), [0, 1000]);
}

#[test]
fn 쪽보다_큰_글자처럼_취급한_표는_빈_쪽을_만들지_않는다() {
    let mut own = table(&[&["글"]], TableBreak::InsideCells, false);
    own.table.as_mut().unwrap().cells[0].height = HwpUnit(11_000);
    own.frame.as_mut().unwrap().as_character = true;
    let pages = holding(Sample::new(), "", own).layout();
    assert_eq!(pages.iter().len(), 1);
}

#[test]
fn 칸_안의_각주는_쪽의_아래에_본문_너비로_놓인다() {
    let note = Control {
        lists: vec![list(ListRole::Note, &["가나다라마바사아자"])],
        setting: Some(Setting::Note(NoteKind::Footnote)),
        ..control(ControlKind::Note)
    };
    let mut own = table(&[&["글"]], TableBreak::InsideCells, false);
    let paragraph = Arc::make_mut(&mut own.lists[0].paragraphs[0]);
    paragraph.insert_inline(1, Inline::Control(Arc::new(note)), None);
    // 칸은 너비가 5000이라 다섯 자, 본문은 10000이라 열 자가 들어간다. 아홉 자짜리 각주는 한 줄이다.
    let pages = holding(Sample::new(), "", own).layout();
    let page = pages.iter().next().unwrap();
    let nested = page
        .lines()
        .iter()
        .filter(|line| line.path.owner().is_some_and(|(at, _)| !at.path.is_body()));
    let nested: Vec<_> = nested
        .map(|line| (line.line.start, page.top_of(line) as i32 - 2000))
        .collect();
    assert_eq!(nested, [(0, 9000)]);
}

#[test]
fn 겹쳐_적힌_줄이_든_칸도_나뉜다() {
    // 줄 간격이 음수라 뒤의 줄이 앞줄과 같은 높이에서 시작하고 더 일찍 끝난다.
    let mut own = table(&[&[&"가".repeat(60)[..]]], TableBreak::InsideCells, false);
    own.table.as_mut().unwrap().cells[0].height = HwpUnit(20_000);
    let mut shape = para_shape();
    shape.line_spacing = LineSpacing::Fixed(HwpUnit(0));
    let sample = Sample::with_shapes(vec![char_shape()], vec![shape]);
    let pages = holding(sample, "", own).layout();
    let shown: usize = inside(&pages).iter().map(Vec::len).sum();
    assert_eq!(shown, 12);
}

#[test]
fn 이어진_표_밑으로_옮긴_줄의_다음_줄도_표_밑에_온다() {
    // 여덟 문단(1600씩)이 든 칸은 첫 쪽에 여섯, 다음 쪽에 둘(2600)이 놓인다. 뒤의 두 문단은 표가 없는 것처럼 0과 1600에 적혀 있다.
    let own = table(
        &[&["1", "2", "3", "4", "5", "6", "7", "8"]],
        TableBreak::InsideCells,
        false,
    );
    let sample = Sample::new()
        .paragraph_with("", vec![stored_line()], |paragraph| {
            paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        })
        .stored_paragraph("뒤", &[(0, 0)])
        .stored_paragraph("뒤", &[(0, 1600)]);
    let after: Vec<_> = body(&sample.layout())
        .concat()
        .into_iter()
        .filter(|own| own.0 > 0)
        .collect();
    assert_eq!(after, [(1, 0, 2600), (2, 0, 4200)]);
}

/// 쪽의 맨 위에서 `down`만큼 내려온 곳에 고정된 자리 차지 그림
fn pinned(down: i32, height: i32) -> Control {
    let mut own = picture(10_000, height, TextWrap::TopAndBottom);
    own.frame.as_mut().unwrap().vertical = Place {
        area: Area::Page,
        offset: HwpUnit(down),
        ..Place::default()
    };
    own
}

fn objects_a_page(pages: &Pages) -> Vec<usize> {
    pages.iter().map(|page| page.objects().len()).collect()
}

#[test]
fn 고정된_그림은_제_문단을_다음_쪽으로_밀어도_그_쪽에_남아_글을_민다() {
    // 쪽의 5000부터 끝까지 막는 그림이 여섯째 문단에 달려 있다. 그림이 없을 때 그 문단은 첫 쪽(8000)에 있으므로 그림은 첫 쪽의 것이다. 세 줄(4200까지)만 남고 나머지는 제 문단까지 다음 쪽으로 밀린다.
    let five = (0..5).fold(Sample::new(), |sample, _| sample.paragraph("가"));
    let pages = holding(five, "나", pinned(5000, 5000)).layout();
    let expected: [&[(usize, usize, i32)]; 2] = [
        &[(0, 0, 0), (1, 0, 1600), (2, 0, 3200)],
        &[(3, 0, 0), (4, 0, 1600), (5, 0, 3200)],
    ];
    assert_eq!(body(&pages), expected);
    assert_eq!(objects_a_page(&pages), [1, 0]);
}

#[test]
fn 저장된_줄이_고정된_그림의_밑에_닿아_있으면_그림은_그_쪽에_있다() {
    // 첫 쪽의 첫 줄이 4000에 적혀 있다. 거기까지 막는 것은 둘째 쪽에 적힌 다섯째 문단의 그림뿐이다. 고쳐도 그림은 첫 쪽에 남는다.
    let first = (0..4).fold(Sample::new(), |sample, line| {
        sample.stored_paragraph("가", &[(0, 4000 + 1600 * line)])
    });
    let sample = first
        .paragraph_with("나", vec![stored_line()], |paragraph| {
            paragraph.insert_inline(0, Inline::Control(Arc::new(pinned(0, 4000))), None);
        })
        .stored_paragraph("다", &[(0, 1600)]);
    let mut layouter = sample.layouter();
    let pages = layouter.layout(&sample.document, None);
    let tops = |pages: &Pages| body(pages).iter().map(|page| page[0].2).collect::<Vec<_>>();
    assert_eq!((tops(&pages), objects_a_page(&pages)), (vec![4000, 0], vec![1, 0]));
    let edited = edit(&sample.document, 5, |paragraph| {
        paragraph.insert_text(0, "라", None);
    });
    let pages = layouter.layout(&edited, None);
    assert_eq!((tops(&pages), objects_a_page(&pages)), (vec![4000, 0], vec![1, 0]));
}

#[test]
fn 칸_안의_그림은_다음_쪽으로_가도_그림이_달린_줄은_앞_쪽에_남는다() {
    // 세 줄 밑(4800)의 칸은 8000으로 적혀 있고, 빈 문단에 높이 6000인 그림이 달렸다. 줄은 들어가므로 칸은 여기서 시작해 쪽 끝까지(5099) 차고, 다음 쪽에서는 남은 2901보다 큰 그림의 높이만 쓴다.
    let mut own = table(&[&[""]], TableBreak::InsideCells, false);
    own.table.as_mut().unwrap().cells[0].height = HwpUnit(8000);
    let mut host = Paragraph::new(ParaShapeId(0), StyleId(0), CharShapeId(0));
    let drawing = picture(3000, 6000, TextWrap::TopAndBottom);
    host.insert_inline(0, Inline::Control(Arc::new(drawing)), None);
    own.lists[0].paragraphs = vec![Arc::new(host)];
    let three = (0..3).fold(Sample::new(), |sample, _| sample.paragraph("가"));
    let pages = holding(three, "", own).paragraph("나").layout();
    assert_eq!(
        body(&pages),
        [
            vec![(0, 0, 0), (1, 0, 1600), (2, 0, 3200), (3, 0, 4800)],
            vec![(4, 0, 6000)]
        ]
    );
}

#[test]
fn 칸_안에서_쪽이_바뀐_줄에_개체가_달려도_앞의_글이_남는다() {
    // 한글은 표가 쪽을 넘은 자리부터 칸 안의 줄을 다시 0에서 잰다. 그 줄에 글 앞의 그림이 달렸다.
    let mut sample = Sample::new();
    let mut own = table(&[&["가", "나", "다"]], TableBreak::InsideCells, false);
    let anchored = Arc::make_mut(&mut own.lists[0].paragraphs[2]);
    let drawing = picture(1000, 500, TextWrap::InFrontOfText);
    anchored.insert_inline(0, Inline::Control(Arc::new(drawing)), None);
    for (paragraph, top) in own.lists[0].paragraphs.iter_mut().zip([0, 1600, 0]) {
        let line = Line {
            top: HwpUnit(top),
            ..stored_line()
        };
        sample.stored_inside(Arc::make_mut(paragraph), vec![line]);
    }
    let pages = holding(sample, "", own).layout();
    assert_eq!(inside(&pages), [[(0, 0, 0), (0, 1, 1600), (0, 2, 3200)]]);
}

#[test]
fn 개체가_둘_달린_빈_문단의_줄은_겹치는_그림에_밀린다() {
    // 개체가 하나면 빈 문단의 줄은 그림과 겹쳐 제자리(1600)에 남는다. 글 앞의 그림이 하나 더 달리면 자리 차지 그림(3000) 밑으로 간다.
    let sample = |second: bool| {
        Sample::new().paragraph("가").paragraph_with("", vec![], |paragraph| {
            let own = picture(3000, 3000, TextWrap::TopAndBottom);
            paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
            if second {
                let front = picture(1000, 500, TextWrap::InFrontOfText);
                paragraph.insert_inline(1, Inline::Control(Arc::new(front)), None);
            }
        })
    };
    assert_eq!(body(&sample(false).layout()), [[(0, 0, 0), (1, 0, 1600)]]);
    assert_eq!(body(&sample(true).layout()), [[(0, 0, 0), (1, 0, 4600)]]);
}

#[test]
fn 여러_겹으로_든_표도_줄_사이에서_나뉜다() {
    // 안 여백이 100이라 가장 안쪽 표의 줄은 1200이다. 쪽 끝에 101을 비우고 바깥 두 겹의 위아래 여백 400을 두면 일곱 줄(8400)이 들어간다.
    let padded = |rows: &[&[&str]]| {
        let mut own = table(rows, TableBreak::InsideCells, false);
        let side = HwpUnit(100);
        own.table.as_mut().unwrap().padding = Sides {
            left: side,
            right: side,
            top: side,
            bottom: side,
        };
        own
    };
    let around = |inner: Control| {
        let mut own = padded(&[&[""]]);
        let mut host = Paragraph::new(ParaShapeId(0), StyleId(0), CharShapeId(0));
        host.insert_inline(0, Inline::Control(Arc::new(inner)), None);
        own.lists[0].paragraphs = vec![Arc::new(host)];
        own
    };
    let rows: [&[&str]; 12] = [&["칸"]; 12];
    let pages = holding(Sample::new(), "", around(around(padded(&rows)))).layout();
    let tops = |page: &Arc<doocom_layout::Page>| {
        let own = page.lines().iter().filter(|line| line.end > line.line.start);
        let own = own.filter(|line| line.paragraph.controls().next().is_none());
        own.map(|line| page.top_of(line) as i32 - 2000).collect::<Vec<_>>()
    };
    let expected = |count: i32| (0..count).map(|row| 300 + 1200 * row).collect::<Vec<_>>();
    assert_eq!(pages.iter().map(tops).collect::<Vec<_>>(), [expected(7), expected(5)]);
}

#[test]
fn 제_표_바로_밑에_적힌_빈_문단의_줄은_표를_끌어내리지_않는다() {
    // 빈 문단의 줄은 대개 표와 겹친 채 제자리(1600)에 남지만, 이 파일에는 표(2600) 밑의 4200에 적혀 있다. 표는 1600에 있다.
    let line = Line {
        top: HwpUnit(4200),
        ..stored_line()
    };
    let own = table(&[&["칸", "칸"]], TableBreak::InsideCells, false);
    let sample = Sample::new()
        .stored_paragraph("가", &[(0, 0)])
        .paragraph_with("", vec![line], |paragraph| {
            paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        });
    let pages = sample.layout();
    assert_eq!(body(&pages), [[(0, 0, 0), (1, 0, 4200)]]);
    assert_eq!(pages.iter().next().unwrap().objects()[0].area.top, HwpUnit(2000 + 1600));
}

#[test]
fn 자리_차지_표는_앞_문단의_표와_겹치지_않게_다음_쪽으로_간다() {
    // 첫 표는 달린 줄에서 5000 아래의 5000~10000을 막는다. 둘째 문단의 줄(1600)은 그 위에 남지만, 높이 4000인 둘째 표는 겹치므로 다음 쪽으로 간다.
    let mut low = table(&[&["칸"]], TableBreak::None, false);
    low.table.as_mut().unwrap().cells[0].height = HwpUnit(5000);
    low.frame.as_mut().unwrap().vertical.offset = HwpUnit(5000);
    let mut tall = table(&[&["칸"]], TableBreak::None, false);
    tall.table.as_mut().unwrap().cells[0].height = HwpUnit(4000);
    let pages = holding(holding(Sample::new(), "", low), "", tall).layout();
    let tops = pages.iter().map(|page| {
        page.objects()
            .iter()
            .map(|own| own.area.top.0 - 2000)
            .collect::<Vec<_>>()
    });
    assert_eq!(tops.collect::<Vec<_>>(), [[5000], [0]]);
}

#[test]
fn 넘긴_표는_앞_표의_나머지_밑에_통째로_들어갈_때만_거기_놓인다() {
    // 첫 표(열 줄)는 첫 쪽에 여섯 줄이 들어가고 나머지 넷(5800)이 둘째 쪽에 온다. 같은 문단의 둘째 표는 높이 4000이면 그 밑에 놓이고, 나누어야 하는 다섯 줄(7400)이면 셋째 쪽의 맨 위로 간다.
    let tops = |rows: &[&str]| {
        let first = table(&[&["칸"; 10]], TableBreak::InsideCells, false);
        let second = table(&[rows], TableBreak::InsideCells, false);
        let pages = Sample::new()
            .paragraph_with("", vec![], |paragraph| {
                paragraph.insert_inline(0, Inline::Control(Arc::new(first)), None);
                paragraph.insert_inline(1, Inline::Control(Arc::new(second)), None);
            })
            .layout();
        let of_page = |page: &Arc<doocom_layout::Page>| {
            let own = page
                .objects()
                .iter()
                .map(|own| (own.owner.offset, own.area.top.0 - 2000));
            own.collect::<Vec<_>>()
        };
        pages.iter().map(of_page).collect::<Vec<_>>()
    };
    assert_eq!(tops(&["칸"; 2]), [vec![(0, 0)], vec![(0, 0), (1, 5800)]]);
    assert_eq!(tops(&["칸"; 5]), [vec![(0, 0)], vec![(0, 0)], vec![(1, 0)]]);
}

#[test]
fn 글자처럼_든_표의_줄은_본문의_끝을_지나_적혀도_새_쪽에_놓인다() {
    // 쪽보다 큰 표(11000)가 글자처럼 든 줄이 셋이고, 둘째 줄은 앞줄에 이어 11600에, 셋째는 0에 적혀 있다. 한 쪽에 하나씩이다.
    let sample = [0, 11_600, 0].into_iter().fold(Sample::new(), |sample, top| {
        let mut own = table(&[&["칸"]], TableBreak::InsideCells, false);
        own.table.as_mut().unwrap().cells[0].height = HwpUnit(11_000);
        own.frame.as_mut().unwrap().as_character = true;
        let line = Line {
            top: HwpUnit(top),
            height: HwpUnit(11_000),
            text_height: HwpUnit(11_000),
            ..stored_line()
        };
        sample.paragraph_with("", vec![line], |paragraph| {
            paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        })
    });
    assert_eq!(body(&sample.layout()), [[(0, 0, 0)], [(1, 0, 0)], [(2, 0, 0)]]);
}

#[test]
fn 글상자의_글은_상자마다의_여백을_뺀_너비로_나뉜다() {
    // 너비가 2100인 상자에 두 글자다. 여백이 없으면 한 줄이고, 양옆이 100씩이면 1900이라 두 줄이다.
    let lines = |side: i32| {
        let margin = Sides {
            left: HwpUnit(side),
            right: HwpUnit(side),
            ..Sides::default()
        };
        let shape = Shape {
            text: Some(TextBox {
                list: Some(0),
                margin,
                width: HwpUnit(2100),
                vertical_alignment: CellAlignment::Top,
                direction: TextDirection::Horizontal,
                wrap: Wrap::Break,
            }),
            ..Shape::default()
        };
        let own = Control {
            lists: vec![list(ListRole::TextBox, &["가나"])],
            object: Some(Box::new(Object::Shape(shape))),
            ..picture(2100, 1000, TextWrap::TopAndBottom)
        };
        inside(&holding(Sample::new(), "", own).layout())[0].len()
    };
    assert_eq!((lines(0), lines(100)), (1, 2));
}

/// 첫 칸의 첫 문단에 각주를 단다.
fn with_note(mut own: Control, note: &str) -> Control {
    let note = Control {
        lists: vec![list(ListRole::Note, &[note])],
        setting: Some(Setting::Note(NoteKind::Footnote)),
        ..control(ControlKind::Note)
    };
    let first = Arc::make_mut(&mut own.lists[0].paragraphs[0]);
    first.insert_inline(0, Inline::Control(Arc::new(note)), None);
    own
}

#[test]
fn 나뉜_표의_각주는_자리가_있으면_모두_표가_시작한_쪽에_놓인다() {
    // 5000과 6000인 두 줄을 줄 사이에서만 나눈다. 첫 조각 밑의 5000에 각주 두 줄과 사이(283), 구분선의 여백(1417)이 들어간다. 둘째 각주는 다음 쪽의 칸에 달려 있다.
    let mut own = table(&[&["가"], &["나"]], TableBreak::BetweenCells, false);
    let rows = &mut own.table.as_mut().unwrap().cells;
    (rows[0].height, rows[1].height) = (HwpUnit(5000), HwpUnit(6000));
    let mut own = with_note(own, "주");
    own.lists.swap(0, 1);
    let mut own = with_note(own, "주");
    own.lists.swap(0, 1);
    let pages = holding(Sample::new(), "", own).layout();
    let notes = pages.iter().map(|page| {
        let own = page.lines().iter().filter(|line| !line.path.is_body());
        let deep = own.filter(|line| line.path.owner().is_some_and(|(at, _)| !at.path.is_body()));
        deep.map(|line| page.top_of(line) as i32 - 2000).collect::<Vec<_>>()
    });
    assert_eq!(notes.collect::<Vec<_>>(), [vec![7717, 9000], vec![]]);
}

#[test]
fn 표의_각주가_넘쳐도_표_위의_글은_그_쪽에_남는다() {
    // 문단의 두 줄은 표(3200) 위에 있다. 표가 쪽을 다 채워 각주는 다음 쪽으로 가지만 둘째 줄까지 데려가지 않는다.
    let mut own = with_note(table(&[&["칸"; 9]], TableBreak::InsideCells, false), "주");
    own.frame.as_mut().unwrap().vertical.offset = HwpUnit(3200);
    let pages = holding(Sample::new(), &hangul(12), own).layout();
    assert_eq!(body(&pages)[0], [(0, 0, 0), (0, 11, 1600)]);
}

/// 고친 문서를 저장하고 다시 연 배치: 본문의 줄과 쪽마다의 개체 수
#[allow(clippy::type_complexity)]
fn reopened(sample: &Sample, document: &Document, pages: &Pages) -> (Vec<Vec<(usize, usize, i32)>>, Vec<usize>) {
    let mut stored = StoredLayout {
        opened: document.clone(),
        ..sample.stored_layout()
    };
    for (path, lines) in &pages.settled().lines {
        if let Some(token) = document.paragraph(path).unwrap().source {
            stored.lines.insert(token, lines.clone());
        }
    }
    let pages = Layouter::new(stored, fonts()).layout(document, None);
    (body(&pages), objects_a_page(&pages))
}

#[test]
fn 고정된_그림에_밀린_배치는_다시_열어도_같다() {
    // 다섯 줄 가운데 셋째까지가 그림(5000) 위에 있고, 넷째부터와 그림이 달린 문단은 다음 쪽이다. 앞 쪽에 남은 자리는 그림이 거기 있어야만 설명된다.
    let four = (0..4).fold(Sample::new(), |sample, line| {
        sample.stored_paragraph("가", &[(0, 1600 * line)])
    });
    let line = Line {
        top: HwpUnit(0),
        ..stored_line()
    };
    let sample = four.paragraph_with("나", vec![line], |paragraph| {
        paragraph.insert_inline(0, Inline::Control(Arc::new(pinned(7000, 3000))), None);
    });
    let mut layouter = sample.layouter();
    assert_eq!(objects_a_page(&layouter.layout(&sample.document, None)), [1, 0]);
    let longer = edit(&sample.document, 0, |paragraph| {
        paragraph.insert_text(1, &hangul(10), None);
    });
    let pages = layouter.layout(&longer, None);
    assert_eq!(objects_a_page(&pages), [1, 0]);
    assert_eq!(reopened(&sample, &longer, &pages), (body(&pages), vec![1, 0]));
}

#[test]
fn 쪽_아래에_붙인_개체는_제_문단과_함께_다음_쪽으로_간다() {
    // 넷째 줄(4800)까지는 쪽 아래의 표(7000부터) 위에 있다. 한 줄 늘면 표가 달린 줄이 6400~8000이 되어 표와 겹친다. 표도 함께 간다.
    let mut own = picture(10_000, 3000, TextWrap::TopAndBottom);
    own.frame.as_mut().unwrap().vertical = Place {
        area: Area::Page,
        align: Align::End,
        ..Place::default()
    };
    let three = (0..3).fold(Sample::new(), |sample, line| {
        sample.stored_paragraph("가", &[(0, 1600 * line)])
    });
    let line = Line {
        top: HwpUnit(4800),
        ..stored_line()
    };
    let sample = three.paragraph_with("나", vec![line], |paragraph| {
        paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
    });
    let mut layouter = sample.layouter();
    assert_eq!(objects_a_page(&layouter.layout(&sample.document, None)), [1]);
    let longer = edit(&sample.document, 0, |paragraph| {
        paragraph.insert_text(1, &hangul(10), None);
    });
    let pages = layouter.layout(&longer, None);
    assert_eq!(objects_a_page(&pages), [0, 1]);
    assert_eq!(reopened(&sample, &longer, &pages), (body(&pages), vec![0, 1]));
}

#[test]
fn 쪽_끝에_남아_있던_빈_문단도_표가_이어지게_되면_표를_따라간다() {
    // 표(7600)가 9200에서 끝나고 빈 문단이 쪽 끝에 걸쳐 남아 있다. 한 줄 늘면 표가 다음 쪽으로 이어지므로 빈 문단도 나머지의 밑에 온다.
    let mut own = table(&[&["칸"; 5]], TableBreak::InsideCells, false);
    own.table.as_mut().unwrap().cells[0].height = HwpUnit(7600);
    let line = Line {
        top: HwpUnit(1600),
        ..stored_line()
    };
    let sample = Sample::new()
        .stored_paragraph("가", &[(0, 0)])
        .paragraph_with("", vec![line], |paragraph| {
            paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        })
        .stored_paragraph("", &[(0, 9200)])
        .stored_paragraph("나", &[(0, 0)]);
    let mut layouter = sample.layouter();
    let before = body(&layouter.layout(&sample.document, None));
    assert_eq!(before, [vec![(0, 0, 0), (1, 0, 1600), (2, 0, 9200)], vec![(3, 0, 0)]]);
    let longer = edit(&sample.document, 0, |paragraph| {
        paragraph.insert_text(1, &hangul(10), None);
    });
    let pages = layouter.layout(&longer, None);
    assert!(
        body(&pages)[1].iter().any(|line| line.0 == 2),
        "빈 문단이 표의 나머지를 따라간다"
    );
    assert_eq!(
        reopened(&sample, &longer, &pages),
        (body(&pages), objects_a_page(&pages))
    );
}

#[test]
fn 앞의_글이_늘어_문단이_넘어가면_고정된_그림도_따라간다() {
    // 여섯째 문단의 그림은 쪽의 맨 위(0~1000)만 막으므로 제 문단을 밀어내지 못한다. 앞의 글이 한 줄 늘어 문단이 둘째 쪽으로 가면 그림도 둘째 쪽의 것이다.
    let top = |line: i32| 1000 + 1600 * line;
    let four = (0..4).fold(Sample::new(), |sample, line| {
        sample.stored_paragraph("가", &[(0, top(line))])
    });
    let line = Line {
        top: HwpUnit(top(4)),
        ..stored_line()
    };
    let sample = four.paragraph_with("나", vec![line], |paragraph| {
        paragraph.insert_inline(0, Inline::Control(Arc::new(pinned(0, 1000))), None);
    });
    let mut layouter = sample.layouter();
    assert_eq!(objects_a_page(&layouter.layout(&sample.document, None)), [1]);
    let longer = edit(&sample.document, 0, |paragraph| {
        paragraph.insert_text(1, &hangul(29), None);
    });
    // 그림이 없는 첫 쪽에는 여섯 줄이 들어간다.
    let pages = layouter.layout(&longer, None);
    assert_eq!(objects_a_page(&pages), [0, 1]);
    assert_eq!(body(&pages)[1], [(4, 0, 1000)]);
}

/// 글의 `offset`번째 자리에 고정된 그림이 든 문단
fn holding_at(sample: Sample, words: &str, offset: usize, own: Control) -> Sample {
    sample.paragraph_with(words, vec![], |paragraph| {
        paragraph.insert_inline(offset, Inline::Control(Arc::new(own)), None);
    })
}

#[test]
fn 문단의_가운데에_달린_고정된_그림도_제_줄이_넘어간_뒤에_그_쪽에_남는다() {
    // 그림이 없으면 둘째 문단의 셋째 줄이 첫 쪽의 마지막 줄(8000)이므로, 거기 달린 그림은 첫 쪽의 것이다. 그림이 맨 위의 3000을 막아 첫 쪽에는 네 줄만 남고, 문단은 첫 쪽에서 시작한 채 그림이 달린 줄만 넘어간다.
    let sample = holding_at(Sample::new().paragraph(&hangul(30)), &hangul(50), 25, pinned(0, 3000));
    let pages = sample.layout();
    let expected: [&[(usize, usize, i32)]; 2] = [
        &[(0, 0, 3000), (0, 10, 4600), (0, 20, 6200), (1, 0, 7800)],
        // 그림의 글자는 폭이 없어 셋째 줄에 열한 자리가 있다.
        &[(1, 10, 0), (1, 20, 1600), (1, 31, 3200), (1, 41, 4800)],
    ];
    assert_eq!(body(&pages), expected);
    assert_eq!(objects_a_page(&pages), [1, 0]);
    assert_eq!(reopened(&sample, &sample.document, &pages), (body(&pages), vec![1, 0]));
}

#[test]
fn 고정된_그림은_어느_줄에_달려도_제_쪽에_한_번_놓이고_글을_덮지_않는다() {
    // 한 쪽에 여섯 줄이 들어간다. 그림이 없을 때 달린 줄이 놓이는 쪽이 그림의 쪽이다.
    for line in 0..9 {
        for (down, height) in [(0, 1000), (0, 5000), (0, 9000), (3000, 3000), (6000, 4000)] {
            let sample = holding_at(Sample::new(), &hangul(90), line * 10 + 5, pinned(down, height));
            let pages = sample.layout();
            let case = format!("{line}번째 줄, 위치 {down}, 높이 {height}: {:?}", body(&pages));
            let mut objects = vec![0; pages.iter().len()];
            objects[line / 6] = 1;
            assert_eq!(objects_a_page(&pages), objects, "{case}");
            let covered = |own: &&(usize, usize, i32)| own.2 < down + height && own.2 + 1000 > down;
            assert_eq!(body(&pages)[line / 6].iter().find(covered), None, "{case}");
            assert_eq!(body(&pages).concat().len(), 9, "{case}");
            assert_eq!(
                reopened(&sample, &sample.document, &pages),
                (body(&pages), objects),
                "{case}"
            );
        }
    }
}

#[test]
fn 수식은_빈칸을_줄여서_끼워_넣지_않는다() {
    // 4000 + 500 + 3000 + 500 뒤에 폭 2100이 오면 10100이라 100이 넘친다. 빈칸을 절반까지 줄이면 들어간다. 한글은 그림은 넣고 수식은 다음 줄로 보낸다.
    let starts = |kind: ControlKind, width: i32| {
        let shape = ParaShape {
            condense: 50,
            ..para_shape()
        };
        let mut own = Control {
            kind,
            ..picture(width, 1000, TextWrap::TopAndBottom)
        };
        own.frame.as_mut().unwrap().as_character = true;
        let sample = Sample::with_shapes(vec![char_shape()], vec![shape]);
        let sample = sample.paragraph_with("가가가가 나나나 ", vec![], |paragraph| {
            paragraph.insert_inline(9, Inline::Control(Arc::new(own)), None);
        });
        body(&sample.layout())[0].iter().map(|line| line.1).collect::<Vec<_>>()
    };
    assert_eq!(starts(ControlKind::Equation, 2000), [0]);
    assert_eq!(starts(ControlKind::Equation, 2100), [0, 9]);
    assert_eq!(starts(ControlKind::Shape, 2100), [0]);
}

#[test]
fn 다단_문서의_미주는_단의_너비로_나뉜다() {
    // 두 단이라 단의 너비가 5000이다. 여덟 자는 다섯과 셋으로 나뉜다.
    let columns = Control {
        setting: Some(Setting::Columns(Columns {
            count: 2,
            widths: ColumnWidths::Equal { gap: HwpUnit::ZERO },
            ..Columns::default()
        })),
        ..control(ControlKind::Columns)
    };
    let note = Control {
        lists: vec![list(ListRole::Note, &["가나다라마바사아"])],
        setting: Some(Setting::Note(NoteKind::Endnote)),
        ..control(ControlKind::Note)
    };
    let sample = Sample::new().paragraph_with("글", vec![], |paragraph| {
        paragraph.insert_inline(0, Inline::Control(Arc::new(columns)), None);
        paragraph.insert_inline(2, Inline::Control(Arc::new(note)), None);
    });
    let pages = sample.layout();
    let lines = pages.iter().flat_map(|page| page.lines().to_vec());
    let notes = lines.filter(|line| !line.path.is_body()).map(|line| line.line.start);
    assert_eq!(notes.collect::<Vec<_>>(), [0, 5]);
}

/// `text` 뒤에 `own`이 놓인 문단
fn followed(text_before: &str, own: Control) -> Arc<Paragraph> {
    let mut paragraph = text(text_before);
    let changed = Arc::make_mut(&mut paragraph);
    changed.insert_inline(changed.units().len(), Inline::Control(Arc::new(own)), None);
    paragraph
}

fn endnote(words: &str) -> Control {
    Control {
        lists: vec![list(ListRole::Note, &[words])],
        setting: Some(Setting::Note(NoteKind::Endnote)),
        ..control(ControlKind::Note)
    }
}

/// 미주의 줄마다의 (글, 본문 위 끝에서 잰 자리)
fn endnotes(sample: &Sample, pages: &Pages) -> Vec<(String, i32)> {
    let lines = pages.iter().flat_map(|page| {
        let own = page.lines().iter();
        own.map(|line| (line.path.clone(), page.top_of(line) as i32 - 2000))
            .collect::<Vec<_>>()
    });
    let is_note = |(path, _): &(ParagraphPath, i32)| !path.is_body();
    let own = lines.filter(is_note).filter_map(|(path, top)| {
        let text = sample.document.paragraph(&path)?.plain_text();
        text.starts_with("미주").then_some((text, top))
    });
    own.collect()
}

#[test]
fn 표의_칸과_글상자에서_단_미주도_문서의_끝에_차례대로_놓인다() {
    // 규칙 "칸과 글상자의 미주": 한글은 `endnote-01`에서 칸의 3번을 본문의 2번과 4번 사이에, `textbox-notes`에서 글상자의 2번을 본문의 1번 뒤에 놓는다.
    let mut holder = table(&[&["칸"], &["칸"]], TableBreak::None, false);
    holder.lists[0].paragraphs = vec![followed("칸", endnote("미주 둘"))];
    holder.lists[1].paragraphs = vec![text("칸"), followed("칸", endnote("미주 셋"))];
    let mut shape = picture(3000, 1000, TextWrap::TopAndBottom);
    shape.lists = vec![List {
        role: ListRole::TextBox,
        paragraphs: vec![followed("상자", endnote("미주 넷"))],
    }];
    let sample = Sample::new();
    let sample = holding(sample, "가", endnote("미주 하나"));
    let sample = holding(sample, "", holder);
    let sample = holding(sample, "", shape);
    let sample = holding(sample, "나", endnote("미주 다섯"));
    let notes = endnotes(&sample, &sample.layout());
    let words: Vec<&str> = notes.iter().map(|(text, _)| text.as_str()).collect();
    assert_eq!(words, ["미주 하나", "미주 둘", "미주 셋", "미주 넷", "미주 다섯"]);
    // 칸에서 단 것이든 본문에서 단 것이든 줄 하나(1000)와 미주 사이의 간격만큼 떨어진다.
    let between = sample.document.sections[0].setup.endnotes.between_notes.0;
    let steps: Vec<i32> = notes.windows(2).map(|pair| pair[1].1 - pair[0].1).collect();
    assert_eq!(steps, [1000 + between; 4]);
}

fn two_columns(kind: ColumnKind) -> Control {
    Control {
        setting: Some(Setting::Columns(Columns {
            kind,
            count: 2,
            widths: ColumnWidths::Equal { gap: HwpUnit::ZERO },
            ..Columns::default()
        })),
        ..control(ControlKind::Columns)
    }
}

/// 쪽마다 본문 줄의 (문단, 단의 왼쪽 끝, 본문 위 끝에서 잰 자리)
fn placed(pages: &Pages) -> Vec<Vec<(usize, i32, i32)>> {
    let of_page = |page: &Arc<doocom_layout::Page>| {
        let own = page.lines().iter();
        own.map(|line| {
            (
                line.path.index(),
                page.frames()[line.frame].left.0 - 1000,
                page.top_of(line) as i32 - 2000,
            )
        })
        .collect()
    };
    pages.iter().map(of_page).collect()
}

#[test]
fn 단_묶음_사이에는_구역이_정한_간격을_둔다() {
    // 앞 묶음의 글은 1000에서 끝난다. 줄 간격(600)은 세지 않고 구역의 간격(2000)을 둔다.
    let mut sample = holding(Sample::new().paragraph("가"), "나", two_columns(ColumnKind::Normal));
    Arc::make_mut(&mut sample.document.sections[0]).setup.column_gap = HwpUnit(2000);
    assert_eq!(placed(&sample.layout()), [[(0, 0, 0), (1, 0, 3000)]]);
}

#[test]
fn 옆에_자리가_없는_어울림_표도_같은_문단의_표와_쌓인다() {
    // 본문 너비를 다 쓰는 어울림 표(3000) 밑에 자리 차지 표(2000)가 온다.
    let wide = |height: i32, wrap: TextWrap| {
        let mut own = table(&[&["칸"]], TableBreak::None, false);
        let cell = &mut own.table.as_mut().unwrap().cells[0];
        (cell.width, cell.height) = (HwpUnit(10_000), HwpUnit(height));
        own.frame.as_mut().unwrap().wrap = wrap;
        own
    };
    let pages = Sample::new()
        .paragraph_with("", vec![], |paragraph| {
            paragraph.insert_inline(0, Inline::Control(Arc::new(wide(3000, TextWrap::Square))), None);
            paragraph.insert_inline(1, Inline::Control(Arc::new(wide(2000, TextWrap::TopAndBottom))), None);
        })
        .layout();
    let page = pages.iter().next().unwrap();
    let tops: Vec<_> = page.objects().iter().map(|own| own.area.top.0 - 2000).collect();
    assert_eq!(tops, [0, 3000]);
}

#[test]
fn 칸_안의_표는_바깥_아래_여백이_쪽을_넘쳐도_그_쪽에_남는다() {
    // 바깥 표의 칸에 높이 9700인 안쪽 표가 들었다. 쪽 끝에 101을 비우므로 9899까지 쓸 수 있다. 안쪽 표의 아래 여백 283은 넘쳐도 된다.
    let outer = |height: i32| {
        let mut inner = table(&[&["칸"]], TableBreak::None, false);
        inner.table.as_mut().unwrap().cells[0].height = HwpUnit(height);
        inner.frame.as_mut().unwrap().margin.bottom = HwpUnit(283);
        let mut own = table(&[&["", "나"]], TableBreak::InsideCells, false);
        let first = Arc::make_mut(&mut own.lists[0].paragraphs[0]);
        first.insert_inline(0, Inline::Control(Arc::new(inner)), None);
        let pages = holding(Sample::new(), "", own).layout();
        pages.iter().map(|page| page.objects().len()).collect::<Vec<_>>()
    };
    // 첫 쪽에 바깥 표와 안쪽 표가 있고, 둘째 쪽에는 바깥 표의 나머지만 있다.
    assert_eq!(outer(9700), [2, 1]);
}

#[test]
fn 이어지는_표_뒤의_빈_줄은_감추지_않고_표의_나머지_밑에_놓는다() {
    // "빈 줄 감추기"가 켜져 있다. 아홉 줄짜리 표는 둘째 쪽의 4200에서 끝나고, 빈 줄(1600)과 글이 그 밑에 온다.
    let own = table(&[&["칸"; 9]], TableBreak::InsideCells, false);
    let mut sample = holding(Sample::new(), "", own).paragraph("").paragraph("나");
    Arc::make_mut(&mut sample.document.sections[0]).setup.hide_empty_lines = true;
    assert_eq!(
        body(&sample.layout()),
        [vec![(0, 0, 0)], vec![(1, 0, 4200), (2, 0, 5800)]]
    );
}

#[test]
fn 앞_개체에_밀린_문단의_개체도_위_간격을_넣기_전부터_잰다() {
    // 앞 그림은 2000~5000. 둘째 문단의 줄은 밀려 5000에 오고, 문단의 위 끝은 위 간격(500)만큼 위인 4500이다. 그 그림은 1500 아래인 6000~8000이고 다음 줄은 8000이다.
    let below = |down: i32, height: i32| {
        let mut own = picture(10_000, height, TextWrap::TopAndBottom);
        own.frame.as_mut().unwrap().vertical = Place {
            area: Area::Paragraph,
            offset: HwpUnit(down),
            ..Place::default()
        };
        own
    };
    let spaced = ParaShape {
        space_before: HwpUnit(500).into(),
        ..para_shape()
    };
    let sample = Sample::with_shapes(vec![char_shape()], vec![para_shape(), spaced]);
    let sample = holding(sample, "가", below(2000, 3000));
    let sample = sample.paragraph_with("", vec![], |paragraph| {
        paragraph.para_shape = ParaShapeId(1);
        paragraph.insert_inline(0, Inline::Control(Arc::new(below(1500, 2000))), None);
    });
    let sample = sample.paragraph("다");
    let pages = sample.layout();
    let page = pages.iter().next().unwrap();
    let tops: Vec<_> = page.objects().iter().map(|own| own.area.top.0 - 2000).collect();
    assert_eq!(tops, [2000, 6000]);
    assert_eq!(body(&pages), [[(0, 0, 0), (1, 0, 5000), (2, 0, 8000)]]);
}

#[test]
fn 앞_쪽의_줄이_앞_그림의_밑에_적혀_있으면_다음_그림은_다음_쪽에_있다() {
    // 첫 쪽은 그림이 2000부터 끝까지 막는다. 둘째 쪽의 줄은 그 쪽의 그림(7000)의 밑에, 셋째 쪽의 줄은 그 쪽의 그림(7200)의 밑에 적혀 있다. 셋째 쪽의 그림을 둘째 쪽에 두고 보면 둘째 쪽의 줄이 7200으로 밀리지만, 파일에 적힌 자리는 7000이다.
    let line = |top: i32| Line {
        top: HwpUnit(top),
        ..stored_line()
    };
    let own = |sample: Sample, top: i32, down: i32, height: i32| {
        sample.paragraph_with("", vec![line(top)], |paragraph| {
            paragraph.insert_inline(0, Inline::Control(Arc::new(pinned(down, height))), None);
        })
    };
    let sample = own(Sample::new(), 0, 2000, 8000);
    let sample = own(sample.stored_paragraph("", &[(0, 7000)]), 8600, 0, 7000);
    let sample = own(sample.stored_paragraph("", &[(0, 7200)]), 8800, 0, 7200);
    let pages = sample.layout();
    assert_eq!(objects_a_page(&pages), [1, 1, 1]);
    let expected: [&[(usize, usize, i32)]; 3] = [
        &[(0, 0, 0)],
        &[(1, 0, 7000), (2, 0, 8600)],
        &[(3, 0, 7200), (4, 0, 8800)],
    ];
    assert_eq!(body(&pages), expected);
}

#[test]
fn 칸_안의_나뉜_표가_막은_곳에_적힌_빈_줄도_표의_나머지_밑에_온다() {
    // 안쪽 표(일곱 줄, 10600)는 여섯째 줄(9000)에서 나뉘고 둘째 쪽에는 한 줄(1000)만 온다. 빈 줄은 그 밑의 1000에 적혀 있고, 다음 글은 2600이다.
    let mut sample = Sample::new();
    let line = |top: i32| Line {
        top: HwpUnit(top),
        ..stored_line()
    };
    let mut paragraph = |words: &str, top: i32, own: Option<Control>| {
        let mut paragraph = Paragraph::new(ParaShapeId(0), StyleId(0), CharShapeId(0));
        paragraph.insert_text(0, words, None);
        if let Some(own) = own {
            paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        }
        sample.stored_inside(&mut paragraph, vec![line(top)]);
        Arc::new(paragraph)
    };
    let inner = table(&[&["칸"; 7]], TableBreak::InsideCells, false);
    let texts = vec![
        paragraph("", 0, Some(inner)),
        paragraph("", 1000, None),
        paragraph("나", 2600, None),
    ];
    let mut own = table(&[&["가"]], TableBreak::InsideCells, false);
    own.lists[0].paragraphs = texts;
    let pages = holding(sample, "", own).layout();
    let last = pages.iter().last().unwrap();
    let own = last.lines().iter().filter(|line| !line.path.is_body());
    let mut tops: Vec<_> = own.map(|line| last.top_of(line) as i32 - 2000).collect();
    tops.sort_unstable();
    assert_eq!((pages.iter().len(), tops), (2, vec![0, 1000, 2600]));
}

/// 한컴 뷰어에서 확인했다. 본문이 한 줄도 남지 않은 쪽에서 두 단을 시작하면 다음 쪽의 첫 단부터 채우고, 한 줄이 남았으면 두 단에 한 줄씩 놓고 넘어간다.
#[test]
fn 쪽_끝에서_시작한_다단은_들어갈_자리가_없으면_다음_쪽에서_시작한다() {
    let columns = Columns {
        count: 2,
        widths: ColumnWidths::Equal { gap: HwpUnit(1000) },
        ..Columns::default()
    };
    let setting = Control {
        setting: Some(Setting::Columns(columns)),
        ..control(ControlKind::Columns)
    };
    // 여섯 줄이 9000까지 찬다. 간격이 0이면 한 줄(10000까지)이 들어가고, 500이면 들어가지 않는다.
    for (gap, expected) in [(0, vec![vec![1000, 6500], vec![1000]]), (500, vec![vec![], vec![1000]])] {
        let mut sample = (0..6).fold(Sample::new(), |sample, _| sample.paragraph("글"));
        sample = holding(sample, &hangul(20), setting.clone());
        Arc::make_mut(&mut sample.document.sections[0]).setup.column_gap = HwpUnit(gap);
        let pages = sample.layout();
        let lefts = |page: &Arc<doocom_layout::Page>| {
            let own = page.lines().iter().filter(|line| line.path.index() == 6);
            let bottom = |line: &doocom_layout::PageLine| page.top_of(line) as i32 + line.line.text_height.0;
            assert!(own.clone().all(|line| bottom(line) <= 12_000), "본문 밖에 놓였다");
            own.map(|line| page.frames()[line.frame].left.0)
                .collect::<std::collections::BTreeSet<_>>()
        };
        let lefts: Vec<Vec<i32>> = pages.iter().map(|page| lefts(page).into_iter().collect()).collect();
        assert_eq!(lefts, expected, "{gap}");
    }
}

/// 한컴 뷰어에서 확인했다. 쪽을 다 막는 그림은 그 쪽에 남고 제 문단의 글은 다음 쪽에서 시작한다.
#[test]
fn 쪽을_다_막은_그림은_남고_제_글만_다음_쪽으로_간다() {
    let pages = holding(Sample::new(), &hangul(15), pinned(0, 10_000))
        .paragraph("뒤")
        .layout();
    let expected: [&[(usize, usize, i32)]; 2] = [&[], &[(0, 0, 0), (0, 11, 1600), (1, 0, 3200)]];
    assert_eq!(body(&pages), expected);
    assert_eq!(objects_a_page(&pages), [1, 0]);
}

#[test]
fn 세로_가운데나_아래로_맞춘_칸은_빈_곳을_눌러도_그_칸이다() {
    for alignment in [CellAlignment::Top, CellAlignment::Center, CellAlignment::Bottom] {
        let mut own = table(&[&["가"]], TableBreak::None, false);
        let cell = &mut own.table.as_mut().unwrap().cells[0];
        (cell.height, cell.vertical_alignment) = (HwpUnit(6000), alignment);
        let pages = holding(Sample::new(), "뒤의 글", own).layout();
        let page = pages.iter().next().unwrap();
        let area = page.objects()[0].area;
        let middle = f64::from(area.left.0 + area.width.0 / 2);
        for down in [100, 3000, area.height.0 - 100] {
            let spot = pages.hit(0, middle, f64::from(area.top.0 + down)).unwrap();
            assert!(!spot.position.path.is_body(), "{alignment:?} {down}: {spot:?}");
        }
    }
}

#[test]
fn 쪽의_비율로_적은_개체는_용지를_바꾸면_다시_잰다() {
    let mut own = picture(3000, 0, TextWrap::TopAndBottom);
    own.frame.as_mut().unwrap().height = Extent::Share {
        area: Area::Paper,
        share: 5000,
    };
    let mut sample = holding(Sample::new(), "글", own);
    let mut layouter = sample.layouter();
    let height = |pages: &Pages| pages.iter().next().unwrap().objects()[0].area.height.0;
    assert_eq!(height(&layouter.layout(&sample.document, None)), 7000);
    Arc::make_mut(&mut sample.document.sections[0]).page.height = HwpUnit(24_000);
    assert_eq!(height(&layouter.layout(&sample.document, None)), 12_000);
}

#[test]
fn 용지의_크기가_0이면_가장_흔한_용지에_놓는다() {
    let mut sample = Sample::new().paragraph("글");
    Arc::make_mut(&mut sample.document.sections[0]).page = PageSetup::default();
    let pages = sample.layout();
    let page = pages.iter().next().unwrap();
    assert_eq!(
        (page.setup().width, page.setup().height),
        (PageSetup::A4.width, PageSetup::A4.height)
    );
    assert_eq!(page.lines().len(), 1);
    // 한 방향만 이상하면 그 방향만 바꾼다.
    let mut sample = Sample::new().paragraph("글");
    Arc::make_mut(&mut sample.document.sections[0]).page.height = HwpUnit(0);
    let pages = sample.layout();
    let page = pages.iter().next().unwrap();
    assert_eq!(
        (page.setup().width, page.setup().height),
        (HwpUnit(12_000), PageSetup::A4.height)
    );
}

/// 본문이 표의 조각만큼 얇은 깨진 파일이다. 놓지 못한 나머지를 버리더라도 끝나야 한다.
#[test]
fn 본문이_아주_얇아도_표를_끝없이_나누지_않는다() {
    let mut own = table(&[&["가"]], TableBreak::InsideCells, false);
    own.table.as_mut().unwrap().cells[0].height = HwpUnit(100_000_000);
    let mut sample = holding(Sample::new(), "", own);
    let page = &mut Arc::make_mut(&mut sample.document.sections[0]).page;
    page.height = HwpUnit(4000 + 2835);
    assert!(sample.layout().iter().count() < 40_000);
}
