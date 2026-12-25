//! 컨트롤 머리와 그 하위 레코드가 무엇인지 가린다. 읽을 때와, 쓴 것을 다시 읽어 볼 때 함께 쓴다.

use crate::{
    codes::set,
    equation, field, form, frame, parameters,
    record::{CTRL_DATA, LIST_HEADER, PARA_HEADER, Record, TABLE, u16_at},
    setting, setup, shape, table,
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    document::PageSetup,
    frame::Frame,
    number::{MasterPage, MasterPages},
    object::Object,
    paragraph::{Control, ListRole, Setting},
    table::Table,
};
use std::ops::Range;

/// 컨트롤의 목록 머리 하나와 그 뒤의 문단들
pub struct Listed<'a> {
    pub header: &'a Record,
    pub role: ListRole,
    pub body: &'a [Record],
}

/// 컨트롤 안의 문단 목록들. 칸과 글상자가 앞에, 캡션이 맨 뒤에 있다. 캡션이 있고 없음에 칸의 순번이 밀리지 않는다.
///
/// 목록 머리 뒤에 같은 수준의 문단들이 이어진다. 한글이 저장한 개발용 문서의 목록 약 45만 개가 모두 그렇고, 머리에 적힌 문단 수도 모두 맞다. 그래서 컨트롤의 종류마다 따로 읽지 않는다.
pub fn lists<'a>(id: &[u8; 4], records: &'a [Record]) -> Vec<Listed<'a>> {
    // 이 표의 레코드. 칸 안에 든 표의 레코드는 수준이 더 깊다.
    let own_table = records
        .iter()
        .position(|record| record.tag == TABLE && record.level == records[0].level + 1);
    let mut found = vec![];
    for (at, header, body) in listed(records) {
        let captioned = match id {
            // 표의 캡션은 표 레코드보다 앞에 있고 칸은 뒤에 있다.
            b"tbl " => own_table.is_some_and(|table| at < table),
            // 개체의 캡션은 컨트롤 바로 아래에, 글상자의 글은 개체 요소 아래에 있다.
            b"gso " | b"eqed" => header.level == records[0].level + 1,
            _ => false,
        };
        let role = match id {
            _ if captioned => ListRole::Caption,
            b"tbl " => ListRole::Cell,
            b"gso " => ListRole::TextBox,
            b"head" | b"foot" => ListRole::HeaderFooter,
            b"fn  " | b"en  " => ListRole::Note,
            b"secd" => ListRole::MasterPage,
            _ => ListRole::Other,
        };
        found.push(Listed { header, role, body });
    }
    found.sort_by_key(|own| own.role == ListRole::Caption);
    found
}

/// 목록 머리마다 그 자리와 문단들의 레코드. 문단이 없는 것은 뺀다.
pub fn listed(records: &[Record]) -> Vec<(usize, &Record, &[Record])> {
    let mut found = vec![];
    let mut next = 0;
    while let Some(header) = records.get(next) {
        let at = next;
        next += 1;
        if header.tag != LIST_HEADER {
            continue;
        }
        let own = |record: &&Record| {
            record.level > header.level || (record.level == header.level && record.tag == PARA_HEADER)
        };
        let body = &records[next..next + records[next..].iter().take_while(own).count()];
        if body.first().is_none_or(|first| first.level != header.level) || header.data.len() < 2 {
            continue;
        }
        found.push((at, header, body));
        next += body.len();
    }
    found
}

/// 글 말고 모델에 담는 것
#[derive(Default)]
pub struct Details {
    pub table: Option<Table>,
    pub frame: Option<Frame>,
    pub object: Option<Object>,
    pub setting: Option<Setting>,
}

/// `id`는 글 속의 이름이고, `records`는 컨트롤의 레코드 전부이고, `lists`는 `lists`가 준 차례의 목록 머리의 자리와 갈래다.
pub fn details(stream: &[u8], id: &[u8; 4], records: &[Record], lists: &[(Range<usize>, ListRole)]) -> Details {
    let data = &stream[records[0].data.clone()];
    let headers = |role: ListRole| {
        let own = lists.iter().filter(move |(_, own)| *own == role);
        own.map(|(header, _)| &stream[header.clone()])
    };
    let caption = headers(ListRole::Caption).next();
    let mut out = Details::default();
    let own_data = || parameters::below(stream, records);
    let own_name = || own_data().and_then(parameters::name);
    if data.len() < 4 {
        return out;
    }
    match id {
        b"tbl " | b"gso " | b"eqed" | b"form" => out.frame = frame::read(data, caption),
        b"secd" => out.setting = master_pages(data, headers(ListRole::MasterPage)),
        b"bokm" => out.setting = Some(Setting::Bookmark(own_name().unwrap_or_default())),
        [b'%', ..] => out.setting = field::read(id, data, own_name()).map(Setting::Field),
        id => {
            out.setting = setting::read(id, data);
            if let (Some(Setting::HeaderFooter(own)), Some(header)) =
                (&mut out.setting, headers(ListRole::HeaderFooter).next())
            {
                own.vertical_alignment = table::placed(header).2;
            }
        }
    }
    match id {
        b"tbl " if !lists.is_empty() => {
            out.table = table::read(stream, records, headers(ListRole::Cell));
            if let Some(table) = &mut out.table {
                table.label = own_data().and_then(parameters::label);
            }
        }
        b"form" => out.object = form::read(stream, records).map(Object::Form),
        b"gso " => {
            let headers: Vec<Range<usize>> = lists.iter().map(|(header, _)| header.clone()).collect();
            let mut own = shape::read(stream, records, &headers);
            // 하이퍼링크를 개체 요소가 아니라 컨트롤 바로 아래에 적은 문서도 있다.
            if let Some(own) = own.as_mut().filter(|own| own.link.is_none()) {
                own.link = own_data().and_then(parameters::link);
            }
            out.object = own.map(Object::Shape);
        }
        b"eqed" => out.object = equation::read(stream, records).map(Object::Equation),
        _ => {}
    }
    out
}

// 바탕쪽과 머리말, 꼬리말의 목록 머리에서 글이 들어가는 크기가 있는 자리
const AREA_WIDTH_AT: usize = 8;
const AREA_HEIGHT_AT: usize = 12;
/// 구역 끝에 있는 바탕쪽의 목록 머리에서 쓰이는 쪽의 자리. 3은 마지막 쪽이고 4부터는 1쪽부터의 번호다. 명세에는 없고, `exam_science.hwp`의 바탕쪽 넷에 적힌 쪽 번호와 `exam_kor`의 두 형식에서 확인했다.
const EXTENDED_AT: usize = 18;
const LAST_PAGE: u16 = 3;
/// 겹쳐 놓는다는 표시의 자리. `two-sections-2020`의 두 형식에서 하나를 확인했다. 본문의 앞에 놓는다는 표시는 켜진 문서를 보지 못해 자리를 모른다.
const OVERLAPS_AT: usize = 22;
const AREA_LENGTH: usize = 34;
const NOTE_LENGTH: usize = 16;

/// 구역 정의에 딸린 바탕쪽들이 쓰이는 쪽. 표시와 목록의 수가 맞지 않으면 알 수 없다.
fn master_pages<'a>(definition: &[u8], headers: impl Iterator<Item = &'a [u8]>) -> Option<Setting> {
    let mut plain = setup::master_pages(definition);
    let mut masters = vec![];
    for header in headers {
        let is_extended = u16_at(header, EXTENDED_AT).is_some_and(|code| code >= LAST_PAGE);
        let pages = if is_extended { MasterPages::Last } else { plain.next()? };
        let own = MasterPage {
            pages,
            ..MasterPage::default()
        };
        masters.push(with_written_pages(header, own));
    }
    (!masters.is_empty() && plain.next().is_none()).then_some(Setting::MasterPages(masters))
}

/// 원본이 없는 목록의 머리. 문단의 수는 비워 둔다. 칸과 글상자와 캡션의 것은 저마다의 모듈이 적는다.
pub fn list_header(kind: ListKind, page: &PageSetup) -> Vec<u8> {
    // 깨진 용지의 값은 넘칠 수 있다. 음수면 0이다.
    let rest = |whole: HwpUnit, parts: &[HwpUnit]| {
        let rest = parts.iter().fold(whole.0, |rest, own| rest.saturating_sub(own.0));
        rest.max(0)
    };
    let width = rest(page.width, &[page.left, page.right, page.gutter]);
    let height = match kind {
        ListKind::Note => return vec![0; NOTE_LENGTH],
        ListKind::Header => page.header.0,
        ListKind::Footer => page.footer.0,
        ListKind::MasterPage(_) => rest(page.height, &[page.top, page.bottom, page.header, page.footer]),
    };
    let mut out = vec![0; AREA_LENGTH];
    set(&mut out, AREA_WIDTH_AT, &width.to_le_bytes());
    set(&mut out, AREA_HEIGHT_AT, &height.to_le_bytes());
    if let ListKind::MasterPage(own) = kind {
        let extended = match own.pages {
            MasterPages::Last => LAST_PAGE,
            MasterPages::At(page) => page.saturating_add(LAST_PAGE),
            _ => 0,
        };
        set(&mut out, EXTENDED_AT, &extended.to_le_bytes());
        set(&mut out, OVERLAPS_AT, &u16::from(own.overlaps).to_le_bytes());
    }
    out
}

/// 목록 머리에 적힌 바탕쪽의 쓰임. 양쪽·짝수 쪽·홀수 쪽 가운데 무엇인지와 적을 자리를 모르는 것은 `own`대로다.
pub fn with_written_pages(header: &[u8], own: MasterPage) -> MasterPage {
    let pages = match u16_at(header, EXTENDED_AT) {
        Some(LAST_PAGE) => MasterPages::Last,
        Some(code) if code > LAST_PAGE => MasterPages::At(code - LAST_PAGE),
        _ => own.pages,
    };
    MasterPage {
        pages,
        overlaps: u16_at(header, OVERLAPS_AT) == Some(1),
        ..own
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum ListKind {
    Header,
    Footer,
    Note,
    MasterPage(MasterPage),
}

/// 파일에 적는 이름이 같은가. 글 속에도 이름이 적혀 있어서, 이름이 같아야 글을 두고 컨트롤만 고칠 수 있다.
pub fn same_name(a: &Control, b: &Control) -> bool {
    let name = |own: &Control| own.setting.as_ref().and_then(setting::name);
    a.kind == b.kind && name(a) == name(b)
}

/// 모델에 담지 않아 원본 없이 쓰면 사라지는 것들의 이름. 안의 글에 든 컨트롤의 것은 세지 않는다.
pub fn unmodeled(stream: &[u8], id: &[u8; 4], records: &[Record], lists: &[Listed]) -> Vec<&'static str> {
    let mut found = vec![];
    let inside = |record: &Record| {
        let ends = |own: &Listed| Some((own.body.first()?.start, own.body.last()?.start));
        lists
            .iter()
            .filter_map(ends)
            .any(|(first, last)| (first..=last).contains(&record.start))
    };
    if !matches!(id, b"bokm" | [b'%', ..]) {
        let own = records
            .iter()
            .filter(|record| record.tag == CTRL_DATA && !inside(record));
        let known = |data: &[u8]| {
            parameters::is_empty(data) || parameters::link(data).is_some() || parameters::label(data).is_some()
        };
        let unknown = own
            .map(|record| &stream[record.data.clone()])
            .filter(|data| !known(data));
        found.extend(unknown.filter_map(|data| match parameters::presentation(data) {
            Some(is_used) => is_used.then_some("프레젠테이션 설정"),
            None => Some("개체에 덧붙은 자료"),
        }));
    }
    // 칸과 글상자 밖의 글이 놓이는 방식은 머리말과 캡션의 세로 정렬 말고는 모델에 없다.
    let plain = |own: &&Listed| {
        let (direction, wrap, alignment) = table::placed(&stream[own.header.data.clone()]);
        let known = matches!(own.role, ListRole::HeaderFooter | ListRole::Caption) || alignment == Default::default();
        direction == Default::default() && wrap == Default::default() && known
    };
    let others = lists
        .iter()
        .filter(|own| !matches!(own.role, ListRole::Cell | ListRole::TextBox));
    found.extend(
        others
            .filter(|own| !plain(own))
            .map(|_| "글의 방향과 줄바꿈과 세로 정렬"),
    );
    let boxes = lists.iter().filter(|own| own.role == ListRole::TextBox);
    let named = boxes.filter(|own| table::name(&stream[own.header.data.clone()]).is_some());
    found.extend(named.map(|_| "글상자의 이름"));
    found
}
