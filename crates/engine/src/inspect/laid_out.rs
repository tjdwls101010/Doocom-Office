//! 배치한 쪽에서 문단과 개체를 찾는다.

use super::{Part, View, cut, scope::Found};
use crate::{
    address::{Address, ObjectAddress},
    format::value::Length,
    registry::CommandError,
};
use doocom_geom::unit::HwpUnit;
use doocom_layout::{Page, PageLine, Pages};
use doocom_model::{
    document::Document,
    paragraph::ControlKind,
    position::{ParagraphPath, Position},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
};

/// 문단과 칸과 개체가 보이는 쪽들. 1부터 센다.
pub struct Whereabouts {
    lines: HashMap<ParagraphPath, BTreeSet<usize>>,
    cells: HashMap<(Position, usize), BTreeSet<usize>>,
    objects: HashMap<Position, BTreeSet<usize>>,
}

impl Whereabouts {
    pub fn of(pages: &Pages) -> Self {
        let mut out = Whereabouts {
            lines: HashMap::new(),
            cells: HashMap::new(),
            objects: HashMap::new(),
        };
        for (index, page) in pages.iter().enumerate() {
            for line in page.lines() {
                out.lines.entry(line.path.clone()).or_default().insert(index + 1);
            }
            for own in page.objects() {
                out.objects.entry(own.owner.clone()).or_default().insert(index + 1);
                for (cell, _) in &own.cells {
                    let key = (own.owner.clone(), *cell);
                    out.cells.entry(key).or_default().insert(index + 1);
                }
            }
        }
        out
    }

    /// 문단이 보이는 쪽들. 배치에 줄이 없는 것(머리말, 캡션)은 그것을 품은 것이 보이는 쪽이다.
    pub fn of_paragraph(&self, path: &ParagraphPath) -> BTreeSet<usize> {
        if let Some(own) = self.lines.get(path) {
            return own.clone();
        }
        let Some((owner, list)) = path.owner() else {
            return BTreeSet::new();
        };
        let cell = self.cells.get(&(owner.clone(), list)).cloned();
        cell.unwrap_or_else(|| self.of_object(&owner))
    }

    pub fn of_object(&self, at: &Position) -> BTreeSet<usize> {
        let own = self.objects.get(at).cloned();
        own.unwrap_or_else(|| self.of_paragraph(&at.path))
    }
}

/// 쪽마다 놓인 본문의 문단과, 넘친 곳
pub fn layout(document: &Document, pages: &Pages, within: &Found, view: &View) -> Result<Value, CommandError> {
    let holds = |page: &Arc<Page>| page.lines().iter().any(|line| within.holds(&line.path));
    let chosen = pages
        .iter()
        .enumerate()
        .filter(|(index, page)| view.shows([index + 1].into()) && (matches!(within, Found::Everything) || holds(page)));
    let (chosen, total, next) = cut(
        chosen.collect(),
        |(index, _)| (index + 1).to_string(),
        view,
        Part::Layout,
    )?;
    let pages = chosen.into_iter().map(|(index, page)| {
        let mut paragraphs: Vec<(&PageLine, usize, bool)> = vec![];
        for line in page.lines().iter().filter(|line| line.path.is_body()) {
            match paragraphs.last_mut().filter(|(first, _, _)| first.path == line.path) {
                Some((_, count, ends)) => (*count, *ends) = (*count + 1, line.last),
                None => paragraphs.push((line, 1, line.last)),
            }
        }
        let paragraphs = paragraphs.into_iter().map(|(first, lines, ends)| {
            let mut out = json!({ "at": Address::of(document, &first.path), "lines": lines });
            if !first.first {
                out["from_previous_page"] = json!(true);
            }
            if !ends {
                out["to_next_page"] = json!(true);
            }
            out
        });
        json!({
            "page": index + 1,
            "paragraphs": paragraphs.collect::<Vec<_>>(),
            "overflow": overflow(document, page),
        })
    });
    let pages: Vec<Value> = pages.collect();
    Ok(json!({ "total": total, "next": next, "pages": pages }))
}

/// 이만큼(1mm)까지는 넘친 것으로 보지 않는다. 테두리와 어림의 차이가 이보다 작다.
const SLACK: HwpUnit = HwpUnit(283);

/// 종이나 칸을 넘친 곳 하나
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Overflow {
    /// 문단이나 개체의 주소
    pub at: String,
    /// `paper`는 종이, `frame`은 칸이나 글상자
    pub beyond: &'static str,
    pub side: &'static str,
    pub by: Length,
}

/// 종이 밖으로 나간 개체와 글, 칸이나 글상자의 아래로 나간 글
pub fn overflow(document: &Document, page: &Page) -> Vec<Overflow> {
    let mut out = vec![];
    let paper = page.setup();
    for own in page.objects() {
        let right = own.area.left + own.area.width;
        let bottom = own.area.top + own.area.height;
        let sides = [
            ("left", HwpUnit::ZERO - own.area.left),
            ("top", HwpUnit::ZERO - own.area.top),
            ("right", right - paper.width),
            ("bottom", bottom - paper.height),
        ];
        for (side, over) in sides.into_iter().filter(|(_, over)| *over > SLACK) {
            if let Some(address) = ObjectAddress::of(document, &own.owner) {
                out.push(Overflow {
                    at: address.to_string(),
                    beyond: "paper",
                    side,
                    by: Length(over),
                });
            }
        }
    }
    let is_boxed = |path: &ParagraphPath| {
        path.owner().is_some_and(|(owner, _)| {
            let paragraph = document.paragraph(&owner.path);
            let control = paragraph.and_then(|own| own.controls().find(|(at, _)| *at == owner.offset));
            control.is_some_and(|(_, own)| matches!(own.kind, ControlKind::Table | ControlKind::Shape))
        })
    };
    let mut seen = BTreeSet::new();
    for line in page.lines() {
        let frame = page.frames()[line.frame];
        let bottom = line.line.top + line.line.height;
        // 본문의 줄은 아래 여백으로 조금 내려와도 잘리지 않는다. 종이를 벗어난 것만 넘친 것이다.
        let (beyond, over) = match is_boxed(&line.path) {
            true => ("frame", bottom - frame.height),
            false => ("paper", frame.top + bottom - paper.height),
        };
        if over > SLACK && seen.insert(line.path.clone()) {
            out.push(Overflow {
                at: Address::of(document, &line.path).to_string(),
                beyond,
                side: "bottom",
                by: Length(over),
            });
        }
    }
    out
}

/// 넘친 곳이 있는 쪽들
pub fn overflowing(document: &Document, pages: &Pages) -> Vec<usize> {
    let pages = pages.iter().enumerate();
    pages
        .filter(|(_, page)| !overflow(document, page).is_empty())
        .map(|(index, _)| index + 1)
        .collect()
}
