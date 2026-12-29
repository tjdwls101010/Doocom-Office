mod control;
mod ids;
mod tail;

use crate::{
    ReadError, WriteError, blank, chart,
    container::{Changed, Container, PREVIEW_IMAGE, PREVIEWS, Stream},
    control::same_name,
    docinfo::{self, Binary},
    field, information,
    paragraph::{self, HEADER_LENGTH, InlineSource, InlineSources, ParagraphSource, Reading, Rewriting, TabRests},
    ranges::{self, Ranges, Span},
    record::{self, CTRL_HEADER, LIST_HEADER, MEMO_LIST, PARA_HEADER, Record, put_moved},
    setup::{self, Definition},
    track::Tracking,
};
use doocom_model::{
    document::{Document, Section},
    document_setup::DocumentSetup,
    field::Field,
    information::Information,
    paragraph::{Control, ControlKind, DEEPEST, Inline, ListRole, Paragraph},
    position::{ParagraphPath, Position},
    protection::{Password, Protection},
    resource::{Resource, ResourceData},
    save::{self, CHANGED_SETUP, CONTROL, Inventory, SaveReport},
    source_token::{SourceToken, SourceTokens},
    stored_layout::{Line, SettledLayout, StoredLayout},
    style::{BorderFill, BorderFillId, FromOne, Styles},
};
use ids::Ids;
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap, HashSet},
    io::{Read, Seek},
    ops::Range,
    sync::Arc,
};
use tail::{Memo, Memos};

const DOC_INFO: &str = "/DocInfo";
const PREVIEW: &str = "/PrvText";
const INFORMATION: &str = "/\u{5}HwpSummaryInformation";
/// 문서 하나에서 만들 레코드와 컨트롤의 수. 개발용 문서에서 가장 많은 것이 약 21만 개다.
const PIECE_LIMIT: usize = 1 << 22;
const RANGE_NAME: &str = "영역 표시";
const UNKNOWN_RANGE_NAME: &str = "뜻을 모르는 영역 표시";
const TAIL_NAME: &str = "구역 끝의 목록";
const MEMO_NAME: &str = "메모";
const REVIEW_NAME: &str = "변경 추적에서 지운 글의 기록";
const ORPHAN_NAME: &str = "필드가 없는 메모";
/// 내용이 아니라 형식의 뼈대이거나 모델에 담기는 스트림. 미리보기는 본문에서 만들어진다.
const FRAMEWORK: [&str; 5] = ["/FileHeader", DOC_INFO, PREVIEW, PREVIEW_IMAGE, INFORMATION];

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
    setup: DocumentSetup,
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
    tracking: Tracking,
    /// 문단과 컨트롤이 어느 구역에서 왔는지
    homes: HashMap<SourceToken, SourceToken>,
}

#[derive(Debug)]
struct SectionSource {
    stream: Stream,
    definition: Definition,
    /// 구역 정의가 있는가. 없는 옛 문서가 하나 있다.
    is_defined: bool,
    paragraphs: Vec<SourceToken>,
    /// 마지막 문단 뒤의 바탕쪽과 메모. 문단의 하위 레코드처럼 적혀 있지만 구역의 것이라, 마지막 문단이 바뀌어도 구역 끝에 남는다. 바탕쪽의 글은 구역 정의 컨트롤의 목록으로도 읽는다.
    tail: Range<usize>,
    memos: Vec<Memo>,
    header_length: usize,
}

pub fn read(bytes: &[u8]) -> Result<Opened, ReadError> {
    read_with(bytes, None)
}

/// 암호가 걸려 본문을 읽을 수 없는가. 보통은 앞의 표시만 읽는다. 표시만으로 모르면(보안 표시가 있거나 목차가 깨졌다) 통째로 읽는다.
pub fn needs_password(mut file: impl Read + Seek) -> bool {
    if let Some(is_locked) = crate::container::is_locked(&mut file) {
        return is_locked;
    }
    let mut bytes = vec![];
    if file.rewind().and_then(|()| file.read_to_end(&mut bytes)).is_err() {
        return false;
    }
    let opened = crate::container::Container::open(&bytes, None);
    matches!(opened, Err(ReadError::Encrypted | ReadError::UnknownEncryption(_)))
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
    info.unmodeled.iter().for_each(|name| inventory.add(*name));
    let mut has_review = false;
    for name in &container.names {
        let own = format!("스트림 {name}");
        if binaries.values().any(|(known, _)| known == name) {
            inventory.add(save::RESOURCE);
            inventory.add_framework(own);
        } else if container.is_review(name) {
            // 구역마다 하나씩이지만 쓰는 사람에게는 하나다.
            inventory.add_framework(own);
            has_review = true;
        } else if names.contains(name) || FRAMEWORK.contains(&&name[..]) || container.is_empty_stream(name) {
            inventory.add_framework(own);
        } else {
            inventory.add(own);
        }
    }
    if has_review {
        inventory.add(REVIEW_NAME);
    }
    let mut source = Source {
        container,
        styles: Arc::new(info.styles),
        setup: info.setup,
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
        tracking: info.tracking,
        homes: HashMap::new(),
    };
    let mut sections = vec![];
    let mut lines = HashMap::new();
    let mut parsed: Vec<(SourceToken, Vec<Record>)> = vec![];
    for (name, stream) in names.iter().zip(&streams) {
        parsed.push((tokens.issue(), record::parse(name, &stream.bytes, &mut limit)?));
    }
    // 메모의 글은 마지막 구역 끝에 있고 그 필드는 어느 구역에나 있을 수 있어 먼저 읽는다.
    let mut memo_texts = HashMap::new();
    for ((name, stream), (token, records)) in names.iter().zip(&streams).zip(&parsed) {
        let (_, tail) = split(name, records)?;
        let mut nothing = HashMap::new();
        let own = (&mut source.tabs, &mut source.ranges, &source.tracking);
        let mut reading = Reading::new(&mut tokens, own, &mut nothing, &mut limit);
        for (number, own) in paragraph::tail_memos(&stream.bytes, tail, &mut reading)? {
            memo_texts.entry(number).or_insert(own);
        }
        let read = (reading.paragraphs, reading.inlines);
        source.keep(*token, read, &mut lines, &mut inventory);
    }
    for ((name, stream), (token, records)) in names.iter().zip(streams).zip(parsed) {
        let (bodies, tail) = split(name, &records)?;
        let own = (&mut source.tabs, &mut source.ranges, &source.tracking);
        let mut reading = Reading::new(&mut tokens, own, &mut memo_texts, &mut limit);
        let defines = |record: &Record| record.level == 1 && stream.bytes[record.data.clone()].starts_with(b"dces");
        if bodies[0].iter().any(defines) {
            reading.masters = paragraph::tail_masters(&stream.bytes, tail, &mut reading)?;
        }
        let body = paragraph::read_list(&stream.bytes, &bodies, &mut reading)?;
        let read = (reading.paragraphs, reading.inlines);
        source.keep(token, read, &mut lines, &mut inventory);
        // 바탕쪽과 메모의 글은 모델에 담긴다.
        if !tail.is_empty() {
            inventory.add_framework(TAIL_NAME);
        }
        let memos = tail::memos(&stream.bytes, tail);
        memos.iter().for_each(|_| inventory.add_framework(MEMO_NAME));
        let tail = tail.first().map_or(stream.bytes.len(), |record| record.start)..stream.bytes.len();
        let definition = setup::read(&stream.bytes, &records);
        sections.push(Arc::new(Section {
            page: definition.page,
            outline: definition.outline,
            setup: definition.setup,
            paragraphs: body.clone(),
            source: Some(token),
        }));
        let own = SectionSource {
            definition,
            paragraphs: body.iter().filter_map(|paragraph| paragraph.source).collect(),
            is_defined: bodies.iter().flat_map(|body| *body).any(|record| {
                let data = &stream.bytes[record.data.clone()];
                record.tag == CTRL_HEADER && data.starts_with(setup::NAME)
            }),
            memos,
            tail,
            header_length: records[0].data.len().max(HEADER_LENGTH),
            stream,
        };
        source.order.push(token);
        source.sections.insert(token, own);
    }
    // 가져간 필드가 없는 메모는 모델에 없다.
    memo_texts.iter().for_each(|_| inventory.add(ORPHAN_NAME));
    let (known, unknown) = source.ranges.counts();
    (0..known).for_each(|_| inventory.add_framework(RANGE_NAME));
    (0..unknown).for_each(|_| inventory.add(UNKNOWN_RANGE_NAME));
    let document = Document {
        sections,
        setup: source.setup.clone(),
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

/// 문서를 저장할 바이트와, 원본의 것들이 어떻게 됐는지
///
/// `settled`에 없는 문단은, 고치지 않았으면 원본의 줄 정보를 그대로 두고 고쳤으면 줄 정보 없이 적는다. 한글은 줄 정보가 없는 문단을 다시 조판한다. 글은 그대로이고 컨트롤의 설정만 바뀐 문단에도 원본의 줄 정보가 남으므로, 줄의 높이가 달라졌으면 새 줄 배치를 주어야 한다.
///
/// 원본이 없는 컨트롤은 모델만으로 쓰고, 모델의 값 가운데 이 형식에 담기지 않는 것은 보고에 적는다. 구역은 더하거나 지우거나 옮겨도 된다.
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
    let original = document;
    let images = save::images_in_styles(&document.styles);
    let mut lost = vec![];
    let settled_charts = chart::settle(document, &|_| None, &mut lost);
    let in_body = save::resources_in_body(&settled_charts);
    let (document, _) = save::portable(&settled_charts);
    // 저장소 안으로 들어간 차트도 옮긴 것이므로 원래 문서에서 센다.
    let (_, moved) = save::portable(original);
    let unused = save::unused_resources(original, moved);
    let gone = in_body - save::resources_in_body(&document);
    if gone > 0 {
        lost.push(format!("내용이 없는 그림과 OLE를 가리키는 개체 {gone}개"));
    }
    // 빈 문서에는 그림이 없으므로, 그림을 뺀 모양 표로 만들고 고친 문서처럼 그림을 더해 저장한다.
    let (plain, carried) = save::without_images(&document.styles);
    let blank = read(&blank::file(&plain, &document.setup, &document.sections)?);
    let blank = blank.map_err(|error| WriteError::Package(format!("빈 문서를 만들지 못했다: {error}")))?;
    let (document, settled, left) = save::adopt(&document, settled, &blank.document);
    lost.extend(left);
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
        lost.extend(inventory.without(save::RESOURCE, moved + unused).left_behind());
    }
    lost.append(&mut report.lost);
    if unused > 0 {
        report.removed.push(format!("쓰지 않는 {} {unused}개", save::RESOURCE));
    }
    Ok((bytes, SaveReport { lost, ..report }))
}

fn write_over(
    document: &Document,
    settled: &SettledLayout,
    source: &Source,
    inventory: Option<&Inventory>,
) -> Result<(Vec<u8>, SaveReport), WriteError> {
    let mut paragraphs = document.sections.iter().flat_map(|section| &section.paragraphs);
    if paragraphs.any(|paragraph| paragraph.nesting() > DEEPEST) {
        return Err(WriteError::TooDeep);
    }

    let mut report = SaveReport::default();
    let settled_charts;
    let mut document = document;
    if document.resources != source.resources {
        settled_charts = chart::settle(document, &|token| source.resource(token), &mut report.lost);
        document = &settled_charts;
    }
    let sections = u16::try_from(document.sections.len()).ok().filter(|count| *count > 0);
    let sections = sections.ok_or_else(|| WriteError::Package("구역의 수가 맞지 않는다".into()))?;
    let own_token = |section: &Section| section.source.filter(|token| source.sections.contains_key(token));
    let tokens: Vec<Option<SourceToken>> = document.sections.iter().map(|own| own_token(own)).collect();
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
    let known_border = document.styles.no_border();
    let next_border = BorderFillId(document.styles.border_fills.as_slice().len() as u32 + 1);
    let no_border = known_border.unwrap_or(next_border);
    let mut uses_no_border = false;
    let every = document.sections.iter().flat_map(|section| &section.paragraphs);
    let alive: HashSet<SourceToken> = every.flat_map(|paragraph| self::tokens(paragraph)).collect();
    let nested_lines = settled.lines.keys().any(|path| !path.is_body());
    let memos = Memos::new(source, document, &tokens, nested_lines);
    if memos.unplaced > 0 {
        report
            .lost
            .push(format!("번호가 겹치는 {MEMO_NAME} {}개", memos.unplaced));
    }
    let mut tracking = source.tracking.clone();
    let fields = pairs_of_fields(document);
    let mut broken_ranges = 0;
    // 구역 끝을 새로 적었거나 지운 구역. 여기서 없어진 목록은 잃은 것이 아니다.
    let mut retold: HashSet<SourceToken> = HashSet::new();
    let folder = source.container.section_folder();
    let mut ids = Ids::default();
    let mut seen_sections: HashSet<SourceToken> = HashSet::new();
    for (index, (section, token)) in document.sections.iter().zip(&tokens).enumerate() {
        let own = token.map(|token| &source.sections[&token]);
        if section.paragraphs.is_empty() {
            return Err(WriteError::EmptySection);
        }
        let name = format!("{folder}/Section{index}");
        let in_place = token.is_some() && source.order.get(index) == token.as_ref();
        let repeated = token.is_some_and(|token| !seen_sections.insert(token));
        let definition = definition_of(section);
        let lines = |at: usize| {
            let path = ParagraphPath::body(index, at);
            settled.lines.get(&path).map(|lines| &lines[..])
        };
        let untouched = own.filter(|own| {
            !repeated
                && own.definition == definition
                && !memos.are_rewritten()
                && !(nested_lines && source.has_nested_changes(section, index, settled))
                && source.is_untouched(section, own, &lines)
        });
        if let Some(own) = untouched {
            ids.mark_section(section);
            report.preserved += section.paragraphs.len();
            if !in_place {
                changed.push(Changed::new(&name, Some(&own.stream), own.stream.bytes.clone()));
                report.rewritten.push(format!("구역 {}의 자리", index + 1));
            }
            continue;
        }
        let mut content = Vec::with_capacity(own.map_or(0, |own| own.stream.bytes.len()));
        let (section, settled, defined_at) = with_definition(section, own, settled, index);
        let mut saving = Saving {
            document,
            section: &section,
            home: *token,
            settled: &settled,
            nested_lines,
            new_definition: own.is_none_or(|own| own.definition != definition),
            defined_at,
            header_length: own.map_or(source.header_length(), |own| own.header_length),
            tail: own.map_or(0, |own| own.tail.start),
            tail_edits: vec![],
            masters: None,
            no_border,
            uses_no_border: &mut uses_no_border,
            ids: &mut ids,
            report: &mut report,
            broken_ranges: &mut broken_ranges,
            tracking: &mut tracking,
            fields: &fields,
        };
        let path = |at| ParagraphPath::body(index, at);
        source.put_list(&section.paragraphs, &path, 0, &mut content, &mut saving);
        let mut edits = std::mem::take(&mut saving.tail_edits);
        // 바탕쪽을 새로 적었거나 메모가 바뀐 때가 아니면 구역 끝은 바뀐 글만 고친다.
        let retell_memos = saving.masters.is_some() || memos.are_rewritten();
        if let Some(masters) = saving.masters.take() {
            retold.extend(token);
            content.extend(masters);
        } else if let Some(own) = own {
            if retell_memos {
                edits.extend(own.memos.iter().map(|memo| (memo.range.clone(), vec![])));
            }
            content.extend(splice(&own.stream.bytes, own.tail.clone(), edits));
        }
        if retell_memos {
            memos.put(index, own, source, &mut content, &mut saving);
        }
        if !in_place || own.is_none_or(|own| content != own.stream.bytes) {
            changed.push(Changed::new(&name, own.map(|own| &own.stream), content));
        }
    }
    let mut styles = Cow::Borrowed(&*document.styles);
    if known_border.is_none() && uses_no_border {
        styles.to_mut().border_fills.push(BorderFill::default());
    }
    if tracking.loses_seconds() {
        // 기록마다 말하면 변경의 수만큼 같은 경고가 뜬다.
        report.lost.push("변경 추적 시각의 초".into());
    }
    let (changes, authors) = tracking.added();
    let more = docinfo::Added {
        binaries,
        changes,
        authors,
    };
    if *styles != *source.styles || !more.is_empty() || tokens.len() != source.order.len() {
        let unreadable = |error: ReadError| WriteError::Package(error.to_string());
        let info = source.container.read(&[DOC_INFO.into()]).map_err(unreadable)?.remove(0);
        let mut limit = PIECE_LIMIT;
        let written = docinfo::rewrite(
            DOC_INFO,
            &info.bytes,
            (&source.styles, &styles),
            &more,
            sections,
            &mut limit,
        );
        let written = written.map_err(unreadable)?;
        let read = docinfo::read_styles(&written).map_err(unreadable)?;
        let lost = read.differences(&styles).into_iter();
        report.lost.extend(lost.map(|table| format!("바뀐 {table}")));
        report.rewritten.push("모양 표".into());
        changed.push(Changed::new(DOC_INFO, Some(&info), written));
    }
    if document.setup != source.setup {
        report.lost.push(CHANGED_SETUP.into());
    }
    let kept: HashSet<SourceToken> = tokens.iter().flatten().copied().collect();
    let moved_memos = |own: &SectionSource| memos.are_rewritten() && !own.memos.is_empty();
    let sources = source.sections.iter().filter(|(_, own)| !own.tail.is_empty());
    let retold = sources.filter(|(token, own)| retold.contains(token) || !kept.contains(token) || moved_memos(own));
    let retold = retold.count();
    let mut removed: Vec<String> = (tokens.len()..source.order.len())
        .map(|index| format!("{folder}/Section{index}"))
        .collect();
    // 본문을 고치면 변경 추적 문서가 따로 둔 본문은 옛것이 된다. 남겨 두면 한글이 그것을 읽어 고친 글이 보이지 않는다.
    // 성진: 거기에만 있는 지운 글을 잃는다. 변경 추적을 고치는 기능을 넣을 때 그 본문을 읽고 함께 고친다.
    let is_body_changed = !removed.is_empty() || changed.iter().any(|own| own.name.starts_with(folder));
    let review = source
        .container
        .names
        .iter()
        .filter(|name| source.container.is_review(name));
    let review: Vec<String> = review.filter(|_| is_body_changed).cloned().collect();
    if !review.is_empty() {
        report.lost.push(REVIEW_NAME.into());
    }
    removed.extend(review);
    // 첫 쪽의 그림은 여기서 새로 그릴 수 없다. 옛것을 두면 지운 내용이 그림으로 남는다. 없어도 한글은 문서를 연다.
    let is_edited = !changed.is_empty() || !removed.is_empty() || !added.is_empty();
    let image = source.container.names.iter().find(|name| *name == PREVIEW_IMAGE);
    removed.extend(image.filter(|_| is_edited).cloned());

    let gone = source.inlines.iter().filter(|(token, _)| !alive.contains(token));
    let gone: Vec<_> = gone.map(|(_, inline)| inline).collect();
    report.removed.extend(gone.iter().map(|inline| inline.name.clone()));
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
        .with(&changed, &removed, &added, &plain, &document.protection, &uncompressed)?;
    if let Some(inventory) = inventory.filter(|_| !changed.is_empty()) {
        let hidden = source.container.protection == Protection::None && document.protection != Protection::None;
        let hidden = if hidden { &PREVIEWS[..] } else { &[] };
        let streams = hidden.iter().copied().chain(removed.iter().map(String::as_str));
        // 원본에 있었지만 없어진 까닭을 아는 것
        let mut explained: Vec<(String, usize)> = streams.map(|name| (format!("스트림 {name}"), 1)).collect();
        explained.extend([
            (RANGE_NAME.into(), broken_ranges),
            (TAIL_NAME.into(), retold),
            (MEMO_NAME.into(), memos.gone + memos.unplaced),
            (REVIEW_NAME.into(), 1),
        ]);
        explained.extend(
            gone.iter()
                .flat_map(|inline| inline.unmodeled.iter().map(|name| ((*name).into(), 1))),
        );
        check_inventory(&bytes, &document.protection, inventory, explained, &mut report)?;
    }
    Ok((bytes, report))
}

fn definition_of(section: &Section) -> Definition {
    Definition {
        page: section.page,
        outline: section.outline,
        setup: section.setup,
    }
}

/// 구역 정의가 있는 구역과, 그 정의의 자리. 정의가 없는 구역이면 첫 문단의 맨 앞에 놓는다. 구역에는 정의가 하나 있어야 한다.
fn with_definition<'a>(
    section: &'a Section,
    own: Option<&SectionSource>,
    settled: &'a SettledLayout,
    index: usize,
) -> (Cow<'a, Section>, Cow<'a, SettledLayout>, Option<Position>) {
    let path = |at| ParagraphPath::body(index, at);
    let found = first_definition(&section.paragraphs, &path);
    // 원본에도 없던 것이면 정할 것이 있을 때만 놓는다.
    let needless = own.is_some_and(|own| !own.is_defined && own.definition == definition_of(section));
    if found.is_some() || needless {
        return (Cow::Borrowed(section), Cow::Borrowed(settled), found);
    }
    let (mut section, mut settled) = (section.clone(), settled.clone());
    if let Some(first) = section.paragraphs.first_mut() {
        let first = Arc::make_mut(first);
        let shape = first.shape_at(0);
        first.insert_inline(0, Inline::Control(Arc::new(new_definition())), Some(shape));
        (first.breaks.section, first.breaks.columns) = (true, true);
    }
    settled.shift(&path(0), 0);
    let at = Position {
        path: path(0),
        offset: 0,
    };
    (Cow::Owned(section), Cow::Owned(settled), Some(at))
}

fn new_definition() -> Control {
    Control {
        kind: ControlKind::SectionStart,
        pair: None,
        source: None,
        lists: vec![],
        table: None,
        frame: None,
        object: None,
        setting: None,
    }
}

/// 문서에 나오는 차례로 처음 있는 구역 정의. 읽을 때 구역의 설정을 거기서 가져온다.
fn first_definition(paragraphs: &[Arc<Paragraph>], path: &dyn Fn(usize) -> ParagraphPath) -> Option<Position> {
    paragraphs.iter().enumerate().find_map(|(at, paragraph)| {
        paragraph.controls().find_map(|(offset, control)| {
            let own = Position { path: path(at), offset };
            if control.kind == ControlKind::SectionStart {
                return Some(own);
            }
            let mut lists = control.lists.iter().enumerate();
            lists.find_map(|(list, inside)| {
                first_definition(&inside.paragraphs, &|at| ParagraphPath::inside(&own, list, at))
            })
        })
    })
}

/// 원본의 한 자리와 거기에 놓을 새 바이트
type Edits = Vec<(Range<usize>, Vec<u8>)>;

/// 원본의 `whole`에서 몇 자리만 바꾼 것
fn splice(stream: &[u8], whole: Range<usize>, mut edits: Edits) -> Vec<u8> {
    // 끼우기(길이 0)는 같은 자리에서 시작하는 바꾸기보다 앞선다. 줄 정보가 없던 문단의 컨트롤을 고치면 둘이 만난다.
    edits.sort_by_key(|(range, _)| (range.start, range.end));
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
    document: &'a Document,
    section: &'a Section,
    /// 이 구역의 원본
    home: Option<SourceToken>,
    settled: &'a SettledLayout,
    /// 본문 밖의 문단에도 줄 배치가 정해졌는가. 아니면 컨트롤 안을 훑지 않아도 된다.
    nested_lines: bool,
    /// 구역 설정이 원본과 다른가
    new_definition: bool,
    /// 구역 설정을 적을 구역 정의의 자리
    defined_at: Option<Position>,
    header_length: usize,
    /// 구역 끝의 목록이 시작하는 자리
    tail: usize,
    /// 구역 끝에 있는 바탕쪽이 바뀐 자리. 컨트롤의 조각 밖이라 따로 모은다.
    tail_edits: Edits,
    /// 구역 정의를 새로 적으면서 새로 적은 구역 끝의 바탕쪽
    masters: Option<Vec<u8>>,
    /// 테두리가 없는 표·칸·영역이 가리킬, 보이지 않는 테두리
    no_border: BorderFillId,
    uses_no_border: &'a mut bool,
    ids: &'a mut Ids,
    report: &'a mut SaveReport,
    /// 한쪽 끝을 잃어 적지 못한 영역의 수
    broken_ranges: &'a mut usize,
    tracking: &'a mut Tracking,
    /// 짝의 이름표로 찾는 필드의 뜻. 끝 표시를 적을 때 쓴다.
    fields: &'a HashMap<SourceToken, Field>,
}

/// 문서의 필드마다 짝의 이름표와 뜻
fn pairs_of_fields(document: &Document) -> HashMap<SourceToken, Field> {
    let mut out = HashMap::new();
    for (_, paragraph) in document.every_paragraph() {
        let fields = paragraph.controls();
        out.extend(fields.filter_map(|(_, own)| Some((own.pair?, own.field()?.clone()))));
    }
    out
}

impl Saving<'_> {
    /// `at`에 있는 구역 정의가 이 구역의 설정을 정하는가
    fn defines(&self, at: &Position) -> bool {
        self.defined_at.as_ref() == Some(at)
    }
}

impl Source {
    /// 구역 `home`에서 읽은 문단과 컨트롤을 담는다.
    fn keep(
        &mut self,
        home: SourceToken,
        (paragraphs, inlines): (HashMap<SourceToken, ParagraphSource>, InlineSources),
        lines: &mut HashMap<SourceToken, Arc<[Line]>>,
        inventory: &mut Inventory,
    ) {
        for (own, read) in paragraphs {
            let tags = read.extra_tags.iter();
            tags.for_each(|tag| inventory.add(format!("모르는 레코드 {tag}")));
            lines.extend(read.lines.clone().map(|stored| (own, stored)));
            self.homes.insert(own, home);
            self.paragraphs.insert(own, read);
        }
        for (own, inline) in inlines {
            inventory.add(format!("{CONTROL}{}", inline.name));
            inline.unmodeled.iter().for_each(|name| inventory.add(*name));
            self.homes.insert(own, home);
            self.inlines.insert(own, inline);
        }
    }

    /// 원본이 없는 문단의 머리의 길이. 이 문서의 다른 문단을 따른다.
    fn header_length(&self) -> usize {
        let lengths = self.sections.values().map(|own| own.header_length);
        lengths.max().unwrap_or(HEADER_LENGTH)
    }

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
        let spans = self.ranges.spans(paragraphs, saving.tracking);
        *saving.broken_ranges += spans.broken.len();
        let broken = spans.broken.iter();
        let broken = broken.map(|at| format!("{}: 한쪽 끝이 지워진 {RANGE_NAME}", save::place(&path(*at))));
        let unknown = spans.unknown.iter();
        let unknown = unknown.map(|at| format!("{}: 원본이 없는 컨트롤 Mark", save::place(&path(*at))));
        saving.report.lost.extend(broken.chain(unknown));
        for (at, paragraph) in paragraphs.iter().enumerate() {
            let start = out.len();
            let path = path(at);
            self.put_paragraph(paragraph, &path, level, &spans.paragraphs[at], out, saving);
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
                && (Arc::ptr_eq(&source.paragraph, paragraph) || same_text(&source.paragraph, paragraph))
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
            spans,
            lines,
            level,
            header_length: saving.header_length,
        };
        let mut fragment = |control: &Control, offset: usize| {
            let at = Position {
                path: path.clone(),
                offset,
            };
            let token = control.source;
            let source = token.and_then(|token| Some((self.inlines.get(&token)?, token)));
            // 필드의 끝은 글 속의 단위가 전부이고, 거기에 시작하는 쪽의 갈래와 번호가 적힌다.
            if let (ControlKind::FieldEnd, None, Some(own)) = (
                control.kind,
                source,
                control.pair.and_then(|pair| saving.fields.get(&pair)),
            ) {
                return Some((field::end_units(own), vec![]));
            }
            let duplicated = source.is_some_and(|(_, token)| !saving.ids.mark_control(token));
            let kept = source.filter(|(source, _)| !duplicated && !self.is_rebuilt(control, source, &at, saving));
            if let Some((source, token)) = kept {
                if let Some(doocom_model::object::Object::Shape(shape)) = control.object.as_deref() {
                    saving.ids.mark_shape(shape);
                }
                let records = self.control_records(paragraph, control, source, token, &at, level + 1, saving)?;
                return Some((source.units.clone(), records));
            }
            let written = self.written_control(paragraph, control, source, duplicated, &at, level + 1, saving);
            // 바꾼 대로 적지 못하면 원본의 것이라도 남긴다.
            let own = written.or_else(|| {
                let (source, token) = source?;
                let records = self.control_records(paragraph, control, source, token, &at, level + 1, saving)?;
                Some((source.units.clone(), records))
            });
            if own.is_none() {
                let place = save::control_place(paragraph, &at);
                saving
                    .report
                    .lost
                    .push(format!("{place}: 원본이 없는 컨트롤 {:?}", control.kind));
            }
            own
        };
        let lost = paragraph::rewrite(paragraph, &rewriting, &mut fragment, out);
        let place = save::place(path);
        let lost = lost.into_iter().map(|what| format!("{place}: {what}"));
        saving.report.lost.extend(lost);
        saving.report.rewritten.push(place);
    }

    /// 옮겨 적을 컨트롤의 레코드. 안의 목록이 바뀌었으면 원본에서 그 문단들의 자리만 바꾼다.
    #[allow(clippy::too_many_arguments)]
    fn control_records(
        &self,
        paragraph: &Paragraph,
        control: &Control,
        source: &InlineSource,
        token: SourceToken,
        at: &Position,
        level: u16,
        saving: &mut Saving,
    ) -> Option<Vec<u8>> {
        let edits = self.list_edits(paragraph, control, source, at, saving);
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
            let Some(token) = control.source else { continue };
            let Some(source) = self.inlines.get(&token) else {
                continue;
            };
            let duplicated = !saving.ids.mark_control(token);
            if (duplicated || self.is_rebuilt(control, source, &at, saving))
                && let Some((_, own)) = self.written_control(
                    paragraph,
                    control,
                    Some((source, token)),
                    duplicated,
                    &at,
                    source.level,
                    saving,
                )
            {
                let place = save::place(path);
                saving
                    .report
                    .rewritten
                    .push(format!("{place}의 {}번째 글자에 있는 {}", offset + 1, source.name));
                edits.push((source.records.clone(), own));
            } else {
                if let Some(doocom_model::object::Object::Shape(shape)) = control.object.as_deref() {
                    saving.ids.mark_shape(shape);
                }
                if !control.lists.is_empty() || !source.lists.is_empty() {
                    edits.extend(self.list_edits(paragraph, control, source, &at, saving));
                }
            }
        }
        edits
    }

    /// 새 레코드의 수준은 원본의 것이다. 조각을 다른 수준으로 옮기는 것은 부르는 쪽이 한꺼번에 한다.
    fn list_edits(
        &self,
        paragraph: &Paragraph,
        control: &Control,
        source: &InlineSource,
        at: &Position,
        saving: &mut Saving,
    ) -> Edits {
        let place = save::control_place(paragraph, at);
        let changed = control.changed_settings(&source.control).into_iter();
        let changed = changed.map(|what| format!("{place}: 바뀐 {what}"));
        saving.report.lost.extend(changed);
        if control.lists.len() != source.lists.len() {
            let lost = format!("{place}: 안의 글 목록이 늘거나 줄어든 컨트롤");
            saving.report.lost.push(lost);
            return vec![];
        }
        let mut edits = vec![];
        for (index, (list, own)) in control.lists.iter().zip(&source.lists).enumerate() {
            // 메모의 글은 문서 끝에 모아 적는다.
            if list.role == ListRole::Memo {
                continue;
            }
            let path = |inside| ParagraphPath::inside(at, index, inside);
            // 문단이 하나도 없는 목록은 두 형식 모두 적을 수 없다.
            if list.paragraphs.is_empty() {
                let lost = format!("{place}: {}번째 글을 비운 것", index + 1);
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
                let lost = format!("{place}: 한 칸에 담을 수 없는 수의 문단");
                saving.report.lost.push(lost);
                continue;
            };
            let mut body = vec![];
            self.put_list(&list.paragraphs, &path, own.level, &mut body, saving);
            let own_edits = [
                (own.header.start..own.header.start + 2, count.to_le_bytes().to_vec()),
                (own.body.clone(), body),
            ];
            let in_tail = control.source.and_then(|token| self.homes.get(&token).copied()) == saving.home;
            match control.kind == ControlKind::SectionStart && in_tail && own.header.start >= saving.tail {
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

/// 컨트롤의 설정과 안의 글만 빼고 모두 같은가. 그러면 문단은 두고 컨트롤만 고친다.
fn same_text(a: &Paragraph, b: &Paragraph) -> bool {
    let same = |(a, b): (&Inline, &Inline)| match (a, b) {
        // 영역의 뜻은 컨트롤이 아니라 문단의 영역 태그에 있어서, 바뀌면 문단을 새로 적어야 한다.
        (Inline::Control(a), Inline::Control(b)) => {
            (a.pair, a.source) == (b.pair, b.source)
                && same_name(a, b)
                && (!ranges::is_mark(a) || a.setting == b.setting)
        }
        (a, b) => a == b,
    };
    a.units() == b.units()
        && a.shapes() == b.shapes()
        && (a.para_shape, a.style, a.breaks, a.source) == (b.para_shape, b.style, b.breaks, b.source)
        && a.merged == b.merged
        && a.inlines().len() == b.inlines().len()
        && a.inlines().iter().zip(b.inlines()).all(same)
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

/// 읽을 때 적어 둔 목록과 저장한 결과를 대조한다. `more`는 지운 컨트롤 말고 없어진 까닭을 아는 것이다. 쓰는 쪽이 스스로 센 것을 믿지 않고 결과를 다시 읽는다.
fn check_inventory(
    bytes: &[u8],
    protection: &Protection,
    inventory: &Inventory,
    more: Vec<(String, usize)>,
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
    for (item, count) in more {
        *explained.entry(item).or_default() += count;
    }
    for (item, count) in &inventory.items {
        let kept = saved.inventory.items.get(item).copied().unwrap_or(0);
        let missing = count.saturating_sub(kept + explained.get(item).copied().unwrap_or(0));
        if missing > 0 {
            report.lost.push(format!("{item} {missing}개"));
        }
    }
    Ok(())
}
