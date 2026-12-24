use crate::FontMetrics;
use doocom_geom::color::Color;
use doocom_geom::drawing::{Cap, Drawing, Group, Item, Join, Paint, Path, Point, Segment, Stroke, Text, Transform};

#[derive(Clone, Copy)]
pub(crate) struct Style {
    pub size: f64,
    /// 글자의 폭을 재는 글꼴의 크기(화소). 늘 짝수다.
    pub pixels: f64,
    pub bold: bool,
    pub roman: bool,
    pub color: Color,
}

impl Style {
    pub fn new(size: f64, color: Color) -> Self {
        Self {
            size,
            pixels: even(size / PIXEL),
            bold: false,
            roman: false,
            color,
        }
    }

    pub fn scaled(self, ratio: f64) -> Self {
        let size = (self.size * ratio).max(1.0);
        Self {
            size,
            pixels: even(size / PIXEL),
            ..self
        }
    }

    pub fn script(self) -> Self {
        // x_1과 x^2의 저장 너비에서 숫자 첨자는 기본 글자 폭 450의 2/3인 300을 더한다.
        // PDF의 첨자는 9.00pt에 6.12pt, 곧 0.68배로 찍혀 있고 크기 1000의 'S _{ij}'도 폭은 0.68배의 화소로 잰 값이다.
        Self {
            pixels: even(self.size * 0.68 / PIXEL),
            ..self.scaled(2.0 / 3.0)
        }
    }

    /// 규칙 "수식 글자의 폭": 글꼴의 크기를 96dpi 화소로 가장 가까운 짝수에 맞추고, 글자마다의 폭을 1/64화소로 맞춘 뒤 화소로 반올림한다. 한글은 인쇄할 때도 이렇게 잰 자리에 놓는다. `own`은 이 크기에서의 폭이다.
    fn advance(self, own: f64) -> f64 {
        if self.pixels < 1.0 {
            return own;
        }
        ((own / self.size * self.pixels * 64.0).round() / 64.0).round() * PIXEL
    }

    pub fn paint(self) -> Paint {
        Paint {
            color: self.color,
            opacity: 1.0,
        }
    }
}

/// 96dpi 화면의 한 화소(HWPUNIT)
const PIXEL: f64 = 75.0;

/// 분수선, 윗줄, 근호의 굵기(em). 한글은 이 선들을 두께가 0.04em인 글자를 늘여 그린다.
const STROKE: f64 = 0.04;

fn even(pixels: f64) -> f64 {
    (pixels / 2.0).round() * 2.0
}

/// 이웃과의 간격을 정하는 갈래
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Class {
    /// 빈 묶음과 글씨체를 바꾸는 명령. 다음 것과의 간격을 끊는다.
    #[default]
    Break,
    Ordinary,
    /// `+`, `×`처럼 두 항을 잇는 것
    Binary,
    /// `=`, `<`처럼 두 변을 견주는 것
    Relation,
    Open,
    Close,
    Comma,
}

/// 규칙 "수식의 간격": 이웃한 두 항의 갈래로 정해지고, 줄의 처음과 끝에는 없다. 첨자가 붙은 항의 뒤는 더 넓다. 단위는 em이다.
fn gap(before: &Boxed, after: &Boxed) -> f64 {
    use Class::*;
    let own = match (before.last, after.first) {
        (Break | Open, _) => 0.0,
        (Relation, Relation | Binary | Comma) | (Binary, Relation | Binary) => 0.0,
        (Relation, _) => 0.21,
        (Binary, _) => 0.14,
        (Comma, Break) => 0.0,
        (Comma, _) => 0.07,
        (_, Relation) => 0.21,
        (_, Binary) => 0.14,
        (Ordinary, Open | Close) => 0.07,
        _ => 0.0,
    };
    if before.scripted { own / 0.7 } else { own }
}

/// 안쪽 상자의 원점은 왼쪽 기준선이다. 최종 그림을 만들 때만 위쪽 원점으로 옮긴다.
#[derive(Default)]
pub(crate) struct Boxed {
    pub width: f64,
    pub above: f64,
    pub below: f64,
    pub items: Vec<Item>,
    pub limits: Limits,
    /// 글자의 잉크가 기준선에서 위와 아래로 뻗은 길이. 아래가 음수면 기준선 위에 떠 있다.
    pub ink: (f64, f64),
    /// 왼쪽 끝과 오른쪽 끝의 갈래
    pub first: Class,
    pub last: Class,
    /// 오른쪽 끝에 첨자가 있다.
    pub scripted: bool,
    /// 오른쪽 끝의 글자가 대문자다.
    pub capital: bool,
    /// 너비에 든 오른쪽의 빈 자리. 다음 것과의 간격이 있으면 그 간격이 대신한다.
    pub tail: f64,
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

/// 글꼴이 준 잉크의 길이. 음수일 수 있다.
fn ink(value: f64, size: f64) -> f64 {
    if value.is_finite() {
        value.clamp(-size * 4.0, size * 4.0)
    } else {
        0.0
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
        // 900 단위의 '1', 'x', 'n'은 글꼴 폭이 달라도 높이 900, 기준선 86%를 저장한다. 크기 1100은 1125, 800은 825로 화소에 맞춘다.
        let height = (size / PIXEL).round().max(1.0) * PIXEL;
        Self {
            above: height * 0.855,
            below: height * 0.145,
            ..Self::default()
        }
        .of(Class::Ordinary)
    }

    /// 양 끝의 갈래를 정한다.
    pub fn of(self, class: Class) -> Self {
        Self {
            first: class,
            last: class,
            ..self
        }
    }

    /// 분수, 근호, `LEFT`와 `RIGHT`, 장식, 합과 극한의 바로 뒤에는 간격이 없다. '{dx} over {dt} =1', '=-root3 +1', 'BARX =751'의 연산 기호가 붙는다.
    pub fn closed(self) -> Self {
        Self {
            last: Class::Break,
            capital: false,
            ..self
        }
    }

    pub fn space(width: f64) -> Self {
        Self {
            width,
            ..Self::default()
        }
        .of(Class::Ordinary)
    }

    pub fn text(text: &str, font: &str, metrics: &dyn FontMetrics, style: Style) -> Self {
        let mut result = Self::empty(style.size);
        result.ink = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        // 로마자는 rm이 아닐 때, 그리스 글자는 대문자든 rm이든 언제나 기울인다.
        let mut chars = text.chars().peekable();
        while let Some(&first) = chars.peek() {
            let is_italic = |ch: char| {
                (!style.roman && ch.is_ascii_alphabetic()) || ('Α'..='ω').contains(&ch) || "ϑϒϖϕϵ".contains(ch)
            };
            let italic = is_italic(first);
            let mut run = String::new();
            let mut advances = Vec::new();
            let start = result.width;
            while let Some(ch) = chars.next_if(|&ch| is_italic(ch) == italic) {
                let m = metrics.glyph(font, ch, style.size, style.bold, italic);
                advances.push(result.width - start);
                result.width += style.advance(metric(m.advance, style.size))
                    // 'bold{f(x)=x ^{2} (x-a)+1}'의 글자 14개는 저마다 한 화소씩 넓다.
                    + if style.bold { PIXEL } else { 0.0 };
                result.above = result.above.max(metric(m.above, style.size));
                let below = metric(m.below, style.size);
                result.ink = (
                    result.ink.0.max(ink(m.above, style.size)),
                    result.ink.1.max(ink(m.below, style.size)),
                );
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
        if text.is_empty() {
            result.ink = (0.0, 0.0);
        }
        result.capital = text.chars().next_back().is_some_and(char::is_uppercase);
        result
    }

    fn place(&mut self, child: Self, x: f64, y: f64) {
        self.width = self.width.max(x + child.width);
        self.above = self.above.max(child.above - y);
        self.below = self.below.max(child.below + y);
        self.items.extend(transform(child.items, x, y, 1.0, 1.0));
    }

    pub fn row(children: Vec<Self>, em: f64) -> Self {
        let mut result = Self::default();
        for (index, child) in children.into_iter().enumerate() {
            if index == 0 {
                result.first = child.first;
            }
            let gap = gap(&result, &child) * em;
            let x = result.width + if gap > 0.0 { gap - result.tail } else { 0.0 };
            (result.last, result.scripted) = (child.last, child.scripted);
            (result.capital, result.tail) = (child.capital, child.tail);
            result.place(child, x, 0.0);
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
        self.stroke(points, STROKE * style.size, style);
    }

    fn stroke(&mut self, points: &[(f64, f64)], width: f64, style: Style) {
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
                width,
                cap: Cap::Butt,
                join: Join::Miter,
                dash: Vec::new(),
            }),
            ..Path::default()
        }));
    }

    pub fn fraction(top: Self, bottom: Self, rule: bool, style: Style) -> Self {
        // '{1} over {2}', '{13} over {2}'는 양쪽 기본 높이에 0.30em을 보태고 기준선을 전체 높이의 66%에 둔다.
        let w = (top.width.max(bottom.width) + 0.5 * style.size).max(style.size);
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
            // PDF의 선은 양 끝에서 0.1em 들어오고, 분자의 기준선에서 0.345em 아래에 있다.
            let y = axis + 0.045 * style.size;
            result.line(&[(0.10 * style.size, y), (w - 0.10 * style.size, y)], style);
        }
        result.closed()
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
        let (target_above, target_below, box_above, box_below, size) = match limit {
            Limits::Integral => (1.373, 0.645, 1.245, 0.642, 2.0),
            _ => (0.986, 0.263, 0.96, 0.337, 1.8),
        };
        let (ink_above, ink_below, natural) = text.chars().fold((0.0_f64, 0.0_f64, 0.0), |(ab, bl, width), ch| {
            let m = metrics.glyph(font, ch, em, style.bold, false);
            (
                ab.max(metric(m.above, em)),
                bl.max(metric(m.below, em)),
                width + metric(m.advance, em),
            )
        });
        let ink_h = ink_above + ink_below;
        let scale = if ink_h > 0.0 {
            (((target_above + target_below) * em) / ink_h).clamp(0.5, 4.0)
        } else {
            1.0
        };
        let mut body = Self::text(text, font, metrics, style.scaled(scale.min(max_size / em)));
        let y = ink_above * scale - target_above * em;
        // 한글은 적분을 2배, 합과 곱을 1.8배로 키운 글꼴로 잰다.
        let width = style.scaled(size).advance(natural * size);
        if body.width > 0.0 {
            body.items = transform(body.items, 0.0, 0.0, width / body.width, 1.0);
        }
        body.width = width;
        if matches!(limit, Limits::Integral) {
            // 'int _{0}^{2}'의 위끝도 'int f(x)dx'의 본문도 기호에서 0.06em 떨어진다.
            body.width += 0.06 * em;
        }
        body.above = box_above * em;
        body.below = box_below * em;
        body.items = transform(body.items, 0.0, y, 1.0, 1.0);
        body.limits = limit;
        body
    }

    /// 'lim'처럼 아래에 한계를 두는 함수 이름. 'lim _{x -> 1+}'의 저장 상자는 1662/51%다(기본 900).
    pub fn function(self, em: f64) -> Self {
        Self {
            above: 0.94 * em,
            below: 0.145 * em,
            limits: Limits::Function,
            ..self
        }
    }

    pub fn scripts(mut base: Self, upper: Option<Self>, lower: Option<Self>, left: bool, style: Style) -> Self {
        let visible = |b: &Self| b.width > 0.0 || !b.items.is_empty();
        let upper = upper.filter(visible);
        let lower = lower.filter(visible);
        if upper.is_none() && lower.is_none() {
            return Self {
                scripted: base.scripted || !left,
                ..base
            };
        }
        let em = style.size;
        if !left {
            // 'times _{3} rmC'의 첨자는 '×'의 뒤 간격을 지나서 놓이고 C는 첨자에 붙는다.
            base.width += gap(
                &Self {
                    scripted: false,
                    last: base.last,
                    ..Self::default()
                },
                &Self::default().of(Class::Ordinary),
            ) * em;
        }
        let limit = base.limits;
        let script_width = upper
            .as_ref()
            .map_or(0.0, |b| b.width)
            .max(lower.as_ref().map_or(0.0, |b| b.width));
        let width = base.width;
        let mut result = Self {
            first: base.first,
            last: if left { base.last } else { Class::Ordinary },
            scripted: if left { base.scripted } else { true },
            ..Self::default()
        };
        if matches!(limit, Limits::Center | Limits::Function) && !left {
            result.scripted = false;
            // 'lim _{x -> 1+}'와 'sum _{k=1}^{n}'은 한계를 가운데 놓고 본체 위아래에 여유를 둔다.
            let total = width.max(script_width);
            if let Some(up) = upper {
                let y = -base.above - up.below - 0.08 * em;
                let x = (total - up.width) / 2.0;
                result.place(up, x, y);
            }
            if let Some(down) = lower {
                let gap = if matches!(limit, Limits::Function) { 0.08 } else { 0.0 };
                let y = base.below + down.above + gap * em;
                let x = (total - down.width) / 2.0;
                result.place(down, x, y);
            }
            result.place(base, (total - width) / 2.0, 0.0);
            return result.closed();
        }
        // 'x^2'는 위로 150, 'x_1'은 아래로 178 단위만큼 상자를 늘린다(기본 900). 'bar BC ^2', 'LEFT ( {12} over {13} RIGHT )^2'처럼 높은 받침에서도 받침의 끝에서 늘어나는 길이가 같다.
        let small = 2.0 / 3.0 * em;
        let mut up_y = -base.above.max(0.855 * em) + 0.403 * em;
        let mut down_y = base.below.max(0.145 * em) + 0.101 * em;
        if let Some(up) = &upper {
            up_y -= (up.below - 0.145 * small).max(0.0);
        }
        if let Some(down) = &lower {
            down_y += (down.above - 0.855 * small).max(0.0);
        }
        if let (Some(up), Some(down)) = (&upper, &lower) {
            let gap = down_y - down.above - up_y - up.below;
            down_y += (0.08 * em - gap).max(0.0);
        }
        let mut down_x = width;
        // 'S ^{2}', 'rmH ^{+}'처럼 대문자의 위첨자 뒤에는 0.15em이 빈다. 'a ^{2}', 'rmNa ^{+}'와 아래첨자에는 없다.
        let tail = if base.capital && upper.is_some() && !left {
            0.15 * em
        } else {
            0.0
        };
        if matches!(limit, Limits::Integral) && !left {
            // 'int _{1}^{4}'처럼 적분의 첨자는 기호 오른쪽 위아래에 붙는다.
            up_y = -base.above + 0.23 * em;
            down_y = base.below + 0.229 * em;
            // 아래끝은 기호의 오른쪽에서 0.5em 들어와 시작한다.
            down_x = width - 0.55 * em;
        }
        result.place(base, if left { script_width } else { 0.0 }, 0.0);
        if let Some(up) = upper {
            let x = if left { script_width - up.width } else { width };
            result.place(up, x, up_y);
        }
        if let Some(down) = lower {
            let x = if left { script_width - down.width } else { down_x };
            result.place(down, x, down_y);
        }
        result.width += tail;
        result.tail = tail;
        result
    }

    pub fn radical(body: Self, index: Option<Self>, style: Style) -> Self {
        // 'sqrt{2}'와 'root5'의 저장 높이는 1.15em, 분수 안의 'root 5'도 윗부분에 0.15em을 더한다.
        let em = style.size;
        let shoulder = index.as_ref().map_or(0.0, |n| (n.width - 0.25 * em).max(0.0));
        let hook = style.advance(em);
        let x = shoulder + hook;
        let top = -body.above - em * 0.15;
        let bottom = body.below;
        let right = x + body.width + 0.17 * em;
        let mut result = Self::space(right);
        result.above = -top;
        result.place(body, x, 0.0);
        // PDF에서 가로선은 상자의 위끝에서 0.072em 아래, 갈고리는 0.22em에서 시작해 상자의 아래끝까지 내려간다.
        let (line, tall) = (top + 0.072 * em, bottom - top - 0.072 * em);
        let corner = (shoulder + 0.47 * em, bottom);
        result.line(
            &[
                (shoulder + 0.22 * em, line + 0.60 * tall),
                (shoulder + 0.31 * em, line + 0.54 * tall),
                corner,
                (x, line),
                (right - 0.03 * em, line),
            ],
            style,
        );
        // 내려오는 획만 두 배로 굵다.
        result.stroke(
            &[(shoulder + 0.32 * em, line + 0.56 * tall), corner],
            2.0 * STROKE * em,
            style,
        );
        if let Some(index) = index {
            // '- root {4} of {…}'의 지수는 0.25em에서 시작하고 기준선이 안쪽 글의 기준선보다 0.59em 위다.
            result.place(index, 0.25 * em, (top + 1.005 * em).min(0.0) - 0.59 * em);
        }
        result.closed()
    }

    /// 글자를 가운데 두고 상자의 너비를 바꾼다.
    pub fn widen(&mut self, width: f64, style: Style) {
        let width = style.advance(width);
        self.items = transform(
            std::mem::take(&mut self.items),
            (width - self.width) / 2.0,
            0.0,
            1.0,
            1.0,
        );
        self.width = width;
    }

    /// 규칙 "괄호의 키": 괄호의 잉크가 주어진 상자를 위끝부터 아래끝까지 꼭 채운다.
    fn stretched(mut self, above: f64, below: f64) -> Self {
        let own = self.ink.0 + self.ink.1;
        if own > 0.0 {
            let scale = ((above + below) / own).clamp(0.1, 1000.0);
            self.items = transform(self.items, 0.0, self.ink.0 * scale - above, 1.0, scale);
            self.ink = (above, below);
        }
        Self { above, below, ..self }
    }

    /// 크기가 저절로 늘어나지 않는 괄호. '(0,~3)'의 잉크가 글자 테두리를 넘더라도 상자 높이는 900이다.
    pub fn delimiter(self, style: Style) -> Self {
        let own = Self::empty(style.size);
        self.stretched(own.above, own.below)
    }

    /// 규칙 "수식의 축": 연산 기호는 잉크의 가운데가 기준선에서 0.33em 위에 놓인다. 글꼴마다 기호의 높이가 달라 잉크로 맞춘다.
    pub fn centered(mut self, style: Style) -> Self {
        const AXIS: f64 = 0.33;
        let middle = (self.ink.0 - self.ink.1) / 2.0;
        if self.ink.0 + self.ink.1 > 0.0 {
            self.items = transform(self.items, 0.0, middle - AXIS * style.size, 1.0, 1.0);
        }
        self
    }

    pub fn fenced(body: Self, left: Self, right: Self) -> Self {
        // 'LEFT ( 2,~1 RIGHT )' 높이는 900, 'LEFT (- {pi} over {4}, … RIGHT )' 높이는 분수와 같은 2070이다.
        let mut result = Self {
            first: Class::Ordinary,
            ..Self::default()
        };
        let (above, below) = (body.above, body.below);
        result.fence(left, above, below);
        result.place(body, result.width, 0.0);
        result.fence(right, above, below);
        result
    }

    fn fence(&mut self, fence: Self, above: f64, below: f64) {
        if !fence.items.is_empty() {
            let (above, below) = (above.max(fence.above), below.max(fence.below));
            self.place(fence.stretched(above, below), self.width, 0.0);
        }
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
        // 'cases{`f(x)&(x GEQ t)#…}'의 저장 너비에서 열 사이는 0.2em이다.
        Self::arrange_grid(rows, align, default, None, 0.20 * style.size, style)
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
        // '2t&&&LEFT (…'의 빈 열과 'pile{#}'은 저마다 0.5em을 차지한다.
        for width in widths.iter_mut().filter(|width| **width == 0.0 && ladder.is_none()) {
            *width = 0.5 * style.size;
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
        .of(Class::Ordinary)
        .closed()
    }

    pub fn accent(mut self, name: &str, style: Style) -> Self {
        // 'vec{p}', 'barX', 'bar{rmAP}'는 기본 높이에 위쪽 0.20em을 더한다.
        let em = style.size;
        if matches!(name, "bar" | "vec" | "dyad") {
            self.items = transform(self.items, 0.05 * em, 0.0, 1.0, 1.0);
            self.width += 0.10 * em;
        }
        let x = self.width * 0.5;
        // PDF의 'bar{rm PQ it}'에서 선은 기준선보다 0.96em 위에서 글자의 처음부터 끝까지다.
        let y = -self.above - em * 0.105;
        let (from, to) = (0.05 * em, self.width - 0.05 * em);
        let h = em * 0.10;
        let w = em * 0.10;
        match name {
            "under" => {
                let y = self.below + em * 0.07;
                self.line(&[(0.0, y), (self.width, y)], style);
                self.below += em * 0.14;
                return self.of(Class::Ordinary).closed();
            }
            "not" => {
                self.line(
                    &[
                        (0.05 * em, self.below - em * 0.08),
                        (self.width - 0.05 * em, -self.above + em * 0.12),
                    ],
                    style,
                );
                // 'a `not= `0'의 등호는 양옆이 벌어지지 않는다.
                return self.of(Class::Ordinary).closed();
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
            // 'hat {H _{G}}'의 PDF에서 꺾쇠는 폭의 0.28에서 0.73까지만 덮는다.
            "hat" => self.line(
                &[(0.28 * self.width, y), (x, y - 0.14 * em), (0.73 * self.width, y)],
                style,
            ),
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
                        width: em * STROKE,
                        cap: Cap::Butt,
                        join: Join::Miter,
                        dash: Vec::new(),
                    }),
                    ..Path::default()
                }));
            }
            _ => {
                self.line(&[(from, y), (to, y)], style);
                if matches!(name, "vec" | "dyad") {
                    self.line(&[(to - w, y - h / 2.0), (to, y), (to - w, y + h / 2.0)], style);
                }
                if name == "dyad" {
                    self.line(&[(from + w, y - h / 2.0), (from, y), (from + w, y + h / 2.0)], style);
                }
            }
        }
        self.above += em * 0.20;
        self.of(Class::Ordinary).closed()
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
        let own = Self::arrange_grid(indexed, &[], Align::Center, Some(short), 0.35 * style.size, style);
        // PDF에서 첫 숫자는 네모의 왼쪽에서 0.2em 들어와 있다.
        Self::row(vec![Self::space(0.20 * style.size), own], style.size)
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
                width: em * STROKE,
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
        // 'BOX{```2```}'와 'BOX{````㈏````}'의 내용 둘레에 테두리와 여백이 있다. 저장된 너비와 높이에서 여백은 가로가 세로의 절반이다.
        let pad = 0.10 * style.size;
        let mut result = Self::space(body.width + pad);
        let top = -body.above - pad;
        let bottom = body.below + pad;
        result.place(body, pad / 2.0, 0.0);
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
