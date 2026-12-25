//! 쪽과 구역과 단: 편집 용지, 나누기, 머리말과 꼬리말, 쪽 번호, 감추기

use super::{
    object::{setting, styled_paragraph},
    table::{first_of, paragraphs_of_text},
};
use crate::{
    address::Address,
    clip::inherited,
    fields,
    format::{
        border::LineFormat,
        names::{Align, Alignment, Binding, ColumnKind, ColumnOrder, NumberKind, PageEdge, Pages},
        number::NumberShape,
        para::not_negative,
        value::{Length, OrNone, Within},
    },
    registry::{Command, CommandError, Context},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    columns::{ColumnWidth, ColumnWidths, Columns},
    document::{PageSetup, Section},
    number::{AutoNumber, HeaderFooter, Hidden, NewNumber, NumberKind as Counted, PageNumber, PageNumberPlace},
    paragraph::{Control, ControlKind, Inline, LINE_BREAK, List, ListRole, Paragraph, Setting, has_inline},
    position::{ParagraphPath, Position},
    step::{Side, Step},
    style::ParaShape,
    table::CellAlignment,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// 용지 종류
#[derive(Clone, Copy, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Paper {
    A3,
    A4,
    A5,
    B4,
    B5,
    Letter,
    Legal,
}

impl Paper {
    /// 세로로 놓은 너비와 높이(0.1mm)
    fn size(self) -> (HwpUnit, HwpUnit) {
        let (width, height) = match self {
            Paper::A4 => return (PageSetup::A4.width, PageSetup::A4.height),
            Paper::A3 => (2970, 4200),
            Paper::A5 => (1480, 2100),
            Paper::B4 => (2570, 3640),
            Paper::B5 => (1820, 2570),
            Paper::Letter => (2159, 2794),
            Paper::Legal => (2159, 3556),
        };
        let units = |tenths: i32| HwpUnit((f64::from(tenths) * 7200.0 / 254.0).round() as i32);
        (units(width), units(height))
    }
}

/// 편집 용지. 적은 것만 바뀐다.
#[derive(Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PageFormat {
    /// 용지 종류. `width`, `height`와 함께 쓰지 않는다.
    paper: Option<Paper>,
    /// 용지의 너비(보이는 그대로)
    width: Option<Length>,
    /// 용지의 높이(보이는 그대로)
    height: Option<Length>,
    /// 용지 방향: 넓게. 바꾸면 너비와 높이가 서로 바뀐다.
    landscape: Option<bool>,
    /// 왼쪽 여백
    left: Option<Length>,
    /// 오른쪽 여백
    right: Option<Length>,
    /// 위쪽 여백
    top: Option<Length>,
    /// 아래쪽 여백
    bottom: Option<Length>,
    /// 머리말 여백. 본문은 위쪽 여백과 머리말 여백을 더한 자리부터다.
    header: Option<Length>,
    /// 꼬리말 여백
    footer: Option<Length>,
    /// 제본 여백
    gutter: Option<Length>,
    /// 제본
    binding: Option<Binding>,
}

/// 편집 용지
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    /// 바꿀 구역에 있는 아무 문단
    at: Address,
    /// 문서의 모든 구역을 바꾼다.
    #[serde(default)]
    whole_document: bool,
    /// 바꿀 것만 적는다.
    set: PageFormat,
}

impl Command for Setup {
    const ID: &'static str = "page.setup";
    const TITLE: &'static str = "편집 용지";
    const DESCRIPTION: &'static str = "구역의 용지 크기, 방향, 여백, 제본을 바꾼다.";
    const EXAMPLE: &'static str =
        r#"{"at": "s1/p1", "set": {"paper": "a4", "landscape": true, "left": "20mm", "right": "20mm"}}"#;
    const FAILURES: &'static [&'static str] = &[
        "`paper`는 `width`나 `height`와 함께 쓸 수 없다.",
        "여백을 빼고 남는 본문이 가로세로 10mm보다 작으면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = context.resolve(&self.at, Side::After, |_| 0)?;
        let sections = match self.whole_document {
            true => 0..context.draft.document.sections.len(),
            false => at.path.section()..at.path.section() + 1,
        };
        for index in sections {
            let own = &context.draft.document.sections[index];
            let (page, landscape) = self.set.over(own).map_err(CommandError::BadParams)?;
            let binding = self.set.binding.map_or(own.setup.binding, Into::into);
            if (page, landscape, binding) == (own.page, own.setup.landscape, own.setup.binding) {
                continue;
            }
            let own = Arc::make_mut(&mut context.draft.document.sections[index]);
            (own.page, own.setup.landscape, own.setup.binding) = (page, landscape, binding);
            context.draft.steps.push(Step::Format {
                path: ParagraphPath::body(index, 0),
            });
        }
        Ok(at)
    }
}

/// 본문이 놓일 너비와 높이의 최솟값(10mm)
const LEAST_BODY: HwpUnit = HwpUnit(2835);

impl PageFormat {
    /// 용지의 종류는 적지 않는다. 크기와 함께 줄 수 없는 것이라, 읽은 것을 그대로 되돌려줄 수 없게 된다.
    pub fn of(section: &Section) -> Self {
        let own = |length| Some(Length(length));
        let page = &section.page;
        PageFormat {
            width: own(page.width),
            height: own(page.height),
            landscape: Some(section.setup.landscape),
            left: own(page.left),
            right: own(page.right),
            top: own(page.top),
            bottom: own(page.bottom),
            header: own(page.header),
            footer: own(page.footer),
            gutter: own(page.gutter),
            binding: Some(section.setup.binding.into()),
            ..PageFormat::default()
        }
    }

    fn over(&self, section: &Section) -> Result<(PageSetup, bool), String> {
        let mut page = section.page;
        if self.paper.is_some() && (self.width.is_some() || self.height.is_some()) {
            return Err("`paper`와 `width`·`height`는 함께 쓸 수 없다. 하나만 적는다".into());
        }
        if let Some(paper) = self.paper {
            let (width, height) = paper.size();
            (page.width, page.height) = match section.setup.landscape {
                true => (height, width),
                false => (width, height),
            };
        }
        let landscape = self.landscape.unwrap_or(section.setup.landscape);
        if landscape != section.setup.landscape {
            (page.width, page.height) = (page.height, page.width);
        }
        page.width = self.width.map_or(page.width, |own| own.0);
        page.height = self.height.map_or(page.height, |own| own.0);
        for (name, given, own) in [
            ("왼쪽 여백", self.left, &mut page.left),
            ("오른쪽 여백", self.right, &mut page.right),
            ("위쪽 여백", self.top, &mut page.top),
            ("아래쪽 여백", self.bottom, &mut page.bottom),
            ("머리말 여백", self.header, &mut page.header),
            ("꼬리말 여백", self.footer, &mut page.footer),
            ("제본 여백", self.gutter, &mut page.gutter),
        ] {
            *own = given.map_or(Ok(*own), |given| not_negative(given, name))?;
        }
        let on_top =
            self.binding.map_or(section.setup.binding, Into::into) == doocom_model::section_setup::Binding::Top;
        let (beside, above) = if on_top {
            (HwpUnit::ZERO, page.gutter)
        } else {
            (page.gutter, HwpUnit::ZERO)
        };
        let width = page.width - page.left - page.right - beside;
        let height = page.height - page.top - page.bottom - page.header - page.footer - above;
        if width < LEAST_BODY || height < LEAST_BODY {
            return Err(format!(
                "여백을 빼면 본문이 {}pt × {}pt라 너무 작다. 용지는 {}pt × {}pt이고, 본문은 가로세로 {}pt 이상이어야 한다",
                width.to_points(),
                height.to_points(),
                page.width.to_points(),
                page.height.to_points(),
                LEAST_BODY.to_points()
            ));
        }
        Ok((page, landscape))
    }
}

/// 본문의 자리만 받는다. 글자 자리를 적지 않으면 앞 명령이 문단 처음에 넣은 것보다도 앞인 문단 처음이다.
fn body(context: &Context<'_>, address: &Address, what: &str) -> Result<Position, CommandError> {
    let side = match address.offset {
        Some(_) => Side::After,
        None => Side::Before,
    };
    let at = context.resolve(address, side, |_| 0)?;
    match at.path.is_body() {
        true => Ok(at),
        false => Err(CommandError::BadAddress {
            address: address.to_string(),
            reason: format!("표의 칸이나 글상자 안에서는 {what} 수 없다. 본문의 문단에서만 된다"),
        }),
    }
}

/// `at` 앞에 보이는 글이나 개체가 없고 앞 문단에서 열린 짝을 닫는 표시도 없으면 문단의 처음이다.
fn at_visible_start(paragraph: &Paragraph, at: usize) -> bool {
    let start = paragraph.text_start();
    if at <= start {
        return true;
    }
    let hidden = crate::session::hidden(paragraph);
    if !(start..at).all(&hidden) {
        return false;
    }
    // 앞 문단에서 열린 짝의 끝 표시 뒤라면, 그 앞으로 물러나면 짝의 가운데가 된다.
    let mut opened = std::collections::HashSet::new();
    for (offset, own) in paragraph.controls() {
        if offset < start || offset >= at {
            continue;
        }
        if let Some(pair) = own.pair {
            if own.begins_pair() {
                opened.insert(pair);
            } else if !opened.remove(&pair) {
                return false;
            }
        }
    }
    true
}

/// 실제로 나눌 자리와, 문단 처음의 보이지 않는 부호 때문에 앞으로 물린 거리
fn break_origin(context: &Context<'_>, at: Position) -> (Position, usize) {
    let at = context.draft.outside_guide(at);
    let Some(paragraph) = context.draft.paragraph(&at.path) else {
        return (at, 0);
    };
    let start = paragraph.text_start();
    if at_visible_start(paragraph, at.offset) {
        let skipped = at.offset.saturating_sub(start);
        return (
            Position {
                path: at.path,
                offset: start,
            },
            skipped,
        );
    }
    (at, 0)
}

/// 문단 앞에서 나누게 한다. 문단 가운데면 거기서 문단도 나눈다. 안내문 속이면 누름틀의 앞에서 나눈다. 앞에 글이 없고 보이지 않는 부호만 있는 자리에서도 문단을 가르지 않는다.
fn break_at(context: &mut Context<'_>, at: Position) -> Position {
    let (at, skipped) = break_origin(context, at);
    let start = context.draft.paragraph(&at.path).map_or(0, |own| own.text_start());
    if at.offset <= start && at.path.index() > 0 {
        return Position {
            path: at.path,
            offset: start + skipped,
        };
    }
    let mut next = context.draft.split(&at);
    next.offset += skipped;
    next
}

/// 쪽 나누기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Break {
    /// 새 쪽이 시작할 자리. 글자 자리를 적지 않으면 문단 처음이다.
    at: Address,
    /// 이 문단 앞에 있는 쪽 나누기를 없앤다.
    #[serde(default)]
    remove: bool,
}

impl Command for Break {
    const ID: &'static str = "page.break";
    const TITLE: &'static str = "쪽 나누기";
    const DESCRIPTION: &'static str = "여기서부터 새 쪽으로 나눈다. 문단 가운데면 문단도 둘로 나뉜다.";
    const EXAMPLE: &'static str = r#"{"at": "s1/p3"}"#;
    const FAILURES: &'static [&'static str] = &["표의 칸이나 글상자 안의 주소면 실패한다. 본문의 문단을 가리킨다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let mut at = body(context, &self.at, "쪽을 나눌")?;
        if !self.remove {
            at = break_at(context, at);
        }
        context.draft.format(&at.path, |own| own.breaks.page = !self.remove);
        Ok(at)
    }
}

/// 단 나누기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ColumnBreak {
    /// 새 단이 시작할 자리. 글자 자리를 적지 않으면 문단 처음이다.
    at: Address,
    /// 이 문단 앞에 있는 단 나누기를 없앤다.
    #[serde(default)]
    remove: bool,
}

impl Command for ColumnBreak {
    const ID: &'static str = "column.break";
    const TITLE: &'static str = "단 나누기";
    const DESCRIPTION: &'static str = "여기서부터 다음 단으로 나눈다. 단이 하나면 다음 쪽으로 간다.";
    const EXAMPLE: &'static str = r#"{"at": "s1/p3"}"#;
    const FAILURES: &'static [&'static str] = &["표의 칸이나 글상자 안의 주소면 실패한다. 본문의 문단을 가리킨다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let mut at = body(context, &self.at, "단을 나눌")?;
        if !self.remove {
            at = break_at(context, at);
        }
        context.draft.format(&at.path, |own| own.breaks.column = !self.remove);
        Ok(at)
    }
}

/// 구역 나누기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SplitSection {
    /// 새 구역이 시작할 자리. 글자 자리를 적지 않으면 문단 처음이다.
    at: Address,
    /// 이 문단 앞에 있는 구역 나누기를 없애고 앞 구역에 잇는다. 구역의 첫 문단을 가리킨다.
    #[serde(default)]
    remove: bool,
}

impl Command for SplitSection {
    const ID: &'static str = "section.split";
    const TITLE: &'static str = "구역 나누기";
    const DESCRIPTION: &'static str = "여기서부터 새 구역으로 나눈다. 새 구역은 새 쪽에서 시작하고, 편집 용지와 단과 바탕쪽은 앞 구역의 것을 물려받는다. 구역 없애기도 이 명령이다: 없앨 구역의 첫 문단에 `remove`를 true로 부르면 그 앞의 구역 나누기를 없애고 앞 구역에 잇는다. 그때는 앞 구역의 용지, 단, 바탕쪽, 번호가 남고 뒤 구역의 것은 버린다. 개요 번호는 앞 구역에 없으면 뒤 구역의 것을 물려받는다.";
    const EXAMPLE: &'static str = r#"{"at": "s1/p3"}"#;
    const FAILURES: &'static [&'static str] = &[
        "`remove`를 true로 하고 둘째 구역부터의 첫 문단(`s2/p1` 꼴)이 아닌 곳을 부르면 실패한다. 구역의 첫 문단을 가리킨다.",
        "누름틀 같은 필드의 가운데에서는 나눌 수 없다.",
        "표의 칸이나 글상자 안의 주소면 실패한다. 본문의 문단을 가리킨다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = body(context, &self.at, "구역을 나눌")?;
        if self.remove {
            return join(context, &at.path);
        }
        let (at, _) = break_origin(context, at);
        if fields::crosses(&context.draft.document, &at) {
            return Err(CommandError::Refused(
                "필드가 두르고 있는 글의 가운데에서는 구역을 나눌 수 없다. 필드의 앞이나 뒤를 가리키거나 `field.remove`로 먼저 푼다".into(),
            ));
        }
        let start = break_at(context, at);
        let (section, index) = (start.path.section(), start.path.index());
        let own = &context.draft.document.sections[section];
        // 여기까지 쓰던 단 설정을 이어 쓴다.
        let settings = own.paragraphs[..index].iter().flat_map(|own| own.controls());
        let columns = settings.filter(|(_, own)| own.kind == ControlKind::Columns).last();
        let columns = columns.map(|(_, own)| Control {
            source: None,
            ..Control::clone(own)
        });
        let columns = columns.unwrap_or_else(|| setting(ControlKind::Columns, Setting::Columns(Columns::default())));
        let masters = own.paragraphs.first().and_then(|own| {
            let mut controls = own.controls();
            controls.find(|(_, own)| own.kind == ControlKind::SectionStart)
        });
        // 정의 안에 머리말이 적힌 문서도 있다. 물려받는 것은 바탕쪽뿐이다.
        let is_master = |own: &&List| own.role == ListRole::MasterPage;
        let lists = masters.map_or(vec![], |(_, own)| {
            own.lists.iter().filter(is_master).map(inherited).collect()
        });
        let first = Control {
            kind: ControlKind::SectionStart,
            pair: None,
            source: None,
            lists,
            table: None,
            frame: None,
            object: None,
            setting: masters.and_then(|(_, own)| own.setting.clone()),
        };
        let own = Arc::make_mut(&mut context.draft.document.sections[section]);
        let paragraphs = own.paragraphs.split_off(index);
        let mut next = Section {
            page: own.page,
            outline: own.outline,
            setup: own.setup,
            paragraphs,
            source: None,
        };
        let has_columns = next.paragraphs.first().is_some_and(|own| {
            let mut controls = own.controls();
            controls.any(|(at, control)| at < own.text_start() && control.kind == ControlKind::Columns)
        });
        // 구역의 가운데에 정의가 또 있는 문서가 있다. 거기서 나누면 그것이 새 구역의 정의다. 구역에는 정의가 하나여야 한다.
        let has_start = next.paragraphs.first().is_some_and(|own| {
            let mut controls = own.controls();
            controls.any(|(_, control)| control.kind == ControlKind::SectionStart)
        });
        // 쪽 번호를 새로 시작하게 한 것은 앞 구역의 일이다.
        next.setup.start_numbers = Default::default();
        context.draft.document.sections.insert(section + 1, Arc::new(next));
        context.draft.steps.push(Step::SplitSection { path: start.path });
        let path = ParagraphPath::body(section + 1, 0);
        let settings = [(!has_start).then_some(first), (!has_columns).then_some(columns)];
        for (at, control) in settings.into_iter().flatten().enumerate() {
            context.draft.insert_setting(&path, at, control);
        }
        context.draft.format(&path, |own| {
            own.breaks.page = false;
            own.breaks.column = false;
            (own.breaks.section, own.breaks.columns) = (true, true);
        });
        let offset = context.draft.paragraph(&path).map_or(0, |own| own.text_start());
        Ok(Position { path, offset })
    }
}

/// `path`에서 시작하는 구역을 앞 구역에 잇는다.
///
/// 한글이 어느 구역의 설정을 남기는지는 확인하지 못했다. 앞에서 이어 읽는 글이라 앞 구역의 것을 남긴다. 뒤 구역의 문단에 놓인 머리말과 단 설정은 문단과 함께 온다.
pub fn join(context: &mut Context<'_>, path: &ParagraphPath) -> Result<Position, CommandError> {
    let section = path.section();
    if section == 0 || path.index() > 0 {
        return Err(CommandError::Refused(
            "이 문단 앞에는 구역 나누기가 없다. 둘째 구역부터의 첫 문단을 가리킨다".into(),
        ));
    }
    let settings: Vec<usize> = context.draft.paragraph(path).map_or(vec![], |own| {
        let start = own.text_start();
        let controls = own.controls().filter(|(at, _)| *at < start);
        let controls = controls.filter(|(_, own)| matches!(own.kind, ControlKind::SectionStart | ControlKind::Columns));
        controls.map(|(at, _)| at).collect()
    });
    for at in settings.into_iter().rev() {
        context.draft.replace(path, at..at + 1, "", None);
    }
    let next = context.draft.document.sections.remove(section);
    let own = Arc::make_mut(&mut context.draft.document.sections[section - 1]);
    let path = ParagraphPath::body(section - 1, own.paragraphs.len());
    own.paragraphs.extend(next.paragraphs.iter().cloned());
    // 앞 구역에 개요 번호가 없으면 남길 것이 없다. 뒤 구역의 개요 문단이 번호를 잃지 않게 물려받는다.
    own.outline = own.outline.or(next.outline);
    context.draft.steps.push(Step::JoinSection { path: path.clone() });
    context.draft.format(&path, |own| {
        (own.breaks.section, own.breaks.columns) = (false, false);
        (own.breaks.page, own.breaks.column) = (false, false);
    });
    Ok(Position { path, offset: 0 })
}

/// 단 하나의 너비와 그 뒤의 간격
#[derive(Clone, Copy, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct OwnWidth {
    /// 단의 너비
    width: Length,
    /// 다음 단과의 간격. 마지막 단에는 적지 않는다.
    gap: Option<Length>,
}

/// 단 설정. 적은 것만 바뀐다.
#[derive(Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ColumnFormat {
    /// 단의 수
    count: Option<Within<1, 255>>,
    /// 단의 종류
    kind: Option<ColumnKind>,
    /// 단을 채우는 차례
    order: Option<ColumnOrder>,
    /// 단 너비가 모두 같을 때의 간격
    gap: Option<Length>,
    /// 단마다의 너비. 단의 수만큼 적는다. 서로의 비율로 쓰여, 합이 본문 너비와 달라도 된다.
    widths: Option<Vec<OwnWidth>>,
    /// 단 사이의 구분선
    line: Option<OrNone<LineFormat>>,
}

impl ColumnFormat {
    fn is_empty(&self) -> bool {
        self.count.is_none()
            && self.kind.is_none()
            && self.order.is_none()
            && self.gap.is_none()
            && self.widths.is_none()
            && self.line.is_none()
    }
}

/// 단 설정
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FormatColumns {
    /// 새 단 설정이 시작할 문단. 다음 단 설정이나 구역의 끝까지 쓰인다.
    at: Address,
    /// 바꿀 것만 적는다. `remove`가 true면 적지 않는다.
    #[serde(default)]
    set: ColumnFormat,
    /// 이 문단 앞에 있는 단 설정을 없애고 앞의 단 설정으로 돌아간다. 구역의 첫 문단은 안 된다.
    #[serde(default)]
    remove: bool,
}

impl Command for FormatColumns {
    const ID: &'static str = "column.format";
    const TITLE: &'static str = "단 설정";
    const DESCRIPTION: &'static str = "이 문단부터 단의 수와 너비를 바꾼다. 구역 전체를 바꾸려면 구역의 첫 문단을 가리킨다. `remove`로 구역 가운데의 단 설정을 없애면 앞의 단 설정으로 돌아간다.";
    const EXAMPLE: &'static str = r#"{"at": "s1/p1", "set": {"count": 2, "gap": "8mm", "line": {"kind": "solid"}}}"#;
    const FAILURES: &'static [&'static str] = &[
        "`gap`과 `widths`를 함께 적으면 실패한다.",
        "`widths`의 수가 단의 수와 다르면 실패한다.",
        "표의 칸이나 글상자 안의 주소면 실패한다. 본문의 문단을 가리킨다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = body(context, &self.at, "단을 정할")?;
        if self.remove {
            if !self.set.is_empty() {
                return Err(CommandError::BadParams(
                    "단 설정을 없애면서(`remove`가 true) `set`을 함께 적을 수는 없다".into(),
                ));
            }
            return remove_columns(context, &at.path);
        }
        let sections = &context.draft.document.sections[at.path.section()];
        let until = sections.paragraphs[..=at.path.index()]
            .iter()
            .flat_map(|own| own.controls());
        let now = until.filter_map(|(_, control)| match &control.setting {
            Some(Setting::Columns(own)) => Some(own.clone()),
            _ => None,
        });
        let now = now.last().unwrap_or_default();
        let columns = self.set.over(now.clone()).map_err(CommandError::BadParams)?;
        let paragraph = context.draft.paragraph(&at.path).cloned();
        let Some(paragraph) = paragraph else { return Ok(at) };
        let start = paragraph.text_start();
        let mut leading = paragraph.controls().take_while(|(offset, _)| *offset < start);
        let known = leading
            .find(|(_, own)| own.kind == ControlKind::Columns)
            .map(|(offset, _)| offset);
        if known.is_none() && columns == now {
            // 이미 이대로 쓰이고 있는데 단 설정을 하나 더 놓으면 거기서 단이 새로 시작한다.
            return Ok(at);
        }
        let new = Setting::Columns(columns);
        match known {
            Some(offset) => {
                let owner = Position {
                    path: at.path.clone(),
                    offset,
                };
                context.draft.edit_control(&owner, |own| own.setting = Some(new));
            }
            None => context
                .draft
                .insert_setting(&at.path, start, setting(ControlKind::Columns, new)),
        }
        if at.path.index() > 0 {
            context.draft.format(&at.path, |own| own.breaks.columns = true);
        }
        let offset = context.draft.paragraph(&at.path).map_or(0, |own| own.text_start());
        Ok(Position { path: at.path, offset })
    }
}

/// 구역 가운데의 문단에 놓인 단 설정을 없애고 앞의 단 설정으로 돌아간다.
fn remove_columns(context: &mut Context<'_>, path: &ParagraphPath) -> Result<Position, CommandError> {
    if path.index() == 0 {
        return Err(CommandError::Refused(
            "구역의 첫 문단에 있는 단 설정은 없앨 수 없다. 한 단으로 바꾸려면 `set`의 `count`를 1로 바꾼다".into(),
        ));
    }
    let places: Vec<usize> = context.draft.paragraph(path).map_or(vec![], |own| {
        own.controls()
            .filter(|(_, control)| control.kind == ControlKind::Columns)
            .map(|(at, _)| at)
            .collect()
    });
    if places.is_empty() {
        return Err(CommandError::Refused(
            "이 문단에는 없앨 단 설정이 없다. 단이 바뀌는 문단을 가리킨다".into(),
        ));
    }
    for at in places.into_iter().rev() {
        context.draft.replace(path, at..at + 1, "", None);
    }
    context.draft.format(path, |own| own.breaks.columns = false);
    let offset = context.draft.paragraph(path).map_or(0, |own| own.text_start());
    Ok(Position {
        path: path.clone(),
        offset,
    })
}

impl ColumnFormat {
    pub fn of(own: &Columns) -> Self {
        let share = |own: u32| Length(HwpUnit(i32::try_from(own).unwrap_or(i32::MAX)));
        let (gap, widths) = match &own.widths {
            ColumnWidths::Equal { gap } => (Some(Length(*gap)), None),
            ColumnWidths::Each(shares) => {
                let each = shares.iter().map(|own| OwnWidth {
                    width: share(own.width),
                    gap: Some(share(own.gap)),
                });
                (None, Some(each.collect()))
            }
        };
        ColumnFormat {
            count: Some(Within(own.count.into())),
            kind: Some(own.kind.into()),
            order: Some(own.order.into()),
            gap,
            widths,
            line: Some(own.line.map(LineFormat::of).into()),
        }
    }

    fn over(&self, now: Columns) -> Result<Columns, String> {
        let count = self.count.map_or(now.count, |own| own.0 as u16);
        if self.gap.is_some() && self.widths.is_some() {
            return Err(
                "`gap`과 `widths`는 함께 쓸 수 없다. 단마다 너비가 다르면 `widths`의 `gap`에 간격을 적는다".into(),
            );
        }
        if count == 1 && self.widths.is_some() {
            return Err("단이 하나면 너비를 따로 정할 수 없다. 본문의 너비는 `page.setup`의 여백으로 바꾼다".into());
        }
        let widths = match (&self.widths, self.gap) {
            (Some(own), _) if own.len() != usize::from(count) => {
                return Err(format!(
                    "단이 {count}개인데 `widths`에 {}개를 적었다. 수를 맞춘다",
                    own.len()
                ));
            }
            (Some(own), _) => {
                let share = |at: usize, own: &OwnWidth| -> Result<ColumnWidth, String> {
                    let last = at + 1 == usize::from(count);
                    let gap = own
                        .gap
                        .filter(|_| !last)
                        .map_or(Ok(HwpUnit::ZERO), |gap| not_negative(gap, "단 간격"))?;
                    let width = not_negative(own.width, "단 너비")?;
                    if width == HwpUnit::ZERO {
                        return Err("단의 너비는 0보다 커야 한다".into());
                    }
                    Ok(ColumnWidth {
                        width: width.0.unsigned_abs(),
                        gap: gap.0.unsigned_abs(),
                    })
                };
                let shares = own.iter().enumerate().map(|(at, own)| share(at, own));
                ColumnWidths::each(shares.collect::<Result<_, _>>()?)
            }
            (None, Some(gap)) => ColumnWidths::Equal {
                gap: not_negative(gap, "단 간격")?,
            },
            (None, None) if count == now.count => now.widths,
            // 한글이 단을 나눌 때의 기본 간격 8mm
            (None, None) => ColumnWidths::Equal {
                gap: match now.widths {
                    ColumnWidths::Equal { gap } if now.count > 1 => gap,
                    _ => HwpUnit(2268),
                },
            },
        };
        Ok(Columns {
            kind: self.kind.map_or(now.kind, Into::into),
            count,
            widths,
            order: self.order.map_or(now.order, Into::into),
            line: match self.line {
                Some(line) => line.into_option().map(|line| line.over(now.line)),
                None => now.line,
            },
        })
    }
}

/// 머리말 넣기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Header {
    /// 머리말이 시작할 문단. 이 문단이 놓인 쪽부터 쓰인다.
    at: Address,
    /// 적용할 쪽. 적지 않으면 양쪽이다.
    pages: Option<Pages>,
    /// 머리말의 글. 줄바꿈(\n)마다 새 문단이 된다. `{page}`는 그 쪽의 번호, `{pages}`는 전체 쪽수가 된다.
    #[serde(default)]
    text: String,
    /// 정렬. 적지 않으면 스타일을 따르고, 있던 것의 글을 바꿀 때는 그대로다.
    alignment: Option<Alignment>,
}

impl Command for Header {
    const ID: &'static str = "page.header";
    const TITLE: &'static str = "머리말";
    const DESCRIPTION: &'static str = "이 문단이 놓인 쪽부터 되풀이할 머리말을 넣는다. 같은 문단에 같은 쪽의 머리말이 있으면 문단마다의 모양은 두고 그 글을 바꾼다. `as`로 이름을 붙이면 뒤 명령이 그 글을 `$이름/p1`로 이어 고친다.";
    const EXAMPLE: &'static str = r#"{"at": "s1/p1", "text": "사업 보고서"}"#;
    const FAILURES: &'static [&'static str] = &[
        "표의 칸이나 글상자 안의 주소면 실패한다. 본문의 문단을 가리킨다.",
        "바꿀 머리말에 표나 그림이 들어 있으면 실패한다. 안의 문단을 고치거나 먼저 `object.delete`로 지운다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        running(
            context,
            &self.at,
            PageEdge::Top,
            self.pages,
            (&self.text, self.alignment),
        )
    }
}

/// 꼬리말 넣기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Footer {
    /// 꼬리말이 시작할 문단. 이 문단이 놓인 쪽부터 쓰인다.
    at: Address,
    /// 적용할 쪽. 적지 않으면 양쪽이다.
    pages: Option<Pages>,
    /// 꼬리말의 글. 줄바꿈(\n)마다 새 문단이 된다. `{page}`는 그 쪽의 번호, `{pages}`는 전체 쪽수가 된다.
    #[serde(default)]
    text: String,
    /// 정렬. 적지 않으면 스타일을 따르고, 있던 것의 글을 바꿀 때는 그대로다.
    alignment: Option<Alignment>,
}

impl Command for Footer {
    const ID: &'static str = "page.footer";
    const TITLE: &'static str = "꼬리말";
    const DESCRIPTION: &'static str = "이 문단이 놓인 쪽부터 되풀이할 꼬리말을 넣는다. 같은 문단에 같은 쪽의 꼬리말이 있으면 문단마다의 모양은 두고 그 글을 바꾼다.";
    const EXAMPLE: &'static str = r#"{"at": "s1/p1", "text": "2026년 12월", "pages": "odd"}"#;
    const FAILURES: &'static [&'static str] = &[
        "표의 칸이나 글상자 안의 주소면 실패한다. 본문의 문단을 가리킨다.",
        "바꿀 꼬리말에 표나 그림이 들어 있으면 실패한다. 안의 문단을 고치거나 먼저 `object.delete`로 지운다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        running(
            context,
            &self.at,
            PageEdge::Bottom,
            self.pages,
            (&self.text, self.alignment),
        )
    }
}

fn running(
    context: &mut Context<'_>,
    address: &Address,
    edge: PageEdge,
    pages: Option<Pages>,
    (text, align): (&str, Option<Alignment>),
) -> Result<Position, CommandError> {
    let name = match edge {
        PageEdge::Top => "머리말",
        PageEdge::Bottom => "꼬리말",
    };
    let at = body(context, address, &format!("{name}을 넣을"))?;
    let mut own = HeaderFooter {
        edge: edge.into(),
        pages: pages.unwrap_or(Pages::Every).into(),
        vertical_alignment: CellAlignment::Top,
    };
    // 한 문단에 같은 것이 둘이면 배치는 뒤의 것을 쓴다. 새것도 같은 갈래의 뒤에 놓아야 보인다.
    let here = context.draft.paragraph(&at.path);
    let mut slot = here.map_or(0, |own| own.text_start());
    let mut known = None;
    for (offset, control) in here.iter().flat_map(|own| own.controls()) {
        let Some(Setting::HeaderFooter(other)) = &control.setting else {
            continue;
        };
        if other.edge == own.edge {
            slot = slot.max(offset + 1);
        }
        if (other.edge, other.pages) == (own.edge, own.pages) {
            known = Some((offset, control.clone()));
        }
    }
    let mut blanks = vec![styled_paragraph(&context.draft.document, &at, name)];
    // 있던 것은 글만 바꾼다. 새로 만들면 로고와 표와 서식이 말없이 사라진다.
    if let Some((_, known)) = &known {
        let old: Vec<_> = known.lists.iter().flat_map(|own| &own.paragraphs).collect();
        if old.iter().any(|own| holds_more(own)) {
            return Err(CommandError::Refused(format!(
                "{address}: 이 {name}에는 글 말고도 표나 그림 같은 것이 들어 있어 통째로 바꾸지 않는다. 남기고 고치려면 그 안의 문단을 고치고, 새로 만들려면 먼저 `object.delete`로 지운다"
            )));
        }
        if old.iter().any(|own| marked_text(own).is_none()) {
            context.say(format!(
                "{name}에 섞여 있던 글자 모양과 번호의 꼴은 문단마다 첫 글자의 것과 1, 2, 3으로 맞췄다"
            ));
        }
        if let Some(Setting::HeaderFooter(known)) = &known.setting {
            own.vertical_alignment = known.vertical_alignment;
        }
        if !old.is_empty() {
            let blank =
                |own: &&Arc<Paragraph>| Paragraph::new(own.para_shape, own.style, own.shape_at(own.text_start()));
            blanks = old.iter().map(blank).collect();
        }
    }
    if let Some(align) = align {
        for blank in &mut blanks {
            blank.para_shape = context.draft.with_styles(|styles| {
                let own = styles.para_shape(blank.para_shape).cloned().unwrap_or_default();
                styles.intern_para_shape(ParaShape {
                    alignment: align.into(),
                    ..own
                })
            });
        }
    }
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    // 줄마다 같은 차례에 있던 문단의 모양을 따른다. 늘어난 줄은 마지막 문단을 따른다.
    let lines = text.split('\n').enumerate();
    let paragraphs = lines.flat_map(|(at, line)| paragraphs_of_text(&blanks[at.min(blanks.len() - 1)], line));
    let mut paragraphs: Vec<_> = paragraphs.collect();
    paragraphs.iter_mut().for_each(|own| fill_numbers(Arc::make_mut(own)));
    let control = Control {
        lists: vec![List {
            role: ListRole::HeaderFooter,
            paragraphs,
        }],
        ..setting(ControlKind::HeaderFooter, Setting::HeaderFooter(own))
    };
    if let Some((offset, _)) = known {
        context.draft.replace(&at.path, offset..offset + 1, "", None);
        slot = offset;
    }
    context.draft.insert_setting(&at.path, slot, control);
    let at = Position {
        path: at.path,
        offset: slot,
    };
    let mut end = first_of(&at, 0);
    end.path = end.path.with_index(text.matches('\n').count());
    end.offset = context.draft.paragraph(&end.path).map_or(0, |own| own.len());
    Ok(end)
}

/// 글 속에서 저절로 매겨지는 번호를 적는 말
const NUMBER_MARKS: [(&str, Counted); 2] = [("{page}", Counted::Page), ("{pages}", Counted::TotalPages)];

/// 글과 번호 말고 다른 것이 든 문단인가. 책갈피처럼 보이지 않는 표시도 지우면 잃는 것이다.
fn holds_more(own: &Arc<Paragraph>) -> bool {
    own.controls().any(|(_, own)| own.kind != ControlKind::Number)
}

/// 머리말이나 꼬리말의 글이 `page.header`로 똑같이 다시 만들 수 있는 것이면 그 글. 문단이 여럿인 것은 아니다.
pub fn plain_text(own: &Control) -> Option<String> {
    let [paragraph] = &own.lists.first()?.paragraphs[..] else {
        return None;
    };
    marked_text(paragraph)
}

/// 문단의 글을 번호의 표시(`{page}`)까지 넣어 적은 것. 모양이 섞였거나, 번호의 꼴을 바꿨거나, 글로 적을 수 없는 것이 들었으면 `None`이다.
fn marked_text(paragraph: &Paragraph) -> Option<String> {
    let shape = paragraph.shape_at(0);
    let is_even = paragraph.shapes_in(0..paragraph.len()).all(|(_, own)| own == shape);
    let mut text = String::new();
    let mut plain = vec![];
    let mut controls = paragraph.inlines().iter();
    for unit in paragraph.units() {
        // 문단을 나누지 않는 줄바꿈은 글로 적으면 문단 나누기와 가릴 수 없다.
        if *unit == LINE_BREAK {
            return None;
        }
        if !has_inline(*unit) {
            plain.push(*unit);
            continue;
        }
        let Some(Inline::Control(control)) = controls.next() else {
            return None;
        };
        let Some(Setting::AutoNumber(number)) = &control.setting else {
            return None;
        };
        let (mark, _) = NUMBER_MARKS.iter().find(|(_, kind)| *kind == number.kind)?;
        if number.format != AutoNumber::default().format {
            return None;
        }
        text.push_str(&unmarked(&plain)?);
        text.push_str(mark);
        plain.clear();
    }
    text.push_str(&unmarked(&plain)?);
    is_even.then_some(text)
}

/// 번호가 아니라 글자로 친 `{page}`가 들었으면 `None`이다. 도로 주면 번호가 된다.
fn unmarked(units: &[u16]) -> Option<String> {
    let text = String::from_utf16_lossy(units);
    let is_plain = !NUMBER_MARKS.iter().any(|(mark, _)| text.contains(mark));
    is_plain.then_some(text)
}

/// `{page}`와 `{pages}`를 저절로 매겨지는 번호로 바꾼다.
fn fill_numbers(own: &mut Paragraph) {
    for (mark, kind) in NUMBER_MARKS {
        let mark: Vec<u16> = mark.encode_utf16().collect();
        while let Some(at) = own.units().windows(mark.len()).position(|own| own == mark) {
            let number = Setting::AutoNumber(AutoNumber {
                kind,
                number: 1,
                ..AutoNumber::default()
            });
            own.remove(at..at + mark.len());
            own.insert_inline(
                at,
                Inline::Control(Arc::new(setting(ControlKind::Number, number))),
                None,
            );
        }
    }
}

/// 문단의 글 앞에 조판 부호를 놓는다. `same`인 것이 이미 있으면 그것을 바꾼다. 놓인 자리를 돌려준다.
fn replace_setting(
    context: &mut Context<'_>,
    path: &ParagraphPath,
    control: Control,
    same: impl Fn(&Setting) -> bool,
) -> Position {
    let own = context.draft.paragraph(path);
    let known = own.and_then(|own| {
        let mut controls = own.controls();
        controls
            .find(|(_, own)| own.setting.as_ref().is_some_and(&same))
            .map(|(at, _)| at)
    });
    let start = own.map_or(0, |own| own.text_start());
    if let Some(at) = known {
        context.draft.replace(path, at..at + 1, "", None);
    }
    let offset = known.unwrap_or(start);
    context.draft.insert_setting(path, offset, control);
    Position {
        path: path.clone(),
        offset,
    }
}

impl crate::edit::Draft {
    /// 보이지 않는 조판 부호 하나를 문단에 놓는다. 글의 모양과 문단의 모양은 그대로다.
    pub fn insert_setting(&mut self, path: &ParagraphPath, at: usize, control: Control) {
        self.insert_inline(path, at, Inline::Control(Arc::new(control)));
    }
}

/// 쪽 번호의 자리
#[derive(Clone, Copy, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NumberPlace {
    /// 쪽의 위나 아래
    pub edge: PageEdge,
    /// 왼쪽(start), 가운데, 오른쪽(end), 안쪽, 바깥쪽
    pub align: Align,
}

/// 쪽 번호 매기기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Number {
    /// 쪽 번호가 시작할 문단. 이 문단이 놓인 쪽부터 쓰인다.
    at: Address,
    /// 번호의 자리. `"none"`이면 이 쪽부터 번호를 놓지 않는다. 적지 않으면 아래 가운데다.
    place: Option<OrNone<NumberPlace>>,
    /// 번호의 종류. 적지 않으면 1, 2, 3이다.
    number: Option<NumberShape>,
    /// 번호 양옆에 줄표를 넣는다. 적지 않으면 넣는다.
    dash: Option<bool>,
}

impl Command for Number {
    const ID: &'static str = "page.number";
    const TITLE: &'static str = "쪽 번호 매기기";
    const DESCRIPTION: &'static str = "이 문단이 놓인 쪽부터 쪽 번호를 놓는다. 시작 번호는 `number.restart`로 바꾼다.";
    const EXAMPLE: &'static str = r#"{"at": "s1/p1", "place": {"edge": "bottom", "align": "center"}, "dash": true}"#;
    const FAILURES: &'static [&'static str] = &["표의 칸이나 글상자 안의 주소면 실패한다. 본문의 문단을 가리킨다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = body(context, &self.at, "쪽 번호를 매길")?;
        let default = NumberPlace {
            edge: PageEdge::Bottom,
            align: Align::Center,
        };
        let place = self.place.unwrap_or(OrNone::Some(default)).into_option();
        let own = PageNumber {
            place: place.map(|own| PageNumberPlace {
                edge: own.edge.into(),
                align: own.align.into(),
            }),
            number_kind: self.number.unwrap_or_default().into(),
            dash: self.dash.unwrap_or(true).then_some('-'),
        };
        let section = &context.draft.document.sections[at.path.section()];
        let until = section.paragraphs[..=at.path.index()]
            .iter()
            .flat_map(|own| own.controls());
        let active = until
            .filter_map(|(_, control)| match &control.setting {
                Some(Setting::PageNumber(own)) => Some(*own),
                _ => None,
            })
            .last();
        let has_here = context.draft.paragraph(&at.path).is_some_and(|own| {
            own.controls()
                .any(|(_, control)| matches!(control.setting, Some(Setting::PageNumber(_))))
        });
        if !has_here && active.is_none_or(|now| now.place.is_none()) && own.place.is_none() {
            return Ok(start_of(context, at));
        }
        let control = setting(ControlKind::PageNumber, Setting::PageNumber(own));
        replace_setting(context, &at.path, control, |own| matches!(own, Setting::PageNumber(_)));
        Ok(start_of(context, at))
    }
}

/// 감추기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Hide {
    /// 감출 쪽에 놓인 문단
    at: Address,
    /// 머리말
    #[serde(default)]
    header: bool,
    /// 꼬리말
    #[serde(default)]
    footer: bool,
    /// 바탕쪽
    #[serde(default)]
    master_page: bool,
    /// 쪽 테두리
    #[serde(default)]
    border: bool,
    /// 쪽 배경
    #[serde(default)]
    background: bool,
    /// 쪽 번호
    #[serde(default)]
    page_number: bool,
}

impl Command for Hide {
    const ID: &'static str = "page.hide";
    const TITLE: &'static str = "감추기";
    const DESCRIPTION: &'static str = "이 문단이 놓인 쪽에서만 머리말, 꼬리말, 쪽 번호 따위를 감춘다. 이미 감춘 것이 있으면 여기 적은 것으로 바꾸고, 모두 false면 감추기를 없앤다.";
    const EXAMPLE: &'static str = r#"{"at": "s1/p1", "header": true, "page_number": true}"#;
    const FAILURES: &'static [&'static str] = &["표의 칸이나 글상자 안의 주소면 실패한다. 본문의 문단을 가리킨다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = body(context, &self.at, "감출")?;
        let own = Hidden {
            header: self.header,
            footer: self.footer,
            master_page: self.master_page,
            border: self.border,
            background: self.background,
            page_number: self.page_number,
        };
        let is_hidden = |own: &Setting| matches!(own, Setting::Hidden(_));
        if own == Hidden::default() {
            context.draft.remove_settings(&at.path, is_hidden);
        } else {
            let existing: Vec<Hidden> = context
                .draft
                .paragraph(&at.path)
                .into_iter()
                .flat_map(|own| own.controls())
                .filter_map(|(_, control)| match control.setting {
                    Some(Setting::Hidden(own)) => Some(own),
                    _ => None,
                })
                .collect();
            // 같은 감추기가 이미 놓여 있으면 다시 쓰지 않아 원본 이름표가 남는다.
            if existing == [own] {
                return Ok(start_of(context, at));
            }
            let control = setting(ControlKind::PageNumber, Setting::Hidden(own));
            replace_setting(context, &at.path, control, is_hidden);
        }
        Ok(start_of(context, at))
    }
}

/// 새 번호로 시작
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Restart {
    /// 새 번호가 시작할 문단
    at: Address,
    /// 번호의 종류. `total_pages`는 쓸 수 없다.
    kind: NumberKind,
    /// 새 번호. `"none"`이면 이 문단에 있던 새 번호를 없애고 앞에서 이어서 센다.
    number: OrNone<Within<1, 65535>>,
}

impl Command for Restart {
    const ID: &'static str = "number.restart";
    const TITLE: &'static str = "새 번호로 시작";
    const DESCRIPTION: &'static str = "이 문단부터 쪽, 각주, 미주, 그림, 표, 수식의 번호를 새로 센다.";
    const EXAMPLE: &'static str = r#"{"at": "s1/p3", "kind": "page", "number": 1}"#;
    const FAILURES: &'static [&'static str] = &[
        "`kind`가 `total_pages`면 실패한다. 전체 쪽수는 새로 셀 수 없다.",
        "표의 칸이나 글상자 안의 주소면 실패한다. 본문의 문단을 가리킨다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = body(context, &self.at, "새 번호를 시작할")?;
        if self.kind == NumberKind::TotalPages {
            return Err(CommandError::BadParams(
                "전체 쪽수는 새로 셀 수 없다. `page`, `footnote`, `endnote`, `figure`, `table`, `equation` 가운데 하나를 적는다".into(),
            ));
        }
        let kind = self.kind.into();
        let same = |other: &Setting| matches!(other, Setting::NewNumber(other) if other.kind == kind);
        let OrNone::Some(number) = self.number else {
            context.draft.remove_settings(&at.path, same);
            return Ok(start_of(context, at));
        };
        let own = NewNumber {
            kind,
            number: number.0 as u16,
        };
        let control = setting(ControlKind::Number, Setting::NewNumber(own));
        replace_setting(context, &at.path, control, same);
        Ok(start_of(context, at))
    }
}

/// 조판 부호를 놓은 뒤에 커서가 설, 문단의 글이 시작하는 자리
fn start_of(context: &Context<'_>, at: Position) -> Position {
    let offset = context.draft.paragraph(&at.path).map_or(0, |own| own.text_start());
    Position { path: at.path, offset }
}
