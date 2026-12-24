//! 옛 차트의 `Contents` 스트림. 실제 스트림은 저작권이 있으므로 같은 문법으로 손수 만든다.

mod common;

use common::*;
use doocom_chart::{ChartError, draw};
use doocom_geom::drawing::{Fill, GradientShape, Item};

/// 보관 형식을 쓰는 붓. 종류의 이름은 처음 나올 때만 적는다.
#[derive(Default)]
struct Writer {
    out: Vec<u8>,
    classes: Vec<&'static str>,
    next: i32,
}

/// 덮어쓸 자리와 두 바이트 값. 나머지는 0이다.
type Marks<'a> = &'a [(usize, u16)];

impl Writer {
    fn u16(&mut self, value: u16) {
        self.out.extend(value.to_le_bytes());
    }

    fn i32(&mut self, value: i32) {
        self.out.extend(value.to_le_bytes());
    }

    fn f32(&mut self, value: f32) {
        self.out.extend(value.to_le_bytes());
    }

    fn block(&mut self, length: usize, marks: Marks) {
        let start = self.out.len();
        self.out.resize(start + length, 0);
        for (at, value) in marks {
            self.out[start + at..start + at + 2].copy_from_slice(&value.to_le_bytes());
        }
    }

    fn class(&mut self, name: &'static str) {
        if let Some(id) = self.classes.iter().position(|known| *known == name) {
            return self.i32(id as i32);
        }
        self.i32(self.classes.len() as i32);
        self.classes.push(name);
        self.u16(name.len() as u16 + 1);
        self.out.extend(name.as_bytes());
        self.out.push(0);
        self.u16(1);
    }

    fn open(&mut self, name: &'static str) {
        self.i32(self.next);
        self.next += 1;
        self.class(name);
    }

    fn none(&mut self) {
        self.i32(-1);
    }

    fn object_base(&mut self) {
        self.class("VtObject");
    }

    fn value_base(&mut self) {
        self.class("VtValue");
        self.object_base();
    }

    fn collection_base(&mut self) {
        self.class("VtCollection");
        self.u16(0);
        self.object_base();
    }

    fn text(&mut self, text: &str) {
        self.open("VtString");
        let mut bytes = b"??\0\0".to_vec();
        bytes.extend(text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        self.u16(bytes.len() as u16);
        self.out.extend(bytes);
        self.out.push(0);
        self.value_base();
    }

    fn number(&mut self, value: f64) {
        self.open("VtDouble");
        self.out.extend(value.to_le_bytes());
        self.u16(0xffff);
        self.value_base();
    }

    fn font(&mut self) {
        self.open("VtFont");
        self.text("바탕");
        self.f32(10.0);
        self.block(10, &[]);
        self.object_base();
    }

    fn words(&mut self, text: &str) {
        self.open("VtTextBlock");
        self.block(12, &[]);
        self.none();
        self.font();
        self.block(24, &[]);
        self.text(text);
        self.i32(500);
        self.i32(200);
        self.block(18, &[]);
        self.object_base();
    }

    fn section(&mut self, visible: bool, rect: [f32; 4], place: u16) {
        self.class("VtChartSection");
        self.block(8, &[(0, 100), (2, 100), (6, u16::from(visible))]);
        rect.into_iter().for_each(|v| self.f32(v));
        self.u16(place);
        self.none();
        self.object_base();
    }

    fn pen(&mut self, visible: bool, [low, high]: [u16; 2]) {
        self.block(22, &[(2, u16::from(visible)), (10, low), (12, high)]);
    }

    fn axis(&mut self, scale: Option<(f64, f64, u16)>, hidden: bool) {
        self.open("VtAxis");
        self.block(8, &[(0, u16::from(hidden)), (2, 1), (6, u16::from(scale.is_some()))]);
        for visible in [true, false, false] {
            self.pen(visible, [0, 0]);
        }
        self.f32(100.0);
        self.i32(0);
        self.none();
        self.open("VtArray");
        self.u16(1);
        self.collection_base();
        self.words("맨 위");
        self.block(34, &[]);
        if let Some((low, high, count)) = scale {
            self.out.extend(low.to_le_bytes());
            self.out.extend(high.to_le_bytes());
            self.block(8, &[(0, count), (6, 1)]);
        }
        self.block(16, &[(4, 1)]);
        self.object_base();
    }

    fn series(&mut self, name: &str, order: u16, [low, high]: [u16; 2], painter: u16, (style, index): (u16, u16)) {
        self.open("VtSeries");
        self.pen(true, [low, high]);
        self.pen(false, [0, 0]);
        // 붓: 방식, 색, 무늬의 색(파랑 255), 무늬의 번호
        self.block(18, &[(2, style), (6, low), (8, high), (14, 0x00ff), (16, index)]);
        self.none();
        self.none();
        self.block(66, &[(38, order)]);
        self.none();
        self.none();
        self.words(name);
        self.u16(0);
        self.none();
        self.none();
        self.block(4 + 2 + 34, &[]);
        self.none();
        self.block(22, &[]);
        self.u16(order);
        self.u16(27);
        for _ in 0..27 {
            self.u16(painter);
        }
        self.u16(0);
        self.block(10, &[]);
        self.object_base();
    }
}

const COLORS: [[u16; 2]; 2] = [[0x2010, 0x0030], [0x5040, 0x0060]];

/// 단색 붓
const PLAIN: (u16, u16) = (1, 0);

fn contents(kind: u16, painter: u16) -> Vec<u8> {
    dressed(kind, painter, PLAIN, None)
}

/// 두 계열과 두 항목이 든 차트. 차트의 크기는 6000×4000twip이다. `back`은 배경에 넣는 그러데이션의 방식이다.
fn dressed(kind: u16, painter: u16, brush: (u16, u16), back: Option<u16>) -> Vec<u8> {
    let mut w = Writer::default();
    w.block(40, &[]);
    w.class("VtChart");
    w.open("VtDataGrid");
    w.class("VtMatrix");
    w.collection_base();
    w.u16(3);
    w.u16(3);
    w.none();
    w.text("쌀");
    w.text("보리");
    w.text("봄");
    w.number(10.0);
    w.number(40.0);
    w.text("가을");
    w.number(30.0);
    w.number(20.0);
    w.block(8, &[(0, 1), (2, 1), (4, 2), (6, 2)]);
    w.u16(0);
    [0.0, 0.0, 6000.0, 4000.0].into_iter().for_each(|v| w.f32(v));
    match back {
        None => w.none(),
        Some(style) => {
            w.open("VtBackdrop");
            w.block(50, &[]);
            w.open("VtFill");
            // 빨강(255, 0, 0)에서 초록(0, 128, 0)으로
            w.block(34, &[(2, 1), (22, 0x00ff), (28, 0x8000), (32, style)]);
            w.none();
            w.u16(2);
            w.object_base();
            w.object_base();
        }
    }
    w.none();
    // 범례: 표시와 글꼴, 오른쪽
    w.open("VtChartLegend");
    w.font();
    w.block(10, &[]);
    w.section(true, [4500.0, 1700.0, 5900.0, 2300.0], 4);
    // 그림 영역: 막대 사이의 간격 1
    w.open("VtChartPlot");
    w.none();
    w.block(136, &[(14, 0x3f80)]);
    w.none();
    w.axis(None, false);
    w.axis(Some((0.0, 40.0, 4)), false);
    w.axis(None, true);
    w.axis(None, true);
    w.block(30, &[(0, 1), (4, 0x42b4)]);
    w.none();
    w.block(16, &[]);
    w.section(true, [100.0, 100.0, 4400.0, 3900.0], 1);
    w.open("VtArray");
    w.u16(2);
    w.collection_base();
    w.series("쌀", 0, COLORS[0], painter, brush);
    w.series("보리", 1, COLORS[1], painter, PLAIN);
    // 제목
    w.open("VtChartTitle");
    w.class("VtChartText");
    w.words("수확");
    w.section(true, [2000.0, 3300.0, 4000.0, 3900.0], 1);
    w.none();
    w.block(6, &[]);
    w.none();
    w.block(10, &[]);
    w.u16(kind);
    w.block(4, &[]);
    w.class("VtWindow");
    w.object_base();
    w.u16(0);
    w.out
}

const W: f64 = 30_000.0;
const H: f64 = 20_000.0;

#[test]
fn 격자의_열이_계열이_되고_저장된_색으로_그린다() {
    let drawn = draw(&contents(1, 1), W, H, &Ruler).expect("그려야 한다");
    let words = words(&drawn);
    for word in ["수확", "봄", "가을", "쌀", "보리", "0", "10", "20", "30", "40"] {
        assert!(words.contains(&word), "{word}: {words:?}");
    }
    let (rice, barley) = (
        filled(&drawn, rgb(0x10, 0x20, 0x30)),
        filled(&drawn, rgb(0x40, 0x50, 0x60)),
    );
    // 첫 도형은 범례의 네모다.
    assert_eq!((rice.len(), barley.len()), (3, 3));
    close(rice[2].height / rice[1].height, 3.0, 1e-6, "쌀의 가을과 봄");
    close(barley[1].height / rice[1].height, 4.0, 1e-6, "봄의 보리와 쌀");
    close(rice[1].x + rice[1].width, barley[1].x, 0.01, "나란한 막대");
    assert_eq!(drawn.omitted, []);
}

#[test]
fn 원형은_첫_행의_열을_조각으로_삼는다() {
    let drawn = draw(&contents(14, 24), W, H, &Ruler).expect("그려야 한다");
    // 10 : 40이므로 쌀은 12시에서 72도까지다. 폭은 반지름의 sin 72°이고 높이는 반지름이다.
    let slice = filled(&drawn, rgb(0x10, 0x20, 0x30))[1];
    close(
        slice.width / slice.height,
        72f64.to_radians().sin(),
        1e-3,
        "조각의 모양",
    );
    assert!(
        drawn.omitted.iter().any(|note| note.reason.contains("첫 행")),
        "{:?}",
        drawn.omitted
    );
}

#[test]
fn 모르는_종류와_끊긴_스트림은_이유를_말한다() {
    assert_eq!(
        draw(&contents(15, 25), W, H, &Ruler),
        Err(ChartError::UnsupportedKind("2차원 도넛".into()))
    );
    let whole = contents(1, 1);
    // 뒤의 창 정보는 그림에 쓰지 않으므로 거기까지만 있으면 된다.
    let needed = whole.len() - 40;
    for length in (0..needed).step_by(7) {
        assert!(draw(&whole[..length], W, H, &Ruler).is_err(), "{length}");
    }
}

#[test]
fn 배경의_그러데이션은_명세의_방향을_따른다() {
    // 명세의 표 80: 0 위에서 아래, 1 왼쪽에서 오른쪽, 2 가운데에서 바깥으로 네모, 3 가운데에서 바깥으로 타원
    let shape = |style: u16| {
        let drawn = draw(&dressed(1, 1, PLAIN, Some(style)), W, H, &Ruler).expect("그려야 한다");
        let fill = all(&drawn).into_iter().find_map(|item| match item {
            Item::Path(path) => match &path.fill {
                Some(Fill::Gradient(gradient)) => Some(gradient.clone()),
                _ => None,
            },
            _ => None,
        });
        let gradient = fill.expect("그러데이션");
        let ends = [gradient.stops[0], *gradient.stops.last().expect("끝")];
        assert_eq!(
            ends.map(|(at, paint)| (at, paint.color)),
            [(0.0, rgb(255, 0, 0)), (1.0, rgb(0, 128, 0))]
        );
        gradient.shape
    };
    let line = |shape: GradientShape| match shape {
        GradientShape::Linear { from, to } => (to.x - from.x, to.y - from.y),
        other => panic!("{other:?}"),
    };
    let (down, across) = (line(shape(0)), line(shape(1)));
    close(down.0, 0.0, 0.01, "위에서 아래의 가로");
    close(down.1, H, 0.01, "위에서 아래의 세로");
    close(across.0, W, 0.01, "왼쪽에서 오른쪽의 가로");
    close(across.1, 0.0, 0.01, "왼쪽에서 오른쪽의 세로");
    assert!(
        matches!(shape(2), GradientShape::Square { half_width, half_height, .. } if (half_width, half_height) == (W / 2.0, H / 2.0))
    );
    assert!(matches!(shape(3), GradientShape::Radial { .. }));
}

#[test]
fn 붓의_무늬와_빗금은_명세의_그림을_닮는다() {
    let covered = |brush: (u16, u16)| {
        let drawn = draw(&dressed(1, 1, brush, None), W, H, &Ruler).expect("그려야 한다");
        let tile = all(&drawn)
            .into_iter()
            .find_map(|item| match item {
                Item::Path(path) => match &path.fill {
                    Some(Fill::Pattern(pattern)) => Some(pattern.tile.clone()),
                    _ => None,
                },
                _ => None,
            })
            .expect("무늬");
        let front = tile.data.chunks(4).filter(|dot| **dot == [0, 0, 255, 255]).count();
        front as f64 * 100.0 / (tile.data.len() / 4) as f64
    };
    // 명세 31쪽의 그림에서 검은 점의 비율을 잰 값(%)
    let patterns = [76, 50, 24, 13, 7, 53, 50, 50, 50, 50, 74, 22, 26, 25, 25, 45, 37, 62];
    for (index, share) in (0..).zip(patterns) {
        close(covered((2, index)), f64::from(share), 4.0, &format!("무늬 {index}"));
    }
    for (index, share) in (0..).zip([13, 12, 12, 12, 26, 25]) {
        close(covered((3, index)), f64::from(share), 4.0, &format!("빗금 {index}"));
    }
    // 방식 0은 붓이 없는 것이다.
    let bare = draw(&dressed(1, 1, (0, 0), None), W, H, &Ruler).expect("그려야 한다");
    assert_eq!(filled(&bare, rgb(0x10, 0x20, 0x30)), []);
}

#[test]
fn 바꾼_스트림_이천_개에서_멈추지_않는다() {
    let sources = [contents(1, 1), contents(14, 24), dressed(1, 1, (3, 2), Some(2))];
    let mut state = 0xD134_2543_DE82_EF95_u64;
    let mut random = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % limit as u64) as usize
    };
    let extremes: [[u8; 2]; 6] = [
        [0xff, 0xff],
        [0, 0],
        [0x80, 0x7f],
        [0xc0, 0x7f],
        [0xff, 0x7f],
        [0, 0x80],
    ];
    let mut drawn = 0;
    for round in 0..2000 {
        let mut data = sources[round % 3].clone();
        for _ in 0..=random(3) {
            let at = random(data.len() - 1);
            data[at..at + 2].copy_from_slice(&extremes[random(6)]);
        }
        let Ok(chart) = draw(&data, W, H, &Ruler) else { continue };
        drawn += 1;
        for item in all(&chart) {
            if let Item::Path(path) = item {
                let area = bounds(path);
                assert!((area.x + area.y + area.width + area.height).is_finite());
            }
        }
    }
    assert!(drawn > 300, "{drawn}");
}
