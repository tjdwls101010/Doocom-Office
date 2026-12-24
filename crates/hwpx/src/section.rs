use crate::{
    ReadError, WriteError, blank, header,
    package::{Package, TEXT_LIMIT},
    paragraph::{self, InlineSources, OpenPairs, OpenSpans, ParagraphSource},
    xml::{ELEMENT_LIMIT, Element, has_undeclared_prefix, parse},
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
    collections::{HashMap, HashSet},
    sync::Arc,
};

const HEADER: &str = "Contents/header.xml";
const CONTENT: &str = "Contents/content.hpf";
const MANIFEST: &str = "META-INF/manifest.xml";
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

#[derive(Debug)]
struct SectionSource {
    part: String,
    page: PageSetup,
    outline: Option<NumberingId>,
    text: String,
    /// 문단 요소의 이름 공간 접두사. `hp:`처럼 쌍점까지다.
    prefix: String,
    /// 첫 문단 앞에서 끝나는 자리와 마지막 문단 뒤에서 시작하는 자리
    body: std::ops::Range<usize>,
}

pub fn read(bytes: &[u8]) -> Result<Opened, ReadError> {
    let package = Package::open(bytes)?;
    if !package.has(HEADER) {
        return Err(ReadError::NotHwpx);
    }
    let (mut size, mut elements) = (TEXT_LIMIT, ELEMENT_LIMIT);
    if package.has(MANIFEST) && package.read_text(MANIFEST, &mut size)?.contains("encryption-data") {
        return Err(ReadError::Encrypted);
    }
    let styles = Arc::new(header::read(&package.read_text(HEADER, &mut size)?, &mut elements)?);
    let content = parse(CONTENT, &package.read_text(CONTENT, &mut size)?, &mut elements)?;
    // 언어는 형식의 뼈대다. 제목과 지은이처럼 사람이 적은 것이 있으면 내용이다.
    let written = |e: &&Element| (e.name == "title" || e.name == "meta") && !e.own_text().trim().is_empty();
    let summary = content.descendants().filter(written).count();
    let parts = section_parts(&package, &content)?;

    let mut tokens = SourceTokens::new();
    let mut inventory = Inventory::default();
    if summary > 0 {
        inventory.add("문서 요약 정보");
    }
    for name in &package.names {
        let own = format!("파트 {name}");
        if parts.contains(name) || FRAMEWORK.iter().any(|known| name.starts_with(known)) {
            inventory.add_framework(own);
        } else {
            inventory.add(own);
        }
    }
    let mut document = Document {
        sections: vec![],
        styles: styles.clone(),
    };
    let mut lines = HashMap::new();
    let mut source = Source {
        package,
        styles,
        order: vec![],
        sections: HashMap::new(),
        paragraphs: HashMap::new(),
        inlines: HashMap::new(),
        homes: HashMap::new(),
        gaps: HashMap::new(),
    };
    for part in parts {
        let text = source.package.read_text(&part, &mut size)?;
        let root = parse(&part, &text, &mut elements)?;
        let token = tokens.issue();
        let mut inlines = InlineSources::new();
        let mut open = OpenPairs::default();
        let mut paragraphs = vec![];
        let bodies: Vec<&Element> = root.elements().filter(|e| e.name == "p").collect();
        for (at, element) in bodies.iter().enumerate() {
            let read = paragraph::read(element, &text, &mut tokens, &mut inlines, &mut open);
            let paragraph = read.paragraph.clone();
            let extras = read.extra_names.iter();
            extras.for_each(|name| inventory.add(format!("문단의 {name}")));
            if let Some(own) = paragraph.source {
                if let Some(stored) = &read.lines {
                    lines.insert(own, stored.clone());
                }
                if let Some(next) = bodies.get(at + 1)
                    && next.range.start > element.range.end
                {
                    source
                        .gaps
                        .insert(own, text[element.range.end..next.range.start].to_owned());
                }
                source.homes.insert(own, token);
                source.paragraphs.insert(own, read);
            }
            paragraphs.push(paragraph);
        }
        for (own, inline) in inlines {
            inventory.add(format!("컨트롤 {}", inline.name));
            source.homes.insert(own, token);
            source.inlines.insert(own, inline);
        }
        let page = page_setup(&root);
        let outline = root.descendants().find(|e| e.name == "secPr");
        let outline = outline.map_or(0, |e| e.number("outlineShapeIDRef"));
        let outline = (outline != 0).then_some(NumberingId(outline));
        document.sections.push(Arc::new(Section {
            page,
            outline,
            paragraphs,
            source: Some(token),
        }));
        let own = SectionSource {
            outline,
            ..section_source(part, page, text, &bodies, &root)
        };
        source.sections.insert(token, own);
        source.order.push(token);
    }
    let stored_layout = StoredLayout {
        opened: document.clone(),
        lines,
    };
    Ok(Opened {
        document,
        stored_layout,
        source,
        inventory,
    })
}

/// 구역 파트의 이름을 문서 순서대로
fn section_parts(package: &Package, content: &Element) -> Result<Vec<String>, ReadError> {
    let all: Vec<&Element> = content.descendants().collect();
    let href = |id: &str| {
        let item = all.iter().find(|e| e.name == "item" && e.attribute("id") == Some(id))?;
        let href = item.attribute("href")?;
        let known = [href.to_owned(), format!("Contents/{href}")];
        known.into_iter().find(|name| package.has(name))
    };
    let order = all
        .iter()
        .filter(|e| e.name == "itemref")
        .filter_map(|e| e.attribute("idref"));
    let mut parts: Vec<String> = vec![];
    for name in order.filter_map(href).filter(|name| is_section(name)) {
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
        text,
        prefix,
        body: start..end,
    }
}

fn page_setup(section: &Element) -> PageSetup {
    let Some(page) = section.descendants().find(|e| e.name == "pagePr") else {
        return PageSetup::default();
    };
    let length = |element: &Element, name: &str| HwpUnit(element.number(name));
    let (width, height) = (length(page, "width"), length(page, "height"));
    // WIDELY는 적힌 그대로, NARROWLY는 돌려 쓰는 용지다.
    let turned = page.attribute("landscape") == Some("NARROWLY");
    let (width, height) = if turned { (height, width) } else { (width, height) };
    let mut setup = PageSetup {
        width,
        height,
        ..PageSetup::default()
    };
    if let Some(margin) = page.child("margin") {
        setup.left = length(margin, "left");
        setup.right = length(margin, "right");
        setup.top = length(margin, "top");
        setup.bottom = length(margin, "bottom");
        setup.header = length(margin, "header");
        setup.footer = length(margin, "footer");
        setup.gutter = length(margin, "gutter");
    }
    setup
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
    let blank = read(&blank::package(&document.styles, &document.sections)?);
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
    if document.styles != source.styles {
        changed.push((HEADER.to_owned(), source.header_with(&document.styles, &mut report)?));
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
        let mut open = OpenSpans::default();
        let mut xml = own.text[..own.body.start].to_owned();
        for (at, paragraph) in section.paragraphs.iter().enumerate() {
            alive.extend(tokens(paragraph));
            let path = ParagraphPath::body(index, at);
            let lines = settled.lines.get(&path).map(|lines| &lines[..]);
            xml.push_str(&source.paragraph_xml(paragraph, &path, lines, own, &mut open, &mut report));
            if at + 1 < section.paragraphs.len() {
                xml.push_str(
                    paragraph
                        .source
                        .and_then(|token| source.gaps.get(&token))
                        .map_or("", String::as_str),
                );
            }
        }
        xml.push_str(&own.text[own.body.end..]);
        if xml != own.text {
            // 한글의 파일은 이름 공간을 모두 뿌리에 선언한다. 다른 프로그램이 문단 안에서 선언한 것은 조각만 옮기면 떨어져 나가므로, 열리지 않는 파일을 만드느니 멈춘다.
            if has_undeclared_prefix(&xml) && !has_undeclared_prefix(&own.text) {
                return Err(WriteError::Package(format!(
                    "{}에 이름 공간이 선언되지 않은 요소가 생긴다",
                    own.part
                )));
            }
            changed.push((own.part.clone(), xml));
        }
    }
    let gone = source.inlines.iter().filter(|(token, _)| !alive.contains(token));
    report.removed.extend(gone.map(|(_, inline)| inline.name.clone()));
    report.removed.sort();

    let bytes = source.package.with(&changed)?;
    if let Some(inventory) = inventory {
        check_inventory(&bytes, inventory, &mut report)?;
    }
    Ok((bytes, report))
}

impl Source {
    /// 모양 표를 고쳐 넣은 `header.xml`
    fn header_with(&self, styles: &Styles, report: &mut SaveReport) -> Result<String, WriteError> {
        let unreadable = |error: ReadError| WriteError::Package(error.to_string());
        let (mut size, mut elements) = (TEXT_LIMIT, ELEMENT_LIMIT);
        let original = self.package.read_text(HEADER, &mut size).map_err(unreadable)?;
        let written = header::rewrite(&original, &self.styles, styles, &mut elements).map_err(unreadable)?;
        let read = header::read_styles(&written).map_err(unreadable)?;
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

    fn paragraph_xml(
        &self,
        paragraph: &Arc<Paragraph>,
        path: &ParagraphPath,
        lines: Option<&[Line]>,
        home: &SectionSource,
        open: &mut OpenSpans,
        report: &mut SaveReport,
    ) -> String {
        let original = paragraph.source.and_then(|token| {
            let source = self.paragraphs.get(&token)?;
            Some((source, &self.sections.get(self.homes.get(&token)?)?.text[..]))
        });
        let place = format!("구역 {} 문단 {}", path.section() + 1, path.index() + 1);
        if let Some((source, text)) = original
            && (Arc::ptr_eq(&source.paragraph, paragraph) || source.paragraph == *paragraph)
        {
            *open = OpenSpans::default();
            if lines.is_none() || lines == source.lines.as_deref() {
                report.preserved += 1;
                return text[source.range.clone()].to_owned();
            }
            report.rewritten.push(format!("{place}의 줄 배치"));
            return paragraph::replace_lines(source, text, lines, &home.prefix);
        }
        let fragment = |token: SourceToken| {
            let inline = self.inlines.get(&token)?;
            let text = &self.sections.get(self.homes.get(&token)?)?.text;
            Some((inline.place(), inline.fragment(text)))
        };
        let written = paragraph::rewrite(paragraph, lines, original, &fragment, &home.prefix, open);
        report
            .lost
            .extend(written.lost.into_iter().map(|what| format!("{place}: {what}")));
        report.rewritten.push(place);
        written.xml
    }
}

fn tokens(paragraph: &Paragraph) -> impl Iterator<Item = SourceToken> {
    paragraph.inlines().iter().filter_map(|inline| match inline {
        Inline::Control(control) => control.source,
        Inline::Tab(tab) => tab.source,
    })
}

/// 읽을 때 적어 둔 목록과 저장한 결과를 대조한다. 쓰는 쪽이 스스로 센 것을 믿지 않고 결과를 다시 읽는다.
fn check_inventory(bytes: &[u8], inventory: &Inventory, report: &mut SaveReport) -> Result<(), WriteError> {
    let saved = read(bytes).map_err(|error| WriteError::Package(format!("저장한 결과를 다시 읽지 못했다: {error}")))?;
    for (item, count) in &inventory.items {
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
