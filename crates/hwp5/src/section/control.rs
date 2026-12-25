//! 컨트롤을 모델대로 적는다. 원본이 있으면 거기서 모르는 값과 바뀌지 않은 것을 옮긴다.

use super::{Saving, Source, ids::of_control};
use crate::{
    control::{self, ListKind},
    equation, field, form, frame, mark,
    paragraph::{InlineSource, ListSource},
    parameters, patch,
    record::{
        self, CTRL_DATA, CTRL_HEADER, EQEDIT, FORM_OBJECT, LIST_HEADER, PAGE_BORDER_FILL, PAGE_DEF, PARA_HEADER,
        Record, SHAPE_COMPONENT, TABLE, put, put_moved,
    },
    setting::{self, Issued},
    setup::{self, Definition},
    shape, table,
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    field::{Field, FieldKind},
    frame::{Caption, Extent, Frame},
    number::{AutoNumber, HeaderFooter, MasterPage, MasterPages, PageEdge},
    object::{Object, Shape, ShapeKind},
    paragraph::{Control, ControlKind, List, ListRole, NoteKind, Paragraph, Setting},
    position::{ParagraphPath, Position},
    save,
    source_token::SourceToken,
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

const DRAWN_CODE: u16 = 11;
const SECTION_CODE: u16 = 2;

/// 원본에 있던 컨트롤
#[derive(Clone, Copy)]
pub struct Original<'a> {
    pub source: &'a InlineSource,
    stream: &'a [u8],
    records: &'a [Record],
}

impl<'a> Original<'a> {
    fn header(&self) -> &'a [u8] {
        &self.stream[self.records[0].data.clone()]
    }

    /// 바로 아래에 있는 이 태그의 레코드
    fn below(&self, tag: u16) -> Option<&'a [u8]> {
        let found = shape::below(self.records).find(|part| part[0].tag == tag)?;
        Some(&self.stream[found[0].data.clone()])
    }

    fn list(&self, index: Option<usize>) -> Option<&'a ListSource> {
        self.source.lists.get(index?)
    }

    fn list_header(&self, index: Option<usize>) -> Option<&'a [u8]> {
        Some(&self.stream[self.list(index)?.header.clone()])
    }
}

/// 컨트롤 머리 바로 아래의 매개변수(`CTRL_DATA`)
enum Data {
    /// 원본대로
    Kept,
    /// 이것으로 바꾼다. 없으면 적지 않는다.
    New(Option<Vec<u8>>),
}

/// 컨트롤 하나를 적는 동안의 주변
struct Writing<'a, 'b, 'c> {
    source: &'a Source,
    control: &'b Control,
    original: Option<Original<'a>>,
    /// 같은 원본 컨트롤을 앞에서 이미 적어 새 번호를 주어야 한다.
    duplicated: bool,
    /// 새 목록마다, 원본의 몇 번째 목록에서 왔는지
    pairs: Vec<Option<usize>>,
    at: &'b Position,
    /// 저장 보고에 적을 이 컨트롤의 자리
    place: String,
    /// 컨트롤 머리의 수준
    level: u16,
    /// 적은 목록의 순번
    written: HashSet<usize>,
    saving: &'b mut Saving<'c>,
}

impl Source {
    /// 원본의 레코드를 옮기는 것으로는 모자라 새로 적어야 하는가
    pub(super) fn is_rebuilt(&self, control: &Control, source: &InlineSource, at: &Position, saving: &Saving) -> bool {
        is_writable(control.kind)
            && (!control.changed_settings(&source.control).is_empty()
                || control.kind != source.control.kind
                || control.lists.len() != source.lists.len()
                || (control.kind == ControlKind::SectionStart && saving.defines(at) && saving.new_definition))
    }

    /// 글 속에 적을 단위들과 레코드. 적을 줄 모르는 컨트롤이면 `None`이고 아무것도 적지 않는다.
    ///
    /// 성진: 다른 문서에서 옮겨 온 컨트롤은 그 문서의 원본을 볼 수 없어, 모델에 없는 것(설명문, 칸의 이름)이 빠져도 알리지 못한다. 문서 사이에 붙여 넣게 되면 그 문서의 `Inventory`를 함께 받는다.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn written_control(
        &self,
        paragraph: &Paragraph,
        control: &Control,
        source: Option<(&InlineSource, SourceToken)>,
        duplicated: bool,
        at: &Position,
        level: u16,
        saving: &mut Saving,
    ) -> Option<(Vec<u16>, Vec<u8>)> {
        let own = source.and_then(|(source, token)| Some((source, self.stream_of(token)?)));
        let records = own.map_or(vec![], |(source, stream)| record::part(stream, source.records.clone()));
        let original = own.filter(|_| !records.is_empty()).map(|(source, stream)| Original {
            source,
            stream,
            records: &records,
        });
        let mut writing = Writing {
            source: self,
            control,
            original,
            duplicated,
            pairs: pairs(control, original.map(|own| own.source)),
            at,
            place: save::control_place(paragraph, at),
            level,
            written: HashSet::new(),
            saving,
        };
        let mut out = vec![];
        let code = writing.put(&mut out)?;
        // 틀이 없는 글상자의 글처럼 놓을 자리가 없던 것이 말없이 사라지지 않게 한다.
        for index in (0..control.lists.len())
            .filter(|index| !writing.written.contains(index))
            .collect::<Vec<_>>()
        {
            writing.lose(&format!("{}번째 글을 놓을 자리", index + 1));
        }
        // 제목 차례 표시는 글 속의 단위가 전부다.
        if let Some(Setting::TitleMark { listed }) = control.setting {
            return Some((mark::title_units(listed), out));
        }
        let units = original
            .map(|own| own.source.units.clone())
            .filter(|own| own.len() == 8);
        let mut units = units.unwrap_or_else(|| vec![0; 8]);
        let name: Vec<u8> = match control.field() {
            Some(own) => field::name(own.kind).iter().rev().copied().collect(),
            None => {
                let name = record::part(&out, 0..out.len())[0].data.start;
                out[name..name + 4].to_vec()
            }
        };
        (units[0], units[7]) = (code, code);
        units[1..3].copy_from_slice(&record::units(&name));
        Some((units, out))
    }
}

fn is_writable(kind: ControlKind) -> bool {
    use ControlKind::*;
    !matches!(kind, FieldEnd | Other)
}

impl Writing<'_, '_, '_> {
    fn lose(&mut self, what: &str) {
        let lost = format!("{}: {what}", self.place);
        self.saving.report.lost.push(lost);
    }

    /// 글 속의 제어 문자를 돌려준다.
    fn put(&mut self, out: &mut Vec<u8>) -> Option<u16> {
        let control = self.control;
        let (code, expected) = match (control.kind, control.object.as_deref(), &control.setting) {
            (ControlKind::SectionStart, ..) => {
                self.put_section(out);
                return Some(SECTION_CODE);
            }
            (ControlKind::Table, ..) => {
                self.put_table(out)?;
                (DRAWN_CODE, None)
            }
            (ControlKind::Shape, Some(Object::Shape(shape)), _) => (DRAWN_CODE, Some(self.put_shape(shape, out)?)),
            (ControlKind::Equation, Some(Object::Equation(own)), _) => {
                self.put_equation(own, out)?;
                (DRAWN_CODE, None)
            }
            (ControlKind::Form, Some(Object::Form(own)), _) => {
                self.put_form(own, out)?;
                (DRAWN_CODE, None)
            }
            (ControlKind::FieldBegin, _, Some(Setting::Field(own))) => {
                self.put_field(own, out);
                (field::BEGIN_CODE, None)
            }
            (ControlKind::Mark, _, Some(Setting::TitleMark { .. })) => return Some(0),
            (_, _, Some(setting)) => {
                let (code, _) = setting::name(setting)?;
                self.put_setting(setting, out)?;
                (code, None)
            }
            _ => return None,
        };
        self.check(out, expected.as_ref());
        Some(code)
    }

    /// 적은 것을 다시 읽어, 이 형식에 담기지 않은 값을 알린다. 적는 쪽은 칸에 맞지 않는 값을 가까운 값으로 바꾸기만 한다.
    fn check(&mut self, written: &[u8], expected: Option<&Shape>) {
        let records = record::part(written, 0..written.len());
        let mut id = [0; 4];
        id.copy_from_slice(&written[records[0].data.clone()][..4]);
        id.reverse();
        if let Some(own) = self.control.field() {
            id = *field::name(own.kind);
        }
        let lists = control::lists(&id, &records);
        let lists: Vec<_> = lists.iter().map(|own| (own.header.data.clone(), own.role)).collect();
        let details = control::details(written, &id, &records, &lists);
        let mut read = Control {
            table: details.table.map(Box::new),
            frame: details.frame.map(Box::new),
            object: details.object.map(Box::new),
            setting: details.setting,
            ..self.control.clone()
        };
        if let (Some(expected), Some(Object::Shape(own))) = (expected, read.object.as_deref_mut())
            && same_shape(expected, own)
        {
            read.object = self.control.object.clone();
        }
        let no_border = self.saving.no_border;
        let expected = without_border(self.control, no_border);
        let read = without_border(&read, no_border);
        for what in expected.changed_settings(&read) {
            self.lose(&format!("이 형식에 담기지 않는 {what}"));
        }
    }

    /// 컨트롤 머리를 적고, 우리가 모르는 하위 레코드를 원본에서 옮긴다. `own`은 이 컨트롤이 스스로 적는 레코드의 태그다.
    fn put_header(&mut self, header: &[u8], own: &[u16], data: Data, out: &mut Vec<u8>) {
        put(out, CTRL_HEADER, self.level, header);
        let replaced = matches!(data, Data::New(_));
        if let Data::New(Some(data)) = data {
            put(out, CTRL_DATA, self.level + 1, &data);
        }
        let Some(Original { stream, records, .. }) = self.original else {
            return;
        };
        let known = |tag: u16| {
            [LIST_HEADER, PARA_HEADER].contains(&tag) || own.contains(&tag) || (replaced && tag == CTRL_DATA)
        };
        for extra in shape::below(records).filter(|part| !known(part[0].tag)) {
            let bytes = &stream[extra[0].start..extra[extra.len() - 1].data.end];
            put_moved(out, bytes, i32::from(self.level) - i32::from(records[0].level));
        }
    }

    fn lost(&mut self, lost: Vec<String>) {
        lost.iter().for_each(|what| self.lose(what));
    }

    /// 원본의 이름, 하이퍼링크, 라벨이 `now`와 같으면 매개변수를 그대로 두고, 다르면 `write`로 새로 적는다.
    fn data<T: PartialEq>(
        &mut self,
        now: Option<T>,
        read: impl Fn(&[u8]) -> Option<T>,
        write: impl Fn(&T) -> Vec<u8>,
    ) -> Data {
        let raw = self.original.and_then(|own| own.below(CTRL_DATA));
        if self.original.is_some() && raw.and_then(&read) == now {
            return Data::Kept;
        }
        if raw.is_some_and(|raw| read(raw).is_none() && !parameters::is_empty(raw)) {
            self.lose("개체에 덧붙은 자료");
        }
        Data::New(now.map(|own| write(&own)))
    }

    fn put_frame(&mut self, name: &[u8; 4], id: u32, own: &[u16], data: Data, out: &mut Vec<u8>) -> Option<()> {
        let plain = |frame: &Frame, has_caption: bool| Frame {
            caption: has_caption.then_some(Caption {
                side: Default::default(),
                width: HwpUnit::ZERO,
                gap: HwpUnit::ZERO,
                ..Caption::default()
            }),
            description: String::new(),
            ..frame.clone()
        };
        let has_list = self.control.lists.iter().any(|list| list.role == ListRole::Caption);
        let frame = self.control.frame.as_deref()?;
        let old = self.original.and_then(|own| {
            let frame = own.source.control.frame.as_deref()?;
            Some((
                plain(frame, frame.caption.is_some()),
                frame::id(own.header()).unwrap_or(0),
            ))
        });
        let new_id = if self.duplicated || self.original.is_none() {
            id
        } else {
            old.as_ref().map_or(id, |(_, old_id)| *old_id)
        };
        let new = (plain(frame, frame.caption.is_some() && has_list), new_id);
        let mut reversed = *name;
        reversed.reverse();
        let mut lost = vec![];
        let raw = self.original.map(|own| frame::with_lengths(own.header(), frame));
        let header = patch::settled(
            raw.as_deref().zip(old.as_ref()),
            &new,
            |(frame, id)| frame::write(frame, reversed, *id),
            |data| {
                Some((
                    plain(&frame::read(data, None)?, frame::has_caption(data)),
                    frame::id(data).unwrap_or(0),
                ))
            },
            &mut lost,
        );
        self.lost(lost);
        let was = self.original.and_then(|own| own.source.control.frame.as_deref());
        let header = match was.is_some_and(|was| was.description == frame.description) {
            true => header,
            false => frame::with_description(header, &frame.description),
        };
        self.put_header(&header, own, data, out);
        Some(())
    }

    /// `width`는 캡션이 달린 개체의 너비다.
    fn put_caption(&mut self, width: HwpUnit, old_width: Option<HwpUnit>, out: &mut Vec<u8>) {
        let caption = self.control.frame.as_deref().and_then(|frame| frame.caption);
        let list = self
            .control
            .lists
            .iter()
            .position(|list| list.role == ListRole::Caption);
        let (Some(caption), Some(list)) = (caption, list) else {
            if caption.is_some() {
                self.lose("글이 없는 캡션");
            }
            return;
        };
        let old = self
            .original
            .and_then(|own| own.source.control.frame.as_deref()?.caption);
        let old = old.map(|caption| (caption, old_width.unwrap_or(width)));
        let raw = self.original.and_then(|own| own.list_header(self.pairs[list]));
        let mut lost = vec![];
        let header = patch::settled(
            raw.zip(old.as_ref()),
            &(caption, width),
            |(caption, width): &(Caption, HwpUnit)| frame::write_caption(caption, *width),
            |data| Some((frame::read_caption(data), width)),
            &mut lost,
        );
        self.lost(lost);
        self.put_list(list, header, self.level + 1, out);
    }

    fn put_table(&mut self, out: &mut Vec<u8>) -> Option<()> {
        let control = self.control;
        let table = control.table.as_deref()?;
        let cells = control
            .lists
            .iter()
            .take_while(|list| list.role == ListRole::Cell)
            .count();
        if cells != table.cells.len() || cells == 0 {
            return None;
        }
        let id = self.new_id();
        let data = self.data(table.label, parameters::label, parameters::label_bytes);
        self.put_frame(b"tbl ", of_control(id), &[TABLE], data, out)?;
        let width = |control: &Control| {
            let own = control.table.as_deref()?.cells.iter().filter(|cell| cell.row == 0);
            Some(own.fold(0i32, |sum, cell| sum.saturating_add(cell.width.0)))
        };
        let own_width = width_of(control, width(control).unwrap_or(0));
        let old = self.original.map(|own| &*own.source.control);
        let old_width = old.map(|old| width_of(old, width(old).unwrap_or(0)));
        self.put_caption(own_width, old_width, out);

        let old = self
            .original
            .and_then(|own| own.below(TABLE).zip(own.source.control.table.as_deref()));
        let no_border = self.saving.no_border;
        let mut resolved = table.clone();
        if resolved.border_fill.is_none() {
            resolved.border_fill = Some(no_border);
            *self.saving.uses_no_border = true;
        }
        for zone in &mut resolved.zones {
            if zone.border_fill.is_none() {
                zone.border_fill = Some(no_border);
                *self.saving.uses_no_border = true;
            }
        }
        let mut lost = vec![];
        put(out, TABLE, self.level + 1, &table::rewrite(old, &resolved, &mut lost));
        for (index, cell) in table.cells.iter().enumerate() {
            let own = self.pairs[index];
            let raw = self.original.and_then(|original| original.list_header(own));
            let old = old.and_then(|(_, old)| old.cells.get(own?));
            let mut cell = cell.clone();
            let keep_none = old.is_some_and(|old| old.border_fill.is_none());
            if cell.border_fill.is_none() && !keep_none {
                cell.border_fill = Some(no_border);
                *self.saving.uses_no_border = true;
            }
            let header = table::rewrite_cell(raw.zip(old), &cell, &mut lost);
            self.put_list(index, header, self.level + 1, out);
        }
        self.lost(lost);
        Some(())
    }

    fn put_equation(&mut self, own: &doocom_model::object::Equation, out: &mut Vec<u8>) -> Option<()> {
        let id = self.new_id();
        self.put_frame(b"eqed", of_control(id), &[EQEDIT], Data::Kept, out)?;
        let old_width = self.original.map(|own| width_of(&own.source.control, 0));
        self.put_caption(width_of(self.control, 0), old_width, out);
        let old = self
            .original
            .and_then(|original| match original.source.control.object.as_deref() {
                Some(Object::Equation(old)) => Some((original.below(EQEDIT)?, old)),
                _ => None,
            });
        let mut lost = vec![];
        let data = patch::settled(old, own, equation::write, equation::read_record, &mut lost);
        put(out, EQEDIT, self.level + 1, &data);
        self.lost(lost);
        Some(())
    }

    /// 파일에 적힌 꼴의 도형을 돌려준다.
    fn put_shape(&mut self, own: &Shape, out: &mut Vec<u8>) -> Option<Shape> {
        let mut own = own.clone();
        if own.id == 0 && (self.original.is_none() || self.duplicated) {
            own.id = self.issue();
        }
        if self.original.is_none() || self.duplicated {
            self.saving
                .ids
                .dedup_shape(&mut own, self.duplicated, self.saving.document, self.source);
        } else {
            self.saving.ids.mark_shape(&own);
        }
        let old = self
            .original
            .and_then(|original| match original.source.control.object.as_deref() {
                Some(Object::Shape(shape)) => Some(shape::Original {
                    shape,
                    stream: original.stream,
                    records: shape::root(original.records)?,
                }),
                _ => None,
            });
        // 요소를 먼저 적어 본다. 적을 줄 모르는 도형이면 머리도 적지 않는다.
        let mut component = vec![];
        let level = self.level + 1;
        if !shape::write(&own, old, level, self, &mut component) {
            return None;
        }
        // 하이퍼링크는 요소 아래에 적는다. 바꿨으면 컨트롤 아래에 되풀이된 옛것을 뺀다.
        let data = match old.is_none_or(|old| old.shape.link == own.link) {
            true => Data::Kept,
            false => Data::New(None),
        };
        self.put_frame(b"gso ", of_control(own.id), &[SHAPE_COMPONENT], data, out)?;
        let old_width = self
            .original
            .zip(old)
            .map(|(own, old)| width_of(&own.source.control, old.shape.current.width.0));
        self.put_caption(width_of(self.control, own.current.width.0), old_width, out);
        out.extend(component);
        Some(shape::as_written(&own, 0))
    }

    fn put_form(&mut self, own: &doocom_model::form::Form, out: &mut Vec<u8>) -> Option<()> {
        let id = self.new_id();
        self.put_frame(b"form", of_control(id), &[FORM_OBJECT], Data::Kept, out)?;
        let old = self
            .original
            .and_then(|original| match original.source.control.object.as_deref() {
                Some(Object::Form(old)) => Some((original.below(FORM_OBJECT)?, old)),
                _ => None,
            });
        let mut lost = vec![];
        let data = patch::settled(old, own, form::write, form::read_record, &mut lost);
        put(out, FORM_OBJECT, self.level + 1, &data);
        self.lost(lost);
        Some(())
    }

    /// 메모의 글은 구역 끝에 따로 적는다.
    fn put_field(&mut self, own: &Field, out: &mut Vec<u8>) {
        let old = self.original.map(|own| own.header());
        let id = self.new_id();
        let header = field::write(own, old, id);
        let name = (!own.name.is_empty()).then(|| own.name.clone());
        let read = |data: &[u8]| parameters::name(data).filter(|name| !name.is_empty());
        let data = self.data(name, read, |own| parameters::name_bytes(own));
        self.put_header(&header, &[], data, out);
        let memos = self.control.lists.iter().enumerate();
        let memos = memos.filter(|(_, list)| list.role == ListRole::Memo && own.kind == FieldKind::Memo);
        self.written.extend(memos.map(|(at, _)| at));
    }

    fn put_setting(&mut self, setting: &Setting, out: &mut Vec<u8>) -> Option<()> {
        let issued = match setting {
            Setting::Note(kind) if self.original.is_none() => Issued {
                id: self.issue(),
                note: self.note_number(*kind),
            },
            _ => Issued::default(),
        };
        let old = self
            .original
            .and_then(|own| Some((own.header(), own.source.control.setting.as_ref()?)));
        let id = setting::name(setting)?.1;
        let mut lost = vec![];
        let header = patch::settled(
            old,
            setting,
            |setting| setting::write(setting, issued),
            |data| match (setting::read(id, data)?, setting) {
                // 세로 정렬은 아래에서 목록 머리에 적는다.
                (Setting::HeaderFooter(read), Setting::HeaderFooter(own)) => {
                    let vertical_alignment = own.vertical_alignment;
                    Some(Setting::HeaderFooter(HeaderFooter {
                        vertical_alignment,
                        ..read
                    }))
                }
                (read, _) => Some(read),
            },
            &mut lost,
        );
        let data = match setting {
            Setting::Bookmark(name) => {
                self.data(Some(name.clone()), parameters::name, |own| parameters::name_bytes(own))
            }
            _ => Data::Kept,
        };
        self.put_header(&header, &[], data, out);
        let kind = match setting {
            Setting::HeaderFooter(own) if own.edge == PageEdge::Top => ListKind::Header,
            Setting::HeaderFooter(_) => ListKind::Footer,
            Setting::Note(_) | Setting::HiddenComment => ListKind::Note,
            _ => {
                self.lost(lost);
                return Some(());
            }
        };
        // 이 컨트롤들에는 목록이 꼭 하나 있다.
        if self.control.lists.len() != 1 {
            return None;
        }
        let alignment = |setting: &Setting| match setting {
            Setting::HeaderFooter(own) => own.vertical_alignment,
            _ => Default::default(),
        };
        let page = &self.saving.section.page;
        let old = self
            .original
            .and_then(|own| own.source.control.setting.as_ref())
            .map(alignment);
        let list = patch::settled(
            self.original
                .and_then(|own| own.list_header(self.pairs[0]))
                .zip(old.as_ref()),
            &alignment(setting),
            |alignment| {
                let mut out = control::list_header(kind, page);
                table::put_placed(&mut out, (Default::default(), Default::default(), *alignment));
                out
            },
            |data| Some(table::placed(data).2),
            &mut lost,
        );
        self.lost(lost);
        self.put_list(0, list, self.level + 1, out);
        Some(())
    }

    /// 주석의 번호와 장식은 그 글에 든 자동 번호와 같다. 한글이 저장한 주석 2,522개 가운데 2,520개가 그렇다.
    fn note_number(&self, kind: NoteKind) -> AutoNumber {
        let inside = self.control.lists.iter().flat_map(|list| &list.paragraphs);
        let mut controls = inside.flat_map(|paragraph| paragraph.controls());
        let written = controls.find_map(|(_, control)| match control.setting {
            Some(Setting::AutoNumber(own)) => Some(own),
            _ => None,
        });
        written.unwrap_or_else(|| {
            let is_same = |control: &Control| control.setting == Some(Setting::Note(kind));
            let before = self.saving.document.every_paragraph().flat_map(|(path, paragraph)| {
                let own = paragraph.controls().filter(|(_, control)| is_same(control));
                let places = own.map(move |(offset, _)| Position {
                    path: path.clone(),
                    offset,
                });
                places.collect::<Vec<_>>()
            });
            let setup = &self.saving.section.setup;
            AutoNumber {
                number: before.take_while(|place| place != self.at).count().saturating_add(1) as u16,
                format: match kind {
                    NoteKind::Footnote => setup.footnotes.format,
                    NoteKind::Endnote => setup.endnotes.format,
                },
                ..AutoNumber::default()
            }
        })
    }

    fn put_section(&mut self, out: &mut Vec<u8>) {
        let below: Vec<(u16, &[u8])> = self.original.map_or(vec![], |own| {
            let parts = shape::below(own.records);
            let own_tags = parts.filter(|part| (PAGE_DEF..=PAGE_BORDER_FILL).contains(&part[0].tag));
            own_tags
                .map(|part| (part[0].tag, &own.stream[part[0].data.clone()]))
                .collect()
        });
        let original = self.original.map(|own| setup::Original {
            own: setup::read(own.stream, own.records),
            header: own.header(),
            below,
        });
        let section = self.saving.section;
        let new = match &original {
            _ if self.saving.defines(self.at) => Definition {
                page: section.page,
                outline: section.outline,
                setup: section.setup,
            },
            Some(original) => original.own.clone(),
            None => {
                self.lose("구역의 첫 문단이 아닌 곳에 든 구역 설정");
                Definition::default()
            }
        };
        let mut lost = vec![];
        let (mut header, below) = setup::write(&new, original.as_ref(), &mut lost);
        self.lost(lost);
        let masters = self.master_pages();
        let pages: Vec<MasterPages> = masters.iter().map(|(_, own)| own.pages).collect();
        setup::mark_master_pages(&mut header, &pages);
        let own_tags = [PAGE_DEF, crate::record::FOOTNOTE_SHAPE, PAGE_BORDER_FILL];
        let start = out.len();
        self.put_header(&header, &own_tags, Data::Kept, out);
        for (tag, data) in below {
            put(out, tag, self.level + 1, &data);
        }
        let records = record::part(out, start..out.len());
        let read = setup::read(out, &records);
        let expected = setup::as_written(&new);
        let rest = |own: &Definition| doocom_model::section_setup::SectionSetup {
            borders: Default::default(),
            ..own.setup
        };
        let changed = [
            ("편집 용지", read.page != expected.page),
            ("개요 번호", read.outline != expected.outline),
            ("구역 설정", rest(&read) != rest(&expected)),
            ("쪽 테두리", read.setup.borders != expected.setup.borders),
        ];
        for (what, _) in changed.iter().filter(|(_, differs)| *differs) {
            self.lose(&format!("이 형식에 담기지 않는 {what}"));
        }

        // 마지막 쪽과 임의 쪽의 것은 구역 끝에, 마지막 문단의 하위 레코드처럼 적는다.
        let mut tail = vec![];
        for (index, own) in masters {
            let page = &self.saving.section.page;
            let old = self
                .original
                .and_then(|original| self.old_master(original, self.pairs[index]?));
            let mut lost = vec![];
            let header = patch::settled(
                old.as_ref().map(|(raw, old)| (*raw, old)),
                &own,
                |own| control::list_header(ListKind::MasterPage(*own), page),
                |data| Some(control::with_written_pages(data, own)),
                &mut lost,
            );
            self.lost(lost);
            if own.in_front {
                self.lose("본문의 글보다 앞에 놓는 바탕쪽");
            }
            match own.pages {
                MasterPages::Every | MasterPages::Even | MasterPages::Odd => {
                    self.put_list(index, header, self.level + 1, out);
                }
                _ if self.level == 1 => self.put_list(index, header, 1, &mut tail),
                _ => {}
            }
        }
        if self.saving.defines(self.at) {
            self.saving.masters = Some(tail);
        }
    }

    /// 바탕쪽의 목록과 그것이 쓰이는 쪽을 파일에 적는 차례로
    fn master_pages(&mut self) -> Vec<(usize, MasterPage)> {
        let lists = &self.control.lists;
        let own = (0..lists.len()).filter(|at| lists[*at].role == ListRole::MasterPage);
        let own: Vec<usize> = own.collect();
        let kinds = match &self.control.setting {
            Some(Setting::MasterPages(kinds)) if kinds.len() == own.len() => kinds.clone(),
            _ => {
                if !own.is_empty() {
                    self.lose("바탕쪽이 쓰이는 쪽");
                }
                // 셋보다 적으면 어느 것이 빠졌는지 알 수 없다. 한글이 가장 흔히 쓰는 차례로 본다.
                let pages: &[MasterPages] = match own.len() {
                    0 | 1 => &[MasterPages::Every],
                    2 => &[MasterPages::Even, MasterPages::Odd],
                    _ => &[MasterPages::Every, MasterPages::Even, MasterPages::Odd],
                };
                let whole = |pages: &MasterPages| MasterPage {
                    pages: *pages,
                    ..MasterPage::default()
                };
                pages.iter().map(whole).collect()
            }
        };
        let order = |own: &MasterPage| match own.pages {
            MasterPages::Every => (0, 0),
            MasterPages::Even => (1, 0),
            MasterPages::Odd => (2, 0),
            MasterPages::Last => (3, 0),
            MasterPages::At(page) => (4, page),
        };
        let mut masters: Vec<(usize, MasterPage)> = own.into_iter().zip(kinds).collect();
        masters.sort_by_key(|(_, own)| order(own));
        masters.dedup_by_key(|(_, own)| own.pages);
        masters
    }

    /// 원본의 바탕쪽 하나의 목록 머리와 뜻
    fn old_master<'o>(&self, original: Original<'o>, index: usize) -> Option<(&'o [u8], MasterPage)> {
        let lists = &original.source.lists;
        let before = lists[..index]
            .iter()
            .filter(|own| own.list.role == ListRole::MasterPage);
        let Some(Setting::MasterPages(olds)) = &original.source.control.setting else {
            return None;
        };
        Some((original.list_header(Some(index))?, *olds.get(before.count())?))
    }

    /// 목록 머리와 문단들. `header`의 문단 수는 여기서 채운다.
    fn put_list(&mut self, index: usize, mut header: Vec<u8>, level: u16, out: &mut Vec<u8>) {
        self.written.insert(index);
        let own = &self.control.lists[index].paragraphs;
        let empty;
        let mut paragraphs = &own[..];
        if own.is_empty() {
            self.lose("글을 비운 목록");
            empty = [Arc::new(Paragraph::new(
                Default::default(),
                Default::default(),
                Default::default(),
            ))];
            paragraphs = &empty;
        }
        if paragraphs.len() > u16::MAX.into() {
            self.lose("한 칸에 담을 수 없는 수의 문단");
            paragraphs = &paragraphs[..u16::MAX.into()];
        }
        header[..2].copy_from_slice(&(paragraphs.len() as u16).to_le_bytes());
        put(out, LIST_HEADER, level, &header);
        let path = |inside| ParagraphPath::inside(self.at, index, inside);
        self.source.put_list(paragraphs, &path, level, out, self.saving);
    }

    fn issue(&mut self) -> u32 {
        self.saving.ids.issue(self.saving.document, self.source)
    }

    /// 원본이 있으면 원본의 번호가 남으므로 새로 짓지 않는다. 복사본이면 새 번호를 짓는다.
    fn new_id(&mut self) -> u32 {
        match self.original {
            Some(_) if !self.duplicated => 0,
            _ => self.issue(),
        }
    }
}

impl shape::Surroundings for Writing<'_, '_, '_> {
    fn issue_id(&mut self) -> u32 {
        self.issue()
    }

    fn has_text(&self, list: usize) -> bool {
        self.control
            .lists
            .get(list)
            .is_some_and(|own| own.role == ListRole::TextBox)
    }

    fn put_text(&mut self, list: usize, header: Vec<u8>, level: u16, out: &mut Vec<u8>) {
        if self.has_text(list) {
            self.put_list(list, header, level, out);
        } else {
            Writing::lose(self, "글이 없는 글상자");
        }
    }

    fn lose(&mut self, what: String) {
        Writing::lose(self, &what);
    }
}

/// 보이지 않는 테두리를 가리키는 것과 테두리가 없는 것은 같은 뜻이다.
fn without_border(control: &Control, no_border: doocom_model::style::BorderFillId) -> Control {
    let mut own = Control {
        lists: vec![],
        ..control.clone()
    };
    if let Some(table) = own.table.as_deref_mut() {
        let borders = table.cells.iter_mut().map(|cell| &mut cell.border_fill);
        let borders = borders.chain(table.zones.iter_mut().map(|zone| &mut zone.border_fill));
        for border in borders.chain([&mut table.border_fill]) {
            *border = border.filter(|id| *id != no_border);
        }
    }
    own
}

/// 개체의 너비. 비율로 정한 너비는 내용의 너비로 본다.
fn width_of(control: &Control, content: i32) -> HwpUnit {
    match control.frame.as_deref().map(|frame| frame.width) {
        Some(Extent::Length(width)) => width,
        _ => HwpUnit(content),
    }
}

/// 적으려던 도형과 다시 읽은 도형의 뜻이 같은가. 번호를 새로 지은 것과, 따로 알리는 그림의 효과는 견주지 않는다.
fn same_shape(expected: &Shape, read: &Shape) -> bool {
    fn plain(shape: &Shape, other: &Shape) -> Shape {
        let mut own = shape.clone();
        if other.id == 0 || own.id == 0 {
            own.id = 0;
        }
        match (&mut own.kind, &other.kind) {
            (ShapeKind::Picture(picture), _) => picture.has_effects = false,
            (ShapeKind::Group(children), ShapeKind::Group(others)) => {
                for (own, other) in children.iter_mut().zip(others) {
                    *own = plain(own, other);
                }
            }
            _ => {}
        }
        own
    }
    plain(expected, read) == plain(read, expected)
}

/// 새 목록마다, 원본의 몇 번째 목록에서 왔는지. 칸을 넣거나 빼면 순번이 밀리므로 그 안의 문단이 온 곳으로 짝을 찾는다. 글까지 새것인 칸은 새 칸이다.
fn pairs(control: &Control, source: Option<&InlineSource>) -> Vec<Option<usize>> {
    let Some(source) = source else {
        return vec![None; control.lists.len()];
    };
    let place = |control: &Control, at: usize| {
        let cell = control.table.as_ref().and_then(|table| table.cells.get(at));
        cell.map_or((at, 0), |cell| (cell.row.into(), cell.column.into()))
    };
    let mut origins: HashMap<SourceToken, usize> = HashMap::new();
    for (at, own) in source.lists.iter().enumerate() {
        origins.extend(own.list.paragraphs.iter().filter_map(|own| Some((own.source?, at))));
    }
    let origin = |own: &Arc<Paragraph>| origins.get(&own.source?).copied();
    let same = |at: usize, list: &List| {
        let own = source.lists.get(at).map(|own| own.list.role);
        let first = list.paragraphs.iter().find_map(origin);
        own == Some(list.role) && place(control, at) == place(&source.control, at) && first.is_none_or(|own| own == at)
    };
    let lists = &control.lists;
    if lists.len() == source.lists.len() && lists.iter().enumerate().all(|(at, list)| same(at, list)) {
        return (0..lists.len()).map(Some).collect();
    }
    let mut used = vec![false; source.lists.len()];
    let mut take = |at: usize, list: &List| {
        let free = !used[at] && source.lists[at].list.role == list.role;
        used[at] |= free;
        free.then_some(at)
    };
    let from = |list: &List| list.paragraphs.iter().filter_map(origin).find_map(|at| take(at, list));
    lists.iter().map(from).collect()
}
