//! 문단의 영역 태그(형광펜, 변경 추적 등). 파일에는 시작과 끝 위치로 적혀 있고, 문서에서는 폭 없는 표시 한 쌍이다. 그래서 글을 고치면 영역도 따라 움직인다.

use crate::record::{PARA_RANGE_TAG, put};
use doocom_model::{
    paragraph::{Inline, Paragraph, has_inline},
    source_token::SourceToken,
};
use std::{collections::HashMap, sync::Arc};

#[derive(Debug)]
struct RangeSource {
    tag: u32,
    /// 문단의 영역 태그 가운데 몇 번째였는가
    order: usize,
    /// 문단 끝 표시까지 덮는가
    covers_end: bool,
}

#[derive(Clone, Copy, Debug)]
struct Mark {
    range: usize,
    begins: bool,
}

/// 원본에 있던 영역 전부
#[derive(Debug, Default)]
pub struct Ranges {
    sources: Vec<RangeSource>,
    marks: HashMap<SourceToken, Mark>,
}

/// 문단 하나에서 영역 하나가 덮는 곳. 글자 자리로 센다.
#[derive(Clone, Copy, Debug)]
pub struct Span {
    range: usize,
    start: usize,
    /// `None`이면 문단 끝 표시까지다.
    end: Option<usize>,
}

impl Ranges {
    pub fn add(&mut self, tag: u32, order: usize, covers_end: bool, begin: SourceToken, end: SourceToken) {
        let range = self.sources.len();
        self.sources.push(RangeSource { tag, order, covers_end });
        self.marks.insert(begin, Mark { range, begins: true });
        self.marks.insert(end, Mark { range, begins: false });
    }

    pub fn len(&self) -> usize {
        self.sources.len()
    }

    /// 읽다가 그만둔 곳에서 더한 것들을 되돌린다. `added`는 그동안 발급한 이름표다.
    pub fn truncate(&mut self, len: usize, added: impl Iterator<Item = SourceToken>) {
        self.sources.truncate(len);
        for token in added {
            self.marks.remove(&token);
        }
    }

    /// `spans`가 모두 이 문단 안에서 시작하고 끝나는가. 아니면 앞뒤 문단에 걸친 영역이 이 문단을 지나간다.
    pub fn are_own(&self, spans: &[Span], paragraph: &Paragraph) -> bool {
        spans.is_empty() || spans.len() * 2 == self.marks_in(paragraph).len()
    }

    pub fn is_mark(&self, token: SourceToken) -> bool {
        self.marks.contains_key(&token)
    }

    /// 두 표시가 모두 지워진 영역의 수. 하나만 남은 것은 `spans`가 다룬다.
    pub fn removed(&self, alive: impl Fn(&SourceToken) -> bool) -> usize {
        let mut left = vec![false; self.sources.len()];
        for (token, mark) in &self.marks {
            left[mark.range] |= alive(token);
        }
        left.iter().filter(|left| !**left).count()
    }

    /// 목록의 문단마다 덮인 곳들과, 짝을 잃어 어디까지인지 알 수 없게 된 영역의 문단 번호.
    ///
    /// 영역 한가운데서 문단을 나누면 표시 한 쌍이 두 문단으로 갈라진다. 영역은 문단마다 따로 적으므로, 앞 문단은 끝까지, 사이의 문단은 전부, 뒤 문단은 처음부터 덮는 것으로 나눈다.
    pub fn spans(&self, paragraphs: &[Arc<Paragraph>]) -> (Vec<Vec<Span>>, Vec<usize>) {
        let marks: Vec<Vec<(usize, Mark)>> = paragraphs.iter().map(|p| self.marks_in(p)).collect();
        let mut last_end = HashMap::new();
        for (index, own) in marks.iter().enumerate() {
            let ends = own.iter().filter(|(_, mark)| !mark.begins);
            last_end.extend(ends.map(|(_, mark)| (mark.range, index)));
        }
        let mut spans = Vec::with_capacity(paragraphs.len());
        let mut broken = vec![];
        let mut open: Vec<(usize, usize)> = vec![];
        for (index, own) in marks.iter().enumerate() {
            let mut out = vec![];
            for (at, mark) in own {
                let found = open.iter().rposition(|(range, _)| *range == mark.range);
                match (mark.begins, found) {
                    (true, None) => open.push((mark.range, *at)),
                    (false, Some(found)) => {
                        let (range, start) = open.remove(found);
                        let end = (!self.sources[range].covers_end).then_some(*at);
                        out.push(Span { range, start, end });
                    }
                    (true, Some(_)) | (false, None) => broken.push(index),
                }
            }
            open.retain_mut(|(range, start)| {
                let continues = last_end.get(range).is_some_and(|last| *last > index);
                if continues {
                    out.push(Span {
                        range: *range,
                        start: std::mem::take(start),
                        end: None,
                    });
                } else {
                    broken.push(index);
                }
                continues
            });
            out.sort_by_key(|span| self.sources[span.range].order);
            spans.push(out);
        }
        (spans, broken)
    }

    fn marks_in(&self, paragraph: &Paragraph) -> Vec<(usize, Mark)> {
        let mark = |inline: &Inline| match inline {
            Inline::Control(control) => self.marks.get(&control.source?).copied(),
            Inline::Tab(_) => None,
        };
        if !paragraph.inlines().iter().any(|inline| mark(inline).is_some()) {
            return vec![];
        }
        let places = (0..paragraph.len()).filter(|at| has_inline(paragraph.units()[*at]));
        let pairs = places.zip(paragraph.inlines());
        pairs.filter_map(|(at, inline)| Some((at, mark(inline)?))).collect()
    }

    /// `positions`는 글자 자리마다의 파일 위치이고 마지막은 문단 끝 표시의 위치다.
    pub fn put_record(&self, spans: &[Span], positions: &[u32], level: u16, out: &mut Vec<u8>) {
        let end_of_paragraph = positions.last().copied().unwrap_or(0) + 1;
        let mut data = Vec::with_capacity(spans.len() * 12);
        for span in spans {
            let end = span.end.map_or(end_of_paragraph, |end| positions[end]);
            for word in [positions[span.start], end, self.sources[span.range].tag] {
                data.extend(word.to_le_bytes());
            }
        }
        if !data.is_empty() {
            put(out, PARA_RANGE_TAG, level, &data);
        }
    }
}
