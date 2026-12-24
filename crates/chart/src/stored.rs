//! 상자를 저장해 둔 옛 차트의 제목·범례·각주. 근거는 옛 차트 12개를 한글로 찍은 PDF에서 잰 값이다.

use crate::cartesian::fold;
use crate::frame::{Entry, Frame, Key, backdrop};
use crate::model::*;
use crate::pen::{Align, Pen, at};
use doocom_geom::drawing::Rect;

impl Section {
    /// 지금 크기의 차트에서 상자가 놓이는 자리(왼쪽 위 원점)
    fn resolve(&self, stored: &Stored, width: f64, height: f64) -> Rect {
        let (w, h) = (self.right - self.left, self.top - self.bottom);
        let (x, y) = match self.place {
            Place::Free => {
                let (sx, sy) = (width / stored.width, height / stored.height);
                return Rect {
                    x: self.left * sx,
                    y: height - self.top * sy,
                    width: w * sx,
                    height: h * sy,
                };
            }
            Place::Edge(across, up) => {
                let x = match across {
                    -1 => self.left,
                    0 => (width - w) / 2.0,
                    _ => width - (stored.width - self.left),
                };
                let y = match up {
                    1 => stored.height - self.top,
                    // 옆에 놓인 범례의 가운데는 차트 높이에 비례해 옮겨 간다.
                    0 => height * (1.0 - (self.top + self.bottom) / 2.0 / stored.height) - h / 2.0 - 140.0,
                    _ => height - self.top,
                };
                (x, y)
            }
        };
        Rect {
            x,
            y,
            width: w,
            height: h,
        }
    }
}

pub fn place(chart: &Chart, stored: &Stored, entries: &[Entry], width: f64, height: f64, pen: &mut Pen) -> Frame {
    // 자동으로 놓인 그림 영역은 저장할 때의 가장자리 거리를 지키며 늘고 준다.
    let plot = &stored.plot;
    let mut section = match plot.place {
        Place::Free => plot.resolve(stored, width, height),
        Place::Edge(..) => Rect {
            x: plot.left,
            y: stored.height - plot.top,
            width: width - (stored.width - plot.right) - plot.left,
            height: height - (stored.height - plot.top) - plot.bottom,
        },
    };
    if let Some(title) = &chart.title {
        let area = stored.title.resolve(stored, width, height);
        let baseline = area.y + stored.inset + 0.8 * title.style.size;
        pen.text(
            &title.text,
            &title.style,
            area.x + area.width / 2.0,
            baseline,
            Align::Middle,
        );
    }
    if let Some((note, text, style)) = stored.footnote.as_ref().filter(|(note, ..)| note.visible) {
        let area = note.resolve(stored, width, height);
        let inner = (area.width - 2.0 * stored.inset).max(1.0);
        for (i, line) in fold(text, inner, style, pen).iter().enumerate() {
            let baseline = area.y + 1.18 * stored.inset + (0.85 + i as f64 * 1.2) * style.size;
            pen.text(line, style, area.x + 1.36 * stored.inset, baseline, Align::Start);
        }
        // 가로로 넓은 각주가 옮겨져도 그림 영역은 그 위에서 끝난다.
        if plot.place != Place::Free {
            section.height = (area.y - stored.margin - section.y).max(1.0);
        }
    }
    if let Some(legend) = chart.legend.as_ref().filter(|_| !entries.is_empty()) {
        let area = stored.legend.resolve(stored, width, height);
        backdrop(&legend.shape, area, pen);
        keys(stored, legend, entries, area, pen);
    }
    let mut frame = Frame::empty(width, height);
    frame.section = Some(section);
    frame
}

/// 상자가 세로로 길면 한 줄에 하나씩, 납작하면 옆으로 고르게 늘어놓는다.
fn keys(stored: &Stored, legend: &Legend, entries: &[Entry], area: Rect, pen: &mut Pen) {
    let style = &legend.style;
    let side = stored.key;
    let inset = (stored.inset - 425.0).max(90.0);
    let upright = area.height >= 1.4 * side * entries.len() as f64;
    let (dx, dy) = if upright {
        (0.0, 1.5 * side)
    } else {
        ((area.width - 2.0 * inset) / entries.len() as f64, 0.0)
    };
    let first = area.y + area.height / 2.0 - dy * (entries.len() - 1) as f64 / 2.0;
    for (i, entry) in entries.iter().enumerate() {
        let (x, middle) = (area.x + inset + dx * i as f64, first + dy * i as f64);
        match &entry.key {
            Key::Swatch(fill, line) => pen.rect(
                Rect {
                    x,
                    y: middle - side / 2.0,
                    width: side,
                    height: side,
                },
                fill.clone(),
                line.clone(),
            ),
            Key::Line(line, marker) => {
                if let Some(line) = line {
                    pen.line(at(x, middle), at(x + side, middle), line.clone());
                }
                if let Some((symbol, size, fill, outline)) = marker {
                    pen.marker(
                        *symbol,
                        at(x + side / 2.0, middle),
                        *size,
                        fill.clone(),
                        outline.clone(),
                    );
                }
            }
        }
        let baseline = middle + 0.3 * style.size;
        pen.text(&entry.text, style, x + side + 425.0, baseline, Align::Start);
    }
}
