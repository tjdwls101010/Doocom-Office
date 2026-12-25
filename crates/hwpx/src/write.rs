//! 저장. 고치지 않은 것은 원본 글자째 두고, 바뀐 문단과 컨트롤만 새로 쓴다.

use crate::{
    ReadError, WriteError, blank,
    header::{self, ResourceNames},
    manifest::{self, CONTENT, Changes, Item, RELATIONS},
    package::{PREVIEW_IMAGE, TEXT_LIMIT},
    section::{HEADER, PartKind, SectionSource, Source, read, read_with},
    track::Tracking,
    xml::{ELEMENT_LIMIT, has_undeclared_prefix, parse, with_attribute},
};
use doocom_model::{
    document::Document,
    object::{Object, Shape, ShapeKind},
    paragraph::DEEPEST,
    protection::Protection,
    save::{self, CHANGED_SETUP, CONTROL, Inventory, SaveReport},
    source_token::SourceToken,
    stored_layout::SettledLayout,
    style::{BorderFill, BorderFillId, ResourceId, Styles},
};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Arc,
};

mod control;
mod mark;
mod section;

const PREVIEW: &str = "Preview/PrvText.txt";

fn unreadable(error: ReadError) -> WriteError {
    WriteError::Package(error.to_string())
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
        return write_over(document, settled, source, inventory, false);
    }
    let (styled, placed) = (
        save::images_in_styles(&document.styles),
        save::resources_in_body(document),
    );
    let (portable, moved) = save::portable(document);
    let unused = save::unused_resources(document, moved);
    let mut document = portable;
    if document.styles.no_border().is_none() {
        Arc::make_mut(&mut document.styles)
            .border_fills
            .push(BorderFill::default());
    }
    // 빈 문서에는 그림이 없으므로, 그림을 뺀 모양 표로 만들고 고친 문서처럼 그림을 더해 저장한다.
    let (plain, carried) = save::without_images(&document.styles);
    let blank = read(&blank::package(&plain, &document.setup, &document.sections)?);
    let blank = blank.map_err(|error| WriteError::Package(format!("빈 문서를 만들지 못했다: {error}")))?;
    let (document, settled, mut lost) = save::adopt(&document, settled, &blank.document);
    let mut source = blank.source;
    // 이 형식이 담지 못하는 모양이 있으면 빈 문서에도 없다.
    let unfit = blank.document.styles.differences(&plain).into_iter();
    lost.extend(unfit.map(|table| format!("옮기지 못한 {table}")));
    if styled > carried {
        lost.push(format!("그림을 쓰는 채우기와 글머리표 {}개", styled - carried));
    }
    let kept = save::resources_in_body(&document);
    if placed > kept {
        lost.push(format!("내용을 모르는 그림과 OLE 개체 {}개", placed - kept));
    }
    source.styles = Arc::new(plain);
    let (bytes, mut report) = write_over(&document, &settled, &source, Some(&blank.inventory), true)?;
    if let Some(inventory) = inventory {
        lost.extend(inventory.without(save::RESOURCE, moved + unused).left_behind());
    }
    lost.append(&mut report.lost);
    if unused > 0 {
        report.removed.push(format!("쓰지 않는 {} {unused}개", save::RESOURCE));
    }
    Ok((bytes, SaveReport { lost, ..report }))
}

/// 새 요소가 쓸, 문서 전체에서 정해지는 것들
struct Fresh<'a> {
    names: &'a ResourceNames,
    /// 테두리가 없을 때 가리킬 것. 모양 표에 없으면 이 번호로 더한다.
    no_border: BorderFillId,
    uses_no_border: bool,
    ids: Ids<'a>,
    /// 새 바탕쪽 파트의 id와 글
    masters: Vec<(String, String)>,
    taken_masters: HashSet<String>,
    /// 사용자가 지운 칸에 있던, 모델에 담지 않는 것들
    dropped: Vec<&'static str>,
    /// 새로 적은 짝의 시작들
    open: HashMap<SourceToken, mark::Opened>,
    tracking: Tracking,
    /// 다른 형식의 문서나 새 문서를 쓴다. 옮기지 못한 것은 그 문서의 목록이 말한다.
    converting: bool,
}

/// 문서에서 겹치지 않는 고유 번호를 짓는다.
struct Ids<'a> {
    document: &'a Document,
    source: &'a Source,
    /// 이미 쓰인 번호. 새 개체를 적을 때만 모은다.
    used: Option<HashSet<u32>>,
    next: u32,
    seen_controls: HashSet<SourceToken>,
    seen_shapes: HashSet<u32>,
    remap: HashMap<u32, u32>,
}

impl Ids<'_> {
    fn next(&mut self) -> u32 {
        let used = self.used.get_or_insert_with(|| {
            let mut used = HashSet::new();
            for part in self.source.sections.values() {
                for name in [" id=\"", " instid=\"", " instId=\""] {
                    let after = part.text.split(name).skip(1);
                    let values = after.filter_map(|rest| rest.split('"').next()?.parse::<u32>().ok());
                    used.extend(values);
                }
            }
            let objects = self.document.every_paragraph();
            for (_, own) in objects.flat_map(|(_, own)| own.controls()) {
                if let Some(Object::Shape(own)) = own.object.as_deref() {
                    shape_ids(own, &mut used);
                }
            }
            used
        });
        while !used.insert(self.next) {
            self.next += 1;
        }
        self.next
    }

    /// 이 원본 컨트롤을 처음 적는가. 둘째부터는 복사본이라 새 번호를 준다.
    fn mark_control(&mut self, token: SourceToken) -> bool {
        self.seen_controls.insert(token)
    }

    fn mark_shape(&mut self, shape: &Shape) {
        if shape.id != 0 {
            self.seen_shapes.insert(shape.id);
        }
        if let ShapeKind::Group(children) = &shape.kind {
            children.iter().for_each(|own| self.mark_shape(own));
        }
    }

    /// 같은 번호가 이미 쓰였거나 복사본이면 새 번호를 주고, 묶음과 연결선이 가리키는 번호도 따라 바꾸어 준다.
    fn dedup_shape(&mut self, shape: &mut Shape, duplicated: bool) {
        fn assign(ids: &mut Ids<'_>, shape: &mut Shape, duplicated: bool, local: &mut HashMap<u32, u32>) {
            if shape.id != 0 && (duplicated || !ids.seen_shapes.insert(shape.id)) {
                let fresh = ids.next();
                local.insert(shape.id, fresh);
                ids.remap.insert(shape.id, fresh);
                ids.seen_shapes.insert(fresh);
                shape.id = fresh;
            }
            if let ShapeKind::Group(children) = &mut shape.kind {
                for child in children {
                    assign(ids, child, duplicated, local);
                }
            }
        }
        fn relink(shape: &mut Shape, map: &HashMap<u32, u32>) {
            match &mut shape.kind {
                ShapeKind::Connector { start, end, .. } => {
                    for joint in [start, end] {
                        if let Some(link) = &mut joint.to
                            && let Some(&mapped) = map.get(&link.shape)
                        {
                            link.shape = mapped;
                        }
                    }
                }
                ShapeKind::Group(children) => children.iter_mut().for_each(|own| relink(own, map)),
                _ => {}
            }
        }
        let mut local = HashMap::new();
        assign(self, shape, duplicated, &mut local);
        if duplicated {
            relink(shape, &self.remap);
        } else if !local.is_empty() {
            relink(shape, &local);
        }
    }
}

fn shape_ids(shape: &Shape, used: &mut HashSet<u32>) {
    used.insert(shape.id);
    if let ShapeKind::Group(children) = &shape.kind {
        children.iter().for_each(|own| shape_ids(own, used));
    }
}

/// 새 바탕쪽 파트의 이름
fn master_path(id: &str) -> String {
    format!("Contents/{id}.xml")
}

fn write_over(
    document: &Document,
    settled: &SettledLayout,
    source: &Source,
    inventory: Option<&Inventory>,
    converting: bool,
) -> Result<(Vec<u8>, SaveReport), WriteError> {
    let mut paragraphs = document.sections.iter().flat_map(|section| &section.paragraphs);
    if paragraphs.any(|paragraph| paragraph.nesting() > DEEPEST) {
        return Err(WriteError::TooDeep);
    }
    if document.sections.is_empty() {
        return Err(WriteError::Package("구역이 하나도 없다".into()));
    }

    let mut report = SaveReport::default();
    let (mut size, mut elements) = (TEXT_LIMIT, ELEMENT_LIMIT);
    let content_text = source.package.read_text(CONTENT, &mut size).map_err(unreadable)?;
    let content = parse(CONTENT, &content_text, &mut elements).map_err(unreadable)?;
    let mut names = source.names.clone();
    let mut changes = Changes::default();
    let added = save::added_resources(&source.resources, &document.resources).unwrap_or_else(|| {
        report.lost.push("바뀐 그림 목록".into());
        &[]
    });
    let charts = if added.is_empty() {
        HashSet::new()
    } else {
        charts(document)
    };
    let known = source.resources.as_slice().len();
    let is_chart = |at: usize| charts.contains(&ResourceId((known + at + 1) as u32));
    let referenced = if added.is_empty() {
        HashSet::new()
    } else {
        let header = source
            .package
            .read_text(HEADER, &mut TEXT_LIMIT.clone())
            .map_err(unreadable)?;
        let bodies = source.sections.values().map(|own| own.text.as_str());
        manifest::referenced(bodies.chain([header.as_str()]))
    };
    let mut changed = manifest::add_resources(
        &source.package,
        &content,
        &referenced,
        added,
        is_chart,
        &mut names,
        &mut changes,
        &mut report,
    );

    let known_border = document.styles.no_border();
    let next_border = document.styles.border_fills.as_slice().len() as u32 + 1;
    let ids = content.descendants().filter_map(|own| own.attribute("id"));
    let mut fresh = Fresh {
        names: &names,
        no_border: known_border.unwrap_or(BorderFillId(next_border)),
        uses_no_border: false,
        ids: Ids {
            document,
            source,
            used: None,
            next: 1 << 30,
            seen_controls: HashSet::new(),
            seen_shapes: HashSet::new(),
            remap: HashMap::new(),
        },
        masters: vec![],
        taken_masters: ids.map(str::to_owned).collect(),
        dropped: vec![],
        open: HashMap::new(),
        tracking: source.tracking.clone(),
        converting,
    };
    let mut writing = section::Writing::new(source, settled);
    let paths = section_paths(source, document.sections.len());
    let mut bodies: Vec<(String, String)> = vec![];
    for (index, (section, path)) in document.sections.iter().zip(&paths).enumerate() {
        let (body, masters) = writing.section(index, section, &mut fresh, &mut report);
        bodies.push((path.clone(), body));
        bodies.extend(masters);
    }
    let alive = writing.alive;

    // 이제 아무도 부르지 않는 구역과 바탕쪽은 지운 글이 파일에 남지 않게 함께 뺀다.
    let old_sections = source.order.iter().map(|token| &source.sections[token].part);
    changes
        .removed
        .extend(old_sections.filter(|part| !paths.contains(part)).cloned());
    for part in source.sections.values() {
        let PartKind::Master { id, .. } = &part.kind else {
            continue;
        };
        let call = format!("idRef=\"{id}\"");
        if !bodies
            .iter()
            .any(|(path, xml)| paths.contains(path) && xml.contains(&call))
        {
            changes.removed.push(part.part.clone());
        }
    }
    for path in paths.iter().filter(|path| !source.package.has(path)) {
        let file = path.rsplit('/').next().unwrap_or(path);
        let id = file.trim_end_matches(".xml").to_owned();
        changes.sections.push(id.clone());
        changes.added.push(Item::part(id, path.clone()));
    }
    for (id, xml) in std::mem::take(&mut fresh.masters) {
        changes.added.push(Item::part(id.clone(), master_path(&id)));
        bodies.push((master_path(&id), xml));
    }
    let (uses_no_border, dropped, tracking) = (fresh.uses_no_border, fresh.dropped, fresh.tracking);
    let originals: HashMap<&str, &SectionSource> =
        source.sections.values().map(|own| (own.part.as_str(), own)).collect();
    for (path, xml) in bodies {
        let old = originals.get(path.as_str()).filter(|_| source.package.has(&path));
        if changes.removed.contains(&path) || old.is_some_and(|old| old.text == xml) {
            continue;
        }
        // 한글의 파일은 이름 공간을 모두 뿌리에 선언한다. 다른 프로그램이 문단 안에서 선언한 것은 조각만 옮기면 떨어져 나가므로, 열리지 않는 파일을 만드느니 멈춘다.
        if has_undeclared_prefix(&xml) && !old.is_some_and(|old| has_undeclared_prefix(&old.text)) {
            return Err(WriteError::Package(format!(
                "{path}에 이름 공간이 선언되지 않은 요소가 생긴다"
            )));
        }
        changed.push((path, xml.into_bytes()));
    }

    let mut styles = Cow::Borrowed(&*document.styles);
    if known_border.is_none() && uses_no_border {
        styles.to_mut().border_fills.push(BorderFill::default());
    }
    let needed = if changed.is_empty() {
        header::Unlisted::new()
    } else {
        let text = source
            .package
            .read_text(HEADER, &mut TEXT_LIMIT.clone())
            .map_err(unreadable)?;
        let header = parse(HEADER, &text, &mut elements).map_err(unreadable)?;
        let written = changed.iter().filter_map(|(_, own)| str::from_utf8(own).ok());
        let olds = source.sections.values().map(|own| own.text.as_str());
        &header::unlisted(&header, written) - &header::unlisted(&header, olds)
    };
    let restyled = *styles != *source.styles || paths.len() != source.order.len() || !needed.is_empty();
    if restyled || tracking.has_added() {
        let mut header = match restyled {
            true => source.header_with(&styles, paths.len(), &names, &needed, &mut report)?,
            false => source.package.read_text(HEADER, &mut size).map_err(unreadable)?,
        };
        if tracking.has_added() {
            header = tracking.add_to(&header, &mut elements)?;
        }
        changed.push((HEADER.to_owned(), header.into_bytes()));
    }
    if document.setup != source.setup {
        report.lost.push(CHANGED_SETUP.into());
    }
    let resized = !changes.sections.is_empty() || changes.removed.iter().any(|part| manifest::is_section(part));
    if resized && source.package.has(RELATIONS) {
        let parts: Vec<String> = [HEADER.to_owned()].into_iter().chain(paths).collect();
        changed.push((RELATIONS.to_owned(), manifest::relations(&parts).into_bytes()));
    }
    if !changes.added.is_empty() || !changes.removed.is_empty() || document.information != source.information {
        let (old, new) = (&source.information, &document.information);
        let own = manifest::rewrite(&content_text, &content, &changes, old, new, &mut report)?;
        changed.push((CONTENT.to_owned(), own.into_bytes()));
    }

    let gone = source.inlines.iter().filter(|(token, _)| !alive.contains(token));
    let mut unmodeled = dropped;
    for (_, inline) in gone {
        report.removed.push(inline.name.clone());
        unmodeled.extend(inline.unmodeled.iter().map(|(_, name)| *name));
    }
    report.removed.sort();

    // 고친 문서에 옛 미리보기 글이 남으면 지운 내용이 파일에 남는다.
    let preview = save::preview(document);
    if preview != source.preview && source.package.has(PREVIEW) {
        changed.push((PREVIEW.to_owned(), preview.into_bytes()));
    }
    // 첫 쪽의 그림은 여기서 새로 그릴 수 없다. 옛것을 두면 지운 내용이 그림으로 남는다. 없어도 한글은 문서를 연다.
    let is_shown = |name: &str| name != CONTENT && name != PREVIEW;
    let is_edited = changed.iter().any(|(name, _)| is_shown(name)) || !changes.removed.is_empty();
    let images = source
        .package
        .names
        .iter()
        .filter(|name| name.starts_with(PREVIEW_IMAGE));
    let mut removed = changes.removed.clone();
    removed.extend(images.filter(|_| is_edited).cloned());
    let bytes = source.package.with(&changed, &removed, &document.protection)?;
    if let Some(inventory) = inventory {
        let locks = source.package.protection == Protection::None && document.protection != Protection::None;
        let gone = |item: &str| {
            let part = item.strip_prefix("파트 ");
            let part = part.is_some_and(|part| changes.removed.iter().any(|own| own == part));
            unmodeled.iter().filter(|name| **name == item).count() + usize::from(part)
        };
        check_inventory(
            &bytes,
            &document.protection,
            inventory,
            locks || is_edited,
            gone,
            &mut report,
        )?;
    }
    Ok((bytes, report))
}

/// 고친 문서의 구역마다의 파트 이름. 원본의 이름을 차례로 쓰고 모자라면 잇는다. 구역의 차례가 바뀌면 이름은 그대로 두고 내용을 옮긴다. 한글은 이름의 번호가 읽는 차례와 같다.
fn section_paths(source: &Source, count: usize) -> Vec<String> {
    let own = source.order.iter().map(|token| source.sections[token].part.clone());
    let mut paths: Vec<String> = own.take(count).collect();
    let mut numbers = paths.len()..;
    while paths.len() < count {
        let path = numbers.find_map(|number| {
            let path = format!("Contents/section{number}.xml");
            (!source.package.has(&path) && !paths.contains(&path)).then_some(path)
        });
        paths.extend(path);
    }
    paths
}

/// 차트의 자료로 쓰이는 것들
fn charts(document: &Document) -> HashSet<ResourceId> {
    fn add(shape: &Shape, out: &mut HashSet<ResourceId>) {
        match &shape.kind {
            ShapeKind::Embedded(own) => out.extend(own.chart),
            ShapeKind::Group(children) => children.iter().for_each(|own| add(own, out)),
            _ => {}
        }
    }
    let mut out = HashSet::new();
    for (_, control) in document.every_paragraph().flat_map(|(_, own)| own.controls()) {
        if let Some(Object::Shape(own)) = control.object.as_deref() {
            add(own, &mut out);
        }
    }
    out
}

/// 원본의 한 자리와 거기에 놓을 새 글
type Edits = Vec<Edit>;
type Edit = (Range<usize>, String);

/// 원본의 `whole`에서 몇 자리만 바꾼 글
pub fn splice(text: &str, whole: Range<usize>, mut edits: Edits) -> String {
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

impl Source {
    /// 모양 표를 고쳐 넣은 `header.xml`
    fn header_with(
        &self,
        styles: &Styles,
        sections: usize,
        names: &ResourceNames,
        needed: &header::Unlisted,
        report: &mut SaveReport,
    ) -> Result<String, WriteError> {
        let (mut size, mut elements) = (TEXT_LIMIT, ELEMENT_LIMIT);
        let original = self.package.read_text(HEADER, &mut size).map_err(unreadable)?;
        let written =
            header::rewrite(&original, &self.styles, styles, names, needed, &mut elements).map_err(unreadable)?;
        let read = header::read(&written, names, &mut elements).map_err(unreadable)?;
        let written = if sections == self.order.len() {
            written
        } else {
            let end = written
                .find("head ")
                .and_then(|at| Some(at + written[at..].find('>')? + 1));
            let start = end.and_then(|end| written[..end].rfind('<'));
            let range = start.zip(end).map(|(start, end)| start..end);
            let range = range.ok_or_else(|| WriteError::Package(format!("{HEADER}의 뿌리를 찾지 못했다")))?;
            let tag = with_attribute(&written[range.clone()], "secCnt", &sections.to_string());
            splice(&written, 0..written.len(), vec![(range, tag)])
        };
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
}

/// 읽을 때 적어 둔 목록과 저장한 결과를 대조한다. 쓰는 쪽이 스스로 센 것을 믿지 않고 결과를 다시 읽는다.
/// `hidden`이면 암호를 걸거나 문서를 고치면서 미리보기 그림을 뺐다. `gone`은 사용자가 지운 것에 딸려 없어진 수다.
fn check_inventory(
    bytes: &[u8],
    protection: &Protection,
    inventory: &Inventory,
    hidden: bool,
    gone: impl Fn(&str) -> usize,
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
        let removed = match item.strip_prefix(CONTROL) {
            Some(name) => report.removed.iter().filter(|own| *own == name).count(),
            None => gone(item),
        };
        if kept + removed < *count {
            report.lost.push(format!("{item} {}개", count - kept - removed));
        }
    }
    Ok(())
}
