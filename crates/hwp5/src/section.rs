use crate::{
    ReadError, WriteError, blank,
    container::{Container, Stream},
    docinfo,
    paragraph::{self, HEADER_LENGTH, InlineSources, ParagraphSource, Reading, Rewriting, TabRests},
    ranges::{Ranges, Span},
    record::{self, CTRL_HEADER, LIST_HEADER, MEMO_LIST, PAGE_DEF, PARA_HEADER, Record, u16_at, words},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    document::{Document, PageSetup, Section},
    paragraph::{Inline, Paragraph},
    position::ParagraphPath,
    save::{self, Inventory, SaveReport},
    source_token::{SourceToken, SourceTokens},
    stored_layout::{Line, SettledLayout, StoredLayout},
    style::{NumberingId, Styles},
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ops::Range,
    sync::Arc,
};

const DOC_INFO: &str = "/DocInfo";
/// 문서 하나에서 만들 레코드와 컨트롤의 수. 개발용 문서에서 가장 많은 것이 약 21만 개다.
const PIECE_LIMIT: usize = 1 << 22;
const RANGE_NAME: &str = "영역 표시";
/// 내용이 아니라 형식의 뼈대인 스트림. 미리보기는 본문에서 만들어진다.
const FRAMEWORK: [&str; 4] = ["/FileHeader", DOC_INFO, "/PrvText", "/PrvImage"];

/// 연 문서와, 다시 저장할 때 필요한 것
#[derive(Debug)]
pub struct Opened {
    pub document: Document,
    pub stored_layout: StoredLayout,
    pub source: Source,
    pub inventory: Inventory,
}

/// 원본 저장소. 이름표를 원본 조각과 잇는다.
#[derive(Debug)]
pub struct Source {
    container: Container,
    styles: Arc<Styles>,
    /// 문서 순서대로
    order: Vec<SourceToken>,
    sections: HashMap<SourceToken, SectionSource>,
    paragraphs: HashMap<SourceToken, ParagraphSource>,
    inlines: InlineSources,
    tabs: TabRests,
    ranges: Ranges,
    /// 문단과 컨트롤이 어느 구역에서 왔는지
    homes: HashMap<SourceToken, SourceToken>,
}

#[derive(Debug)]
struct SectionSource {
    name: String,
    stream: Stream,
    page: PageSetup,
    outline: Option<NumberingId>,
    paragraphs: Vec<SourceToken>,
    /// 마지막 문단 뒤의 바탕쪽과 메모. 문단의 하위 레코드처럼 적혀 있지만 구역의 것이라, 마지막 문단이 바뀌어도 구역 끝에 남는다.
    tail: Range<usize>,
    header_length: usize,
}

pub fn read(bytes: &[u8]) -> Result<Opened, ReadError> {
    let container = Container::open(bytes)?;
    let mut limit = PIECE_LIMIT;
    let info = container.read(&[DOC_INFO.into()])?;
    let info = info.first().map_or(&[][..], |stream| &stream.bytes);
    let info = docinfo::read(DOC_INFO, info, &mut limit)?;
    if info.sections == 0 {
        return Err(ReadError::Damaged("구역이 없다".into()));
    }
    let names: Vec<String> = (0..info.sections)
        .map(|index| format!("/BodyText/Section{index}"))
        .collect();
    let streams = container.read(&names)?;

    let mut tokens = SourceTokens::new();
    let mut inventory = Inventory::default();
    for name in &container.names {
        let own = format!("스트림 {name}");
        if names.contains(name) || FRAMEWORK.contains(&&name[..]) {
            inventory.add_framework(own);
        } else {
            inventory.add(own);
        }
    }
    let mut source = Source {
        container,
        styles: Arc::new(info.styles),
        order: vec![],
        sections: HashMap::new(),
        paragraphs: HashMap::new(),
        inlines: HashMap::new(),
        tabs: TabRests::new(),
        ranges: Ranges::default(),
        homes: HashMap::new(),
    };
    let mut sections = vec![];
    let mut lines = HashMap::new();
    for (name, stream) in names.into_iter().zip(streams) {
        let token = tokens.issue();
        let records = record::parse(&name, &stream.bytes, &mut limit)?;
        let (bodies, tail) = split(&name, &stream.bytes, &records)?;
        let mut inlines = InlineSources::new();
        let mut reading = Reading {
            tokens: &mut tokens,
            inlines: &mut inlines,
            tabs: &mut source.tabs,
            ranges: &mut source.ranges,
            fields: vec![],
            limit: &mut limit,
        };
        let mut paragraphs = vec![];
        let mut order = vec![];
        for body in bodies {
            let read = paragraph::read(&stream.bytes, body, &mut reading)?;
            paragraphs.push(read.paragraph.clone());
            let tags = read.extra_tags.iter();
            tags.for_each(|tag| inventory.add(format!("모르는 레코드 {tag}")));
            if let Some(own) = read.paragraph.source {
                order.push(own);
                lines.extend(read.lines.clone().map(|stored| (own, stored)));
                source.homes.insert(own, token);
                source.paragraphs.insert(own, read);
            }
        }
        for (own, inline) in inlines {
            inventory.add(format!("컨트롤 {}", inline.name));
            source.homes.insert(own, token);
            source.inlines.insert(own, inline);
        }
        if !tail.is_empty() {
            inventory.add("구역 끝의 목록");
        }
        let page = page_setup(&stream.bytes, &records);
        let outline = outline(&stream.bytes, &records);
        sections.push(Arc::new(Section {
            page,
            outline,
            paragraphs,
            source: Some(token),
        }));
        let own = SectionSource {
            name,
            page,
            outline,
            paragraphs: order,
            tail,
            header_length: records[0].data.len().max(HEADER_LENGTH),
            stream,
        };
        source.order.push(token);
        source.sections.insert(token, own);
    }
    let ranges = source.ranges.removed(|_| false);
    if ranges > 0 {
        inventory.items.insert(RANGE_NAME.into(), ranges);
    }
    let document = Document {
        sections,
        styles: source.styles.clone(),
    };
    Ok(Opened {
        stored_layout: StoredLayout {
            opened: document.clone(),
            lines,
        },
        document,
        source,
        inventory,
    })
}

/// 구역의 레코드를 문단마다 나누고, 마지막 문단 뒤에 있는 구역의 것을 떼어 낸다.
fn split<'a>(name: &str, bytes: &[u8], records: &'a [Record]) -> Result<(Vec<&'a [Record]>, Range<usize>), ReadError> {
    let starts_paragraph = |record: &Record| record.level == 0 && record.tag == PARA_HEADER;
    if !records.first().is_some_and(starts_paragraph) {
        return Err(ReadError::Damaged(format!("{name}이 문단으로 시작하지 않는다")));
    }
    let mut bodies: Vec<&[Record]> = records.chunk_by(|_, next| !starts_paragraph(next)).collect();
    let mut tail = bytes.len()..bytes.len();
    if let Some(last) = bodies.last_mut() {
        let is_list = |record: &Record| record.level == 1 && [LIST_HEADER, MEMO_LIST].contains(&record.tag);
        if let Some(at) = last.iter().position(is_list) {
            tail.start = last[at].start;
            *last = &last[..at];
        }
    }
    Ok((bodies, tail))
}

/// 구역 정의에서 개요에 쓰는 문단 번호의 자리
const OUTLINE_AT: usize = 18;

fn outline(bytes: &[u8], records: &[Record]) -> Option<NumberingId> {
    let definitions = records.iter().filter(|record| record.tag == CTRL_HEADER);
    let mut definitions = definitions.map(|record| &bytes[record.data.clone()]);
    let id = u16_at(definitions.find(|data| data.starts_with(b"dces"))?, OUTLINE_AT)?;
    (id != 0).then_some(NumberingId(id.into()))
}

fn page_setup(bytes: &[u8], records: &[Record]) -> PageSetup {
    let page = records.iter().find(|record| record.tag == PAGE_DEF);
    let values = page.map_or(vec![], |record| words(&bytes[record.data.clone()]));
    let [
        width,
        height,
        left,
        right,
        top,
        bottom,
        header,
        footer,
        gutter,
        attributes,
        ..,
    ] = values[..]
    else {
        return PageSetup::default();
    };
    let length = |value: u32| HwpUnit(value.cast_signed());
    // 용지 방향이 "넓게"면 적힌 크기를 돌려 쓴다.
    let turned = attributes & 1 != 0;
    let (width, height) = if turned { (height, width) } else { (width, height) };
    PageSetup {
        width: length(width),
        height: length(height),
        left: length(left),
        right: length(right),
        top: length(top),
        bottom: length(bottom),
        header: length(header),
        footer: length(footer),
        gutter: length(gutter),
    }
}

/// 문서를 저장할 바이트와, 원본의 것들이 어떻게 됐는지
///
/// `settled`에 없는 문단은, 고치지 않았으면 원본의 줄 정보를 그대로 두고 고쳤으면 줄 정보 없이 적는다. 한글은 줄 정보가 없는 문단을 다시 조판한다.
///
/// `source`가 없으면 새 문서로 쓴다. 다른 형식으로 읽은 문서라면 `inventory`에 그 원본의 목록을 주어야 옮기지 못한 것을 안다.
pub fn write(
    document: &Document,
    settled: &SettledLayout,
    source: Option<&Source>,
    inventory: Option<&Inventory>,
) -> Result<(Vec<u8>, SaveReport), WriteError> {
    if let Some(source) = source {
        return write_over(document, settled, source, inventory);
    }
    let (styles, images) = save::without_images(&document.styles);
    let document = &Document {
        styles: Arc::new(styles),
        ..document.clone()
    };
    let blank = read(&blank::file(&document.styles, &document.sections)?);
    let blank = blank.map_err(|error| WriteError::Package(format!("빈 문서를 만들지 못했다: {error}")))?;
    let (document, settled, mut lost) = save::adopt(document, settled, &blank.document);
    let mut source = blank.source;
    // 이 형식이 담지 못하는 모양이 있으면 빈 문서에도 없다.
    let unfit = blank.document.styles.differences(&document.styles).into_iter();
    lost.extend(unfit.map(|table| format!("옮기지 못한 {table}")));
    if images > 0 {
        lost.push(format!("그림을 쓰는 채우기와 글머리표 {images}개"));
    }
    source.styles = document.styles.clone();
    let (bytes, mut report) = write_over(&document, &settled, &source, Some(&blank.inventory))?;
    lost.extend(inventory.into_iter().flat_map(Inventory::left_behind));
    lost.append(&mut report.lost);
    Ok((bytes, SaveReport { lost, ..report }))
}

fn write_over(
    document: &Document,
    settled: &SettledLayout,
    source: &Source,
    inventory: Option<&Inventory>,
) -> Result<(Vec<u8>, SaveReport), WriteError> {
    let owns = document.sections.iter().map(|section| {
        let token = section.source.filter(|token| source.sections.contains_key(token));
        token.ok_or(WriteError::NoSource)
    });
    if owns.collect::<Result<Vec<_>, _>>()? != source.order {
        return Err(WriteError::SectionsMoved);
    }

    let mut report = SaveReport::default();
    let mut changed = vec![];
    let info;
    if document.styles != source.styles {
        let unreadable = |error: ReadError| WriteError::Package(error.to_string());
        info = source.container.read(&[DOC_INFO.into()]).map_err(unreadable)?.remove(0);
        let mut limit = PIECE_LIMIT;
        let written = docinfo::rewrite(DOC_INFO, &info.bytes, &source.styles, &document.styles, &mut limit);
        let written = written.map_err(unreadable)?;
        let read = docinfo::read_styles(&written).map_err(unreadable)?;
        let lost = read.differences(&document.styles).into_iter();
        report.lost.extend(lost.map(|table| format!("바뀐 {table}")));
        report.rewritten.push("모양 표".into());
        changed.push((DOC_INFO, &info, written));
    }
    let mut alive = HashSet::new();
    let mut broken_ranges = 0;
    for (index, (section, token)) in document.sections.iter().zip(&source.order).enumerate() {
        let own = &source.sections[token];
        let place = format!("구역 {}", index + 1);
        if section.paragraphs.is_empty() {
            return Err(WriteError::EmptySection);
        }
        if section.page != own.page {
            report.lost.push(format!("{place}: 바뀐 편집 용지"));
        }
        if section.outline != own.outline {
            report.lost.push(format!("{place}: 바뀐 개요 번호"));
        }
        alive.extend(section.paragraphs.iter().flat_map(|paragraph| tokens(paragraph)));
        let lines = |at: usize| {
            let path = ParagraphPath::body(index, at);
            settled.lines.get(&path).map(|lines| &lines[..])
        };
        if source.is_untouched(section, own, &lines) {
            report.preserved += section.paragraphs.len();
            continue;
        }
        let (spans, broken) = source.ranges.spans(&section.paragraphs);
        broken_ranges += broken.len();
        let broken = broken
            .iter()
            .map(|at| format!("{place} 문단 {}: 한쪽 끝이 지워진 {RANGE_NAME}", at + 1));
        report.lost.extend(broken);
        let mut content = Vec::with_capacity(own.stream.bytes.len());
        for (at, paragraph) in section.paragraphs.iter().enumerate() {
            let start = content.len();
            let place = format!("{place} 문단 {}", at + 1);
            source.put_paragraph(paragraph, &place, lines(at), &spans[at], own, &mut content, &mut report);
            let last = at + 1 == section.paragraphs.len();
            if paragraph::mark_last(&mut content[start..], last) && report.rewritten.last() != Some(&place) {
                report.rewritten.push(format!("{place}의 목록 끝 표시"));
            }
        }
        content.extend(&own.stream.bytes[own.tail.clone()]);
        if content != own.stream.bytes {
            changed.push((&own.name[..], &own.stream, content));
        }
    }

    let gone = source.inlines.iter().filter(|(token, _)| !alive.contains(token));
    report.removed.extend(gone.map(|(_, inline)| inline.name.clone()));
    let removed_ranges = source.ranges.removed(|token| alive.contains(token));
    report.removed.extend(vec![RANGE_NAME.to_owned(); removed_ranges]);
    report.removed.sort();

    let bytes = source.container.with(&changed)?;
    if let Some(inventory) = inventory.filter(|_| !changed.is_empty()) {
        check_inventory(&bytes, inventory, broken_ranges, &mut report)?;
    }
    Ok((bytes, report))
}

impl Source {
    /// 문단을 읽은 원본. 고치지 않았을 때만 있다.
    fn unchanged(&self, paragraph: &Arc<Paragraph>) -> Option<&ParagraphSource> {
        let source = self.paragraphs.get(&paragraph.source?)?;
        (Arc::ptr_eq(&source.paragraph, paragraph) || source.paragraph == *paragraph).then_some(source)
    }

    /// 구역 전체가 읽은 그대로인가. 그러면 압축된 바이트까지 그대로 둔다.
    fn is_untouched<'a>(
        &self,
        section: &Section,
        own: &SectionSource,
        lines: &dyn Fn(usize) -> Option<&'a [Line]>,
    ) -> bool {
        section.paragraphs.len() == own.paragraphs.len()
            && section
                .paragraphs
                .iter()
                .zip(&own.paragraphs)
                .enumerate()
                .all(|(at, (paragraph, token))| {
                    let same_place = paragraph.source == Some(*token);
                    let same_lines = |source: &ParagraphSource| {
                        let lines = lines(at);
                        lines.is_none() || lines == source.lines.as_deref()
                    };
                    same_place && self.unchanged(paragraph).is_some_and(same_lines)
                })
    }

    fn stream_of(&self, token: SourceToken) -> Option<&[u8]> {
        Some(&self.sections.get(self.homes.get(&token)?)?.stream.bytes)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "문단 하나를 적는 데 필요한 것이 모두 다른 곳에서 온다"
    )]
    fn put_paragraph(
        &self,
        paragraph: &Arc<Paragraph>,
        place: &str,
        lines: Option<&[Line]>,
        spans: &[Span],
        home: &SectionSource,
        out: &mut Vec<u8>,
        report: &mut SaveReport,
    ) {
        let stream = paragraph.source.and_then(|token| self.stream_of(token));
        if let (Some(source), Some(stream)) = (self.unchanged(paragraph), stream) {
            match lines {
                Some(lines) if source.lines.as_deref() != Some(lines) => {
                    let cells = |token| self.inlines.get(&token).map_or(0, |inline| inline.units.len());
                    paragraph::replace_lines(source, stream, lines, &cells, out);
                    report.rewritten.push(format!("{place}의 줄 배치"));
                }
                _ => {
                    out.extend(&stream[source.range.clone()]);
                    report.preserved += 1;
                }
            }
            return;
        }
        let original = paragraph.source.and_then(|token| self.paragraphs.get(&token));
        let fragment = |token: SourceToken| {
            let inline = self.inlines.get(&token)?;
            Some((&inline.units[..], &self.stream_of(token)?[inline.records.clone()]))
        };
        let rewriting = Rewriting {
            source: original.zip(stream),
            fragment: &fragment,
            tabs: &self.tabs,
            ranges: &self.ranges,
            spans,
            lines,
            header_length: home.header_length,
        };
        let lost = paragraph::rewrite(paragraph, &rewriting, out);
        report
            .lost
            .extend(lost.into_iter().map(|what| format!("{place}: {what}")));
        report.rewritten.push(place.to_owned());
    }
}

fn tokens(paragraph: &Paragraph) -> impl Iterator<Item = SourceToken> {
    paragraph.inlines().iter().filter_map(|inline| match inline {
        Inline::Control(control) => control.source,
        Inline::Tab(_) => None,
    })
}

/// 읽을 때 적어 둔 목록과 저장한 결과를 대조한다. 쓰는 쪽이 스스로 센 것을 믿지 않고 결과를 다시 읽는다.
fn check_inventory(
    bytes: &[u8],
    inventory: &Inventory,
    broken_ranges: usize,
    report: &mut SaveReport,
) -> Result<(), WriteError> {
    let saved = read(bytes).map_err(|error| WriteError::Package(format!("저장한 결과를 다시 읽지 못했다: {error}")))?;
    let mut explained: BTreeMap<String, usize> = BTreeMap::new();
    for name in &report.removed {
        let item = if name == RANGE_NAME {
            name.clone()
        } else {
            format!("컨트롤 {name}")
        };
        *explained.entry(item).or_default() += 1;
    }
    *explained.entry(RANGE_NAME.into()).or_default() += broken_ranges;
    for (item, count) in &inventory.items {
        let kept = saved.inventory.items.get(item).copied().unwrap_or(0);
        let missing = count.saturating_sub(kept + explained.get(item).copied().unwrap_or(0));
        if missing > 0 {
            report.lost.push(format!("{item} {missing}개"));
        }
    }
    Ok(())
}
