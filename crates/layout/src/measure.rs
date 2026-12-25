use crate::{
    labels::{Labels, Number},
    line_break::indent_of,
    overlap::composed,
    table::Grid,
};
use doocom_fonts::{Advance, Drawing, FaceId, FontKind, Fonts, Request, Widths};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    frame::{CaptionSide, Extent, Frame},
    paragraph::{Control, ControlKind, Inline, OBJECT, Paragraph, TAB},
    shown::{Shown, shown},
    style::{self, CharShape, CharShapeId, FontFace, Heading, ParaHead, Script, Styles, TextOffset},
};
use std::{collections::HashMap, sync::Arc};

/// 글자처럼 취급한 개체가 놓인 자리
pub const OBJECT_CHARACTER: char = '\u{fffc}';

/// 글자처럼 취급한 개체가 줄에서 차지하는 너비
fn outer_width(control: &Control, frame: &Frame) -> HwpUnit {
    // 성진: 너비를 단에 대한 비율로 적은, 글자처럼 취급한 도형은 폭을 0으로 본다. 개발용 문서에 하나뿐이다. 늘어나면 단의 너비를 받아 셈한다.
    let own = match (&control.table, frame.width) {
        // 표에 적힌 너비는 낡은 것도 있어 칸에서 구한다.
        (Some(table), _) => Grid::columns(table).last().copied().unwrap_or_default(),
        (None, Extent::Length(length)) => length,
        (None, Extent::Share { .. }) => HwpUnit::ZERO,
    };
    let beside = frame
        .caption
        .filter(|own| matches!(own.side, CaptionSide::Left | CaptionSide::Right));
    own + frame.margin.left + frame.margin.right + beside.map_or(HwpUnit::ZERO, |own| own.width + own.gap)
}

/// 글자마다의 폭을 재고 기억한다.
pub struct Measure {
    pub fonts: Fonts,
    /// 언어 칸, 그 칸의 글꼴 번호, 굵기마다 고른 글꼴. 문서가 바뀌면 번호의 뜻도 바뀌므로 한 문단을 재는 동안만 쓴다.
    faces: HashMap<(Script, u16, bool), FaceId>,
    widths: HashMap<(FaceId, char), Advance>,
    /// 저장된 줄로 알아낸, 글꼴마다 재는 방법. 없으면 규칙대로 고른다.
    readings: Arc<HashMap<FontFace, Widths>>,
    /// 문단마다의 번호. 번호의 폭도 줄을 나누는 데 든다.
    pub labels: Labels,
    /// 인쇄할 쪽을 만든다. 누름틀의 안내문이 빠진다.
    pub printing: bool,
}

/// 문단 머리에 놓는 글머리표나 번호
pub struct Head {
    pub text: String,
    pub look: ParaHead,
    /// 그릴 때의 글자 모양
    pub shape: CharShapeId,
    /// 첫 줄이 좁아지는 폭
    pub room: HwpUnit,
}

/// 규칙 "각주 번호의 크기": 본문에서 각주와 미주를 가리키는 번호는 글자 크기의 0.75배이고, 글자 상자의 위 끝을 본문과 맞춘다. 위 첨자(0.64배)와 다르다.
pub const REFERENCE_SCALE: f64 = 0.75;

/// 글 속의 번호를 쓰는 모양
pub fn number_shape(number: &Number, shape: &CharShape) -> CharShape {
    let mut own = shape.clone();
    if number.reference {
        own.size = HwpUnit((f64::from(shape.size.0) * REFERENCE_SCALE) as i32);
    }
    own
}

/// 글자 자리 하나. 보충 문자의 둘째 단위와 글자가 아닌 것은 `character`가 없고 폭이 0이다.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cell {
    pub character: Option<char>,
    /// 글자처럼 든 수식
    pub equation: bool,
    /// 자간을 뺀 폭
    pub width: i32,
    /// 이 글자 뒤의 자간
    pub spacing: i32,
    /// 글꼴의 폭을 모르고 짐작했다.
    pub guessed: bool,
}

impl Cell {
    pub fn advance(&self) -> i32 {
        self.width.saturating_add(self.spacing)
    }
}

impl Measure {
    pub fn new(fonts: Fonts) -> Self {
        Measure {
            fonts,
            faces: HashMap::new(),
            widths: HashMap::new(),
            readings: Arc::default(),
            labels: Labels::default(),
            printing: false,
        }
    }

    pub fn cells(&mut self, paragraph: &Paragraph, styles: &Styles) -> Vec<Cell> {
        self.faces.clear();
        let label = self.labels.of(paragraph).cloned();
        let mut out = Vec::with_capacity(paragraph.len());
        let mut inlines = paragraph.inlines().iter();
        let runs = paragraph.shapes();
        for (index, run) in runs.iter().enumerate() {
            let end = runs.get(index + 1).map_or(paragraph.len(), |next| next.start);
            let shape = styles.char_shape(run.shape);
            for decoded in char::decode_utf16(paragraph.units()[run.start..end].iter().copied()) {
                let c = decoded.unwrap_or(char::REPLACEMENT_CHARACTER);
                let unit = c as u32;
                let inline = if unit == u32::from(OBJECT) || unit == u32::from(TAB) {
                    inlines.next()
                } else {
                    None
                };
                let cell = match inline {
                    Some(Inline::Tab(tab)) => Cell {
                        character: Some('\t'),
                        width: tab.width.0,
                        ..Cell::default()
                    },
                    Some(Inline::Control(control)) => match control.frame.as_deref().filter(|own| own.as_character) {
                        Some(own) => Cell {
                            character: Some(OBJECT_CHARACTER),
                            equation: control.kind == ControlKind::Equation,
                            width: outer_width(control, own).0,
                            ..Cell::default()
                        },
                        None => match label.as_ref().and_then(|label| label.at(out.len())) {
                            Some(number) => self.number(number, shape, styles),
                            None => self.composed(control, shape, styles),
                        },
                    },
                    None => self.character(c, shape, styles),
                };
                out.push(cell);
                if c.len_utf16() == 2 {
                    out.push(Cell::default());
                }
            }
        }
        // 보이지 않는 글은 자리도 없다.
        for (cell, own) in out.iter_mut().zip(shown(paragraph, self.printing)) {
            if own == Shown::Hidden {
                *cell = Cell::default();
            }
        }
        out
    }

    /// 겹친 글자와 덧말은 글자 하나처럼 놓인다. 다른 컨트롤에는 폭이 없다.
    fn composed(&mut self, control: &Control, shape: Option<&CharShape>, styles: &Styles) -> Cell {
        let own = shape.and_then(|shape| composed(self, control, shape, styles));
        own.map_or(Cell::default(), |own| Cell {
            character: Some(OBJECT_CHARACTER),
            width: own.width,
            ..Cell::default()
        })
    }

    /// 첫 줄과 나머지 줄에서 글이 시작하기 전에 비는 폭. `width`는 문단 여백을 뺀 줄의 너비다.
    pub fn indents(&mut self, paragraph: &Paragraph, styles: &Styles, width: HwpUnit) -> [HwpUnit; 2] {
        let shape = styles.para_shape(paragraph.para_shape);
        let head = self.head(paragraph, styles);
        // 자동 내어쓰기면 뒤의 줄도 글머리표나 번호만큼 들어간다.
        let hangs = head.as_ref().is_some_and(|head| head.look.auto_indent);
        let head = head.map_or(HwpUnit::ZERO, |head| head.room);
        [
            indent_of(shape, styles, width, true) + head,
            indent_of(shape, styles, width, false) + if hangs { head } else { HwpUnit::ZERO },
        ]
    }

    /// 문단 머리의 글머리표나 번호
    ///
    /// 규칙 "글머리표의 폭": 글머리표나 번호의 폭(글머리표는 장평과 자간 없이)에 본문과의 거리와 너비 보정을 더한 만큼 줄이 좁아진다.
    pub fn head(&mut self, paragraph: &Paragraph, styles: &Styles) -> Option<Head> {
        let numbered = self.labels.of(paragraph).and_then(|label| label.head.clone());
        let bullet = match styles.para_shape(paragraph.para_shape)?.heading {
            Heading::Bullet { bullet, .. } => styles.bullets.get(bullet.0).filter(|own| own.character != '\0'),
            _ => None,
        };
        let is_bullet = bullet.is_some();
        let (text, look) = numbered.or_else(|| bullet.map(|own| (own.character.to_string(), own.head)))?;
        let shape_id = look.char_shape.unwrap_or(paragraph.shape_at(0));
        // 폭은 문단의 첫 글자 모양으로 잰 것이 저장된 줄과 맞는다.
        let shape = styles.char_shape(if is_bullet { paragraph.shape_at(0) } else { shape_id })?;
        let own = match bullet {
            Some(bullet) => {
                // 기호 칸의 글머리표는 글꼴과 상관없이 전각이다.
                let em = match script_of(bullet.character) {
                    Script::Hangul | Script::Latin => {
                        let face = self.face(bullet.character, shape, styles);
                        self.fonts.advance(face, bullet.character).em
                    }
                    _ => 1.0,
                };
                nearest(em * down(f64::from(shape.size.0) / GRID)) * GRID
            }
            None => {
                let cells = text.chars().map(|c| self.character(c, Some(shape), styles).advance());
                f64::from(cells.sum::<i32>())
            }
        };
        let offset = match look.text_offset {
            TextOffset::Percent(percent) => f64::from(shape.size.0) * f64::from(percent) / 100.0,
            TextOffset::Length(length) => f64::from(length.0) / 2.0,
        };
        Some(Head {
            room: HwpUnit((own + offset) as i32) + look.width_adjust,
            text,
            look,
            shape: shape_id,
        })
    }

    /// 글 속의 번호 하나. 글자 자리는 하나지만 폭은 번호의 글 전체다.
    pub fn number(&mut self, number: &Number, shape: Option<&CharShape>, styles: &Styles) -> Cell {
        let own = shape.map(|shape| number_shape(number, shape));
        let cells = number.text.chars().map(|c| self.character(c, own.as_ref(), styles));
        let mut out = Cell::default();
        for cell in cells {
            out.width = out.width.saturating_add(cell.advance());
            out.guessed |= cell.guessed;
            out.character = out.character.or(cell.character);
        }
        out
    }

    /// 규칙 "글자 폭의 격자": 한 단위는 1/1800인치(4 HWPUNIT)이고 글자마다 그 정수배로 맞춘다. 장평이 100%면 반올림하고 아니면 내린다. 자간은 글자 크기가 아니라 그 글자의 폭에 대한 비율이다.
    pub fn character(&mut self, c: char, shape: Option<&CharShape>, styles: &Styles) -> Cell {
        let blank = Cell {
            character: Some(c),
            ..Cell::default()
        };
        // 하이픈 자리 표시는 폭이 없고 그 뒤에서 나뉜다. U+F081C는 한글이 표 뒤에 채워 넣는 폭 없는 글자다. 98개가 이어지고도 한 줄에 저장돼 있다(`복학원서`).
        let Some(shape) = shape.filter(|_| !matches!(c, '\n' | '\u{ad}' | '\u{f081c}')) else {
            return blank;
        };
        let script = script_of(c);
        let ratio = f64::from(shape.ratio[script]) / 100.0;
        let mut size = f64::from(shape.size.0) * f64::from(shape.relative_size[script]) / 100.0 / GRID;
        if shape.script_position.is_some() {
            size *= SCRIPT_SCALE;
        }
        let size = down(size);
        let own = self.em(c, shape, styles);
        let em = own.em;
        let mut units = match (ratio == 1.0, c == ' ') {
            (true, false) => nearest(em * size),
            (true, true) => down(em * size),
            (false, false) => down(em * size * ratio),
            (false, true) => nearest(down(em * size) * ratio),
        };
        if shape.bold && own.widens_when_bold {
            units += nearest(BOLD_WIDENS * size * ratio);
        }
        let spacing = nearest(units * f64::from(shape.spacing[script]) / 100.0);
        Cell {
            width: (units * GRID) as i32,
            spacing: (spacing * GRID) as i32,
            guessed: !own.known,
            ..blank
        }
    }

    /// 규칙 "빈칸의 폭": 빈칸과 묶음 빈칸은 글꼴과 상관없이 글자 크기의 절반, 고정폭 빈칸은 4분의 1이다. "글꼴에 어울리는 빈칸"을 켠 빈칸만 글꼴의 폭을 쓴다.
    fn em(&mut self, c: char, shape: &CharShape, styles: &Styles) -> Advance {
        let fixed = |em| Advance {
            em,
            known: true,
            widens_when_bold: false,
        };
        match c {
            '\u{a0}' => return fixed(0.5),
            '\u{2007}' => return fixed(0.25),
            ' ' if !shape.font_space => return fixed(0.5),
            _ => {}
        }
        let face = self.face(c, shape, styles);
        let own = self.widths.entry((face, c));
        let own = *own.or_insert_with(|| self.fonts.advance(face, c));
        // 한글의 글꼴(HFT)은 빈칸의 폭이 따로 없다.
        if c == ' ' && !own.known { fixed(0.5) } else { own }
    }
}

/// 폭을 맞추는 격자(HWPUNIT). 1/1800인치다.
const GRID: f64 = 4.0;
/// 위·아래 첨자의 크기. 한글 PDF에 그려진 크기와 저장된 줄이 모두 이 값이다.
const SCRIPT_SCALE: f64 = 0.64;
/// 굵은 HFT 글자가 넓어지는 만큼(em에 대한 비율)
const BOLD_WIDENS: f64 = 0.05;

/// 이진 소수로 나타내지 못하는 값(0.58 × 250 같은 것)이 격자 바로 아래로 떨어지지 않게 한다.
const NUDGE: f64 = 1e-6;

fn down(value: f64) -> f64 {
    (value + NUDGE).floor()
}

/// 정확히 절반이면 0에서 먼 쪽이다.
fn nearest(value: f64) -> f64 {
    (value.abs() + 0.5 + NUDGE).floor().copysign(value)
}

impl Measure {
    /// 같은 글꼴과 같은 방법으로 재는 새 자
    pub fn sharing(&self) -> Measure {
        Measure {
            readings: self.readings.clone(),
            labels: self.labels.clone(),
            printing: self.printing,
            ..Measure::new(self.fonts.clone())
        }
    }

    /// 이 글꼴을 재는 서로 다른 방법. 규칙대로 고른 것이 맨 앞이다.
    pub fn readings(&self, face: &FontFace) -> Vec<Widths> {
        self.fonts.readings(request(face))
    }

    pub fn read_as(&mut self, face: &FontFace, widths: Widths) {
        Arc::make_mut(&mut self.readings).insert(face.clone(), widths);
    }

    /// 문단의 글자들에 지정된 글꼴
    pub fn faces_in<'a>(paragraph: &Paragraph, styles: &'a Styles) -> Vec<&'a FontFace> {
        let mut out: Vec<&FontFace> = vec![];
        let runs = paragraph.shapes();
        for (index, run) in runs.iter().enumerate() {
            let Some(shape) = styles.char_shape(run.shape) else {
                continue;
            };
            let end = runs.get(index + 1).map_or(paragraph.len(), |next| next.start);
            let text = char::decode_utf16(paragraph.units()[run.start..end].iter().copied()).filter_map(Result::ok);
            let mut last = None;
            // 빈칸의 폭은 글꼴과 상관없다.
            for script in text.filter(|c| *c > ' ').map(script_of) {
                if last.replace(script) == Some(script) {
                    continue;
                }
                let face = styles.fonts[script].get(usize::from(shape.font[script]));
                out.extend(face.filter(|face| !out.contains(face)));
            }
        }
        out
    }

    /// 문서가 이 글자에 지정한 글꼴
    fn face(&mut self, c: char, shape: &CharShape, styles: &Styles) -> FaceId {
        let script = script_of(c);
        let font = shape.font[script];
        let key = (script, font, shape.bold);
        let choose = || {
            let own = styles.fonts[script].get(usize::from(font));
            let widths = own.and_then(|face| self.readings.get(face)).copied();
            let request = own.map(request).unwrap_or_default();
            self.fonts.face(Request {
                bold: shape.bold,
                widths: widths.unwrap_or_default(),
                ..request
            })
        };
        *self.faces.entry(key).or_insert_with(choose)
    }

    /// 글자를 그릴 글꼴과 글리프, 그리고 차지하는 폭(em에 대한 비율)
    pub fn drawing(&mut self, c: char, shape: &CharShape, styles: &Styles) -> (Option<Drawing>, f64) {
        let face = self.face(c, shape, styles);
        (self.fonts.drawing(face, c), self.fonts.advance(face, c).em)
    }
}

fn request(face: &FontFace) -> Request<'_> {
    let substitute = face.substitute.as_ref();
    Request {
        name: &face.name,
        kind: kind(face.kind),
        substitute: substitute.map(|(name, own)| (&name[..], kind(*own))),
        ..Request::default()
    }
}

fn kind(own: style::FontKind) -> FontKind {
    match own {
        style::FontKind::Unknown => FontKind::Unknown,
        style::FontKind::TrueType => FontKind::TrueType,
        style::FontKind::Hancom => FontKind::Hancom,
    }
}

/// 글자가 어느 언어 칸의 모양을 쓰는가
///
/// 규칙 "언어 칸": 아스키 문장부호와 숫자는 한글 사이에 있어도 영문 칸이다. 라틴 1 보충의 기호(`·` `°` `±`)와 굽은 따옴표도 영문 칸이고, 그리스·키릴 글자는 기호 칸이다. 일어·외국어·사용자 칸의 경계는 그 칸만 글꼴이 다른 문서가 없어 확인하지 못했다.
pub fn script_of(c: char) -> Script {
    match c as u32 {
        0x20..=0x24F | 0x2018..=0x201F => Script::Latin,
        0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97F | 0xAC00..=0xD7FF => Script::Hangul,
        0x2E80..=0x2FDF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF => Script::Hanja,
        0x3040..=0x30FF | 0x31F0..=0x31FF => Script::Japanese,
        0xE000..=0xF8FF => Script::User,
        0x2B0..=0x52F | 0x2000..=0x2BFF | 0x3000..=0x303F | 0x3200..=0x33FF | 0xFE00..=0xFFFF => Script::Symbol,
        _ => Script::Other,
    }
}
