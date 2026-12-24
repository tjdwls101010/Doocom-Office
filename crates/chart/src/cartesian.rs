//! 축이 있는 차트: 막대·꺾은선·영역·분산형·주식형

use crate::frame::{EDGE, Frame, LINE, MIDDLE, PITCH, backdrop, rule};
use crate::model::*;
use crate::pen::{Align, Pen, at, open_path, rect_path, smooth_path, stacked_step, stroke};
use crate::render::{by_point, category, formatted, label_text, marker, point_fill, series_line};
use crate::scale::{Extent, Room, Scale, choose};
use crate::solid::{self, Box3};
use crate::theme;
use doocom_geom::color::Color;
use doocom_geom::drawing::*;

/// 3차원 축은 글을 이만큼 더 떼어 놓는다.
const SOLID_GAP: f64 = 250.0;
/// 항목 이름이 칸에 들지 않을 때 돌리는 각도
const TILT: f64 = 45.0;

/// 축이 놓인 자리와 값에서 자리로 가는 길
#[derive(Clone, Copy)]
struct Plane {
    area: Rect,
    horizontal: bool,
    /// 항목(분산형은 X) 방향을 뒤집는다.
    flip_category: bool,
    flip_value: bool,
}

impl Plane {
    /// `along`은 항목 방향, `up`은 값 방향의 위치(0~1)
    fn point(&self, along: f64, up: f64) -> Point {
        let along = if self.flip_category { 1.0 - along } else { along };
        let up = if self.flip_value { 1.0 - up } else { up };
        let Rect { x, y, width, height } = self.area;
        if self.horizontal {
            at(x + up * width, y + (1.0 - along) * height)
        } else {
            at(x + along * width, y + (1.0 - up) * height)
        }
    }

    fn span(&self, along: (f64, f64), up: (f64, f64)) -> Rect {
        let (a, b) = (self.point(along.0, up.0), self.point(along.1, up.1));
        Rect {
            x: a.x.min(b.x),
            y: a.y.min(b.y),
            width: (a.x - b.x).abs(),
            height: (a.y - b.y).abs(),
        }
    }
}

/// 계열마다 항목마다 값 축에서 차지하는 구간(바닥, 끝)
type Spans = Vec<Vec<Option<(f64, f64)>>>;

fn spans(plot: &Plot, count: usize, blanks: Blanks) -> Spans {
    // 영역은 빈 값을 끊지 못하므로 `gap`이어도 0으로 본다.
    let filled = blanks == Blanks::Zero || plot.kind == Kind::Area;
    let value = |series: &Series, i: usize| {
        let own = series.values.get(i).copied().flatten();
        own.or(filled.then_some(0.0))
    };
    if plot.stacking == Stacking::None {
        return plot
            .series
            .iter()
            .map(|series| {
                (0..count)
                    .map(|i| value(series, i))
                    .map(|value| value.map(|value| (0.0, value)))
                    .collect()
            })
            .collect();
    }
    let totals: Vec<f64> = (0..count)
        .map(|i| {
            plot.series
                .iter()
                .filter_map(|series| value(series, i))
                .map(f64::abs)
                .sum()
        })
        .collect();
    // 막대는 양수와 음수를 따로 쌓고, 선과 영역은 그대로 더한다.
    let apart = matches!(plot.kind, Kind::Bar { .. });
    let mut sums = vec![(0.0, 0.0); count];
    plot.series
        .iter()
        .map(|series| {
            (0..count)
                .map(|i| {
                    let mut value = value(series, i)?;
                    if plot.stacking == Stacking::Percent {
                        value = if totals[i] > 0.0 { value / totals[i] } else { 0.0 };
                    }
                    let sum = if apart && value < 0.0 {
                        &mut sums[i].1
                    } else {
                        &mut sums[i].0
                    };
                    let from = *sum;
                    *sum += value;
                    Some((from, *sum))
                })
                .collect()
        })
        .collect()
}

fn extent(values: impl Iterator<Item = f64>) -> Extent {
    values.fold(
        Extent {
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        },
        |extent, value| Extent {
            min: extent.min.min(value),
            max: extent.max.max(value),
        },
    )
}

struct Stage<'a> {
    chart: &'a Chart,
    plots: Vec<(&'a Plot, Spans)>,
    count: usize,
    horizontal: bool,
    solid: bool,
    scatter: bool,
    names: Vec<String>,
    category: Option<&'a Axis>,
    value: &'a Axis,
    /// 오른쪽(가로 막대에서는 위쪽)에 놓는 둘째 값축과 그 번호
    second: Option<(usize, &'a Axis)>,
}

/// 정해진 자리와 눈금
struct Layout {
    plane: Plane,
    scale: Scale,
    second: Option<Scale>,
    /// 분산형의 가로 눈금
    across: Option<Scale>,
    box3: Option<Box3>,
    tilted: bool,
    /// 아래 글의 기준선
    baseline: f64,
    /// 축과 옆의 숫자 사이
    gap: Option<f64>,
}

pub fn draw(chart: &Chart, plots: &[&Plot], frame: &Frame, notes: &mut Notes, pen: &mut Pen) {
    let is_horizontal = |plot: &Plot| matches!(plot.kind, Kind::Bar { horizontal: true, .. });
    let horizontal = is_horizontal(plots[0]);
    let scatter = plots[0].kind == Kind::Scatter;
    let mut kept: Vec<&Plot> = Vec::new();
    for &plot in plots {
        if is_horizontal(plot) != horizontal || (plot.kind == Kind::Scatter) != scatter {
            notes.add("섞인 차트", "축의 방향이 다른 종류를 빼고 그렸다");
        } else {
            kept.push(plot);
        }
    }
    let Some(first) = kept.iter().find_map(|plot| plot.value_axis) else {
        return;
    };
    let mut second = None;
    for &plot in &kept {
        if let Some(index) = plot.value_axis.filter(|index| *index != first) {
            if second.is_some_and(|known| known != index) {
                notes.add("셋째 값축", "그리지 않는다");
            } else {
                second = Some(index);
            }
        }
    }
    let Some(value) = chart.axes.get(first) else { return };
    let count = kept
        .iter()
        .flat_map(|plot| &plot.series)
        .map(|series| series.values.len().max(series.categories.len()))
        .max()
        .unwrap_or(0);
    let named = kept
        .iter()
        .find(|plot| plot.series.iter().any(|series| !series.categories.is_empty()))
        .unwrap_or(&kept[0]);
    let stage = Stage {
        chart,
        count,
        horizontal,
        solid: kept
            .iter()
            .any(|plot| matches!(plot.kind, Kind::Bar { solid: true, .. })),
        scatter,
        names: (0..count).map(|i| category(named, i).replace('\n', " ")).collect(),
        category: kept
            .iter()
            .find_map(|plot| plot.category_axis)
            .and_then(|index| chart.axes.get(index)),
        value,
        second: second.and_then(|index| Some((index, chart.axes.get(index)?))),
        plots: kept
            .into_iter()
            .map(|plot| (plot, spans(plot, count, chart.blanks)))
            .collect(),
    };
    if count == 0 {
        notes.add("값", "그릴 값이 없다");
    }
    stage.draw(frame, notes, pen);
}

impl Stage<'_> {
    fn draw(&self, frame: &Frame, notes: &mut Notes, pen: &mut Pen) {
        let layout = self.layout(frame, notes, pen);
        self.background(&layout, pen);
        // 한글은 축을 먼저 긋고 그 위에 계열을 그린다.
        self.axes(&layout, frame, notes, pen);
        let mut above = Vec::new();
        let drawn = |kind: &Kind| match kind {
            Kind::Area => 0,
            Kind::Bar { .. } => 1,
            _ => 2,
        };
        let mut order: Vec<&(&Plot, Spans)> = self.plots.iter().collect();
        order.sort_by_key(|(plot, _)| drawn(&plot.kind));
        for (plot, spans) in order {
            let scale = self.scale_of(plot, &layout);
            match &plot.kind {
                Kind::Bar { .. } => self.bars(plot, spans, scale, &layout, pen),
                Kind::Area => self.areas(plot, spans, scale, &layout, pen),
                Kind::Line { stock } => {
                    if let Some(stock) = stock {
                        self.stock(plot, stock, scale, &layout, pen);
                    }
                    self.lines(plot, spans, scale, &layout, pen);
                }
                _ => self.lines(plot, spans, scale, &layout, pen),
            }
            self.labels(plot, spans, scale, &layout, notes, &mut above, pen);
        }
        for (text, style, center, baseline, shape) in above {
            let width = pen.width(&text, &style);
            let plate = Rect {
                x: center - width / 2.0,
                y: baseline - style.size,
                width,
                height: LINE * style.size,
            };
            backdrop(&shape, plate, pen);
            pen.text(&text, &style, center, baseline, Align::Middle);
        }
    }

    fn scale_of<'l>(&self, plot: &Plot, layout: &'l Layout) -> &'l Scale {
        match (&self.second, &layout.second) {
            (Some((index, _)), Some(scale)) if plot.value_axis == Some(*index) => scale,
            _ => &layout.scale,
        }
    }

    /// 이 묶음의 자리. 둘째 값축은 제 방향으로 뒤집힌다.
    fn plane_of(&self, plot: &Plot, layout: &Layout) -> Plane {
        match self.second {
            Some((index, axis)) if plot.value_axis == Some(index) => Plane {
                flip_value: axis.reversed,
                ..layout.plane
            },
            _ => layout.plane,
        }
    }

    /// 이름표의 값도 값축의 표시 단위로 나눈다.
    fn unit_of(&self, plot: &Plot) -> f64 {
        let axis = plot.value_axis.and_then(|index| self.chart.axes.get(index));
        axis.map_or(1.0, |axis| axis.unit)
    }

    fn tick_text(&self, axis: &Axis, value: f64, notes: &mut Notes) -> String {
        formatted(value / axis.unit, &axis.format, notes)
    }

    fn widest_tick(&self, axis: &Axis, scale: &Scale, notes: &mut Notes, pen: &Pen) -> f64 {
        scale
            .ticks()
            .into_iter()
            .map(|value| pen.width(&self.tick_text(axis, value, notes), &axis.style))
            .fold(0.0, f64::max)
    }

    fn room(&self, second: Option<usize>) -> Room {
        let mut mine = self.plots.iter().map(|(plot, _)| *plot).filter(|plot| match second {
            Some(index) => plot.value_axis == Some(index),
            None => self.second.is_none_or(|(index, _)| plot.value_axis != Some(index)),
        });
        let stacking = mine.next().map_or(Stacking::None, |plot| plot.stacking);
        match stacking {
            Stacking::Percent => Room::Tight,
            Stacking::Stacked if self.solid && !self.horizontal => Room::ExtraStep,
            _ if self.solid => Room::Tight,
            // 한글이 쌓은 막대를 0이 아닌 곳에서 자른 문서도 자르지 않은 문서도 없어 뜻을 지키는 쪽을 쓴다.
            Stacking::Stacked => Room::FromZero,
            _ => Room::Margin,
        }
    }

    fn extent(&self, second: Option<usize>) -> Extent {
        extent(
            self.plots
                .iter()
                .filter(|(plot, _)| match second {
                    Some(index) => plot.value_axis == Some(index),
                    None => self.second.is_none_or(|(index, _)| plot.value_axis != Some(index)),
                })
                .flat_map(|(_, spans)| spans.iter().flatten().flatten())
                .map(|(_, end)| *end),
        )
    }

    fn labelled(axis: Option<&Axis>) -> bool {
        axis.is_some_and(|axis| !axis.deleted && axis.labels != LabelPlace::None)
    }

    fn layout(&self, frame: &Frame, notes: &mut Notes, pen: &Pen) -> Layout {
        if let Some(section) = frame.section {
            return self.layout_in(section, notes, pen);
        }
        let mut quiet = Notes::default();
        let value_size = self.value.style.size;
        let (side_axis, floor_axis) = if self.horizontal {
            (self.category, Some(self.value))
        } else {
            (Some(self.value), self.category)
        };
        let side_labels = Self::labelled(side_axis);
        let half_label = if side_labels && !self.horizontal {
            300.0 + 0.583 * value_size
        } else if self.horizontal {
            0.0
        } else {
            300.0
        };
        let mut top = 570.0 + frame.top + half_label;
        let floor_size = floor_axis.map_or(1000.0, |axis| axis.style.size);
        let floor_labels = Self::labelled(floor_axis);
        let value_below = self.horizontal || self.scatter;
        let baseline = frame.height - frame.label_rise(floor_size);
        let mut bottom = if floor_labels {
            baseline - 1.7475 * floor_size - if value_below { 234.0 } else { 331.0 }
        } else {
            frame.height - frame.bare_rise() - half_label
        };
        let mut left = frame.left;
        let title_room = |title: &Option<Title>, notes: &mut Notes| {
            title.as_ref().map_or(0.0, |title| {
                notes.add("축 제목", "한글에서 놓이는 자리를 확인하지 못했다");
                LINE * title.style.size + 400.0
            })
        };
        if let Some(axis) = side_axis.filter(|axis| !axis.deleted) {
            left += title_room(&axis.title, notes);
        }
        if let Some(axis) = floor_axis.filter(|axis| !axis.deleted) {
            bottom -= title_room(&axis.title, notes);
        }
        let second_axis = self.second.map(|(_, axis)| axis).filter(|axis| !axis.deleted);
        let second_title = second_axis.map_or(0.0, |axis| title_room(&axis.title, notes));
        if self.horizontal && self.second.is_some() {
            top += 1.7475 * value_size + 300.0 + second_title;
        }
        bottom = bottom.max(top + 1.0);

        let margin = self.room(None);
        let steps_down = |scale: &Scale, length: f64, size: f64| {
            // 3차원은 다섯 칸을 넘지 않는 대신 글줄이 겹치기 직전까지 촘촘해진다.
            let most = if self.solid {
                (length / (PITCH * size)).floor().clamp(2.0, 5.0)
            } else {
                (length / (PITCH * 1.5 * size)).floor().clamp(3.0, 10.0)
            };
            scale.intervals() <= most + 1e-6
        };
        let edge = |labelled: bool| if labelled { EDGE } else { 300.0 };
        // 가로로 놓인 값축은 숫자가 겹치지 않는 가장 작은 단위를 쓴다. 숫자의 폭이 단위에 따라 달라 함께 정한다.
        let across = |axis: &Axis, extent: Extent, left: f64, room: Room, quiet: &mut Notes| {
            let quiet = std::cell::RefCell::new(quiet);
            let most = if self.solid { 7.0 } else { 10.0 };
            choose(extent, axis.fixed, room, |scale| {
                let widest = if scale.intervals() <= most + 1e-6 {
                    self.widest_tick(axis, scale, *quiet.borrow_mut(), pen)
                } else {
                    return false;
                };
                let length = frame.right - 911.0 - widest / 2.0 - left;
                length / scale.intervals() >= 1.25 * widest
            })
        };

        if self.horizontal {
            let widest = self
                .names
                .iter()
                .map(|name| self.side_width(name, pen))
                .fold(0.0, f64::max);
            left += edge(side_labels);
            if side_labels {
                let size = side_axis.map_or(1000.0, |axis| axis.style.size);
                left += widest + 850.0 + 0.239 * size;
            }
            let scale = across(self.value, self.extent(None), left, margin, &mut quiet);
            let widest = self.widest_tick(self.value, &scale, notes, pen);
            let right = (frame.right - 911.0 - widest / 2.0).max(left + 1.0);
            let area = Rect {
                x: left,
                y: top,
                width: right - left,
                height: bottom - top,
            };
            let second = self
                .second
                .map(|(index, axis)| across(axis, self.extent(Some(index)), left, self.room(Some(index)), &mut quiet));
            return self.settle(area, scale, second, None, false, baseline);
        }

        let mut tilted = false;
        let mut result = None;
        // 항목 이름을 돌리면 그림 영역이 낮아져 눈금이 바뀔 수 있으므로 한 번 더 정한다.
        for _ in 0..2 {
            let height = bottom - top;
            let scale = choose(self.extent(None), self.value.fixed, margin, |scale| {
                steps_down(scale, height, value_size)
            });
            let mut start = left + edge(side_labels);
            if side_labels {
                start += self.widest_tick(self.value, &scale, notes, pen) + 741.0 + 0.239 * value_size;
            }
            let mut end = frame.right - 646.0 - second_title;
            let second = self.second.map(|(index, axis)| {
                let scale = choose(self.extent(Some(index)), axis.fixed, self.room(Some(index)), |scale| {
                    steps_down(scale, height, axis.style.size)
                });
                if Self::labelled(Some(axis)) {
                    end -= self.widest_tick(axis, &scale, notes, pen) + 741.0 + 0.239 * axis.style.size;
                }
                scale
            });
            let mut flat = None;
            if let Some(axis) = self.category.filter(|_| self.scatter) {
                let extent = extent(
                    self.plots
                        .iter()
                        .flat_map(|(plot, _)| &plot.series)
                        .flat_map(|series| (0..series.values.len()).filter_map(|i| across_value(series, i))),
                );
                let scale = across(axis, extent, start, Room::Margin, &mut quiet);
                end = frame.right - 911.0 - self.widest_tick(axis, &scale, notes, pen) / 2.0;
                flat = Some(scale);
            }
            let area = Rect {
                x: start,
                y: top,
                width: (end - start).max(1.0),
                height,
            };
            let layout = self.settle(area, scale, second, flat, tilted, baseline);
            let band = layout.plane.area.width / self.count.max(1) as f64;
            let widest = pen.widest(self.names.iter().map(String::as_str), &self.floor_style());
            let upright = self
                .category
                .is_some_and(|axis| axis.style.rotation.is_some() || axis.style.stacked);
            let crowded =
                !self.scatter && floor_labels && !upright && self.names.len() > 1 && widest + 0.25 * floor_size > band;
            result = Some(layout);
            if !crowded || tilted {
                break;
            }
            tilted = true;
            let (sin, _) = TILT.to_radians().sin_cos();
            let extra = ((widest + 1.07 * floor_size) * sin - LINE * floor_size).max(0.0);
            bottom = (bottom - extra).max(top + 0.2 * (bottom - top));
        }
        match result {
            Some(layout) => layout,
            None => self.settle(
                Rect::default(),
                Scale {
                    min: 0.0,
                    max: 1.0,
                    step: 1.0,
                },
                None,
                None,
                false,
                0.0,
            ),
        }
    }

    /// 저장된 상자 안에 축의 글과 그림을 나눈다. 값은 한글이 옛 차트를 찍은 PDF 5개에서 쟀다.
    fn layout_in(&self, section: Rect, notes: &mut Notes, pen: &Pen) -> Layout {
        const GAP: f64 = 490.0;
        let steps = |axis: &Axis, extent: Extent| {
            choose(extent, axis.fixed, Room::Tight, |scale| scale.intervals() <= 5.0 + 1e-6)
        };
        let scale = steps(self.value, self.extent(None));
        let second = self.second.map(|(index, axis)| steps(axis, self.extent(Some(index))));
        let floor_size = self.floor_style().size;
        let value_size = self.value.style.size;
        let mut area = section;
        let cut_left = |area: &mut Rect, amount: f64| {
            area.x += amount;
            area.width -= amount;
        };
        let value_title = self.value.title.as_ref().filter(|_| !self.value.deleted);
        if self.horizontal {
            let widest = self
                .names
                .iter()
                .map(|name| self.side_width(name, pen))
                .fold(0.0, f64::max);
            if Self::labelled(self.category) {
                cut_left(&mut area, widest + GAP + 200.0);
            }
            if Self::labelled(Some(self.value)) {
                area.width -= self.widest_tick(self.value, &scale, notes, pen) / 2.0 + 200.0;
                area.height -= 1.25 * value_size + 1000.0;
            }
            area.y += 195.0;
            area.height -= 195.0;
        } else {
            if let Some(title) = value_title {
                cut_left(&mut area, 410.0 + pen.width(&title.text, &title.style) + 1000.0);
            }
            if Self::labelled(Some(self.value)) {
                cut_left(
                    &mut area,
                    self.widest_tick(self.value, &scale, notes, pen) + GAP + 150.0,
                );
                if self.chart.title.is_none() {
                    area.y += 0.65 * value_size + 300.0;
                    area.height -= 0.65 * value_size + 300.0;
                }
            }
            if let (Some((_, axis)), Some(scale)) = (self.second, &second)
                && Self::labelled(Some(axis))
            {
                area.width -= self.widest_tick(axis, scale, notes, pen) + GAP + 150.0;
            }
            if Self::labelled(self.category) {
                let band = area.width / self.count.max(1) as f64;
                let lines = self
                    .names
                    .iter()
                    .map(|name| wrap(name, band, &self.floor_style(), pen).len())
                    .max()
                    .unwrap_or(1);
                area.height -= 1395.0 + 500.0 + lines.saturating_sub(1) as f64 * PITCH * floor_size;
            }
        }
        area.width = area.width.max(1.0);
        area.height = area.height.max(1.0);
        let below = if self.horizontal { 1625.0 } else { 1395.0 };
        let mut layout = self.settle(area, scale, second, None, false, area.y + area.height + below);
        layout.gap = Some(GAP);
        layout
    }

    fn settle(
        &self,
        area: Rect,
        scale: Scale,
        second: Option<Scale>,
        across: Option<Scale>,
        tilted: bool,
        baseline: f64,
    ) -> Layout {
        let box3 = self
            .solid
            .then(|| solid::fit(area, self.solid_middle(area), self.count, self.horizontal));
        Layout {
            plane: Plane {
                area: box3.map_or(area, |box3| box3.front),
                horizontal: self.horizontal,
                flip_category: self.category.is_some_and(|axis| axis.reversed),
                flip_value: self.value.reversed,
            },
            scale,
            second,
            across,
            box3,
            tilted,
            baseline,
            gap: None,
        }
    }

    /// 숫자가 한 자리일 때 3차원 세로 막대의 가운데
    fn solid_middle(&self, area: Rect) -> f64 {
        let digit = EDGE + 947.0 + 0.789 * self.value.style.size;
        (digit.clamp(area.x - 1200.0, area.x + 206.0) + area.x + area.width) / 2.0
    }

    fn solid_gap(&self) -> f64 {
        if self.solid { SOLID_GAP } else { 0.0 }
    }

    fn floor_style(&self) -> TextStyle {
        self.category
            .map_or_else(|| self.chart.style.clone(), |axis| axis.style.clone())
    }

    fn side_width(&self, name: &str, pen: &Pen) -> f64 {
        let style = self.floor_style();
        if style.stacked {
            style.size
        } else {
            pen.width(name, &style)
        }
    }

    fn background(&self, layout: &Layout, pen: &mut Pen) {
        let area = layout.plane.area;
        if layout.box3.is_none() {
            backdrop(&self.chart.plot_area, area, pen);
        }
        let depth = layout.box3.map_or(at(0.0, 0.0), |box3| box3.depth);
        let mut grid = |line: &Line, from: Point, to: Point| {
            let Some(stroke) = stroke(line, rule().paint, rule().width) else {
                return;
            };
            let shift = |p: Point| at(p.x + depth.x, p.y + depth.y);
            let points = if layout.box3.is_some() {
                vec![from, shift(from), shift(to)]
            } else {
                vec![from, to]
            };
            pen.path(open_path(&points), None, Some(stroke));
        };
        let second = self
            .second
            .zip(layout.second.as_ref())
            .map(|((_, axis), scale)| (axis, scale));
        for (axis, scale) in second.into_iter().chain([(self.value, &layout.scale)]) {
            let Some(line) = axis.grid.as_ref() else { continue };
            let plane = Plane {
                flip_value: axis.reversed,
                ..layout.plane
            };
            for tick in scale.ticks() {
                let up = scale.position(tick);
                grid(line, plane.point(0.0, up), plane.point(1.0, up));
            }
        }
        if let Some(line) = self.category.and_then(|axis| axis.grid.as_ref()) {
            for along in self.category_ticks(layout) {
                grid(line, layout.plane.point(along, 0.0), layout.plane.point(along, 1.0));
            }
        }
        if layout.box3.is_some() {
            // 바닥의 오른쪽 모서리
            let corner = if self.horizontal {
                at(area.x, area.y + area.height)
            } else {
                at(area.x + area.width, area.y + area.height)
            };
            if let Some(line) = self
                .category
                .filter(|axis| !axis.deleted)
                .and_then(|axis| stroke(&axis.line, rule().paint, rule().width))
            {
                pen.line(corner, at(corner.x + depth.x, corner.y + depth.y), line);
            }
        }
    }

    fn category_ticks(&self, layout: &Layout) -> Vec<f64> {
        if let Some(scale) = &layout.across {
            return scale.ticks().iter().map(|tick| scale.position(*tick)).collect();
        }
        let count = if self.on_ticks() {
            self.count.saturating_sub(1)
        } else {
            self.count
        }
        .max(1);
        // 눈금이 점보다 촘촘해지면 건너뛴다.
        let skip = count.div_ceil(2000);
        let every = self.category.map_or(1, |axis| axis.tick_every).max(1);
        let ends = (every > 1 && count % every != 0).then_some(1.0);
        (0..=count)
            .step_by(skip.max(every))
            .map(|i| i as f64 / count as f64)
            .chain(ends)
            .collect()
    }

    fn on_ticks(&self) -> bool {
        self.value.on_ticks && !self.plots.iter().any(|(plot, _)| matches!(plot.kind, Kind::Bar { .. }))
    }

    /// 항목의 가운데
    fn middle(&self, index: usize) -> f64 {
        if self.on_ticks() {
            index as f64 / self.count.saturating_sub(1).max(1) as f64
        } else {
            (index as f64 + 0.5) / self.count.max(1) as f64
        }
    }

    /// 막대의 바닥이자 항목 축이 지나는 값
    fn base(&self, scale: &Scale) -> f64 {
        match self.category.map_or(Crossing::Zero, |axis| axis.crossing) {
            Crossing::Zero => 0.0_f64.clamp(scale.min, scale.max.max(scale.min)),
            Crossing::Min => scale.min,
            Crossing::Max => scale.max,
            Crossing::At(value) => value.clamp(scale.min, scale.max.max(scale.min)),
        }
    }

    fn bars(&self, plot: &Plot, spans: &Spans, scale: &Scale, layout: &Layout, pen: &mut Pen) {
        let Kind::Bar { gap, overlap, .. } = plot.kind else {
            return;
        };
        let plane = self.plane_of(plot, layout);
        let vary = by_point(plot);
        for index in 0..self.count {
            for (number, (series, spans)) in plot.series.iter().zip(spans).enumerate() {
                let Some((from, to)) = spans.get(index).copied().flatten() else {
                    continue;
                };
                let from = if plot.stacking == Stacking::None {
                    self.base(scale)
                } else {
                    from
                };
                let along = self.slot(plot, gap, overlap, number, index);
                let up = (scale.position(from), scale.position(to));
                let area = plane.span(along, up);
                let (fill, line) = point_fill(series, index, vary);
                if let Some(box3) = &layout.box3 {
                    if let Some(ink) = fill {
                        solid::bar(area, box3.depth, &ink, pen);
                    }
                    continue;
                }
                let line = match line.paint {
                    Choice::Is(paint) => stroke(&line, paint, 75.0),
                    _ => None,
                };
                pen.rect(area, fill, line);
            }
        }
    }

    /// 항목의 칸 안에서 계열이 차지하는 구간
    fn slot(&self, plot: &Plot, gap: f64, overlap: f64, number: usize, index: usize) -> (f64, f64) {
        let (number, slots) = if plot.stacking == Stacking::None {
            (number as f64, plot.series.len() as f64)
        } else {
            (0.0, 1.0)
        };
        let advance = 1.0 - overlap;
        let width = 1.0 / ((1.0 + (slots - 1.0) * advance) + gap);
        let start = gap / 2.0 * width + number * advance * width;
        let count = self.count.max(1) as f64;
        ((index as f64 + start) / count, (index as f64 + start + width) / count)
    }

    /// 범위 밖도 그대로 두는 위치. 넘치는 그림은 그림 영역으로 자른다.
    fn free(scale: &Scale, value: f64) -> f64 {
        ((value - scale.min) / (scale.max - scale.min)).clamp(-100.0, 100.0)
    }

    fn place(&self, series: &Series, index: usize, value: f64, scale: &Scale, layout: &Layout) -> Option<(f64, f64)> {
        let along = match &layout.across {
            Some(across) => Self::free(across, across_value(series, index)?),
            None => self.middle(index),
        };
        Some((along, Self::free(scale, value)))
    }

    fn lines(&self, plot: &Plot, spans: &Spans, scale: &Scale, layout: &Layout, pen: &mut Pen) {
        let plane = self.plane_of(plot, layout);
        for (series, spans) in plot.series.iter().zip(spans) {
            let places: Vec<Option<(f64, f64)>> = (0..series.values.len().max(spans.len()))
                .map(|index| {
                    let (_, value) = spans.get(index).copied().flatten()?;
                    self.place(series, index, value, scale, layout)
                })
                .collect();
            let outside = |v: f64| !(-1e-9..=1.0 + 1e-9).contains(&v);
            let clipped = places.iter().flatten().any(|(a, u)| outside(*a) || outside(*u));
            let line = series_line(series);
            let mut inner = Vec::new();
            if let Some(line) = &line {
                let mut run = Vec::new();
                let mut finish = |run: &mut Vec<Point>| {
                    if run.len() > 1 {
                        let segments = if series.smooth {
                            smooth_path(run)
                        } else {
                            open_path(run)
                        };
                        inner.push(Item::Path(Path {
                            segments,
                            fill: None,
                            rule: FillRule::NonZero,
                            stroke: Some(line.clone()),
                        }));
                    }
                    run.clear();
                };
                for place in &places {
                    match place {
                        Some((along, up)) => run.push(plane.point(*along, *up)),
                        None if self.chart.blanks == Blanks::Span => {}
                        None => finish(&mut run),
                    }
                }
                finish(&mut run);
            }
            if clipped {
                pen.group(rect_path(plane.area), inner);
            } else {
                pen.items.extend(inner);
            }
            if let Some((symbol, size, fill, outline)) = marker(plot, series) {
                for (along, up) in places.into_iter().flatten() {
                    if !outside(along) && !outside(up) {
                        pen.marker(symbol, plane.point(along, up), size, fill.clone(), outline.clone());
                    }
                }
            }
        }
    }

    fn areas(&self, plot: &Plot, spans: &Spans, scale: &Scale, layout: &Layout, pen: &mut Pen) {
        let plane = self.plane_of(plot, layout);
        // 쌓지 않은 영역은 뒤의 계열이 앞의 계열을 가리므로 번호 순서대로 겹친다.
        for (series, spans) in plot.series.iter().zip(spans) {
            let (mut upper, mut lower) = (Vec::new(), Vec::new());
            for (index, span) in spans.iter().enumerate() {
                let (from, to) = span.unwrap_or((0.0, 0.0));
                let from = if plot.stacking == Stacking::None {
                    self.base(scale)
                } else {
                    from
                };
                let along = self.middle(index);
                upper.push(plane.point(along, scale.position(to)));
                lower.push(plane.point(along, scale.position(from)));
            }
            if upper.len() < 2 {
                continue;
            }
            upper.extend(lower.into_iter().rev());
            let (fill, line) = point_fill(series, usize::MAX, false);
            let line = match line.paint {
                Choice::Is(paint) => stroke(&line, paint, 75.0),
                _ => None,
            };
            pen.polygon(&upper, fill, line);
        }
    }

    fn stock(&self, plot: &Plot, stock: &Stock, scale: &Scale, layout: &Layout, pen: &mut Pen) {
        let plane = self.plane_of(plot, layout);
        let ink = opaque(Color::BLACK);
        let value = |series: &Series, index: usize| series.values.get(index).copied().flatten();
        // 값이 하나도 없는 계열이 끼면 한글은 그 계열을 0으로 보고 몸통과 고저선을 0까지 내린다.
        let hollow = plot
            .series
            .iter()
            .any(|series| series.values.iter().flatten().next().is_none());
        for index in 0..self.count {
            let along = self.middle(index);
            if let Some(line) = stock.range.as_ref().and_then(|line| stroke(line, ink, 75.0)) {
                let mut range = extent(plot.series.iter().filter_map(|series| value(series, index)));
                if hollow {
                    range.min = range.min.min(0.0);
                }
                if range.min < range.max {
                    let (low, high) = (scale.position(range.min), scale.position(range.max));
                    pen.line(plane.point(along, low), plane.point(along, high), line);
                }
            }
            let (Some(body), Some(first), Some(last)) = (&stock.body, plot.series.first(), plot.series.last()) else {
                continue;
            };
            let close = if hollow { Some(0.0) } else { value(last, index) };
            let (Some(open), Some(close)) = (value(first, index), close) else {
                continue;
            };
            let half = 0.5 / (1.0 + body.gap) / self.count.max(1) as f64;
            let area = plane.span(
                (along - half, along + half),
                (scale.position(open), scale.position(close)),
            );
            let ((fill, line), default) = if close >= open {
                (&body.up, theme::WHITE)
            } else {
                (&body.down, theme::DOWN)
            };
            pen.rect(area, fill.or(opaque(default).into()), stroke(line, ink, 75.0));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn labels(
        &self,
        plot: &Plot,
        spans: &Spans,
        scale: &Scale,
        layout: &Layout,
        notes: &mut Notes,
        out: &mut Vec<(String, TextStyle, f64, f64, Shape)>,
        pen: &Pen,
    ) {
        let plane = self.plane_of(plot, layout);
        for (number, series) in plot.series.iter().enumerate() {
            let Some(labels) = &series.labels else { continue };
            for (index, span) in spans[number].iter().enumerate() {
                let (Some((from, to)), Some(label)) = (*span, labels.at(index)) else {
                    continue;
                };
                let Some(value) = series.values.get(index).copied().flatten() else {
                    continue;
                };
                let unit = self.unit_of(plot);
                let text = label_text(label, series, index, value / unit, None, notes);
                let size = label.style.size;
                let half = pen.width(&text, &label.style) / 2.0;
                let bar = match plot.kind {
                    Kind::Bar { gap, overlap, .. } => Some(self.slot(plot, gap, overlap, number, index)),
                    _ => None,
                };
                let spot = if let Some(slot) = bar {
                    let from = if plot.stacking == Stacking::None {
                        self.base(scale)
                    } else {
                        from
                    };
                    let (low, high) = (scale.position(from), scale.position(to));
                    let default = if plot.stacking == Stacking::None {
                        LabelAnchor::OutsideEnd
                    } else {
                        LabelAnchor::Center
                    };
                    let direction = if (to < from) != plane.flip_value { -1.0 } else { 1.0 };
                    let (up, push) = match label.anchor.unwrap_or(default) {
                        LabelAnchor::InsideBase => (low, 1.0),
                        LabelAnchor::InsideEnd => (high, -1.0),
                        LabelAnchor::OutsideEnd => (high, 1.0),
                        _ => ((low + high) / 2.0, 0.0),
                    };
                    let mut spot = plane.point((slot.0 + slot.1) / 2.0, up);
                    if self.horizontal {
                        spot.x += push * direction * (half + 0.3 * size);
                    } else {
                        spot.y -= push * direction * 1.25 * size;
                    }
                    if let Some(box3) = &layout.box3 {
                        spot.x += box3.depth.x * 0.3;
                        spot.y += box3.depth.y * 0.3;
                    }
                    spot
                } else {
                    let Some((along, up)) = self.place(series, index, to, scale, layout) else {
                        continue;
                    };
                    let mut spot = plane.point(along.clamp(0.0, 1.0), up.clamp(0.0, 1.0));
                    match label.anchor.unwrap_or(LabelAnchor::Right) {
                        LabelAnchor::Center => {}
                        LabelAnchor::Left => spot.x -= half + 0.5 * size,
                        LabelAnchor::Above => spot.y -= 1.25 * size,
                        LabelAnchor::Below => spot.y += 1.25 * size,
                        _ => spot.x += half + 0.5 * size,
                    }
                    spot
                };
                out.push((
                    text,
                    label.style.clone(),
                    spot.x,
                    spot.y + MIDDLE * size,
                    label.shape.clone(),
                ));
            }
        }
    }

    fn axes(&self, layout: &Layout, frame: &Frame, notes: &mut Notes, pen: &mut Pen) {
        let plane = &layout.plane;
        let crossing = |axis: &Axis, scale: &Scale| match axis.crossing {
            Crossing::Zero => scale.position(0.0),
            Crossing::Min => 0.0,
            Crossing::Max => 1.0,
            Crossing::At(value) => scale.position(value),
        };
        // 값축이 항목 축의 어디에 서는가. 항목 축에서는 그 번호의 항목이 시작하는 곳이다.
        let stand = match (&layout.across, self.value.crossing) {
            (Some(across), _) => crossing(self.value, across),
            (None, Crossing::Max) => 1.0,
            (None, Crossing::At(number)) => {
                let bands = if self.on_ticks() {
                    self.count.saturating_sub(1)
                } else {
                    self.count
                };
                ((number - 1.0) / bands.max(1) as f64).clamp(0.0, 1.0)
            }
            _ => 0.0,
        };
        self.value_axis(self.value, &layout.scale, stand, layout, notes, pen);
        if let (Some((_, axis)), Some(scale)) = (self.second, &layout.second) {
            self.value_axis(axis, scale, if stand > 0.5 { 0.0 } else { 1.0 }, layout, notes, pen);
            if let Some(title) = axis.title.as_ref().filter(|_| !axis.deleted) {
                self.second_title(title, axis, scale, layout, notes, pen);
            }
        }
        if let Some(axis) = self.category.filter(|axis| !axis.deleted) {
            let up = crossing(axis, &layout.scale);
            if let Some(line) = stroke(&axis.line, rule().paint, rule().width) {
                pen.line(plane.point(0.0, up), plane.point(1.0, up), line.clone());
                for along in self.category_ticks(layout) {
                    self.tick(axis, plane.point(along, up), !self.horizontal, 1.0, &line, pen);
                }
            }
            match &layout.across {
                Some(scale) => self.floor_numbers(axis, scale, *plane, layout.baseline, notes, pen),
                None if axis.labels != LabelPlace::None => self.names(axis, layout, pen),
                None => {}
            }
        }
        for (axis, below) in [(Some(self.value), self.horizontal), (self.category, !self.horizontal)] {
            let Some(title) = axis.filter(|axis| !axis.deleted).and_then(|axis| axis.title.as_ref()) else {
                continue;
            };
            let area = plane.area;
            let size = title.style.size;
            if layout.gap.is_some() && !below {
                // 옛 차트는 값축의 제목을 눕히지 않고 상자의 왼쪽에 적는다.
                let x = frame.section.map_or(0.0, |section| section.x) + 410.0;
                pen.text(
                    &title.text,
                    &title.style,
                    x,
                    area.y + area.height / 2.0 + MIDDLE * size,
                    Align::Start,
                );
                continue;
            }
            if below {
                let baseline = frame.height - frame.label_rise(size);
                let baseline = baseline.max(layout.baseline - LINE * size + size);
                pen.text(
                    &title.text,
                    &title.style,
                    area.x + area.width / 2.0,
                    baseline,
                    Align::Middle,
                );
            } else {
                let pivot = at(frame.left + EDGE + size, area.y + area.height / 2.0);
                let degrees = title.style.rotation.unwrap_or(270.0);
                pen.turned_text(&title.text, &title.style, pivot, degrees, 0.0, Align::Middle);
            }
        }
    }

    /// 둘째 값축의 제목. 숫자의 바깥쪽에 놓는다.
    fn second_title(
        &self,
        title: &Title,
        axis: &Axis,
        scale: &Scale,
        layout: &Layout,
        notes: &mut Notes,
        pen: &mut Pen,
    ) {
        if layout.gap.is_some() {
            notes.add("둘째 값축의 제목", "옛 차트에서는 적지 않는다");
            return;
        }
        let area = layout.plane.area;
        let size = title.style.size;
        if self.horizontal {
            let baseline = area.y - 700.0 - LINE * axis.style.size - 200.0;
            pen.text(
                &title.text,
                &title.style,
                area.x + area.width / 2.0,
                baseline,
                Align::Middle,
            );
            return;
        }
        let numbers = if Self::labelled(Some(axis)) {
            self.widest_tick(axis, scale, notes, pen) + 741.0 + 0.239 * axis.style.size
        } else {
            0.0
        };
        let pivot = at(area.x + area.width + numbers + 200.0 + size, area.y + area.height / 2.0);
        let degrees = title.style.rotation.unwrap_or(270.0);
        pen.turned_text(&title.text, &title.style, pivot, degrees, 0.0, Align::Middle);
    }

    /// `out`은 눈금이 나가는 쪽(아래나 왼쪽이 1)
    fn tick(&self, axis: &Axis, from: Point, down: bool, out: f64, line: &Stroke, pen: &mut Pen) {
        let length = axis.tick_length;
        let (inward, outward) = match axis.ticks {
            Ticks::None => return,
            Ticks::Out => (0.0, length),
            Ticks::In => (length, 0.0),
            Ticks::Cross => (length, length),
        };
        let shift = |length: f64| {
            if down {
                at(from.x, from.y + length * out)
            } else {
                at(from.x - length * out, from.y)
            }
        };
        pen.line(shift(-inward), shift(outward), line.clone());
    }

    fn value_axis(&self, axis: &Axis, scale: &Scale, stand: f64, layout: &Layout, notes: &mut Notes, pen: &mut Pen) {
        if axis.deleted {
            return;
        }
        let plane = Plane {
            flip_value: axis.reversed,
            ..layout.plane
        };
        let near = plane.point(stand, 0.0);
        // 축이 항목의 끝(뒤집혔으면 처음)에 서면 숫자는 그림의 바깥인 오른쪽이나 위에 온다.
        let far_side = if plane.flip_category {
            stand <= 0.0
        } else {
            stand >= 1.0
        };
        let out = if far_side { -1.0 } else { 1.0 };
        if let Some(line) = stroke(&axis.line, rule().paint, rule().width) {
            pen.line(near, plane.point(stand, 1.0), line.clone());
            for tick in scale.ticks() {
                let from = plane.point(stand, scale.position(tick));
                self.tick(axis, from, self.horizontal, out, &line, pen);
            }
        }
        if axis.labels == LabelPlace::None {
            return;
        }
        if self.horizontal {
            if far_side {
                for tick in scale.ticks() {
                    let x = plane.point(stand, scale.position(tick)).x;
                    let text = self.tick_text(axis, tick, notes);
                    pen.text(&text, &axis.style, x, near.y - 700.0, Align::Middle);
                }
            } else {
                self.floor_numbers(axis, scale, plane, layout.baseline, notes, pen);
            }
            return;
        }
        let size = axis.style.size;
        let gap = layout.gap.unwrap_or(741.0 + 0.239 * size + self.solid_gap());
        let ticks = scale.ticks();
        let pitch = plane.area.height / scale.intervals().max(1.0);
        let skip = (PITCH * size / pitch).ceil().clamp(1.0, 1e4) as usize;
        for tick in ticks.into_iter().step_by(skip) {
            let y = plane.point(stand, scale.position(tick)).y + MIDDLE * size;
            let text = self.tick_text(axis, tick, notes);
            let right = match axis.labels {
                LabelPlace::High => !far_side,
                _ => far_side,
            };
            if right {
                let x = near.x.max(plane.area.x + plane.area.width) + gap;
                pen.text(&text, &axis.style, x, y, Align::Start);
            } else {
                let x = if axis.labels == LabelPlace::Low {
                    plane.area.x
                } else {
                    near.x
                };
                pen.text(&text, &axis.style, x - gap, y, Align::End);
            }
        }
    }

    /// 아래에 가로로 늘어놓는 숫자. 문서가 정한 단위가 촘촘해 겹치면 몇 개씩 건너뛴다.
    fn floor_numbers(&self, axis: &Axis, scale: &Scale, plane: Plane, baseline: f64, notes: &mut Notes, pen: &mut Pen) {
        if axis.labels == LabelPlace::None {
            return;
        }
        let pitch = plane.area.width / scale.intervals().max(1.0);
        let widest = self.widest_tick(axis, scale, notes, pen);
        let skip = (widest / pitch).ceil().clamp(1.0, 1e4) as usize;
        for tick in scale.ticks().into_iter().step_by(skip) {
            let up = scale.position(tick);
            let x = if self.horizontal {
                plane.point(0.0, up).x
            } else {
                plane.point(up, 0.0).x
            };
            let text = self.tick_text(axis, tick, notes);
            pen.text(&text, &axis.style, x, baseline, Align::Middle);
        }
    }

    fn names(&self, axis: &Axis, layout: &Layout, pen: &mut Pen) {
        let style = &axis.style;
        let size = style.size;
        let area = layout.plane.area;
        let count = self.count.max(1) as f64;
        let longest = self.names.iter().map(|name| name.chars().count()).max().unwrap_or(0) as f64;
        // 글이 겹치면 몇 칸씩 건너뛴다.
        let (pitch, needed) = if self.horizontal {
            let needed = if style.stacked {
                longest * stacked_step(style)
            } else {
                LINE * size
            };
            (area.height / count, needed)
        } else if layout.tilted {
            (area.width / count, LINE * size / TILT.to_radians().sin())
        } else {
            // 세우거나 돌린 이름은 글줄의 높이만큼, 바로 적은 이름은 (폭이 칸에 드는 것을 보았으므로) 자리를 따지지 않는다.
            let turned = style.rotation.map(|degrees| degrees.to_radians().sin().abs().max(0.2));
            let needed = match turned {
                _ if style.stacked => LINE * size,
                Some(sin) => LINE * size / sin,
                None => 0.0,
            };
            (area.width / count, needed)
        };
        let skip = axis
            .label_skip
            .unwrap_or(1)
            .max((needed / pitch.max(1e-6)).ceil().clamp(1.0, 1e6) as usize);
        for (index, name) in self.names.iter().enumerate().step_by(skip) {
            let spot = layout.plane.point(self.middle(index), 0.0);
            if self.horizontal {
                let x = area.x - layout.gap.unwrap_or(850.0 + 0.239 * size + self.solid_gap());
                if style.stacked {
                    let top = spot.y - name.chars().count() as f64 * stacked_step(style) / 2.0;
                    pen.stacked_text(name, style, x - size / 2.0, top);
                } else {
                    pen.text(name, style, x, spot.y + MIDDLE * size, Align::End);
                }
                continue;
            }
            // 축이 그림 영역 가운데를 지나도(음수가 있을 때) 이름은 축 옆에 붙는다.
            let base = layout.scale.position(self.base(&layout.scale));
            let rise = if axis.labels == LabelPlace::NextTo {
                spot.y - layout.plane.point(0.0, base).y
            } else {
                0.0
            };
            let baseline = if axis.labels == LabelPlace::High {
                area.y - 700.0
            } else {
                layout.baseline - rise
            };
            let top = area.y + area.height - rise + 331.0 + 0.7475 * size;
            if layout.tilted {
                // 이름의 가운데 줄이 눈금 아래의 한 점을 향하고, 끝은 그 점에서 조금 떨어진다.
                let (sin, cos) = TILT.to_radians().sin_cos();
                let away = 0.78 * size;
                let pivot = at(spot.x - away * cos, top + away * sin);
                pen.turned_text(name, style, pivot, 360.0 - TILT, MIDDLE * size, Align::End);
            } else if style.stacked {
                pen.stacked_text(name, style, spot.x, top);
            } else if let Some(degrees) = style.rotation {
                let align = if degrees.rem_euclid(360.0) > 180.0 {
                    Align::End
                } else {
                    Align::Start
                };
                pen.turned_text(name, style, at(spot.x, top), degrees, 0.36 * size, align);
            } else if layout.gap.is_some() {
                let lines = wrap(name, area.width / count, style, pen);
                for (i, line) in lines.iter().enumerate() {
                    pen.text(line, style, spot.x, baseline + i as f64 * PITCH * size, Align::Middle);
                }
            } else {
                pen.text(name, style, spot.x, baseline, Align::Middle);
            }
        }
    }
}

/// 칸보다 넓은 이름은 낱말마다 줄을 바꾼다. 두 낱말이 한 줄에 들어도 나눈다. 옛 차트만 그렇게 한다.
fn wrap(name: &str, band: f64, style: &TextStyle, pen: &Pen) -> Vec<String> {
    if pen.width(name, style) <= band {
        return vec![name.to_owned()];
    }
    name.split_whitespace().map(str::to_owned).collect()
}

/// `room`을 넘지 않게 낱말 사이에서 줄을 바꾼다. 한 낱말이 넘치면 그대로 둔다.
pub fn fold(text: &str, room: f64, style: &TextStyle, pen: &Pen) -> Vec<String> {
    let mut lines: Vec<String> = vec![String::new()];
    let (space, mut used) = (pen.width(" ", style), 0.0);
    for word in text.split_whitespace() {
        let width = pen.width(word, style);
        let Some(line) = lines.last_mut() else { break };
        if line.is_empty() {
            line.push_str(word);
            used = width;
        } else if used + space + width <= room {
            line.push(' ');
            line.push_str(word);
            used += space + width;
        } else {
            lines.push(word.to_owned());
            used = width;
        }
    }
    lines
}

/// 분산형의 가로 값. X가 없으면 1부터 번호를 매긴다.
fn across_value(series: &Series, index: usize) -> Option<f64> {
    if series.x.iter().flatten().next().is_none() {
        Some((index + 1) as f64)
    } else {
        series.x.get(index).copied().flatten()
    }
}
