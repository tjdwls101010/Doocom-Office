//! 저장 보고의 자리를 주소로 옮긴다.
//!
//! 형식 crate는 자리를 사람이 읽는 말("구역 1 문단 3의 5번째 글자 안의 2번째 글 문단 1")로 적고, 앱은 그 문장을 그대로 보여 준다. CLI를 읽는 쪽은 그 자리를 다시 가리켜야 하므로 여기서 같은 말을 만드는 `save::place`로 문단을 되찾는다.

use crate::{
    address::{Address, ObjectAddress},
    inspect::word,
    queries::page_of,
    session::Session,
};
use doocom_model::{
    document::Document,
    paragraph::{Control, ControlKind, Paragraph},
    position::{ParagraphPath, Position},
    save::{self, SaveReport},
};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// 저장하면서 일이 생긴 곳 하나
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Affected {
    /// `inspect --at`에 줄 수 있는 주소. 문서의 한 곳이 아닌 것(파일에 든 스트림, 모양 표)이면 `None`이다.
    pub at: Option<String>,
    pub what: String,
}

/// 자리를 주소로 적은 저장 보고
#[derive(Clone, Debug, Serialize)]
pub struct LocatedReport {
    /// 원본 그대로 둔 것의 수
    pub preserved: usize,
    pub rewritten: Vec<Affected>,
    /// 글은 원본 그대로고 저장된 줄의 자리만 새로 적은 문단. 앞의 글이 바뀌어 밀린 것이라 고친 곳이 아니다.
    pub relined: Vec<Affected>,
    /// 주소는 고치기 전 문서의 것이다.
    pub removed: Vec<Affected>,
    pub lost: Vec<Affected>,
}

/// 형식 crate가 문단의 줄만 새로 적었을 때 쓰는 말
const LINES: &str = "줄 배치";

/// 형식 crate가 원본 없이 쓰지 못하는 컨트롤을 부르는 말. 뒤에 `ControlKind`의 이름이 온다.
const NOT_WRITTEN: &str = "원본이 없는 컨트롤 ";

impl Session {
    /// 저장 보고나 `SaveError::WouldLose`의 문장들을 주소와 내용으로 나눈다. 저장한 지금 문서에서 찾는다.
    pub fn located(&self, sentences: &[String]) -> Vec<Affected> {
        if sentences.is_empty() {
            return vec![];
        }
        let document = self.document();
        let places = places(document);
        let located = sentences.iter().map(|own| locate(document, &places, own).0);
        located.collect()
    }

    /// 저장 보고나 `SaveError::WouldLose`의 문장들을 사람이 읽을 말로. "3쪽 표 2개"처럼 쪽과 화면에서 부르는 이름으로 묶는다. 문단 번호는 화면에 없어 그것으로는 찾아갈 수 없다.
    ///
    /// 원문은 바꾸지 않는다. 같은 손실인지 가려내는 곳과 CLI의 주소 찾기가 그 글을 읽는다.
    pub fn losses_told(&mut self, sentences: &[String]) -> Vec<String> {
        let starts = self.page_starts();
        let document = self.document();
        let places = places(document);
        let mut told: Vec<(Option<usize>, String, bool, usize)> = vec![];
        for own in sentences {
            let (affected, control, at) = locate(document, &places, own);
            let page = at.and_then(|own| page_of(&starts, &own.path, own.offset));
            let kind = own.find(NOT_WRITTEN).map(|at| &own[at + NOT_WRITTEN.len()..]);
            let name = kind.map_or(affected.what, |kind| on_screen(kind, control.as_deref()).to_owned());
            let is_same = |other: &&mut (Option<usize>, String, bool, usize)| other.0 == page && other.1 == name;
            match told.iter_mut().find(is_same) {
                Some(other) => other.3 += 1,
                None => told.push((page, name, kind.is_some(), 1)),
            }
        }
        // 어느 쪽의 것인지 모르는 것은 끝에 둔다.
        told.sort_by_key(|own| own.0.unwrap_or(usize::MAX));
        let line = |(page, name, is_control, count): (Option<usize>, String, bool, usize)| {
            let place = page.map_or(String::new(), |page| format!("{page}쪽 "));
            match (is_control, count) {
                (true, _) => format!("{place}{name} {count}개"),
                (false, 1) => format!("{place}{name}"),
                (false, _) => format!("{place}{name} {count}곳"),
            }
        };
        told.into_iter().map(line).collect()
    }

    /// `before`는 고치기 전의 문서다. 지운 것은 지금 문서에 없으므로 거기서 찾는다.
    pub fn located_report(&self, report: &SaveReport, before: &Document) -> LocatedReport {
        // 지운 컨트롤을 형식 crate는 그 형식의 이름(`tbl`)으로만 말한다. 두 문서를 견주면 자리와 종류를 안다.
        let is_control = |own: &&String| own.chars().all(|c| c.is_ascii() && c != '/');
        let others: Vec<String> = report.removed.iter().filter(|own| !is_control(own)).cloned().collect();
        let controls = report.removed.len() - others.len();
        let mut removed = if controls > 0 {
            gone(before, self.document())
        } else {
            vec![]
        };
        if controls > 0 && removed.is_empty() {
            // 견주어 찾지 못해도 지워졌다는 것은 말한다.
            let what = format!("자리를 알 수 없는 컨트롤 {controls}개");
            removed.push(Affected { at: None, what });
        }
        removed.extend(self.located(&others));
        let (relined, rewritten) = self
            .located(&report.rewritten)
            .into_iter()
            .partition(|own| own.what == LINES);
        LocatedReport {
            preserved: report.preserved,
            rewritten,
            relined,
            removed,
            lost: self.located(&report.lost),
        }
    }
}

/// `before`에 있고 `after`에 없는 컨트롤. 함께 지워진 안쪽 것은 따로 적지 않는다.
fn gone(before: &Document, after: &Document) -> Vec<Affected> {
    let every = after.every_paragraph();
    let kept = every.flat_map(|(_, own)| own.controls().filter_map(|(_, own)| own.source).collect::<Vec<_>>());
    let kept: HashSet<_> = kept.collect();
    let is_gone = |own: &Control| own.source.is_some_and(|token| !kept.contains(&token));
    let mut out = vec![];
    for (path, paragraph) in before.every_paragraph() {
        let mut around = std::iter::successors(path.owner(), |(owner, _)| owner.path.owner());
        let within_gone = around.any(|(owner, _)| control_at(before, &owner).is_some_and(|own| is_gone(own)));
        for (offset, control) in paragraph.controls().filter(|(_, own)| !within_gone && is_gone(own)) {
            let at = Position {
                path: path.clone(),
                offset,
            };
            out.push(Affected {
                at: Some(address(before, &at)),
                what: word(control).to_owned(),
            });
        }
    }
    out
}

fn control_at<'a>(document: &'a Document, at: &Position) -> Option<&'a Arc<Control>> {
    let mut own = document.paragraph(&at.path)?.controls();
    own.find(|(offset, _)| *offset == at.offset).map(|(_, own)| own)
}

/// 개체면 개체의 주소, 주소로 부르지 않는 컨트롤이면 그 글자 자리
pub fn address(document: &Document, at: &Position) -> String {
    ObjectAddress::of(document, at).map_or_else(|| Address::at(document, at).to_string(), |own| own.to_string())
}

/// 저장 보고가 문단을 부르는 말마다의 문단
type Places<'a> = HashMap<String, (ParagraphPath, &'a Arc<Paragraph>)>;

fn places(document: &Document) -> Places<'_> {
    let every = document.every_paragraph();
    every.map(|(path, own)| (save::place(&path), (path, own))).collect()
}

/// 문장이 말하는 자리와 내용, 그것이 컨트롤이면 그 컨트롤, 그리고 문서에서의 자리
fn locate(
    document: &Document,
    places: &Places<'_>,
    sentence: &str,
) -> (Affected, Option<Arc<Control>>, Option<Position>) {
    // 자리 뒤에는 `: `나 `의 `가 오거나 아무것도 없다. 안쪽 문단의 자리에도 `의 `가 들 수 있어 가장 긴 것을 고른다.
    let ends = [": ", "의 "].into_iter().flat_map(|mark| sentence.match_indices(mark));
    let ends = ends.map(|(at, _)| at).chain([sentence.len()]);
    let found = ends.filter_map(|end| Some((end, places.get(&sentence[..end])?)));
    let Some((end, (path, paragraph))) = found.max_by_key(|(end, _)| *end) else {
        return (somewhere_else(sentence), None, None);
    };
    let rest = &sentence[end..];
    let (nth, what) = match rest.strip_prefix(": ") {
        Some(what) => (None, what),
        None => {
            let rest = rest.strip_prefix("의 ").unwrap_or(rest);
            let nth = rest
                .split_once("번째 컨트롤")
                .and_then(|(number, rest)| Some((number.parse::<usize>().ok()?, rest)));
            match nth {
                Some((nth, rest)) => (Some(nth), rest.strip_prefix(": ").unwrap_or("컨트롤")),
                None => (None, rest),
            }
        }
    };
    let kind = what.strip_prefix(NOT_WRITTEN);
    // `save::control_place`는 구역과 단의 정의를 빼고 세고, 하나뿐이면 몇 번째인지 적지 않는다.
    let is_counted = |own: &Control| !matches!(own.kind, ControlKind::SectionStart | ControlKind::Columns);
    let mut controls = paragraph.controls().filter(|(_, own)| is_counted(own));
    let control = match (nth, kind) {
        (Some(nth), None) => controls.nth(nth.saturating_sub(1)),
        // 순번 없이 적는 것 가운데 영역 표시처럼 문단의 컨트롤로 세지 않는 것이 있다. 말한 종류와 다르면 그것이 아니다.
        (Some(nth), Some(kind)) => controls
            .nth(nth.saturating_sub(1))
            .filter(|(_, own)| is_kind(own, kind)),
        (None, Some(kind)) => controls.find(|(_, own)| is_kind(own, kind)),
        (None, None) => None,
    };
    let affected = Affected {
        at: Some(match &control {
            Some((offset, _)) => address(
                document,
                &Position {
                    path: path.clone(),
                    offset: *offset,
                },
            ),
            None => Address::of(document, path).to_string(),
        }),
        what: match (kind, &control) {
            (Some(_), Some((_, own))) => format!("옮기지 못한 {}", explained(own)),
            (Some(_), None) => "옮기지 못한 컨트롤".to_owned(),
            (None, _) if what.is_empty() => "문단".to_owned(),
            (None, _) => what.to_owned(),
        },
    };
    let at = Position {
        path: path.clone(),
        offset: control.as_ref().map_or(0, |(offset, _)| *offset),
    };
    (affected, control.map(|(_, own)| own.clone()), Some(at))
}

/// 형식 crate가 적은 종류의 이름과 같은 것인가
fn is_kind(own: &Control, kind: &str) -> bool {
    format!("{:?}", own.kind) == kind
}

/// 화면과 메뉴에서 부르는 이름. `kind`는 형식 crate가 적은 `ControlKind`의 이름이고, 컨트롤을 찾았으면 그림과 글상자와 도형을 가른다.
fn on_screen(kind: &str, own: Option<&Control>) -> &'static str {
    match kind {
        "Table" => "표",
        "Shape" => match own.map(word) {
            Some("picture") => "그림",
            Some("text_box") => "글상자",
            Some("embedded") => "차트나 OLE 개체",
            _ => "그림이나 도형",
        },
        "Equation" => "수식",
        "HeaderFooter" => "머리말이나 꼬리말",
        "Note" => "각주나 미주",
        "Form" => "양식 개체",
        "FieldBegin" | "FieldEnd" => "누름틀이나 하이퍼링크 같은 필드",
        "Bookmark" => "책갈피",
        "Mark" => "형광펜이나 변경 추적 같은 표시",
        "PageNumber" => "쪽 번호",
        "Number" => "저절로 매기는 번호",
        "Overlap" => "글자 겹침",
        "Ruby" => "덧말",
        "HiddenComment" => "숨은 설명",
        "SectionStart" | "Columns" => "구역이나 단의 설정",
        _ => "종류를 모르는 것",
    }
}

/// 문단이 아닌 자리. 구역 하나를 말하는 것만 주소가 있다.
fn somewhere_else(sentence: &str) -> Affected {
    let section = sentence.strip_prefix("구역 ").and_then(|own| own.split_once("의 "));
    let section = section.and_then(|(number, what)| Some((number.parse::<usize>().ok()?, what)));
    Affected {
        at: section.map(|(number, _)| format!("s{number}")),
        what: section.map_or(sentence, |(_, what)| what).to_owned(),
    }
}

/// `inspect`가 쓰는 말. 이름만으로 무엇인지 알기 어려운 것은 풀어 적는다.
fn explained(own: &Control) -> String {
    let name = word(own);
    let more = match own.kind {
        ControlKind::Form => "양식 개체",
        ControlKind::FieldBegin => "누름틀이나 링크 같은 필드",
        ControlKind::FieldEnd => "필드의 끝",
        ControlKind::Bookmark => "책갈피",
        ControlKind::Mark => "형광펜 같은 표시",
        ControlKind::PageNumber => "쪽 번호",
        ControlKind::Number => "저절로 매기는 번호",
        ControlKind::Other => "종류를 모르는 것",
        _ => return name.to_owned(),
    };
    format!("{name}({more})")
}
