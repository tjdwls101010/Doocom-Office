//! 값축의 자동 범위와 눈금 단위. 근거는 값·높이·너비만 바꿔 한글로 찍은 `samples/issue8678`의 PDF다.

const MAX_TICKS: usize = 1000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

/// 축이 스스로 정한 값. 정하지 않은 것은 자동이다.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fixed {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
}

#[derive(Clone, Copy, Debug)]
pub struct Extent {
    pub min: f64,
    pub max: f64,
}

/// 자동 축의 끝에 두는 여유
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Room {
    /// 값의 5%를 더하고 올린다. 값이 위쪽에 몰리면 0이 아닌 곳에서 시작한다. 평면 차트의 규칙이다.
    Margin,
    /// 5%를 더하고 올리되 늘 0에서 시작한다. 쌓은 길이는 0에서 재야 뜻이 있다.
    FromZero,
    /// 올리기만 한다. 3차원 묶은 막대와 100% 쌓기의 규칙이다.
    Tight,
    /// 올린 뒤 한 칸을 더 둔다. 3차원 누적 세로 막대(12.3 → 0~20)에서 보인 규칙이다.
    ExtraStep,
}

impl Scale {
    pub fn intervals(&self) -> f64 {
        (self.max - self.min) / self.step
    }

    /// 범위 안의 위치. 0이 아래 끝, 1이 위 끝이다.
    pub fn position(&self, value: f64) -> f64 {
        let span = self.max - self.min;
        if span > 0.0 {
            ((value - self.min) / span).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    pub fn ticks(&self) -> Vec<f64> {
        let count = (self.intervals() + 1e-6).floor();
        if !count.is_finite() || count < 0.0 {
            return vec![self.min];
        }
        (0..=(count as usize).min(MAX_TICKS))
            .map(|i| {
                let value = self.min + i as f64 * self.step;
                // 0 근처의 찌꺼기가 "-0"이나 "1E-17"로 적히지 않게 한다.
                if value.abs() < self.step * 1e-6 { 0.0 } else { value }
            })
            .collect()
    }
}

/// 1·2·5의 배수를 작은 것부터 훑어 `fits`가 받아들이는 첫 단위를 쓴다.
pub fn choose(data: Extent, fixed: Fixed, room: Room, fits: impl Fn(&Scale) -> bool) -> Scale {
    let (low, high) = if data.min.is_finite() && data.max.is_finite() && data.min <= data.max {
        (data.min, data.max)
    } else {
        (0.0, 1.0)
    };
    let raised = (room == Room::Margin && fixed.min.is_none())
        .then(|| raised_floor(low, high))
        .flatten();
    let base = fixed.min.or(raised).unwrap_or(low.min(0.0));
    let mut top = fixed.max.unwrap_or(high.max(0.0));
    // 셈이 되지 않을 만큼 좁은 범위도 없는 것으로 본다.
    if top - base < 1e-150 {
        top = base + if base == 0.0 { 1.0 } else { base.abs() };
    }
    let span = top - base;
    let build = |step: f64| {
        let (mut min, mut max) = automatic(low, high, raised, step, room, span);
        if let Some(fixed) = fixed.min {
            min = fixed;
        }
        if let Some(fixed) = fixed.max {
            max = fixed;
        }
        if max <= min {
            max = min + step;
        }
        Scale { min, max, step }
    };
    if let Some(step) = fixed.step.filter(|step| *step > 0.0 && span / step <= MAX_TICKS as f64) {
        return build(step);
    }
    let first = (span / 1000.0).log10().floor() as i32;
    (first..first + 8)
        .flat_map(|power| [1.0, 2.0, 5.0].map(|n| tidy(n, power)))
        .filter(|step| *step > 0.0 && step.is_finite())
        .map(build)
        .find(fits)
        .unwrap_or(Scale {
            min: base,
            max: top,
            step: span,
        })
}

fn tidy(n: f64, power: i32) -> f64 {
    // 0.1을 여러 번 곱한 찌꺼기를 피하려고 음의 거듭제곱은 나눗셈으로 만든다.
    if power < 0 {
        n / 10f64.powi(-power)
    } else {
        n * 10f64.powi(power)
    }
}

/// 값이 모두 위쪽에 몰려 있으면 한글은 축을 0이 아닌 곳에서 시작한다.
///
/// 최댓값과의 차이가 20% 이상이거나 모두 같으면 0에서 시작한다(85·98은 75부터, 2·4.5는 0부터). 최댓값이 100보다 작으면 최솟값에서 최댓값의 10%를 뺀 곳(2.9·3 → 2.6)이고, 100 이상이면 최솟값 바로 아래(290·300 → 288)다.
fn raised_floor(low: f64, high: f64) -> Option<f64> {
    let spread = high - low;
    if low <= 0.0 || spread <= 0.0 || spread / high >= 0.2 {
        None
    } else if high >= 100.0 && spread / high < 1.0 / 6.0 {
        Some(low - spread * 0.05)
    } else {
        Some(low - high * 0.1)
    }
}

fn automatic(low: f64, high: f64, raised: Option<f64>, step: f64, room: Room, span: f64) -> (f64, f64) {
    let down = |value: f64| (value / step + 1e-9).floor() * step;
    let up = |value: f64| (value / step - 1e-9).ceil() * step;
    if let Some(floor) = raised {
        // 아래로 남는 칸이 3.2칸이면 한 칸 더 내리고(9.6·10.1 → 8) 3.4칸이면 두었다(9.7·10.2 → 8.5).
        let min = down(floor).min(down(high - 3.3 * step));
        let end = up(high);
        // 끝 눈금이 값에 0.2칸 안으로 붙으면 한 칸 더 둔다(9.9 → 10.5, 9.95 → 10).
        let max = if end - high <= step * (0.2 + 1e-9) {
            end + step
        } else {
            end
        };
        return (min, max);
    }
    let margin = if matches!(room, Room::Margin | Room::FromZero) {
        span * 0.05
    } else {
        0.0
    };
    let min = if low < 0.0 { down(low - margin) } else { 0.0 };
    let mut max = if high > 0.0 { up(high + margin) } else { 0.0 };
    if room == Room::ExtraStep && high > 0.0 {
        max += step;
    }
    (min, max)
}
