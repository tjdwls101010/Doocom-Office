//! 문단 하나를 새 글로 바꾼다.

use super::text::insert;
use crate::{
    address::Address,
    differ::{Hunk, hunks_within, is_letter},
    marked::{Marks, PARAGRAPH, Stretch},
    quote::quoted,
    registry::{Command, CommandError, Context},
};
use doocom_model::{
    field::FieldKind,
    paragraph::{ControlKind, LINE_BREAK, Paragraph},
    position::{ParagraphPath, Position},
    source_token::SourceToken,
    step::{Moved, Side, map_through},
    style::CharShapeId,
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::{collections::HashMap, sync::Arc};

/// 문단 새로 쓰기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rewrite {
    /// 바꿀 문단. 글자 자리는 적지 않는다.
    at: Address,
    /// 문단의 새 글 전체. 지금 글과 견줘 달라진 곳만 고친다. 모양이 섞인 문단은 읽을 때 받은 표식(`⟦1⟧굵은 글⟦/1⟧`)으로 감싼 글이 그 모양이 되고, 표식을 하나도 적지 않으면 남은 글자는 제 모양을 지킨다. 글 사이의 각주나 그림(`⟦n1⟧`)은 그 차례대로 적는다. 줄바꿈(\n)은 새 문단이 된다.
    text: String,
}

impl Command for Rewrite {
    const ID: &'static str = "text.rewrite";
    const TITLE: &'static str = "문단 새로 쓰기";
    const DESCRIPTION: &'static str = "문단을 새 글로 바꾼다. 앞뒤를 견줘 달라진 낱말만 고치므로 나머지 글자의 모양과 책갈피, 링크가 그대로 남는다. 새로 쓴 낱말은 그 자리에 있던 낱말의 모양을 따른다.";
    const EXAMPLE: &'static str = r#"{"at": "s1/p3", "text": "고쳐 쓴 문단의 글 전체"}"#;
    const FAILURES: &'static [&'static str] = &[
        "문단에 없는 표식을 적거나 닫지 않으면 실패하고, 있는 표식을 말한다.",
        "글 사이에 놓인 표, 그림, 각주, 채우지 않은 누름틀의 표식이 새 글에 빠지면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        if self.at.offset.is_some() {
            return Err(CommandError::BadParams(
                "`at`에 글자 자리(@)를 적지 않는다. 문단 전체를 바꾼다. 일부만 바꾸려면 `text.replace`를 부른다".into(),
            ));
        }
        let at = context.resolve(&self.at, Side::Before, |_| 0)?;
        let path = at.path;
        let document = context.draft.document.clone();
        let own = document
            .paragraph(&path)
            .ok_or_else(|| CommandError::Internal("문단이 없다".into()))?;
        let marks = Marks::of(&document, &path, own);
        let new = marks.parse(&self.text).map_err(CommandError::BadParams)?;
        let end = Position {
            path: path.clone(),
            offset: own.len(),
        };
        let mut last = None;
        // 뒤에서부터 고치면 앞의 자리가 밀리지 않는다.
        for (nth, stretch) in new.stretches.iter().enumerate().rev() {
            let edit = Edit {
                path: &path,
                own,
                marks: &marks,
                letters: marks.letters_of(nth),
                start: marks.stretch(nth).start,
                new: stretch,
                has_looks: new.has_looks,
            };
            let changed = edit.run(context)?;
            last = last.or(changed);
        }
        let units = new.stretches.iter().flat_map(|own| &own.units);
        let added = units.filter(|own| **own == PARAGRAPH).count();
        let paths = path.index()..=path.index() + added;
        let paths: Vec<_> = paths.map(|index| path.with_index(index)).collect();
        paths.iter().for_each(|path| drop_emptied(context, path, own));
        let after = paths.iter().filter_map(|path| context.draft.paragraph(path).cloned());
        let after: Vec<_> = after.collect();
        self.tell_losses(context, &after, own, &marks);
        // 가장 뒤의 고친 곳 다음에 커서를 둔다. 앞을 고치면서 밀렸을 수 있다.
        let Some((at, done)) = last else { return Ok(end) };
        match map_through(&context.draft.steps[done..], &at, Side::After) {
            Moved::To(at) | Moved::Deleted(at) => Ok(at),
        }
    }
}

impl Rewrite {
    /// 새 글에 남지 않은 모양과, 감싸던 글과 함께 사라진 링크를 말한다.
    fn tell_losses(&self, context: &mut Context<'_>, after: &[Arc<Paragraph>], own: &Paragraph, marks: &Marks<'_>) {
        let mut said = vec![];
        for (look, id) in marks.looks.iter().enumerate().skip(1) {
            let remains = |own: &Arc<Paragraph>| {
                own.shapes_in(own.text_start()..own.len())
                    .any(|(_, own)| marks.look_of(own) == Some(look))
            };
            if after.iter().any(remains) {
                continue;
            }
            let lost = own.shapes_in(own.text_start()..own.len()).find(|(_, own)| own == id);
            let text = lost.map_or(vec![], |(range, _)| own.units()[range].to_vec());
            let text: String = String::from_utf16_lossy(&text)
                .replace('\u{FFFC}', "")
                .chars()
                .take(20)
                .collect();
            said.push(format!(
                "{}: {}에 있던 글자 모양이 없어졌다. 남기려면 그 모양을 입힐 글을 `⟦{look}⟧…⟦/{look}⟧`로 감싼다",
                self.at,
                quoted(text)
            ));
        }
        let begins = |own: &Paragraph| {
            own.controls()
                .filter(|(_, own)| own.begins_pair() && own.kind != ControlKind::Bookmark)
                .count()
        };
        let gone = begins(own).saturating_sub(after.iter().map(|own| begins(own)).sum());
        if gone > 0 {
            said.push(format!(
                "{}: 글을 감싸던 링크나 형광펜 {gone}개가 그 글과 함께 없어졌다",
                self.at
            ));
        }
        said.into_iter().for_each(|own| context.say(own));
    }
}

/// 감싸던 글이 모두 없어진 링크와 형광펜을 없앤다. 두면 아무것도 없는 곳에 링크가 남는다. 처음부터 비어 있던 것과 누름틀은 둔다.
fn drop_emptied(context: &mut Context<'_>, path: &ParagraphPath, was: &Paragraph) {
    let empty = |own: &Paragraph| -> Vec<(usize, Option<SourceToken>)> {
        let controls: Vec<_> = own.controls().collect();
        let own = controls.windows(2).filter(|pair| {
            let ((at, begin), (end, other)) = (pair[0], pair[1]);
            at + 1 == end && begin.begins_pair() && begin.pair == other.pair
        });
        let own = own.filter(|pair| pair[0].1.field().is_none_or(|own| own.kind != FieldKind::ClickHere));
        own.map(|pair| (pair[0].0, pair[0].1.pair)).collect()
    };
    let before = empty(was);
    let now = context.draft.paragraph(path).map_or(vec![], |own| empty(own));
    for (at, pair) in now.into_iter().rev() {
        if !before.iter().any(|(_, own)| *own == pair) {
            context.draft.replace(path, at..at + 2, "", None);
        }
    }
}

/// 앵커와 앵커 사이의 글 하나를 새 글로
struct Edit<'a> {
    path: &'a ParagraphPath,
    own: &'a Paragraph,
    marks: &'a Marks<'a>,
    /// 옛 글자들의 자리
    letters: Vec<usize>,
    /// 글자가 없을 때 넣을 자리
    start: usize,
    new: &'a Stretch,
    has_looks: bool,
}

impl Edit<'_> {
    /// 고친 마지막 곳의 끝과, 그때까지의 걸음 수. 고친 것이 없으면 `None`이다.
    fn run(&self, context: &mut Context<'_>) -> Result<Option<(Position, usize)>, CommandError> {
        let old: Vec<u16> = self.letters.iter().map(|at| self.own.units()[*at]).collect();
        // 링크나 형광펜의 경계. 그 안팎의 글을 한 덩어리로 바꾸면 밖의 글이 링크가 된다.
        let borders = self
            .own
            .controls()
            .filter(|(_, own)| own.pair.is_some())
            .map(|(at, _)| at);
        let walls: Vec<usize> = borders
            .map(|at| self.letters.partition_point(|own| *own < at))
            .collect();
        let hunks = hunks_within(&old, &self.new.units, &walls);
        if self.has_looks {
            self.reshape(context, &hunks);
        }
        let mut last = None;
        for hunk in hunks.iter().rev() {
            let end = self.replace(context, hunk)?;
            last = last.or(Some((end, context.draft.steps.len())));
        }
        Ok(last)
    }

    /// 남는 글자들에 표식이 말하는 모양을 입힌다.
    fn reshape(&self, context: &mut Context<'_>, hunks: &[Hunk]) {
        let mut old = 0;
        let mut kept = vec![];
        let ends = hunks.iter().map(|own| (own.old.start, own.old.end, own.new.end));
        let mut new = 0;
        for (stop, next_old, next_new) in ends.chain([(self.letters.len(), 0, 0)]) {
            while old < stop {
                kept.push((self.letters[old], self.new.looks[new]));
                (old, new) = (old + 1, new + 1);
            }
            (old, new) = (next_old.max(old), next_new.max(new));
        }
        // 읽은 대로 적은 글자는 그대로 둔다. 번호가 없는 모양(빈칸)도 있으므로 모양이 아니라 적힌 번호로 견준다.
        let written: HashMap<usize, usize> = self.marks.written().into_iter().collect();
        kept.retain(|(at, look)| written.get(at) != Some(look));
        if kept.is_empty() {
            return;
        }
        context.draft.format(self.path, |own| {
            for (at, look) in kept {
                own.set_shape(at..at + 1, self.marks.looks[look]);
            }
        });
    }

    fn replace(&self, context: &mut Context<'_>, hunk: &Hunk) -> Result<Position, CommandError> {
        let at = |offset| Position {
            path: self.path.clone(),
            offset,
        };
        let gone = &self.letters[hunk.old.clone()];
        let before = hunk.old.start.checked_sub(1).map(|own| self.letters[own]);
        // 넣기만 하면 앞 글자를, 맨 앞이면 뒤 글자를 따른다. 낱말의 앞에 붙여 넣은 글자("백만"을 "이백만"으로)는 그 낱말을 따른다.
        let next = self.letters.get(hunk.old.end).copied();
        let is_letter_at = |own: Option<usize>| own.is_some_and(|own| is_letter(self.own.units()[own]));
        let starts_word = is_letter_at(next)
            && !is_letter_at(before)
            && self.new.units[hunk.new.clone()]
                .last()
                .is_some_and(|own| is_letter(*own));
        let beside = if starts_word { next } else { before.or(next) };
        let like = gone.first().copied().or(beside);
        let like = self.own.shape_at(like.unwrap_or(self.own.len()));
        let mut place = match (gone.first(), gone.last()) {
            (Some(first), Some(last)) => context.draft.delete(&at(*first), &at(last + 1), false),
            _ => at(before.map_or(self.start, |own| own + 1)),
        };
        let looks = &self.new.looks[hunk.new.clone()];
        let shape = |look: usize| match (look, self.has_looks) {
            (0, false) => like,
            // 감싸지 않은 새 글은 감싸지 않은 글의 모양이다.
            (look, _) => self.marks.looks[look],
        };
        let units = &self.new.units[hunk.new.clone()];
        let mut from = 0;
        for run in looks.chunk_by(|a, b| a == b) {
            let text = plain(&units[from..from + run.len()]);
            let shape: CharShapeId = shape(run[0]);
            place = insert(context, place, &text, Some(shape))?;
            from += run.len();
        }
        Ok(place)
    }
}

/// `text.insert`가 받는 글
fn plain(units: &[u16]) -> String {
    let own = units.iter().map(|unit| match *unit {
        PARAGRAPH => u16::from(b'\n'),
        LINE_BREAK => 0x2028,
        own => own,
    });
    String::from_utf16_lossy(&own.collect::<Vec<_>>())
}
