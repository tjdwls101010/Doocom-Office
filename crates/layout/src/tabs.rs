use crate::measure::Cell;
use doocom_geom::unit::HwpUnit;
use doocom_model::style::{LineKind, ParaShape, Styles, TabAlignment};

/// 탭 정지가 없을 때의 간격. 한글의 기본 탭이다.
const DEFAULT_TAB: i64 = 4000;
/// 다음 탭 자리가 줄 끝을 이만큼까지 넘으면 줄 끝에 맞추고, 더 넘으면 탭이 다음 줄로 간다. 문서 몇 개로 고른 어림값이다.
const OVERHANG: i64 = 100;

/// `ends` 가운데 하나가 나올 때까지의 폭. 마지막 글자의 자간은 세지 않는다.
fn text_until(cells: &[Cell], ends: &[char]) -> i64 {
    let own = cells
        .iter()
        .take_while(|cell| !cell.character.is_some_and(|c| ends.contains(&c)));
    let (sum, last) = own.fold((0, 0), |(sum, _), cell| {
        (sum + i64::from(cell.advance()), i64::from(cell.spacing))
    });
    sum - last
}

#[derive(Clone, Copy, Debug)]
struct Stop {
    at: i64,
    alignment: TabAlignment,
    leader: Option<LineKind>,
}

/// 규칙 "탭": 탭 자리는 문단 여백이 아니라 단이나 칸의 왼쪽 끝에서 잰다. 여기의 `x`는 모두 줄의 글이 시작하는 자리에서 잰 것이다.
#[derive(Clone, Debug)]
pub struct TabRuler {
    /// 단의 왼쪽 끝에서 글이 시작하는 자리까지
    base: i64,
    room: i64,
    /// 단의 왼쪽 끝에서 잰 탭 자리. 앞에서부터다.
    stops: Vec<Stop>,
    to_end: bool,
}

impl TabRuler {
    /// `margin`은 문단의 왼쪽 여백, `base`는 이 줄의 글이 시작하는 자리다.
    pub fn new(shape: Option<&ParaShape>, styles: &Styles, margin: HwpUnit, base: HwpUnit, room: HwpUnit) -> TabRuler {
        let own = shape.and_then(|shape| Some((shape, styles.tab_stops(shape.tab_stops)?)));
        let mut stops = vec![];
        if let Some((shape, tabs)) = own {
            let given = tabs.stops.iter();
            stops.extend(given.map(|stop| Stop {
                at: i64::from(styles.length(stop.position).0),
                alignment: stop.alignment,
                leader: stop.leader,
            }));
            // 내어쓰기한 자리에 저절로 생기는 탭
            let indent = styles.length(shape.indent);
            if tabs.auto_left && indent < HwpUnit::ZERO {
                stops.push(Stop {
                    at: i64::from((margin - indent).0),
                    alignment: TabAlignment::Left,
                    leader: None,
                });
            }
            stops.sort_by_key(|stop| stop.at);
        }
        TabRuler {
            base: i64::from(base.0),
            room: i64::from(room.0),
            stops,
            to_end: own.is_some_and(|(_, tabs)| tabs.auto_right),
        }
    }

    fn stop(&self, at: i64) -> Option<&Stop> {
        self.stops.iter().find(|stop| stop.at > at)
    }

    /// `x`에서 만난 탭의 빈자리를 채울 선
    pub fn leader(&self, x: i64) -> Option<LineKind> {
        self.stop(x + self.base)?.leader
    }

    fn next(&self, x: i64) -> (i64, TabAlignment) {
        let at = x + self.base;
        if let Some(stop) = self.stop(at) {
            return (stop.at - self.base, stop.alignment);
        }
        if self.to_end {
            return (self.room, TabAlignment::Right);
        }
        (
            (at.div_euclid(DEFAULT_TAB) + 1) * DEFAULT_TAB - self.base,
            TabAlignment::Left,
        )
    }

    /// `x`에서 만난 탭이 다음 줄로 가는가
    pub fn overflows(&self, x: i64) -> bool {
        let (stop, alignment) = self.next(x);
        // 오른쪽 탭의 자리가 줄 밖이면 줄 끝에 맞춘다. 차례의 쪽 번호가 그렇다.
        alignment == TabAlignment::Left && stop > self.room + OVERHANG
    }

    /// `x`에서 만난 탭이 끝나는 자리. `after`는 탭 뒤의 글자들이다.
    pub fn stop_after(&self, x: i64, after: &[Cell]) -> i64 {
        let (stop, alignment) = self.next(x);
        let end = stop.min(self.room.max(x));
        if alignment == TabAlignment::Left {
            return end;
        }
        let text = text_until(after, &['\t', '\n']);
        let lead = match alignment {
            TabAlignment::Center => text / 2,
            // 소수점이 없으면 글의 끝을 맞춘다.
            TabAlignment::Decimal => text_until(after, &['.', '\t', '\n']),
            _ => text,
        };
        (end - lead).min(self.room - text).max(x)
    }

    /// 줄 하나의 글자들에서 탭의 폭을 채운다.
    pub fn fill(&self, line: &mut [Cell]) {
        let mut x = 0;
        for at in 0..line.len() {
            if line[at].character == Some('\t') {
                let end = self.stop_after(x, &line[at + 1..]);
                line[at].width = (end - x) as i32;
            }
            x += i64::from(line[at].advance());
        }
    }
}
