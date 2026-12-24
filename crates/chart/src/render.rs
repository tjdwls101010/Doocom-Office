//! 안쪽 모델을 그리기 명령으로 바꾸는 차례. 자리는 `frame`이, 축과 계열은 `cartesian`과 `pie`가 정한다.

use crate::frame::{self, Entry, Key, rule};
use crate::ink::Ink;
use crate::model::*;
use crate::pen::{Pen, stroke};
use crate::{ChartDrawing, TextMeasure, cartesian, number, pie, stored, theme};
use doocom_geom::drawing::*;

/// 선 계열의 기본 굵기(2.25pt)
pub const SERIES_LINE: f64 = 225.0;
/// 크기를 적지 않은 표식(7pt)
const MARKER: f64 = 700.0;

const SYMBOLS: [Symbol; 9] = [
    Symbol::Diamond,
    Symbol::Square,
    Symbol::Triangle,
    Symbol::Cross,
    Symbol::Star,
    Symbol::Circle,
    Symbol::Plus,
    Symbol::Dot,
    Symbol::Dash,
];

pub fn render(mut chart: Chart, width: f64, height: f64, measure: &dyn TextMeasure) -> ChartDrawing {
    let mut notes = std::mem::take(&mut chart.notes);
    let mut pen = Pen::new(measure);
    pen.rect(
        Rect {
            x: 0.0,
            y: 0.0,
            width,
            height,
        },
        chart.frame.fill.or(opaque(theme::WHITE).into()),
        stroke(&chart.frame.line, rule().paint, rule().width),
    );
    let entries = entries(&chart, &mut notes);
    let frame = match &chart.stored {
        Some(stored) => stored::place(&chart, stored, &entries, width, height, &mut pen),
        None => frame::place(&chart, &entries, width, height, &mut pen),
    };
    let (round, flat): (Vec<&Plot>, Vec<&Plot>) = chart
        .plots
        .iter()
        .partition(|plot| matches!(plot.kind, Kind::Pie { .. } | Kind::Split { .. }));
    if !flat.is_empty() {
        cartesian::draw(&chart, &flat, &frame, &mut notes, &mut pen);
        if !round.is_empty() {
            notes.add("원형", "다른 종류와 섞인 원형을 뺐다");
        }
    } else if let Some(plot) = round.first() {
        match (&chart.stored, frame.section) {
            (Some(stored), Some(section)) => {
                pie::draw_stored(plot, stored, section, &chart.style, &mut notes, &mut pen)
            }
            _ => pie::draw(plot, &frame, &mut notes, &mut pen),
        }
        if round.len() > 1 {
            notes.add("원형", "겹친 원형에서 첫째만 그렸다");
        }
    }
    let most = chart
        .plots
        .iter()
        .flat_map(|plot| &plot.series)
        .map(|series| series.index)
        .max()
        .filter(|_| chart.stored.is_none())
        .unwrap_or(0);
    if most >= theme::NAMED_COUNT {
        notes.add(
            "일곱째부터의 계열 색",
            "한글의 색을 확인하지 못해 앞의 색을 어둡게 썼다",
        );
    }
    ChartDrawing {
        drawing: Drawing {
            width,
            height,
            items: pen.items,
        },
        omitted: notes.into_list(),
    }
}

fn entries(chart: &Chart, notes: &mut Notes) -> Vec<Entry> {
    let Some(legend) = &chart.legend else {
        return Vec::new();
    };
    let stored = chart.stored.is_some();
    let mut all: Vec<Entry> = Vec::new();
    let mut number = 0;
    for plot in &chart.plots {
        let mut mine: Vec<Entry> = Vec::new();
        if matches!(plot.kind, Kind::Pie { .. } | Kind::Split { .. }) || by_point(plot) {
            let Some(series) = pie::shown(plot) else { continue };
            for index in 0..series.values.len().max(series.categories.len()).min(512) {
                let (fill, line) = point_fill(series, index, true);
                mine.push(Entry {
                    key: Key::Swatch(fill, explicit(&line)),
                    text: category(plot, index),
                });
            }
        } else {
            mine.extend(plot.series.iter().map(|series| Entry {
                key: key(plot, series, stored),
                text: series.name.clone(),
            }));
        }
        // 숨길 항목의 번호는 뒤집기 전의 차례로 센다.
        mine.retain(|_| {
            number += 1;
            !legend.hidden.contains(&(number - 1))
        });
        if !stored && !by_point(plot) && reads_upward(plot, legend.side) {
            mine.reverse();
        }
        all.extend(mine);
    }
    if all.iter().any(|entry| entry.text.contains('\n')) {
        notes.add("범례의 줄바꿈", "한 줄로 이어 적었다");
        for entry in &mut all {
            entry.text = entry.text.replace('\n', " ");
        }
    }
    all
}

/// 옆에 세운 범례는 그림에서 위에 있는 계열부터 적는다. 쌓은 세로 막대와 꺾은선, 나란한 가로 막대가 그렇다.
fn reads_upward(plot: &Plot, side: Side) -> bool {
    if matches!(side, Side::Top | Side::Bottom) {
        return false;
    }
    let stacked = plot.stacking != Stacking::None;
    match plot.kind {
        Kind::Bar { horizontal, .. } => horizontal != stacked,
        Kind::Line { .. } | Kind::Area => stacked,
        _ => false,
    }
}

/// 계열이 하나이고 점마다 색이 다른 막대
pub fn by_point(plot: &Plot) -> bool {
    plot.vary && plot.series.len() == 1 && matches!(plot.kind, Kind::Bar { .. })
}

fn explicit(line: &Line) -> Option<Stroke> {
    match line.paint {
        Choice::Is(paint) => stroke(line, paint, 75.0),
        _ => None,
    }
}

fn key(plot: &Plot, series: &Series, stored: bool) -> Key {
    match plot.kind {
        Kind::Line { .. } | Kind::Scatter => Key::Line(series_line(series), marker(plot, series)),
        _ if stored => Key::Swatch(point_fill(series, usize::MAX, false).0, None),
        // 한글은 막대에 문서가 준 색이 있어도 범례에는 계열 번호의 기본 색을 쓴다.
        _ => Key::Swatch(
            (!series.shape.fill.is_none()).then(|| opaque(theme::accent(series.index)).into()),
            explicit(&series.shape.line),
        ),
    }
}

pub fn series_line(series: &Series) -> Option<Stroke> {
    let mut line = stroke(&series.shape.line, opaque(theme::accent(series.index)), SERIES_LINE)?;
    line.cap = Cap::Round;
    line.join = Join::Round;
    Some(line)
}

pub fn marker(plot: &Plot, series: &Series) -> Option<(Symbol, f64, Option<Ink>, Option<Stroke>)> {
    if !matches!(plot.kind, Kind::Line { .. } | Kind::Scatter) {
        return None;
    }
    let symbol = series.marker.symbol.or(SYMBOLS[series.index % SYMBOLS.len()])?;
    let fill = series.marker.shape.fill.or(opaque(theme::accent(series.index)).into());
    let filled = fill.is_some();
    Some((
        symbol,
        series.marker.size.unwrap_or(MARKER),
        fill,
        explicit(&series.marker.shape.line)
            .or_else(|| {
                // 선이 있는 계열의 표식은 제 색의 테두리만큼 조금 더 크다.
                series_line(series)
                    .filter(|_| series.marker.shape.line.paint == Choice::Auto && filled)
                    .map(|line| Stroke {
                        width: 50.0,
                        cap: Cap::Butt,
                        join: Join::Miter,
                        dash: Vec::new(),
                        ..line
                    })
            })
            .map(|line| {
                if matches!(symbol, Symbol::Cross | Symbol::Star | Symbol::Plus) {
                    Stroke {
                        width: line.width.max(75.0),
                        ..line
                    }
                } else {
                    line
                }
            }),
    ))
}

pub fn point_fill(series: &Series, index: usize, vary: bool) -> (Option<Ink>, Line) {
    let default = Ink::from(opaque(theme::accent(if vary { index } else { series.index })));
    let own = series.point(index);
    let fill = match own.map(|point| &point.shape.fill) {
        Some(Choice::Is(ink)) => Some(ink.clone()),
        Some(Choice::None) => None,
        _ => series.shape.fill.or(default),
    };
    let line = own
        .map(|point| &point.shape.line)
        .filter(|line| line.paint != Choice::Auto)
        .unwrap_or(&series.shape.line);
    (fill, line.clone())
}

/// 항목의 이름. 첫 계열에 없으면 이름이 든 다음 계열의 것을 쓰고, 어디에도 없으면 번호를 적는다.
pub fn category(plot: &Plot, index: usize) -> String {
    let named = plot.series.iter().find(|series| !series.categories.is_empty());
    match named {
        Some(series) => series.categories.get(index).cloned().unwrap_or_default(),
        None => (index + 1).to_string(),
    }
}

pub fn formatted(value: f64, code: &str, notes: &mut Notes) -> String {
    if code.is_empty() {
        return number::general(value);
    }
    number::format(value, code).unwrap_or_else(|| {
        notes.add(&format!("표시 형식 {code}"), "다루지 않는 형식이라 일반 숫자로 적었다");
        number::general(value)
    })
}

pub fn label_text(
    label: &Label,
    series: &Series,
    index: usize,
    value: f64,
    share: Option<&str>,
    notes: &mut Notes,
) -> String {
    let mut parts = Vec::new();
    if label.series {
        parts.push(series.name.clone());
    }
    if label.category {
        parts.push(series.categories.get(index).cloned().unwrap_or_default());
    }
    if label.value {
        let code = label.format.as_deref().unwrap_or(&series.value_format);
        parts.push(formatted(value, code, notes));
    }
    if label.percent {
        parts.extend(share.map(str::to_owned));
    }
    parts.join(&label.separator).replace('\n', " ")
}
