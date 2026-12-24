//! DrawingML 차트(ECMA-376 Part 1의 21.2)를 안쪽 모델로 읽는다. 이 형식의 이름은 이 파일 밖으로 나가지 않는다.

use crate::ChartError;
use crate::ink::{self, Flow, Ink};
use crate::model::*;
use crate::number;
use crate::scale::Fixed;
use crate::theme;
use crate::xml::{self, Node};
use doocom_geom::color::Color;
use doocom_geom::drawing::Paint;

/// 축 밖으로 나온 눈금의 길이
const TICK: f64 = 336.0;
const EMU_PER_UNIT: f64 = 127.0;
const MAX_SERIES: usize = 1024;
const MAX_POINTS: usize = 200_000;
/// 계열의 수와 가장 긴 계열의 길이를 곱한 값. 값이 거의 빈 계열을 늘어놓아 표를 부풀리는 입력을 막는다.
const MAX_CELLS: usize = 1_000_000;
/// 막대마다 베껴 쓰는 그러데이션의 색이 너무 많아지지 않게 막는다.
const MAX_STOPS: usize = 64;
/// 테마 글꼴(`+mn-ea` 따위)을 적은 차트를 한글은 이 글꼴로 그린다.
const THEME_FONT: &str = "함초롬돋움";

pub fn read(bytes: &[u8]) -> Result<Chart, ChartError> {
    let root = xml::parse(bytes)?;
    if root.name != "chartSpace" {
        return Err(ChartError::UnknownFormat);
    }
    let body = root
        .child("chart")
        .ok_or_else(|| ChartError::Malformed("chart 요소가 없다".into()))?;
    let area = body
        .child("plotArea")
        .ok_or_else(|| ChartError::Malformed("plotArea 요소가 없다".into()))?;
    let mut reader = Reader {
        notes: Notes::default(),
        points: 0,
        series: 0,
    };
    let style = reader.text_style(root.child("txPr"), &default_style());
    let axis_nodes: Vec<&Node> = area
        .children
        .iter()
        .filter(|node| matches!(node.name.as_str(), "catAx" | "dateAx" | "valAx" | "serAx"))
        .collect();
    let mut axes: Vec<Axis> = axis_nodes.iter().map(|node| reader.axis(node, &style)).collect();
    let mut plots = Vec::new();
    let mut unsupported = Vec::new();
    for node in area.children.iter().filter(|node| node.name.ends_with("Chart")) {
        match reader.plot(node, &axis_nodes, &style)? {
            Some(plot) => plots.push(plot),
            None => unsupported.push(node.name.clone()),
        }
    }
    if plots.is_empty() {
        return Err(if unsupported.is_empty() {
            ChartError::Malformed("그림 영역에 차트가 없다".into())
        } else {
            ChartError::UnsupportedKind(unsupported.join(", "))
        });
    }
    for name in unsupported {
        reader.notes.add(&name, "그릴 줄 모르는 종류라 뺐다");
    }
    for (index, (axis, node)) in axes.iter_mut().zip(&axis_nodes).enumerate() {
        if let Some(format) = linked_format(node, index, &plots) {
            axis.format = format;
        }
    }
    if root.flag("date1904") == Some(true) {
        reader
            .notes
            .add("date1904", "1904년부터 세는 날짜를 1900년부터 세는 것으로 적었다");
    }
    let solid = plots
        .iter()
        .any(|plot| matches!(plot.kind, Kind::Bar { solid: true, .. } | Kind::Pie { solid: true, .. }));
    if let Some(view) = body.child("view3D").filter(|_| solid) {
        reader.check_view(view);
    }
    if area.child("dTable").is_some() {
        reader.notes.add("dTable", "데이터 표를 그리지 않는다");
    }
    for (owner, node) in [
        ("plotArea", Some(area)),
        ("legend", body.child("legend")),
        ("title", body.child("title")),
    ] {
        if node.and_then(|node| node.path(&["layout", "manualLayout"])).is_some() {
            reader.notes.add(
                &format!("{owner}/manualLayout"),
                "손으로 옮긴 자리 대신 자동 배치를 쓴다",
            );
        }
    }
    let title = body.child("title").map(|node| {
        // 제목을 비워 두면 계열이 하나인 차트와 원형은 첫 계열의 이름을, 나머지는 "차트 제목"을 적는다.
        let first = &plots[0];
        let single = matches!(first.kind, Kind::Pie { .. } | Kind::Split { .. })
            || plots.iter().map(|plot| plot.series.len()).sum::<usize>() == 1;
        let automatic = first
            .series
            .first()
            .filter(|series| single && !series.name.is_empty())
            .map_or("차트 제목", |series| series.name.as_str());
        reader.title(node, automatic, &style)
    });
    let legend = body.child("legend").map(|node| reader.legend(node, &style));
    let frame = reader.shape(root.child("spPr"), "chartSpace");
    let plot_area = reader.shape(area.child("spPr"), "plotArea");
    if root.flag("roundedCorners") == Some(true) {
        reader.notes.add("roundedCorners", "모서리를 둥글리지 않는다");
    }
    Ok(Chart {
        stored: None,
        title,
        legend,
        plots,
        axes,
        style,
        frame,
        plot_area,
        blanks: match body.value("dispBlanksAs") {
            Some("zero") => Blanks::Zero,
            Some("span") => Blanks::Span,
            _ => Blanks::Gap,
        },
        notes: reader.notes,
    })
}

fn default_style() -> TextStyle {
    TextStyle {
        font: THEME_FONT.into(),
        latin: THEME_FONT.into(),
        size: 1000.0,
        bold: false,
        italic: false,
        paint: opaque(Color::BLACK),
        stacked: false,
        rotation: None,
    }
}

struct Reader {
    notes: Notes,
    points: usize,
    series: usize,
}

impl Reader {
    fn plot(&mut self, node: &Node, axes: &[&Node], style: &TextStyle) -> Result<Option<Plot>, ChartError> {
        let gap = node.number("gapWidth").unwrap_or(150.0).clamp(0.0, 500.0) / 100.0;
        let kind = match node.name.as_str() {
            "barChart" | "bar3DChart" => {
                let solid = node.name == "bar3DChart";
                if solid && node.value("grouping") == Some("standard") {
                    return Ok(None);
                }
                if solid && !matches!(node.value("shape"), None | Some("box")) {
                    self.notes.add("shape", "원기둥·원뿔·각뿔 막대를 상자로 그렸다");
                }
                if solid && node.number("gapDepth").is_some_and(|depth| depth != 150.0) {
                    self.notes.add("gapDepth", "깊이 간격을 150%로 그렸다");
                }
                Kind::Bar {
                    horizontal: node.value("barDir") == Some("bar"),
                    gap,
                    overlap: node.number("overlap").unwrap_or(0.0).clamp(-100.0, 100.0) / 100.0,
                    solid,
                }
            }
            "lineChart" => Kind::Line { stock: None },
            "stockChart" => Kind::Line {
                stock: Some(self.stock(node)),
            },
            "areaChart" => {
                self.notes.add("areaChart", "한글이 그린 것과 견주지 못했다");
                Kind::Area
            }
            "scatterChart" => Kind::Scatter,
            "pieChart" | "pie3DChart" => Kind::Pie {
                start: node.number("firstSliceAng").unwrap_or(0.0).rem_euclid(360.0),
                solid: node.name == "pie3DChart",
            },
            "ofPieChart" => {
                if !matches!(node.value("splitType"), None | Some("auto" | "pos")) {
                    self.notes.add("splitType", "조각을 값이 아니라 자동 규칙으로 나눴다");
                }
                Kind::Split {
                    bar: node.value("ofPieType") == Some("bar"),
                    gap,
                    size: node.number("secondPieSize").unwrap_or(75.0).clamp(5.0, 200.0) / 100.0,
                    moved: (node.value("splitType") == Some("pos"))
                        .then(|| node.number("splitPos"))
                        .flatten()
                        .map(|count| count.clamp(0.0, 1e6) as usize),
                    connector: node
                        .child("serLines")
                        .map(|lines| self.line(lines.child("spPr"), "serLines")),
                }
            }
            _ => return Ok(None),
        };
        for name in ["dropLines", "trendline", "errBars"] {
            if node.child(name).is_some() || node.all("ser").any(|series| series.child(name).is_some()) {
                self.notes.add(name, "그리지 않는다");
            }
        }
        if node.name == "lineChart" {
            for name in ["hiLowLines", "upDownBars"] {
                if node.child(name).is_some() {
                    self.notes.add(name, "꺾은선형에서는 그리지 않는다");
                }
            }
        }
        if node.name == "barChart" && node.child("serLines").is_some() {
            self.notes.add("serLines", "누적 막대를 잇는 선을 그리지 않는다");
        }
        let group_labels = node
            .child("dLbls")
            .filter(|labels| labels.flag("delete") != Some(true))
            .map(|labels| self.label(labels, None, style));
        let (category_axis, value_axis) = axes_of(node, axes, kind == Kind::Scatter);
        // 항목 축이 형식을 데이터에 맡기지 않았으면 항목의 수를 그 형식으로 적는다.
        let category_format = category_axis
            .and_then(|index| axes[index].child("numFmt"))
            .filter(|format| !is_linked(format))
            .and_then(|format| format.attribute("formatCode"));
        let lineless = kind == Kind::Line { stock: None } && node.flag("marker") != Some(true);
        let mut nodes: Vec<&Node> = node.all("ser").collect();
        nodes.sort_by_key(|series| series.number("order").unwrap_or(0.0) as i64);
        let mut series = Vec::new();
        for child in nodes {
            let mut one = self.one_series(child, group_labels.as_ref(), category_format, style)?;
            // 꺾은선형의 `marker`가 꺼져 있으면 계열이 따로 정하지 않은 표식은 없다.
            if lineless && one.marker.symbol == Choice::Auto {
                one.marker.symbol = Choice::None;
            }
            series.push(one);
        }
        let longest = series
            .iter()
            .map(|series| series.values.len().max(series.categories.len()))
            .max();
        if longest.unwrap_or(0).saturating_mul(series.len()) > MAX_CELLS {
            return Err(ChartError::TooLarge("계열과 항목의 수"));
        }
        let round = matches!(kind, Kind::Pie { .. } | Kind::Split { .. });
        if !round && value_axis.is_none() {
            return Err(ChartError::Malformed(format!("{}가 가리키는 값축이 없다", node.name)));
        }
        Ok(Some(Plot {
            kind,
            stacking: match node.value("grouping") {
                Some("stacked") => Stacking::Stacked,
                Some("percentStacked") => Stacking::Percent,
                _ => Stacking::None,
            },
            vary: node.flag("varyColors").unwrap_or(round),
            series,
            category_axis,
            value_axis,
        }))
    }

    fn stock(&mut self, node: &Node) -> Stock {
        Stock {
            range: node
                .child("hiLowLines")
                .map(|lines| self.line(lines.child("spPr"), "hiLowLines")),
            body: node.child("upDownBars").map(|bars| {
                let mut one = |name: &str| {
                    let shape = self.shape(bars.child(name).and_then(|bar| bar.child("spPr")), name);
                    (shape.fill, shape.line)
                };
                Body {
                    up: one("upBars"),
                    down: one("downBars"),
                    gap: bars.number("gapWidth").unwrap_or(150.0).clamp(0.0, 500.0) / 100.0,
                }
            }),
        }
    }

    fn one_series(
        &mut self,
        node: &Node,
        group_labels: Option<&Label>,
        category_format: Option<&str>,
        style: &TextStyle,
    ) -> Result<Series, ChartError> {
        self.series += 1;
        if self.series > MAX_SERIES {
            return Err(ChartError::TooLarge("계열의 수"));
        }
        let texts = |cells: Vec<Option<String>>| cells.into_iter().map(Option::unwrap_or_default).collect();
        let (mut categories, own_format) = self.cells(node.child("cat"))?;
        self.format_categories(&mut categories, category_format.unwrap_or(&own_format));
        let (values, value_format) = self.cells(node.child("val").or_else(|| node.child("yVal")))?;
        let (x, x_format) = self.cells(node.child("xVal"))?;
        let numbers = |cells: &[Option<String>]| -> Vec<Option<f64>> {
            cells
                .iter()
                .map(|cell| cell.as_deref().and_then(number::parse))
                .collect()
        };
        if values.iter().chain(&x).flatten().any(|text| number::too_large(text)) {
            self.notes.add("값", "다룰 수 없이 큰 값을 뺐다");
        }
        let marker = node.child("marker").map_or_else(Marker::default, |marker| Marker {
            symbol: match marker.value("symbol") {
                None | Some("auto") => Choice::Auto,
                Some("none") => Choice::None,
                Some(name) => symbol(name).map_or_else(
                    || {
                        self.notes.add("marker/symbol", "모르는 표식을 기본 표식으로 그렸다");
                        Choice::Auto
                    },
                    Choice::Is,
                ),
            },
            size: marker.number("size").map(|size| size.clamp(2.0, 72.0) * 100.0),
            shape: self.shape(marker.child("spPr"), "marker"),
        });
        let mut points: Vec<PointStyle> = node
            .all("dPt")
            .filter_map(|point| {
                Some(PointStyle {
                    index: point.number("idx")?.clamp(0.0, MAX_POINTS as f64) as usize,
                    shape: self.shape(point.child("spPr"), "dPt"),
                    explosion: point.number("explosion").map(|v| v.clamp(0.0, 400.0) / 100.0),
                })
            })
            .collect();
        points.sort_by_key(|point| point.index);
        Ok(Series {
            index: node.number("idx").unwrap_or(0.0).clamp(0.0, 1e6) as usize,
            name: node.child("tx").map(series_name).unwrap_or_default(),
            categories: texts(categories),
            x: numbers(&x),
            x_format,
            values: numbers(&values),
            value_format,
            shape: self.shape(node.child("spPr"), "ser"),
            marker,
            smooth: node.flag("smooth").unwrap_or(false),
            explosion: node.number("explosion").unwrap_or(0.0).clamp(0.0, 400.0) / 100.0,
            points,
            labels: match node.child("dLbls") {
                Some(labels) => self.labels(labels, group_labels, style),
                None => group_labels.filter(|label| label.shows()).map(|label| Labels {
                    default: Some(label.clone()),
                    points: Vec::new(),
                }),
            },
        })
    }

    /// `cat`·`val`의 값을 번호 순서로 늘어놓는다. 빠진 번호는 빈 칸이다.
    fn cells(&mut self, source: Option<&Node>) -> Result<(Vec<Option<String>>, String), ChartError> {
        let Some(source) = source else {
            return Ok((Vec::new(), String::new()));
        };
        let cache = source.children.iter().find_map(|child| match child.name.as_str() {
            "strRef" => child.child("strCache"),
            "numRef" => child.child("numCache"),
            "multiLvlStrRef" => child.child("multiLvlStrCache"),
            "strLit" | "numLit" => Some(child),
            _ => None,
        });
        let Some(cache) = cache else {
            if !source.children.is_empty() {
                self.notes.add(&source.name, "저장된 값이 없어 비워 두었다");
            }
            return Ok((Vec::new(), String::new()));
        };
        let level = if cache.name == "multiLvlStrCache" {
            if cache.all("lvl").count() > 1 {
                self.notes
                    .add("multiLvlStrRef", "여러 단계의 항목 이름에서 맨 안쪽만 적었다");
            }
            cache.child("lvl").unwrap_or(cache)
        } else {
            cache
        };
        let declared = cache.number("ptCount").unwrap_or(0.0).max(0.0);
        let last = level
            .all("pt")
            .filter_map(|point| point.attribute("idx")?.parse::<usize>().ok())
            .max()
            .map_or(0, |index| index.saturating_add(1));
        let count = (declared.min(1e9) as usize).max(last);
        self.points = self.points.saturating_add(count);
        if self.points > MAX_POINTS {
            return Err(ChartError::TooLarge("값의 수"));
        }
        let mut cells = vec![None; count];
        for point in level.all("pt") {
            let index = point.attribute("idx").and_then(|index| index.parse::<usize>().ok());
            if let (Some(slot), Some(value)) = (index.and_then(|index| cells.get_mut(index)), point.child("v")) {
                *slot = Some(value.text.clone());
            }
        }
        let format = cache
            .child("formatCode")
            .map(|code| code.text.clone())
            .unwrap_or_default();
        Ok((cells, format))
    }

    /// 항목이 수이면 표시 형식대로 적는다. 글로 저장된 항목은 그대로 둔다.
    fn format_categories(&mut self, cells: &mut [Option<String>], code: &str) {
        if number::is_general(code) {
            return;
        }
        for cell in cells.iter_mut().flatten() {
            let Some(value) = number::parse(cell) else { continue };
            let Some(text) = number::format(value, code) else {
                self.notes.add(
                    &format!("표시 형식 {code}"),
                    "다루지 않는 형식이라 저장된 수를 그대로 적었다",
                );
                return;
            };
            *cell = text;
        }
    }

    /// 적지 않은 것은 차트의 이름표에서 물려받는다.
    fn labels(&mut self, node: &Node, group: Option<&Label>, style: &TextStyle) -> Option<Labels> {
        if node.flag("delete") == Some(true) {
            return None;
        }
        let base = self.label(node, group, style);
        let mut points: Vec<_> = node
            .all("dLbl")
            .filter_map(|child| {
                let index = child.number("idx")?.clamp(0.0, MAX_POINTS as f64) as usize;
                if child.path(&["layout", "manualLayout"]).is_some() {
                    self.notes
                        .add("dLbl/manualLayout", "손으로 옮긴 이름표를 자동 자리에 두었다");
                }
                if child.child("tx").is_some() {
                    self.notes.add("dLbl/tx", "이름표에 직접 적은 글 대신 값을 적었다");
                }
                let label = (child.flag("delete") != Some(true))
                    .then(|| self.label(child, Some(&base), style))
                    .filter(Label::shows);
                Some((index, label))
            })
            .collect();
        points.sort_by_key(|(index, _)| *index);
        let default = Some(base).filter(Label::shows);
        (default.is_some() || !points.is_empty()).then_some(Labels { default, points })
    }

    fn label(&mut self, node: &Node, base: Option<&Label>, style: &TextStyle) -> Label {
        let flag = |name: &str, above: fn(&Label) -> bool| node.flag(name).unwrap_or_else(|| base.is_some_and(above));
        let label = Label {
            value: flag("showVal", |label| label.value),
            category: flag("showCatName", |label| label.category),
            series: flag("showSerName", |label| label.series),
            percent: flag("showPercent", |label| label.percent),
            separator: node.child("separator").map_or_else(
                || base.map_or(", ".into(), |base| base.separator.clone()),
                |text| text.text.clone(),
            ),
            anchor: match node.value("dLblPos") {
                Some("ctr") => Some(LabelAnchor::Center),
                Some("inEnd") => Some(LabelAnchor::InsideEnd),
                Some("inBase") => Some(LabelAnchor::InsideBase),
                Some("outEnd") => Some(LabelAnchor::OutsideEnd),
                Some("l") => Some(LabelAnchor::Left),
                Some("r") => Some(LabelAnchor::Right),
                Some("t") => Some(LabelAnchor::Above),
                Some("b") => Some(LabelAnchor::Below),
                Some(_) => None,
                None => base.and_then(|base| base.anchor),
            },
            format: match node.child("numFmt") {
                Some(format) if is_linked(format) => None,
                Some(format) => format.attribute("formatCode").map(str::to_owned),
                None => base.and_then(|base| base.format.clone()),
            },
            style: self.text_style(node.child("txPr"), base.map_or(style, |base| &base.style)),
            shape: match (node.child("spPr"), base) {
                (None, Some(base)) => base.shape.clone(),
                (shape, _) => self.shape(shape, "dLbls"),
            },
        };
        if node.flag("showLegendKey") == Some(true) {
            self.notes.add("showLegendKey", "이름표 옆에 범례 표시를 그리지 않는다");
        }
        label
    }

    fn axis(&mut self, node: &Node, style: &TextStyle) -> Axis {
        let scaling = node.child("scaling");
        if scaling.is_some_and(|scaling| scaling.child("logBase").is_some()) {
            self.notes.add("logBase", "로그 축을 보통 축으로 그렸다");
        }
        if node.child("minorGridlines").is_some() {
            self.notes.add("minorGridlines", "보조 눈금선을 그리지 않는다");
        }
        if !matches!(node.value("minorTickMark"), None | Some("none")) {
            self.notes.add("minorTickMark", "보조 눈금을 그리지 않는다");
        }
        if node.name == "dateAx" {
            self.notes.add("dateAx", "날짜 축을 항목 축으로 그렸다");
        }
        let fixed = |name: &str| scaling.and_then(|scaling| scaling.number(name));
        let units = node.child("dispUnits");
        if units.is_some_and(|units| units.child("dispUnitsLbl").is_some()) {
            self.notes.add("dispUnitsLbl", "표시 단위의 이름을 적지 않는다");
        }
        Axis {
            tick_length: TICK,
            tick_every: 1,
            deleted: node.flag("delete").unwrap_or(false),
            reversed: scaling.and_then(|scaling| scaling.value("orientation")) == Some("maxMin"),
            fixed: Fixed {
                min: fixed("min"),
                max: fixed("max"),
                step: node.number("majorUnit"),
            },
            crossing: match (node.number("crossesAt"), node.value("crosses")) {
                (Some(at), _) => Crossing::At(at),
                (_, Some("max")) => Crossing::Max,
                (_, Some("min")) => Crossing::Min,
                _ => Crossing::Zero,
            },
            ticks: match node.value("majorTickMark") {
                Some("none") => Ticks::None,
                Some("in") => Ticks::In,
                Some("cross") | None => Ticks::Cross,
                _ => Ticks::Out,
            },
            labels: match node.value("tickLblPos") {
                Some("none") => LabelPlace::None,
                Some("low") => LabelPlace::Low,
                Some("high") => LabelPlace::High,
                _ => LabelPlace::NextTo,
            },
            format: node
                .child("numFmt")
                .and_then(|format| format.attribute("formatCode"))
                .unwrap_or_default()
                .to_owned(),
            unit: units.map_or(1.0, |units| match units.value("builtInUnit") {
                Some("hundreds") => 1e2,
                Some("thousands") => 1e3,
                Some("tenThousands") => 1e4,
                Some("hundredThousands") => 1e5,
                Some("millions") => 1e6,
                Some("tenMillions") => 1e7,
                Some("hundredMillions") => 1e8,
                Some("billions") => 1e9,
                Some("trillions") => 1e12,
                _ => units.number("custUnit").filter(|unit| *unit > 0.0).unwrap_or(1.0),
            }),
            line: self.line(node.child("spPr"), "축"),
            grid: node
                .child("majorGridlines")
                .map(|grid| self.line(grid.child("spPr"), "majorGridlines")),
            style: self.text_style(node.child("txPr"), style),
            title: node.child("title").map(|title| self.title(title, "축 제목", style)),
            on_ticks: node.value("crossBetween") == Some("midCat"),
            label_skip: node.number("tickLblSkip").map(|skip| skip.clamp(1.0, 1e6) as usize),
        }
    }

    fn title(&mut self, node: &Node, automatic: &str, base: &TextStyle) -> Title {
        // 크기를 적지 않은 제목은 차트 글자의 1.2배이되 14pt보다 작지 않다(10pt → 14pt, 18pt → 21pt).
        let mut style = TextStyle {
            size: (base.size * 1.2 / 100.0).floor().max(14.0) * 100.0,
            ..base.clone()
        };
        style = self.text_style(node.child("txPr"), &style);
        let mut text = automatic.to_owned();
        if let Some(rich) = node.path(&["tx", "rich"]) {
            style = self.text_style(Some(rich), &style);
            text = rich
                .all("p")
                .map(|paragraph| {
                    paragraph
                        .children
                        .iter()
                        .filter_map(|run| run.child("t"))
                        .map(|run| run.text.as_str())
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
                .join("\n");
            if let Some(run) = rich.all("p").find_map(|p| p.path(&["r", "rPr"])) {
                self.character_style(run, &mut style);
            }
        } else if let Some(cache) = node.path(&["tx", "strRef", "strCache"]) {
            text = cache
                .all("pt")
                .filter_map(|point| point.child("v"))
                .map(|value| value.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
        }
        Title {
            text,
            style,
            shape: self.shape(node.child("spPr"), "title"),
            overlay: node.flag("overlay").unwrap_or(false),
        }
    }

    fn legend(&mut self, node: &Node, style: &TextStyle) -> Legend {
        Legend {
            side: match node.value("legendPos") {
                Some("l") => Side::Left,
                Some("t") => Side::Top,
                Some("b") => Side::Bottom,
                Some("tr") => {
                    self.notes
                        .add("legendPos=tr", "오른쪽 위 범례를 오른쪽 가운데에 두었다");
                    Side::Right
                }
                _ => Side::Right,
            },
            style: self.text_style(node.child("txPr"), style),
            shape: self.shape(node.child("spPr"), "legend"),
            overlay: node.flag("overlay").unwrap_or(false),
            hidden: node
                .all("legendEntry")
                .filter(|entry| entry.flag("delete") == Some(true))
                .filter_map(|entry| entry.number("idx"))
                .map(|index| index.max(0.0) as usize)
                .collect(),
        }
    }

    /// `txPr`이나 `rich`가 적은 것만 `base` 위에 덮는다.
    fn text_style(&mut self, node: Option<&Node>, base: &TextStyle) -> TextStyle {
        let mut style = base.clone();
        let Some(node) = node else { return style };
        if let Some(body) = node.child("bodyPr") {
            match body.attribute("vert") {
                Some("eaVert" | "wordArtVert") => style.stacked = true,
                Some("vert") => style.rotation = Some(90.0),
                Some("vert270") => style.rotation = Some(270.0),
                _ => {}
            }
            let angle = body.attribute("rot").and_then(|angle| angle.parse::<f64>().ok());
            if let Some(angle) = angle.filter(|angle| *angle != 0.0 && angle.is_finite()) {
                style.rotation = Some((angle / 60000.0).clamp(-360.0, 360.0));
            }
        }
        if let Some(run) = node.path(&["p", "pPr", "defRPr"]) {
            self.character_style(run, &mut style);
        }
        style
    }

    fn character_style(&mut self, node: &Node, style: &mut TextStyle) {
        let size = node.attribute("sz").and_then(|size| size.parse::<f64>().ok());
        if let Some(size) = size.filter(|size| size.is_finite()) {
            style.size = size.clamp(100.0, 40_000.0);
        }
        let on = |name: &str| node.attribute(name).map(|value| matches!(value, "1" | "true"));
        style.bold = on("b").unwrap_or(style.bold);
        style.italic = on("i").unwrap_or(style.italic);
        if !matches!(node.attribute("u"), None | Some("none")) {
            self.notes.add("밑줄", "글의 밑줄을 긋지 않는다");
        }
        let face = |name: &str| {
            let face = node.child(name)?.attribute("typeface")?;
            Some(if face.starts_with('+') { THEME_FONT } else { face }.to_owned())
        };
        if let Some(latin) = face("latin") {
            style.latin = latin;
        }
        if let Some(font) = face("ea") {
            style.font = font;
        }
        if let Choice::Is(paint) = self.flat(node, "글자") {
            style.paint = paint;
        }
    }

    fn shape(&mut self, node: Option<&Node>, owner: &str) -> Shape {
        let Some(node) = node else {
            return Shape::default();
        };
        if node
            .child("effectLst")
            .is_some_and(|effects| !effects.children.is_empty())
        {
            self.notes
                .add(&format!("{owner}/effectLst"), "그림자 같은 효과를 그리지 않는다");
        }
        Shape {
            fill: self.fill(node, owner),
            line: self.line(Some(node), owner),
        }
    }

    fn line(&mut self, shape: Option<&Node>, owner: &str) -> Line {
        let Some(node) = shape.and_then(|shape| shape.child("ln")) else {
            return Line::default();
        };
        let width = node
            .attribute("w")
            .and_then(finite)
            .map(|width| (width / EMU_PER_UNIT).clamp(0.0, 20_000.0));
        // 그은 길이와 뗀 길이는 선 굵기의 배수다(ECMA-376 20.1.10.48).
        let pattern: &[f64] = match node.value("prstDash") {
            Some("dash") => &[4.0, 3.0],
            Some("dot") => &[1.0, 3.0],
            Some("sysDash") => &[3.0, 1.0],
            Some("sysDot") => &[1.0, 1.0],
            Some("lgDash") => &[8.0, 3.0],
            Some("dashDot") => &[4.0, 3.0, 1.0, 3.0],
            Some("lgDashDot") => &[8.0, 3.0, 1.0, 3.0],
            Some("lgDashDotDot") => &[8.0, 3.0, 1.0, 3.0, 1.0, 3.0],
            Some("sysDashDot") => &[3.0, 1.0, 1.0, 1.0],
            Some("sysDashDotDot") => &[3.0, 1.0, 1.0, 1.0, 1.0, 1.0],
            _ => &[],
        };
        let unit = width.unwrap_or(75.0).max(10.0);
        Line {
            paint: self.flat(node, owner),
            width,
            dash: pattern.iter().map(|part| part * unit).collect(),
        }
    }

    fn fill(&mut self, node: &Node, owner: &str) -> Choice<Ink> {
        for child in &node.children {
            let ink = match child.name.as_str() {
                "noFill" => return Choice::None,
                "solidFill" => self.paint(child).map(Ink::Solid),
                "gradFill" => self.gradient(child, owner),
                "pattFill" => self.pattern(child, owner),
                "blipFill" => {
                    self.notes
                        .add(&format!("{owner}/blipFill"), "그림 채우기를 기본 색으로 칠했다");
                    None
                }
                _ => continue,
            };
            return ink.map_or(Choice::Auto, Choice::Is);
        }
        Choice::Auto
    }

    /// 한 색만 쓸 수 있는 선과 글자의 색
    fn flat(&mut self, node: &Node, owner: &str) -> Choice<Paint> {
        match self.fill(node, owner) {
            Choice::Auto => Choice::Auto,
            Choice::None => Choice::None,
            Choice::Is(ink) => {
                if !matches!(ink, Ink::Solid(_)) {
                    self.notes.add(
                        &format!("{owner}의 선이나 글자"),
                        "그러데이션과 무늬를 한 색으로 칠했다",
                    );
                }
                ink.flat().map_or(Choice::Auto, Choice::Is)
            }
        }
    }

    fn gradient(&mut self, node: &Node, owner: &str) -> Option<Ink> {
        let list = node.child("gsLst")?;
        let mut stops: Vec<(f64, Paint)> = Vec::new();
        for stop in list.all("gs") {
            if stops.len() == MAX_STOPS {
                self.notes
                    .add(&format!("{owner}/gradFill"), "그러데이션의 색을 앞의 것만 썼다");
                break;
            }
            let at = stop.attribute("pos").map_or(Some(0.0), percentage)?;
            stops.push((at.clamp(0.0, 1.0), self.paint(stop)?));
        }
        if node
            .child("tileRect")
            .is_some_and(|tile| ["l", "t", "r", "b"].iter().any(|side| edge(tile, side) != 0.0))
        {
            self.notes
                .add(&format!("{owner}/tileRect"), "되풀이하는 그러데이션을 한 번만 칠했다");
        }
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        if stops.len() < 2 {
            return stops.first().map(|(_, paint)| Ink::Solid(*paint));
        }
        let flow = if let Some(path) = node.child("path") {
            let edges = path.child("fillToRect");
            let side = |name: &str| edges.map_or(0.0, |edges| edge(edges, name));
            // 색이 모이는 네모의 가운데를 초점으로 삼는다.
            let middle = |near: f64, far: f64| ((near + 1.0 - far) / 2.0).clamp(0.0, 1.0);
            let focus = (middle(side("l"), side("r")), middle(side("t"), side("b")));
            if edges.is_some_and(|_| side("l") + side("r") != 1.0 || side("t") + side("b") != 1.0) {
                self.notes
                    .add(&format!("{owner}/fillToRect"), "색이 모이는 네모를 점으로 보았다");
            }
            match path.attribute("path") {
                Some("circle") => Flow::Circle { focus },
                kind => {
                    if kind == Some("shape") {
                        self.notes.add(
                            &format!("{owner}/path=shape"),
                            "도형을 따라 번지는 그러데이션을 네모로 칠했다",
                        );
                    }
                    Flow::Square { focus }
                }
            }
        } else {
            let line = node.child("lin");
            let angle = line
                .and_then(|line| line.attribute("ang")?.parse::<f64>().ok())
                .filter(|angle| angle.is_finite())
                .unwrap_or(0.0);
            Flow::Line {
                angle: (angle / 60_000.0).rem_euclid(360.0),
                scaled: matches!(line.and_then(|line| line.attribute("scaled")), Some("1" | "true")),
            }
        };
        Some(Ink::Gradient { flow, stops })
    }

    fn pattern(&mut self, node: &Node, owner: &str) -> Option<Ink> {
        let Some(rows) = node.attribute("prst").and_then(ink::preset) else {
            self.notes
                .add(&format!("{owner}/pattFill"), "모르는 무늬를 기본 색으로 칠했다");
            return None;
        };
        let mut color = |name: &str, usual: Color| match node.child(name) {
            Some(holder) => self.paint(holder),
            None => Some(opaque(usual)),
        };
        Some(Ink::pattern(
            rows,
            color("fgClr", Color::BLACK)?,
            color("bgClr", theme::WHITE)?,
        ))
    }

    fn paint(&mut self, holder: &Node) -> Option<Paint> {
        let node = holder.children.first()?;
        let named = match node.name.as_str() {
            "srgbClr" => node.attribute("val").and_then(hex),
            "sysClr" => node.attribute("lastClr").and_then(hex),
            "schemeClr" => node.attribute("val").and_then(theme::scheme),
            _ => None,
        };
        let Some(mut color) = named else {
            self.notes.add("색", "모르는 색 표기를 기본 색으로 칠했다");
            return None;
        };
        let mut opacity = 1.0;
        let (mut modulate, mut offset) = (1.0, 0.0);
        for change in &node.children {
            let Some(amount) = change.attribute("val").and_then(finite) else {
                continue;
            };
            let amount = (amount / 100_000.0).clamp(-10.0, 10.0);
            match change.name.as_str() {
                "alpha" => opacity = amount.clamp(0.0, 1.0),
                "lumMod" => modulate = amount,
                "lumOff" => offset = amount,
                "shade" => color = theme::shade(color, amount),
                _ => self
                    .notes
                    .add(&format!("색/{}", change.name), "색의 변화를 빼고 칠했다"),
            }
        }
        if (modulate, offset) != (1.0, 0.0) {
            color = theme::luminance(color, modulate, offset);
        }
        Some(Paint { color, opacity })
    }

    fn check_view(&mut self, view: &Node) {
        let is = |name: &str, usual: f64| view.number(name).is_none_or(|value| value == usual);
        let usual_bar = is("rotX", 15.0) && is("rotY", 20.0) && view.flag("rAngAx") != Some(false);
        let usual_pie = is("rotX", 30.0) && is("rotY", 0.0);
        if !(usual_bar || usual_pie) || !is("depthPercent", 100.0) || !is("hPercent", 100.0) {
            self.notes.add("view3D", "보는 각도를 한글의 기본 각도로 그렸다");
        }
    }
}

/// 이 묶음이 쓰는 항목 축(분산형은 가로로 놓인 값축)과 값축의 번호
fn axes_of(node: &Node, axes: &[&Node], scatter: bool) -> (Option<usize>, Option<usize>) {
    let (mut category_axis, mut value_axis) = (None, None);
    for id in node.all("axId").filter_map(|id| id.attribute("val")) {
        let Some(index) = axes.iter().position(|axis| axis.value("axId") == Some(id)) else {
            continue;
        };
        let vertical = matches!(axes[index].value("axPos"), Some("l" | "r"));
        match axes[index].name.as_str() {
            // 분산형은 두 축이 모두 값축이다. 가로로 놓인 것이 X다.
            "valAx" if scatter && !vertical && category_axis.is_none() => category_axis = Some(index),
            "valAx" => value_axis = Some(index),
            "serAx" => {}
            _ => category_axis = Some(index),
        }
    }
    (category_axis, value_axis)
}

/// 표시 형식을 데이터에 맡겼는가
fn is_linked(format: &Node) -> bool {
    matches!(format.attribute("sourceLinked"), Some("1" | "true"))
}

/// 형식을 데이터에 맡긴 값축이 쓸 형식. 축이 일반 형식이 아닌 것을 함께 적어 두었으면 한글은 그것을 쓴다(100% 누적 차트의 `0%`).
fn linked_format(node: &Node, index: usize, plots: &[Plot]) -> Option<String> {
    let format = node.child("numFmt");
    let own = format
        .and_then(|format| format.attribute("formatCode"))
        .unwrap_or_default();
    if node.name != "valAx" || !number::is_general(own) || !format.is_none_or(is_linked) {
        return None;
    }
    let mine = |plot: &&Plot| plot.value_axis == Some(index);
    if plots.iter().filter(mine).any(|plot| plot.stacking == Stacking::Percent) {
        return Some("0%".into());
    }
    let across = plots
        .iter()
        .filter(|plot| plot.kind == Kind::Scatter && plot.category_axis == Some(index))
        .flat_map(|plot| plot.series.iter().map(|series| &series.x_format));
    plots
        .iter()
        .filter(mine)
        .flat_map(|plot| plot.series.iter().map(|series| &series.value_format))
        .chain(across)
        .find(|code| !number::is_general(code))
        .cloned()
}

fn finite(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok().filter(|value| value.is_finite())
}

/// 100000이 1인 비율. `50%`처럼 적은 것도 있다.
fn percentage(text: &str) -> Option<f64> {
    let value = match text.strip_suffix('%') {
        Some(percent) => percent.parse::<f64>().ok()? / 100.0,
        None => text.parse::<f64>().ok()? / 100_000.0,
    };
    value.is_finite().then_some(value)
}

fn edge(node: &Node, side: &str) -> f64 {
    node.attribute(side).and_then(percentage).unwrap_or(0.0)
}

fn series_name(node: &Node) -> String {
    let cache = node.path(&["strRef", "strCache"]);
    cache.map_or_else(
        || node.child("v").map(|value| value.text.clone()).unwrap_or_default(),
        |cache| {
            cache
                .all("pt")
                .filter_map(|point| point.child("v"))
                .map(|value| value.text.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        },
    )
}

fn symbol(name: &str) -> Option<Symbol> {
    Some(match name {
        "diamond" => Symbol::Diamond,
        "square" => Symbol::Square,
        "triangle" => Symbol::Triangle,
        "x" => Symbol::Cross,
        "star" => Symbol::Star,
        "circle" => Symbol::Circle,
        "plus" => Symbol::Plus,
        "dash" => Symbol::Dash,
        "dot" => Symbol::Dot,
        _ => return None,
    })
}

fn hex(text: &str) -> Option<Color> {
    let value = u32::from_str_radix(text, 16).ok().filter(|_| text.len() == 6)?;
    let [_, red, green, blue] = value.to_be_bytes();
    Some(Color { red, green, blue })
}
