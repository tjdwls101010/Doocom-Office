//! 고친 직후의 쪽과, 적은 줄로 다시 배운 뒤의 쪽이 같다. 저장하고 다시 열었을 때 쪽이 바뀌지 않는다는 약속이다. 문서는 `common`의 것(본문 10000×10000, 줄 1000 + 간격 600)이다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_geom::unit::HwpUnit;
use doocom_layout::{Layouter, Page, Pages};
use doocom_model::{
    columns::{ColumnKind, Columns},
    document::Document,
    frame::{Align, Area, Extent, Frame, Position as Place, TextWrap},
    paragraph::{Control, ControlKind, Inline, List, ListRole, NoteKind, Paragraph, Setting, Tab},
    source_token::SourceTokens,
    stored_layout::{Line, StoredLayout},
    style::{CharShapeId, Measure, ParaShape, ParaShapeId, StyleId},
    table::{Cell, Sides, Table, TableBreak},
};
use std::sync::Arc;

fn line(start: usize, top: i32) -> Line {
    Line {
        start,
        top: HwpUnit(top),
        ..stored_line()
    }
}

/// 문단의 글과 저장된 줄
type Text = (&'static str, Vec<(usize, i32)>);

/// 한 줄에 한 칸인 표. 칸마다 문단(글, 저장된 줄)들이 들었고 너비는 5000, 안 여백은 없다. 자리를 차지하고 칸 안에서도 나뉜다.
fn table(sample: &mut Sample, cells: &[Vec<Text>]) -> Control {
    let mut lists = vec![];
    for texts in cells {
        let paragraphs = texts.iter().map(|(text, lines)| {
            let mut own = Paragraph::new(ParaShapeId(0), StyleId(0), CharShapeId(0));
            own.insert_text(0, text, None);
            let lines = lines.iter().map(|(start, top)| Line {
                width: HwpUnit(5000),
                ..line(*start, *top)
            });
            sample.stored_inside(&mut own, lines.collect());
            Arc::new(own)
        });
        lists.push(List {
            role: ListRole::Cell,
            paragraphs: paragraphs.collect(),
        });
    }
    let cell = |row: usize| Cell {
        row: row as u16,
        row_span: 1,
        column_span: 1,
        width: HwpUnit(5000),
        ..Cell::default()
    };
    let table = Table {
        rows: cells.len() as u16,
        columns: 1,
        cells: (0..cells.len()).map(cell).collect(),
        spacing: HwpUnit::ZERO,
        padding: Sides::default(),
        border_fill: None,
        zones: vec![],
        page_break: TableBreak::InsideCells,
        repeat_header: false,
        fixed: false,
        label: None,
    };
    let frame = Frame {
        wrap: TextWrap::TopAndBottom,
        keep_in_page: true,
        horizontal: Place {
            area: Area::Column,
            ..Place::default()
        },
        ..Frame::default()
    };
    Control {
        kind: ControlKind::Table,
        pair: None,
        source: None,
        lists,
        table: Some(Box::new(table)),
        frame: Some(Box::new(frame)),
        object: None,
        setting: None,
    }
}

/// 첫 글자가 `own`인 문단. 줄은 `top`에 적혀 있다.
fn holding(sample: Sample, words: &str, top: i32, own: Control) -> Sample {
    sample.paragraph_with(words, vec![line(0, top)], |paragraph| {
        paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
    })
}

/// `index`번째 문단의 첫 글자인 컨트롤을 고친 문서
fn edit_control(document: &Document, index: usize, change: impl FnOnce(&mut Control)) -> Document {
    edit(document, index, |paragraph| change(paragraph.control_mut(0).unwrap()))
}

/// 쪽마다의 줄: 문단의 길, 줄의 시작, 쪽의 위 끝에서 잰 자리
fn shown(pages: &Pages) -> Vec<Vec<(String, usize, i32)>> {
    let of_page = |page: &Arc<Page>| {
        let own = page.lines().iter();
        own.map(|own| (format!("{:?}", own.path), own.line.start, page.top_of(own) as i32))
            .collect()
    };
    pages.iter().map(of_page).collect()
}

/// `pages`의 줄을 적은 파일을 다시 연 배치. 적지 않은 문단에는 파일에 있던 줄이 남는다.
fn reopened(sample: &Sample, document: &Document, pages: &Pages) -> Pages {
    let mut stored = StoredLayout {
        opened: document.clone(),
        ..sample.stored_layout()
    };
    for (path, lines) in &pages.settled().lines {
        if let Some(token) = document.paragraph(path).unwrap().source {
            stored.lines.insert(token, lines.clone());
        }
    }
    Layouter::new(stored, fonts()).layout(document, None)
}

/// 모든 문단을 새로 친 것으로 보고 우리 규칙으로만 놓은 배치. 모든 줄을 파일에 적는다.
fn typed(sample: &Sample) -> Pages {
    Layouter::new(StoredLayout::default(), fonts()).layout(&sample.document, None)
}

/// 글자처럼 든, 높이가 `height`인 한 칸짜리 표
fn tall(sample: &mut Sample, height: i32) -> Control {
    let mut own = table(sample, &[vec![("", vec![(0, 0)])]]);
    own.table.as_mut().unwrap().cells[0].height = HwpUnit(height);
    own.frame.as_mut().unwrap().as_character = true;
    own
}

/// 쪽마다 본문 문단이 처음 놓인 순번
fn starts(pages: &Pages) -> Vec<Vec<usize>> {
    let of_page = |page: &Arc<Page>| {
        let own = page.lines().iter().filter(|own| own.path.is_body() && own.first);
        own.map(|own| own.path.index()).collect()
    };
    pages.iter().map(of_page).collect()
}

/// 쪽마다 칸 안에 든 줄의 수
fn lines_inside(pages: &Pages) -> Vec<usize> {
    let count = |page: &Arc<Page>| page.lines().iter().filter(|own| !own.path.is_body()).count();
    pages.iter().map(count).collect()
}

#[test]
fn 칸이_좁아져_다시_나눈_줄도_적는다() {
    // 다섯 자가 한 줄이던 칸 네 개를 너비 3000으로 줄이면 칸마다 두 줄(2600)이 되어, 셋(7800)만 첫 쪽에 들어가고 넷째는 첫 줄까지다. 글은 그대로여도 파일의 줄은 이제 맞지 않는다.
    let mut sample = Sample::new();
    let own = table(&mut sample, &vec![vec![("가나다라마", vec![(0, 0)])]; 4]);
    let sample = holding(sample, "", 0, own);
    let narrower = edit_control(&sample.document, 0, |own| {
        let cells = &mut own.table.as_mut().unwrap().cells;
        cells.iter_mut().for_each(|cell| cell.width = HwpUnit(3000));
    });
    let pages = sample.layouter().layout(&narrower, None);
    assert_eq!(lines_inside(&pages), [7, 1]);
    assert_eq!(shown(&reopened(&sample, &narrower, &pages)), shown(&pages));
}

#[test]
fn 쪽에서_나뉘어_있던_칸을_고치면_모든_줄을_이어_적는다() {
    // 아홉 줄 가운데 여섯이 첫 쪽에, 셋이 둘째 쪽에 있고 셋의 자리는 둘째 쪽에서 쟀다. 둘째 문단이 두 줄이 되면 그 뒤만 밀린다. 밀린 줄만 새 자리로 적으면 한 칸에 두 자리가 섞인다.
    let mut sample = Sample::new();
    let texts = (0..9).map(|at| ("가나", vec![(0, at % 6 * 1600)]));
    let own = table(&mut sample, &[texts.collect()]);
    let sample = holding(sample, "", 0, own);
    let mut layouter = sample.layouter();
    assert_eq!(lines_inside(&layouter.layout(&sample.document, None)), [6, 3]);
    for index in [1, 7] {
        let longer = edit_control(&sample.document, 0, |own| {
            Arc::make_mut(&mut own.lists[0].paragraphs[index]).insert_text(0, "가나다라", None);
        });
        let pages = layouter.layout(&longer, None);
        assert_eq!(lines_inside(&pages), [6, 4]);
        assert_eq!(shown(&reopened(&sample, &longer, &pages)), shown(&pages), "{index}");
    }
}

#[test]
fn 새_쪽의_맨_위에_위_간격만큼_내려와_적힌_문단은_새_쪽이다() {
    // 7000짜리 줄 둘은 한 쪽(10000)에 들지 않는다. 둘째의 자리 500은 위 간격뿐이라, 앞줄(0)보다 아래여도 이어진 줄이 아니다.
    let mut sample = Sample::with_shapes(
        vec![char_shape()],
        vec![
            para_shape(),
            ParaShape {
                space_before: Measure::Length(HwpUnit(500)),
                ..para_shape()
            },
        ],
    );
    for shape in [0, 1] {
        let own = tall(&mut sample, 7000);
        sample = sample.paragraph_with("", vec![], |paragraph| {
            paragraph.para_shape = ParaShapeId(shape);
            paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        });
    }
    let pages = typed(&sample);
    assert_eq!(starts(&pages), [[0], [1]]);
    assert_eq!(shown(&reopened(&sample, &sample.document, &pages)), shown(&pages));
}

#[test]
fn 제_표와_함께_새_쪽으로_넘어간_줄은_표의_밑에_적혀도_새_쪽이다() {
    // 앞의 세 줄이 4800을 쓴다. 셋째 문단에는 떠 있는 표(4 × 1000)와 7000짜리 글자처럼 든 표가 있어 줄이 이 쪽에 들지 않으므로 함께 넘어가고, 줄은 표의 밑(4000)에 온다. 4000은 앞줄(3200)보다 아래다.
    let mut sample = Sample::new();
    for _ in 0..3 {
        sample = sample.paragraph("가");
    }
    let float = table(&mut sample, &vec![vec![("가", vec![(0, 0)])]; 4]);
    let own = tall(&mut sample, 6000);
    let sample = sample.paragraph_with("", vec![], |paragraph| {
        paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        paragraph.insert_inline(0, Inline::Control(Arc::new(float)), None);
    });
    let pages = typed(&sample);
    assert_eq!(starts(&pages), [vec![0, 1, 2], vec![3]]);
    assert_eq!(shown(&reopened(&sample, &sample.document, &pages)), shown(&pages));
}

#[test]
fn 앞줄보다_조금_오른쪽에서_시작하는_줄은_옆에_놓인_줄이_아니다() {
    // 새 쪽의 줄은 그림 옆이라 2000에서 시작하고, 앞 쪽의 줄은 온 너비(0~10000)다. 둘 다 쪽의 맨 위에 있다. 옆에 놓인 줄이려면 앞줄이 끝나는 10000보다 오른쪽이어야 한다.
    let own = |start, left, width| Line {
        height: HwpUnit(7000),
        text_height: HwpUnit(7000),
        left: HwpUnit(left),
        width: HwpUnit(width),
        ..line(start, 0)
    };
    let sample = Sample::new().paragraph_with("가나", vec![own(0, 0, 10_000), own(1, 2000, 8000)], |_| {});
    assert_eq!(sample.layout().iter().len(), 2);
}

/// 문단 모양이 둘인 문서. 둘째 것은 외톨이줄 보호를 켠 것이다.
fn with_widow_control() -> Sample {
    let kept = ParaShape {
        widow_orphan: true,
        ..para_shape()
    };
    Sample::with_shapes(vec![char_shape()], vec![para_shape(), kept])
}

#[test]
fn 표가_들어가지_않아_넘어간_문단은_자리가_나면_돌아온다() {
    // 앞의 네 줄이 6400을 쓰고, 나뉘지 않는 여섯 줄짜리 표(6000)는 들어가지 않아 새 쪽에 있다. 앞의 두 줄을 지우면 3200부터 9200까지 들어간다. 딸린 빈 줄만 보면 처음부터 들어갔으므로 한글이 일부러 넘긴 줄로 배우면 안 된다.
    for shape in [0, 1] {
        let mut sample = with_widow_control();
        for at in 0..4 {
            sample = sample.stored_paragraph("가", &[(0, 1600 * at)]);
        }
        let mut own = table(&mut sample, &vec![vec![("가", vec![(0, 0)])]; 6]);
        own.table.as_mut().unwrap().page_break = TableBreak::None;
        let mut sample = holding(sample, "", 0, own);
        sample.document = edit(&sample.document, 4, |own| own.para_shape = ParaShapeId(shape));
        let mut layouter = sample.layouter();
        assert_eq!(
            starts(&layouter.layout(&sample.document, None)),
            [vec![0, 1, 2, 3], vec![4]]
        );
        let mut shorter = sample.document.clone();
        Arc::make_mut(&mut shorter.sections[0]).paragraphs.drain(..2);
        let pages = layouter.layout(&shorter, None);
        assert_eq!(starts(&pages), [[0, 1, 2]]);
        assert_eq!(shown(&reopened(&sample, &shorter, &pages)), shown(&pages));
        // 한 줄만 지우면 4800부터 10800까지라 여전히 들어가지 않는다.
        let mut shorter = sample.document.clone();
        Arc::make_mut(&mut shorter.sections[0]).paragraphs.drain(..1);
        assert_eq!(starts(&layouter.layout(&shorter, None)), [vec![0, 1, 2], vec![3]]);
    }
}

#[test]
fn 폭이_없는_표시는_뒤의_글자와_함께_다음_줄로_간다() {
    // 열 자를 채운 줄의 끝, 열한째 글자 앞에서 형광펜이 시작한다. 파일의 줄 위치는 표시를 세지 않아, 표시 앞에서 나뉘었는지 뒤에서 나뉘었는지는 적을 수 없고 두 형식의 읽기는 앞에서 나뉘었다고 본다.
    let mark = Control {
        kind: ControlKind::Mark,
        pair: Some(SourceTokens::new().issue()),
        source: None,
        lists: vec![],
        table: None,
        frame: None,
        object: None,
        setting: None,
    };
    let sample = Sample::new().paragraph_with(&hangul(12), vec![], |paragraph| {
        paragraph.insert_inline(10, Inline::Control(Arc::new(mark)), None);
    });
    let starts: Vec<usize> = shown(&sample.layout())[0].iter().map(|line| line.1).collect();
    assert_eq!(starts, [0, 10]);
}

#[test]
fn 외톨이줄_보호로_함께_넘어간_줄은_다시_놓아도_함께_넘어간다() {
    // 앞의 다섯 줄(8000)이 쪽을 거의 채운다. 두 줄(1000과 9500)짜리 문단은 둘째 줄이 넘쳐 첫 줄까지 데리고 넘어가고, 거기서도 함께 들어가지 않아 둘째 줄은 그다음 쪽이다.
    let kept = ParaShape {
        widow_orphan: true,
        ..para_shape()
    };
    let mut sample = Sample::with_shapes(vec![char_shape()], vec![para_shape(), kept]);
    for _ in 0..5 {
        sample = sample.paragraph("가");
    }
    let own = tall(&mut sample, 9500);
    let sample = sample.paragraph_with(&hangul(10), vec![], |paragraph| {
        paragraph.para_shape = ParaShapeId(1);
        paragraph.insert_inline(10, Inline::Control(Arc::new(own)), None);
    });
    let pages = typed(&sample);
    let body: Vec<usize> = pages
        .iter()
        .map(|page| page.lines().iter().filter(|own| own.path.is_body()).count())
        .collect();
    assert_eq!(body, [5, 1, 1]);
    assert_eq!(shown(&reopened(&sample, &sample.document, &pages)), shown(&pages));
}

#[test]
fn 감춘_빈_줄은_다시_열어도_감춘다() {
    // 9500짜리 줄 뒤의 빈 문단은 본문의 아래 끝(10000)을 지난 10100에서 시작한다. "빈 줄 감추기"가 켜져 있으면 앞 쪽에 남고 자리를 차지하지 않는다. 다음 글은 새 쪽의 표(2000) 밑에서 시작하므로 쪽의 맨 위에 있지 않다.
    let mut sample = Sample::new();
    let own = tall(&mut sample, 9500);
    let mut sample = sample
        .paragraph_with("", vec![], |paragraph| {
            paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        })
        .paragraph("");
    let own = table(&mut sample, &vec![vec![("가", vec![(0, 0)])]; 2]);
    let mut sample = sample.paragraph_with("나", vec![], |paragraph| {
        paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
    });
    Arc::make_mut(&mut sample.document.sections[0]).setup.hide_empty_lines = true;
    let pages = typed(&sample);
    assert_eq!(starts(&pages), [vec![0, 1], vec![2]]);
    assert_eq!(shown(&reopened(&sample, &sample.document, &pages)), shown(&pages));
}

/// 쪽마다 본문 줄의 (문단, 본문의 위 끝에서 잰 자리)
fn body(pages: &Pages) -> Vec<Vec<(usize, i32)>> {
    let of_page = |page: &Arc<Page>| {
        let own = page.lines().iter().filter(|own| own.path.is_body());
        own.map(|own| (own.path.index(), page.top_of(own) as i32 - 2000))
            .collect()
    };
    pages.iter().map(of_page).collect()
}

#[test]
fn 표와_겹쳐_적혀_있던_빈_줄에_글을_쓰면_표의_밑으로_간다() {
    // 첫 문단의 표는 0~2000을 막는데 둘째의 빈 줄은 1600에 겹쳐 적혀 있다. 빈 줄은 적힌 대로 두지만, 글이 있는 줄은 표가 막은 곳에 있을 수 없다.
    let mut sample = Sample::new();
    let own = table(&mut sample, &vec![vec![("가", vec![(0, 0)])]; 2]);
    let sample = holding(sample, "", 0, own).stored_paragraph("", &[(0, 1600)]);
    let mut layouter = sample.layouter();
    assert_eq!(body(&layouter.layout(&sample.document, None)), [[(0, 0), (1, 1600)]]);
    let written = edit(&sample.document, 1, |own| {
        own.insert_text(0, "문", None);
    });
    let pages = layouter.layout(&written, None);
    assert_eq!(body(&pages), [[(0, 0), (1, 2000)]]);
    assert_eq!(shown(&reopened(&sample, &written, &pages)), shown(&pages));
}

#[test]
fn 제_표_가운데_하나가_넘어가면_줄을_남은_표에_겹치지_않는다() {
    // 표 둘(6000과 2000)이 쌓이고 줄은 둘 사이(6000)에 적혀 있다. 우리 자리(8000)보다 2000 위다. 첫 표가 9000이 되면 둘째 표는 새 쪽으로 가고, 그 2000은 이제 첫 표의 안이다.
    let mut sample = Sample::new();
    let first = table(&mut sample, &vec![vec![("가", vec![(0, 0)])]; 6]);
    let mut second = table(&mut sample, &vec![vec![("가", vec![(0, 0)])]; 2]);
    second.table.as_mut().unwrap().page_break = TableBreak::None;
    let sample = sample.paragraph_with("", vec![line(0, 6000)], |paragraph| {
        paragraph.insert_inline(0, Inline::Control(Arc::new(second)), None);
        paragraph.insert_inline(0, Inline::Control(Arc::new(first)), None);
    });
    let mut layouter = sample.layouter();
    assert_eq!(body(&layouter.layout(&sample.document, None)), [[(0, 6000)]]);
    let taller = edit_control(&sample.document, 0, |own| {
        own.table.as_mut().unwrap().cells[0].height = HwpUnit(3900);
    });
    let pages = layouter.layout(&taller, None);
    assert_eq!(body(&pages), [vec![(0, 8900)], vec![]]);
    assert_eq!(shown(&reopened(&sample, &taller, &pages)), shown(&pages));
}

/// 어울림으로 놓인 그림. 단의 왼쪽 끝에서 `left`만큼 떨어져 있다.
fn beside(left: i32, width: i32, height: i32) -> Control {
    Control {
        kind: ControlKind::Shape,
        pair: None,
        source: None,
        lists: vec![],
        table: None,
        frame: Some(Box::new(Frame {
            wrap: TextWrap::Square,
            width: Extent::Length(HwpUnit(width)),
            height: Extent::Length(HwpUnit(height)),
            keep_in_page: true,
            horizontal: Place {
                area: Area::Column,
                offset: HwpUnit(left),
                ..Place::default()
            },
            ..Frame::default()
        })),
        object: None,
        setting: None,
    }
}

#[test]
fn 그림_양옆으로_나뉜_줄에_당겨진_개체도_놓는다() {
    // 첫 줄은 두 글자 뒤에서 줄을 바꾼다. 4000~6000의 그림이 달려 있어 줄이 양옆으로 나뉘고, 오른쪽에는 다음 줄의 글과 거기 달린 둘째 그림이 온다. 둘째 그림이 사라지면 안 된다.
    let sample = Sample::new().paragraph_with("가나\n다라", vec![], |paragraph| {
        paragraph.insert_inline(4, Inline::Control(Arc::new(beside(0, 1000, 500))), None);
        paragraph.insert_inline(1, Inline::Control(Arc::new(beside(4000, 2000, 1500))), None);
    });
    let pages = typed(&sample);
    assert_eq!(pages.iter().next().unwrap().objects().len(), 2);
    let again = reopened(&sample, &sample.document, &pages);
    assert_eq!((tables(&again), shown(&again)), (tables(&pages), shown(&pages)));
}

#[test]
fn 그림은_줄을_좁히기_전에_제_글자가_들었던_줄에_한_번만_놓인다() {
    // 열 자가 들어가는 줄의 아홉째 글자 뒤에 너비 4000짜리 그림이 달려 있다. 그림 옆에는 여섯 자만 들어가 그림의 글자는 다음 줄로 밀려나지만, 그림은 첫 줄에 남는다. 한글이 만든 PDF가 그렇다(`nihhs-mushroom-recipe-2025`의 1쪽, `3-09월_교육_통합_2022`의 8쪽, `3-10월_교육_통합_2022`의 6쪽).
    let sample = Sample::new()
        .paragraph("가")
        .paragraph_with(&hangul(20), vec![], |paragraph| {
            paragraph.insert_inline(9, Inline::Control(Arc::new(beside(0, 4000, 3000))), None);
        });
    let pages = typed(&sample);
    let again = reopened(&sample, &sample.document, &pages);
    for pages in [&pages, &again] {
        let page = pages.iter().next().unwrap();
        let tops: Vec<_> = page.objects().iter().map(|own| own.area.top.0 - 2000).collect();
        assert_eq!(tops, [1600]);
        // 그림(1600~4600)의 옆에는 두 줄이 여섯 자씩 들어가고, 셋째 줄(4800)은 온 너비다. 둘째 줄의 여섯 자에는 그림의 글자가 끼어 있다.
        let starts: Vec<_> = page.lines()[1..].iter().map(|own| own.line.start).collect();
        assert_eq!(starts, [0, 6, 13]);
    }
}

#[test]
fn 위쪽에_다른_그림이_있어도_그림은_좁히기_전의_줄에_있다() {
    // 첫 문단의 그림(0~1000)은 첫 줄 옆에서 끝난다. 셋째 문단(3200)의 그림은 제 글자가 둘째 줄로 밀려나도 첫 줄에 있다. 위에서 이미 끝난 그림은 셋째 문단의 줄을 좁힌 까닭이 아니다.
    let picture = |at: usize, width: i32, height: i32| {
        move |paragraph: &mut Paragraph| {
            paragraph.insert_inline(at, Inline::Control(Arc::new(beside(0, width, height))), None);
        }
    };
    let sample = Sample::new()
        .paragraph_with("가", vec![], picture(0, 2000, 1000))
        .paragraph("나")
        .paragraph_with(&hangul(20), vec![], picture(9, 4000, 3000));
    let pages = typed(&sample);
    assert_eq!(tables(&pages), [[(0, 0), (2, 3200)]]);
    let again = reopened(&sample, &sample.document, &pages);
    assert_eq!((tables(&again), shown(&again)), (tables(&pages), shown(&pages)));
}

#[test]
fn 새_쪽에서도_갈라지는_묶음은_다시_열어도_옮기지_않는다() {
    // 네 줄 뒤(6400)의 세 줄짜리 문단은 "문단 보호"와 "다음 문단과 함께"가 켜져 있다. 지금 자리에서는 갈라지지만, 새 쪽에서도 뒤의 9000짜리 문단과 갈라지므로 옮겨도 소용없다.
    let kept = ParaShape {
        keep_lines: true,
        keep_with_next: true,
        ..para_shape()
    };
    let mut sample = Sample::with_shapes(vec![char_shape()], vec![para_shape(), kept]);
    for _ in 0..4 {
        sample = sample.paragraph("가");
    }
    let own = tall(&mut sample, 9000);
    let sample = sample
        .paragraph_with(&hangul(30), vec![], |paragraph| paragraph.para_shape = ParaShapeId(1))
        .paragraph_with("", vec![], |paragraph| {
            paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        });
    let pages = typed(&sample);
    assert_eq!(starts(&pages)[0], [0, 1, 2, 3, 4]);
    assert_eq!(shown(&reopened(&sample, &sample.document, &pages)), shown(&pages));
}

/// 쪽의 아래에 붙인 한 칸짜리 표. 아래 끝은 본문의 아래 끝에서 `up`만큼 위다.
fn pinned_to_bottom(sample: &mut Sample, height: i32, up: i32) -> Control {
    let mut own = table(sample, &[vec![("", vec![(0, 0)])]]);
    own.table.as_mut().unwrap().cells[0].height = HwpUnit(height);
    own.frame.as_mut().unwrap().vertical = Place {
        area: Area::Page,
        align: Align::End,
        offset: HwpUnit(up),
    };
    own
}

/// 쪽마다 표의 (문단, 본문의 위 끝에서 잰 위 끝)
fn tables(pages: &Pages) -> Vec<Vec<(usize, i32)>> {
    let of_page = |page: &Arc<Page>| {
        let own = page.objects().iter();
        let mut own: Vec<_> = own.map(|own| (own.owner.path.index(), own.area.top.0 - 2000)).collect();
        own.sort_unstable();
        own
    };
    pages.iter().map(of_page).collect()
}

#[test]
fn 앞_문단의_표는_뒤_문단이_쪽_아래에_붙인_표를_피해_넘어가지_않는다() {
    // 첫 문단의 표(1000)와 둘째 문단이 쪽 아래에 붙인 표(4500~10000)가 한 쪽에 있다. 첫 표가 5000이 되면 둘은 겹치지만 앞의 것이 먼저 놓인다. 둘째 문단의 줄(6600)이 제 표와 겹치므로 둘째 문단이 표와 함께 넘어간다.
    let mut sample = Sample::new();
    let float = table(&mut sample, &[vec![("가", vec![(0, 0)])]]);
    let pinned = pinned_to_bottom(&mut sample, 5500, 0);
    let sample = holding(sample, "가", 1000, float);
    let sample = holding(sample, "나", 2600, pinned);
    let mut layouter = sample.layouter();
    assert_eq!(tables(&layouter.layout(&sample.document, None)), [[(0, 0), (1, 4500)]]);
    let taller = edit_control(&sample.document, 0, |own| {
        own.table.as_mut().unwrap().cells[0].height = HwpUnit(5000);
    });
    let pages = layouter.layout(&taller, None);
    assert_eq!(tables(&pages), [[(0, 0)], [(1, 4500)]]);
    assert_eq!(body(&pages), [[(0, 5000)], [(1, 0)]]);
    assert_eq!(shown(&reopened(&sample, &taller, &pages)), shown(&pages));
}

#[test]
fn 막던_표가_작아져_막지_않으면_표_밑에서_잰_차이도_쓰지_않는다() {
    // 첫 문단의 표는 0~2000을 막고 둘째 줄은 우리 자리(2000)보다 300 아래에 적혀 있다. 300은 표의 크기를 한글과 다르게 잰 만큼이다. 표가 1000이 되면 둘째 줄은 표가 아니라 첫 줄에 이어 1600에 오므로 300은 뜻이 없다.
    let mut sample = Sample::new();
    let own = table(&mut sample, &vec![vec![("가", vec![(0, 0)])]; 2]);
    let sample = holding(sample, "", 0, own).stored_paragraph("나", &[(0, 2300)]);
    let mut layouter = sample.layouter();
    assert_eq!(body(&layouter.layout(&sample.document, None)), [[(0, 0), (1, 2300)]]);
    let smaller = edit_control(&sample.document, 0, |own| {
        let table = own.table.as_mut().unwrap();
        table.rows = 1;
        table.cells.pop();
        own.lists.pop();
    });
    let pages = layouter.layout(&smaller, None);
    assert_eq!(body(&pages), [[(0, 0), (1, 1600)]]);
    assert_eq!(shown(&reopened(&sample, &smaller, &pages)), shown(&pages));
}

#[test]
fn 막는_표가_줄어도_줄이_앞줄_위로_솟지_않는다() {
    // 첫 문단의 표는 0~6000을 막고 둘째의 빈 줄은 1600에 겹쳐 적혀 있다. 표 밑(6000)에서 재면 4400 위지만, 밀리기 전의 자리(1600)다. 표가 3000이 되어도 1600이다.
    let mut sample = Sample::new();
    let own = table(&mut sample, &vec![vec![("가", vec![(0, 0)])]; 6]);
    let sample = holding(sample, "", 0, own).stored_paragraph("", &[(0, 1600)]);
    let mut layouter = sample.layouter();
    let smaller = edit_control(&sample.document, 0, |own| {
        let table = own.table.as_mut().unwrap();
        table.rows = 3;
        table.cells.truncate(3);
        own.lists.truncate(3);
    });
    let pages = layouter.layout(&smaller, None);
    assert_eq!(body(&pages), [[(0, 0), (1, 1600)]]);
    assert_eq!(shown(&reopened(&sample, &smaller, &pages)), shown(&pages));
}

#[test]
fn 다음_문단과_함께_넘어간_문단은_앞줄의_상자_안에_적혀도_새_쪽이다() {
    // 5000짜리 줄 뒤에 "다음 문단과 함께"인 문단(위 간격 100)과 4000짜리 문단이 온다. 첫째는 5700에 들어가지만 둘째가 들어가지 않아(7300 + 4000) 함께 새 쪽에 있다. 첫째의 자리 100은 앞 쪽 줄(0~5000)의 안이다.
    let kept = ParaShape {
        space_before: Measure::Length(HwpUnit(100)),
        keep_with_next: true,
        ..para_shape()
    };
    let mut sample = Sample::with_shapes(vec![char_shape()], vec![para_shape(), kept]);
    let (first, last) = (tall(&mut sample, 5000), tall(&mut sample, 4000));
    let hold = |own: Control| {
        move |paragraph: &mut Paragraph| paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None)
    };
    let sample = sample
        .paragraph_with("", vec![], hold(first))
        .paragraph_with("가", vec![], |paragraph| paragraph.para_shape = ParaShapeId(1))
        .paragraph_with("", vec![], hold(last));
    let pages = typed(&sample);
    assert_eq!(starts(&pages), [vec![0], vec![1, 2]]);
    assert_eq!(shown(&reopened(&sample, &sample.document, &pages)), shown(&pages));
}

#[test]
fn 앞줄의_상자_안에_적혀도_들어가는_줄은_그_쪽에_있다() {
    // 6000짜리 줄 뒤의 문단이 위 간격(250)만큼 내려와 적혀 있다. 새 쪽의 맨 위와 같은 자리지만 이 쪽에 들어간다. `task2136/neartop_reset_sb2500`이 이런 문서이고 한글이 만든 PDF는 한 쪽이다.
    let spaced = ParaShape {
        space_before: Measure::Length(HwpUnit(250)),
        ..para_shape()
    };
    let large = Line {
        height: HwpUnit(6000),
        text_height: HwpUnit(6000),
        ..line(0, 0)
    };
    let sample = Sample::with_shapes(vec![char_shape()], vec![para_shape(), spaced])
        .paragraph_with("가", vec![large], |_| {})
        .paragraph_with("나", vec![line(0, 250)], |paragraph| {
            paragraph.para_shape = ParaShapeId(1)
        });
    assert_eq!(sample.layout().iter().len(), 1);
}

#[test]
fn 여러_쪽에_걸친_표를_따라간_줄은_파일에_적힌_자리에_남는다() {
    // 열여덟 줄(1000씩)짜리 표가 3200에서 시작해 여섯, 아홉, 세 줄로 세 쪽에 걸친다. 뒤의 빈 줄은 우리 자리(3000)보다 500 위에 적혀 있고, 앞줄(3200)보다 위라 새 쪽의 것이다. 표의 나머지가 찬 가운데 쪽을 지나가도 그 자리는 마지막 쪽에서 잰 것이다.
    let mut sample = Sample::new();
    let own = table(&mut sample, &vec![vec![("가", vec![(0, 0)])]; 18]);
    let sample = sample
        .stored_paragraph("가", &[(0, 0)])
        .stored_paragraph("가", &[(0, 1600)]);
    let sample = holding(sample, "", 3200, own).stored_paragraph("", &[(0, 2500)]);
    let pages = body(&sample.layout());
    assert_eq!(pages.last().unwrap()[..], [(3, 2500)]);
    assert_eq!(pages.len(), 3);
}

#[test]
fn 탭의_옛_폭으로_한_줄이_넘친다고_보지_않는다() {
    // 탭에는 단이 넓을 때의 폭(12000)이 적혀 있다. 탭의 폭은 줄을 놓은 결과라 단이 좁아지면 새로 정해지고, 앞뒤의 글 네 자는 한 줄에 들어간다. 옛 폭을 더하면 줄(10000)보다 길어 보여 적힌 줄을 버리게 된다.
    let sample = Sample::new().paragraph_with("가나다라", vec![], |paragraph| {
        let tab = Tab {
            width: HwpUnit(12_000),
            ..Tab::default()
        };
        paragraph.insert_inline(2, Inline::Tab(tab), None);
    });
    let pages = typed(&sample);
    assert_eq!(body(&pages), [[(0, 0)]]);
    // 믿지 않은 줄은 우리 것으로 바뀌므로, 적은 기준선이 남아 있는지 본다.
    let mut stored = sample.stored_layout();
    let token = sample.document.sections[0].paragraphs[0].source.unwrap();
    stored.lines.insert(token, vec![line(0, 0)].into());
    let pages = Layouter::new(stored, fonts()).layout(&sample.document, None);
    assert_eq!(pages.iter().next().unwrap().lines()[0].line.baseline, HwpUnit(777));
}

#[test]
fn 쪽_아래에_붙인_표들은_줄이_밀려_넘어갈_때도_함께_간다() {
    // 둘째 문단의 줄(1600~2600)은 쪽 아래에 붙인 두 표(2500~5000, 6000~10000)의 위 표와 100 겹친 채 적혀 있다. 아래 표가 5000이 되면 줄이 내려갈 자리가 없어 다음 쪽으로 간다. 쪽 아래에 붙인 개체는 문단과 함께 간다.
    let mut sample = Sample::new();
    let upper = pinned_to_bottom(&mut sample, 2500, 5000);
    let lower = pinned_to_bottom(&mut sample, 4000, 0);
    let sample = sample
        .stored_paragraph("가", &[(0, 0)])
        .paragraph_with("나", vec![line(0, 1600)], |paragraph| {
            paragraph.insert_inline(0, Inline::Control(Arc::new(lower)), None);
            paragraph.insert_inline(0, Inline::Control(Arc::new(upper)), None);
        });
    let mut layouter = sample.layouter();
    let before = layouter.layout(&sample.document, None);
    assert_eq!(
        (body(&before), tables(&before)),
        (vec![vec![(0, 0), (1, 1600)]], vec![vec![(1, 2500), (1, 6000)]])
    );
    let taller = edit(&sample.document, 1, |own| {
        own.control_mut(1).unwrap().table.as_mut().unwrap().cells[0].height = HwpUnit(5000);
    });
    let pages = layouter.layout(&taller, None);
    assert_eq!(tables(&pages), [vec![], vec![(1, 2500), (1, 5000)]]);
    assert_eq!(body(&pages), [[(0, 0)], [(1, 0)]]);
    assert_eq!(shown(&reopened(&sample, &taller, &pages)), shown(&pages));
}

#[test]
fn 표_밑의_줄까지는_들어가지_않아_넘어간_문단도_자리가_나면_돌아온다() {
    // 앞의 세 줄이 4800을 쓴다. 표(3000)는 7800까지 들어가지만 그 밑의 3000짜리 줄이 들어가지 않아 함께 새 쪽에 있다. 앞의 한 줄을 지우면 표와 줄이 3200부터 9200까지 들어간다.
    let mut sample = Sample::new();
    for at in 0..3 {
        sample = sample.stored_paragraph("가", &[(0, 1600 * at)]);
    }
    let mut float = table(&mut sample, &vec![vec![("가", vec![(0, 0)])]; 3]);
    float.table.as_mut().unwrap().page_break = TableBreak::None;
    let own = tall(&mut sample, 3000);
    let large = Line {
        height: HwpUnit(3000),
        text_height: HwpUnit(3000),
        ..line(0, 3000)
    };
    let sample = sample.paragraph_with("", vec![large], |paragraph| {
        paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        paragraph.insert_inline(0, Inline::Control(Arc::new(float)), None);
    });
    let mut layouter = sample.layouter();
    assert_eq!(
        starts(&layouter.layout(&sample.document, None)),
        [vec![0, 1, 2], vec![3]]
    );
    let mut shorter = sample.document.clone();
    Arc::make_mut(&mut shorter.sections[0]).paragraphs.drain(..1);
    let pages = layouter.layout(&shorter, None);
    assert_eq!(body(&pages), [[(0, 0), (1, 1600), (2, 6200)]]);
    assert_eq!(shown(&reopened(&sample, &shorter, &pages)), shown(&pages));
}

/// 나뉘지 않는 표 둘(저마다 `height`)이 달린 문단. 줄은 `top`에 적혀 있다.
fn holding_two(mut sample: Sample, height: i32, top: i32) -> Sample {
    let own = [0, 1].map(|_| {
        let mut own = table(&mut sample, &[vec![("", vec![(0, 0)])]]);
        let table = own.table.as_mut().unwrap();
        (table.cells[0].height, table.page_break) = (HwpUnit(height), TableBreak::None);
        own
    });
    sample.paragraph_with("나", vec![line(0, top)], |paragraph| {
        for own in own {
            paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        }
    })
}

#[test]
fn 쌓인_표_둘이_들어가지_않아_넘어간_문단도_자리가_나면_돌아온다() {
    // 앞의 네 줄이 6400을 쓴다. 표(2500)는 하나씩 보면 8900까지 들어가지만 둘을 쌓으면 11400이라 함께 새 쪽에 있다. 앞의 두 줄을 지우면 3200부터 표 둘이 8200까지, 줄이 9200까지 들어간다.
    let mut sample = Sample::new();
    for at in 0..4 {
        sample = sample.stored_paragraph("가", &[(0, 1600 * at)]);
    }
    let sample = holding_two(sample, 2500, 5000);
    let mut layouter = sample.layouter();
    let pages = layouter.layout(&sample.document, None);
    assert_eq!(tables(&pages), [vec![], vec![(4, 0), (4, 2500)]]);
    let mut shorter = sample.document.clone();
    Arc::make_mut(&mut shorter.sections[0]).paragraphs.drain(..2);
    let pages = layouter.layout(&shorter, None);
    assert_eq!(tables(&pages), [[(2, 3200), (2, 5700)]]);
    assert_eq!(body(&pages), [[(0, 0), (1, 1600), (2, 8200)]]);
    assert_eq!(shown(&reopened(&sample, &shorter, &pages)), shown(&pages));
}

#[test]
fn 새_쪽에서_시작한_표의_바로_밑에_적힌_줄은_앞줄보다_아래여도_새_쪽이다() {
    // 앞의 세 줄이 4800을 쓴다. 표(4500)는 9300까지 들어가지만 그 밑의 줄은 들어가지 않는다. 줄은 4500에 적혀 있다. 이 쪽에서는 앞줄(3200)과 표 사이의 뜻 없는 자리이고, 표와 함께 새 쪽에서 시작하면 정확히 표의 밑이다.
    let mut sample = Sample::new();
    for at in 0..3 {
        sample = sample.stored_paragraph("가", &[(0, 1600 * at)]);
    }
    let mut own = table(&mut sample, &[vec![("", vec![(0, 0)])]]);
    own.table.as_mut().unwrap().cells[0].height = HwpUnit(4500);
    let sample = holding(sample, "나", 4500, own);
    let mut layouter = sample.layouter();
    let pages = layouter.layout(&sample.document, None);
    assert_eq!(tables(&pages), [vec![], vec![(3, 0)]]);
    assert_eq!(body(&pages), [vec![(0, 0), (1, 1600), (2, 3200)], vec![(3, 4500)]]);
    // 앞의 글이 바뀌어도 넘어간 까닭이 그대로면 함께 있다.
    let longer = edit(&sample.document, 0, |own| {
        own.insert_text(0, "나", None);
    });
    let pages = layouter.layout(&longer, None);
    assert_eq!(tables(&pages), [vec![], vec![(3, 0)]]);
    assert_eq!(shown(&reopened(&sample, &longer, &pages)), shown(&pages));
}

#[test]
fn 이어진_표의_밑에서_잰_차이는_앞줄보다_아래면_쓰지_않는다() {
    let mut sample = Sample::new();
    let rows = |count: usize| vec![vec![("가", vec![(0, 0)])]; count];
    let own = table(&mut sample, &rows(8));
    let sample = sample
        .stored_paragraph("가", &[(0, 0)])
        .stored_paragraph("가", &[(0, 1600)]);
    // 여덟 줄 가운데 여섯(3200~9200)이 첫 쪽에, 둘(2000)이 둘째 쪽에 있다. 빈 줄은 2000이 아니라 1500에 있다.
    let sample = holding(sample, "", 3200, own).stored_paragraph("", &[(0, 1500)]);
    let mut layouter = sample.layouter();
    let before = body(&layouter.layout(&sample.document, None));
    assert_eq!(before[1], [(3, 1500)]);
    // 표가 세 줄 늘면 빈 줄의 우리 자리는 5000이고, 500을 빼면 4500이다. 첫 쪽의 마지막 줄(3200)보다 아래다.
    let longer = edit_control(&sample.document, 2, |own| {
        let table = own.table.as_mut().unwrap();
        for row in 8..11 {
            let mut cell = table.cells[0].clone();
            cell.row = row;
            table.cells.push(cell);
            own.lists.push(own.lists[0].clone());
        }
        table.rows = 11;
    });
    let pages = layouter.layout(&longer, None);
    assert_eq!(body(&pages)[1], [(3, 5000)]);
    assert_eq!(shown(&reopened(&sample, &longer, &pages)), shown(&pages));
}

#[test]
fn 줄이_들어가지_않아_넘어갔던_표도_자리가_나면_앞_쪽에서_시작한다() {
    // 여섯 줄(9600)이 쪽을 채워 여덟 줄짜리 표가 달린 문단이 새 쪽에 있다. 앞의 세 줄을 지우면 4800부터 표의 다섯 줄이 들어가고 셋은 다음 쪽이며, 줄은 표의 나머지 밑(3000)이다. 넘어간 까닭은 줄이지 표가 아니었다.
    for shape in [0, 1] {
        let mut sample = with_widow_control();
        for at in 0..6 {
            sample = sample.stored_paragraph("가", &[(0, 1600 * at)]);
        }
        let own = table(&mut sample, &vec![vec![("가", vec![(0, 0)])]; 8]);
        let mut sample = holding(sample, "나", 8000, own);
        sample.document = edit(&sample.document, 6, |own| own.para_shape = ParaShapeId(shape));
        let mut layouter = sample.layouter();
        let pages = layouter.layout(&sample.document, None);
        assert_eq!(
            (lines_inside(&pages), body(&pages)[1].clone()),
            (vec![0, 8], vec![(6, 8000)])
        );
        let mut shorter = sample.document.clone();
        Arc::make_mut(&mut shorter.sections[0]).paragraphs.drain(..3);
        let pages = layouter.layout(&shorter, None);
        assert_eq!(lines_inside(&pages), [5, 3]);
        assert_eq!(body(&pages)[1], [(3, 3000)]);
        assert_eq!(shown(&reopened(&sample, &shorter, &pages)), shown(&pages));
    }
}

#[test]
fn 제_문단을_밀어내고_앞_쪽에_남은_고정된_그림은_다시_열어도_앞_쪽에_있다() {
    // 셋째 문단에 쪽의 1600~5000과 5000~9500을 막는 그림 둘이 달려 있다. 그림은 제 문단이 처음 놓이는 첫 쪽의 것이라, 첫 줄 밑의 글을 모두 다음 쪽으로 민다. 둘이 함께 막은 것이라 하나씩 보면 까닭을 알 수 없다.
    let mut sample = Sample::new();
    let own = [(1600, 3400), (5000, 4500)].map(|(top, height)| {
        let mut own = pinned_to_bottom(&mut sample, height, 0);
        own.frame.as_mut().unwrap().vertical = Place {
            area: Area::Page,
            offset: HwpUnit(top),
            ..Place::default()
        };
        own
    });
    for _ in 0..2 {
        sample = sample.paragraph("가");
    }
    let sample = sample.paragraph_with("나", vec![], |paragraph| {
        for own in own {
            paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
        }
    });
    let pages = typed(&sample);
    assert_eq!(tables(&pages), [vec![(2, 1600), (2, 5000)], vec![]]);
    assert_eq!(body(&pages), [vec![(0, 0)], vec![(1, 0), (2, 1600)]]);
    let again = reopened(&sample, &sample.document, &pages);
    assert_eq!((tables(&again), shown(&again)), (tables(&pages), shown(&pages)));
}

#[test]
fn 큰_앞줄보다_아래에_적힌_줄도_이_쪽에_들지_않으면_새_쪽에서_잰_것이다() {
    // 9800짜리 줄 뒤의 문단은 들어가지 않는다. 세로로 2000 떨어진, 나뉘지 않는 표(3000)만 먼저 다음 쪽의 맨 위로 넘어가고 줄은 그 밑(3000)에 적혀 있다. 줄까지 함께 넘어갔으면 표가 2000부터라 줄은 5000에 있었을 것이다.
    let mut sample = Sample::new();
    let large = tall(&mut sample, 9800);
    let mut own = table(&mut sample, &vec![vec![("가", vec![(0, 0)])]; 3]);
    own.table.as_mut().unwrap().page_break = TableBreak::None;
    own.frame.as_mut().unwrap().vertical.offset = HwpUnit(2000);
    let large_line = Line {
        height: HwpUnit(9800),
        text_height: HwpUnit(9800),
        ..line(0, 0)
    };
    let sample = sample.paragraph_with("", vec![large_line], |paragraph| {
        paragraph.insert_inline(0, Inline::Control(Arc::new(large)), None);
    });
    let sample = holding(sample, "나", 3000, own);
    let pages = sample.layout();
    assert_eq!(body(&pages), [[(0, 0)], [(1, 3000)]]);
    assert_eq!(tables(&pages)[1], [(1, 0)]);
}

#[test]
fn 글자처럼_든_큰_표의_줄도_앞_쪽에서_시작한_제_표를_따라간_것인지_안다() {
    // 앞의 네 줄 뒤(6400)에서 시작한 표는 여덟 줄 가운데 셋이 첫 쪽에, 다섯(5000)이 둘째 쪽에 있고, 4000짜리 줄은 그 밑에 적혀 있다. 표가 통째로 넘어갔으면 줄은 8000에 있었을 것이다. 줄의 아래 끝(9000)은 8000보다 밑이라 위 끝으로 보아야 한다.
    let mut sample = Sample::new();
    for at in 0..4 {
        sample = sample.stored_paragraph("가", &[(0, 1600 * at)]);
    }
    let own = table(&mut sample, &vec![vec![("가", vec![(0, 0)])]; 8]);
    let inline = tall(&mut sample, 4000);
    let large = Line {
        height: HwpUnit(4000),
        text_height: HwpUnit(4000),
        ..line(0, 5000)
    };
    let sample = sample.paragraph_with("", vec![large], |paragraph| {
        paragraph.insert_inline(0, Inline::Control(Arc::new(inline)), None);
        paragraph.insert_inline(0, Inline::Control(Arc::new(own)), None);
    });
    let pages = sample.layout();
    assert_eq!(tables(&pages)[0], [(4, 6400)]);
    assert_eq!(body(&pages)[1], [(4, 5000)]);
}

#[test]
fn 다음_글이_제_표_밑에서_시작해도_쪽_끝의_빈_줄은_앞_쪽에_있다() {
    // 9500짜리 줄 뒤의 빈 줄은 본문의 아래 끝(10000)을 지난 10100에 적혀 있고, 다음 글은 새 쪽에서 제 표(2000)의 밑에 적혀 있다. 위로 돌아갔으니 새 쪽이고, 10100은 새 쪽의 자리일 수 없다.
    let mut sample = Sample::new();
    let (large, own) = (
        tall(&mut sample, 9500),
        table(&mut sample, &vec![vec![("가", vec![(0, 0)])]; 2]),
    );
    let large_line = Line {
        height: HwpUnit(9500),
        text_height: HwpUnit(9500),
        ..line(0, 0)
    };
    let sample = sample
        .paragraph_with("", vec![large_line], |paragraph| {
            paragraph.insert_inline(0, Inline::Control(Arc::new(large)), None);
        })
        .stored_paragraph("", &[(0, 10_100)]);
    let sample = holding(sample, "나", 2000, own);
    assert_eq!(body(&sample.layout()), [vec![(0, 0), (1, 10_100)], vec![(2, 2000)]]);
}

#[test]
fn 빈_줄_감추기를_켜면_새_쪽에_있던_빈_줄도_감춘다() {
    // 여섯 줄이 쪽을 채워 빈 줄이 둘째 쪽의 맨 위에 있다. "빈 줄 감추기"를 켜면 빈 줄은 앞 쪽에 감추고 다음 글이 맨 위에 온다.
    let mut sample = Sample::new();
    for at in 0..6 {
        sample = sample.stored_paragraph("가", &[(0, 1600 * at)]);
    }
    let sample = sample
        .stored_paragraph("", &[(0, 0)])
        .stored_paragraph("나", &[(0, 1600)]);
    let mut layouter = sample.layouter();
    assert_eq!(body(&layouter.layout(&sample.document, None))[1], [(6, 0), (7, 1600)]);
    let mut hiding = sample.document.clone();
    Arc::make_mut(&mut hiding.sections[0]).setup.hide_empty_lines = true;
    let pages = layouter.layout(&hiding, None);
    assert_eq!(body(&pages)[1], [(7, 0)]);
    assert_eq!(shown(&reopened(&sample, &hiding, &pages)), shown(&pages));
}

#[test]
fn 쪽_끝에서_넘친_줄_뒤의_감춘_빈_줄은_이어_적은_것이_아니다() {
    // 한글이 9600에 둔 둘째 줄은 본문(10000)을 넘친 채 첫 쪽에 남아 있다. 그 밑(11200)의 빈 줄은 감춘 것이고 다음 글은 새 쪽의 맨 위다. 빈 줄이 아래로 이어진다고 둘째 줄까지 다시 놓으면 안 된다.
    let large = Line {
        height: HwpUnit(9000),
        text_height: HwpUnit(9000),
        ..line(0, 0)
    };
    let mut sample = Sample::new()
        .paragraph_with("가", vec![large], |_| {})
        .stored_paragraph("나", &[(0, 9600)])
        .stored_paragraph("", &[(0, 11_200)])
        .stored_paragraph("다", &[(0, 0)]);
    Arc::make_mut(&mut sample.document.sections[0]).setup.hide_empty_lines = true;
    assert_eq!(
        body(&sample.layout()),
        [vec![(0, 0), (1, 9600), (2, 11_200)], vec![(3, 0)]]
    );
}

#[test]
fn 두_쪽보다_큰_표의_뒤에_적힌_줄을_다른_프로그램의_것으로_보지_않는다() {
    // 나뉘지 않는 25000짜리 표가 달린 문단 뒤의 줄은 본문(10000)의 두 배를 넘은 자리에 적힌다. 쪽을 나누지 않고 이어 적은 문서라면 10000과 20000 사이에도 줄이 있었을 것이다. 첫 문단은 한글이 아홉 자에서 나눈 것이라, 줄을 새로 나누면 열 자가 된다.
    let mut sample = Sample::new().stored_paragraph(&hangul(12), &[(0, 0), (9, 1600)]);
    let mut own = table(&mut sample, &[vec![("", vec![(0, 0)])]]);
    let inside = own.table.as_mut().unwrap();
    (inside.cells[0].height, inside.page_break) = (HwpUnit(25_000), TableBreak::None);
    let sample = holding(sample, "가", 25_000, own);
    let starts: Vec<_> = shown(&sample.layout())[0].iter().map(|line| line.1).collect();
    assert_eq!(starts[..2], [0, 9]);
}

#[test]
fn 줄이_없는_단에서_넘어간_줄에는_배운_차이를_쓰지_않는다() {
    // 여섯 줄이 쪽을 채웠고, 단 설정을 새로 정한 일곱째 문단은 쪽 나누기로 시작해 새 쪽의 500에 적혀 있다. 쪽 나누기를 지우면 첫 쪽의 남은 자리에 새 단 묶음이 열리지만 들어가지 않아, 줄이 없는 그 단에서 넘어간다. 견줄 앞줄이 없어 다시 열면 500이 어느 쪽의 자리인지 알 수 없으므로 새 쪽의 맨 위에 둔다.
    let setting = || {
        let mut own = tall(&mut Sample::new(), 0);
        own.kind = ControlKind::Columns;
        (own.table, own.frame) = (None, None);
        own.lists.clear();
        own.setting = Some(Setting::Columns(Columns::default()));
        Arc::new(own)
    };
    let mut sample = Sample::new();
    for at in 0..6 {
        sample = sample.stored_paragraph("가", &[(0, 1600 * at)]);
    }
    let sample = sample.paragraph_with("나", vec![line(0, 500)], |paragraph| {
        paragraph.breaks.page = true;
        paragraph.insert_inline(0, Inline::Control(setting()), None);
    });
    let mut layouter = sample.layouter();
    assert_eq!(body(&layouter.layout(&sample.document, None))[1], [(6, 500)]);
    let changed = edit(&sample.document, 6, |own| own.breaks.page = false);
    let pages = layouter.layout(&changed, None);
    assert_eq!(body(&pages)[1], [(6, 0)]);
    assert_eq!(shown(&reopened(&sample, &changed, &pages)), shown(&pages));
}

/// 배치가 갈리는 길을 고루 밟는 문서: 묶음 보호와 외톨이줄 보호, 쪽을 넘는 표, 어울림 그림, 쪽 아래에 붙인 표, 각주, 단 설정, 쪽 끝의 빈 줄. 모든 문단에 저장된 줄이 있다.
fn varied(hide_empty_lines: bool, kind: ColumnKind) -> Sample {
    let shape = |change: fn(&mut ParaShape)| {
        let mut own = para_shape();
        change(&mut own);
        own
    };
    let shapes = vec![
        para_shape(),
        shape(|own| (own.keep_with_next, own.space_before) = (true, Measure::Length(HwpUnit(100)))),
        shape(|own| own.widow_orphan = true),
        shape(|own| own.keep_lines = true),
    ];
    let mut sample = Sample::with_shapes(vec![char_shape()], shapes);
    let inside = |count: usize| -> Vec<Text> { (0..count).map(|at| ("가나", vec![(0, at as i32 * 1600)])).collect() };
    let long = table(&mut sample, &[inside(9), inside(2)]);
    let (first, second) = (table(&mut sample, &[inside(1)]), table(&mut sample, &[inside(2)]));
    let (inline, pinned) = (tall(&mut sample, 3000), pinned_to_bottom(&mut sample, 2000, 0));
    let mut note = table(&mut sample, &[inside(2)]);
    (note.kind, note.table, note.frame) = (ControlKind::Note, None, None);
    note.setting = Some(Setting::Note(NoteKind::Footnote));
    let mut columns = beside(0, 0, 0);
    (columns.kind, columns.frame) = (ControlKind::Columns, None);
    columns.setting = Some(Setting::Columns(Columns {
        count: 2,
        kind,
        ..Columns::default()
    }));
    let mut add = |shape: u32, text: &str, tops: &[(usize, i32)], held: Vec<Control>| {
        let own = std::mem::replace(&mut sample, Sample::new());
        let lines = tops.iter().map(|(start, top)| line(*start, *top)).collect();
        sample = own.paragraph_with(text, lines, |paragraph| {
            paragraph.para_shape = ParaShapeId(shape);
            for held in held {
                paragraph.insert_inline(0, Inline::Control(Arc::new(held)), None);
            }
        });
    };
    let three = [(0, 0), (10, 1600), (20, 3200)];
    add(0, &hangul(25), &three, vec![]);
    add(1, "가", &[(0, 4900)], vec![]);
    add(2, &hangul(12), &[(0, 6500), (10, 8100)], vec![]);
    add(0, "", &[(0, 9700)], vec![]);
    add(0, "", &[(0, 9700)], vec![]);
    add(3, &hangul(25), &three, vec![]);
    add(0, "가", &[(0, 4200)], vec![long]);
    add(0, "", &[(0, 5800)], vec![]);
    add(2, "나", &[(0, 0)], vec![first, second]);
    add(
        0,
        &hangul(20),
        &[(0, 1600), (6, 3200), (12, 4800)],
        vec![beside(0, 4000, 3000)],
    );
    add(1, "다", &[(0, 100)], vec![inline]);
    add(3, "라", &[(0, 3700)], vec![note]);
    add(0, "마", &[(0, 5300)], vec![pinned]);
    add(0, &hangul(12), &[(0, 0), (4, 1600), (8, 3200)], vec![columns]);
    add(0, "바", &[(0, 4800)], vec![]);
    Arc::make_mut(&mut sample.document.sections[0]).setup.hide_empty_lines = hide_empty_lines;
    sample
}

/// 깨진 줄로 문서를 열고, 고치지 않고 놓고, 고쳐 놓고, 화면이 부르는 것을 모두 불러 본다.
fn survives(sample: &Sample, stored: StoredLayout) {
    let mut layouter = Layouter::new(stored, fonts());
    let changed = edit(&sample.document, 2, |own| {
        own.insert_text(1, &hangul(10), None);
    });
    for document in [&sample.document, &changed] {
        let pages = layouter.layout(document, None);
        for (index, page) in pages.iter().enumerate() {
            page.scene();
            pages.hit(index, 5000.0, 5000.0);
        }
        let last = document.sections[0].paragraphs.len() - 1;
        pages.areas(&(at(0, 0)..at(last, 1)));
    }
}

#[test]
fn 줄_정보가_깨진_파일로도_죽지_않는다() {
    const ENDS: [i32; 6] = [i32::MIN, i32::MIN + 1, -1, 0, i32::MAX - 1, i32::MAX];
    let set = |line: &mut Line, field: usize, value: i32| {
        let own = [
            &mut line.top,
            &mut line.height,
            &mut line.text_height,
            &mut line.baseline,
            &mut line.spacing,
            &mut line.left,
            &mut line.width,
        ];
        *own.into_iter().nth(field).unwrap() = HwpUnit(value);
    };
    for (hides, kind) in [(false, ColumnKind::Normal), (true, ColumnKind::Balanced)] {
        let sample = varied(hides, kind);
        let whole = sample.stored_layout();
        survives(&sample, whole.clone());
        let mut tokens: Vec<_> = whole.lines.keys().copied().collect();
        tokens.sort_unstable_by_key(|token| format!("{token:?}"));
        let with = |change: &dyn Fn(usize, &mut Vec<Line>)| {
            let mut stored = whole.clone();
            for (order, token) in tokens.iter().enumerate() {
                let mut lines = whole.lines[token].to_vec();
                change(order, &mut lines);
                stored.lines.insert(*token, lines.into());
            }
            survives(&sample, stored);
        };
        // 값 하나를 문서 전체에서, 그리고 문단 하나에서만 끝 값과 음수로 바꾼다.
        for (field, value) in (0..7).flat_map(|field| ENDS.map(|value| (field, value))) {
            with(&|_, lines| lines.iter_mut().for_each(|line| set(line, field, value)));
            // 문단 하나씩은 양 끝 값만 본다.
            let alone = if matches!(value, i32::MIN | i32::MAX) {
                tokens.len()
            } else {
                0
            };
            for only in 0..alone {
                with(&|order, lines| {
                    if order == only {
                        lines.iter_mut().for_each(|line| set(line, field, value));
                    }
                });
            }
        }
        // 줄이 하나도 없거나, 차례가 뒤집혔거나, 글보다 뒤에서 시작한다.
        let broken: [fn(&mut Vec<Line>); 7] = [
            Vec::clear,
            |lines| lines.reverse(),
            |lines| lines[1..].reverse(),
            |lines| lines[1..].iter_mut().for_each(|line| line.start += 99),
            |lines| lines.iter_mut().for_each(|line| line.start = 0),
            |lines| lines.iter_mut().for_each(|line| line.start += 7),
            |lines| lines[0].start = usize::MAX,
        ];
        for change in broken {
            with(&|_, lines| change(lines));
            for only in 0..tokens.len() {
                with(&|order, lines| {
                    if order == only {
                        change(lines);
                    }
                });
            }
        }
        // 여러 값이 함께 깨진 것. 같은 씨앗이라 늘 같은 문서다.
        let seed = std::cell::Cell::new(1u64);
        let roll = |count: usize| {
            seed.set(seed.get().wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1));
            (seed.get() >> 33) as usize % count
        };
        for _ in 0..200 {
            with(&|_, lines| {
                for line in lines {
                    if roll(3) == 0 {
                        set(line, roll(7), ENDS[roll(ENDS.len())]);
                    }
                }
            });
        }
    }
}
