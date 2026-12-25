//! 옛 차트(`Contents` 스트림)를 안쪽 모델로 읽는다. 근거는 한글문서파일형식_차트_revision1.2다.
//!
//! 스트림은 객체를 차례로 이어 쓴 보관 형식이다. 객체는 번호와 종류 번호로 시작하고, 처음 나온 종류에만 이름과 판이 붙는다. 객체 안에서 다른 객체를 가리킬 때는 이미 나온 번호면 번호만, 처음이면 내용까지 그 자리에 적는다. 명세는 속성의 이름만 싣고 순서를 싣지 않으므로, 여기서 쓰는 자리는 실제 스트림 177개를 끝까지 남김없이 읽어 확인한 것이다.

use crate::ChartError;
use crate::ink::{self, Flow, Ink};
use crate::model::*;
use crate::scale::Fixed;
use doocom_geom::color::Color;
use std::collections::HashMap;
use std::rc::Rc;

/// 옛 차트의 길이는 1/20pt이다.
const TWIP: f64 = 5.0;
const HEADER: usize = 40;
const MAX_BYTES: usize = 16 << 20;
const MAX_DEPTH: usize = 40;
const MAX_CLASSES: usize = 128;
const MAX_CELLS: usize = 50_000;
/// 격자의 여러 칸이나 계열이 긴 글 하나를 함께 가리킬 수 있으므로 옮겨 적는 길이를 막는다.
const MAX_NAME: usize = 256;
const DEFAULT_FONT: &str = "함초롬돋움";

pub fn looks_like(data: &[u8]) -> bool {
    data.get(HEADER + 6..HEADER + 14) == Some(b"VtChart\0")
}

pub fn read(data: &[u8]) -> Result<Chart, ChartError> {
    if data.len() > MAX_BYTES {
        return Err(ChartError::TooLarge("옛 차트의 크기"));
    }
    let mut archive = Archive {
        data,
        at: HEADER,
        classes: HashMap::new(),
        objects: HashMap::new(),
        depth: 0,
    };
    let root = archive.root()?;
    build(root)
}

/// 내용이 필요한 객체만 값을 남긴다.
enum Object {
    Nothing,
    Array(Vec<Rc<Object>>),
    Grid(Grid),
    Text(Rc<str>),
    Number(f64),
    Backdrop(Backdrop),
    Fill(Option<Ink>),
    Font(Font),
    Block(Block),
    Section(BoxRecord),
    /// 제목과 각주
    Caption(Option<Block>, BoxRecord),
    Legend(Option<Font>, BoxRecord),
    Axis(Box<AxisRecord>),
    Plot(Box<PlotRecord>),
    Series(Box<SeriesRecord>),
    Point(Option<Block>, u16),
    /// 이름표의 자리
    PointPlace(u16),
}

struct Grid {
    rows: usize,
    columns: usize,
    label_rows: usize,
    label_columns: usize,
    cells: Vec<Rc<Object>>,
}

#[derive(Clone)]
struct Backdrop {
    framed: bool,
    frame: Color,
    /// 없으면 바탕이 비친다.
    fill: Option<Ink>,
}

#[derive(Clone)]
struct Font {
    /// 글꼴과 글은 한 객체를 수만 곳에서 가리킬 수 있어, 읽는 동안에는 옮겨 적지 않고 함께 가리킨다.
    name: Rc<str>,
    size: f64,
    style: u16,
    color: Color,
}

#[derive(Clone)]
struct Block {
    text: Rc<str>,
    font: Option<Font>,
    /// 글 한 줄을 쟀던 높이
    height: f64,
}

#[derive(Clone)]
struct BoxRecord {
    margin: f64,
    inset: f64,
    visible: bool,
    rect: [f64; 4],
    location: u16,
    backdrop: Option<Backdrop>,
}

#[derive(Clone, Copy)]
struct Pen {
    visible: bool,
    color: Color,
    width: f64,
}

struct AxisRecord {
    hidden: bool,
    titled: bool,
    line: Pen,
    grid: Pen,
    tick: f64,
    title: Option<Block>,
    label: Option<Block>,
    /// 최솟값, 최댓값, 칸 수, 눈금 사이의 항목 수
    scale: Option<(f64, f64, u16, u16)>,
    kind: i16,
    ticks: i16,
}

struct PlotRecord {
    gap: f64,
    axes: Vec<Rc<Object>>,
    clockwise: bool,
    start: f64,
    section: BoxRecord,
}

struct SeriesRecord {
    pen: Pen,
    brush: Option<Ink>,
    points: Option<Rc<Object>>,
    name: Option<Block>,
    second: bool,
    order: u16,
    stack: u16,
    /// 차트의 종류마다 이 계열을 그리는 방식
    painters: Vec<i16>,
}

struct Root {
    grid: Rc<Object>,
    extent: [f64; 4],
    backdrop: Rc<Object>,
    footnote: Rc<Object>,
    legend: Rc<Object>,
    plot: Rc<Object>,
    series: Rc<Object>,
    title: Rc<Object>,
    kind: i16,
}

struct Archive<'a> {
    data: &'a [u8],
    at: usize,
    classes: HashMap<i32, Rc<str>>,
    objects: HashMap<i32, Rc<Object>>,
    depth: usize,
}

type Read<T> = Result<T, ChartError>;

fn broken(reason: impl Into<String>) -> ChartError {
    ChartError::Malformed(reason.into())
}

fn color(bytes: &[u8]) -> Color {
    Color {
        red: bytes[0],
        green: bytes[1],
        blue: bytes[2],
    }
}

fn word(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

/// 붓의 방식은 0 없음, 1 단색, 2 점무늬, 3 빗금이다(명세의 표 67). 무늬는 바탕 색 위에 무늬 색으로 놓는다.
fn brush(raw: &[u8]) -> Option<Ink> {
    // 표 68과 69의 그림을 닮은 이름난 무늬
    const PATTERNS: [&str; 18] = [
        "pct75", "pct50", "pct25", "pct12", "pct6", "dkHorz", "dkVert", "dkDnDiag", "dkUpDiag", "smCheck", "trellis",
        "ltHorz", "ltVert", "ltDnDiag", "ltUpDiag", "smGrid", "pct37", "pct62",
    ];
    const HATCHES: [&str; 6] = ["horz", "vert", "dnDiag", "upDiag", "cross", "diagCross"];
    let (style, index) = (word(raw, 2), usize::from(word(raw, 16)));
    let (back, front) = (opaque(color(&raw[6..10])), opaque(color(&raw[12..16])));
    let name = match style {
        0 => return None,
        2 => PATTERNS.get(index),
        3 => HATCHES.get(index),
        _ => None,
    };
    let rows = name.and_then(|name| ink::preset(name));
    Some(rows.map_or(Ink::Solid(back), |rows| Ink::pattern(rows, front, back)))
}

/// 방식은 0 위에서 아래, 1 왼쪽에서 오른쪽, 2 가운데에서 네모로, 3 가운데에서 타원으로다(명세의 표 80).
fn gradient(from: Color, to: Color, style: u16) -> Ink {
    let focus = (0.5, 0.5);
    Ink::Gradient {
        flow: match style {
            1 => Flow::Line {
                angle: 0.0,
                scaled: false,
            },
            2 => Flow::Square { focus },
            3 => Flow::Circle { focus },
            _ => Flow::Line {
                angle: 90.0,
                scaled: false,
            },
        },
        stops: vec![(0.0, opaque(from)), (1.0, opaque(to))],
    }
}

fn single(bytes: &[u8], at: usize) -> f64 {
    let value = f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    if value.is_finite() { f64::from(value) } else { 0.0 }
}

impl Archive<'_> {
    fn take(&mut self, length: usize) -> Read<&[u8]> {
        let bytes = self
            .at
            .checked_add(length)
            .and_then(|end| self.data.get(self.at..end))
            .ok_or_else(|| broken(format!("{}바이트째에서 데이터가 끊겼다", self.at)))?;
        self.at += length;
        Ok(bytes)
    }

    fn u16(&mut self) -> Read<u16> {
        Ok(word(self.take(2)?, 0))
    }

    fn i32(&mut self) -> Read<i32> {
        let bytes = self.take(4)?;
        Ok(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn f64(&mut self) -> Read<f64> {
        let mut raw = [0; 8];
        raw.copy_from_slice(self.take(8)?);
        Ok(f64::from_le_bytes(raw))
    }

    fn rect(&mut self) -> Read<[f64; 4]> {
        let bytes = self.take(16)?;
        Ok([0, 4, 8, 12].map(|at| single(bytes, at) * TWIP))
    }

    fn pen(&mut self) -> Read<Pen> {
        let bytes = self.take(22)?;
        Ok(Pen {
            visible: word(bytes, 2) != 0,
            color: color(&bytes[10..14]),
            width: (single(bytes, 14) * TWIP).clamp(0.0, 10_000.0),
        })
    }

    fn class(&mut self) -> Read<Rc<str>> {
        let id = self.i32()?;
        if let Some(name) = self.classes.get(&id) {
            return Ok(Rc::clone(name));
        }
        if self.classes.len() >= MAX_CLASSES {
            return Err(ChartError::TooLarge("옛 차트의 객체 종류"));
        }
        let length = usize::from(self.u16()?);
        let at = self.at;
        let name = self.take(length)?;
        let name: Rc<str> = std::str::from_utf8(name.strip_suffix(b"\0").unwrap_or(name))
            .ok()
            .filter(|name| name.starts_with("Vt"))
            .ok_or_else(|| broken(format!("{at}바이트째에 객체의 이름이 없다")))?
            .into();
        self.u16()?;
        self.classes.insert(id, Rc::clone(&name));
        Ok(name)
    }

    fn object(&mut self) -> Read<Rc<Object>> {
        let id = self.i32()?;
        if id == -1 {
            return Ok(Rc::new(Object::Nothing));
        }
        if let Some(object) = self.objects.get(&id) {
            return Ok(Rc::clone(object));
        }
        let name = self.class()?;
        let object = Rc::new(self.body(&name)?);
        self.objects.insert(id, Rc::clone(&object));
        Ok(object)
    }

    /// 객체의 바탕 종류. 파생된 객체는 자기 내용과 바탕의 내용을 이어 쓴다.
    fn base(&mut self) -> Read<Object> {
        let name = self.class()?;
        self.body(&name)
    }

    fn body(&mut self, name: &str) -> Read<Object> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(ChartError::TooLarge("옛 차트의 깊이"));
        }
        let object = self.fields(name);
        self.depth -= 1;
        object
    }

    fn section(&mut self) -> Read<BoxRecord> {
        match self.base()? {
            Object::Section(section) => Ok(section),
            _ => Err(broken("상자가 있을 자리에 다른 객체가 있다")),
        }
    }

    fn block(object: &Object) -> Option<Block> {
        match object {
            Object::Block(block) => Some(block.clone()),
            _ => None,
        }
    }

    fn fields(&mut self, name: &str) -> Read<Object> {
        Ok(match name {
            "VtObject" => Object::Nothing,
            "VtValue" | "VtList" => {
                self.base()?;
                Object::Nothing
            }
            "VtCollection" => {
                self.u16()?;
                self.base()?;
                Object::Nothing
            }
            "VtArray" => {
                let count = usize::from(self.u16()?);
                self.base()?;
                Object::Array((0..count).map(|_| self.object()).collect::<Read<_>>()?)
            }
            "VtMatrix" => {
                self.base()?;
                let (rows, columns) = (usize::from(self.u16()?), usize::from(self.u16()?));
                let count = rows * columns;
                if count > MAX_CELLS {
                    return Err(ChartError::TooLarge("값의 수"));
                }
                let mut cells = Vec::new();
                for _ in 0..count {
                    cells.push(self.object()?);
                }
                Object::Grid(Grid {
                    rows,
                    columns,
                    label_rows: 1,
                    label_columns: 1,
                    cells,
                })
            }
            "VtDataGrid" => {
                let Object::Grid(mut grid) = self.base()? else {
                    return Err(broken("데이터 격자의 바탕이 행렬이 아니다"));
                };
                grid.label_rows = usize::from(self.u16()?);
                grid.label_columns = usize::from(self.u16()?);
                self.take(4)?;
                Object::Grid(grid)
            }
            "VtString" => {
                let length = usize::from(self.u16()?);
                let text = if length > 0 {
                    let bytes = self.take(length + 1)?;
                    decode(&bytes[..length])
                } else {
                    String::new()
                };
                self.base()?;
                Object::Text(text.into())
            }
            "VtDouble" => {
                let value = self.f64()?;
                self.u16()?;
                self.base()?;
                Object::Number(value)
            }
            "VtBackdrop" => {
                let raw = self.take(50)?;
                let (framed, frame) = (word(raw, 48) != 0, color(&raw[34..38]));
                let fill = self.object()?;
                self.base()?;
                let fill = match &*fill {
                    Object::Fill(ink) => ink.clone(),
                    _ => None,
                };
                Object::Backdrop(Backdrop { framed, frame, fill })
            }
            "VtFill" => {
                // 붓 18바이트와 그러데이션 16바이트(처음 색, 끝 색, 방식)
                let raw = self.take(34)?;
                let brush = brush(&raw[..18]);
                let gradient = gradient(color(&raw[22..26]), color(&raw[28..32]), word(raw, 32));
                self.object()?;
                let kind = self.u16()?;
                self.base()?;
                Object::Fill(match kind {
                    1 => brush,
                    2 => Some(gradient),
                    _ => None,
                })
            }
            "VtPicture" => {
                self.take(4)?;
                self.object()?;
                self.base()?;
                Object::Nothing
            }
            "VtFont" => {
                let name = self.object()?;
                let raw = self.take(14)?;
                let font = Font {
                    name: match &*name {
                        Object::Text(name) if !name.trim().is_empty() => name.clone(),
                        _ => DEFAULT_FONT.into(),
                    },
                    size: (single(raw, 0) * 100.0).clamp(100.0, 40_000.0),
                    style: word(raw, 4),
                    color: color(&raw[10..14]),
                };
                self.base()?;
                Object::Font(font)
            }
            "VtTextBlock" => {
                self.take(12)?;
                self.object()?;
                let font = self.object()?;
                self.take(24)?;
                let text = self.object()?;
                self.i32()?;
                let height = f64::from(self.i32()?) * TWIP;
                self.take(18)?;
                self.base()?;
                Object::Block(Block {
                    text: match &*text {
                        Object::Text(text) => text.clone(),
                        _ => "".into(),
                    },
                    font: match &*font {
                        Object::Font(font) => Some(font.clone()),
                        _ => None,
                    },
                    height: height.clamp(0.0, 100_000.0),
                })
            }
            "VtSeriesLabel" | "VtChartTitle" | "VtChartFootnote" => self.base()?,
            "VtChartText" => {
                let text = self.object()?;
                Object::Caption(Self::block(&text), self.section()?)
            }
            "VtChartSection" => {
                let raw = self.take(8)?;
                let (margin, inset, visible) = (word(raw, 0), word(raw, 2), word(raw, 6) != 0);
                let rect = self.rect()?;
                let location = self.u16()?;
                let backdrop = self.object()?;
                self.base()?;
                Object::Section(BoxRecord {
                    margin: f64::from(margin) * TWIP,
                    inset: f64::from(inset) * TWIP,
                    visible,
                    rect,
                    location,
                    backdrop: match &*backdrop {
                        Object::Backdrop(backdrop) => Some(backdrop.clone()),
                        _ => None,
                    },
                })
            }
            "VtChartLegend" => {
                let font = self.object()?;
                self.take(10)?;
                let font = match &*font {
                    Object::Font(font) => Some(font.clone()),
                    _ => None,
                };
                Object::Legend(font, self.section()?)
            }
            "VtLight3" => {
                self.object()?;
                self.take(10)?;
                self.base()?;
                Object::Nothing
            }
            "VtInfLight3" => {
                self.take(16)?;
                self.base()?;
                Object::Nothing
            }
            "VtSeriesPoint" => {
                let label = self.object()?;
                self.take(12)?;
                self.object()?;
                let place = self.object()?;
                self.base()?;
                let place = match &*place {
                    Object::PointPlace(place) => *place,
                    _ => 0,
                };
                Object::Point(Self::block(&label), place)
            }
            "VtSeriesPointLabel" => {
                self.take(12)?;
                self.object()?;
                self.object()?;
                self.take(10)?;
                self.object()?;
                self.object()?;
                let place = self.u16()?;
                self.u16()?;
                self.base()?;
                Object::PointPlace(place)
            }
            "VtTextFormat" => {
                self.base()?;
                self.u16()?;
                self.object()?;
                Object::Nothing
            }
            "VtValueBlock" => {
                self.object()?;
                self.object()?;
                self.u16()?;
                self.object()?;
                self.take(3)?;
                self.base()?
            }
            "VtAxisScaleBlock" => {
                self.object()?;
                self.take(4)?;
                self.base()?
            }
            "VtAxis" => self.axis()?,
            "VtCLineItem" => {
                self.take(48)?;
                self.object()?;
                self.base()?;
                Object::Nothing
            }
            "VtSurfaceDesc" => {
                self.take(46)?;
                self.object()?;
                self.object()?;
                self.take(2)?;
                self.object()?;
                self.object()?;
                self.take(14)?;
                self.base()?;
                Object::Nothing
            }
            "VtChartPlot" => self.plot()?,
            "VtSeries" => self.series()?,
            "VtWindow" => {
                self.base()?;
                self.u16()?;
                Object::Nothing
            }
            other => return Err(broken(format!("모르는 객체 {other}"))),
        })
    }

    fn axis(&mut self) -> Read<Object> {
        let raw = self.take(8)?;
        let (hidden, titled, manual) = (word(raw, 0) != 0, word(raw, 2) == 0, word(raw, 6) != 0);
        let line = self.pen()?;
        let grid = self.pen()?;
        self.pen()?;
        let tick = (single(self.take(8)?, 0) * TWIP).clamp(0.0, 10_000.0);
        let title = self.object()?;
        let labels = self.object()?;
        self.take(34)?;
        let scale = if manual {
            let (low, high) = (self.f64()?, self.f64()?);
            let raw = self.take(8)?;
            Some((low, high, word(raw, 0), word(raw, 6)))
        } else {
            None
        };
        let tail = self.take(16)?;
        let (kind, ticks) = (word(tail, 0) as i16, word(tail, 4) as i16);
        self.base()?;
        Ok(Object::Axis(Box::new(AxisRecord {
            hidden,
            titled,
            line,
            grid,
            tick,
            title: match &*title {
                Object::Caption(block, _) => block.clone(),
                other => Self::block(other),
            },
            label: match &*labels {
                Object::Array(levels) => levels.first().and_then(|level| Self::block(level)),
                _ => None,
            },
            scale: scale.filter(|(low, high, ..)| low.abs().max(high.abs()) <= crate::number::LARGEST && low < high),
            kind,
            ticks,
        })))
    }

    fn plot(&mut self) -> Read<Object> {
        self.object()?;
        let gap = single(self.take(136)?, 12).clamp(0.0, 100.0);
        self.object()?;
        let axes = (0..4).map(|_| self.object()).collect::<Read<_>>()?;
        let raw = self.take(30)?;
        let (clockwise, start) = (word(raw, 0) != 0, single(raw, 2));
        self.object()?;
        self.take(16)?;
        Ok(Object::Plot(Box::new(PlotRecord {
            gap,
            axes,
            clockwise,
            start,
            section: self.section()?,
        })))
    }

    fn series(&mut self) -> Read<Object> {
        let pen = self.pen()?;
        self.pen()?;
        let brush = brush(self.take(18)?);
        self.object()?;
        let points = self.object()?;
        let raw = self.take(66)?;
        let (order, stack) = (word(raw, 38), word(raw, 44));
        self.object()?;
        self.object()?;
        let name = self.object()?;
        self.u16()?;
        self.object()?;
        self.object()?;
        let second = self.u16()? != 0;
        self.take(2 + 2 + 34)?;
        self.object()?;
        self.take(22)?;
        self.u16()?;
        let count = usize::from(self.u16()?);
        let painters = (0..count).map(|_| self.u16().map(|v| v as i16)).collect::<Read<_>>()?;
        let extra = usize::from(self.u16()?);
        self.take(extra * 2 + 10)?;
        self.base()?;
        Ok(Object::Series(Box::new(SeriesRecord {
            pen,
            brush,
            points: Some(points),
            name: Self::block(&name),
            second,
            order,
            stack,
            painters,
        })))
    }

    fn root(&mut self) -> Read<Root> {
        if &*self.class()? != "VtChart" {
            return Err(ChartError::UnknownFormat);
        }
        let grid = self.object()?;
        self.u16()?;
        let extent = self.rect()?;
        let backdrop = self.object()?;
        let footnote = self.object()?;
        let legend = self.object()?;
        let plot = self.object()?;
        let series = self.object()?;
        let title = self.object()?;
        self.object()?;
        self.take(6)?;
        self.object()?;
        self.take(10)?;
        let kind = self.u16()? as i16;
        Ok(Root {
            grid,
            extent,
            backdrop,
            footnote,
            legend,
            plot,
            series,
            title,
            kind,
        })
    }
}

/// 글은 완성형과 UTF-16을 널 두 바이트로 이어 적는다. UTF-16 쪽을 읽고, 그것이 없는 옛 글만 완성형으로 읽는다.
fn decode(bytes: &[u8]) -> String {
    let split = bytes.windows(2).position(|pair| pair == [0, 0]);
    let wide = split.map_or(&[][..], |at| &bytes[at + 2..]);
    let units: Vec<u16> = wide
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|unit| *unit != 0)
        .collect();
    if units.is_empty() {
        let narrow = &bytes[..split.unwrap_or(bytes.len())];
        return encoding_rs::EUC_KR.decode_without_bom_handling(narrow).0.into_owned();
    }
    String::from_utf16_lossy(&units)
}

fn kind_name(kind: i16) -> &'static str {
    const NAMES: [&str; 27] = [
        "3차원 막대",
        "2차원 막대",
        "3차원 선",
        "2차원 선",
        "3차원 영역",
        "2차원 영역",
        "3차원 계단",
        "2차원 계단",
        "3차원 조합",
        "2차원 조합",
        "3차원 가로 막대",
        "2차원 가로 막대",
        "3차원 클러스터 막대",
        "3차원 파이",
        "2차원 파이",
        "2차원 도넛",
        "2차원 XY",
        "2차원 원추",
        "2차원 방사",
        "2차원 풍선",
        "2차원 Hi-Lo",
        "2차원 간트",
        "3차원 간트",
        "3차원 평면",
        "2차원 등고선",
        "3차원 산포",
        "3차원 XYZ",
    ];
    usize::try_from(kind)
        .ok()
        .and_then(|kind| NAMES.get(kind).copied())
        .unwrap_or("모르는 종류")
}

/// 계열과 조각마다 되풀이되는 글. 여럿이 긴 글 하나를 함께 가리켜도 불어나지 않게 자른다.
fn short(text: &str) -> String {
    text.chars().take(MAX_NAME).collect()
}

fn style(font: Option<&Font>) -> TextStyle {
    let font = font.cloned().unwrap_or(Font {
        name: DEFAULT_FONT.into(),
        size: 900.0,
        style: 0,
        color: Color::BLACK,
    });
    TextStyle {
        font: font.name.to_string(),
        latin: font.name.to_string(),
        size: font.size,
        bold: font.style & 1 != 0,
        italic: font.style & 2 != 0,
        paint: opaque(font.color),
        stacked: false,
        rotation: None,
    }
}

fn line(pen: &Pen, width: Option<f64>) -> Line {
    Line {
        paint: if pen.visible {
            Choice::Is(opaque(pen.color))
        } else {
            Choice::None
        },
        // 굵기를 0으로 적은 펜은 기본 굵기(1pt)로 찍힌다.
        width: Some(width.unwrap_or(if pen.width > 0.0 { pen.width } else { 100.0 })),
        dash: Vec::new(),
    }
}

/// 실선 하나로 보이는 머리카락 굵기. 눈금선과 테두리는 펜에 적힌 굵기와 상관없이 이렇게 찍힌다.
const HAIR: f64 = 15.0;

fn shape(backdrop: Option<Backdrop>) -> Shape {
    let Some(backdrop) = backdrop else {
        return Shape {
            fill: Choice::None,
            line: Line {
                paint: Choice::None,
                ..Line::default()
            },
        };
    };
    Shape {
        fill: backdrop.fill.map_or(Choice::None, Choice::Is),
        line: Line {
            paint: if backdrop.framed {
                Choice::Is(opaque(backdrop.frame))
            } else {
                Choice::None
            },
            width: Some(HAIR),
            dash: Vec::new(),
        },
    }
}

fn section(record: &BoxRecord) -> Section {
    let [left, bottom, right, top] = record.rect;
    Section {
        visible: record.visible,
        left: left.min(right),
        bottom: bottom.min(top),
        right: left.max(right),
        top: bottom.max(top),
        // 저장된 번호는 명세의 표(0 위쪽, 1 왼쪽 위…)와 어긋난다. 실제 문서에서 제목은 1, 오른쪽 범례는 4, 각주는 5, 아래 가운데 범례는 6이다.
        place: match record.location {
            1 => Place::Edge(0, 1),
            2 => Place::Edge(1, 1),
            3 => Place::Edge(-1, 0),
            4 => Place::Edge(1, 0),
            5 => Place::Edge(-1, -1),
            6 => Place::Edge(0, -1),
            7 => Place::Edge(1, -1),
            8 => Place::Free,
            _ => Place::Edge(-1, 1),
        },
    }
}

fn axis(record: &AxisRecord, percent: bool, notes: &mut Notes) -> Axis {
    let label = record.label.as_ref();
    let top = label.and_then(|label| crate::number::parse(&label.text));
    let mut fixed = Fixed::default();
    match record.scale {
        Some((low, high, count, _)) => {
            fixed = Fixed {
                min: Some(low),
                max: Some(high),
                step: Some((high - low) / f64::from(count.max(1))),
            };
        }
        None if percent => {
            fixed = Fixed {
                min: Some(0.0),
                max: Some(1.0),
                step: Some(0.1),
            };
        }
        // 자동 축에는 맨 위 눈금의 글만 남아 있다. 60은 다섯 칸, 80과 100은 네 칸으로 찍혔다.
        None => {
            if let Some(top) = top.filter(|top| *top > 0.0 && top.is_finite()) {
                let lead = top / 10f64.powf(top.log10().floor());
                let count = if (lead - 6.0).abs() < 1e-6 { 5.0 } else { 4.0 };
                fixed.max = Some(top);
                fixed.step = Some(top / count);
                notes.add("자동 눈금", "저장되지 않은 칸 수를 한글이 찍은 세 차트에 맞춰 짐작했다");
            }
        }
    }
    // 맨 위 눈금의 글에서 소수 자릿수를 얻는다("1.0").
    let decimals = label
        .and_then(|label| label.text.trim().split_once('.'))
        .map_or(0, |(_, digits)| digits.chars().take_while(char::is_ascii_digit).count());
    Axis {
        tick_length: record.tick / 2.0,
        tick_every: record.scale.map_or(1, |scale| usize::from(scale.3.max(1))),
        deleted: record.hidden,
        reversed: false,
        fixed,
        crossing: Crossing::Zero,
        ticks: match record.ticks {
            1 => Ticks::Cross,
            2 => Ticks::In,
            3 => Ticks::Out,
            _ => Ticks::None,
        },
        labels: LabelPlace::NextTo,
        format: if decimals > 0 {
            format!("0.{}", "0".repeat(decimals.min(10)))
        } else {
            String::new()
        },
        unit: 1.0,
        line: line(&record.line, None),
        grid: record.grid.visible.then(|| line(&record.grid, Some(HAIR))),
        style: style(label.and_then(|label| label.font.as_ref())),
        title: record
            .title
            .as_ref()
            .filter(|title| record.titled && !title.text.trim().is_empty())
            .map(|title| Title {
                text: title.text.to_string(),
                style: style(title.font.as_ref()),
                shape: Shape::default(),
                overlay: false,
            }),
        on_ticks: false,
        label_skip: None,
    }
}

fn build(root: Root) -> Result<Chart, ChartError> {
    let mut notes = Notes::default();
    let Object::Grid(grid) = &*root.grid else {
        return Err(broken("데이터 격자가 없다"));
    };
    let Object::Plot(plot) = &*root.plot else {
        return Err(broken("그림 영역이 없다"));
    };
    let Object::Array(records) = &*root.series else {
        return Err(broken("계열이 없다"));
    };
    let records: Vec<&SeriesRecord> = records
        .iter()
        .filter_map(|record| match &**record {
            Object::Series(series) => Some(&**series),
            _ => None,
        })
        .collect();
    let [left, bottom, right, top] = root.extent;
    let (width, height) = (right - left, top - bottom);
    if width <= 0.0 || height <= 0.0 {
        return Err(broken(
            "배치가 저장되지 않았다. 이런 차트는 OOXMLChartContents 스트림으로 그린다",
        ));
    }
    if !matches!(root.kind, 1 | 3 | 5 | 9 | 11 | 14) {
        return Err(ChartError::UnsupportedKind(kind_name(root.kind).into()));
    }
    let round = root.kind == 14;
    let axis_record = |index: usize| match plot.axes.get(index).map(|axis| &**axis) {
        Some(Object::Axis(axis)) => Some(&**axis),
        _ => None,
    };
    let (Some(category_axis), Some(value_axis), Some(second_axis)) = (axis_record(0), axis_record(1), axis_record(2))
    else {
        return Err(broken("축이 없다"));
    };

    let cell = |row: usize, column: usize| grid.cells.get(row * grid.columns + column).map(|cell| &**cell);
    let text = |row: usize, column: usize| match cell(row, column) {
        Some(Object::Text(text)) => {
            let text: String = text.trim().chars().take(MAX_NAME).collect();
            text.replace(['\r', '\n'], " ")
        }
        Some(Object::Number(value)) => crate::number::general(*value),
        _ => String::new(),
    };
    let number = |row: usize, column: usize| match cell(row, column) {
        Some(Object::Number(value)) if value.abs() <= crate::number::LARGEST => Some(*value),
        _ => None,
    };
    let huge = |cell: &Rc<Object>| matches!(&**cell, Object::Number(value) if value.abs() > crate::number::LARGEST);
    if grid.cells.iter().any(huge) {
        notes.add("값", "다룰 수 없이 큰 값을 뺐다");
    }
    let (first_row, first_column) = (grid.label_rows.min(grid.rows), grid.label_columns.min(grid.columns));
    let name_of = |column: usize| {
        if grid.label_rows > 0 {
            text(0, column)
        } else {
            String::new()
        }
    };
    let rows: Vec<String> = (first_row..grid.rows)
        .map(|row| {
            if grid.label_columns > 0 {
                text(row, 0)
            } else {
                String::new()
            }
        })
        .collect();
    let columns = grid.columns - first_column;
    if records.len() < columns && !records.is_empty() {
        notes.add("계열", "꾸밈이 저장되지 않은 열을 뺐다");
    }

    let mut plots: Vec<Plot> = Vec::new();
    let mut slices = Vec::new();
    if round {
        if rows.len() > 1 {
            notes.add("원형", "여러 행 가운데 첫 행만 그렸다");
        }
        if !plot.clockwise {
            notes.add("원형", "시계 반대 방향을 시계 방향으로 그렸다");
        }
        let shown = records.len().min(columns);
        slices = records
            .iter()
            .take(shown)
            .map(|record| {
                let (label, place) = label_of(record)?;
                Some(SliceLabel {
                    text: short(&label.text),
                    style: style(label.font.as_ref()),
                    outside: place == 6,
                })
            })
            .collect();
        plots.push(Plot {
            kind: Kind::Pie {
                // 저장된 각도는 3시에서 시계 반대 방향으로 잰다.
                start: (90.0 - plot.start).rem_euclid(360.0),
                solid: false,
            },
            stacking: Stacking::None,
            vary: true,
            series: vec![Series {
                name: rows.first().cloned().unwrap_or_default(),
                categories: (0..shown).map(|i| name_of(first_column + i)).collect(),
                values: (0..shown).map(|i| number(first_row, first_column + i)).collect(),
                points: records
                    .iter()
                    .take(shown)
                    .enumerate()
                    .map(|(index, record)| PointStyle {
                        index,
                        shape: painted(&record.brush),
                        explosion: None,
                    })
                    .collect(),
                ..Series::default()
            }],
            category_axis: None,
            value_axis: None,
        });
    }
    let stacked = !round && records.len() > 1 && records.iter().all(|record| record.order == records[0].order);
    let percent = value_axis.kind == 2;
    for (index, record) in records.iter().enumerate().take(if round { 0 } else { columns }) {
        let painter = usize::try_from(root.kind)
            .ok()
            .and_then(|kind| record.painters.get(kind).copied())
            .unwrap_or(-1);
        let kind = match painter {
            1 | 3 => Kind::Bar {
                horizontal: painter == 3,
                gap: plot.gap,
                overlap: 0.0,
                solid: false,
            },
            6 => Kind::Line { stock: None },
            8 => Kind::Area,
            _ => {
                notes.add("계열의 종류", &format!("그릴 줄 모르는 방식({painter})의 계열을 뺐다"));
                continue;
            }
        };
        let column = first_column + index;
        let series = Series {
            index,
            name: record
                .name
                .as_ref()
                .map(|name| short(&name.text))
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| name_of(column)),
            categories: rows.clone(),
            values: (first_row..grid.rows).map(|row| number(row, column)).collect(),
            shape: Shape {
                fill: painted(&record.brush).fill,
                line: if matches!(kind, Kind::Line { .. }) {
                    line(&record.pen, None)
                } else {
                    Line::default()
                },
            },
            marker: Marker {
                symbol: Choice::None,
                ..Marker::default()
            },
            labels: label_of(record).map(|(label, place)| Labels {
                default: Some(Label {
                    value: true,
                    category: false,
                    series: false,
                    percent: false,
                    separator: String::new(),
                    anchor: Some(match place {
                        2 => LabelAnchor::Below,
                        3 => LabelAnchor::Center,
                        4 => LabelAnchor::InsideBase,
                        7 => LabelAnchor::Left,
                        8 => LabelAnchor::Right,
                        _ if matches!(kind, Kind::Bar { .. }) => LabelAnchor::OutsideEnd,
                        _ => LabelAnchor::Above,
                    }),
                    format: None,
                    style: style(label.font.as_ref()),
                    shape: Shape::default(),
                }),
                points: Vec::new(),
            }),
            ..Series::default()
        };
        let axis = if record.second { 2 } else { 1 };
        match plots.last_mut() {
            Some(last) if last.kind == kind && last.value_axis == Some(axis) => last.series.push(series),
            _ => plots.push(Plot {
                kind,
                stacking: match (percent, stacked) {
                    (true, _) => Stacking::Percent,
                    (_, true) => Stacking::Stacked,
                    _ => Stacking::None,
                },
                vary: false,
                series: vec![series],
                category_axis: Some(0),
                value_axis: Some(axis),
            }),
        }
    }
    if plots.is_empty() {
        return Err(broken("그릴 계열이 없다"));
    }
    if stacked {
        // 쌓는 차례는 계열의 번호와 따로 저장된다.
        for plot in &mut plots {
            plot.series.sort_by_key(|series| records[series.index].stack);
        }
    }
    let mut quiet = Notes::default();
    let mut axes = vec![
        axis(category_axis, false, &mut Notes::default()),
        axis(value_axis, percent, if round { &mut quiet } else { &mut notes }),
        axis(second_axis, false, &mut Notes::default()),
    ];
    axes[0].fixed = Fixed::default();
    if root.kind == 11 {
        // 옛 가로 막대는 첫 항목이 맨 위에 온다. 숫자는 그대로 아래에 둔다.
        axes[0].reversed = true;
        axes[1].crossing = Crossing::Max;
    }

    let caption = |object: &Object| match object {
        Object::Caption(Some(block), record) => Some((block.clone(), record.clone())),
        _ => None,
    };
    let title = caption(&root.title);
    let footnote = caption(&root.footnote);
    let (legend_font, legend_record) = match &*root.legend {
        Object::Legend(font, record) => (font.clone(), Some(record.clone())),
        _ => (None, None),
    };
    let hidden = BoxRecord {
        visible: false,
        ..plot.section.clone()
    };
    let legend_record = legend_record.unwrap_or_else(|| hidden.clone());
    let frame = match &*root.backdrop {
        Object::Backdrop(backdrop) => Some(backdrop.clone()),
        _ => None,
    };
    let key = records
        .iter()
        .filter_map(|record| record.name.as_ref())
        .map(|name| name.height)
        .fold(0.0, f64::max);
    let legend_style = style(
        records
            .iter()
            .find_map(|record| record.name.as_ref()?.font.as_ref())
            .or(legend_font.as_ref()),
    );
    Ok(Chart {
        stored: Some(Stored {
            width,
            height,
            margin: plot.section.margin,
            inset: plot.section.inset,
            plot: section(&plot.section),
            legend: section(&legend_record),
            key: if key > 0.0 { key } else { legend_style.size * 1.2 },
            title: section(&title.as_ref().map_or(hidden, |(_, record)| record.clone())),
            footnote: footnote
                .map(|(block, record)| (section(&record), block.text.to_string(), style(block.font.as_ref()))),
            slices,
        }),
        title: title.filter(|(_, record)| record.visible).map(|(block, _)| Title {
            style: style(block.font.as_ref()),
            text: block.text.to_string(),
            shape: Shape::default(),
            overlay: false,
        }),
        legend: legend_record.visible.then(|| Legend {
            side: Side::Right,
            style: legend_style,
            shape: shape(legend_record.backdrop),
            overlay: false,
            hidden: Vec::new(),
        }),
        plots,
        axes,
        style: style(category_axis.label.as_ref().and_then(|label| label.font.as_ref())),
        frame: shape(frame.clone()),
        plot_area: shape(plot.section.backdrop.clone()),
        blanks: Blanks::Gap,
        notes,
    })
}

fn painted(brush: &Option<Ink>) -> Shape {
    Shape {
        fill: brush.clone().map_or(Choice::None, Choice::Is),
        line: Line::default(),
    }
}

/// 계열의 첫 이름표. 글이 비어 있으면 이름표를 켜지 않은 것이다.
fn label_of(record: &SeriesRecord) -> Option<(Block, u16)> {
    let Object::Array(points) = &**record.points.as_ref()? else {
        return None;
    };
    points.iter().find_map(|point| match &**point {
        Object::Point(Some(block), place) if !block.text.trim().is_empty() => Some((block.clone(), *place)),
        _ => None,
    })
}
