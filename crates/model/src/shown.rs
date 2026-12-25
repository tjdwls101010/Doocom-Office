//! 글에 있지만 그대로 보이지 않는 글자: 누름틀의 안내문, 변경 추적으로 지우거나 넣은 글. 규칙은 `docs/layout-rules.md`의 「보이지 않는 글과 표시」에 있다.

use crate::{
    field::FieldKind,
    mark::ChangeKind,
    paragraph::{Control, ControlKind, Inline, OBJECT, Paragraph, Setting, has_inline},
    source_token::SourceToken,
};
use std::borrow::Cow;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shown {
    #[default]
    Plain,
    /// 자리도 차지하지 않는다.
    Hidden,
    /// 누름틀의 안내문. 화면에만 보인다.
    Guide,
    Inserted,
    /// 지웠지만 감추지 않은 글
    Deleted,
}

/// 채우지 않은 누름틀 하나. 안의 글은 비었거나 안내문이라 문서의 내용이 아니다.
pub struct Blank {
    /// 시작하는 컨트롤의 자리
    pub begin: usize,
    /// 끝나는 컨트롤의 자리
    pub end: usize,
    pub guide: String,
}

impl Blank {
    /// 두 컨트롤의 안쪽인가. 여기에 글을 넣으면 누름틀을 채우는 것이다.
    pub fn holds(&self, at: usize) -> bool {
        self.begin < at && at <= self.end
    }
}

fn starts_click_here(own: &Control) -> bool {
    own.field().is_some_and(|own| own.kind == FieldKind::ClickHere)
}

/// 이 문단 안에서 끝나는, 안이 비었거나 안내문만 든 누름틀들. 옛 한글의 파일에는 내용을 고쳤다는 표시가 없기도 해서 글까지 견준다.
pub fn blanks(paragraph: &Paragraph) -> Vec<Blank> {
    if !paragraph.controls().any(|(_, own)| starts_click_here(own)) {
        return vec![];
    }
    let mut out = vec![];
    let controls: Vec<_> = paragraph.controls().collect();
    for (nth, (begin, control)) in controls.iter().enumerate() {
        let Some(click) = control
            .field()
            .and_then(|own| Some((own.modified, own.as_click_here()?)))
        else {
            continue;
        };
        let end = controls[nth..]
            .iter()
            .find(|(_, own)| own.kind == ControlKind::FieldEnd && own.pair == control.pair);
        let Some((end, _)) = end else { continue };
        let (modified, click) = click;
        let inside = &paragraph.units()[begin + 1..*end];
        let guide = || click.guide.replace("\r\n", "\n").encode_utf16().collect::<Vec<u16>>();
        if !click.guide.is_empty() && (inside.is_empty() || !modified && inside == guide()) {
            out.push(Blank {
                begin: *begin,
                end: *end,
                guide: click.guide.replace(['\r', '\n'], " "),
            });
        }
    }
    out
}

/// 인쇄할 때와 화면에 보일 때의 줄이 다른가
pub fn differs_in_print(paragraph: &Paragraph) -> bool {
    !blanks(paragraph).is_empty()
}

/// 글이 없는 누름틀마다 안내문을 놓을 자리와 그 글. 자리는 시작하는 컨트롤의 것이다.
pub fn guides(paragraph: &Paragraph) -> impl Iterator<Item = (usize, String)> {
    let empty = |own: &Blank| own.begin + 1 == own.end;
    blanks(paragraph)
        .into_iter()
        .filter(empty)
        .map(|own| (own.begin, own.guide))
}

/// 글자 자리마다의 모습. 모두 그대로 보이면 비어 있다.
///
/// 성진: 앞 문단에서 시작한 변경 추적은 보지 못한다. 한글은 문단마다 나누어 적어서 개발용 문서에는 없다. 그런 문서를 보면 배치할 때 문단에 적어 둔다.
pub fn shown(paragraph: &Paragraph, printing: bool) -> Vec<Shown> {
    let changes = |own: &Control| matches!(own.setting, Some(Setting::Tracked(_)));
    let blanks = blanks(paragraph);
    if blanks.is_empty() && !paragraph.controls().any(|(_, own)| changes(own)) {
        return vec![];
    }
    let mut out = vec![Shown::Plain; paragraph.len()];
    for own in blanks {
        let look = if printing { Shown::Hidden } else { Shown::Guide };
        out[own.begin + 1..own.end].fill(look);
    }
    let mut open: Vec<(Option<SourceToken>, Shown)> = vec![];
    let mut from = 0;
    let mut fill = |open: &[(Option<SourceToken>, Shown)], range: std::ops::Range<usize>| {
        // 넣은 글을 다시 지운 곳은 지운 것이다.
        let look = open.iter().map(|(_, look)| *look).max_by_key(|look| match look {
            Shown::Hidden => 3,
            Shown::Deleted => 2,
            _ => 1,
        });
        if let Some(look) = look {
            let own = out[range].iter_mut().filter(|own| **own != Shown::Hidden);
            own.for_each(|own| *own = look);
        }
    };
    for (at, own) in paragraph.controls().filter(|(_, own)| own.kind == ControlKind::Mark) {
        fill(&open, from..at);
        from = at;
        match &own.setting {
            Some(Setting::Tracked(change)) => open.extend(match change.kind {
                ChangeKind::Deleted if change.hidden => Some((own.pair, Shown::Hidden)),
                ChangeKind::Deleted => Some((own.pair, Shown::Deleted)),
                // 한글은 넣은 글을 표시 없이 인쇄한다.
                ChangeKind::Inserted if !printing => Some((own.pair, Shown::Inserted)),
                _ => None,
            }),
            _ => open.retain(|(pair, _)| *pair != own.pair),
        }
    }
    fill(&open, from..paragraph.len());
    out
}

/// 앞 문단의 끝을 지워 거기에 이어졌고 보이는 것도 없는 문단인가. 그러면 줄이 없다.
pub fn vanishes(paragraph: &Paragraph) -> bool {
    if !paragraph.merged {
        return false;
    }
    let shown = shown(paragraph, true);
    let hidden = |at: usize| shown.get(at) == Some(&Shown::Hidden);
    let mut units = paragraph.units().iter().enumerate();
    units.all(|(at, unit)| hidden(at) || *unit == OBJECT)
        && paragraph
            .controls()
            .all(|(at, own)| hidden(at) || !own.kind.is_object())
}

/// 문서의 내용이 아닌 글: 누름틀의 안내문과 변경 추적으로 지운 글
fn is_dead(own: Option<&Shown>) -> bool {
    matches!(own, Some(Shown::Guide | Shown::Hidden | Shown::Deleted))
}

/// 문서의 내용만 남긴 문단. 뺄 것이 없으면 그대로 빌려준다.
pub fn live(paragraph: &Paragraph) -> Cow<'_, Paragraph> {
    let shown = shown(paragraph, false);
    if !shown.iter().any(|own| is_dead(Some(own))) {
        return Cow::Borrowed(paragraph);
    }
    let mut out = paragraph.clone();
    for at in (0..shown.len()).rev().filter(|at| is_dead(shown.get(*at))) {
        out.remove(at..at + 1);
    }
    Cow::Owned(out)
}

/// 사람이 문서의 내용으로 읽는 글. 컨트롤이 빠지고 탭과 줄 나눔은 남는다. 겹친 글자와 덧말의 본말은 글이다.
pub fn live_text(paragraph: &Paragraph, range: std::ops::Range<usize>) -> String {
    let shown = shown(paragraph, false);
    let mut out = String::new();
    let mut inlines = paragraph.inlines()[paragraph.inline_index(range.start)..].iter();
    let mut units = vec![];
    for at in range {
        let unit = paragraph.units()[at];
        let inline = has_inline(unit).then(|| inlines.next()).flatten();
        if is_dead(shown.get(at)) {
            continue;
        }
        match inline {
            Some(Inline::Control(own)) => units.extend(own.letters().unwrap_or_default().encode_utf16()),
            _ => units.push(unit),
        }
    }
    out.extend(char::decode_utf16(units).map(|own| own.unwrap_or(char::REPLACEMENT_CHARACTER)));
    out
}
