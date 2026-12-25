use crate::{
    columns::Columns,
    field::Field,
    frame::Frame,
    mark::{Overlap, Ruby, TrackedChange},
    number::{AutoNumber, HeaderFooter, Hidden, MasterPage, NewNumber, PageNumber, Pages},
    object::Object,
    position::{ParagraphPath, Position},
    source_token::{SourceToken, SourceTokens},
    style::{CharShapeId, ParaShapeId, StyleId},
    table::Table,
};
use doocom_geom::{color::Color, unit::HwpUnit};
use std::{ops::Range, sync::Arc};

/// 컨트롤이 차지하는 글자 자리에 들어가는 문자(U+FFFC OBJECT REPLACEMENT CHARACTER)
pub const OBJECT: u16 = 0xFFFC;
pub const TAB: u16 = 0x09;
pub const LINE_BREAK: u16 = 0x0A;
/// 줄이 나뉘지 않는 빈칸(묶음 빈칸)
pub const NO_BREAK_SPACE: u16 = 0xA0;
/// 글꼴에 상관없이 폭이 일정한 빈칸(고정폭 빈칸)
pub const FIXED_SPACE: u16 = 0x2007;
/// 줄 끝에서만 보이는 하이픈
pub const HYPHEN: u16 = 0xAD;

/// 컨트롤 안에 컨트롤이 들 수 있는 겹의 한도. 한글 문서에서 본 가장 깊은 것은 6겹이다. 깨진 파일이나 표를 자기 안에 거듭 붙여 넣은 문서가 스택을 넘치게 하지 못하게 읽는 쪽과 쓰는 쪽이 함께 지킨다.
pub const DEEPEST: usize = 50;

/// 문단 하나. 글자는 UTF-16 단위로 세고, 컨트롤과 탭도 한 자리를 차지한다.
///
/// 글자 속의 `OBJECT`와 `TAB`은 `inlines`와 나온 순서대로 하나씩 짝이 맞는다. 이 짝은 이 타입의 메서드만 바꾼다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paragraph {
    text: Vec<u16>,
    inlines: Vec<Inline>,
    /// 처음은 늘 0에서 시작하고, 시작 위치가 커지는 순서다. 문단 끝 표시도 모양이 있어서 마지막 것은 글자 수와 같은 자리에서 시작할 수 있다.
    shapes: Vec<ShapeRun>,
    pub para_shape: ParaShapeId,
    pub style: StyleId,
    pub breaks: Breaks,
    /// 변경 추적으로 앞 문단의 끝을 지워 그 문단에 이어졌다. 변경을 받아들이기 전이라 문단은 그대로 있다.
    pub merged: bool,
    pub source: Option<SourceToken>,
}

/// `start`부터 다음 것이 시작할 때까지 쓰는 글자 모양
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeRun {
    pub start: usize,
    pub shape: CharShapeId,
}

/// 문단 앞에서 나누는 것
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Breaks {
    pub section: bool,
    pub columns: bool,
    pub page: bool,
    pub column: bool,
}

/// 글자 한 자리를 차지하지만 글자만으로는 나타낼 수 없는 것
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inline {
    Tab(Tab),
    Control(Arc<Control>),
}

/// 한글이 저장한 탭의 폭과 채움. 폭은 조판의 결과라 다시 계산하면 바뀐다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tab {
    pub width: HwpUnit,
    pub leader: u8,
    pub kind: u8,
    /// 위의 셋으로 나타내지 못하는 값이 원본에 있으면 그 이름표. 셋 가운데 하나를 바꾸면 비워야 한다.
    pub source: Option<SourceToken>,
}

/// 글자가 아닌 것. 무엇인지와 그 안의 글만 알고 나머지는 원본에 둔다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Control {
    pub kind: ControlKind,
    /// 형광펜이나 누름틀처럼 시작과 끝이 짝을 이루는 것이면, 둘이 함께 갖는 이름표. 읽은 것이면 시작 쪽의 `source`이고 새로 만든 것이면 `Control::new_pair`가 준 것이다.
    pub pair: Option<SourceToken>,
    pub source: Option<SourceToken>,
    /// 안에 든 문단 목록들. `ParagraphPath`는 이 순번으로 안을 가리킨다. 표는 칸이 앞에서부터이고 캡션이 맨 뒤다.
    pub lists: Vec<List>,
    /// 표면 그 틀. 틀을 읽지 못한 표는 `None`이고 글만 다룬다.
    pub table: Option<Box<Table>>,
    /// 표, 그림, 수식처럼 자리를 차지하는 개체면 그 크기와 자리. 묶음 안의 개체에는 따로 없다.
    pub frame: Option<Box<Frame>>,
    /// 그림·도형·글상자·OLE·차트·수식이면 그 내용
    pub object: Option<Box<Object>>,
    /// 번호, 단, 필드, 표시처럼 개체가 아닌 컨트롤의 내용. 짝을 이루는 것이면 시작하는 쪽에만 있다. 구역 정의에는 바탕쪽이 쓰이는 곳만 있고 나머지 구역 설정은 `Section`에 있다.
    pub setting: Option<Setting>,
}

/// 개체가 아닌 컨트롤의 내용
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setting {
    Columns(Columns),
    AutoNumber(AutoNumber),
    NewNumber(NewNumber),
    PageNumber(PageNumber),
    /// 홀짝 조정: 이 쪽을 홀수 쪽이나 짝수 쪽으로 만든다.
    PageParity(Pages),
    Hidden(Hidden),
    HeaderFooter(HeaderFooter),
    Note(NoteKind),
    /// 구역 정의의 바탕쪽들. `ListRole::MasterPage`인 목록과 앞에서부터 짝이 맞는다.
    MasterPages(Vec<MasterPage>),
    /// 형광펜의 색. `ControlKind::Mark`인 한 쌍 가운데 시작하는 쪽에만 있다.
    Highlight(Color),
    /// 글자 스타일. `ControlKind::Mark`인 한 쌍이 두른다. 글자 모양은 이미 글에 있다.
    CharStyle(StyleId),
    /// 변경 추적. `ControlKind::Mark`인 한 쌍이 두른다.
    Tracked(TrackedChange),
    /// 제목 차례를 만들 때 이 문단을 넣거나(제목 차례 표시) 뺀다(차례 숨기기).
    TitleMark {
        listed: bool,
    },
    /// 필드의 뜻. `ControlKind::FieldBegin`에 있다.
    Field(Field),
    /// 한 지점에 붙은 책갈피의 이름
    Bookmark(String),
    /// 찾아보기에 실을 낱말과 그 아래 낱말
    IndexMark {
        first: String,
        second: String,
    },
    /// 숨은 설명. 글은 `Control::lists`에 있다.
    HiddenComment,
    Overlap(Overlap),
    Ruby(Ruby),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteKind {
    Footnote,
    Endnote,
}

/// 컨트롤 안의 문단 목록 하나
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct List {
    pub role: ListRole,
    pub paragraphs: Vec<Arc<Paragraph>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListRole {
    /// 표의 칸
    Cell,
    TextBox,
    HeaderFooter,
    /// 각주와 미주
    Note,
    /// 구역 정의에 딸린 바탕쪽. 양쪽·짝수 쪽·홀수 쪽이 이 차례로 있는 것만 있고, 마지막 쪽과 임의 쪽의 것이 그 뒤다.
    MasterPage,
    /// 메모 필드의 글
    Memo,
    Other,
    Caption,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlKind {
    SectionStart,
    Columns,
    Table,
    /// 그림·글상자·도형·OLE·차트
    Shape,
    Equation,
    HeaderFooter,
    Note,
    Number,
    PageNumber,
    Bookmark,
    FieldBegin,
    FieldEnd,
    Form,
    /// 형광펜, 제목 차례 표시, 변경 추적처럼 본문의 한 지점을 표시하는 것
    Mark,
    /// 글자 겹침
    Overlap,
    /// 덧말
    Ruby,
    /// 숨은 설명
    HiddenComment,
    Other,
}

impl ControlKind {
    /// 줄에서 자리를 차지하는 개체인가. 나머지는 폭이 없어 화면에 보이지 않는다.
    ///
    /// 성진: 각주 번호와 쪽 번호도 한글에서는 보이지만 아직 그리지 않는다. 그리게 되면(M5) 여기에 더한다.
    pub fn is_object(self) -> bool {
        use ControlKind::*;
        matches!(self, Table | Shape | Equation | Form | Overlap | Ruby | Other)
    }

    /// 저장 보고에서 이 종류의 `Control::setting`을 부르는 말
    pub fn setting_name(self) -> &'static str {
        use ControlKind::*;
        match self {
            FieldBegin | FieldEnd => "필드의 값",
            Bookmark => "책갈피나 찾아보기의 글",
            Mark => "표시의 뜻",
            Overlap => "겹친 글자",
            Ruby => "덧말",
            _ => "번호나 단의 설정",
        }
    }
}

/// 어느 원본의 것과도 겹치지 않는 짝의 이름표
pub fn new_pair_token() -> SourceToken {
    SourceTokens::new().issue()
}

impl Control {
    /// 내용이 이것뿐인 컨트롤. 원본이 없고 안에 글도 없다.
    pub fn of(kind: ControlKind, setting: Option<Setting>) -> Control {
        Control {
            kind,
            pair: None,
            source: None,
            lists: vec![],
            table: None,
            frame: None,
            object: None,
            setting,
        }
    }

    /// 구간을 두르는 새 컨트롤 한 쌍: 시작과 끝
    pub fn new_pair(setting: Setting) -> [Control; 2] {
        let is_field = matches!(setting, Setting::Field(_));
        let (begin, end) = match is_field {
            true => (ControlKind::FieldBegin, ControlKind::FieldEnd),
            false => (ControlKind::Mark, ControlKind::Mark),
        };
        let pair = Some(new_pair_token());
        [
            Control {
                pair,
                ..Control::of(begin, Some(setting))
            },
            Control {
                pair,
                ..Control::of(end, None)
            },
        ]
    }

    /// 짝을 이루는 둘 가운데 시작하는 쪽인가
    pub fn begins_pair(&self) -> bool {
        self.pair.is_some()
            && match self.kind {
                ControlKind::FieldBegin => true,
                ControlKind::FieldEnd => false,
                // 뜻을 모르는 표시의 시작에는 설정이 없다.
                _ => self.setting.is_some() || self.pair == self.source,
            }
    }

    /// 필드의 시작이면 그 뜻
    pub fn field(&self) -> Option<&Field> {
        match &self.setting {
            Some(Setting::Field(own)) => Some(own),
            _ => None,
        }
    }

    /// 글처럼 읽는 컨트롤이면 그 글: 겹친 글자와 덧말의 본말
    pub fn letters(&self) -> Option<&str> {
        match &self.setting {
            Some(Setting::Overlap(own)) => Some(&own.text),
            Some(Setting::Ruby(own)) => Some(&own.text),
            _ => None,
        }
    }

    /// `other`와 다른 설정들의 이름. 안의 글은 보지 않는다. 저장할 때 잃은 것을 말하는 데 쓴다.
    pub fn changed_settings(&self, other: &Control) -> Vec<&'static str> {
        let settings = [
            ("표의 틀", self.table != other.table),
            ("개체의 크기와 자리", self.frame != other.frame),
            (self.kind.setting_name(), self.setting != other.setting),
            ("개체의 내용", self.object != other.object),
        ];
        let changed = settings.into_iter().filter(|(_, differs)| *differs);
        changed.map(|(name, _)| name).collect()
    }
}

impl Paragraph {
    pub fn new(para_shape: ParaShapeId, style: StyleId, char_shape: CharShapeId) -> Self {
        Paragraph {
            text: vec![],
            inlines: vec![],
            shapes: vec![ShapeRun {
                start: 0,
                shape: char_shape,
            }],
            para_shape,
            style,
            breaks: Breaks::default(),
            merged: false,
            source: None,
        }
    }

    /// 이 문단의 첫 글자와 같은 모양으로 글을 쓸 빈 문단
    pub fn blank_like(&self) -> Self {
        Paragraph::new(self.para_shape, self.style, self.shape_at(0))
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn units(&self) -> &[u16] {
        &self.text
    }

    pub fn shapes(&self) -> &[ShapeRun] {
        &self.shapes
    }

    /// 컨트롤 안의 글만 빼고 모두 같은가
    pub fn same_outside(&self, other: &Paragraph) -> bool {
        self.style == other.style && self.same_lines_outside(other)
    }

    /// 줄을 나누는 데 쓰이는 것이 컨트롤 안의 글만 빼고 모두 같은가. 스타일의 이름표는 줄에 닿지 않는다. 모양은 번호로 따로 적혀 있다.
    pub fn same_lines_outside(&self, other: &Paragraph) -> bool {
        let same = |(a, b): (&Inline, &Inline)| match (a, b) {
            (Inline::Control(a), Inline::Control(b)) => {
                (a.kind, a.pair, a.source, a.lists.len()) == (b.kind, b.pair, b.source, b.lists.len())
                    && a.changed_settings(b).is_empty()
            }
            (a, b) => a == b,
        };
        self.text == other.text
            && self.shapes == other.shapes
            && (self.para_shape, self.breaks, self.merged, self.source)
                == (other.para_shape, other.breaks, other.merged, other.source)
            && self.inlines.len() == other.inlines.len()
            && self.inlines.iter().zip(&other.inlines).all(same)
    }

    /// 글자 자리 `at`에 놓인 컨트롤
    pub fn control_mut(&mut self, at: usize) -> Option<&mut Control> {
        if !self.text.get(at).is_some_and(|unit| has_inline(*unit)) {
            return None;
        }
        let index = self.inline_index(at);
        match self.inlines.get_mut(index)? {
            Inline::Control(control) => Some(Arc::make_mut(control)),
            Inline::Tab(_) => None,
        }
    }

    /// 안에 든 글과 묶음이 몇 겹인가. 없으면 0이다. `DEEPEST`를 넘으면 더 세지 않는다.
    pub fn nesting(&self) -> usize {
        fn group_depth(shape: &crate::object::Shape, room: usize) -> usize {
            if room == 0 {
                return 0;
            }
            match &shape.kind {
                crate::object::ShapeKind::Group(children) => children
                    .iter()
                    .map(|child| 1 + group_depth(child, room - 1))
                    .max()
                    .unwrap_or(1),
                _ => 0,
            }
        }
        fn count(paragraph: &Paragraph, room: usize) -> usize {
            if room == 0 {
                return 0;
            }
            let lists = paragraph
                .controls()
                .flat_map(|(_, control)| &control.lists)
                .flat_map(|list| &list.paragraphs)
                .map(|p| 1 + count(p, room - 1))
                .max()
                .unwrap_or(0);
            let groups = paragraph
                .controls()
                .filter_map(|(_, control)| match control.object.as_deref() {
                    Some(Object::Shape(shape)) => Some(group_depth(shape, room)),
                    _ => None,
                })
                .max()
                .unwrap_or(0);
            lists.max(groups)
        }
        count(self, DEEPEST + 1)
    }

    /// 컨트롤과 그것이 놓인 글자 자리
    pub fn controls(&self) -> impl Iterator<Item = (usize, &Arc<Control>)> {
        let places = (0..self.text.len()).filter(|at| has_inline(self.text[*at]));
        places.zip(&self.inlines).filter_map(|(at, inline)| match inline {
            Inline::Control(control) => Some((at, control)),
            Inline::Tab(_) => None,
        })
    }

    /// 바로 안쪽의 문단들과 그 길. `path`는 이 문단의 길이다.
    pub fn inside<'a>(
        &'a self,
        path: &ParagraphPath,
    ) -> impl Iterator<Item = (ParagraphPath, &'a Arc<Paragraph>)> + use<'a> {
        let path = path.clone();
        let places = (0..self.text.len()).filter(|at| has_inline(self.text[*at]));
        places.zip(&self.inlines).flat_map(move |(offset, inline)| {
            let lists: &[List] = match inline {
                Inline::Control(control) => &control.lists,
                Inline::Tab(_) => &[],
            };
            let owner = Position {
                path: path.clone(),
                offset,
            };
            lists.iter().enumerate().flat_map(move |(list, content)| {
                let owner = owner.clone();
                let own = content.paragraphs.iter().enumerate();
                own.map(move |(index, paragraph)| (ParagraphPath::inside(&owner, list, index), paragraph))
            })
        })
    }

    pub fn inlines(&self) -> &[Inline] {
        &self.inlines
    }

    /// 글자 사이의 자리인가. 보충 문자의 두 단위 사이는 자리가 아니다.
    pub fn is_boundary(&self, at: usize) -> bool {
        at <= self.len() && !(at > 0 && at < self.len() && is_high(self.text[at - 1]) && is_low(self.text[at]))
    }

    /// `at`에 있는 글자(문단 끝이면 끝 표시)의 모양
    pub fn shape_at(&self, at: usize) -> CharShapeId {
        let after = self.shapes.partition_point(|run| run.start <= at);
        self.shapes[after.saturating_sub(1)].shape
    }

    /// 글이 시작하는 자리. 문단 맨 앞의 구역 설정과 단 설정은 문서의 틀이지 글이 아니라서, 커서도 넣는 글도 그 앞에 오지 않는다. 설정 앞에 형광펜 같은 폭 없는 표시가 끼어 있기도 하다.
    pub fn text_start(&self) -> usize {
        let hidden = |inline: &&Inline| matches!(inline, Inline::Control(control) if !control.kind.is_object());
        let is_setting = |inline: &Inline| matches!(inline, Inline::Control(c) if matches!(c.kind, ControlKind::SectionStart | ControlKind::Columns));
        let leading = self.text.iter().take_while(|unit| has_inline(**unit)).count();
        let leading = self.inlines.iter().take(leading).take_while(hidden).count();
        self.inlines[..leading]
            .iter()
            .rposition(is_setting)
            .map_or(0, |last| last + 1)
    }

    /// 사람이 읽는 글. 컨트롤은 빠지고 탭과 줄 나눔은 남는다.
    pub fn plain_text(&self) -> String {
        let units = self.text.iter().copied().filter(|unit| *unit != OBJECT);
        char::decode_utf16(units)
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect()
    }

    /// 글을 끼워 넣는다. 모양을 주지 않으면 앞 글자를 따르고, 문단 처음이면 뒤 글자를 따른다.
    ///
    /// 문서에 담을 수 없는 제어 문자는 빼고 넣는다. 넣은 단위 수를 돌려준다.
    pub fn insert_text(&mut self, at: usize, text: &str, shape: Option<CharShapeId>) -> usize {
        let units: Vec<u16> = text.encode_utf16().filter(|unit| is_storable(*unit)).collect();
        let tabs = units
            .iter()
            .filter(|unit| **unit == TAB)
            .map(|_| Inline::Tab(Tab::default()))
            .collect();
        self.insert(at, units, tabs, shape)
    }

    pub fn insert_inline(&mut self, at: usize, inline: Inline, shape: Option<CharShapeId>) {
        let unit = if matches!(inline, Inline::Tab(_)) { TAB } else { OBJECT };
        self.insert(at, vec![unit], vec![inline], shape);
    }

    fn insert(&mut self, at: usize, units: Vec<u16>, inlines: Vec<Inline>, shape: Option<CharShapeId>) -> usize {
        let count = units.len();
        if count == 0 {
            return 0;
        }
        if at == self.len() {
            self.push(units, inlines, shape);
            return count;
        }
        let shape_after = self.shape_at(at);
        let inherited = if at == 0 { shape_after } else { self.shape_at(at - 1) };
        let shape = shape.unwrap_or(inherited);
        let inline_at = self.inline_index(at);
        self.inlines.splice(inline_at..inline_at, inlines);
        self.text.splice(at..at, units);
        self.shapes
            .iter_mut()
            .filter(|run| run.start > at)
            .for_each(|run| run.start += count);
        self.shapes.retain(|run| run.start != at);
        self.shapes.push(ShapeRun { start: at, shape });
        self.shapes.push(ShapeRun {
            start: at + count,
            shape: shape_after,
        });
        self.tidy_shapes();
        count
    }

    /// 끝에 붙인다. 파일을 읽을 때 조각마다 부르므로, 앞의 글이 길어도 걸리는 시간이 늘지 않아야 한다.
    fn push(&mut self, units: Vec<u16>, inlines: Vec<Inline>, shape: Option<CharShapeId>) {
        let end = self.len();
        let shape_after = self.shape_at(end);
        self.shapes.pop_if(|run| run.start == end);
        let shape = shape.or(self.shapes.last().map(|run| run.shape)).unwrap_or(shape_after);
        self.text.extend(units);
        self.inlines.extend(inlines);
        for (start, shape) in [(end, shape), (self.len(), shape_after)] {
            if self.shapes.last().is_none_or(|run| run.shape != shape) {
                self.shapes.push(ShapeRun { start, shape });
            }
        }
    }

    /// 범위의 글자와 컨트롤을 지운다.
    pub fn remove(&mut self, range: Range<usize>) {
        if range.is_empty() {
            return;
        }
        let shape_after = self.shape_at(range.end);
        let inlines = self.inline_index(range.start)..self.inline_index(range.end);
        self.inlines.drain(inlines);
        self.text.drain(range.clone());
        self.shapes
            .retain(|run| run.start < range.start || run.start > range.end);
        self.shapes
            .iter_mut()
            .filter(|run| run.start > range.end)
            .for_each(|run| run.start -= range.len());
        self.shapes.push(ShapeRun {
            start: range.start,
            shape: shape_after,
        });
        self.tidy_shapes();
    }

    pub fn set_shape(&mut self, range: Range<usize>, shape: CharShapeId) {
        if range.is_empty() {
            return;
        }
        let shape_after = self.shape_at(range.end);
        self.shapes
            .retain(|run| run.start < range.start || run.start > range.end);
        self.shapes.push(ShapeRun {
            start: range.start,
            shape,
        });
        self.shapes.push(ShapeRun {
            start: range.end,
            shape: shape_after,
        });
        self.tidy_shapes();
    }

    /// 범위 안에서 쓰는 글자 모양들과 그 자리
    pub fn shapes_in(&self, range: Range<usize>) -> impl Iterator<Item = (Range<usize>, CharShapeId)> + '_ {
        let ends = self.shapes.iter().skip(1).map(|run| run.start).chain([self.len()]);
        self.shapes.iter().zip(ends).filter_map(move |(run, end)| {
            let own = run.start.max(range.start)..end.min(range.end);
            (own.start < own.end).then_some((own, run.shape))
        })
    }

    /// 범위 안의 글자 모양을 저마다 바꾼다.
    pub fn map_shapes(&mut self, range: Range<usize>, map: impl Fn(CharShapeId) -> CharShapeId) {
        let runs: Vec<_> = self.shapes_in(range).collect();
        for (range, shape) in runs {
            self.set_shape(range, map(shape));
        }
    }

    /// 문단 끝 표시의 모양
    pub fn set_end_shape(&mut self, shape: CharShapeId) {
        let end = self.len();
        self.shapes.retain(|run| run.start < end);
        self.shapes.push(ShapeRun { start: end, shape });
        self.tidy_shapes();
    }

    /// `at` 뒤를 떼어 새 문단으로 돌려준다. 새 문단은 원본의 어느 조각에서도 온 것이 아니다.
    pub fn split_off(&mut self, at: usize) -> Paragraph {
        let mut tail = self.clone();
        tail.source = None;
        tail.breaks = Breaks::default();
        tail.merged = false;
        tail.remove(0..at);
        self.remove(at..self.len());
        // 나뉜 자리의 끝 표시는 새 글을 이어 쓸 모양, 곧 바로 앞 글자의 모양을 갖는다.
        if at > 0 {
            self.set_end_shape(self.shape_at(at - 1));
        }
        tail
    }

    /// `other`의 글을 `at`에 끼운다. 뒤의 글과 끝 표시의 모양은 그대로다. 이 문단이 비어 있었으면 끝 표시도 `other`를 따른다.
    pub fn insert_paragraph(&mut self, at: usize, other: &Paragraph) {
        if other.is_empty() {
            return;
        }
        if self.is_empty() {
            self.append(other);
            return;
        }
        let end = self.shape_at(self.len());
        let mut tail = self.clone();
        tail.remove(0..at);
        self.remove(at..self.len());
        self.append(other);
        self.append(&tail);
        self.set_end_shape(end);
    }

    /// `other`를 뒤에 잇는다. 문단 모양은 앞 문단의 것이 남는다.
    pub fn append(&mut self, other: &Paragraph) {
        let base = self.len();
        self.text.extend(&other.text);
        self.inlines.extend(other.inlines.iter().cloned());
        self.shapes.retain(|run| run.start < base);
        self.shapes.extend(other.shapes.iter().map(|run| ShapeRun {
            start: run.start + base,
            shape: run.shape,
        }));
        self.tidy_shapes();
    }

    /// `at` 앞에 있는 `inlines`의 수
    pub fn inline_index(&self, at: usize) -> usize {
        self.text[..at].iter().filter(|unit| has_inline(**unit)).count()
    }

    fn tidy_shapes(&mut self) {
        self.shapes.sort_by_key(|run| run.start);
        self.shapes.dedup_by(|next, previous| next.shape == previous.shape);
    }
}

pub fn has_inline(unit: u16) -> bool {
    unit == OBJECT || unit == TAB
}

/// 문서에 담을 수 없는 글자를 뺀 글
pub fn storable(text: &str) -> String {
    text.chars()
        .filter(|c| u16::try_from(*c as u32).is_err() || is_storable(*c as u16))
        .collect()
}

/// XML 1.0은 제어 문자와 U+FFFE, U+FFFF를 금지해서, 그런 글자가 든 hwpx는 열리지 않는다.
fn is_storable(unit: u16) -> bool {
    !matches!(unit, OBJECT | 0xFFFE | 0xFFFF) && (unit >= 0x20 || unit == TAB || unit == LINE_BREAK)
}

fn is_high(unit: u16) -> bool {
    (0xD800..0xDC00).contains(&unit)
}

fn is_low(unit: u16) -> bool {
    (0xDC00..0xE000).contains(&unit)
}
