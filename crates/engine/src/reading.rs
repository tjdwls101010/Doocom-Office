//! AI가 읽은 문단과, 그 뒤에 사람이 고친 곳. 고치려던 문단을 사람이 고쳤으면 `Clash`가 막지만, 읽기만 한 문단은 막을 까닭이 없다. 대신 답이 옛 글을 보고 한 말일 수 있다고 알린다.

use crate::{
    address::Address,
    follow::{Trail, Walk},
    queries::{page_of, page_starts},
    session::Session,
};
use doocom_layout::Pages;
use doocom_model::{document::Document, position::ParagraphPath, step::Step};
use serde::Serialize;
use std::{
    cell::OnceCell,
    collections::{BTreeSet, HashMap, HashSet},
};

/// 일을 시작할 때의 문서와, 거기서 AI에게 글이 간 문단들
#[derive(Clone)]
pub struct Reading {
    start: Document,
    paths: BTreeSet<ParagraphPath>,
}

/// AI가 읽은 뒤에 사람이 글을 고친 곳들
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Outdated {
    /// 고치거나 지운 문단의 수
    pub count: usize,
    /// 지금도 있는 것들. 문서의 차례다.
    pub spots: Vec<OutdatedSpot>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OutdatedSpot {
    /// 답이 말하는 주소와 같은 문서의 것. 지금 문서의 어디인지는 `Session::place_since`로 푼다.
    pub at: Address,
    /// 지금 문서의 쪽
    pub page: Option<usize>,
}

/// 읽은 문단 가운데 사람이 고친 하나
pub(crate) struct Changed {
    /// 답이 보고 말하는 문서에서의 자리
    told: Address,
    /// 사람의 문서에서 간 곳. 지웠거나 어디인지 알 수 없으면 없다.
    now: Option<ParagraphPath>,
}

impl Reading {
    pub(crate) fn new(start: Document) -> Reading {
        Reading {
            start,
            paths: BTreeSet::new(),
        }
    }

    pub(crate) fn start(&self) -> &Document {
        &self.start
    }

    pub(crate) fn paths(&self) -> impl Iterator<Item = &ParagraphPath> {
        self.paths.iter()
    }

    /// `steps`를 지난 사본에서 읽은 문단들을 적는다. 그 걸음들이 새로 만든 문단은 사람이 고칠 수 없으므로 빠진다.
    pub(crate) fn add(&mut self, read: Vec<ParagraphPath>, steps: &[Step]) {
        if steps.is_empty() {
            self.paths.extend(read);
            return;
        }
        let walk = Walk::of(steps);
        let every = self.start.every_paragraph();
        let origins: HashMap<ParagraphPath, ParagraphPath> =
            every.filter_map(|(path, _)| Some((walk.path(&path)?, path))).collect();
        self.paths
            .extend(read.iter().filter_map(|own| origins.get(own).cloned()));
    }

    /// 고치지 않은 답이 끝났다. `session`은 지금 문서다.
    pub fn outdated(&self, session: &mut Session) -> Outdated {
        if session.is_at(&self.start) {
            return Outdated::default();
        }
        let changed = self.changed(&self.start, &[], session.document());
        told(changed, &session.pages().clone())
    }

    /// `now`는 사람의 문서이고, `steps`는 시작한 문서에서 AI의 사본 `work`로 간다.
    pub(crate) fn changed(&self, work: &Document, steps: &[Step], now: &Document) -> Vec<Changed> {
        if self.paths.is_empty() {
            return vec![];
        }
        let trail = Trail::loosely(&self.start, now);
        let walk = Walk::of(steps);
        // 오려 붙이거나 앞 문단에 이은 것에 딸려 가면 자리는 잃어도 글은 그대로 있다. 필요할 때 한 번만 모은다.
        let whole = OnceCell::new();
        let is_somewhere = |own: &str| {
            let texts = || {
                now.every_paragraph()
                    .map(|(_, own)| own.plain_text())
                    .collect::<HashSet<_>>()
            };
            own.trim().is_empty() || whole.get_or_init(texts).contains(own)
        };
        let changed = self.paths.iter().filter_map(|path| {
            let old = self.start.paragraph(path)?.plain_text();
            let here = trail.path(path);
            // 모양만 바꾼 것은 읽은 글이 낡은 것이 아니다.
            if here
                .and_then(|own| now.paragraph(own))
                .is_some_and(|own| own.plain_text() == old)
            {
                return None;
            }
            if here.is_none() && is_somewhere(&old) {
                return None;
            }
            // AI가 고치거나 지운 문단은 고친 곳으로 보인다.
            let mine = walk.path(path)?;
            (work.paragraph(&mine)?.plain_text() == old).then(|| Changed {
                told: Address::of(work, &mine),
                now: here.cloned(),
            })
        });
        changed.collect()
    }
}

/// 사람의 문서에서의 자리를 `steps`로 옮긴 것
pub(crate) fn moved(changed: Vec<Changed>, steps: &[Step]) -> Vec<Changed> {
    if changed.is_empty() {
        return changed;
    }
    let walk = Walk::of(steps);
    let own = changed.into_iter().map(|own| Changed {
        now: own.now.and_then(|own| walk.path(&own)),
        ..own
    });
    own.collect()
}

/// `pages`는 `changed`의 자리와 같은 문서의 것이다.
pub(crate) fn told(changed: Vec<Changed>, pages: &Pages) -> Outdated {
    if changed.is_empty() {
        return Outdated::default();
    }
    let starts = page_starts(pages);
    let count = changed.len();
    let mut spots: Vec<_> = changed
        .into_iter()
        .filter_map(|own| Some((own.now?, own.told)))
        .collect();
    spots.sort_by(|(one, _), (other, _)| one.cmp(other));
    let spots = spots.into_iter().map(|(path, at)| OutdatedSpot {
        at,
        page: page_of(&starts, &path, 0),
    });
    Outdated {
        count,
        spots: spots.collect(),
    }
}
