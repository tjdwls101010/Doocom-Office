use crate::{
    ReadError, WriteError, blank,
    container::{Container, PREVIEWS, Stream},
    docinfo::{self, Binary},
    information,
    paragraph::{self, HEADER_LENGTH, InlineSource, InlineSources, ParagraphSource, Reading, Rewriting, TabRests},
    ranges::{Ranges, Span},
    record::{self, CTRL_HEADER, LIST_HEADER, MEMO_LIST, PAGE_DEF, PARA_HEADER, Record, put_moved, u16_at, words},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    document::{Document, PageSetup, Section},
    information::Information,
    paragraph::{Control, ControlKind, DEEPEST, Inline, Paragraph},
    position::{ParagraphPath, Position},
    protection::{Password, Protection},
    resource::{Resource, ResourceData},
    save::{self, CONTROL, Inventory, SaveReport},
    source_token::{SourceToken, SourceTokens},
    stored_layout::{Line, SettledLayout, StoredLayout},
    style::{FromOne, NumberingId, Styles},
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ops::Range,
    sync::Arc,
};

const DOC_INFO: &str = "/DocInfo";
const PREVIEW: &str = "/PrvText";
const INFORMATION: &str = "/\u{5}HwpSummaryInformation";
/// 문서 하나에서 만들 레코드와 컨트롤의 수. 개발용 문서에서 가장 많은 것이 약 21만 개다.
const PIECE_LIMIT: usize = 1 << 22;
const RANGE_NAME: &str = "영역 표시";
/// 내용이 아니라 형식의 뼈대이거나 모델에 담기는 스트림. 미리보기는 본문에서 만들어진다.
const FRAMEWORK: [&str; 5] = ["/FileHeader", DOC_INFO, PREVIEW, "/PrvImage", INFORMATION];

/// 연 문서와, 다시 저장할 때 필요한 것
#[derive(Debug)]
pub struct Opened {
    pub document: Document,
    pub stored_layout: StoredLayout,
    pub source: Source,
    pub inventory: Inventory,
}

/// 그림과 OLE 개체가 든 스트림의 이름과 압축 여부
type BinaryStreams = HashMap<SourceToken, (String, Option<bool>)>;

/// 원본 저장소. 이름표를 원본 조각과 잇는다.
#[derive(Debug)]
pub struct Source {
    container: Container,
    styles: Arc<Styles>,
    /// 연 순간의 내용으로 만든 미리보기 글
    preview: String,
    resources: Arc<FromOne<Resource>>,
    information: Arc<Information>,
    binaries: BinaryStreams,
    /// 새 그림에 줄 번호. 스트림의 이름이 된다.
    next_binary: u16,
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
    /// 마지막 문단 뒤의 바탕쪽과 메모. 문단의 하위 레코드처럼 적혀 있지만 구역의 것이라, 마지막 문단이 바뀌어도 구역 끝에 남는다. 바탕쪽의 글은 구역 정의 컨트롤의 목록으로도 읽는다.
    tail: Range<usize>,
    header_length: usize,
}

pub fn read(bytes: &[u8]) -> Result<Opened, ReadError> {
    read_with(bytes, None)
}

/// 암호 문서는 `password`로 푼다. 암호가 없는 문서면 쓰지 않는다.
pub fn read_with(bytes: &[u8], password: Option<&Password>) -> Result<Opened, ReadError> {
    let container = Container::open(bytes, password)?;
    let mut limit = PIECE_LIMIT;
    let info = container.read(&[DOC_INFO.into()])?;
    let info = info.first().map_or(&[][..], |stream| &stream.bytes);
    let info = docinfo::read(DOC_INFO, info, &mut limit)?;
    let summary = container.read_plain(INFORMATION).unwrap_or_default();
    let information = Arc::new(information::read(&summary));
    if info.sections == 0 {
        return Err(ReadError::Damaged("구역이 없다".into()));
    }
    let names: Vec<String> = (0..info.sections)
        .map(|index| format!("{}/Section{index}", container.section_folder()))
        .collect();
    let streams = container.read(&names)?;

    let mut tokens = SourceTokens::new();
    let used = info.binaries.iter().filter_map(|own| match own {
        Binary::Embedded { id, .. } => Some(*id),
        Binary::Linked(_) => None,
    });
    let next_binary = used.max().unwrap_or(0).saturating_add(1);
    let (resources, binaries) = resources(info.binaries, &container.names, &mut tokens);
    let resources = Arc::new(resources);
    let mut inventory = Inventory::default();
    for name in &container.names {
        let own = format!("스트림 {name}");
        if binaries.values().any(|(known, _)| known == name) {
            inventory.add(save::RESOURCE);
            inventory.add_framework(own);
        } else if names.contains(name) || FRAMEWORK.contains(&&name[..]) {
            inventory.add_framework(own);
        } else {
            inventory.add(own);
        }
    }
    let mut source = Source {
        container,
        styles: Arc::new(info.styles),
        preview: String::new(),
        resources: resources.clone(),
        information: information.clone(),
        binaries,
        next_binary,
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
        let (bodies, tail) = split(&name, &records)?;
        let (mut paragraphs, mut inlines) = (HashMap::new(), InlineSources::new());
        let mut reading = Reading {
            tokens: &mut tokens,
            paragraphs: &mut paragraphs,
            inlines: &mut inlines,
            tabs: &mut source.tabs,
            ranges: &mut source.ranges,
            fields: vec![],
            masters: vec![],
            depth: 0,
            limit: &mut limit,
        };
        let defines = |record: &Record| record.level == 1 && stream.bytes[record.data.clone()].starts_with(b"dces");
        if bodies[0].iter().any(defines) {
            reading.masters = paragraph::tail_masters(&stream.bytes, tail, &mut reading)?;
        }
        let body = paragraph::read_list(&stream.bytes, &bodies, &mut reading)?;
        for (own, read) in paragraphs {
            let tags = read.extra_tags.iter();
            tags.for_each(|tag| inventory.add(format!("모르는 레코드 {tag}")));
            lines.extend(read.lines.clone().map(|stored| (own, stored)));
            source.homes.insert(own, token);
            source.paragraphs.insert(own, read);
        }
        for (own, inline) in inlines {
            inventory.add(format!("{CONTROL}{}", inline.name));
            source.homes.insert(own, token);
            source.inlines.insert(own, inline);
        }
        if !tail.is_empty() {
            inventory.add("구역 끝의 목록");
        }
        let tail = tail.first().map_or(stream.bytes.len(), |record| record.start)..stream.bytes.len();
        let page = page_setup(&stream.bytes, &records);
        let outline = outline(&stream.bytes, &records);
        sections.push(Arc::new(Section {
            page,
            outline,
            paragraphs: body.clone(),
            source: Some(token),
        }));
        let own = SectionSource {
            name,
            page,
            outline,
            paragraphs: body.iter().filter_map(|paragraph| paragraph.source).collect(),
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
        resources,
        information,
        protection: source.container.protection.clone(),
    };
    source.preview = save::preview(&document);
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

/// 새 그림의 목록 레코드와 스트림
fn new_binary(id: u16, own: &Resource, report: &mut SaveReport) -> (Vec<u8>, Option<(String, Vec<u8>)>) {
    let bytes = match &own.data {
        ResourceData::New(bytes) => bytes,
        ResourceData::Linked(path) => return (docinfo::linked_binary(path), None),
        ResourceData::Stored(_) | ResourceData::Missing => {
            report.lost.push(format!("내용을 모르는 {}", save::RESOURCE));
            return (docinfo::linked_binary(""), None);
        }
    };
    let (name, record) = docinfo::embedded_binary(id, &own.extension);
    (record, Some((format!("/BinData/{name}"), bytes.to_vec())))
}

fn resources(binaries: Vec<Binary>, names: &[String], tokens: &mut SourceTokens) -> (FromOne<Resource>, BinaryStreams) {
    let mut stored = HashMap::new();
    let extension = |name: &str| {
        name.rsplit_once('.')
            .map_or(String::new(), |(_, own)| own.to_lowercase())
    };
    let own = |binary| match binary {
        Binary::Linked(path) => Resource {
            extension: extension(&path),
            data: ResourceData::Linked(path),
        },
        Binary::Embedded { name, compressed, .. } => {
            let path = format!("/BinData/{name}").to_lowercase();
            let stream = names.iter().find(|known| known.to_lowercase() == path);
            let data = stream.map_or(ResourceData::Missing, |stream| {
                let token = tokens.issue();
                stored.insert(token, (stream.clone(), compressed));
                ResourceData::Stored(token)
            });
            Resource {
                extension: extension(&name),
                data,
            }
        }
    };
    let resources: Vec<Resource> = binaries.into_iter().map(own).collect();
    (resources.into(), stored)
}

/// 구역의 레코드를 문단마다 나누고, 마지막 문단 뒤에 있는 구역의 것을 떼어 낸다.
fn split<'a>(name: &str, records: &'a [Record]) -> Result<(Vec<&'a [Record]>, &'a [Record]), ReadError> {
    let starts_paragraph = |record: &Record| record.level == 0 && record.tag == PARA_HEADER;
    if !records.first().is_some_and(starts_paragraph) {
        return Err(ReadError::Damaged(format!("{name}이 문단으로 시작하지 않는다")));
    }
    let mut bodies: Vec<&[Record]> = records.chunk_by(|_, next| !starts_paragraph(next)).collect();
    let mut tail = &records[records.len()..];
    if let Some(last) = bodies.last_mut() {
        let is_list = |record: &Record| record.level == 1 && [LIST_HEADER, MEMO_LIST].contains(&record.tag);
        if let Some(at) = last.iter().position(is_list) {
            (*last, tail) = last.split_at(at);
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
    let count = |styles: &Styles| save::without_images(styles).1;
    let images = count(&document.styles);
    let (document, moved) = save::portable(document);
    // 빈 문서에는 그림이 없으므로, 그림을 뺀 모양 표로 만들고 고친 문서처럼 그림을 더해 저장한다.
    let (plain, carried) = save::without_images(&document.styles);
    let blank = read(&blank::file(&plain, &document.sections)?);
    let blank = blank.map_err(|error| WriteError::Package(format!("빈 문서를 만들지 못했다: {error}")))?;
    let (document, settled, mut lost) = save::adopt(&document, settled, &blank.document);
    let mut source = blank.source;
    // 이 형식이 담지 못하는 모양이 있으면 빈 문서에도 없다.
    let unfit = blank.document.styles.differences(&plain).into_iter();
    lost.extend(unfit.map(|table| format!("옮기지 못한 {table}")));
    if images > carried {
        lost.push(format!("그림을 쓰는 채우기와 글머리표 {}개", images - carried));
    }
    source.styles = Arc::new(plain);
    let (bytes, mut report) = write_over(&document, &settled, &source, Some(&blank.inventory))?;
    if let Some(inventory) = inventory {
        lost.extend(inventory.without(save::RESOURCE, moved).left_behind());
    }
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
    let mut paragraphs = document.sections.iter().flat_map(|section| &section.paragraphs);
    if paragraphs.any(|paragraph| paragraph.nesting() > DEEPEST) {
        return Err(WriteError::TooDeep);
    }

    let mut report = SaveReport::default();
    let mut changed = vec![];
    let mut added = vec![];
    let mut binaries = vec![];
    match save::added_resources(&source.resources, &document.resources) {
        None => report.lost.push("바뀐 그림 목록".into()),
        Some(resources) => {
            for (id, own) in (source.next_binary..=u16::MAX).zip(resources) {
                let (record, stream) = new_binary(id, own, &mut report);
                binaries.push(record);
                added.extend(stream);
            }
            report
                .rewritten
                .extend(resources.iter().map(|_| save::RESOURCE.to_owned()));
        }
    }
    let info;
    if document.styles != source.styles || !binaries.is_empty() {
        let unreadable = |error: ReadError| WriteError::Package(error.to_string());
        info = source.container.read(&[DOC_INFO.into()]).map_err(unreadable)?.remove(0);
        let mut limit = PIECE_LIMIT;
        let written = docinfo::rewrite(
            DOC_INFO,
            &info.bytes,
            (&source.styles, &document.styles),
            &binaries,
            &mut limit,
        );
        let written = written.map_err(unreadable)?;
        let read = docinfo::read_styles(&written).map_err(unreadable)?;
        let lost = read.differences(&document.styles).into_iter();
        report.lost.extend(lost.map(|table| format!("바뀐 {table}")));
        report.rewritten.push("모양 표".into());
        changed.push((DOC_INFO, &info, written));
    }
    let mut alive = HashSet::new();
    let mut broken_ranges = 0;
    let nested_lines = settled.lines.keys().any(|path| !path.is_body());
    for (index, (section, token)) in document.sections.iter().zip(&source.order).enumerate() {
        let own = &source.sections[token];
        if section.paragraphs.is_empty() {
            return Err(WriteError::EmptySection);
        }
        if section.page != own.page {
            report.lost.push(format!("구역 {}: 바뀐 편집 용지", index + 1));
        }
        if section.outline != own.outline {
            report.lost.push(format!("구역 {}: 바뀐 개요 번호", index + 1));
        }
        alive.extend(section.paragraphs.iter().flat_map(|paragraph| tokens(paragraph)));
        let lines = |at: usize| {
            let path = ParagraphPath::body(index, at);
            settled.lines.get(&path).map(|lines| &lines[..])
        };
        if !(nested_lines && source.has_nested_changes(section, index, settled))
            && source.is_untouched(section, own, &lines)
        {
            report.preserved += section.paragraphs.len();
            continue;
        }
        let mut content = Vec::with_capacity(own.stream.bytes.len());
        let mut saving = Saving {
            settled,
            nested_lines,
            header_length: own.header_length,
            tail: own.tail.start,
            tail_edits: vec![],
            report: &mut report,
            broken_ranges: &mut broken_ranges,
        };
        let path = |at| ParagraphPath::body(index, at);
        source.put_list(&section.paragraphs, &path, 0, &mut content, &mut saving);
        content.extend(splice(&own.stream.bytes, own.tail.clone(), saving.tail_edits));
        if content != own.stream.bytes {
            changed.push((&own.name[..], &own.stream, content));
        }
    }

    let gone = source.inlines.iter().filter(|(token, _)| !alive.contains(token));
    report.removed.extend(gone.map(|(_, inline)| inline.name.clone()));
    let removed_ranges = source.ranges.removed(|token| alive.contains(token));
    report.removed.extend(vec![RANGE_NAME.to_owned(); removed_ranges]);
    report.removed.sort();

    // 고친 문서에 옛 미리보기 글이 남으면 지운 내용이 파일에 남는다. 다른 스트림과 달리 압축하지 않는다.
    let preview = save::preview(document);
    let mut plain = vec![];
    let has_preview = source.container.names.iter().any(|name| name == PREVIEW);
    // 암호 문서에는 미리보기가 없으므로 암호를 풀 때 새로 적는다.
    if (preview != source.preview && has_preview) || document.protection != source.container.protection {
        plain.push((PREVIEW, preview.encode_utf16().flat_map(u16::to_le_bytes).collect()));
    }
    if document.information != source.information {
        let original = source.container.read_plain(INFORMATION).unwrap_or_default();
        plain.push((INFORMATION, information::rewrite(&original, &document.information)));
        report.rewritten.push("문서 정보".into());
    }
    let uncompressed = source
        .binaries
        .values()
        .filter(|(_, compressed)| *compressed == Some(false));
    let uncompressed: Vec<&str> = uncompressed.map(|(name, _)| &name[..]).collect();
    let bytes = source
        .container
        .with(&changed, &added, &plain, &document.protection, &uncompressed)?;
    if let Some(inventory) = inventory.filter(|_| !changed.is_empty()) {
        let hidden = source.container.protection == Protection::None && document.protection != Protection::None;
        let hidden = if hidden { &PREVIEWS[..] } else { &[] };
        check_inventory(
            &bytes,
            &document.protection,
            inventory,
            (broken_ranges, hidden),
            &mut report,
        )?;
    }
    Ok((bytes, report))
}

/// 원본의 한 자리와 거기에 놓을 새 바이트
type Edits = Vec<(Range<usize>, Vec<u8>)>;

/// 원본의 `whole`에서 몇 자리만 바꾼 것
fn splice(stream: &[u8], whole: Range<usize>, mut edits: Edits) -> Vec<u8> {
    edits.sort_by_key(|(range, _)| range.start);
    let (mut out, mut done) = (Vec::with_capacity(whole.len()), whole.start);
    for (range, own) in edits {
        out.extend(&stream[done..range.start]);
        out.extend(own);
        done = range.end;
    }
    out.extend(&stream[done..whole.end]);
    out
}

/// 구역 하나를 저장하는 동안의 주변
struct Saving<'a> {
    settled: &'a SettledLayout,
    /// 본문 밖의 문단에도 줄 배치가 정해졌는가. 아니면 컨트롤 안을 훑지 않아도 된다.
    nested_lines: bool,
    header_length: usize,
    /// 구역 끝의 목록이 시작하는 자리
    tail: usize,
    /// 구역 끝에 있는 바탕쪽이 바뀐 자리. 컨트롤의 조각 밖이라 따로 모은다.
    tail_edits: Edits,
    report: &'a mut SaveReport,
    /// 한쪽 끝을 잃어 적지 못한 영역의 수
    broken_ranges: &'a mut usize,
}

impl Source {
    /// 원본에 든 그림이나 OLE 개체의 내용. 다른 문서의 것이거나 깨져 있으면 `None`이다.
    pub fn resource(&self, token: SourceToken) -> Option<Vec<u8>> {
        let (name, compressed) = self.binaries.get(&token)?;
        self.container.read_binary(name, *compressed).ok()
    }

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

    /// 이어진 문단들을 적는다. `path`는 목록에서의 순번을 길로 바꾼다.
    fn put_list(
        &self,
        paragraphs: &[Arc<Paragraph>],
        path: &dyn Fn(usize) -> ParagraphPath,
        level: u16,
        out: &mut Vec<u8>,
        saving: &mut Saving,
    ) {
        let (spans, broken) = self.ranges.spans(paragraphs);
        *saving.broken_ranges += broken.len();
        let broken = broken
            .iter()
            .map(|at| format!("{}: 한쪽 끝이 지워진 {RANGE_NAME}", save::place(&path(*at))));
        saving.report.lost.extend(broken);
        for (at, paragraph) in paragraphs.iter().enumerate() {
            let start = out.len();
            let path = path(at);
            self.put_paragraph(paragraph, &path, level, &spans[at], out, saving);
            let last = at + 1 == paragraphs.len();
            if paragraph::mark_last(&mut out[start..], last) {
                let place = save::place(&path);
                if saving.report.rewritten.last() != Some(&place) {
                    saving.report.rewritten.push(format!("{place}의 목록 끝 표시"));
                }
            }
        }
    }

    fn put_paragraph(
        &self,
        paragraph: &Arc<Paragraph>,
        path: &ParagraphPath,
        level: u16,
        spans: &[Span],
        out: &mut Vec<u8>,
        saving: &mut Saving,
    ) {
        let lines = saving.settled.lines.get(path).map(|lines| &lines[..]);
        let stream = paragraph.source.and_then(|token| self.stream_of(token));
        let source = paragraph.source.and_then(|token| self.paragraphs.get(&token));
        let source = source.filter(|source| {
            self.ranges.are_own(spans, paragraph)
                && (Arc::ptr_eq(&source.paragraph, paragraph) || source.paragraph.same_outside(paragraph))
        });
        if let (Some(source), Some(stream)) = (source, stream) {
            // 바깥이 그대로면 컨트롤 안의 바뀐 문단만 원본의 그 자리에 끼운다.
            let mut edits = self.inside_edits(paragraph, path, saving);
            match lines {
                Some(lines) if source.lines.as_deref() != Some(lines) => {
                    let cells = |token| self.inlines.get(&token).map_or(0, |inline| inline.units.len());
                    edits.extend(paragraph::line_edits(source, lines, &cells));
                    saving.report.rewritten.push(format!("{}의 줄 배치", save::place(path)));
                }
                _ if edits.is_empty() => saving.report.preserved += 1,
                _ => {}
            }
            let own = splice(stream, source.range.clone(), edits);
            put_moved(out, &own, i32::from(level) - i32::from(source.level));
            return;
        }
        let original = paragraph.source.and_then(|token| self.paragraphs.get(&token));
        let rewriting = Rewriting {
            source: original.zip(stream),
            tabs: &self.tabs,
            ranges: &self.ranges,
            spans,
            lines,
            level,
            header_length: saving.header_length,
        };
        let mut fragment = |control: &Control, offset: usize| {
            let token = control.source?;
            let source = self.inlines.get(&token)?;
            let at = Position {
                path: path.clone(),
                offset,
            };
            Some((
                &source.units[..],
                self.control_records(control, source, token, &at, level + 1, saving)?,
            ))
        };
        let lost = paragraph::rewrite(paragraph, &rewriting, &mut fragment, out);
        let place = save::place(path);
        let lost = lost.into_iter().map(|what| format!("{place}: {what}"));
        saving.report.lost.extend(lost);
        saving.report.rewritten.push(place);
    }

    /// 옮겨 적을 컨트롤의 레코드. 안의 목록이 바뀌었으면 원본에서 그 문단들의 자리만 바꾼다.
    fn control_records(
        &self,
        control: &Control,
        source: &InlineSource,
        token: SourceToken,
        at: &Position,
        level: u16,
        saving: &mut Saving,
    ) -> Option<Vec<u8>> {
        let edits = self.list_edits(control, source, at, saving);
        let own = splice(self.stream_of(token)?, source.records.clone(), edits);
        let mut out = Vec::with_capacity(own.len());
        put_moved(&mut out, &own, i32::from(level) - i32::from(source.level));
        Some(out)
    }

    /// 문단의 컨트롤들에서 안의 글이 바뀐 자리와 새 레코드
    fn inside_edits(&self, paragraph: &Paragraph, path: &ParagraphPath, saving: &mut Saving) -> Edits {
        let mut edits = vec![];
        for (offset, control) in paragraph.controls() {
            let at = Position {
                path: path.clone(),
                offset,
            };
            let source = control.source.and_then(|token| self.inlines.get(&token));
            if let Some(source) = source.filter(|source| !control.lists.is_empty() || !source.lists.is_empty()) {
                edits.extend(self.list_edits(control, source, &at, saving));
            }
        }
        edits
    }

    /// 새 레코드의 수준은 원본의 것이다. 조각을 다른 수준으로 옮기는 것은 부르는 쪽이 한꺼번에 한다.
    fn list_edits(&self, control: &Control, source: &InlineSource, at: &Position, saving: &mut Saving) -> Edits {
        if control.table != source.table {
            saving
                .report
                .lost
                .push(format!("{}: 바뀐 표의 틀", save::place(&at.path)));
        }
        if control.lists.len() != source.lists.len() {
            let lost = format!("{}: 안의 글 목록이 늘거나 줄어든 컨트롤", save::place(&at.path));
            saving.report.lost.push(lost);
            return vec![];
        }
        let mut edits = vec![];
        for (index, (list, own)) in control.lists.iter().zip(&source.lists).enumerate() {
            let path = |inside| ParagraphPath::inside(at, index, inside);
            // 문단이 하나도 없는 목록은 두 형식 모두 적을 수 없다.
            if list.paragraphs.is_empty() {
                let lost = format!("{}: {}번째 글을 비운 것", save::place(&at.path), index + 1);
                saving.report.lost.push(lost);
                continue;
            }
            let new_lines = |saving: &Saving| {
                let mut own = list.paragraphs.iter().enumerate();
                own.any(|(inside, p)| self.line_change(p, &path(inside), saving.settled))
            };
            if list.paragraphs == own.list.paragraphs && !(saving.nested_lines && new_lines(saving)) {
                continue;
            }
            let Ok(count) = u16::try_from(list.paragraphs.len()) else {
                let lost = format!("{}: 한 칸에 담을 수 없는 수의 문단", save::place(&at.path));
                saving.report.lost.push(lost);
                continue;
            };
            let mut body = vec![];
            self.put_list(&list.paragraphs, &path, own.level, &mut body, saving);
            let own_edits = [
                (own.header.start..own.header.start + 2, count.to_le_bytes().to_vec()),
                (own.body.clone(), body),
            ];
            match control.kind == ControlKind::SectionStart && own.header.start >= saving.tail {
                true => saving.tail_edits.extend(own_edits),
                false => edits.extend(own_edits),
            }
        }
        edits
    }

    /// 이 문단이나 그 안의 문단에 원본과 다른 줄 배치가 정해졌는가
    fn line_change(&self, paragraph: &Paragraph, path: &ParagraphPath, settled: &SettledLayout) -> bool {
        let stored = paragraph
            .source
            .and_then(|token| self.paragraphs.get(&token)?.lines.as_deref());
        let own = settled.lines.get(path);
        own.is_some_and(|lines| Some(&lines[..]) != stored) || self.has_new_lines(paragraph, path, settled)
    }

    fn has_new_lines(&self, paragraph: &Paragraph, path: &ParagraphPath, settled: &SettledLayout) -> bool {
        paragraph
            .inside(path)
            .any(|(path, inside)| self.line_change(inside, &path, settled))
    }

    fn has_nested_changes(&self, section: &Section, index: usize, settled: &SettledLayout) -> bool {
        let mut own = section.paragraphs.iter().enumerate();
        own.any(|(at, paragraph)| self.has_new_lines(paragraph, &ParagraphPath::body(index, at), settled))
    }
}

/// 문단과 그 안의 문단들에 있는 컨트롤의 이름표
fn tokens(paragraph: &Paragraph) -> Vec<SourceToken> {
    let mut out = vec![];
    for inline in paragraph.inlines() {
        if let Inline::Control(control) = inline {
            out.extend(control.source);
            let inside = control.lists.iter().flat_map(|list| &list.paragraphs);
            inside.for_each(|paragraph| out.extend(tokens(paragraph)));
        }
    }
    out
}

/// 읽을 때 적어 둔 목록과 저장한 결과를 대조한다. 쓰는 쪽이 스스로 센 것을 믿지 않고 결과를 다시 읽는다.
fn check_inventory(
    bytes: &[u8],
    protection: &Protection,
    inventory: &Inventory,
    // 한쪽 끝을 잃은 영역의 수와, 암호를 걸면서 뺀 미리보기
    (broken_ranges, hidden): (usize, &[&str]),
    report: &mut SaveReport,
) -> Result<(), WriteError> {
    let saved = read_with(bytes, protection.password())
        .map_err(|error| WriteError::Package(format!("저장한 결과를 다시 읽지 못했다: {error}")))?;
    let mut explained: BTreeMap<String, usize> = BTreeMap::new();
    for name in &report.removed {
        let item = if name == RANGE_NAME {
            name.clone()
        } else {
            format!("{CONTROL}{name}")
        };
        *explained.entry(item).or_default() += 1;
    }
    *explained.entry(RANGE_NAME.into()).or_default() += broken_ranges;
    explained.extend(hidden.iter().map(|name| (format!("스트림 {name}"), 1)));
    for (item, count) in &inventory.items {
        let kept = saved.inventory.items.get(item).copied().unwrap_or(0);
        let missing = count.saturating_sub(kept + explained.get(item).copied().unwrap_or(0));
        if missing > 0 {
            report.lost.push(format!("{item} {missing}개"));
        }
    }
    Ok(())
}
