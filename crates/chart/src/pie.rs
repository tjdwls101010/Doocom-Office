//! 원형, 3차원 원형, 원형 대 원형, 원형 대 가로 막대형

use crate::frame::{Frame, MIDDLE};
use crate::ink::{Flow, Ink};
use crate::model::*;
use crate::number;
use crate::pen::{Pen, arc, at, on_ellipse, stroke};
use crate::render::{label_text, point_fill};
use crate::theme;
use doocom_geom::color::Color;
use doocom_geom::drawing::*;

struct Slice {
    index: usize,
    value: f64,
}

/// 원형은 계열이 여럿이어도 하나만 그린다. 보통 원형은 값이 든 첫 계열이고, 둘로 나눈 원형은 비었어도 첫 계열이다.
pub fn shown(plot: &Plot) -> Option<&Series> {
    if matches!(plot.kind, Kind::Split { .. }) {
        return plot.series.first();
    }
    plot.series
        .iter()
        .find(|series| series.values.iter().flatten().any(|value| *value != 0.0))
}

pub fn draw(plot: &Plot, frame: &Frame, notes: &mut Notes, pen: &mut Pen) {
    let Some(series) = shown(plot) else {
        notes.add("원형", "그릴 값이 없다");
        return;
    };
    let slices: Vec<Slice> = series
        .values
        .iter()
        .enumerate()
        // 음수는 크기로 그린다. 값이 0인 조각은 보이지 않지만 몇째인지 세는 데 들어간다.
        .map(|(index, value)| Slice {
            index,
            value: value.unwrap_or(0.0).abs(),
        })
        .collect();
    let total: f64 = slices.iter().map(|slice| slice.value).sum();
    if !total.is_finite() || total <= 0.0 {
        notes.add("원형", "첫 계열에 그릴 값이 없다");
        return;
    }
    let left = frame.left + 875.0;
    let right = (frame.right - 885.0).max(left + 1.0);
    let top = 962.0 + frame.top;
    let bottom = (frame.height - frame.bare_rise() - 133.0).max(top + 1.0);
    let area = Rect {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    };
    let center = at((left + right) / 2.0, (top + bottom) / 2.0);
    let sector = Drawer {
        plot,
        series,
        total,
        notes,
        pen,
    };
    match &plot.kind {
        Kind::Split {
            bar,
            gap,
            size,
            moved,
            connector,
        } => {
            let count = slices.len();
            // 자동일 때 뒤의 3분의 1(올림)을 뺀다. 네 조각이면 둘이다.
            let moved = moved.unwrap_or(count.div_ceil(3)).min(count.saturating_sub(1));
            sector.split(
                &slices,
                count - moved,
                (*bar, *gap, *size),
                connector.as_ref(),
                area,
                center,
            );
        }
        Kind::Pie { start, solid: true } => sector.solid(&slices, *start, area, center),
        Kind::Pie { start, .. } => sector.flat(&slices, *start, area, center),
        _ => {}
    }
}

/// 옛 원형. 이름표가 안에 드는지 밖에 있는지에 따라 저장된 상자에서 원의 크기가 정해진다.
pub fn draw_stored(plot: &Plot, stored: &Stored, section: Rect, style: &TextStyle, notes: &mut Notes, pen: &mut Pen) {
    let Kind::Pie { start, .. } = plot.kind else { return };
    let Some(series) = shown(plot) else {
        notes.add("원형", "그릴 값이 없다");
        return;
    };
    let labels: Vec<&SliceLabel> = stored.slices.iter().flatten().collect();
    let line = labels.iter().map(|label| label.style.size).fold(0.0, f64::max) * crate::frame::PITCH;
    let outside = labels.iter().any(|label| label.outside);
    let reach = if outside {
        let lines = labels.iter().map(|label| label.text.lines().count()).max().unwrap_or(1) as f64;
        lines * line * 1.23 + 2.0 * stored.margin
    } else {
        250.0
    };
    // 원 위에는 항목의 이름을 적는다.
    let head = 2000.0;
    let top = section.y + head + if outside { reach } else { 0.0 };
    let bottom = section.y + section.height - reach;
    let radius = ((bottom - top).min(section.width - 2.0 * if outside { reach } else { 0.0 }) / 2.0).max(1.0);
    let center = at(section.x + section.width / 2.0, (top + bottom) / 2.0);
    let name = &series.name;
    let above = center.y - radius - if outside { reach } else { 0.0 } - head + 1165.0;
    pen.text(name, style, center.x, above, crate::pen::Align::Middle);
    let total: f64 = series.values.iter().flatten().map(|value| value.abs()).sum();
    if !total.is_finite() || total <= 0.0 {
        return;
    }
    let widest = labels
        .iter()
        .flat_map(|label| label.text.lines().map(|line| (line, &label.style)))
        .map(|(line, style)| pen.width(line, style))
        .fold(0.0, f64::max);
    let mut angle = start;
    let mut texts = Vec::new();
    for (index, value) in series.values.iter().enumerate() {
        let sweep = value.unwrap_or(0.0).abs() / total * 360.0;
        if sweep > 0.0 {
            let (fill, _) = point_fill(series, index, true);
            wedge(center, radius, angle, angle + sweep, fill, None, pen);
        }
        texts.push((index, angle + sweep / 2.0));
        angle += sweep;
    }
    for (index, middle) in texts {
        let Some(label) = stored.slices.get(index).and_then(Option::as_ref) else {
            continue;
        };
        let step = label.style.size * crate::frame::PITCH;
        let count = label.text.lines().count() as f64;
        let spot = if label.outside {
            let (rx, ry) = (radius + widest / 2.0 + 1700.0, radius + count * step / 2.0 + 1500.0);
            on_ellipse(center, rx, ry, middle)
        } else {
            on_ellipse(center, 0.6 * radius, 0.6 * radius, middle)
        };
        for (i, line) in label.text.lines().enumerate() {
            let y = spot.y + (i as f64 - (count - 1.0) / 2.0) * step + 0.125 * label.style.size;
            pen.text(line, &label.style, spot.x, y, crate::pen::Align::Middle);
        }
    }
}

struct Drawer<'a, 'p, 'm> {
    plot: &'a Plot,
    series: &'a Series,
    total: f64,
    notes: &'a mut Notes,
    pen: &'p mut Pen<'m>,
}

impl Drawer<'_, '_, '_> {
    fn paint(&self, index: usize) -> (Option<Ink>, Option<Stroke>) {
        let (fill, line) = point_fill(self.series, index, self.plot.vary);
        let line = match line.paint {
            Choice::Is(paint) => stroke(&line, paint, 75.0),
            _ => None,
        };
        (fill, line)
    }

    fn explosion(&self, index: usize) -> f64 {
        let own = self.series.point(index);
        own.and_then(|point| point.explosion).unwrap_or(self.series.explosion)
    }

    fn flat(mut self, slices: &[Slice], start: f64, area: Rect, center: Point) {
        let widest = slices
            .iter()
            .map(|slice| self.explosion(slice.index))
            .fold(0.0, f64::max);
        let radius = area.width.min(area.height) / 2.0 / (1.0 + widest);
        let mut angle = start;
        let mut labels = Vec::new();
        for slice in slices {
            let sweep = slice.value / self.total * 360.0;
            let middle = angle + sweep / 2.0;
            let push = radius * self.explosion(slice.index);
            let apex = on_ellipse(center, push, push, middle);
            let (fill, line) = self.paint(slice.index);
            wedge(apex, radius, angle, angle + sweep, fill, line, self.pen);
            labels.push((slice.index, apex, radius, middle));
            angle += sweep;
        }
        for (index, apex, radius, middle) in labels {
            self.label(index, apex, (radius, radius), middle);
        }
    }

    fn solid(mut self, slices: &[Slice], start: f64, area: Rect, center: Point) {
        if slices.iter().any(|slice| self.explosion(slice.index) > 0.0) {
            self.notes.add("explosion", "3차원 원형의 조각을 떼어 놓지 않는다");
        }
        // 윗면의 가로세로 비와 두께(30도에서 내려다본 값)
        const FLAT: f64 = 0.4772;
        const THICK: f64 = 0.1041;
        let width = f64::min(0.793 * area.width, 0.93 * area.height / (FLAT + THICK));
        let (rx, ry, thick) = (width / 2.0, width * FLAT / 2.0, width * THICK);
        let top = at(center.x, center.y - thick / 2.0);
        let mut angle = start;
        let mut turns = Vec::new();
        for slice in slices {
            let sweep = slice.value / self.total * 360.0;
            turns.push((slice.index, angle, angle + sweep));
            angle += sweep;
        }
        for &(index, from, to) in &turns {
            let Some(paint) = self.paint(index).0.and_then(|ink| ink.flat()) else {
                continue;
            };
            // 앞에서 보이는 옆면은 3시에서 9시까지다.
            for turn in [0.0, 360.0] {
                let (a, b) = (from.max(90.0 + turn), to.min(270.0 + turn));
                if a < b {
                    side(top, rx, ry, thick, a, b, paint, self.pen);
                }
            }
        }
        for &(index, from, to) in turns.iter().filter(|(_, from, to)| from < to) {
            let (fill, line) = self.paint(index);
            let mut segments = vec![Segment::Move(top), Segment::Line(on_ellipse(top, rx, ry, from))];
            segments.extend(arc(top, rx, ry, from, to));
            segments.push(Segment::Close);
            self.pen.path(segments, fill, line);
        }
        for (index, from, to) in turns {
            self.label(index, top, (rx, ry), (from + to) / 2.0);
        }
    }

    /// 뺀 조각의 묶음이 3시를 향하게 큰 원을 돌리고, 오른쪽에 둘째 그림을 놓는다.
    fn split(
        mut self,
        slices: &[Slice],
        kept: usize,
        (bar, gap, size): (bool, f64, f64),
        connector: Option<&Line>,
        area: Rect,
        center: Point,
    ) {
        let (main, moved) = slices.split_at(kept);
        let part: f64 = moved.iter().map(|slice| slice.value).sum();
        // 큰 원의 지름을 1로 했을 때 둘째 그림의 폭과 사이의 폭
        let (second, between) = if bar {
            (size / 2.0, gap / 4.0)
        } else {
            (size, gap / 2.0)
        };
        let unit = (0.96 * area.width / (1.0 + between + second)).min(0.945 * area.height / size.max(1.0));
        let radius = unit / 2.0;
        let left = center.x - unit * (1.0 + between + second) / 2.0;
        let hub = at(left + radius, center.y);
        let half = part / self.total * 180.0;
        let mut angle = 90.0 + half;
        let mut labels = Vec::new();
        for slice in main {
            let sweep = slice.value / self.total * 360.0;
            let (fill, line) = self.paint(slice.index);
            wedge(hub, radius, angle, angle + sweep, fill, line, self.pen);
            labels.push((slice.index, hub, radius, angle + sweep / 2.0));
            angle += sweep;
        }
        if part <= 0.0 {
            for (index, hub, radius, middle) in labels {
                self.label(index, hub, (radius, radius), middle);
            }
            return;
        }
        let group = opaque(theme::accent(self.series.values.len()));
        wedge(
            hub,
            radius,
            90.0 - half,
            90.0 + half,
            Some(group.into()),
            None,
            self.pen,
        );
        let x = left + unit * (1.0 + between);
        let center_of_main = hub;
        let mut upper = on_ellipse(hub, radius, radius, 90.0 - half);
        let mut lower = on_ellipse(hub, radius, radius, 90.0 + half);
        let extent = unit * size;
        let ends;
        if bar {
            let mut y = center.y - extent / 2.0;
            ends = (at(x, y), at(x, y + extent));
            for slice in moved {
                let height = extent * slice.value / part;
                if height <= 0.0 {
                    continue;
                }
                let (fill, line) = self.paint(slice.index);
                let bar = Rect {
                    x,
                    y,
                    width: unit * second,
                    height,
                };
                self.pen.rect(bar, fill, line);
                labels.push((slice.index, at(x + unit * second / 2.0, y + height / 2.0), 0.0, 0.0));
                y += height;
            }
        } else {
            let small = extent / 2.0;
            let hub = at(x + small, center.y);
            // 묶음이 커서 끝이 바깥 접선의 접점보다 바깥에 있으면 접선을 긋는다.
            let lean = ((radius - small) / (hub.x - center_of_main.x))
                .clamp(-1.0, 1.0)
                .asin()
                .to_degrees();
            let start = (90.0 - half).max(lean);
            upper = on_ellipse(center_of_main, radius, radius, start);
            lower = on_ellipse(center_of_main, radius, radius, 180.0 - start);
            // 둘째 원에서는 접점이 꼭대기를 넘어가지 않는다.
            let end = |from: Point, side: f64| {
                let point = tangent(from, hub, small, side);
                if point.x > hub.x {
                    at(hub.x, hub.y + side * small)
                } else {
                    point
                }
            };
            ends = (end(upper, -1.0), end(lower, 1.0));
            let mut angle = 90.0 + half;
            for slice in moved {
                let sweep = slice.value / part * 360.0;
                let (fill, line) = self.paint(slice.index);
                wedge(hub, small, angle, angle + sweep, fill, line, self.pen);
                labels.push((slice.index, hub, small, angle + sweep / 2.0));
                angle += sweep;
            }
        }
        if let Some(line) = connector.and_then(|line| stroke(line, opaque(Color::BLACK), 75.0)) {
            self.pen.line(upper, ends.0, line.clone());
            self.pen.line(lower, ends.1, line);
        }
        for (index, hub, radius, middle) in labels {
            self.label(index, hub, (radius, radius), middle);
        }
    }

    fn label(&mut self, index: usize, center: Point, (rx, ry): (f64, f64), angle: f64) {
        let Some(label) = self.series.labels.as_ref().and_then(|labels| labels.at(index)) else {
            return;
        };
        let value = self.series.values.get(index).copied().flatten().unwrap_or(0.0);
        if value == 0.0 {
            return;
        }
        // 값도 함께 적는 이름표라면 백분율 형식일 때만 백분율에 쓴다.
        let code = label
            .format
            .as_deref()
            .filter(|code| !label.value || code.contains('%'));
        let share = number::format(value.abs() / self.total, code.unwrap_or("0%"));
        let text = label_text(label, self.series, index, value, share.as_deref(), self.notes);
        let reach = match label.anchor {
            Some(LabelAnchor::Center) => 0.5,
            Some(LabelAnchor::InsideBase) => 0.25,
            Some(LabelAnchor::InsideEnd) => 0.8,
            _ => 1.0,
        };
        let mut spot = on_ellipse(center, rx * reach, ry * reach, angle);
        if reach == 1.0 && rx > 0.0 {
            let (sin, cos) = angle.to_radians().sin_cos();
            spot.x += sin * (self.pen.width(&text, &label.style) / 2.0 + 300.0);
            spot.y -= cos * (label.style.size * 0.6 + 250.0);
        }
        self.pen.text(
            &text,
            &label.style,
            spot.x,
            spot.y + MIDDLE * label.style.size,
            crate::pen::Align::Middle,
        );
    }
}

fn wedge(apex: Point, radius: f64, from: f64, to: f64, fill: Option<Ink>, line: Option<Stroke>, pen: &mut Pen) {
    if to <= from {
        return;
    }
    if to - from >= 360.0 - 1e-6 {
        pen.path(crate::pen::ellipse(apex, radius, radius), fill, line);
        return;
    }
    let mut segments = vec![
        Segment::Move(apex),
        Segment::Line(on_ellipse(apex, radius, radius, from)),
    ];
    segments.extend(arc(apex, radius, radius, from, to));
    segments.push(Segment::Close);
    pen.path(segments, fill, line);
}

/// 옆면은 조각마다 맨 위의 검정에서 맨 아래의 제 색까지 밝아진다.
#[allow(clippy::too_many_arguments)]
fn side(top: Point, rx: f64, ry: f64, thick: f64, from: f64, to: f64, paint: Paint, pen: &mut Pen) {
    let below = at(top.x, top.y + thick);
    let mut face = vec![Segment::Move(on_ellipse(top, rx, ry, from))];
    face.extend(arc(top, rx, ry, from, to));
    face.push(Segment::Line(on_ellipse(below, rx, ry, to)));
    face.extend(arc(below, rx, ry, to, from));
    face.push(Segment::Close);
    let dark = Paint {
        color: Color::BLACK,
        ..paint
    };
    let ink = Ink::Gradient {
        flow: Flow::Line {
            angle: 90.0,
            scaled: false,
        },
        stops: vec![(0.0, dark), (1.0, paint)],
    };
    pen.path(face, Some(ink), None);
}

/// `from`에서 원에 그은 두 접선 가운데 위(`side` -1)나 아래(1)의 접점
fn tangent(from: Point, center: Point, radius: f64, side: f64) -> Point {
    let (dx, dy) = (from.x - center.x, from.y - center.y);
    let distance = dx.hypot(dy);
    if distance <= radius {
        return at(center.x, center.y + side * radius);
    }
    let toward = dy.atan2(dx);
    let open = (radius / distance).acos();
    let points = [toward + open, toward - open].map(|a| at(center.x + radius * a.cos(), center.y + radius * a.sin()));
    if (points[0].y - points[1].y) * side > 0.0 {
        points[0]
    } else {
        points[1]
    }
}
