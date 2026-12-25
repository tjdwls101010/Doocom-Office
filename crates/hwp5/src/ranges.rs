//! 문단의 영역 태그(형광펜, 글자 스타일, 변경 추적). 파일에는 시작과 끝 위치로 적혀 있고, 문서에서는 폭 없는 표시 한 쌍이다. 그래서 글을 고치면 영역도 따라 움직인다.

use crate::{
    mark,
    record::{PARA_RANGE_TAG, put},
    track::Tracking,
};
use doocom_model::{
    paragraph::{Control, ControlKind, Paragraph, Setting},
    source_token::SourceToken,
};
use std::{collections::HashMap, sync::Arc};

#[derive(Debug)]
struct RangeSource {
    tag: u32,
    /// 읽은 그대로의 뜻. 모르는 갈래면 없다.
    setting: Option<Setting>,
    /// 문단의 영역 태그 가운데 몇 번째였는가
    order: usize,
    /// 문단 끝 표시까지 덮는가
    covers_end: bool,
    end: SourceToken,
}

/// 원본에 있던 영역 전부. 짝의 이름표로 찾는다.
#[derive(Debug, Default)]
pub struct Ranges(HashMap<SourceToken, RangeSource>);

/// 문단 하나에서 영역 하나가 덮는 곳. 글자 자리로 센다.
#[derive(Clone, Copy, Debug)]
pub struct Span {
    tag: u32,
    order: usize,
    start: usize,
    /// `None`이면 문단 끝 표시까지다.
    end: Option<usize>,
}

/// 문단마다의 영역들과, 적지 못한 것
#[derive(Default)]
pub struct Spans {
    pub paragraphs: Vec<Vec<Span>>,
    /// 짝을 잃어 어디까지인지 알 수 없게 된 영역의 문단 번호
    pub broken: Vec<usize>,
    /// 이 형식에 없는 표시와 그것이 시작하는 문단 번호
    pub unknown: Vec<usize>,
}

/// 영역 하나를 적을 태그. `None`이면 이 형식에 없는 표시다.
#[derive(Clone, Copy)]
struct Tag {
    tag: Option<u32>,
    order: usize,
    covers_end: bool,
}

/// 영역의 한쪽 끝인가. 제목 차례 표시처럼 짝이 없는 표시는 글 속의 컨트롤이다.
pub fn is_mark(control: &Control) -> bool {
    control.kind == ControlKind::Mark && control.pair.is_some()
}

impl Ranges {
    pub fn add(
        &mut self,
        tag: u32,
        setting: Option<Setting>,
        order: usize,
        covers_end: bool,
        begin: SourceToken,
        end: SourceToken,
    ) {
        let own = RangeSource {
            tag,
            setting,
            order,
            covers_end,
            end,
        };
        self.0.insert(begin, own);
    }

    /// 읽다가 그만둔 곳에서 더한 것들을 되돌린다. `added`는 그동안 발급한 이름표다.
    pub fn forget(&mut self, added: impl Iterator<Item = SourceToken>) {
        for token in added {
            self.0.remove(&token);
        }
    }

    /// `spans`가 모두 이 문단 안에서 시작하고 끝나는가. 아니면 앞뒤 문단에 걸친 영역이 이 문단을 지나간다.
    pub fn are_own(&self, spans: &[Span], paragraph: &Paragraph) -> bool {
        spans.is_empty() || spans.len() * 2 == paragraph.controls().filter(|(_, own)| is_mark(own)).count()
    }

    /// 뜻을 아는 영역과 모르는 영역의 수
    pub fn counts(&self) -> (usize, usize) {
        let known = self.0.values().filter(|own| own.setting.is_some()).count();
        (known, self.0.len() - known)
    }

    /// 두 표시가 모두 지워진 영역의 수. 하나만 남은 것은 `spans`가 다룬다.
    pub fn removed(&self, alive: impl Fn(&SourceToken) -> bool) -> usize {
        self.0
            .iter()
            .filter(|(begin, own)| !alive(begin) && !alive(&own.end))
            .count()
    }

    fn tag(&self, begin: &Control, order: usize, tracking: &mut Tracking) -> Tag {
        let known = begin.pair.and_then(|pair| self.0.get(&pair));
        if let Some(own) = known.filter(|own| own.setting == begin.setting) {
            return Tag {
                tag: Some(own.tag),
                order: own.order,
                covers_end: own.covers_end,
            };
        }
        let new = begin.setting.as_ref().and_then(|own| mark::range_tag(own, tracking));
        Tag {
            tag: new.map(|(tag, _)| tag),
            order,
            covers_end: new.is_some_and(|(_, covers_end)| covers_end),
        }
    }

    /// 목록의 문단마다 덮인 곳들
    ///
    /// 영역 한가운데서 문단을 나누면 표시 한 쌍이 두 문단으로 갈라진다. 영역은 문단마다 따로 적으므로, 앞 문단은 끝까지, 사이의 문단은 전부, 뒤 문단은 처음부터 덮는 것으로 나눈다.
    pub fn spans(&self, paragraphs: &[Arc<Paragraph>], tracking: &mut Tracking) -> Spans {
        let marks_in = |own: &Paragraph| -> Vec<(usize, Arc<Control>)> {
            let marks = own.controls().filter(|(_, own)| is_mark(own));
            marks.map(|(at, own)| (at, own.clone())).collect()
        };
        let marks: Vec<_> = paragraphs.iter().map(|own| marks_in(own)).collect();
        let mut last_end = HashMap::new();
        for (index, own) in marks.iter().enumerate() {
            let ends = own.iter().filter(|(_, mark)| !mark.begins_pair());
            last_end.extend(ends.map(|(_, mark)| (mark.pair, index)));
        }
        let mut found = Spans::default();
        let mut open: Vec<(Option<SourceToken>, Tag, usize)> = vec![];
        for (index, own) in marks.iter().enumerate() {
            let length = paragraphs[index].len();
            let mut out = vec![];
            let mut put = |own: Tag, start: usize, end: Option<usize>| {
                out.extend(own.tag.map(|tag| Span {
                    tag,
                    order: own.order,
                    start,
                    end,
                }));
            };
            for (nth, (at, mark)) in own.iter().enumerate() {
                let known = open.iter().rposition(|(pair, ..)| *pair == mark.pair);
                match (mark.begins_pair(), known) {
                    (true, None) => {
                        let tag = self.tag(mark, nth, tracking);
                        found.unknown.extend(tag.tag.is_none().then_some(index));
                        open.push((mark.pair, tag, *at));
                    }
                    (false, Some(known)) => {
                        let (_, tag, start) = open.remove(known);
                        // 문단 끝까지 덮던 영역도 뒤에 글이 이어 붙으면 여기서 끝난다. 끝까지 덮으면 다시 열었을 때 뒤의 글까지 형광펜이 칠해지거나 넣고 지운 글이 된다. 뒤에 폭 없는 표시만 있으면 아직 문단의 끝이다.
                        let is_last = length - at == own.len() - nth;
                        let to_end = tag.covers_end && is_last;
                        put(tag, start, (!to_end).then_some(*at));
                    }
                    (true, Some(_)) | (false, None) => found.broken.push(index),
                }
            }
            open.retain_mut(|(pair, tag, start)| {
                let continues = last_end.get(pair).is_some_and(|last| *last > index);
                if continues {
                    put(*tag, std::mem::take(start), None);
                } else {
                    found.broken.push(index);
                }
                continues
            });
            out.sort_by_key(|span| span.order);
            found.paragraphs.push(out);
        }
        found
    }
}

/// `positions`는 글자 자리마다의 파일 위치이고 마지막은 문단 끝 표시의 위치다.
pub fn put_record(spans: &[Span], positions: &[u32], level: u16, out: &mut Vec<u8>) {
    let end_of_paragraph = positions.last().copied().unwrap_or(0) + 1;
    let mut data = Vec::with_capacity(spans.len() * 12);
    for span in spans {
        let end = span.end.map_or(end_of_paragraph, |end| positions[end]);
        for word in [positions[span.start], end, span.tag] {
            data.extend(word.to_le_bytes());
        }
    }
    if !data.is_empty() {
        put(out, PARA_RANGE_TAG, level, &data);
    }
}

/// 문단 전체를 덮는, 뜻 없는 태그. 글이 달라지면 그만큼 늘거나 준다.
#[derive(Clone, Copy, Debug)]
pub struct Whole {
    pub tag: u32,
    pub order: usize,
    pub covers_end: bool,
}

impl Whole {
    /// `length`는 문단의 글자 수다.
    pub fn span(self, length: usize) -> Span {
        Span {
            tag: self.tag,
            order: self.order,
            start: 0,
            end: (!self.covers_end).then_some(length),
        }
    }
}

impl Span {
    pub fn order(&self) -> usize {
        self.order
    }
}
