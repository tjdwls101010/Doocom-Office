use crate::{
    ReadError, WriteError, blank,
    header::{self, ResourceNames},
    information,
    package::{PREVIEW_IMAGE, Package, TEXT_LIMIT},
    paragraph::{self, InlineSource, InlineSources, ListSource, OpenSpans, ParagraphSource, Reading},
    setup,
    xml::{ELEMENT_LIMIT, Element, Writer, has_undeclared_prefix, parse},
};
use doocom_model::{
    document::{Document, PageSetup, Section},
    information::Information,
    paragraph::{Control, DEEPEST, Inline, List, ListRole, Paragraph},
    position::{ParagraphPath, Position},
    protection::{Password, Protection},
    resource::{Resource, ResourceData},
    save::{self, CONTROL, Inventory, SaveReport},
    section_setup::SectionSetup,
    source_token::{SourceToken, SourceTokens},
    stored_layout::{Line, SettledLayout, StoredLayout},
    style::{BorderFill, FromOne, NumberingId, Styles},
};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Arc,
};

const HEADER: &str = "Contents/header.xml";
const CONTENT: &str = "Contents/content.hpf";
const PREVIEW: &str = "Preview/PrvText.txt";
/// 내용이 아니라 형식의 뼈대인 파트. 미리보기는 본문에서 만들어진다.
const FRAMEWORK: [&str; 7] = [
    "mimetype",
    "version.xml",
    "settings.xml",
    "META-INF/",
    "Preview/",
    HEADER,
    CONTENT,
];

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
    package: Package,
    styles: Arc<Styles>,
    /// 연 순간의 내용으로 만든 미리보기 글
    preview: String,
    /// 그림을 가리키는 이름
    names: ResourceNames,
    resources: Arc<FromOne<Resource>>,
    information: Arc<Information>,
    /// 그림과 OLE 개체가 든 파트의 이름
    files: HashMap<SourceToken, String>,
    /// 문서 순서대로
    order: Vec<SourceToken>,
    sections: HashMap<SourceToken, SectionSource>,
    paragraphs: HashMap<SourceToken, ParagraphSource>,
    inlines: InlineSources,
    /// 문단과 컨트롤이 어느 구역에서 왔는지
    homes: HashMap<SourceToken, SourceToken>,
    /// 문단 뒤에서 다음 문단까지 있던 것. 한글은 붙여 쓰지만 다른 프로그램은 줄을 바꾸기도 한다.
    gaps: HashMap<SourceToken, String>,
}

/// 구역이나 바탕쪽 파트의 원본. 바탕쪽은 글과 자리만 뜻이 있다.
#[derive(Debug)]
struct SectionSource {
    part: String,
    page: PageSetup,
    outline: Option<NumberingId>,
    setup: SectionSetup,
    text: String,
    /// 문단 요소의 이름 공간 접두사. `hp:`처럼 쌍점까지다.
    prefix: String,
    /// 첫 문단 앞에서 끝나는 자리와 마지막 문단 뒤에서 시작하는 자리
    body: Range<usize>,
}

pub fn read(bytes: &[u8]) -> Result<Opened, ReadError> {
    read_with(bytes, None)
}

/// 암호 문서는 `password`로 푼다. 암호가 없는 문서면 쓰지 않는다.
pub fn read_with(bytes: &[u8], password: Option<&Password>) -> Result<Opened, ReadError> {
    let package = Package::open(bytes, password)?;
    if !package.has(HEADER) {
        return Err(ReadError::NotHwpx);
    }
    let (mut size, mut elements) = (TEXT_LIMIT, ELEMENT_LIMIT);
    let content = parse(CONTENT, &package.read_text(CONTENT, &mut size)?, &mut elements)?;
    let mut tokens = SourceTokens::new();
    let (names, resources, files) = resources(&package, &content, &mut tokens);
    let styles = header::read(&package.read_text(HEADER, &mut size)?, &names, &mut elements)?;
    let (styles, resources) = (Arc::new(styles), Arc::new(resources));
    let information = Arc::new(information::read(&content));
    let parts = section_parts(&package, &content)?;

    let mut inventory = Inventory::default();
    for name in information::unknown(&content) {
        inventory.add(format!("문서 정보의 {name}"));
    }
    for name in &package.names {
        let own = format!("파트 {name}");
        if files.values().any(|known| known == name) {
            inventory.add(save::RESOURCE);
            inventory.add_framework(own);
        } else if parts.contains(name) || FRAMEWORK.iter().any(|known| name.starts_with(known)) {
            inventory.add_framework(own);
        } else {
            inventory.add(own);
        }
    }
    let mut document = Document {
        sections: vec![],
        styles: styles.clone(),
        resources: resources.clone(),
        information: information.clone(),
        protection: package.protection.clone(),
    };
    let mut lines = HashMap::new();
    let listed = names.clone();
    let mut source = Source {
        package,
        styles,
        preview: String::new(),
        names,
        resources,
        information,
        files,
        order: vec![],
        sections: HashMap::new(),
        paragraphs: HashMap::new(),
        inlines: HashMap::new(),
        homes: HashMap::new(),
        gaps: HashMap::new(),
    };
    let mut master_parts = HashSet::new();
    for part in parts {
        let text = source.package.read_text(&part, &mut size)?;
        let root = parse(&part, &text, &mut elements)?;
        let token = tokens.issue();
        let (mut masters, mut master_pages) = (vec![], vec![]);
        let settings = root.descendants().find(|e| e.name == "secPr");
        let named = settings.into_iter().flat_map(Element::elements);
        for id in named
            .filter(|e| e.name == "masterPage")
            .filter_map(|e| e.attribute("idRef"))
        {
            let own = part_of(&source.package, &content, id);
            // 두 구역이 함께 쓰는 바탕쪽은 앞 구역의 것으로 본다. 두 곳에서 다르게 고칠 수 없게 한다.
            let Some(own) = own.filter(|own| master_parts.insert(own.clone())) else {
                continue;
            };
            let text = source.package.read_text(&own, &mut size)?;
            let root = parse(&own, &text, &mut elements)?;
            let list = root.child("subList").into_iter().flat_map(Element::elements);
            let bodies: Vec<&Element> = list.filter(|e| e.name == "p").collect();
            let (Some(first), Some(last)) = (bodies.first(), bodies.last()) else {
                continue;
            };
            let home = tokens.issue();
            let mut reading = Reading::new(&text, &listed, &mut tokens);
            reading.depth = 1;
            let paragraphs = paragraph::read_list(&bodies, &mut reading);
            master_pages.push(setup::master_page(&root));
            masters.push(ListSource {
                body: first.range.start..last.range.end,
                home: Some(home),
                list: List {
                    role: ListRole::MasterPage,
                    paragraphs,
                },
            });
            source.keep(reading, home, &mut lines, &mut inventory);
            let own = section_source(own, PageSetup::default(), text, &bodies, &root);
            source.sections.insert(home, own);
        }
        let bodies: Vec<&Element> = root.elements().filter(|e| e.name == "p").collect();
        let mut reading = Reading::new(&text, &listed, &mut tokens);
        reading.masters = masters;
        reading.master_pages = master_pages;
        let paragraphs = paragraph::read_list(&bodies, &mut reading);
        source.keep(reading, token, &mut lines, &mut inventory);
        let page = setup::page(&root);
        let setup = settings.map_or(SectionSetup::default(), setup::read);
        let outline = settings.map_or(0, |e| e.number("outlineShapeIDRef"));
        let outline = (outline != 0).then_some(NumberingId(outline));
        document.sections.push(Arc::new(Section {
            page,
            outline,
            setup,
            paragraphs,
            source: Some(token),
        }));
        let own = SectionSource {
            outline,
            setup,
            ..section_source(part, page, text, &bodies, &root)
        };
        source.sections.insert(token, own);
        source.order.push(token);
    }
    let stored_layout = StoredLayout {
        opened: document.clone(),
        lines,
    };
    source.preview = save::preview(&document);
    Ok(Opened {
        document,
        stored_layout,
        source,
        inventory,
    })
}

/// 목차에 적힌 그림과 OLE 개체, 그 뒤에 차트. 본문과 모양 표는 목차의 이름으로 이것들을 가리킨다.
fn resources(
    package: &Package,
    content: &Element,
    tokens: &mut SourceTokens,
) -> (ResourceNames, FromOne<Resource>, HashMap<SourceToken, String>) {
    let (mut names, mut files, mut resources) = (vec![], HashMap::new(), vec![]);
    for item in content.descendants().filter(|e| e.name == "item") {
        let (Some(id), Some(href)) = (item.attribute("id"), item.attribute("href")) else {
            continue;
        };
        if item.attribute("isEmbeded").is_none() && !href.starts_with("BinData/") {
            continue;
        }
        let embedded = item.attribute("isEmbeded") != Some("0");
        // 밖에 있다고 적고 안에 넣어 둔 것도 있다.
        let data = if package.has(href) {
            let token = tokens.issue();
            files.insert(token, href.to_owned());
            ResourceData::Stored(token)
        } else if embedded {
            ResourceData::Missing
        } else {
            ResourceData::Linked(href.to_owned())
        };
        let extension = href.rsplit_once('.').map_or("", |(_, extension)| extension);
        names.push(id.to_owned());
        resources.push(Resource {
            extension: extension.to_lowercase(),
            data,
        });
    }
    // 차트의 자료는 목차에 없고, 본문이 파트의 이름으로 가리킨다. 모양 표가 쓰는 번호가 밀리지 않게 맨 뒤에 둔다.
    let charts = package.names.iter().filter(|name| name.starts_with("Chart/"));
    for name in charts
        .filter(|name| !files.values().any(|known| known == *name))
        .cloned()
        .collect::<Vec<_>>()
    {
        let token = tokens.issue();
        resources.push(Resource {
            extension: "xml".into(),
            data: ResourceData::Stored(token),
        });
        names.push(name.clone());
        files.insert(token, name);
    }
    (ResourceNames::Listed(names), resources.into(), files)
}

/// 목차에서 이 이름으로 적힌 파트
fn part_of(package: &Package, content: &Element, id: &str) -> Option<String> {
    let mut items = content.descendants().filter(|e| e.name == "item");
    let href = items.find(|e| e.attribute("id") == Some(id))?.attribute("href")?;
    let known = [href.to_owned(), format!("Contents/{href}")];
    known.into_iter().find(|name| package.has(name))
}

/// 구역 파트의 이름을 문서 순서대로
fn section_parts(package: &Package, content: &Element) -> Result<Vec<String>, ReadError> {
    let order = content
        .descendants()
        .filter(|e| e.name == "itemref")
        .filter_map(|e| e.attribute("idref"));
    let mut parts: Vec<String> = vec![];
    for name in order
        .filter_map(|id| part_of(package, content, id))
        .filter(|name| is_section(name))
    {
        // 같은 구역을 거듭 가리키면 작은 파일이 끝없이 불어나고, 저장할 때 무엇을 적어야 할지도 알 수 없다.
        if parts.contains(&name) {
            return Err(ReadError::Damaged(format!("{name}을 두 번 가리킨다")));
        }
        parts.push(name);
    }
    if parts.is_empty() {
        return Err(ReadError::Damaged("구역이 없다".into()));
    }
    Ok(parts)
}

fn is_section(name: &str) -> bool {
    let file = name.rsplit('/').next().unwrap_or(name);
    let digits = file.strip_prefix("section").and_then(|rest| rest.strip_suffix(".xml"));
    digits.is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

fn section_source(
    part: String,
    page: PageSetup,
    text: String,
    paragraphs: &[&Element],
    root: &Element,
) -> SectionSource {
    // 문단이 없는 구역이면 여는 태그 바로 뒤가 본문 자리다.
    let start = paragraphs.first().map_or(root.open.end, |p| p.range.start);
    let end = paragraphs.last().map_or(start, |p| p.range.end);
    let tag = paragraphs.first().map_or("", |p| &text[p.open.clone()]);
    let name = tag
        .trim_start_matches('<')
        .split(|c: char| c.is_whitespace() || c == '>')
        .next()
        .unwrap_or("");
    let prefix = name
        .rsplit_once(':')
        .map_or(String::new(), |(prefix, _)| format!("{prefix}:"));
    SectionSource {
        part,
        page,
        outline: None,
        setup: SectionSetup::default(),
        text,
        prefix,
        body: start..end,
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
    let (mut document, moved) = save::portable(document);
    if document.styles.no_border().is_none() {
        Arc::make_mut(&mut document.styles)
            .border_fills
            .push(BorderFill::default());
    }
    // 빈 문서에는 그림이 없으므로, 그림을 뺀 모양 표로 만들고 고친 문서처럼 그림을 더해 저장한다.
    let (plain, carried) = save::without_images(&document.styles);
    let blank = read(&blank::package(&plain, &document.sections)?);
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
    let mut changed: Vec<(String, Vec<u8>)> = vec![];
    let mut names = source.names.clone();
    let added = save::added_resources(&source.resources, &document.resources).unwrap_or_else(|| {
        report.lost.push("바뀐 그림 목록".into());
        &[]
    });
    if !added.is_empty() || document.information != source.information {
        changed.extend(source.content_with(added, &document.information, &mut names, &mut report)?);
    }
    if document.styles != source.styles {
        let header = source.header_with(&document.styles, &names, &mut report)?;
        changed.push((HEADER.to_owned(), header.into_bytes()));
    }
    let mut alive = HashSet::new();
    for (index, (section, token)) in document.sections.iter().zip(&source.order).enumerate() {
        let own = &source.sections[token];
        if section.page != own.page {
            report.lost.push(format!("구역 {}: 바뀐 편집 용지", index + 1));
        }
        if section.outline != own.outline {
            report.lost.push(format!("구역 {}: 바뀐 개요 번호", index + 1));
        }
        if section.setup != own.setup {
            report.lost.push(format!("구역 {}: 바뀐 구역 설정", index + 1));
        }
        alive.extend(section.paragraphs.iter().flat_map(|paragraph| tokens(paragraph)));
        let mut saving = Saving {
            settled,
            nested_lines: settled.lines.keys().any(|path| !path.is_body()),
            home: own,
            parts: vec![],
            report: &mut report,
        };
        let mut xml = own.text[..own.body.start].to_owned();
        xml.push_str(&source.list_xml(&section.paragraphs, &|at| ParagraphPath::body(index, at), &mut saving));
        xml.push_str(&own.text[own.body.end..]);
        let masters = saving.parts.into_iter().map(|(home, edit)| {
            let part = &source.sections[&home];
            (part, splice(&part.text, 0..part.text.len(), vec![edit]))
        });
        for (part, xml) in [(own, xml)].into_iter().chain(masters) {
            if xml == part.text {
                continue;
            }
            // 한글의 파일은 이름 공간을 모두 뿌리에 선언한다. 다른 프로그램이 문단 안에서 선언한 것은 조각만 옮기면 떨어져 나가므로, 열리지 않는 파일을 만드느니 멈춘다.
            if has_undeclared_prefix(&xml) && !has_undeclared_prefix(&part.text) {
                return Err(WriteError::Package(format!(
                    "{}에 이름 공간이 선언되지 않은 요소가 생긴다",
                    part.part
                )));
            }
            changed.push((part.part.clone(), xml.into_bytes()));
        }
    }
    let gone = source.inlines.iter().filter(|(token, _)| !alive.contains(token));
    report.removed.extend(gone.map(|(_, inline)| inline.name.clone()));
    report.removed.sort();

    // 고친 문서에 옛 미리보기 글이 남으면 지운 내용이 파일에 남는다.
    let preview = save::preview(document);
    if preview != source.preview && source.package.has(PREVIEW) {
        changed.push((PREVIEW.to_owned(), preview.into_bytes()));
    }
    let bytes = source.package.with(&changed, &document.protection)?;
    if let Some(inventory) = inventory {
        let hidden = source.package.protection == Protection::None && document.protection != Protection::None;
        check_inventory(&bytes, &document.protection, inventory, hidden, &mut report)?;
    }
    Ok((bytes, report))
}

/// 원본의 한 자리와 거기에 놓을 새 글
type Edits = Vec<Edit>;
type Edit = (Range<usize>, String);

/// 원본의 `whole`에서 몇 자리만 바꾼 글
fn splice(text: &str, whole: Range<usize>, mut edits: Edits) -> String {
    edits.sort_by_key(|(range, _)| range.start);
    let (mut out, mut done) = (String::new(), whole.start);
    for (range, own) in edits {
        out.push_str(&text[done..range.start]);
        out.push_str(&own);
        done = range.end;
    }
    out.push_str(&text[done..whole.end]);
    out
}

/// 구역 하나를 저장하는 동안의 주변
struct Saving<'a> {
    settled: &'a SettledLayout,
    /// 본문 밖의 문단에도 줄 배치가 정해졌는가. 아니면 컨트롤 안을 훑지 않아도 된다.
    nested_lines: bool,
    /// 지금 적고 있는 파트
    home: &'a SectionSource,
    /// 다른 파트에 있는 바탕쪽이 바뀐 자리. 파트마다 목록이 하나다.
    parts: Vec<(SourceToken, Edit)>,
    report: &'a mut SaveReport,
}

impl Source {
    /// 파트 하나에서 읽은 것들의 원본을 `home`의 것으로 적어 둔다.
    fn keep(
        &mut self,
        reading: Reading,
        home: SourceToken,
        lines: &mut HashMap<SourceToken, Arc<[Line]>>,
        inventory: &mut Inventory,
    ) {
        self.gaps.extend(reading.gaps);
        for (own, read) in reading.paragraphs {
            let extras = read.extra_names.iter();
            extras.for_each(|name| inventory.add(format!("문단의 {name}")));
            lines.extend(read.lines.clone().map(|stored| (own, stored)));
            self.homes.insert(own, home);
            self.paragraphs.insert(own, read);
        }
        for (own, inline) in reading.inlines {
            inventory.add(format!("{CONTROL}{}", inline.name));
            self.homes.insert(own, home);
            self.inlines.insert(own, inline);
        }
    }

    /// 원본에 든 그림이나 OLE 개체의 내용. 다른 문서의 것이거나 깨져 있으면 `None`이다.
    pub fn resource(&self, token: SourceToken) -> Option<Vec<u8>> {
        self.package.read_bytes(self.files.get(&token)?).ok()
    }

    /// 문서 정보를 고치고 그림을 더한 목차와, 그 그림들의 파트. 새 그림의 이름을 `names`에 더한다.
    fn content_with(
        &self,
        added: &[Resource],
        information: &Information,
        names: &mut ResourceNames,
        report: &mut SaveReport,
    ) -> Result<Vec<(String, Vec<u8>)>, WriteError> {
        let unreadable = |error: ReadError| WriteError::Package(error.to_string());
        let (mut size, mut elements) = (TEXT_LIMIT, ELEMENT_LIMIT);
        let text = self.package.read_text(CONTENT, &mut size).map_err(unreadable)?;
        let content = parse(CONTENT, &text, &mut elements).map_err(unreadable)?;
        let manifest = content.child("manifest");
        let last = manifest.and_then(|manifest| manifest.elements().last());
        let last = last.ok_or_else(|| WriteError::Package(format!("{CONTENT}에 목록이 없다")))?;
        let tag = &text[last.open.clone()];
        let prefix = tag
            .trim_start_matches('<')
            .split(':')
            .next()
            .filter(|_| tag.contains(':'));
        let prefix = prefix.map_or(String::new(), |prefix| format!("{prefix}:"));
        let mut writer = Writer { out: String::new() };
        let mut parts = vec![];
        for own in added {
            let taken = |id: &String| content.descendants().any(|e| e.attribute("id") == Some(id));
            let id = names.add(taken);
            let path = format!("BinData/{id}.{}", own.extension);
            let (path, inside) = match &own.data {
                ResourceData::New(bytes) => {
                    parts.push((path.clone(), bytes.to_vec()));
                    (path, 1)
                }
                ResourceData::Linked(path) => (path.clone(), 0),
                ResourceData::Stored(_) | ResourceData::Missing => {
                    report.lost.push(format!("내용을 모르는 {}", save::RESOURCE));
                    (String::new(), 0)
                }
            };
            let media = match &own.extension[..] {
                "ole" => "application/ole".to_owned(),
                extension => format!("image/{extension}"),
            };
            writer.leaf(
                &format!("{prefix}item"),
                &[
                    ("id", &id),
                    ("href", &path),
                    ("media-type", &media),
                    ("isEmbeded", &inside),
                ],
            );
            report.rewritten.push(save::RESOURCE.into());
        }
        let mut edits = vec![(last.range.end..last.range.end, writer.out)];
        match information::edits(&content, &self.information, information, &prefix) {
            Some(own) => {
                report
                    .rewritten
                    .extend((!own.is_empty()).then(|| "문서 정보".to_owned()));
                edits.extend(own);
            }
            None => report.lost.push("바뀐 문서 정보".into()),
        }
        parts.push((CONTENT.to_owned(), splice(&text, 0..text.len(), edits).into_bytes()));
        Ok(parts)
    }

    /// 모양 표를 고쳐 넣은 `header.xml`
    fn header_with(
        &self,
        styles: &Styles,
        names: &ResourceNames,
        report: &mut SaveReport,
    ) -> Result<String, WriteError> {
        let unreadable = |error: ReadError| WriteError::Package(error.to_string());
        let (mut size, mut elements) = (TEXT_LIMIT, ELEMENT_LIMIT);
        let original = self.package.read_text(HEADER, &mut size).map_err(unreadable)?;
        let written = header::rewrite(&original, &self.styles, styles, names, &mut elements).map_err(unreadable)?;
        let read = header::read(&written, names, &mut elements).map_err(unreadable)?;
        let lost = read.differences(styles).into_iter();
        report.lost.extend(lost.map(|table| format!("바뀐 {table}")));
        report.rewritten.push("모양 표".into());
        if has_undeclared_prefix(&written) && !has_undeclared_prefix(&original) {
            return Err(WriteError::Package(format!(
                "{HEADER}에 이름 공간이 선언되지 않은 요소가 생긴다"
            )));
        }
        Ok(written)
    }

    /// 이어진 문단들. `path`는 목록에서의 순번을 길로 바꾼다.
    fn list_xml(
        &self,
        paragraphs: &[Arc<Paragraph>],
        path: &dyn Fn(usize) -> ParagraphPath,
        saving: &mut Saving,
    ) -> String {
        let mut open = OpenSpans::default();
        let mut xml = String::new();
        for (at, paragraph) in paragraphs.iter().enumerate() {
            xml.push_str(&self.paragraph_xml(paragraph, &path(at), &mut open, saving));
            if at + 1 < paragraphs.len() {
                let gap = paragraph.source.and_then(|token| self.gaps.get(&token));
                xml.push_str(gap.map_or("", String::as_str));
            }
        }
        xml
    }

    fn paragraph_xml(
        &self,
        paragraph: &Arc<Paragraph>,
        path: &ParagraphPath,
        open: &mut OpenSpans,
        saving: &mut Saving,
    ) -> String {
        let lines = saving.settled.lines.get(path).map(|lines| &lines[..]);
        let original = paragraph.source.and_then(|token| {
            let source = self.paragraphs.get(&token)?;
            Some((source, self.text_of(token)?))
        });
        let place = save::place(path);
        if let Some((source, text)) = original
            // 앞 문단에서 시작한 영역이 지나가면 그 속성을 이 문단에도 적어야 한다.
            && open.is_empty()
            && (Arc::ptr_eq(&source.paragraph, paragraph) || source.paragraph.same_outside(paragraph))
        {
            // 바깥이 그대로면 컨트롤 안의 바뀐 문단만 원본의 그 자리에 끼운다.
            let mut edits = self.inside_edits(paragraph, path, saving);
            let same_lines = lines.is_none() || lines == source.lines.as_deref();
            if !same_lines {
                saving.report.rewritten.push(format!("{place}의 줄 배치"));
                edits.push(paragraph::line_edit(source, text, lines, &saving.home.prefix));
            } else if edits.is_empty() {
                saving.report.preserved += 1;
            }
            return splice(text, source.range.clone(), edits);
        }
        let prefix = saving.home.prefix.clone();
        let mut fragment = |inline: &Inline, offset: usize| {
            let token = match inline {
                Inline::Tab(tab) => tab.source,
                Inline::Control(control) => control.source,
            }?;
            let source = self.inlines.get(&token)?;
            if let (Inline::Control(control), Some(own)) = (inline, &source.control) {
                let changed = control.changed_settings(own).into_iter();
                saving
                    .report
                    .lost
                    .extend(changed.map(|what| format!("{place}: 바뀐 {what}")));
            }
            let own = match inline {
                Inline::Control(control) if !control.lists.is_empty() || !source.lists.is_empty() => {
                    let at = Position {
                        path: path.clone(),
                        offset,
                    };
                    self.control_xml(control, source, token, &at, saving)?
                }
                _ => source.fragment(self.text_of(token)?),
            };
            Some((source.place(), own))
        };
        let written = paragraph::rewrite(paragraph, lines, original, &mut fragment, &prefix, open);
        let lost = written.lost.into_iter().map(|what| format!("{place}: {what}"));
        saving.report.lost.extend(lost);
        saving.report.rewritten.push(place);
        written.xml
    }

    /// 옮겨 적을 컨트롤. 안의 목록이 바뀌었으면 원본의 조각에서 그 문단들의 자리만 바꾼다.
    fn control_xml(
        &self,
        control: &Control,
        source: &InlineSource,
        token: SourceToken,
        at: &Position,
        saving: &mut Saving,
    ) -> Option<String> {
        let edits = self.list_edits(control, source, at, saving);
        Some(splice(self.text_of(token)?, source.range(), edits))
    }

    /// 문단의 컨트롤들에서 안의 글이 바뀐 자리와 새 글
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

    fn list_edits(&self, control: &Control, source: &InlineSource, at: &Position, saving: &mut Saving) -> Edits {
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
            if list.paragraphs != own.list.paragraphs || (saving.nested_lines && new_lines(saving)) {
                let part = own.home.and_then(|home| Some((home, self.sections.get(&home)?)));
                let Some((home, part)) = part else {
                    edits.push((own.body.clone(), self.list_xml(&list.paragraphs, &path, saving)));
                    continue;
                };
                let mut inside = Saving {
                    home: part,
                    parts: vec![],
                    report: &mut *saving.report,
                    ..*saving
                };
                let xml = self.list_xml(&list.paragraphs, &path, &mut inside);
                saving.parts.push((home, (own.body.clone(), xml)));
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

    fn text_of(&self, token: SourceToken) -> Option<&str> {
        Some(&self.sections.get(self.homes.get(&token)?)?.text)
    }
}

/// 문단과 그 안의 문단들에 있는 컨트롤과 탭의 이름표
fn tokens(paragraph: &Paragraph) -> Vec<SourceToken> {
    let mut out = vec![];
    for inline in paragraph.inlines() {
        match inline {
            Inline::Control(control) => {
                out.extend(control.source);
                let inside = control.lists.iter().flat_map(|list| &list.paragraphs);
                inside.for_each(|paragraph| out.extend(tokens(paragraph)));
            }
            Inline::Tab(tab) => out.extend(tab.source),
        }
    }
    out
}

/// 읽을 때 적어 둔 목록과 저장한 결과를 대조한다. 쓰는 쪽이 스스로 센 것을 믿지 않고 결과를 다시 읽는다.
/// `hidden`이면 암호를 걸면서 미리보기 그림을 뺐다.
fn check_inventory(
    bytes: &[u8],
    protection: &Protection,
    inventory: &Inventory,
    hidden: bool,
    report: &mut SaveReport,
) -> Result<(), WriteError> {
    let saved = read_with(bytes, protection.password())
        .map_err(|error| WriteError::Package(format!("저장한 결과를 다시 읽지 못했다: {error}")))?;
    let preview = format!("파트 {PREVIEW_IMAGE}");
    let expected = inventory
        .items
        .iter()
        .filter(|(item, _)| !(hidden && item.starts_with(&preview)));
    for (item, count) in expected {
        let kept = saved.inventory.items.get(item).copied().unwrap_or(0);
        let removed = item
            .strip_prefix("컨트롤 ")
            .map_or(0, |name| report.removed.iter().filter(|r| *r == name).count());
        if kept + removed < *count {
            report.lost.push(format!("{item} {}개", count - kept - removed));
        }
    }
    Ok(())
}
