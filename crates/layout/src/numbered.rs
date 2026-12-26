//! 쪽마다 본문 줄의 번호. 여백에 보이는 번호와 상태줄이 말하는 줄이 이 셈 하나를 쓴다.

use crate::pages::{Page, PageLine, Pages};
use doocom_model::position::ParagraphPath;
use std::collections::HashSet;

/// 여백에 번호를 적을 본문의 줄 하나
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumberedLine {
    /// 쪽마다 1부터 센 번호. 단이 여럿이면 앞 단에 이어 센다.
    pub number: usize,
    /// 줄이 든 단의 왼쪽 끝
    pub left: f64,
    /// 단의 왼쪽에 빈 폭: 앞 단이나 종이의 끝까지
    pub room: f64,
    /// 글의 기준선
    pub baseline: f64,
}

impl Page {
    /// 이 쪽에 놓인 본문의 줄들. 표, 글상자, 각주, 머리말 안의 줄은 세지 않는다.
    pub fn numbered_lines(&self) -> Vec<NumberedLine> {
        // 한 쪽에서 단 설정이 바뀌면 위아래로 다른 단이 놓인다. 단의 네모는 쪽의 끝까지 적혀 있기도 해서, 나란한지는 글이 놓인 높이로 본다.
        let mut columns: Vec<(usize, f64, f64)> = vec![];
        for line in self.lines().iter().filter(|own| own.path.is_body()) {
            let (top, bottom) = (self.top_of(line), self.top_of(line) + f64::from(line.line.height.0));
            match columns.iter_mut().find(|(frame, ..)| *frame == line.frame) {
                Some((_, first, last)) => (*first, *last) = (first.min(top), last.max(bottom)),
                None => columns.push((line.frame, top, bottom)),
            }
        }
        let room = |line: &PageLine| {
            let left = f64::from(self.frame_of(line).left.0);
            let (_, top, bottom) = columns
                .iter()
                .find(|(frame, ..)| *frame == line.frame)
                .copied()
                .unwrap_or_default();
            let beside = columns.iter().filter(|(_, first, last)| *first < bottom && *last > top);
            let rights = beside.filter_map(|(frame, ..)| {
                let own = self.frames().get(*frame)?;
                Some(f64::from((own.left + own.width).0))
            });
            left - rights.filter(|right| *right <= left).fold(0.0, f64::max)
        };
        let mut out: Vec<NumberedLine> = vec![];
        for (line, number) in counted(self.lines().iter().map(|own| (self, own)), |path| path.is_body()) {
            if out.last().is_some_and(|last| last.number == number) {
                continue;
            }
            out.push(NumberedLine {
                number,
                left: f64::from(self.frame_of(line).left.0),
                room: room(line),
                baseline: self.top_of(line) + f64::from(line.line.baseline.0),
            });
        }
        out
    }
}

impl Pages {
    /// `page`쪽(0부터) `lines()`의 `index`째 줄의 번호. 본문의 줄이면 여백에 보이는 번호이고, 아니면 그 칸이나 글 안의 몇 번째 줄인가다. 칸이 앞쪽에서 이어졌으면 앞쪽의 줄부터 센다.
    pub fn line_number(&self, page: usize, index: usize) -> usize {
        let own = |page: usize| self.iter().nth(page);
        let Some(wanted) = own(page).and_then(|own| own.lines().get(index)) else {
            return 1;
        };
        let holds: Box<dyn Fn(&ParagraphPath) -> bool> = match wanted.path.is_body() {
            true => Box::new(ParagraphPath::is_body),
            false => {
                let owner = wanted.path.owner();
                Box::new(move |path| path.owner() == owner)
            }
        };
        let mut first = page;
        while !wanted.path.is_body()
            && first > 0
            && own(first - 1).is_some_and(|own| own.lines().iter().any(|line| holds(&line.path)))
        {
            first -= 1;
        }
        // 쪽마다 되풀이하는 제목 줄은 앞쪽에서 센 것이다. 되풀이한 것은 지나친다.
        let mut seen = HashSet::new();
        let lines = self.iter().skip(first).take(page + 1 - first).flat_map(|own| {
            let page: &Page = own;
            page.lines().iter().map(move |line| (page, line))
        });
        let lines = lines.filter(|(_, line)| !holds(&line.path) || seen.insert((line.path.clone(), line.line.start)));
        let here = |own: &PageLine| own.path == wanted.path && own.line.start == wanted.line.start;
        let found = counted(lines, &holds).find(|(line, _)| here(line));
        found.map_or(1, |(_, number)| number)
    }
}

/// 한 글에 든 줄들과 그 번호. 그림의 양옆으로 갈라진 두 토막은 눈에 한 줄이라 번호가 같다.
fn counted<'a>(
    lines: impl Iterator<Item = (&'a Page, &'a PageLine)>,
    holds: impl Fn(&ParagraphPath) -> bool,
) -> impl Iterator<Item = (&'a PageLine, usize)> {
    let mut last: Option<(*const Page, usize, f64)> = None;
    let mut number = 0;
    lines
        .filter(move |(_, line)| holds(&line.path))
        .map(move |(page, line)| {
            let here = Some((std::ptr::from_ref(page), line.frame, page.top_of(line)));
            if last != here {
                number += 1;
            }
            last = here;
            (line, number)
        })
}
