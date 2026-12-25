//! 구역마다의 설정: 시작 번호, 첫 쪽에서 감추기, 주석의 모양

use crate::{
    address::Address,
    format::{
        border::LineFormat,
        names::{NoteKind, NoteNumbering, NotePlace, Pages, Shown, TextDirection},
        number::NumberShape,
        para::not_negative,
        value::{Distance, Length, OrNone, Within},
    },
    registry::{Command, CommandError, Context},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    number::NumberKind,
    paragraph::Setting,
    position::{ParagraphPath, Position},
    section_setup::{NoteLineLength, NoteShape, SectionSetup, Shown as ShownPages},
    step::{Side, Step},
    style::Measure,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{ops::Range, sync::Arc};

/// 구역에서 새로 시작하는 번호. `"none"`이면 앞 구역에 이어 센다.
type Start = OrNone<Within<1, 65535>>;

/// 구역 설정. 적은 것만 바뀐다.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SectionFormat {
    /// 구역의 첫 쪽 번호를 짝수(even)나 홀수(odd)로 맞춘다. `every`면 맞추지 않는다.
    pub starts_on: Option<Pages>,
    /// 시작 쪽 번호
    pub page_start: Option<Start>,
    /// 시작 그림 번호
    pub figure_start: Option<Start>,
    /// 시작 표 번호
    pub table_start: Option<Start>,
    /// 시작 수식 번호
    pub equation_start: Option<Start>,
    /// 첫 쪽에서 머리말 감추기
    pub hide_header: Option<bool>,
    /// 첫 쪽에서 꼬리말 감추기
    pub hide_footer: Option<bool>,
    /// 첫 쪽에서 바탕쪽 감추기
    pub hide_master_page: Option<bool>,
    /// 첫 쪽에서 쪽 번호 감추기
    pub hide_page_number: Option<bool>,
    /// 쪽 테두리가 보이는 쪽
    pub border: Option<Shown>,
    /// 쪽 배경이 보이는 쪽
    pub background: Option<Shown>,
    /// 쪽의 첫머리에 오는 빈 줄 감추기
    pub hide_empty_lines: Option<bool>,
    /// 글자 방향
    pub direction: Option<TextDirection>,
    /// 기본 탭 간격
    pub default_tab: Option<Distance>,
    /// 줄 격자의 간격
    pub line_grid: Option<OrNone<Length>>,
    /// 글자 격자의 간격
    pub character_grid: Option<OrNone<Length>>,
}

impl SectionFormat {
    pub fn of(own: &SectionSetup) -> Self {
        let start = |own: Option<u16>| Some(own.map(|own| Within(own.into())).into());
        let (first, numbers) = (&own.first_page, &own.start_numbers);
        SectionFormat {
            starts_on: Some(own.starts_on.into()),
            page_start: start(numbers.page),
            figure_start: start(numbers.figure),
            table_start: start(numbers.table),
            equation_start: start(numbers.equation),
            hide_header: Some(first.hide_header),
            hide_footer: Some(first.hide_footer),
            hide_master_page: Some(first.hide_master_page),
            hide_page_number: Some(first.hide_page_number),
            border: Some(first.border.into()),
            background: Some(first.background.into()),
            hide_empty_lines: Some(own.hide_empty_lines),
            direction: Some(own.direction.into()),
            default_tab: Some(Distance(own.default_tab)),
            line_grid: Some(own.line_grid.map(Length).into()),
            character_grid: Some(own.character_grid.map(Length).into()),
        }
    }

    fn over(&self, now: &SectionSetup) -> Result<SectionSetup, String> {
        let mut own = *now;
        own.starts_on = self.starts_on.map_or(own.starts_on, Into::into);
        // 짝수나 홀수에 맞추는 것과 번호를 직접 정하는 것은 한글에서도 한 자리의 선택이다.
        let sided = |own: &SectionSetup| own.starts_on != doocom_model::number::Pages::Every;
        let numbered = self.page_start.is_some_and(|own| own.into_option().is_some());
        if self.starts_on.is_some() && sided(&own) {
            if numbered {
                return Err("`starts_on`을 짝수나 홀수로 하면 `page_start`를 정할 수 없다. 하나만 준다".into());
            }
            own.start_numbers.page = None;
        } else if numbered {
            own.starts_on = Default::default();
        }
        for (given, start) in [
            (self.page_start, &mut own.start_numbers.page),
            (self.figure_start, &mut own.start_numbers.figure),
            (self.table_start, &mut own.start_numbers.table),
            (self.equation_start, &mut own.start_numbers.equation),
        ] {
            *start = given.map_or(*start, |given| given.into_option().map(|own| own.0 as u16));
        }
        let first = &mut own.first_page;
        first.hide_header = self.hide_header.unwrap_or(first.hide_header);
        first.hide_footer = self.hide_footer.unwrap_or(first.hide_footer);
        first.hide_master_page = self.hide_master_page.unwrap_or(first.hide_master_page);
        first.hide_page_number = self.hide_page_number.unwrap_or(first.hide_page_number);
        let shown = |given: Option<Shown>, now: ShownPages| given.map_or(now, Into::into);
        first.border = shown(self.border, first.border);
        first.background = shown(self.background, first.background);
        own.hide_empty_lines = self.hide_empty_lines.unwrap_or(own.hide_empty_lines);
        own.direction = self.direction.map_or(own.direction, Into::into);
        if let Some(Distance(tab)) = self.default_tab {
            let positive = match tab {
                Measure::Length(length) => length > HwpUnit::ZERO,
                Measure::Characters(count) => count > 0,
            };
            if !positive {
                return Err("기본 탭 간격은 0보다 커야 한다".into());
            }
            own.default_tab = tab;
        }
        let grid = |given: Option<OrNone<Length>>, now: Option<HwpUnit>| match given.map(OrNone::into_option) {
            Some(Some(own)) if own.0 <= HwpUnit::ZERO => {
                Err("격자의 간격은 0보다 커야 한다. 없애려면 \"none\"을 준다".to_owned())
            }
            Some(given) => Ok(given.map(|own| own.0)),
            None => Ok(now),
        };
        own.line_grid = grid(self.line_grid, own.line_grid)?;
        own.character_grid = grid(self.character_grid, own.character_grid)?;
        Ok(own)
    }
}

/// 구역 설정
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Format {
    /// 바꿀 구역에 있는 아무 문단
    at: Address,
    /// 문서의 모든 구역을 바꾼다.
    #[serde(default)]
    whole_document: bool,
    /// 바꿀 것만 적는다.
    set: SectionFormat,
}

impl Command for Format {
    const ID: &'static str = "section.format";
    const TITLE: &'static str = "구역 설정";
    const DESCRIPTION: &'static str = "구역의 시작 번호, 첫 쪽에서 감출 것, 빈 줄 감추기, 기본 탭 간격, 격자를 바꾼다. 용지와 여백은 `page.setup`으로 바꾼다.";
    const EXAMPLE: &'static str = r#"{"at": "s1/p1", "set": {"page_start": 5, "hide_header": true}}"#;
    const FAILURES: &'static [&'static str] =
        &["`starts_on`을 짝수나 홀수로 하면서 `page_start`를 적으면 실패한다. 하나만 적는다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = context.resolve(&self.at, Side::After, |_| 0)?;
        change(context, sections(context, &at, self.whole_document), |own| {
            self.set.over(own)
        })?;
        Ok(at)
    }
}

fn sections(context: &Context<'_>, at: &Position, all: bool) -> Range<usize> {
    match all {
        true => 0..context.draft.document.sections.len(),
        false => at.path.section()..at.path.section() + 1,
    }
}

fn change(
    context: &mut Context<'_>,
    sections: Range<usize>,
    over: impl Fn(&SectionSetup) -> Result<SectionSetup, String>,
) -> Result<(), CommandError> {
    for index in sections {
        let now = context.draft.document.sections[index].setup;
        let new = over(&now).map_err(CommandError::BadParams)?;
        if new != now {
            Arc::make_mut(&mut context.draft.document.sections[index]).setup = new;
            context.draft.steps.push(Step::Format {
                path: ParagraphPath::body(index, 0),
            });
        }
    }
    Ok(())
}

/// 구분선의 길이. `{"length": "50mm"}`, `"third_of_column"`(단의 3분의 1), `"column"`(단의 너비)
#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LineLength {
    Length(Length),
    ThirdOfColumn,
    Column,
}

/// 각주나 미주의 모양. 적은 것만 바뀐다.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoteFormat {
    /// 번호의 종류
    pub number: Option<NumberShape>,
    /// 번호 앞의 장식 글자
    pub prefix: Option<OrNone<char>>,
    /// 번호 뒤의 장식 글자
    pub suffix: Option<OrNone<char>>,
    /// 주석 내용의 번호를 위 첨자로
    pub superscript: Option<bool>,
    /// 번호 매기기
    pub restart: Option<NoteNumbering>,
    /// 시작 번호. 번호를 구역마다 새로 매길 때 쓰인다.
    pub start: Option<Within<1, 65535>>,
    /// 구분선
    pub line: Option<OrNone<LineFormat>>,
    /// 구분선의 길이
    pub line_length: Option<LineLength>,
    /// 구분선 위의 간격
    pub above_line: Option<Length>,
    /// 구분선 아래의 간격
    pub below_line: Option<Length>,
    /// 주석 사이의 간격
    pub between_notes: Option<Length>,
    /// 주석을 놓는 자리
    pub place: Option<NotePlace>,
    /// 글 바로 아래에 이어 놓는다.
    pub beneath_text: Option<bool>,
}

impl NoteFormat {
    pub fn of(own: &NoteShape) -> Self {
        NoteFormat {
            number: NumberShape::of(own.format.number_kind),
            prefix: Some(own.format.prefix.into()),
            suffix: Some(own.format.suffix.into()),
            superscript: Some(own.format.superscript),
            restart: Some(own.numbering.into()),
            start: Some(Within(own.start.into())),
            line: Some(own.line.map(LineFormat::of).into()),
            line_length: Some(match own.line_length {
                NoteLineLength::Length(length) => LineLength::Length(Length(length)),
                NoteLineLength::ThirdOfColumn => LineLength::ThirdOfColumn,
                NoteLineLength::Column => LineLength::Column,
            }),
            above_line: Some(Length(own.above_line)),
            below_line: Some(Length(own.below_line)),
            between_notes: Some(Length(own.between_notes)),
            place: Some(own.place.into()),
            beneath_text: Some(own.beneath_text),
        }
    }

    fn over(&self, now: &NoteShape, kind: NoteKind) -> Result<NoteShape, String> {
        let mut own = *now;
        own.format.number_kind = self.number.map_or(own.format.number_kind, Into::into);
        own.format.prefix = self.prefix.map_or(own.format.prefix, OrNone::into_option);
        own.format.suffix = self.suffix.map_or(own.format.suffix, OrNone::into_option);
        own.format.superscript = self.superscript.unwrap_or(own.format.superscript);
        if kind == NoteKind::Endnote && self.restart == Some(NoteNumbering::EachPage) {
            return Err("미주의 번호는 쪽마다 새로 매길 수 없다. `continuous`나 `each_section`을 적는다".into());
        }
        own.numbering = self.restart.map_or(own.numbering, Into::into);
        own.start = self.start.map_or(own.start, |own| own.0 as u16);
        if let Some(line) = self.line {
            own.line = line.into_option().map(|line| line.over(own.line));
        }
        if let Some(length) = self.line_length {
            own.line_length = match length {
                LineLength::Length(length) => NoteLineLength::Length(not_negative(length, "구분선의 길이")?),
                LineLength::ThirdOfColumn => NoteLineLength::ThirdOfColumn,
                LineLength::Column => NoteLineLength::Column,
            };
        }
        for (name, given, side) in [
            ("구분선 위의 간격", self.above_line, &mut own.above_line),
            ("구분선 아래의 간격", self.below_line, &mut own.below_line),
            ("주석 사이의 간격", self.between_notes, &mut own.between_notes),
        ] {
            *side = given.map_or(Ok(*side), |given| not_negative(given, name))?;
        }
        if let Some(place) = self.place {
            let at_end = matches!(place, NotePlace::DocumentEnd | NotePlace::SectionEnd);
            if at_end != (kind == NoteKind::Endnote) {
                return Err(match kind {
                    NoteKind::Footnote => {
                        "각주의 자리는 `each_column`, `across_columns`, `rightmost_column` 가운데 하나다"
                    }
                    NoteKind::Endnote => "미주의 자리는 `document_end`, `section_end` 가운데 하나다",
                }
                .into());
            }
            own.place = place.into();
        }
        own.beneath_text = self.beneath_text.unwrap_or(own.beneath_text);
        Ok(own)
    }
}

/// 각주·미주 모양
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FormatNotes {
    /// 바꿀 구역에 있는 아무 문단
    at: Address,
    /// 각주나 미주
    kind: NoteKind,
    /// 문서의 모든 구역을 바꾼다.
    #[serde(default)]
    whole_document: bool,
    /// 바꿀 것만 적는다.
    set: NoteFormat,
}

impl Command for FormatNotes {
    const ID: &'static str = "note.format";
    const TITLE: &'static str = "각주·미주 모양";
    const DESCRIPTION: &'static str = "구역에 있는 각주나 미주의 번호 모양, 번호 매기기, 구분선, 간격, 놓는 자리를 바꾼다. 이미 단 주석의 번호 모양도 함께 바뀐다.";
    const EXAMPLE: &'static str = r#"{"at": "s1/p1", "kind": "footnote", "set": {"number": "circled_digit", "suffix": "none", "line_length": "column"}}"#;
    const FAILURES: &'static [&'static str] = &[
        "미주에 `restart`를 `each_page`로 하면 실패한다.",
        "`place`가 그 주석에 없는 자리면 실패하고, 쓸 수 있는 자리를 말한다. 각주와 미주의 자리가 다르다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = context.resolve(&self.at, Side::After, |_| 0)?;
        let sections = sections(context, &at, self.whole_document);
        change(context, sections.clone(), |own| {
            let mut own = *own;
            let shape = match self.kind {
                NoteKind::Footnote => &mut own.footnotes,
                NoteKind::Endnote => &mut own.endnotes,
            };
            *shape = self.set.over(shape, self.kind)?;
            Ok(own)
        })?;
        self.renumber(context, &sections);
        Ok(at)
    }
}

impl FormatNotes {
    /// 주석마다 자기 번호의 꼴을 갖고 있으므로 함께 바꾼다.
    fn renumber(&self, context: &mut Context<'_>, sections: &Range<usize>) {
        let wanted = match self.kind {
            NoteKind::Footnote => NumberKind::Footnote,
            NoteKind::Endnote => NumberKind::Endnote,
        };
        let mut places = vec![];
        for (path, own) in context.draft.document.every_paragraph() {
            if !sections.contains(&path.section()) {
                continue;
            }
            let numbers = own
                .controls()
                .filter(|(_, own)| matches!(&own.setting, Some(Setting::AutoNumber(own)) if own.kind == wanted));
            places.extend(numbers.map(|(offset, _)| Position {
                path: path.clone(),
                offset,
            }));
        }
        for at in places {
            let setup = context.draft.document.sections[at.path.section()].setup;
            let format = match self.kind {
                NoteKind::Footnote => setup.footnotes.format,
                NoteKind::Endnote => setup.endnotes.format,
            };
            context.draft.edit_control(&at, |own| {
                if let Some(Setting::AutoNumber(own)) = &mut own.setting {
                    own.format = format;
                }
            });
        }
    }
}
