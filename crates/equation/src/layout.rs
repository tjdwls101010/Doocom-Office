use crate::FontMetrics;
use doocom_geom::color::Color;
use doocom_geom::drawing::{Cap, Drawing, Group, Item, Join, Paint, Path, Point, Segment, Stroke, Text, Transform};

#[derive(Clone, Copy)]
pub(crate) struct Style {
    pub size: f64,
    pub bold: bool,
    pub roman: bool,
    pub color: Color,
}

impl Style {
    pub fn script(self) -> Self {
        // x_1과 x^2의 저장 너비에서 숫자 첨자는 기본 글자 폭 450의 2/3인 300을 더한다.
        Self {
            size: (self.size * (2.0 / 3.0)).max(1.0),
            ..self
        }
    }

    pub fn paint(self) -> Paint {
        Paint {
            color: self.color,
            opacity: 1.0,
        }
    }
}

/// 안쪽 상자의 원점은 왼쪽 기준선이다. 최종 그림을 만들 때만 위쪽 원점으로 옮긴다.
#[derive(Default)]
pub(crate) struct Boxed {
    pub width: f64,
    pub above: f64,
    pub below: f64,
    pub items: Vec<Item>,
    pub limits: Limits,
    pub tall_fence: bool,
}

#[derive(Clone, Copy, Default)]
pub(crate) enum Limits {
    #[default]
    Side,
    Center,
    Function,
    Integral,
}

#[derive(Clone, Copy)]
pub(crate) enum Align {
    Left,
    Center,
    Right,
}

impl Align {
    fn offset(self, space: f64) -> f64 {
        match self {
            Self::Left => 0.0,
            Self::Center => space / 2.0,
            Self::Right => space,
        }
    }
}

fn metric(value: f64, size: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, size * 4.0)
    } else {
        0.0
    }
}

impl Boxed {
    pub fn empty(size: f64) -> Self {
        // 900 단위의 '1', 'x', 'n'은 글꼴 폭이 달라도 높이 900, 기준선 86%를 저장한다.
        Self {
            above: size * 0.855,
            below: size * 0.145,
            ..Self::default()
        }
    }

    pub fn space(width: f64) -> Self {
        Self {
            width,
            ..Self::default()
        }
    }

    pub fn text(text: &str, font: &str, metrics: &dyn FontMetrics, style: Style) -> Self {
        let mut result = Self::empty(style.size);
        // 일반 수식 문자는 로마자와 소문자 그리스 글자만 기본 이탤릭으로 그린다.
        let mut chars = text.chars().peekable();
        while let Some(&first) = chars.peek() {
            let is_italic = |ch: char| {
                !style.roman && (ch.is_ascii_alphabetic() || ('α'..='ω').contains(&ch) || "ϑϖϕϵ".contains(ch))
            };
            let italic = is_italic(first);
            let mut run = String::new();
            let mut advances = Vec::new();
            let start = result.width;
            while let Some(ch) = chars.next_if(|&ch| is_italic(ch) == italic) {
                let m = metrics.glyph(font, ch, style.size, style.bold, italic);
                advances.push(result.width - start);
                result.width += metric(m.advance, style.size);
                result.above = result.above.max(metric(m.above, style.size));
                let below = metric(m.below, style.size);
                // 'f(x)', 'g(t)'와 '|v(t)|'는 900을 저장한다. 일반 글자에서 0.10em 이내의 잉크 넘침은 글 상자 밖으로 내보낸다.
                if below > 0.245 * style.size {
                    result.below = result.below.max(below);
                }
                run.push(if ch.is_control() { '�' } else { ch });
            }
            result.items.push(Item::Text(Text {
                text: run,
                origin: Point { x: start, y: 0.0 },
                font: font.to_owned(),
                size: style.size,
                bold: style.bold,
                italic,
                paint: style.paint(),
                advances,
            }));
        }
        result
    }

    fn place(&mut self, child: Self, x: f64, y: f64) {
        self.width = self.width.max(x + child.width);
        self.above = self.above.max(child.above - y);
        self.below = self.below.max(child.below + y);
        self.items.extend(transform(child.items, x, y, 1.0, 1.0));
    }

    pub fn row(children: Vec<Self>) -> Self {
        let mut result = Self::default();
        for child in children {
            result.place(child, result.width, 0.0);
        }
        result
    }

    pub fn finish(self) -> (Drawing, f64) {
        let drawing = Drawing {
            width: self.width,
            height: self.above + self.below,
            items: transform(self.items, 0.0, self.above, 1.0, 1.0),
        };
        (drawing, self.above)
    }

    fn line(&mut self, points: &[(f64, f64)], style: Style) {
        self.items.push(Item::Path(Path {
            segments: points
                .iter()
                .enumerate()
                .map(|(n, &(x, y))| {
                    if n == 0 {
                        Segment::Move(Point { x, y })
                    } else {
                        Segment::Line(Point { x, y })
                    }
                })
                .collect(),
            stroke: Some(Stroke {
                paint: style.paint(),
                width: style.size * 0.035,
                cap: Cap::Butt,
                join: Join::Miter,
                dash: Vec::new(),
            }),
            ..Path::default()
        }));
    }

    pub fn fraction(top: Self, bottom: Self, rule: bool, style: Style) -> Self {
        // '{1} over {2}', '{13} over {2}'는 양쪽 기본 높이에 0.30em을 보태고 기준선을 전체 높이의 66%에 둔다.
        let w = top.width.max(bottom.width) + style.size * 0.50;
        let axis = -style.size * (11.0 / 30.0);
        let gap = style.size * 0.15;
        let mut result = Self::space(w);
        let top_y = axis - gap - top.below;
        let bottom_y = axis + gap + bottom.above;
        let top_x = (w - top.width) / 2.0;
        let bottom_x = (w - bottom.width) / 2.0;
        result.place(top, top_x, top_y);
        result.place(bottom, bottom_x, bottom_y);
        if rule {
            result.line(&[(0.08 * style.size, axis), (w - 0.08 * style.size, axis)], style);
        }
        result
    }

    pub fn big_operator(
        text: &str,
        font: &str,
        metrics: &dyn FontMetrics,
        style: Style,
        limit: Limits,
        max_size: f64,
    ) -> Self {
        let em = style.size;
        // 한글 PDF 실측 잉크: ∑·∏은 위로 0.986em·아래로 0.263em(합 1.249em), ∫은 위로 1.373em·아래로 0.645em(합 2.018em)이다.
        // 저장 상자 높이는 'int _{0}^{2}' 2298/62%, 'sum _{k=1}^{10}' 2438/63%를 유지한다.
        let (target_above, target_below, box_above, box_below) = match limit {
            Limits::Integral => (1.373, 0.645, 1.245, 0.642),
            Limits::Center => (0.986, 0.263, 0.96, 0.337),
            _ => return Self::text(text, font, metrics, style).operator(limit, em),
        };
        let (ink_above, ink_below) = text.chars().fold((0.0_f64, 0.0_f64), |(ab, bl), ch| {
            let m = metrics.glyph(font, ch, em, style.bold, false);
            (ab.max(metric(m.above, em)), bl.max(metric(m.below, em)))
        });
        let ink_h = ink_above + ink_below;
        let scale = if ink_h > 0.0 {
            (((target_above + target_below) * em) / ink_h).clamp(0.5, 4.0)
        } else {
            1.0
        };
        let mut body = Self::text(
            text,
            font,
            metrics,
            Style {
                size: (em * scale).min(max_size),
                ..style
            },
        );
        let y = ink_above * scale - target_above * em;
        body.above = box_above * em;
        body.below = box_below * em;
        body.items = transform(body.items, 0.0, y, 1.0, 1.0);
        body.limits = limit;
        body
    }

    pub fn operator(mut self, limit: Limits, em: f64) -> Self {
        // '= int left{…right}'는 1698/66%, 'int _{0}^{2}'는 2298/62%, 'sum _{k=1}^{10}'은 2438/63%, 'lim _{x -> 1+}'는 1662/51%다(기본 900).
        let (above, below, y) = match limit {
            Limits::Integral => (1.245, 0.642, -0.04),
            Limits::Center => (0.96, 0.337, 0.15),
            Limits::Function => (0.94, 0.145, 0.0),
            Limits::Side => return self,
        };
        self.above = above * em;
        self.below = below * em;
        self.items = transform(self.items, 0.0, y * em, 1.0, 1.0);
        self.limits = limit;
        self
    }

    pub fn scripts(base: Self, upper: Option<Self>, lower: Option<Self>, left: bool, style: Style) -> Self {
        let visible = |b: &Self| b.width > 0.0 || !b.items.is_empty();
        let upper = upper.filter(visible);
        let lower = lower.filter(visible);
        if upper.is_none() && lower.is_none() {
            return base;
        }
        let em = style.size;
        let limit = base.limits;
        let script_width = upper
            .as_ref()
            .map_or(0.0, |b| b.width)
            .max(lower.as_ref().map_or(0.0, |b| b.width));
        let width = base.width;
        let mut result = Self::default();
        if matches!(limit, Limits::Center | Limits::Function) && !left {
            // 'lim _{x -> 1+}'와 'sum _{k=1}^{n}'은 한계를 가운데 놓고 본체 위아래에 여유를 둔다.
            let total = width.max(script_width);
            if let Some(up) = upper {
                let y = -base.above - up.below - 0.08 * em;
                let x = (total - up.width) / 2.0;
                result.place(up, x, y);
            }
            if let Some(down) = lower {
                let gap = if matches!(limit, Limits::Function) { 0.035 } else { 0.0 };
                let y = base.below + down.above + gap * em;
                let x = (total - down.width) / 2.0;
                result.place(down, x, y);
            }
            result.place(base, (total - width) / 2.0, 0.0);
            return result;
        }
        // 'x^2'는 위로 150, 'x_1'은 아래로 178 단위만큼 상자를 늘린다(기본 900).
        // 분수 첨자의 밑부분과 장식된 받침의 윗부분은 인쇄에서 보통 첨자보다 더 높이 올라간다.
        let mut up_y = -0.452 * em - (base.above - 0.855 * em).max(0.0) * 0.70;
        let mut down_y = 0.24611 * em;
        if base.tall_fence {
            // 'LEFT [ pile{`#`} t^3 + {a} over {2} t^2 RIGHT ]_0^2'의 첨자는 늘어난 괄호 끝에 붙는다.
            up_y = up_y.min(-base.above + 0.56 * em);
            down_y = down_y.max(base.below + 0.15 * em);
        }
        if let Some(up) = &upper {
            up_y -= (up.below - 0.145 * em * 2.0 / 3.0).max(0.0);
        }
        if let Some(down) = &lower {
            down_y += (down.above - 0.855 * em * 2.0 / 3.0).max(0.0);
        }
        if let (Some(up), Some(down)) = (&upper, &lower) {
            let gap = down_y - down.above - up_y - up.below;
            down_y += (0.08 * em - gap).max(0.0);
        }
        let side_x = if left { 0.0 } else { width };
        if matches!(limit, Limits::Integral) && !left {
            // 'int _{1}^{4}'처럼 적분의 첨자는 기호 오른쪽 위아래에 붙는다.
            up_y = -base.above + 0.23 * em;
            down_y = base.below + 0.229 * em;
        }
        result.place(base, if left { script_width } else { 0.0 }, 0.0);
        if let Some(up) = upper {
            let x = if left { script_width - up.width } else { side_x };
            result.place(up, x, up_y);
        }
        if let Some(down) = lower {
            let x = if left { script_width - down.width } else { side_x };
            result.place(down, x, down_y);
        }
        result
    }

    pub fn radical(body: Self, index: Option<Self>, style: Style) -> Self {
        // 'sqrt{2}'와 'root5'의 저장 높이는 1.15em, 분수 안의 'root 5'도 윗부분에 0.15em을 더한다.
        let em = style.size;
        let shoulder = index.as_ref().map_or(0.0, |n| (n.width - 0.45 * em).max(0.0));
        let hook = em * 0.90;
        let x = shoulder + hook;
        let top = -body.above - em * 0.15;
        let bottom = body.below;
        let right = x + body.width + 0.27 * em;
        let mut result = Self::space(right);
        result.above = -top;
        result.place(body, x, 0.0);
        result.line(
            &[
                (shoulder + em * 0.03, top * 0.35),
                (shoulder + em * 0.24, top * 0.42),
                (shoulder + em * 0.45, bottom - 0.025 * em),
                (x, top + 0.021 * em),
                (right, top + 0.021 * em),
            ],
            style,
        );
        if let Some(index) = index {
            result.place(index, 0.0, (top + bottom) * 0.55);
        }
        result
    }

    pub fn delimiter(mut self, style: Style) -> Self {
        // '(0,~3)'와 'LEFT ( 2,~1 RIGHT )'의 괄호 잉크가 글자 테두리를 넘더라도 기본 상자 높이는 900이다.
        self.above = 0.855 * style.size;
        self.below = 0.145 * style.size;
        self
    }

    pub fn fenced(body: Self, left: Self, right: Self, styled: bool, style: Style) -> Self {
        // 'LEFT ( 2,~1 RIGHT )' 높이는 900, 'LEFT (- {pi} over {4}, … RIGHT )' 높이는 분수와 같은 2070이다.
        let mut result = Self::default();
        let left_width = left.width;
        if styled {
            result.fence(left, &body);
        } else {
            result.place(left, 0.0, 0.0);
        }
        // 'LEFT ( 2,~1 RIGHT )'와 '(0,~3)'의 저장 너비 차이에는 괄호 안쪽 여백이 들어간다.
        let pad = style.size * if styled { 0.09 } else { 0.125 };
        if left_width > 0.0 {
            result.width += pad;
        }
        let above = body.above;
        let below = body.below;
        result.place(body, result.width, 0.0);
        if right.width > 0.0 {
            result.width += pad;
        }
        if styled {
            result.fence(
                right,
                &Self {
                    above,
                    below,
                    ..Self::empty(style.size)
                },
            );
        } else {
            result.place(right, result.width, 0.0);
        }
        result.tall_fence = styled && above + below > 1.5 * style.size;
        result
    }

    fn fence(&mut self, fence: Self, body: &Self) {
        let height = fence.above + fence.below;
        if height == 0.0 {
            return;
        }
        let scale = ((body.above + body.below) / height).max(1.0);
        let y = if scale > 1.0 {
            fence.above * scale - body.above
        } else {
            0.0
        };
        self.items.extend(transform(fence.items, self.width, y, 1.0, scale));
        self.width += fence.width;
        self.above = self.above.max(fence.above * scale - y);
        self.below = self.below.max(fence.below * scale + y);
    }

    pub fn aligned_grid(rows: Vec<Vec<Self>>, style: Style) -> Self {
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        let align = (0..columns)
            .map(|n| if n % 2 == 0 { Align::Right } else { Align::Left })
            .collect::<Vec<_>>();
        let indexed = rows
            .into_iter()
            .map(|row| row.into_iter().enumerate().collect())
            .collect();
        // 'EQALIGN{a &= 1 # longword &= 2}'에서 '&'는 행렬 열 간격이 아니라 맞춤 지점이므로 추가 열 간격을 두지 않는다.
        Self::arrange_grid(indexed, &align, Align::Left, None, 0.0, style)
    }

    pub fn grid(rows: Vec<Vec<Self>>, align: &[Align], default: Align, style: Style) -> Self {
        // 'left[pile{`#`}…right]'와 'cases{…#…}'는 #으로 행을 나누고 & 위치에서 같은 열을 맞춘다.
        let indexed = rows
            .into_iter()
            .map(|row| row.into_iter().enumerate().collect())
            .collect();
        Self::indexed_grid(indexed, align, default, style)
    }

    pub fn indexed_grid(rows: Vec<Vec<(usize, Self)>>, align: &[Align], default: Align, style: Style) -> Self {
        Self::arrange_grid(rows, align, default, None, 0.25 * style.size, style)
    }

    fn arrange_grid(
        rows: Vec<Vec<(usize, Self)>>,
        align: &[Align],
        default: Align,
        ladder: Option<bool>,
        column_gap: f64,
        style: Style,
    ) -> Self {
        let mut widths = Vec::<f64>::new();
        for row in &rows {
            for (column, cell) in row {
                widths.resize(widths.len().max(column + 1), 0.0);
                widths[*column] = widths[*column].max(cell.width);
            }
        }
        let mut offsets = Vec::with_capacity(widths.len());
        let mut x = 0.0;
        for width in &widths {
            offsets.push(x);
            x += width + column_gap;
        }
        let mut result = Self::default();
        let mut y = 0.0;
        let last = rows.len().saturating_sub(1);
        for (number, row) in rows.into_iter().enumerate() {
            let (above, below) = row
                .iter()
                .fold((0.855 * style.size, 0.145 * style.size), |(a, b), (_, c)| {
                    (a.max(c.above), b.max(c.below))
                });
            for (n, cell) in row {
                let offset = align.get(n).copied().unwrap_or(default).offset(widths[n] - cell.width);
                result.place(cell, offsets[n] + offset, y + above);
            }
            if let Some(short) = ladder
                && let Some(&second) = offsets.get(1)
            {
                let x = second - 0.125 * style.size;
                let bottom = y + above + below;
                if number < last {
                    let end = if short { second + widths[1] } else { result.width };
                    result.line(&[(x, y), (x, bottom), (end, bottom)], style);
                }
                if short && let Some(&third) = offsets.get(2) {
                    let center = y + above - 0.28 * style.size;
                    for n in [-1.0, 0.0, 1.0] {
                        let x = third - 0.125 * style.size + n * 0.06 * style.size;
                        result.line(&[(x, center), (x + 0.018 * style.size, center)], style);
                    }
                }
            }
            y += above + below + 0.15 * style.size;
        }
        let total = (y - 0.15 * style.size).max(style.size);
        let baseline = if total <= style.size {
            0.855 * style.size
        } else {
            total / 2.0 + style.size * (11.0 / 30.0)
        };
        Self {
            width: result.width,
            above: baseline,
            below: total - baseline,
            items: transform(result.items, 0.0, -baseline, 1.0, 1.0),
            ..Self::default()
        }
    }

    pub fn accent(mut self, name: &str, style: Style) -> Self {
        // 'vec{p}', 'barX', 'bar{rmAP}'는 기본 높이에 위쪽 0.20em을 더한다.
        let em = style.size;
        if matches!(name, "bar" | "vec") {
            self.items = transform(self.items, 0.05 * em, 0.0, 1.0, 1.0);
            self.width += 0.10 * em;
        }
        let x = self.width * 0.5;
        let y = -self.above - em * 0.08;
        let h = em * 0.10;
        let w = em * 0.10;
        match name {
            "under" => {
                let y = self.below + em * 0.07;
                self.line(&[(0.0, y), (self.width, y)], style);
                self.below += em * 0.14;
                return self;
            }
            "not" => {
                self.line(
                    &[
                        (0.05 * em, self.below - em * 0.08),
                        (self.width - 0.05 * em, -self.above + em * 0.12),
                    ],
                    style,
                );
                return self;
            }
            "acute" => self.line(&[(x - w, y), (x + w, y - h)], style),
            "grave" => self.line(&[(x - w, y - h), (x + w, y)], style),
            "dot" | "ddot" => {
                // 명세 §1.2.1의 DOT·DDOT 그림은 획 사이가 열린 선 대신 작게 채운 점을 쓴다.
                let centers: &[f64] = if name == "dot" { &[0.0] } else { &[-0.05, 0.05] };
                let radius = 0.022 * em;
                for offset in centers {
                    let x = x + offset * em;
                    self.items.push(Item::Path(Path {
                        segments: vec![
                            Segment::Move(Point {
                                x: x - radius,
                                y: y - radius,
                            }),
                            Segment::Line(Point {
                                x: x + radius,
                                y: y - radius,
                            }),
                            Segment::Line(Point {
                                x: x + radius,
                                y: y + radius,
                            }),
                            Segment::Line(Point {
                                x: x - radius,
                                y: y + radius,
                            }),
                            Segment::Close,
                        ],
                        fill: Some(style.paint().into()),
                        ..Path::default()
                    }));
                }
            }
            "hat" => self.line(&[(0.0, y), (x, y - h), (self.width, y)], style),
            "check" => self.line(&[(0.0, y - h), (x, y), (self.width, y - h)], style),
            "tilde" => self.line(
                &[(0.0, y), (x * 0.55, y - h), (x * 1.45, y), (self.width, y - h)],
                style,
            ),
            "arch" => {
                self.items.push(Item::Path(Path {
                    segments: vec![
                        Segment::Move(Point { x: 0.0, y }),
                        Segment::Curve(
                            Point { x: x * 0.45, y: y - h },
                            Point { x: x * 1.55, y: y - h },
                            Point { x: self.width, y },
                        ),
                    ],
                    stroke: Some(Stroke {
                        paint: style.paint(),
                        width: em * 0.035,
                        cap: Cap::Butt,
                        join: Join::Miter,
                        dash: Vec::new(),
                    }),
                    ..Path::default()
                }));
            }
            _ => {
                self.line(&[(0.0, y), (self.width, y)], style);
                if matches!(name, "vec" | "dyad") {
                    self.line(
                        &[
                            (self.width - w, y - h / 2.0),
                            (self.width, y),
                            (self.width - w, y + h / 2.0),
                        ],
                        style,
                    );
                }
                if name == "dyad" {
                    self.line(&[(w, y - h / 2.0), (0.0, y), (w, y + h / 2.0)], style);
                }
            }
        }
        self.above += em * 0.20;
        self
    }

    pub fn relation(base: Self, upper: Self, lower: Option<Self>, style: Style) -> Self {
        // 한글 PDF 'REL -> {f} {g}'(너비 1.05em)과 'BUILDREL -> {def}'(너비 2.00em)에서 화살표는 위아래 글보다 양옆으로 여유 있게 늘어난다.
        let content = upper.width.max(lower.as_ref().map_or(0.0, |b| b.width));
        let width = base.width.max(content + 0.55 * style.size).max(1.10 * style.size);
        let mut result = Self::space(width);
        let x = (width - upper.width) / 2.0;
        let y = -base.above - upper.below;
        result.place(upper, x, y);
        if let Some(lower) = lower {
            let x = (width - lower.width) / 2.0;
            let y = base.below + lower.above;
            result.place(lower, x, y);
        }
        // 명세 'A REL <-> {+2} {-5} B'에서 화살표는 위아래 설명을 덮도록 늘어난다.
        if base.width > 0.0 {
            let sx = (width / base.width).min(6.0);
            let x = (width - base.width * sx) / 2.0;
            result.above = result.above.max(base.above);
            result.below = result.below.max(base.below);
            result.items.extend(transform(base.items, x, 0.0, sx, 1.0));
        }
        if result.width == 0.0 {
            return Self::empty(style.size);
        }
        result
    }

    pub fn ladder(mut rows: Vec<Vec<Self>>, short: bool, style: Style) -> Self {
        // 명세의 'LADDER{2&12&28#2&6&14#3&7&}'처럼 마지막 행은 나눗셈 선 아래에서 한 칸 오른쪽에 놓인다.
        if let Some(last) = rows.last_mut() {
            if last.last().is_some_and(|cell| cell.width == 0.0) {
                last.pop();
            }
            last.insert(0, Self::default());
        }
        let indexed = rows
            .into_iter()
            .map(|row| row.into_iter().enumerate().collect())
            .collect();
        Self::arrange_grid(indexed, &[], Align::Right, Some(short), 0.25 * style.size, style)
    }

    pub fn long_division(divisor: Self, quotient: Self, rows: Vec<(Self, bool)>, style: Style) -> Self {
        // 명세의 'LONGDIV{6}{422}{2532#24#13#12#12#12#0}'와 '~13' 예에서 몫은 오른쪽, 중간 계산은 자리 순서나 명시 공백으로 맞춘다.
        let em = style.size;
        let x = divisor.width + em * 0.25;
        let dividend = rows.first().map_or(0.0, |(r, _)| r.width);
        let width = quotient.width.max(dividend);
        let mut result = Self::space(x + width);
        let quotient_y = -divisor.above - quotient.below - em * 0.12;
        let quotient_x = result.width - quotient.width;
        result.place(quotient, quotient_x, quotient_y);
        let top = -divisor.above - em * 0.05;
        let bottom = divisor.below - em * 0.025;
        result.place(divisor, 0.0, 0.0);
        result.line(&[(x - 0.24 * em, top), (result.width, top)], style);
        result.items.push(Item::Path(Path {
            segments: vec![
                Segment::Move(Point {
                    x: x - 0.24 * em,
                    y: top,
                }),
                Segment::Curve(
                    Point { x, y: top * 0.7 },
                    Point { x, y: bottom * 0.6 },
                    Point {
                        x: x - 0.24 * em,
                        y: bottom,
                    },
                ),
            ],
            stroke: Some(Stroke {
                paint: style.paint(),
                width: em * 0.035,
                cap: Cap::Butt,
                join: Join::Miter,
                dash: Vec::new(),
            }),
            ..Path::default()
        }));
        let mut y = 0.0;
        for (i, (row, manual)) in rows.into_iter().enumerate() {
            if i > 0 {
                y = result.below + row.above + 0.12 * em;
            }
            let offset = if manual {
                0.0
            } else {
                ((i.saturating_sub(1) / 2) as f64 * 0.5 * em).min((width - row.width).max(0.0))
            };
            let right = x + offset + row.width;
            result.place(row, x + offset, y);
            if i % 2 == 1 {
                let line_y = result.below + 0.04 * em;
                result.line(&[(x + offset, line_y), (right, line_y)], style);
                result.below = line_y;
            }
        }
        result
    }

    pub fn frame(body: Self, style: Style) -> Self {
        // 'BOX{```2```}'와 'BOX{````㈏````}'의 내용 둘레에 테두리와 세로 여백이 있다.
        let pad = 0.10 * style.size;
        let mut result = Self::space(body.width + 2.0 * pad);
        let top = -body.above - pad;
        let bottom = body.below + pad;
        result.place(body, pad, 0.0);
        let right = result.width - pad * 0.2;
        let left = pad * 0.2;
        result.line(
            &[(left, top), (right, top), (right, bottom), (left, bottom), (left, top)],
            style,
        );
        result.above = -top + pad * 0.2;
        result.below = bottom + pad * 0.2;
        result
    }
}

fn transform(items: Vec<Item>, x: f64, y: f64, sx: f64, sy: f64) -> Vec<Item> {
    if items.is_empty() || (x == 0.0 && y == 0.0 && sx == 1.0 && sy == 1.0) {
        return items;
    }
    vec![Item::Group(Group {
        transform: Transform {
            a: sx,
            d: sy,
            tx: x,
            ty: y,
            ..Transform::IDENTITY
        },
        clip: None,
        items,
    })]
}
