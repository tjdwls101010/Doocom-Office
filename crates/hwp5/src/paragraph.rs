use crate::{
    ReadError,
    ranges::{Ranges, Span},
    record::{
        CTRL_HEADER, PARA_CHAR_SHAPE, PARA_HEADER, PARA_LINE_SEG, PARA_RANGE_TAG, PARA_TEXT, Record, put, spend,
        u16_at, u32_at, units, words,
    },
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    paragraph::{
        Breaks, Control, ControlKind, FIXED_SPACE, HYPHEN, Inline, LINE_BREAK, NO_BREAK_SPACE, OBJECT, Paragraph, TAB,
        Tab,
    },
    source_token::{SourceToken, SourceTokens},
    stored_layout::Line,
    style::{CharShapeId, ParaShapeId, StyleId},
};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Arc,
};

/// 컨트롤과 탭이 파일의 글자 위치에서 차지하는 칸. 다른 글자는 한 칸이다.
const CONTROL_CELLS: usize = 8;
const PARAGRAPH_END: u16 = 13;
/// 묶음 빈칸·고정폭 빈칸·하이픈을 나타내는 제어 문자
const SPECIAL: [(u16, u16); 3] = [(24, HYPHEN), (30, NO_BREAK_SPACE), (31, FIXED_SPACE)];

/// 문단 머리의 글자 수에서, 그 목록의 마지막 문단임을 나타내는 비트
const LAST_IN_LIST: u32 = 1 << 31;
// 문단 머리 안에서의 자리
const BREAKS_AT: usize = 11;
const LINE_COUNT_AT: usize = 16;
const AFTER_COUNTS: usize = 18;
/// 가장 짧은 문단 머리. 뒤에는 문단의 고유 번호(4바이트)가 있고, 5.0.3.2부터 2바이트가 더 있다.
pub const HEADER_LENGTH: usize = 22;

/// 문단 하나의 원본. 자리는 모두 구역 스트림에서 센다.
#[derive(Debug)]
pub struct ParagraphSource {
    /// 읽은 그대로의 문단. 지금 문단과 같으면 원본 바이트를 쓴다.
    pub paragraph: Arc<Paragraph>,
    pub lines: Option<Arc<[Line]>>,
    pub range: Range<usize>,
    header: Range<usize>,
    /// 줄 배치 레코드의 자리. 없으면 있어야 할 곳의 빈 범위다.
    lines_range: Range<usize>,
    /// 우리가 모르는 하위 레코드. 새로 쓸 때 끝에 그대로 둔다.
    extras: Vec<Range<usize>>,
    pub extra_tags: Vec<u16>,
    raws: Vec<Raw>,
    /// 문단을 새로 쓰면 옮기지 못하는 것
    unmovable: Vec<String>,
}

/// 문서의 글자만으로는 원래대로 적을 수 없는 자리
#[derive(Clone, Debug)]
struct Raw {
    at: usize,
    units: RawUnits,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RawUnits {
    /// 탭의 폭·채움·종류 뒤에 있는 4단위. 한글은 0이나 빈칸으로 채운다.
    TabRest([u16; 4]),
    /// 제어 문자가 아니라 유니코드 글자로 적힌 빈칸이나 하이픈
    Literal,
}

/// 컨트롤 하나의 원본
#[derive(Debug)]
pub struct InlineSource {
    /// 글 속에 적힌 단위들. 여덟이거나 하나다.
    pub units: Vec<u16>,
    /// 컨트롤 머리와 그 하위 레코드의 자리. 확장 컨트롤에만 있다.
    pub records: Range<usize>,
    pub name: String,
}

pub type InlineSources = HashMap<SourceToken, InlineSource>;

/// 읽으면서 채우는 것들
pub struct Reading<'a> {
    pub tokens: &'a mut SourceTokens,
    pub inlines: &'a mut InlineSources,
    pub ranges: &'a mut Ranges,
    /// 아직 끝나지 않은 필드의 시작. 필드는 문단을 넘기도 한다.
    pub fields: Vec<SourceToken>,
    pub limit: &'a mut usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    Character,
    Inline,
    Extended,
}

/// 명세 표 6의 분류
fn form(code: u16) -> Form {
    match code {
        1..=3 | 11 | 12 | 14..=18 | 21..=23 => Form::Extended,
        4..=9 | 19 | 20 => Form::Inline,
        _ => Form::Character,
    }
}

fn kind(code: u16, id: &[u8]) -> ControlKind {
    match (code, id) {
        (_, b"secd") => ControlKind::SectionStart,
        (_, b"cold") => ControlKind::Columns,
        (_, b"tbl ") => ControlKind::Table,
        (_, b"gso ") => ControlKind::Shape,
        (_, b"eqed") => ControlKind::Equation,
        (_, b"form") => ControlKind::Form,
        (_, b"nwno") | (18, _) => ControlKind::Number,
        (3, _) => ControlKind::FieldBegin,
        (4, _) => ControlKind::FieldEnd,
        (8, _) => ControlKind::Mark,
        (16, _) => ControlKind::HeaderFooter,
        (17, _) => ControlKind::Note,
        (21, _) => ControlKind::PageNumber,
        (22, _) => ControlKind::Bookmark,
        _ => ControlKind::Other,
    }
}

/// 파일에는 네 글자의 이름이 거꾸로 적혀 있다.
fn control_id(units: &[u16], header: Option<&[u8]>) -> [u8; 4] {
    let mut id = [0; 4];
    match header.and_then(|data| data.get(..4)) {
        Some(data) => id.copy_from_slice(data),
        None => {
            for (slot, unit) in id.as_chunks_mut::<2>().0.iter_mut().zip(units.iter().skip(1)) {
                slot.copy_from_slice(&unit.to_le_bytes());
            }
        }
    }
    id.reverse();
    id
}

fn control_name(code: u16, id: [u8; 4]) -> String {
    if form(code) != Form::Extended {
        return format!("문자 {code}");
    }
    let readable = id.iter().all(|byte| (0x20..0x7F).contains(byte));
    if readable {
        String::from_utf8_lossy(&id).trim_end().to_owned()
    } else {
        format!("{:08x}", u32::from_be_bytes(id))
    }
}

/// 조각을 이어 문단 하나를 만든다.
///
/// `Paragraph`의 편집 메서드는 부를 때마다 앞에서부터 훑어서, 컨트롤이 많은 문단을 하나씩 이어 붙이면 길이의 제곱만큼 걸린다. 비슷한 길이끼리 합치면 길이에 거의 비례한다.
struct Joining {
    parts: Vec<Paragraph>,
    empty: Paragraph,
}

impl Joining {
    fn text(&mut self, units: &[u16], shape: CharShapeId) {
        let mut part = self.empty.clone();
        part.insert_text(0, &String::from_utf16_lossy(units), Some(shape));
        part.set_end_shape(shape);
        self.push(part);
    }

    fn inline(&mut self, inline: Inline, shape: CharShapeId) {
        let mut part = self.empty.clone();
        part.insert_inline(0, inline, Some(shape));
        part.set_end_shape(shape);
        self.push(part);
    }

    fn push(&mut self, mut part: Paragraph) {
        while let Some(mut last) = self.parts.pop_if(|last| last.len() <= part.len()) {
            last.append(&part);
            part = last;
        }
        self.parts.push(part);
    }

    fn finish(mut self, end_shape: CharShapeId) -> Paragraph {
        let mut whole = self.parts.pop().unwrap_or(self.empty);
        while let Some(mut last) = self.parts.pop() {
            last.append(&whole);
            whole = last;
        }
        whole.set_end_shape(end_shape);
        whole
    }
}

/// 문단의 하위 레코드를 종류대로 나눈 것
#[derive(Default)]
struct Children<'a> {
    text: Option<&'a [u8]>,
    shapes: Option<&'a [u8]>,
    lines: Option<(Range<usize>, &'a [u8])>,
    ranges: Option<&'a [u8]>,
    /// 컨트롤 머리의 내용과, 그 하위 레코드까지의 자리
    controls: Vec<(&'a [u8], Range<usize>)>,
    extras: Vec<(u16, Range<usize>)>,
}

/// `records`의 처음은 문단 머리이고 나머지는 그 하위 레코드다. `stream`은 구역 전체다.
pub fn read(stream: &[u8], records: &[Record], reading: &mut Reading) -> Result<ParagraphSource, ReadError> {
    let damaged = |what: &str| ReadError::Damaged(format!("구역의 {}바이트째 문단: {what}", records[0].start));
    let header = records[0].data.clone();
    let head = &stream[header.clone()];
    if head.len() < HEADER_LENGTH {
        return Err(damaged("문단 머리가 짧다"));
    }
    let end = records.last().map_or(header.end, |last| last.data.end);
    let children = children(stream, records, end);

    let text = children.text.map_or(vec![PARAGRAPH_END], units);
    let count = (u32_at(head, 0).unwrap_or(0) & !LAST_IN_LIST) as usize;
    if count.max(1) != text.len() || children.text.is_some_and(|data| data.len() % 2 != 0) {
        return Err(damaged("글자 수가 글의 길이와 다르다"));
    }
    let Some((&PARAGRAPH_END, body)) = text.split_last() else {
        return Err(damaged("문단 끝 표시가 없다"));
    };

    let mut unmovable = vec![];
    let shapes = words(children.shapes.unwrap_or_default());
    let mut shapes: Vec<(usize, CharShapeId)> = shapes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|run| (run[0] as usize, CharShapeId(run[1])))
        .collect();
    shapes.sort_by_key(|(start, _)| *start);
    let ranges = range_marks(children.ranges.unwrap_or_default(), body.len(), reading, &mut unmovable)?;
    let mut ranges = ranges.into_iter().peekable();

    let mut empty = Paragraph::new(
        ParaShapeId(u16_at(head, 8).unwrap_or(0).into()),
        StyleId(head[10].into()),
        CharShapeId(0),
    );
    empty.breaks = Breaks {
        section: head[BREAKS_AT] & 1 != 0,
        columns: head[BREAKS_AT] & 2 != 0,
        page: head[BREAKS_AT] & 4 != 0,
        column: head[BREAKS_AT] & 8 != 0,
    };
    let mut joining = Joining { parts: vec![], empty };
    let mut positions = vec![];
    let mut raws = vec![];
    let mut controls = children.controls.into_iter();
    let mut runs = shapes.iter().peekable();
    let mut shape = shapes.first().map_or(CharShapeId(0), |(_, shape)| *shape);
    let mut plain = vec![];
    let mut at = 0;
    loop {
        // 글자 모양과 영역은 다음 글자부터 바뀐다. 컨트롤 한가운데를 가리키면 그 뒤로 미룬다.
        let mut next_shape = shape;
        while let Some((start, id)) = runs.next_if(|(start, _)| *start <= at) {
            next_shape = *id;
            if *start != at {
                unmovable.push("글자 경계가 아닌 글자 모양의 위치".into());
            }
        }
        if next_shape != shape && !plain.is_empty() {
            joining.text(&plain, shape);
            plain.clear();
        }
        shape = next_shape;
        while let Some((start, mark)) = ranges.next_if(|(start, _)| *start <= at) {
            if start != at {
                unmovable.push("글자 경계가 아닌 영역 표시의 위치".into());
            }
            if !plain.is_empty() {
                joining.text(&plain, shape);
                plain.clear();
            }
            positions.push(at as u32);
            joining.inline(mark, shape);
        }
        let Some(&code) = body.get(at) else { break };
        positions.push(at as u32);
        if code >= 0x20 && !needs_source(body, at) {
            if SPECIAL.iter().any(|(_, unit)| *unit == code) {
                let units = RawUnits::Literal;
                raws.push(Raw {
                    at: positions.len() - 1,
                    units,
                });
            }
            plain.push(code);
            at += 1;
            // 보충 문자의 두 단위 사이에서는 모양도 영역도 바뀌지 않는다.
            if is_pair(body, at - 1) {
                positions.push(at as u32);
                plain.push(body[at]);
                at += 1;
            }
            continue;
        }
        if code == PARAGRAPH_END {
            return Err(damaged("글 가운데에 문단 끝 표시가 있다"));
        }
        let special = SPECIAL.iter().find(|(control, _)| *control == code);
        if let Some(unit) = special.map(|(_, unit)| *unit).or((code == LINE_BREAK).then_some(code)) {
            plain.push(unit);
            at += 1;
            continue;
        }
        if !plain.is_empty() {
            joining.text(&plain, shape);
            plain.clear();
        }
        spend(reading.limit, 1)?;
        let cells = if code >= 0x20 || form(code) == Form::Character {
            1
        } else {
            CONTROL_CELLS
        };
        let own = body
            .get(at..at + cells)
            .ok_or_else(|| damaged("컨트롤이 글의 끝을 넘는다"))?;
        at += cells;
        if code == TAB {
            let rest = [own[4], own[5], own[6], own[7]];
            raws.push(Raw {
                at: positions.len() - 1,
                units: RawUnits::TabRest(rest),
            });
            let [leader, kind] = own[3].to_le_bytes();
            let width = HwpUnit((u32::from(own[1]) | u32::from(own[2]) << 16).cast_signed());
            joining.inline(Inline::Tab(Tab { width, leader, kind }), shape);
            continue;
        }
        let records = if code < 0x20 && form(code) == Form::Extended {
            controls.next()
        } else {
            None
        };
        let id = control_id(own, records.as_ref().map(|(data, _)| *data));
        let token = reading.tokens.issue();
        let source = InlineSource {
            units: own.to_vec(),
            records: records.map_or(end..end, |(_, range)| range),
            name: control_name(code, id),
        };
        reading.inlines.insert(token, source);
        let kind = if code < 0x20 {
            kind(code, &id)
        } else {
            ControlKind::Other
        };
        let source = Some(token);
        let pair = match kind {
            ControlKind::FieldBegin => {
                reading.fields.push(token);
                source
            }
            ControlKind::FieldEnd => reading.fields.pop(),
            _ => None,
        };
        joining.inline(Inline::Control(Arc::new(Control { kind, pair, source })), shape);
    }
    if !plain.is_empty() {
        joining.text(&plain, shape);
    }
    positions.push(at as u32);
    if runs.next().is_some() {
        unmovable.push("문단 끝을 넘은 글자 모양의 위치".into());
    }
    let mut paragraph = joining.finish(shape);
    paragraph.source = Some(reading.tokens.issue());

    // 글과 짝이 없는 컨트롤 머리도 버리지 않는다.
    let unpaired = controls.map(|(_, range)| (CTRL_HEADER, range));
    let (extra_tags, extras) = unpaired.chain(children.extras).unzip();
    let (lines_range, lines) = children.lines.unwrap_or_default();
    Ok(ParagraphSource {
        lines: read_lines(lines, &positions),
        paragraph: Arc::new(paragraph),
        range: records[0].start..end,
        header,
        lines_range,
        extras,
        extra_tags,
        raws,
        unmovable,
    })
}

fn children<'a>(stream: &'a [u8], records: &[Record], end: usize) -> Children<'a> {
    let mut out = Children::default();
    // 줄 배치는 글과 글자 모양 다음에 온다. 원본에 없으면 여기에 넣는다.
    let mut lines_at = records[0].data.end;
    let mut at = 1;
    while let Some(first) = records.get(at) {
        let below = records[at + 1..].iter().take_while(|record| record.level > 1).count();
        at += below + 1;
        let range = first.start..records.get(at).map_or(end, |next| next.start);
        let data = &stream[first.data.clone()];
        match first.tag {
            PARA_TEXT if out.text.is_none() => out.text = Some(data),
            PARA_CHAR_SHAPE if out.shapes.is_none() => out.shapes = Some(data),
            PARA_LINE_SEG if out.lines.is_none() => out.lines = Some((range.clone(), data)),
            PARA_RANGE_TAG if out.ranges.is_none() => out.ranges = Some(data),
            CTRL_HEADER => out.controls.push((data, range.clone())),
            tag => out.extras.push((tag, range.clone())),
        }
        if matches!(first.tag, PARA_TEXT | PARA_CHAR_SHAPE) {
            lines_at = range.end;
        }
    }
    out.lines.get_or_insert((lines_at..lines_at, &[]));
    out
}

/// 글자처럼 보이지만 문서의 글에 담을 수 없는 단위: 컨트롤 자리와 구별되지 않는 U+FFFC와, 짝이 없는 서로게이트
fn needs_source(units: &[u16], at: usize) -> bool {
    match units[at] {
        OBJECT => true,
        0xD800..0xE000 => !is_pair(units, at),
        _ => false,
    }
}

fn is_pair(units: &[u16], at: usize) -> bool {
    (0xD800..0xDC00).contains(&units[at]) && units.get(at + 1).is_some_and(|low| (0xDC00..0xE000).contains(low))
}

/// 영역 태그를 파일 위치와 표시로 바꿔, 놓을 순서대로 늘어놓는다.
fn range_marks(
    data: &[u8],
    end_of_text: usize,
    reading: &mut Reading,
    unmovable: &mut Vec<String>,
) -> Result<Vec<(usize, Inline)>, ReadError> {
    let mut marks = vec![];
    for (order, range) in words(data).as_chunks::<3>().0.iter().enumerate() {
        let (start, end) = (range[0] as usize, range[1] as usize);
        if start > end || start > end_of_text || end > end_of_text + 1 {
            unmovable.push("글의 범위를 벗어난 영역 표시".into());
            continue;
        }
        spend(reading.limit, 2)?;
        let covers_end = end > end_of_text;
        let end = end.min(end_of_text);
        let (begin, finish) = (reading.tokens.issue(), reading.tokens.issue());
        reading.ranges.add(range[2], order, covers_end, begin, finish);
        // 같은 자리에서는 앞에서 시작한 영역이 먼저 끝나고, 그다음에 새 영역이 시작한다. 빈 영역의 끝은 자기 시작 바로 뒤다.
        let (begins, ends) = if start < end { (2, 0) } else { (1, 1) };
        marks.push(((start, begins, order, 0), begin, begin));
        marks.push(((end, ends, order, 1), finish, begin));
    }
    marks.sort_by_key(|(place, ..)| *place);
    let inline = |token, pair| {
        Inline::Control(Arc::new(Control {
            kind: ControlKind::Mark,
            pair: Some(pair),
            source: Some(token),
        }))
    };
    let marks = marks.into_iter();
    Ok(marks.map(|((at, ..), token, pair)| (at, inline(token, pair))).collect())
}

const LINE_LENGTH: usize = 36;

/// 줄 위치가 글자 경계와 맞지 않으면 그 문단의 줄 정보는 믿을 수 없으므로 통째로 버린다.
fn read_lines(data: &[u8], positions: &[u32]) -> Option<Arc<[Line]>> {
    if data.is_empty() || !data.len().is_multiple_of(LINE_LENGTH) {
        return None;
    }
    let mut lines = vec![];
    for line in words(data).as_chunks::<{ LINE_LENGTH / 4 }>().0 {
        let length = |at: usize| HwpUnit(line[at].cast_signed());
        // 폭 없는 표시와 그 뒤의 글자는 위치가 같은데, 줄은 앞의 것부터 시작한다.
        let start = positions.partition_point(|position| *position < line[0]);
        if positions.get(start) != Some(&line[0]) {
            return None;
        }
        lines.push(Line {
            start,
            top: length(1),
            height: length(2),
            text_height: length(3),
            baseline: length(4),
            spacing: length(5),
            left: length(6),
            width: length(7),
            flags: line[8],
        });
    }
    let in_order = lines.windows(2).all(|pair| pair[0].start <= pair[1].start);
    (lines[0].start == 0 && in_order).then(|| lines.into())
}

/// 컨트롤 원본의 내용: 글 속의 단위들과 하위 레코드
pub type Fragment<'a> = (&'a [u16], &'a [u8]);

/// 새로 쓰는 데 필요한 주변
pub struct Rewriting<'a> {
    /// 문단이 온 원본과 그 구역의 스트림
    pub source: Option<(&'a ParagraphSource, &'a [u8])>,
    pub fragment: &'a dyn Fn(SourceToken) -> Option<Fragment<'a>>,
    pub ranges: &'a Ranges,
    pub spans: &'a [Span],
    pub lines: Option<&'a [Line]>,
    /// 원본이 없는 문단의 머리를 이 길이로 적는다.
    pub header_length: usize,
}

/// 본문의 뜻이 바뀐 문단을 새로 쓴다. 옮기지 못한 것을 돌려준다.
pub fn rewrite(paragraph: &Paragraph, context: &Rewriting, out: &mut Vec<u8>) -> Vec<String> {
    let mut lost = context.source.map_or(vec![], |(source, _)| source.unmovable.clone());
    let mut raws = context
        .source
        .map_or(HashMap::new(), |(source, _)| source.raws_for(paragraph, &mut lost));
    let default_rest = context
        .source
        .and_then(|(source, _)| source.tab_rest())
        .unwrap_or([0, 0, 0, TAB]);
    let mut text: Vec<u16> = vec![];
    let mut positions = Vec::with_capacity(paragraph.len() + 1);
    let mut mask = 0u32;
    let mut records: Vec<&[u8]> = vec![];
    let mut inlines = paragraph.inlines().iter();
    for (at, unit) in paragraph.units().iter().enumerate() {
        positions.push(text.len() as u32);
        let raw = raws.remove(&at);
        match *unit {
            TAB | OBJECT => match inlines.next() {
                Some(Inline::Tab(tab)) => {
                    let width = tab.width.0.cast_unsigned();
                    let look = u16::from_le_bytes([tab.leader, tab.kind]);
                    text.extend([TAB, width as u16, (width >> 16) as u16, look]);
                    text.extend(match raw {
                        Some(RawUnits::TabRest(rest)) => rest,
                        _ => default_rest,
                    });
                    mask |= 1 << TAB;
                }
                Some(Inline::Control(control)) => match control.source {
                    Some(token) if context.ranges.is_mark(token) => {}
                    token => match token.and_then(context.fragment) {
                        Some((units, own)) => {
                            mask |= units.first().filter(|code| **code < 0x20).map_or(0, |code| 1 << code);
                            text.extend(units);
                            records.push(own);
                        }
                        None => lost.push(format!("원본이 없는 컨트롤 {:?}", control.kind)),
                    },
                },
                None => {}
            },
            unit => {
                let special = SPECIAL.iter().find(|(_, special)| *special == unit);
                let code = match special {
                    Some((control, _)) if raw.is_none() => *control,
                    _ => unit,
                };
                mask |= if code < 0x20 { 1 << code } else { 0 };
                text.push(code);
            }
        }
    }
    positions.push(text.len() as u32);
    text.push(PARAGRAPH_END);

    let shapes = shape_runs(paragraph, &positions);
    let shapes = countable(&shapes, "글자 모양 구간", &mut lost);
    let spans = countable(context.spans, "영역 표시", &mut lost);
    let lines = countable_lines(context.lines);

    let mut header = Vec::with_capacity(HEADER_LENGTH + 2);
    header.extend((text.len() as u32).to_le_bytes());
    header.extend(mask.to_le_bytes());
    let para_shape = u16::try_from(paragraph.para_shape.0).unwrap_or_else(|_| {
        lost.push(format!("문단 모양 번호 {}", paragraph.para_shape.0));
        0
    });
    header.extend(para_shape.to_le_bytes());
    header.push(u8::try_from(paragraph.style.0).unwrap_or_else(|_| {
        lost.push(format!("스타일 번호 {}", paragraph.style.0));
        0
    }));
    let Breaks {
        section,
        columns,
        page,
        column,
    } = paragraph.breaks;
    let breaks = u8::from(section) | u8::from(columns) << 1 | u8::from(page) << 2 | u8::from(column) << 3;
    let old = context.source.map(|(source, stream)| &stream[source.header.clone()]);
    header.push(breaks | old.map_or(0, |old| old[BREAKS_AT] & 0xF0));
    for count in [shapes.len(), spans.len(), lines.len()] {
        header.extend((count as u16).to_le_bytes());
    }
    match old {
        Some(old) => header.extend(&old[AFTER_COUNTS..]),
        None => header.resize(context.header_length, 0),
    }

    put(out, PARA_HEADER, 0, &header);
    // 끝 표시뿐인 문단에 글 레코드가 있으면 한글은 손상된 파일로 본다.
    if text.len() > 1 {
        put(out, PARA_TEXT, 1, &bytes_of(&text));
    }
    let shapes: Vec<u8> = shapes.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
    put(out, PARA_CHAR_SHAPE, 1, &shapes);
    put_lines(lines, &positions, out);
    context.ranges.put_record(spans, &positions, out);
    records.iter().for_each(|own| out.extend(*own));
    if let Some((source, stream)) = context.source {
        source
            .extras
            .iter()
            .for_each(|extra| out.extend(&stream[extra.clone()]));
    }
    lost
}

fn bytes_of(units: &[u16]) -> Vec<u8> {
    units.iter().flat_map(|unit| unit.to_le_bytes()).collect()
}

/// 파일 위치로 바꾼 글자 모양 구간. 폭 없는 표시만 든 구간은 사라진다.
fn shape_runs(paragraph: &Paragraph, positions: &[u32]) -> Vec<[u32; 2]> {
    let mut runs: Vec<[u32; 2]> = vec![];
    for run in paragraph.shapes() {
        let start = positions[run.start];
        runs.pop_if(|last| last[0] == start);
        if runs.last().is_none_or(|last| last[1] != run.shape.0) {
            runs.push([start, run.shape.0]);
        }
    }
    runs
}

/// 문단 머리는 개수를 2바이트로 적는다. 개수와 레코드가 어긋난 파일을 만드느니 넘치는 것을 잃었다고 말한다.
fn countable<'a, T>(items: &'a [T], what: &str, lost: &mut Vec<String>) -> &'a [T] {
    let fitting = items.len().min(u16::MAX.into());
    if fitting < items.len() {
        lost.push(format!("{what} {}개", items.len() - fitting));
    }
    &items[..fitting]
}

/// 다 적을 수 없는 줄 배치는 적지 않는다. 한글은 줄 배치가 없는 문단을 다시 조판한다.
fn countable_lines(lines: Option<&[Line]>) -> &[Line] {
    lines.filter(|lines| lines.len() <= u16::MAX.into()).unwrap_or_default()
}

fn put_lines(lines: &[Line], positions: &[u32], out: &mut Vec<u8>) {
    if lines.is_empty() {
        return;
    }
    let mut data = Vec::with_capacity(lines.len() * LINE_LENGTH);
    for line in lines {
        data.extend(positions[line.start.min(positions.len() - 1)].to_le_bytes());
        for length in [
            line.top,
            line.height,
            line.text_height,
            line.baseline,
            line.spacing,
            line.left,
            line.width,
        ] {
            data.extend(length.0.to_le_bytes());
        }
        data.extend(line.flags.to_le_bytes());
    }
    put(out, PARA_LINE_SEG, 1, &data);
}

/// 글은 그대로이고 줄 배치만 달라진 문단
pub fn replace_lines(
    source: &ParagraphSource,
    stream: &[u8],
    lines: &[Line],
    cells: &dyn Fn(SourceToken) -> usize,
    out: &mut Vec<u8>,
) {
    let lines = countable_lines(Some(lines));
    let start = out.len();
    out.extend(&stream[source.range.start..source.lines_range.start]);
    let count_at = start + source.header.start - source.range.start + LINE_COUNT_AT;
    out[count_at..count_at + 2].copy_from_slice(&(lines.len() as u16).to_le_bytes());
    put_lines(lines, &positions(&source.paragraph, cells), out);
    out.extend(&stream[source.lines_range.end..source.range.end]);
}

/// 글자 자리마다의 파일 위치. 마지막은 문단 끝 표시의 위치다.
fn positions(paragraph: &Paragraph, cells: &dyn Fn(SourceToken) -> usize) -> Vec<u32> {
    let mut inlines = paragraph.inlines().iter();
    let mut at = 0;
    let mut out = Vec::with_capacity(paragraph.len() + 1);
    for unit in paragraph.units() {
        out.push(at as u32);
        at += match *unit {
            TAB | OBJECT => match inlines.next() {
                Some(Inline::Tab(_)) => CONTROL_CELLS,
                Some(Inline::Control(control)) => control.source.map_or(0, cells),
                None => 0,
            },
            _ => 1,
        };
    }
    out.push(at as u32);
    out
}

/// 문단이 목록의 마지막인지를 이미 적은 문단 머리에 표시한다. 바뀌었으면 참이다.
pub fn mark_last(written: &mut [u8], last: bool) -> bool {
    // 글자 수는 문단 머리의 처음 4바이트이고, 머리 레코드의 길이는 늘 4095보다 짧지만 원본이 긴 꼴로 적었을 수도 있다.
    let long = u32_at(written, 0).is_some_and(|word| word >> 20 == 0xFFF);
    let at = if long { 8 } else { 4 };
    let Some(count) = u32_at(written, at) else { return false };
    let marked = if last {
        count | LAST_IN_LIST
    } else {
        count & !LAST_IN_LIST
    };
    written[at..at + 4].copy_from_slice(&marked.to_le_bytes());
    marked != count
}

impl ParagraphSource {
    fn tab_rest(&self) -> Option<[u16; 4]> {
        self.raws.iter().find_map(|raw| match raw.units {
            RawUnits::TabRest(rest) => Some(rest),
            RawUnits::Literal => None,
        })
    }

    /// 고친 문단의 어느 자리가 원본의 어느 자리에서 왔는지 찾아, 원래대로 적을 것을 돌려준다.
    fn raws_for(&self, paragraph: &Paragraph, lost: &mut Vec<String>) -> HashMap<usize, RawUnits> {
        if self.raws.is_empty() {
            return HashMap::new();
        }
        let old = &self.paragraph;
        let moved = correspondence(&keys(old), &keys(paragraph));
        let (placed, unplaced): (Vec<_>, Vec<_>) = self.raws.iter().partition(|raw| moved[raw.at].is_some());
        let out: HashMap<usize, RawUnits> = placed
            .into_iter()
            .filter_map(|raw| Some((moved[raw.at]?, raw.units)))
            .collect();
        // 자리를 찾지 못한 것은 대개 지워진 것이다. 같은 종류가 새로 생긴 자리도 있으면 지워졌는지 옮겨졌는지 알 수 없다.
        let taken: HashSet<usize> = moved.into_iter().flatten().collect();
        let new_places = (0..paragraph.len()).filter(|at| !taken.contains(at));
        let new_units: HashSet<u16> = new_places.map(|at| paragraph.units()[at]).collect();
        let default = self.tab_rest().map(RawUnits::TabRest);
        for raw in unplaced {
            if new_units.contains(&old.units()[raw.at]) && Some(raw.units) != default {
                lost.push(match raw.units {
                    RawUnits::TabRest(_) => "탭에 덧붙은 값".into(),
                    RawUnits::Literal => "빈칸이나 하이픈을 적은 방식".into(),
                });
            }
        }
        out
    }
}

/// 앞뒤의 같은 부분을 뺀 나머지끼리 견주는 표의 크기 상한
const COMPARE_LIMIT: usize = 1 << 24;

/// 원본의 자리마다, 고친 글에서 그것이 옮겨 간 자리. 가장 긴 공통 부분을 맞춘다.
fn correspondence(old: &[Key], new: &[Key]) -> Vec<Option<usize>> {
    let same = |pair: &(&Key, &Key)| pair.0 == pair.1;
    let prefix = old.iter().zip(new).take_while(same).count();
    let backwards = old[prefix..].iter().rev().zip(new[prefix..].iter().rev());
    let suffix = backwards.take_while(same).count();
    let mut out: Vec<Option<usize>> = (0..prefix).map(Some).collect();

    let (rows, columns) = (&old[prefix..old.len() - suffix], &new[prefix..new.len() - suffix]);
    let width = columns.len() + 1;
    // 성진: 한 문단의 수천 글자를 한꺼번에 바꾸면 가운데는 맞춰 보지 않는다. 그때 잃는 것은 호출한 쪽이 알린다. 실제로 걸리는 문서가 나오면 메모리를 덜 쓰는 비교로 바꾼다.
    if width.saturating_mul(rows.len()) > COMPARE_LIMIT {
        out.resize(prefix + rows.len(), None);
    } else {
        // `longest[r * width + c]`는 r번째 행과 c번째 열부터의 가장 긴 공통 부분의 길이다.
        let mut longest = vec![0u16; (rows.len() + 1) * width];
        for r in (0..rows.len()).rev() {
            for c in (0..columns.len()).rev() {
                longest[r * width + c] = if rows[r] == columns[c] {
                    longest[(r + 1) * width + c + 1] + 1
                } else {
                    longest[(r + 1) * width + c].max(longest[r * width + c + 1])
                };
            }
        }
        let mut c = 0;
        for r in 0..rows.len() {
            while c < columns.len() && rows[r] != columns[c] && longest[r * width + c + 1] == longest[r * width + c] {
                c += 1;
            }
            let found = c < columns.len() && rows[r] == columns[c];
            out.push(found.then_some(prefix + c));
            c += usize::from(found);
        }
    }
    out.extend((new.len() - suffix..new.len()).map(Some));
    out
}

/// 자리를 맞춰 볼 때 비교하는 것
#[derive(PartialEq)]
enum Key {
    Unit(u16),
    Tab(Tab),
    Control(Option<SourceToken>),
}

fn keys(paragraph: &Paragraph) -> Vec<Key> {
    let mut inlines = paragraph.inlines().iter();
    let key = |unit: &u16| match *unit {
        TAB | OBJECT => match inlines.next() {
            Some(Inline::Tab(tab)) => Key::Tab(*tab),
            Some(Inline::Control(control)) => Key::Control(control.source),
            None => Key::Unit(*unit),
        },
        unit => Key::Unit(unit),
    };
    paragraph.units().iter().map(key).collect()
}
