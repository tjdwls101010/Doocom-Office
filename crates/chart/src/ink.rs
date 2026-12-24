//! 도형의 안을 채우는 것. 문서는 채울 곳에 대한 비율로 적으므로, 도형의 상자가 정해지는 [`Ink::over`]에서 좌표로 바꾼다.

use crate::pen::at;
use crate::theme::shade;
use doocom_geom::drawing::*;
use std::sync::Arc;

/// 무늬 한 장의 점의 수와, 점 하나를 96dpi 화면의 점으로 본 크기
const DOTS: usize = 8;
const DOT: f64 = 75.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Ink {
    Solid(Paint),
    Gradient {
        flow: Flow,
        /// 자리가 커지는 차례
        stops: Vec<(f64, Paint)>,
    },
    /// 한 장의 점들
    Pattern(Pixels),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flow {
    /// 오른쪽을 0으로 시계 방향으로 잰 각도(도). `scaled`이면 채울 곳의 가로세로 비를 따라 기운다.
    Line { angle: f64, scaled: bool },
    /// 초점(상자에 대한 비율)에서 가장 먼 모서리로 번지는 원
    Circle { focus: (f64, f64) },
    /// 초점에서 가장 먼 변으로 번지는 네모
    Square { focus: (f64, f64) },
}

impl From<Paint> for Ink {
    fn from(paint: Paint) -> Self {
        Ink::Solid(paint)
    }
}

impl Ink {
    pub fn pattern(rows: [u8; DOTS], front: Paint, back: Paint) -> Ink {
        let dot = |paint: Paint| {
            let opacity = (paint.opacity * 255.0).round().clamp(0.0, 255.0) as u8;
            [paint.color.red, paint.color.green, paint.color.blue, opacity]
        };
        let data: Vec<u8> = rows
            .iter()
            .flat_map(|row| (0..DOTS).map(move |x| row >> (DOTS - 1 - x) & 1 == 1))
            .flat_map(|on| dot(if on { front } else { back }))
            .collect();
        Ink::Pattern(Pixels {
            width: DOTS as u32,
            height: DOTS as u32,
            data: data.into(),
        })
    }

    /// 한 색만 쓸 수 있는 곳(선과 글자)에 쓰는 색
    pub fn flat(&self) -> Option<Paint> {
        match self {
            Ink::Solid(paint) => Some(*paint),
            Ink::Gradient { stops, .. } => stops.first().map(|(_, paint)| *paint),
            Ink::Pattern(_) => None,
        }
    }

    /// 입체의 옆면처럼 어두운 면에 쓰는 같은 채우기
    pub fn shaded(&self, factor: f64) -> Ink {
        let dark = |paint: Paint| Paint {
            color: shade(paint.color, factor),
            ..paint
        };
        match self {
            Ink::Solid(paint) => Ink::Solid(dark(*paint)),
            Ink::Gradient { flow, stops } => Ink::Gradient {
                flow: *flow,
                stops: stops.iter().map(|(at, paint)| (*at, dark(*paint))).collect(),
            },
            Ink::Pattern(tile) => {
                let data: Arc<[u8]> = tile
                    .data
                    .iter()
                    .enumerate()
                    .map(|(i, value)| {
                        if i % 4 == 3 {
                            *value
                        } else {
                            (f64::from(*value) * factor).round() as u8
                        }
                    })
                    .collect();
                Ink::Pattern(Pixels { data, ..*tile })
            }
        }
    }

    /// `area`를 차지하는 도형에 쓸 채우기
    pub fn over(self, area: Rect) -> Fill {
        let Rect { x, y, width, height } = area;
        let (flow, stops) = match self {
            Ink::Solid(paint) => return Fill::Solid(paint),
            Ink::Pattern(tile) => {
                let side = DOT * DOTS as f64;
                return Fill::Pattern(Pattern {
                    tile,
                    area: Rect {
                        x,
                        y,
                        width: side,
                        height: side,
                    },
                });
            }
            Ink::Gradient { flow, stops } => (flow, stops),
        };
        // 초점에서 상자의 가장 먼 변까지
        let reach = |(fx, fy): (f64, f64)| (width * fx.max(1.0 - fx), height * fy.max(1.0 - fy));
        let shape = match flow {
            Flow::Line { angle, scaled } => {
                let (sin, cos) = angle.to_radians().sin_cos();
                let (dx, dy) = if scaled {
                    (width * cos, height * sin)
                } else {
                    (cos, sin)
                };
                let length = dx.hypot(dy);
                let (dx, dy) = if length > 0.0 {
                    (dx / length, dy / length)
                } else {
                    (1.0, 0.0)
                };
                // 첫 색과 끝 색의 선이 상자의 모서리를 스친다.
                let half = ((width * dx).abs() + (height * dy).abs()) / 2.0;
                let middle = at(x + width / 2.0, y + height / 2.0);
                GradientShape::Linear {
                    from: at(middle.x - dx * half, middle.y - dy * half),
                    to: at(middle.x + dx * half, middle.y + dy * half),
                }
            }
            Flow::Circle { focus } => {
                let (far_x, far_y) = reach(focus);
                GradientShape::Radial {
                    center: at(x + width * focus.0, y + height * focus.1),
                    radius: far_x.hypot(far_y),
                }
            }
            Flow::Square { focus } => {
                let (half_width, half_height) = reach(focus);
                GradientShape::Square {
                    center: at(x + width * focus.0, y + height * focus.1),
                    half_width,
                    half_height,
                }
            }
        };
        Fill::Gradient(Gradient { shape, stops })
    }
}

/// 여덟 점 가운데 `count`개꼴로 켜는 차례(베이어 행렬)
fn dither(x: usize, y: usize) -> usize {
    let mut rank = 0;
    for bit in 0..3 {
        let (a, b) = (x >> bit & 1, y >> bit & 1);
        rank = rank << 2 | (a ^ b) << 1 | b;
    }
    rank
}

fn tile(on: impl Fn(usize, usize) -> bool) -> [u8; DOTS] {
    std::array::from_fn(|y| (0..DOTS).fold(0, |row, x| row << 1 | u8::from(on(x, y))))
}

/// `percent`%를 앞 색으로 덮는 점무늬
pub fn dots(percent: usize) -> [u8; DOTS] {
    let count = (percent * DOTS * DOTS + 50) / 100;
    tile(|x, y| dither(x, y) < count)
}

/// 명세에 이름이 정해진 무늬(ECMA-376 Part 1의 20.1.10.51). 명세는 그림만 싣고 점의 자리를 적지 않으므로 이름의 뜻대로 점을 놓았다.
pub fn preset(name: &str) -> Option<[u8; DOTS]> {
    if let Some(percent) = name.strip_prefix("pct") {
        return percent.parse().ok().filter(|percent| *percent <= 100).map(dots);
    }
    // 내려가는 빗금과 올라가는 빗금에서 몇째 줄인가
    let down = |x: usize, y: usize| (x + DOTS - y) % DOTS;
    let up = |x: usize, y: usize| (x + y) % DOTS;
    let from_middle = |x: usize, y: usize| x.abs_diff(4) + y.abs_diff(4);
    Some(match name {
        "horz" => tile(|_, y| y == 0),
        "ltHorz" => tile(|_, y| y % 4 == 0),
        "dkHorz" => tile(|_, y| y % 4 < 2),
        "narHorz" => tile(|_, y| y % 2 == 0),
        "dashHorz" => tile(|x, y| (y == 0 && x < 4) || (y == 4 && x >= 4)),
        "vert" => tile(|x, _| x == 0),
        "ltVert" => tile(|x, _| x % 4 == 0),
        "dkVert" => tile(|x, _| x % 4 < 2),
        "narVert" => tile(|x, _| x % 2 == 0),
        "dashVert" => tile(|x, y| (x == 0 && y < 4) || (x == 4 && y >= 4)),
        "dnDiag" => tile(|x, y| down(x, y) == 0),
        "ltDnDiag" => tile(|x, y| down(x, y) % 4 == 0),
        "dkDnDiag" => tile(|x, y| down(x, y) % 4 < 2),
        "wdDnDiag" => tile(|x, y| down(x, y) < 3),
        "dashDnDiag" => tile(|x, y| down(x, y) % 4 == 0 && y < 4),
        "upDiag" => tile(|x, y| up(x, y) == 0),
        "ltUpDiag" => tile(|x, y| up(x, y) % 4 == 0),
        "dkUpDiag" => tile(|x, y| up(x, y) % 4 < 2),
        "wdUpDiag" => tile(|x, y| up(x, y) < 3),
        "dashUpDiag" => tile(|x, y| up(x, y) % 4 == 0 && y < 4),
        "diagCross" => tile(|x, y| down(x, y) == 0 || up(x, y) == 0),
        "cross" | "lgGrid" => tile(|x, y| x == 0 || y == 0),
        "smGrid" => tile(|x, y| x % 4 == 0 || y % 4 == 0),
        "dotGrid" => tile(|x, y| (y == 0 && x % 2 == 0) || (x == 0 && y % 2 == 0)),
        "smCheck" => tile(|x, y| (x / 2 + y / 2) % 2 == 0),
        "lgCheck" => tile(|x, y| (x / 4 + y / 4) % 2 == 0),
        "trellis" => tile(|x, y| match y % 4 {
            1 => x % 4 == 1 || x % 4 == 2,
            3 => x % 4 == 0 || x % 4 == 3,
            _ => true,
        }),
        "horzBrick" => tile(|x, y| y % 4 == 0 || x == if y < 4 { 0 } else { 4 }),
        "diagBrick" => tile(|x, y| up(x, y) == 7 || (x == y && x < 4)),
        "solidDmnd" => tile(|x, y| from_middle(x, y) <= 3),
        "openDmnd" => tile(|x, y| from_middle(x, y) == 4),
        "dotDmnd" => tile(|x, y| from_middle(x, y) == 4 && y % 2 == 0),
        "zigZag" => tile(|x, y| y % 4 == if x < 4 { x } else { 7 - x }),
        // 아래의 무늬는 식으로 적기 어려워 점을 바로 적는다. 한 바이트가 한 줄이다.
        "wave" => [0x00, 0x18, 0x25, 0xc0, 0x00, 0x18, 0x25, 0xc0],
        "smConfetti" => [0x80, 0x08, 0x40, 0x02, 0x10, 0x01, 0x20, 0x04],
        "lgConfetti" => [0xb1, 0x30, 0x03, 0x1b, 0xd8, 0xc0, 0x0c, 0x8d],
        "plaid" => [0xaa, 0x55, 0xaa, 0x55, 0xf0, 0xf0, 0xf0, 0xf0],
        "sphere" => [0x77, 0x89, 0x8f, 0x8f, 0x77, 0x98, 0xf8, 0xf8],
        "weave" => [0x88, 0x54, 0x22, 0x45, 0x88, 0x14, 0x22, 0x51],
        "divot" => [0x00, 0x10, 0x08, 0x10, 0x00, 0x01, 0x80, 0x01],
        "shingle" => [0x03, 0x84, 0x48, 0x30, 0x0c, 0x02, 0x01, 0x01],
        _ => return None,
    })
}
