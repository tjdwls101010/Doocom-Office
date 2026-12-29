use crate::{
    ReadError,
    header::{self, ResourceNames},
    information,
    manifest::{self, CONTENT},
    package::{Package, TEXT_LIMIT},
    paragraph::{self, InlineSources, ListSource, MasterSource, ParagraphSource, Reading},
    setup::{self, Definition, MEMO_SHAPE},
    sub_list,
    track::Tracking,
    xml::{ELEMENT_LIMIT, Element, name_of, parse},
};
use doocom_model::{
    document::{Document, Section},
    document_setup::DocumentSetup,
    information::Information,
    number::MasterPage,
    paragraph::{List, ListRole},
    protection::Password,
    resource::Resource,
    save::{self, CONTROL, Inventory},
    source_token::{SourceToken, SourceTokens},
    stored_layout::{Line, StoredLayout},
    style::{FromOne, Styles},
};
use std::{
    collections::{HashMap, HashSet},
    io::{Read, Seek},
    ops::Range,
    sync::Arc,
};

pub const HEADER: &str = "Contents/header.xml";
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
    pub(crate) package: Package,
    pub(crate) styles: Arc<Styles>,
    pub(crate) setup: DocumentSetup,
    /// 연 순간의 내용으로 만든 미리보기 글
    pub(crate) preview: String,
    /// 그림을 가리키는 이름
    pub(crate) names: ResourceNames,
    pub(crate) resources: Arc<FromOne<Resource>>,
    pub(crate) information: Arc<Information>,
    /// 그림과 OLE 개체가 든 파트의 이름
    files: HashMap<SourceToken, String>,
    /// 문서 순서대로
    pub(crate) order: Vec<SourceToken>,
    pub(crate) sections: HashMap<SourceToken, SectionSource>,
    pub(crate) paragraphs: HashMap<SourceToken, ParagraphSource>,
    pub(crate) inlines: InlineSources,
    /// 문단과 컨트롤이 어느 구역에서 왔는지
    homes: HashMap<SourceToken, SourceToken>,
    /// 문단 뒤에서 다음 문단까지 있던 것. 한글은 붙여 쓰지만 다른 프로그램은 줄을 바꾸기도 한다.
    pub(crate) gaps: HashMap<SourceToken, String>,
    pub(crate) tracking: Tracking,
}

/// 구역이나 바탕쪽 파트의 원본
#[derive(Debug)]
pub(crate) struct SectionSource {
    pub part: String,
    pub text: String,
    /// 문단 요소의 이름 공간 접두사. `hp:`처럼 쌍점까지다.
    pub prefix: String,
    /// 뿌리의 여는 태그
    pub root: Range<usize>,
    /// 첫 문단 앞에서 끝나는 자리와 마지막 문단 뒤에서 시작하는 자리
    pub body: Range<usize>,
    pub kind: PartKind,
}

#[derive(Debug)]
#[allow(clippy::large_enum_variant, reason = "파트마다 하나뿐이다")]
pub(crate) enum PartKind {
    Section {
        values: Definition,
        /// 그 값을 정한 구역 정의. 다른 프로그램이 만든 문서에는 없기도 하다.
        definition: Option<SourceToken>,
    },
    Master {
        /// 구역 정의가 이 파트를 부르는 이름
        id: String,
        page: MasterPage,
    },
}

/// 한글이 늘 만드는 매크로 파트이고 사용자가 적은 일이 없는가
fn is_idle_macro(package: &Package, name: &str) -> bool {
    let text = name
        .starts_with("Scripts/")
        .then(|| package.read_bytes(name).ok())
        .flatten();
    // 한글은 두 바이트 글로 적는다.
    text.is_some_and(|bytes| {
        let (units, rest) = bytes.as_chunks::<2>();
        let units: Vec<u16> = units.iter().map(|own| u16::from_le_bytes(*own)).collect();
        let wide = rest.is_empty()
            && String::from_utf16(&units).is_ok_and(|text| save::is_idle_macro(text.trim_start_matches('\u{FEFF}')));
        wide || str::from_utf8(&bytes).is_ok_and(save::is_idle_macro)
    })
}

pub fn read(bytes: &[u8]) -> Result<Opened, ReadError> {
    read_with(bytes, None)
}

/// 암호가 걸려 본문을 읽을 수 없는가. 본문은 읽지도 풀지도 않는다.
pub fn needs_password(file: impl Read + Seek) -> bool {
    matches!(
        crate::package::is_locked(file),
        Ok(true) | Err(ReadError::UnknownEncryption(_))
    )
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
    let (names, resources, files) = manifest::resources(&package, &content, &mut tokens);
    let header = package.read_text(HEADER, &mut size)?;
    let has_changes = header.contains("trackChange ");
    let header = parse(HEADER, &header, &mut elements)?;
    let styles = header::read_tables(&header, &names)?;
    let tracking = match has_changes {
        true => Tracking::read(&header),
        false => Tracking::default(),
    };
    let (setup, unmodeled) = header::read_settings(&header);
    let (styles, resources) = (Arc::new(styles), Arc::new(resources));
    let information = Arc::new(information::read(&content));
    let items = manifest::Items::of(&content);
    let parts = manifest::section_parts(&package, &content, &items)?;

    let mut inventory = Inventory::default();
    unmodeled.into_iter().for_each(|name| inventory.add(name));
    for name in information::unknown(&content) {
        inventory.add(format!("문서 정보의 {name}"));
    }
    let stored: HashSet<&String> = files.values().collect();
    let sections: HashSet<&String> = parts.iter().collect();
    for name in &package.names {
        let own = format!("파트 {name}");
        if stored.contains(name) {
            inventory.add(save::RESOURCE);
            inventory.add_framework(own);
        } else if sections.contains(name)
            || FRAMEWORK.iter().any(|known| name.starts_with(known))
            || name.ends_with('/')
            || is_idle_macro(&package, name)
        {
            inventory.add_framework(own);
        } else {
            inventory.add(own);
        }
    }
    let mut document = Document {
        sections: vec![],
        setup: setup.clone(),
        styles: styles.clone(),
        resources: resources.clone(),
        information: information.clone(),
        protection: package.protection.clone(),
    };
    let mut lines = HashMap::new();
    let (listed, tracked) = (names.clone(), tracking.clone());
    let mut source = Source {
        package,
        styles,
        setup,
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
        tracking,
    };
    let mut master_parts = HashSet::new();
    for part in parts {
        let text = source.package.read_text(&part, &mut size)?;
        let root = parse(&part, &text, &mut elements)?;
        let token = tokens.issue();
        let mut masters = vec![];
        let settings = root.descendants().find(|e| e.name == "secPr");
        let named = settings.into_iter().flat_map(Element::elements);
        let mut own_parts = HashSet::new();
        for id in named
            .filter(|e| e.name == "masterPage")
            .filter_map(|e| e.attribute("idRef"))
        {
            let own = items.part(&source.package, id);
            let Some(own) = own.filter(|own| own_parts.insert(own.clone())) else {
                continue;
            };
            // 두 구역이 함께 쓰는 바탕쪽은 앞 구역의 것으로 본다. 두 곳에서 다르게 고칠 수 없게 한다. 뒤 구역에서는 다른 형식으로 옮기지 못한다.
            if !master_parts.insert(own.clone()) {
                inventory.add("다른 구역과 함께 쓰는 바탕쪽");
                continue;
            }
            let text = source.package.read_text(&own, &mut size)?;
            let root = parse(&own, &text, &mut elements)?;
            let list = root.child("subList").into_iter().flat_map(Element::elements);
            let bodies: Vec<&Element> = list.filter(|e| e.name == "p").collect();
            let (Some(first), Some(last)) = (bodies.first(), bodies.last()) else {
                continue;
            };
            let home = tokens.issue();
            let mut reading = Reading::new(&text, &listed, &tracked, &root, &mut tokens);
            reading.depth = 1;
            let paragraphs = paragraph::read_list(&bodies, &mut reading);
            let page = setup::read_master(&root);
            masters.push(MasterSource {
                page,
                unmodeled: sub_list::unmodeled(&root),
                text: ListSource {
                    body: first.range.start..last.range.end,
                    home: Some(home),
                    list: List {
                        role: ListRole::MasterPage,
                        paragraphs,
                    },
                },
            });
            source.keep(reading, home, &mut lines, &mut inventory);
            let kind = PartKind::Master {
                id: id.to_owned(),
                page,
            };
            inventory.framework.insert(format!("파트 {own}"));
            let own = section_source(own, text, &bodies, &root, kind);
            source.sections.insert(home, own);
        }
        let bodies: Vec<&Element> = root.elements().filter(|e| e.name == "p").collect();
        let mut reading = Reading::new(&text, &listed, &tracked, &root, &mut tokens);
        reading.masters = masters;
        let paragraphs = paragraph::read_list(&bodies, &mut reading);
        let definition = reading.definition;
        source.keep(reading, token, &mut lines, &mut inventory);
        let values = Definition::read(settings);
        document.sections.push(Arc::new(Section {
            page: values.page,
            outline: values.outline,
            setup: values.setup,
            paragraphs,
            source: Some(token),
        }));
        let kind = PartKind::Section { values, definition };
        let own = section_source(part, text, &bodies, &root, kind);
        source.sections.insert(token, own);
        source.order.push(token);
    }
    let stored_layout = StoredLayout {
        opened: document.clone(),
        lines,
    };
    source.preview = save::preview(&document);
    // 메모가 없는 문서의 메모 모양은 내용이 아니다. 한글은 새 문서에도 기본값을 적는다.
    if !source.inlines.values().any(|own| own.is_memo()) {
        inventory.framework.insert(MEMO_SHAPE.to_owned());
    }
    Ok(Opened {
        document,
        stored_layout,
        source,
        inventory,
    })
}

fn section_source(
    part: String,
    text: String,
    paragraphs: &[&Element],
    root: &Element,
    kind: PartKind,
) -> SectionSource {
    // 문단이 없는 구역이면 여는 태그 바로 뒤가 본문 자리다.
    let start = paragraphs.first().map_or(root.open.end, |p| p.range.start);
    let end = paragraphs.last().map_or(start, |p| p.range.end);
    let tag = paragraphs.first().map_or("", |p| &text[p.open.clone()]);
    let name = name_of(tag);
    let prefix = name
        .rsplit_once(':')
        .map_or(String::new(), |(prefix, _)| format!("{prefix}:"));
    SectionSource {
        part,
        text,
        prefix,
        root: root.open.clone(),
        body: start..end,
        kind,
    }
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
            inline.unmodeled.iter().for_each(|(_, name)| inventory.add(*name));
            inventory.add(format!("{CONTROL}{}", inline.name));
            self.homes.insert(own, home);
            self.inlines.insert(own, inline);
        }
    }

    /// 원본에 든 그림이나 OLE 개체의 내용. 다른 문서의 것이거나 깨져 있으면 `None`이다.
    pub fn resource(&self, token: SourceToken) -> Option<Vec<u8>> {
        self.package.read_bytes(self.files.get(&token)?).ok()
    }

    pub(crate) fn text_of(&self, token: SourceToken) -> Option<&str> {
        Some(&self.sections.get(self.homes.get(&token)?)?.text)
    }
}
