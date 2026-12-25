//! 원칙 1과 2: 저장된 줄은 입력이 같을 때만 쓰는 캐시이고, 쪽 배치는 저장값에 차이를 더한 것이다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_geom::unit::HwpUnit;
use doocom_layout::{Composing, Layouter, Pages, Spot};
use doocom_model::{
    document::{Document, Section},
    paragraph::{Control, ControlKind, Inline, Paragraph},
    source_token::SourceTokens,
    stored_layout::{Line, StoredLayout},
    style::{LineSpacing, Measure, ParaShape, ParaShapeId},
};
use std::{collections::HashMap, sync::Arc};

/// 한글의 배치가 우리 계산과 조금 다른 문서. 첫 문단은 9자에서 나뉘고(우리는 10자), 문단 사이가 1607이다(우리는 1600).
fn disagreeing() -> Sample {
    Sample::new()
        .stored_paragraph(&hangul(12), &[(0, 0), (9, 1600)])
        .stored_paragraph("둘째", &[(0, 3207)])
        .stored_paragraph("셋째", &[(0, 4814)])
        .stored_paragraph("넷째", &[(0, 0)])
        .stored_paragraph("다섯째", &[(0, 1607)])
}

const ORIGINAL: [&[(usize, usize, i32)]; 2] = [
    &[(0, 0, 0), (0, 9, 1600), (1, 0, 3207), (2, 0, 4814)],
    &[(3, 0, 0), (4, 0, 1607)],
];

#[test]
fn 고치지_않은_문서는_저장된_배치_그대로다() {
    let sample = disagreeing();
    let pages = sample.layout();
    assert_eq!(places(&pages), ORIGINAL);
    assert_eq!(pages.iter().next().unwrap().lines()[0].line.baseline, HwpUnit(777));
    let settled = pages.settled();
    let stored = sample
        .document
        .paragraphs()
        .map(|(path, _)| settled.lines[&path].to_vec());
    assert_eq!(stored.map(|lines| lines.len()).collect::<Vec<_>>(), [2, 1, 1, 1, 1]);
}

#[test]
fn 넣었다_지우면_저장된_배치로_돌아온다() {
    let sample = disagreeing();
    let mut layouter = sample.layouter();
    let inserted = edit(&sample.document, 0, |p| {
        p.insert_text(3, "가가가가가가가가가가", None);
    });
    assert_ne!(places(&layouter.layout(&inserted, None)), ORIGINAL);
    let removed = edit(&inserted, 0, |p| p.remove(3..13));
    assert_eq!(places(&layouter.layout(&removed, None)), ORIGINAL);
}

#[test]
fn 줄이_늘면_뒤_문단은_저장된_간격을_지키며_밀린다() {
    let sample = disagreeing();
    // 22자는 우리 계산으로 세 줄이다. 뒤 문단은 한 줄(1600)만큼만 밀리고 7의 어긋남은 그대로 남는다.
    let longer = edit(&sample.document, 0, |p| {
        p.insert_text(12, &hangul(10), None);
    });
    let expected: [&[(usize, usize, i32)]; 2] = [
        &[(0, 0, 0), (0, 10, 1600), (0, 20, 3200), (1, 0, 4807), (2, 0, 6414)],
        &[(3, 0, 0), (4, 0, 1607)],
    ];
    assert_eq!(places(&sample.layouter().layout(&longer, None)), expected);
}

#[test]
fn 줄_수가_그대로면_뒤는_움직이지_않는다() {
    let sample = disagreeing();
    let same_height = edit(&sample.document, 1, |p| {
        p.insert_text(2, "글", None);
    });
    assert_eq!(places(&sample.layouter().layout(&same_height, None)), ORIGINAL);
}

/// 6줄이 꽉 찬 첫 쪽과 두 줄이 있는 둘째 쪽
fn full_page() -> Sample {
    let mut sample = Sample::new();
    for i in 0..6 {
        sample = sample.stored_paragraph("가", &[(0, 1600 * i)]);
    }
    sample
        .stored_paragraph("가", &[(0, 0)])
        .stored_paragraph("가", &[(0, 1600)])
}

#[test]
fn 넘친_줄은_다음_쪽으로_가고_빈_자리가_나면_당겨진다() {
    let sample = full_page();
    let longer = edit(&sample.document, 0, |p| {
        p.insert_text(1, &hangul(10), None);
    });
    let pushed = places(&sample.layouter().layout(&longer, None));
    assert_eq!(pushed[0].last(), Some(&(4, 0, 8000)));
    assert_eq!(pushed[1], [(5, 0, 0), (6, 0, 1600), (7, 0, 3200)]);

    let mut shorter = sample.document.clone();
    Arc::make_mut(&mut shorter.sections[0]).paragraphs.remove(0);
    let pulled = places(&sample.layouter().layout(&shorter, None));
    assert_eq!(pulled[0].last(), Some(&(5, 0, 8000)));
    assert_eq!(pulled[1], [(6, 0, 0)]);
}

#[test]
fn 한글이_우리보다_많이_넣은_쪽도_그대로_둔다() {
    // 우리 계산으로는 9600에서 시작하는 줄이 본문(10000)을 넘지만 한글은 넣었다.
    let sample = Sample::new()
        .stored_paragraph(
            &hangul(70),
            &[
                (0, 0),
                (10, 1600),
                (20, 3200),
                (30, 4800),
                (40, 6400),
                (50, 8000),
                (60, 9600),
            ],
        )
        .stored_paragraph("뒤", &[(0, 0)]);
    let changed = edit(&sample.document, 1, |p| {
        p.insert_text(0, "가", None);
    });
    for document in [&sample.document, &changed] {
        assert_eq!(
            places(&sample.layouter().layout(document, None))
                .iter()
                .map(Vec::len)
                .collect::<Vec<_>>(),
            [7, 1]
        );
    }
}

#[test]
fn 쪽_나누기가_있는_문단은_새_쪽에서_시작한다() {
    let sample = Sample::new()
        .paragraph("가")
        .paragraph_with("나", vec![], |p| p.breaks.page = true);
    assert_eq!(places(&sample.layout()), [[(0, 0, 0)], [(1, 0, 0)]]);
}

#[test]
fn 믿을_수_없는_저장_줄은_쓰지_않는다() {
    let zero_height = Line {
        height: HwpUnit(0),
        ..stored_line()
    };
    for (text, line, count) in [("가", zero_height, 1), (&hangul(25), stored_line(), 3)] {
        let sample = Sample::new().paragraph_with(text, vec![line], |_| {});
        let pages = sample.layout();
        let first = pages.iter().next().unwrap();
        assert_eq!(
            (first.lines().len(), first.lines()[0].line.baseline),
            (count, HwpUnit(850)),
            "우리 계산이어야 한다"
        );
        // 손대지 않은 문단이므로 파일에 있던 것을 우리 계산으로 바꿔 적지 않는다.
        assert!(pages.settled().lines.is_empty());
    }
}

/// 줄 정보가 없는 문단은 글이 바뀐 것이고, 한글은 거기서부터 다시 조판한다(`issue6535/36339092`의 PDF). 가운데 문단은 우리 계산으로 1600을 쓴다.
#[test]
fn 줄_정보가_없는_문단_뒤의_자리는_이어_놓은_자리와_같을_때만_믿는다() {
    let sample = |third: i32| {
        Sample::new()
            .stored_paragraph("첫째", &[(0, 0)])
            .paragraph("모름")
            .stored_paragraph("셋째", &[(0, third)])
            .stored_paragraph("넷째", &[(0, third + 1607)])
    };
    // 2000을 쓰던 글이 바뀌었다. 뒤의 3600과 5207은 바뀌기 전의 자리다.
    let stale = sample(3600);
    let untouched = stale.layout();
    assert_eq!(
        places(&untouched),
        [[(0, 0, 0), (1, 0, 1600), (2, 0, 3200), (3, 0, 4800)]]
    );
    assert_eq!(
        untouched.settled().lines.len(),
        3,
        "몰랐던 문단에는 줄 정보를 지어내지 않는다"
    );
    // 3200이면 바뀐 뒤에 조판한 것이므로 그 뒤의 어긋남(7)도 지킨다.
    let fresh = sample(3200);
    let mut layouter = fresh.layouter();
    assert_eq!(
        places(&layouter.layout(&fresh.document, None)),
        [[(0, 0, 0), (1, 0, 1600), (2, 0, 3200), (3, 0, 4807)]]
    );
    let longer = edit(&fresh.document, 0, |p| {
        p.insert_text(2, &hangul(10), None);
    });
    assert_eq!(
        places(&layouter.layout(&longer, None)),
        [[(0, 0, 0), (0, 10, 1600), (1, 0, 3200), (2, 0, 4800), (3, 0, 6407)]]
    );
}

#[test]
fn 본문_너비가_바뀌면_저장된_줄을_쓰지_않는다() {
    let sample = disagreeing();
    let mut narrower = sample.document.clone();
    let section: &mut Section = Arc::make_mut(&mut narrower.sections[0]);
    section.page.right = HwpUnit(6000);
    let pages = sample.layouter().layout(&narrower, None);
    assert_eq!(places(&pages)[0][..3], [(0, 0, 0), (0, 5, 1600), (0, 10, 3200)]);
}

#[test]
fn 조합_중인_글자는_뒤_글자를_밀지만_문서와_배치를_남기지_않는다() {
    let sample = disagreeing();
    let mut layouter = sample.layouter();
    let composing = Composing {
        at: at(1, 1),
        text: "한".into(),
        shape: None,
    };
    let pages = layouter.layout(&sample.document, Some(&composing));
    let text: String = pages
        .iter()
        .next()
        .unwrap()
        .glyphs()
        .iter()
        .skip(12)
        .take(3)
        .map(|g| g.character)
        .collect();
    assert_eq!(text, "둘한째");
    assert_eq!(places(&layouter.layout(&sample.document, None)), ORIGINAL);
}

fn spot(paragraph: usize, offset: usize) -> Spot {
    Spot {
        position: at(paragraph, offset),
        line_end: false,
    }
}

#[test]
fn 높이가_같은_줄은_누른_쪽의_것을_고른다() {
    // 그림 양옆으로 나뉜 줄: 왼쪽에 두 글자, 오른쪽에 두 글자, 다음 줄에 나머지
    let beside = |start, top, left, width| Line {
        start,
        top: HwpUnit(top),
        left: HwpUnit(left),
        width: HwpUnit(width),
        ..stored_line()
    };
    let lines = vec![
        beside(0, 0, 0, 2000),
        beside(2, 0, 7000, 2000),
        beside(4, 1600, 0, 10000),
    ];
    let pages = Sample::new().paragraph_with(&hangul(6), lines, |_| {}).layout();
    // 본문은 (1000, 2000)에서 시작한다.
    assert_eq!(pages.hit(0, 2100.0, 2100.0), Some(spot(0, 1)));
    assert_eq!(pages.hit(0, 9100.0, 2100.0), Some(spot(0, 3)));
    assert_eq!(pages.hit(0, 7000.0, 2100.0), Some(spot(0, 2)));
    assert_eq!(pages.caret(&spot(0, 2)).unwrap().x, 8000.0);
}

#[test]
fn 커서의_자리와_누른_자리가_서로_맞는다() {
    let sample = disagreeing();
    let pages = sample.layout();
    // 첫 문단 둘째 줄(9번째 글자부터)의 두 글자 뒤. 본문은 (1000, 2000)에서 시작한다.
    let caret = pages.caret(&spot(0, 11)).unwrap();
    assert_eq!(
        (caret.page, caret.x, caret.top, caret.height),
        (0, 3000.0, 3600.0, 1000.0)
    );
    assert_eq!(pages.hit(0, 3000.0, 4000.0), Some(spot(0, 11)));
    // 글자의 앞 절반은 앞에, 뒤 절반은 뒤에 놓는다.
    assert_eq!(pages.hit(0, 1400.0, 2100.0), Some(spot(0, 0)));
    assert_eq!(pages.hit(0, 1600.0, 2100.0), Some(spot(0, 1)));
    // 줄 끝 너머는 그 줄의 끝이다. 글자 자리로는 다음 줄의 처음과 같지만 앞줄에 보인다.
    let line_end = Spot {
        line_end: true,
        ..spot(0, 9)
    };
    assert_eq!(pages.hit(0, 99999.0, 2100.0), Some(line_end.clone()));
    let place = |spot: &Spot| pages.caret(spot).map(|caret| (caret.x, caret.top));
    assert_eq!(place(&line_end), Some((10000.0, 2000.0)));
    assert_eq!(place(&spot(0, 9)), Some((1000.0, 3600.0)));
    // 글 아래는 마지막 줄이다.
    assert_eq!(pages.hit(1, 1000.0, 99999.0), Some(spot(4, 0)));
    for page in 0..2 {
        assert!(pages.hit(page, -5.0, -5.0).is_some());
    }
    for (paragraph, length) in [(0, 12), (1, 2), (4, 3)] {
        for offset in 0..=length {
            let caret = pages.caret(&spot(paragraph, offset)).unwrap();
            assert_eq!(
                pages.hit(caret.page, caret.x, caret.top + 1.0),
                Some(spot(paragraph, offset))
            );
        }
    }
}

#[test]
fn 커서는_보충_문자의_가운데에_서지_않는다() {
    let pages = Sample::new().paragraph("가😀나").layout();
    // 시험용 글꼴에 없는 글자는 전각(1000)으로 본다.
    assert_eq!(pages.caret(&spot(0, 3)).unwrap().x, 3000.0);
    assert_eq!(pages.hit(0, 2100.0, 2100.0), Some(spot(0, 1)));
    assert_eq!(pages.hit(0, 2900.0, 2100.0), Some(spot(0, 3)));
}

#[test]
fn 선택한_범위는_줄마다_네모_하나로_덮는다() {
    let pages = disagreeing().layout();
    // 첫 문단 둘째 줄의 두 번째 글자부터 셋째 문단의 첫 글자까지. 본문은 (1000, 2000)에서 시작한다.
    let areas = pages.areas(&(at(0, 10)..at(2, 1)));
    let rows: Vec<_> = areas.iter().map(|a| (a.page, a.x, a.top, a.width)).collect();
    // 문단 끝까지 고른 줄에는 끝 표시의 폭(줄 높이의 1/4)이 붙는다.
    assert_eq!(
        rows,
        [
            (0, 2000.0, 3600.0, 2250.0),
            (0, 1000.0, 5207.0, 2250.0),
            (0, 1000.0, 6814.0, 1000.0)
        ]
    );
    assert!(pages.areas(&(at(1, 1)..at(1, 1))).is_empty());
}

#[test]
fn 네모는_부탁한_쪽의_것만_준다() {
    let mut sample = Sample::new();
    for _ in 0..40 {
        sample = sample.paragraph("가나다");
    }
    let pages = sample.layout();
    let (count, whole) = (pages.iter().len(), at(0, 1)..at(39, 2));
    assert!(count > 2, "{count}");
    let each: Vec<_> = (0..count).map(|page| pages.areas_on(&whole, page..page + 1)).collect();
    for (page, own) in each.iter().enumerate() {
        assert!(!own.is_empty() && own.iter().all(|area| area.page == page));
    }
    assert_eq!(each.concat(), pages.areas(&whole));
}

/// 저장할 줄 정보로 다시 열었을 때의 쪽 나눔. 저장하고 다시 연 것과 같다.
fn reopened(document: &Document, pages: &Pages) -> Vec<Vec<(usize, usize, i32)>> {
    let mut document = document.clone();
    let mut tokens = SourceTokens::new();
    let mut lines = HashMap::new();
    let section = Arc::make_mut(&mut document.sections[0]);
    for (index, paragraph) in section.paragraphs.iter_mut().enumerate() {
        let token = tokens.issue();
        Arc::make_mut(paragraph).source = Some(token);
        if let Some(settled) = pages.settled().lines.get(&at(index, 0).path) {
            lines.insert(token, settled.clone());
        }
    }
    section.source = Some(tokens.issue());
    let stored = StoredLayout {
        opened: document.clone(),
        lines,
    };
    places(&Layouter::new(stored, fonts()).layout(&document, None))
}

fn split(document: &Document, index: usize, at: usize) -> Document {
    let mut document = document.clone();
    let section = Arc::make_mut(&mut document.sections[0]);
    let tail = {
        let paragraph = Arc::make_mut(&mut section.paragraphs[index]);
        paragraph.split_off(at.min(paragraph.len()))
    };
    section.paragraphs.insert(index + 1, Arc::new(tail));
    document
}

#[test]
fn 한_문단_안에서_같은_자리로_시작하는_줄은_새_쪽이다() {
    // 쪽마다 한 줄씩 들어가는 큰 글자. 두 줄 모두 쪽의 맨 위에 있다.
    let large = |start| Line {
        start,
        height: HwpUnit(9000),
        text_height: HwpUnit(9000),
        ..stored_line()
    };
    let pages = Sample::new()
        .paragraph_with(&hangul(20), vec![large(0), large(10)], |_| {})
        .layout();
    assert_eq!(places(&pages), [vec![(0, 0, 0)], vec![(0, 10, 0)]]);
    // 쪽 중간에서 같은 높이로 겹친 줄은 새 쪽이 아니다.
    let overlapping = Sample::new().stored_paragraph(&hangul(20), &[(0, 3200), (10, 3200)]);
    assert_eq!(places(&overlapping.layout()), [vec![(0, 0, 3200), (0, 10, 3200)]]);
    // 너비를 0으로 적은 줄도 마찬가지다.
    let narrow = |start| Line {
        start,
        width: HwpUnit(0),
        ..large(start)
    };
    let pages = Sample::new()
        .paragraph_with("가나", vec![narrow(0), narrow(1)], |_| {})
        .layout();
    assert_eq!(pages.iter().len(), 2);
    // 들여 쓴 문단이 새 쪽에서 시작한 것이지, 앞줄 옆에 놓인 것이 아니다.
    let indented = Line {
        left: HwpUnit(500),
        width: HwpUnit(9500),
        ..large(0)
    };
    let pages = Sample::new()
        .paragraph_with("가나", vec![large(0)], |_| {})
        .paragraph_with("다라", vec![indented], |_| {})
        .layout();
    assert_eq!(places(&pages), [vec![(0, 0, 0)], vec![(1, 0, 0)]]);
}

#[test]
fn 자리를_적지_않은_줄은_우리_규칙으로_놓는다() {
    // 다른 프로그램은 줄마다 위치를 0으로 적거나, 쪽을 나누지 않고 끝없이 이어 적는다. 한글은 둘 다 다시 조판한다.
    let filled_with = |top: fn(i32) -> i32| {
        let sample = (0..8).fold(Sample::new(), |sample, index| {
            sample.stored_paragraph("가나", &[(0, top(index))])
        });
        let of_page = |page: &Vec<(usize, usize, i32)>| page.iter().map(|line| line.2).collect::<Vec<_>>();
        places(&sample.layout()).iter().map(of_page).collect::<Vec<_>>()
    };
    let expected = [vec![0, 1600, 3200, 4800, 6400, 8000], vec![0, 1600]];
    assert_eq!(filled_with(|_| 0), expected);
    assert_eq!(filled_with(|index| index * 1600), expected);
}

/// 6줄이 꽉 찬 쪽 뒤에, 쪽을 나누지 않고 이어 적은 문단들이 온다.
fn running_on(rest: &[(&str, i32)]) -> Sample {
    let full = (0..6).fold(Sample::new(), |sample, i| {
        sample.stored_paragraph("가", &[(0, 1600 * i)])
    });
    rest.iter()
        .fold(full, |sample, (text, top)| sample.stored_paragraph(text, &[(0, *top)]))
}

#[test]
fn 이어_적은_줄의_다음_줄은_새_쪽에서_잰_자리다() {
    // 일곱째 문단은 본문(10000)보다 아래에 적혀 있어 새 쪽으로 간다. 그다음의 1600은 그 쪽에서 잰 것이지 또 새 쪽이 아니다.
    let sample = running_on(&[("나", 10_400), ("다", 1600), ("라", 3200)]);
    let expected = [(6, 0, 0), (7, 0, 1600), (8, 0, 3200)];
    let pages = places(&sample.layout());
    assert_eq!((pages.len(), &pages[1][..]), (2, &expected[..]));
}

#[test]
fn 쪽_끝에서_넘친_빈_문단은_앞_쪽에_남는다() {
    let sample = running_on(&[("", 10_400), ("", 10_400), ("다", 0)]);
    let pages = places(&sample.layout());
    assert_eq!(pages.iter().map(Vec::len).collect::<Vec<_>>(), [8, 1]);
}

#[test]
fn 다시_놓은_문서도_고치지_않으면_파일의_줄_정보를_그대로_둔다() {
    let sample = (0..8).fold(Sample::new(), |sample, _| sample.stored_paragraph("가나", &[(0, 0)]));
    let mut layouter = sample.layouter();
    let tops = |pages: &Pages| -> Vec<i32> {
        (0..8)
            .map(|index| pages.settled().lines[&at(index, 0).path][0].top.0)
            .collect()
    };
    assert_eq!(tops(&layouter.layout(&sample.document, None)), [0; 8]);
    // 한 문단이라도 고치면 모두 새 자리로 적는다. 0과 새 자리가 섞이면 다시 열 때 쪽이 달라진다.
    let edited = edit(&sample.document, 3, |p| {
        p.insert_text(0, "글", None);
    });
    let pages = layouter.layout(&edited, None);
    assert_eq!(tops(&pages), [0, 1600, 3200, 4800, 6400, 8000, 0, 1600]);
    assert_eq!(places(&pages), reopened(&edited, &pages));
}

#[test]
fn 고쳐서_저장한_것을_다시_열어도_쪽이_같다() {
    let one = |sample: Sample, top: i32| sample.stored_paragraph("가나", &[(0, top)]);
    let tops = |tops: &[i32]| tops.iter().fold(Sample::new(), |sample, top| one(sample, *top));
    let samples = [
        // 마지막 문단은 새 쪽인데 맨 위가 아니라 3200에 놓였다. 앞 쪽이 짧아지면 그 자리는 이어진 줄로 읽힌다.
        tops(&[0, 1600, 3200, 4800, 6400, 3200]),
        // 줄 정보가 없는 문단이 있고, 마지막 쪽에는 본문(10000)을 넘어 놓인 줄이 있다.
        one(one(tops(&[0, 1600, 3200, 4800, 6400]).paragraph("가나"), 0), 10000),
    ];
    for sample in samples {
        let mut layouter = sample.layouter();
        layouter.layout(&sample.document, None);
        for index in 0..sample.document.sections[0].paragraphs.len() {
            let once = split(&sample.document, index, 0);
            let twice = split(&once, index, 0);
            for edited in [once, twice] {
                let pages = layouter.layout(&edited, None);
                assert_eq!(places(&pages), reopened(&edited, &pages), "{index}번 문단을 나눴다");
            }
        }
    }
}

#[test]
fn 앞줄이_작아져도_다음_줄이_그_위로_올라가지_않는다() {
    // 첫 줄은 높이가 9000으로 적혀 있는데 다음 문단은 1500에 놓였다. 첫 문단을 고치면 우리 계산으로 높이가 1000이 된다.
    let tall = Line {
        height: HwpUnit(9000),
        ..stored_line()
    };
    let sample = Sample::new()
        .paragraph_with("가", vec![tall], |_| {})
        .stored_paragraph("나", &[(0, 1500)]);
    let mut layouter = sample.layouter();
    let edited = edit(&sample.document, 0, |p| {
        p.insert_text(1, "다", None);
    });
    let pages = layouter.layout(&edited, None);
    assert_eq!(places(&pages), [[(0, 0, 0), (1, 0, 1500)]]);
}

#[test]
fn 줄_간격이_없는_문단을_나눠도_쪽이_늘지_않는다() {
    let tight = ParaShape {
        line_spacing: LineSpacing::Percent(0),
        ..para_shape()
    };
    let sample = Sample::with_shapes(vec![char_shape()], vec![tight]).stored_paragraph("가나", &[(0, 0)]);
    let mut layouter = sample.layouter();
    let edited = split(&sample.document, 0, 0);
    let pages = layouter.layout(&edited, None);
    assert_eq!(places(&pages), [[(0, 0, 0), (1, 0, 0)]]);
    assert_eq!(reopened(&edited, &pages), places(&pages));
}

/// 문단 끝에서 Enter를 치고 "새"를 넣은 문서
fn with_new_paragraph(document: &Document, after: usize) -> Document {
    let mut document = split(document, after, usize::MAX);
    let section = Arc::make_mut(&mut document.sections[0]);
    Arc::make_mut(&mut section.paragraphs[after + 1]).insert_text(0, "새", None);
    document
}

#[test]
fn 이웃하던_두_문단_사이에_문단이_끼어도_저장된_간격과_쪽_나눔이_남는다() {
    // 문단 사이가 보통 1600인데 0과 1 사이는 5000(사이에 표가 놓인 자리), 2와 3 사이는 넘치지 않는데도 쪽이 바뀐다.
    let table = Control {
        kind: ControlKind::Table,
        pair: None,
        source: None,
        lists: vec![],
        table: None,
        frame: None,
        object: None,
        setting: None,
    };
    let anchored = |p: &mut Paragraph| p.insert_inline(0, Inline::Control(Arc::new(table.clone())), None);
    // 표가 앞 문단에 달렸으면 새 문단은 표 아래로 가고, 뒤 문단에 달렸으면 새 문단은 표 위에 남는다.
    for (on_first, new_top) in [(true, 5000), (false, 1600)] {
        let line = |top| Line {
            top: HwpUnit(top),
            ..stored_line()
        };
        let sample = Sample::new()
            .paragraph_with("가", vec![line(0)], |p| {
                if on_first {
                    anchored(p)
                }
            })
            .paragraph_with("나", vec![line(5000)], |p| {
                if !on_first {
                    anchored(p)
                }
            })
            .stored_paragraph("다", &[(0, 6600)])
            .stored_paragraph("라", &[(0, 0)]);
        let mut layouter = sample.layouter();
        let mut places_with = |after| places(&layouter.layout(&with_new_paragraph(&sample.document, after), None));
        let first = places_with(0);
        assert_eq!(
            first[0].iter().map(|line| line.2).collect::<Vec<_>>(),
            [0, new_top, 6600, 8200]
        );
        assert_eq!(first[1], [(4, 0, 0)]);
        // 쪽이 바뀌는 자리에 끼면 새 문단은 앞 쪽에 남고, 뒤 문단은 여전히 새 쪽에서 시작한다.
        let last = places_with(2);
        assert_eq!(
            last[0].iter().map(|line| line.2).collect::<Vec<_>>(),
            [0, 5000, 6600, 8200]
        );
        assert_eq!(last[1], [(4, 0, 0)]);
    }
}

#[test]
fn 앞_문단과_같은_높이의_문단은_개체를_거느릴_때만_새_쪽이다() {
    let line = |top| Line {
        top: HwpUnit(top),
        ..stored_line()
    };
    let table = Control {
        kind: ControlKind::Table,
        pair: None,
        source: None,
        lists: vec![],
        table: None,
        frame: None,
        object: None,
        setting: None,
    };
    let anchored = |p: &mut Paragraph| p.insert_inline(0, Inline::Control(Arc::new(table.clone())), None);
    // 쪽 끝에서 넘치는 빈 문단을 한글은 앞 문단과 같은 자리에 적는다.
    let hanging = Sample::new()
        .paragraph_with("가", vec![line(9000)], |_| {})
        .paragraph_with("", vec![line(9000)], |_| {});
    assert_eq!(hanging.layout().iter().len(), 1);
    // 쪽마다 표 하나가 달린 문단이 같은 높이에 있는 문서가 있다.
    let forms = Sample::new()
        .paragraph_with("", vec![line(9000)], anchored)
        .paragraph_with("", vec![line(9000)], anchored);
    let mut layouter = forms.layouter();
    assert_eq!(layouter.layout(&forms.document, None).iter().len(), 2);
}

#[test]
fn 좁은_문단_뒤에_깊이_들여_쓴_문단이_새_쪽이면_새_쪽이다() {
    // 앞 문단은 왼쪽 4000까지만 쓰고, 뒤 문단은 4000부터 쓴다. 한 문단의 줄이었으면 그림 양옆으로 나뉜 것으로 볼 자리다.
    let half = |left| Line {
        left: HwpUnit(left),
        width: HwpUnit(4000),
        height: HwpUnit(9000),
        text_height: HwpUnit(9000),
        ..stored_line()
    };
    let separate = Sample::new()
        .paragraph_with("가", vec![half(0)], |_| {})
        .paragraph_with("나", vec![half(4000)], |_| {});
    assert_eq!(separate.layout().iter().len(), 2);
    let mut second = half(4000);
    second.start = 1;
    let beside = Sample::new().paragraph_with("가나", vec![half(0), second], |_| {});
    assert_eq!(beside.layout().iter().len(), 1);
}

#[test]
fn 구역_끝의_빈_줄은_뒤에_구역이_있으면_빈_쪽을_만들지_않는다() {
    let pages = |followed: bool, hides: bool| {
        let six = (0..6).fold(Sample::new(), |sample, line| {
            sample.stored_paragraph("가", &[(0, line * 1600)])
        });
        // 한글은 구역 끝의 빈 문단이 본문의 아래 끝(10000)을 넘어도 그 쪽에 이어 적었다.
        let mut sample = six.stored_paragraph("", &[(0, 10_200)]);
        Arc::make_mut(&mut sample.document.sections[0]).setup.hide_empty_lines = hides;
        if followed {
            let next = sample.document.sections[0].clone();
            sample.document.sections.push(next);
            Arc::make_mut(&mut sample.document.sections[1]).paragraphs.truncate(1);
        }
        sample.layout().iter().len()
    };
    // 뒤의 구역은 한 쪽이다. 문서의 끝에 있는 빈 문단은 새 쪽으로 간다.
    assert_eq!((pages(true, false), pages(false, false)), (2, 2));
    // "빈 줄 감추기"가 켜져 있으면 문서의 끝에서도 그 쪽에 남는다.
    assert_eq!(pages(false, true), 1);
}

#[test]
fn 쪽을_넘쳐_겹쳐_적힌_빈_줄들은_그_쪽에_남는다() {
    let six = (0..6).fold(Sample::new(), |sample, line| {
        sample.stored_paragraph("가", &[(0, line * 1600)])
    });
    // 여섯째 줄까지 9600이고 본문은 10000이다. 빈 문단 둘이 9600에 겹쳐 적히고 다음 글이 새 쪽에서 시작한다.
    let pages = six
        .stored_paragraph("", &[(0, 9600)])
        .stored_paragraph("", &[(0, 9600)])
        .stored_paragraph("나", &[(0, 0)])
        .layout();
    let counts: Vec<_> = pages.iter().map(|page| page.lines().len()).collect();
    assert_eq!(counts, [8, 1]);
}

/// 둘째 문단 모양은 위 간격이 `before`다.
fn with_space_before(before: i32) -> Sample {
    let spaced = ParaShape {
        space_before: Measure::Length(HwpUnit(before)),
        ..para_shape()
    };
    Sample::with_shapes(vec![char_shape()], vec![para_shape(), spaced])
}

fn spaced(sample: Sample, text: &str, top: i32) -> Sample {
    let line = Line {
        top: HwpUnit(top),
        ..stored_line()
    };
    sample.paragraph_with(text, vec![line], |paragraph| paragraph.para_shape = ParaShapeId(1))
}

#[test]
fn 위_간격이_다른_빈_문단들이_쪽_끝에_겹쳐_적혀도_그_쪽에_남는다() {
    // 여섯 줄 밑(9600)의 빈 문단은 본문(10000)을 넘친다. 간격을 뺀 자리가 같으면 겹친 것이고, 다음 글은 새 쪽의 맨 위다.
    let six = || {
        (0..6).fold(with_space_before(500), |own, at| {
            own.stored_paragraph("가", &[(0, 1600 * at)])
        })
    };
    let higher_first = spaced(six().stored_paragraph("", &[(0, 9600)]), "", 10_100);
    let lower_first = spaced(six(), "", 10_100).stored_paragraph("", &[(0, 9600)]);
    for sample in [higher_first, lower_first] {
        let pages = places(&sample.stored_paragraph("나", &[(0, 0)]).layout());
        assert_eq!(pages.iter().map(Vec::len).collect::<Vec<_>>(), [8, 1]);
    }
}

#[test]
fn 위_간격이_있는_문단이_둘_다_쪽의_맨_위에_있으면_새_쪽이다() {
    let sample = spaced(spaced(with_space_before(300), "가", 300), "나", 300);
    assert_eq!(places(&sample.layout()), [[(0, 0, 300)], [(1, 0, 300)]]);
}

#[test]
fn 새_쪽에서_잰_차이는_앞_쪽으로_당겨지면_쓰지_않는다() {
    let six = (0..6).fold(Sample::new(), |sample, line| {
        sample.stored_paragraph("가", &[(0, line * 1600)])
    });
    // 일곱째 문단은 둘째 쪽의 3000에 있다.
    let sample = six.stored_paragraph("나", &[(0, 3000)]);
    let mut layouter = sample.layouter();
    assert_eq!(places(&layouter.layout(&sample.document, None))[1], [(6, 0, 3000)]);
    let mut shorter = sample.document.clone();
    Arc::make_mut(&mut shorter.sections[0]).paragraphs.drain(..2);
    assert_eq!(
        places(&layouter.layout(&shorter, None)),
        [[(0, 0, 0), (1, 0, 1600), (2, 0, 3200), (3, 0, 4800), (4, 0, 6400)]]
    );
}

#[test]
fn 밀려난_줄을_쪽의_아래_끝_너머에_두지_않는다() {
    // 둘째 문단은 우리 계산(1600)보다 6900 아래에 있다. 한 줄 밀리면 10100이라 본문(10000)을 넘는다.
    let sample = Sample::new()
        .stored_paragraph("가", &[(0, 0)])
        .stored_paragraph("나", &[(0, 8500)]);
    let longer = edit(&sample.document, 0, |paragraph| {
        paragraph.insert_text(1, &hangul(10), None);
    });
    let pages = sample.layouter().layout(&longer, None);
    assert_eq!(places(&pages), [[(0, 0, 0), (0, 10, 1600), (1, 0, 3200)]]);
    assert_eq!(reopened(&longer, &pages), places(&pages));
}

#[test]
fn 쪽을_나누지_않고_이어_적은_구역은_줄까지_새로_나눈다() {
    // 본문은 10000인데 자리가 20800까지 이어진다. 첫 문단은 아홉 자에서 나뉘어 있지만 열 자가 들어간다.
    let last = |top: i32| {
        let sample = Sample::new().stored_paragraph(&hangul(12), &[(0, 0), (9, 1600)]);
        let sample = (2..top / 1600 + 1).fold(sample, |sample, line| {
            sample.stored_paragraph("가", &[(0, 1600 * line)])
        });
        places(&sample.layout())[0][1]
    };
    assert_eq!(last(20_800), (0, 10, 1600));
    // 한 쪽에 드는 것은 저장된 그대로다.
    assert_eq!(last(8000), (0, 9, 1600));
}

#[test]
fn 줄의_너비가_본문과_다른_구역은_줄까지_새로_나눈다() {
    // 본문 너비가 9000이던 때에 아홉 자씩 나눈 줄이 남아 있다. 지금은 10000이라 열 자가 들어간다.
    let starts = |width: i32| {
        let line = |start: usize, top: i32| Line {
            start,
            top: HwpUnit(top),
            width: HwpUnit(width),
            ..stored_line()
        };
        let sample = (0..3).fold(Sample::new(), |sample, at| {
            let lines = vec![line(0, at * 3200), line(9, at * 3200 + 1600)];
            sample.paragraph_with(&hangul(12), lines, |_| {})
        });
        places(&sample.layout())[0][1].1
    };
    assert_eq!((starts(9000), starts(10_000)), (10, 9));
}
