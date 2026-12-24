//! 표·그림·단·각주의 배치. 기대값은 `common`의 문서(본문 10000×10000, 줄 1000 + 간격 600)로 손으로 계산한 것이다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_geom::unit::HwpUnit;
use doocom_layout::{Pages, Spot};
use doocom_model::{
    columns::{ColumnWidths, Columns},
    frame::{Area, Caption, CaptionSide, Extent, Frame, Position as Place, TextWrap},
    object::{Object, Shape, TextBox},
    paragraph::{Control, ControlKind, Inline, List, ListRole, NoteKind, Paragraph, Setting},
    position::{ParagraphPath, Position},
    stored_layout::Line,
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
    // 한 줄짜리 글이 든, 높이를 12000으로 적은 칸. 본문은 10000이다.
    let mut own = table(&[&["글"]], TableBreak::InsideCells, false);
    own.table.as_mut().unwrap().cells[0].height = HwpUnit(12000);
    let pages = holding(Sample::new(), "", own).layout();
    assert_eq!(pages.iter().len(), 1);
    let page = pages.iter().next().unwrap();
    // 칸은 여유(101)만 남기고 쪽 끝까지 찬다.
    assert_eq!(page.objects()[0].area.height, HwpUnit(9899));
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
    own.table.as_mut().unwrap().cells[0].height = HwpUnit(12000);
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

#[test]
fn 제_문단을_밀어내는_고정된_그림은_앞의_글을_밀지_않는다() {
    // 쪽의 5000부터 끝까지 막은 그림이 여섯째 문단에 달려 있다. 앞의 글까지 밀면 제 문단이 다음 쪽으로 가서 막을 까닭이 없어진다.
    let mut own = picture(10_000, 5000, TextWrap::TopAndBottom);
    own.frame.as_mut().unwrap().vertical = Place {
        area: Area::Page,
        offset: HwpUnit(5000),
        ..Place::default()
    };
    let five = (0..5).fold(Sample::new(), |sample, _| sample.paragraph("가"));
    let pages = holding(five, "나", own).layout();
    let expected: [&[(usize, usize, i32)]; 2] = [
        &[(0, 0, 0), (1, 0, 1600), (2, 0, 3200), (3, 0, 4800), (4, 0, 6400)],
        &[(5, 0, 0)],
    ];
    assert_eq!(body(&pages), expected);
    assert_eq!(
        pages.iter().map(|page| page.objects().len()).collect::<Vec<_>>(),
        [1, 0]
    );
}
