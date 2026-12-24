//! 제목과 범례의 자리, 그리고 그 나머지를 그림 영역에 나누는 규칙.
//!
//! 상수는 글자 크기 10pt·11pt·18pt, 여러 크기의 차트를 한글로 찍은 PDF에서 잰 HWPUNIT 값이다. 글자 크기에 비례하는 몫은 `size`에 곱하고 나머지는 고정이다.

use crate::ink::Ink;
use crate::model::*;
use crate::pen::{Align, Pen, at, stroke};
use crate::theme;
use doocom_geom::drawing::{Cap, Join, Rect, Stroke};

/// 차트의 가장자리와 글 사이
pub const EDGE: f64 = 875.0;
/// 기준선 아래로 내려오는 몫
pub const DESCENT: f64 = 0.226;
/// 줄 하나의 높이
pub const LINE: f64 = 1.18;
/// 눈금선과 나란히 놓인 글의 기준선이 눈금선보다 내려오는 몫
pub const MIDDLE: f64 = 0.39;
/// 겹치지 않으려면 이웃한 글줄이 이만큼 떨어져야 한다.
pub const PITCH: f64 = 1.3;

/// 범례 항목 앞의 표시
pub enum Key {
    Swatch(Option<Ink>, Option<Stroke>),
    Line(Option<Stroke>, Option<(Symbol, f64, Option<Ink>, Option<Stroke>)>),
}

pub struct Entry {
    pub key: Key,
    pub text: String,
}

/// 제목과 범례를 놓고 남은 자리
pub struct Frame {
    pub width: f64,
    pub height: f64,
    pub left: f64,
    pub right: f64,
    /// 제목 때문에 그림 영역의 위쪽이 내려온 만큼
    pub top: f64,
    /// 아래쪽 범례의 기준선이 차트 바닥에서 떨어진 거리와 글자 크기
    below: Option<(f64, f64)>,
    /// 저장된 상자를 쓰는 차트의 그림 영역. 축의 글까지 안에 든다.
    pub section: Option<Rect>,
}

impl Frame {
    pub fn empty(width: f64, height: f64) -> Self {
        Frame {
            width,
            height,
            left: 0.0,
            right: width,
            top: 0.0,
            below: None,
            section: None,
        }
    }

    /// 아래쪽 축 글의 기준선이 차트 바닥에서 떨어진 거리
    pub fn label_rise(&self, size: f64) -> f64 {
        match self.below {
            None => EDGE + DESCENT * size,
            Some((baseline, legend)) => baseline + 782.0 + 1.111 * legend + DESCENT * size,
        }
    }

    /// 축 글이 없을 때 축이 차트 바닥에서 떨어지는 거리
    pub fn bare_rise(&self) -> f64 {
        self.below
            .map_or(EDGE, |(baseline, legend)| baseline + 782.0 + 1.111 * legend)
    }
}

pub fn place(chart: &Chart, entries: &[Entry], width: f64, height: f64, pen: &mut Pen) -> Frame {
    let mut frame = Frame::empty(width, height);
    let mut legend_shift = 0.0;
    if let Some(title) = chart.title.as_ref().filter(|title| !title.text.trim().is_empty()) {
        let size = title.style.size;
        let lines: Vec<&str> = title.text.split('\n').collect();
        let extra = (lines.len() - 1) as f64 * LINE * size;
        decorate(title, &lines, EDGE, width / 2.0, pen);
        for (i, line) in lines.iter().enumerate() {
            let baseline = EDGE + 1.03 * size + i as f64 * LINE * size;
            pen.text(line, &title.style, width / 2.0, baseline, Align::Middle);
        }
        if !title.overlay {
            frame.top = LINE * size + 1388.0 + extra;
            legend_shift = LINE * size + 804.0 + extra;
        }
    }
    if let Some(legend) = chart.legend.as_ref().filter(|_| !entries.is_empty()) {
        match legend.side {
            Side::Left | Side::Right => beside(legend, entries, legend_shift, &mut frame, pen),
            Side::Top | Side::Bottom => along(legend, entries, &mut frame, pen),
        }
    }
    frame
}

fn decorate(title: &Title, lines: &[&str], top: f64, center: f64, pen: &mut Pen) {
    let width = pen.widest(lines.iter().copied(), &title.style);
    let area = Rect {
        x: center - width / 2.0,
        y: top,
        width,
        height: LINE * title.style.size * lines.len() as f64,
    };
    backdrop(&title.shape, area, pen);
}

/// 문서가 색이나 선을 준 상자만 그린다.
pub fn backdrop(shape: &Shape, area: Rect, pen: &mut Pen) {
    let fill = match &shape.fill {
        Choice::Is(ink) => Some(ink.clone()),
        _ => None,
    };
    let line = match shape.line.paint {
        Choice::Is(paint) => stroke(&shape.line, paint, 75.0),
        _ => None,
    };
    pen.rect(area, fill, line);
}

struct Row {
    /// 표시가 시작하는 곳에서 글이 시작하는 곳까지
    indent: f64,
    /// 글 뒤에 남기는 자리
    trail: f64,
    /// 세로로 쌓을 때 항목 사이
    pitch: f64,
    /// 그림 영역과 표시 사이
    gap: f64,
}

fn row(entries: &[Entry], size: f64) -> Row {
    if entries.iter().any(|entry| matches!(entry.key, Key::Line(..))) {
        Row {
            indent: 1025.0 + 0.225 * size,
            trail: 641.0,
            pitch: LINE * size + 255.0,
            gap: 104.0,
        }
    } else {
        Row {
            indent: swatch(size) + 100.0 + 0.225 * size,
            trail: 767.0,
            pitch: LINE * size + 167.0,
            gap: 440.0,
        }
    }
}

fn swatch(size: f64) -> f64 {
    (0.4133 * size).max(588.0)
}

fn beside(legend: &Legend, entries: &[Entry], shift: f64, frame: &mut Frame, pen: &mut Pen) {
    let size = legend.style.size;
    let row = row(entries, size);
    let texts = pen.widest(entries.iter().map(|entry| entry.text.as_str()), &legend.style);
    let total = row.indent + texts;
    let x = if legend.side == Side::Right {
        frame.width - row.trail - total
    } else {
        row.trail
    };
    let middle = (frame.height + shift) / 2.0;
    let spread = row.pitch * entries.len() as f64;
    backdrop(
        &legend.shape,
        Rect {
            x: x - row.trail / 2.0,
            y: middle - spread / 2.0,
            width: total + row.trail,
            height: spread,
        },
        pen,
    );
    for (i, entry) in entries.iter().enumerate() {
        let offset = (i as f64 - (entries.len() - 1) as f64 / 2.0) * row.pitch;
        put(entry, &legend.style, x, middle + offset + 0.364 * size, &row, pen);
    }
    if legend.overlay {
        return;
    }
    if legend.side == Side::Right {
        frame.right = x - row.gap;
    } else {
        frame.left = x + total + row.gap;
    }
}

fn along(legend: &Legend, entries: &[Entry], frame: &mut Frame, pen: &mut Pen) {
    let style = &legend.style;
    let size = style.size;
    let mut row = row(entries, size);
    if row.indent < 1025.0 + 0.225 * size {
        // 가로로 늘어놓은 범례는 네모와 글 사이가 글자 크기와 상관없이 같다.
        row.indent = swatch(size) + 386.0;
    }
    let widths: Vec<f64> = entries
        .iter()
        .map(|entry| row.indent + pen.width(&entry.text, style) + 226.0)
        .collect();
    // 한 줄에 다 들어가지 않으면 다음 줄로 넘긴다.
    let room = frame.width - 2.0 * EDGE;
    let mut lines: Vec<(f64, Vec<usize>)> = vec![(0.0, Vec::new())];
    for (i, width) in widths.iter().enumerate() {
        if lines
            .last()
            .is_some_and(|(used, line)| !line.is_empty() && used + width > room)
        {
            lines.push((0.0, Vec::new()));
        }
        if let Some((used, line)) = lines.last_mut() {
            *used += width;
            line.push(i);
        }
    }
    let extra = (lines.len() - 1) as f64 * row.pitch;
    let last = if legend.side == Side::Bottom {
        frame.height - (965.0 + 0.137 * size)
    } else {
        570.0 + frame.top + size + extra
    };
    let widest = lines.iter().map(|(used, _)| *used).fold(0.0, f64::max);
    backdrop(
        &legend.shape,
        Rect {
            x: (frame.width - widest) / 2.0,
            y: last - extra - row.pitch + 0.45 * size,
            width: widest + 335.0,
            height: extra + row.pitch,
        },
        pen,
    );
    for (number, (used, line)) in lines.iter().enumerate() {
        let baseline = last - (lines.len() - 1 - number) as f64 * row.pitch;
        let mut x = (frame.width - used) / 2.0 + 335.0;
        for &i in line {
            put(&entries[i], style, x, baseline, &row, pen);
            x += widths[i];
        }
    }
    if legend.overlay {
        return;
    }
    if legend.side == Side::Bottom {
        frame.below = Some((965.0 + 0.137 * size + extra, size));
    } else {
        frame.top += LINE * size + 640.0 + extra;
    }
}

fn put(entry: &Entry, style: &TextStyle, x: f64, baseline: f64, row: &Row, pen: &mut Pen) {
    let size = style.size;
    match &entry.key {
        Key::Swatch(fill, line) => {
            let side = swatch(size);
            let middle = baseline - (0.735 * size - 500.0).max(150.0);
            let area = Rect {
                x,
                y: middle - side / 2.0,
                width: side,
                height: side,
            };
            pen.rect(area, fill.clone(), line.clone());
        }
        Key::Line(line, marker) => {
            let middle = baseline - 0.277 * size;
            if let Some(line) = line {
                pen.line(at(x, middle), at(x + 1140.0, middle), line.clone());
            }
            if let Some((symbol, side, fill, outline)) = marker {
                // 한글은 범례 안의 표식을 본문보다 작게 그린다.
                pen.marker(
                    *symbol,
                    at(x + 570.0, middle),
                    side * 0.75,
                    fill.clone(),
                    outline.clone(),
                );
            }
        }
    }
    pen.text(&entry.text, style, x + row.indent, baseline, Align::Start);
}

/// 축·눈금선·차트 테두리의 기본 선
pub fn rule() -> Stroke {
    Stroke {
        paint: opaque(theme::RULE),
        width: 75.0,
        cap: Cap::Butt,
        join: Join::Miter,
        dash: Vec::new(),
    }
}
