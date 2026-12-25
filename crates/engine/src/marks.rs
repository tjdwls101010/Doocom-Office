//! 화면에만 보이는 것: 빈칸과 나눔과 설정의 자리, 테두리가 없는 칸과 글상자의 경계. 배치도 인쇄도 바꾸지 않는다.

use crate::{cmd::table::border_of, edit::floats, queries::kind_of, session::Session};
use doocom_geom::unit::HwpUnit;
use doocom_layout::{Page, PageLine, PageObject};
use doocom_model::{
    document::Document,
    field::FieldKind,
    number::PageEdge,
    object::Object,
    paragraph::{Control, ControlKind, LINE_BREAK, Paragraph, Setting, TAB},
    style::Border,
};
use serde::Serialize;

/// 글자 하나 자리의 부호
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Sign {
    Space,
    Tab,
    LineBreak,
    ParagraphEnd,
}

/// 부호 하나의 자리(포인트). `y`와 `height`는 그 줄의 것이다.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Mark {
    pub sign: Sign,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// 보이지 않는 설정이 놓인 자리와 그 이름
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tag {
    pub text: String,
    pub x: f64,
    pub y: f64,
}

/// 테두리가 없는 변 하나
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct BareLine {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Marks {
    pub signs: Vec<Mark>,
    pub tags: Vec<Tag>,
    pub lines: Vec<BareLine>,
}

impl Session {
    /// 쪽 하나의 부호와 보이지 않는 선
    pub fn marks(&mut self, page: usize) -> Marks {
        let pages = self.active_pages();
        let Some(page) = pages.iter().nth(page) else {
            return Marks::default();
        };
        let mut out = Marks::default();
        for line in page.lines() {
            signs(page, line, &mut out);
        }
        for own in page.objects() {
            bare_lines(self.document(), own, &mut out.lines);
        }
        out
    }
}

fn points(own: f64) -> f64 {
    own / 100.0
}

fn signs(page: &Page, line: &PageLine, out: &mut Marks) {
    let edges = page.edges_of(line);
    let (y, height) = (points(page.top_of(line)), points(f64::from(line.line.height.0)));
    let mut put = |sign, from: usize, to: usize| {
        out.signs.push(Mark {
            sign,
            x: points(edges[from]),
            y,
            width: points(edges[to] - edges[from]),
            height,
        });
    };
    let last = edges.len() - 1;
    let units = &line.paragraph.units()[line.line.start..line.end];
    for (index, unit) in units.iter().enumerate() {
        let next = (index + 1).min(last);
        match *unit {
            0x20 | 0xA0 | 0x3000 => put(Sign::Space, index, next),
            TAB => put(Sign::Tab, index, next),
            LINE_BREAK => put(Sign::LineBreak, index, index),
            _ => {}
        }
    }
    if line.last {
        put(Sign::ParagraphEnd, last, last);
    }
    if line.first {
        for (is_there, text) in breaks(&line.paragraph) {
            if is_there {
                out.tags.push(Tag {
                    text: text.into(),
                    x: points(edges[0]),
                    y,
                });
            }
        }
    }
    let controls = line.paragraph.controls();
    let inside = controls.filter(|(at, _)| (line.line.start..line.end.max(line.line.start + 1)).contains(at));
    for (at, control) in inside {
        let Some(text) = name(control) else { continue };
        out.tags.push(Tag {
            text,
            x: points(edges[(at - line.line.start).min(last)]),
            y,
        });
    }
}

fn breaks(own: &Paragraph) -> [(bool, &'static str); 4] {
    let own = own.breaks;
    [
        (own.section, "구역 나눔"),
        (own.page && !own.section, "쪽 나눔"),
        (own.columns && !own.section, "다단 설정 나눔"),
        (own.column, "단 나눔"),
    ]
}

/// 화면에 스스로 보이지 않는 컨트롤의 이름. 보이는 것이면 없다. 떠 있는 개체는 보이지만 어디에 달렸는지는 보이지 않는다.
fn name(own: &Control) -> Option<String> {
    let text = match (&own.setting, own.kind) {
        (Some(Setting::Columns(_)), _) => "단 설정",
        (Some(Setting::NewNumber(_)), _) => "새 번호",
        (Some(Setting::PageNumber(_)), _) => "쪽 번호",
        (Some(Setting::PageParity(_)), _) => "홀짝 조정",
        (Some(Setting::Hidden(_)), _) => "감추기",
        (Some(Setting::HeaderFooter(own)), _) if own.edge == PageEdge::Bottom => "꼬리말",
        (Some(Setting::HeaderFooter(_)), _) => "머리말",
        (Some(Setting::Bookmark(name)), _) => return Some(format!("책갈피: {name}")),
        (Some(Setting::IndexMark { first, .. }), _) => return Some(format!("찾아보기: {first}")),
        (Some(Setting::HiddenComment), _) => "숨은 설명",
        (Some(Setting::TitleMark { listed: true }), _) => "제목 차례",
        (Some(Setting::TitleMark { listed: false }), _) => "차례 숨기기",
        (Some(Setting::Field(own)), ControlKind::FieldBegin) => match own.kind {
            FieldKind::ClickHere => "누름틀",
            FieldKind::Hyperlink => "링크",
            FieldKind::Bookmark => return Some(format!("책갈피: {}", own.name)),
            FieldKind::Memo => "메모",
            FieldKind::Formula => "계산식",
            FieldKind::CrossReference => "상호 참조",
            _ => "필드",
        },
        (_, ControlKind::SectionStart) => "구역 설정",
        _ if floats(own) => match kind_of(own) {
            "table" => "표",
            "picture" => "그림",
            "text_box" => "글상자",
            "equation" => "수식",
            "embedded" => "차트나 OLE",
            _ => "도형",
        },
        _ => return None,
    };
    Some(text.to_owned())
}

/// 테두리가 없는 칸의 변과 글상자의 네 변. 맞닿은 이웃 칸이 선을 그은 변은 이미 보이므로 뺀다.
fn bare_lines(document: &Document, own: &PageObject, out: &mut Vec<BareLine>) {
    let unit = |own: HwpUnit| points(f64::from(own.0));
    if let Some(Object::Shape(shape)) = own.control.object.as_deref()
        && shape.text.is_some()
        && shape.line.is_none()
    {
        let (left, top) = (unit(own.area.left), unit(own.area.top));
        let (right, bottom) = (left + unit(own.area.width), top + unit(own.area.height));
        out.extend(around(left, top, right, bottom));
    }
    let Some(table) = own.control.table.as_deref() else {
        return;
    };
    // 왼쪽, 오른쪽, 위, 아래의 선이 있는가
    let cells: Vec<([f64; 4], [bool; 4])> = own
        .cells
        .iter()
        .filter_map(|(cell, area)| {
            let border = border_of(document, table.cells.get(*cell)?.border_fill);
            let has = |own: &Option<Border>| own.is_some();
            let (left, top) = (unit(area.left), unit(area.top));
            Some((
                [left, left + unit(area.width), top, top + unit(area.height)],
                [
                    has(&border.left),
                    has(&border.right),
                    has(&border.top),
                    has(&border.bottom),
                ],
            ))
        })
        .collect();
    /// 이웃한 칸의 변은 반올림 때문에 조금 어긋난다.
    const NEAR: f64 = 0.3;
    for ([left, right, top, bottom], has) in &cells {
        let sides = around(*left, *top, *right, *bottom);
        for (side, line) in sides.into_iter().enumerate() {
            // 맞은편 이웃: 왼쪽 변은 그 칸의 오른쪽 변과 만난다.
            let facing = side ^ 1;
            let is_upright = side < 2;
            let at = [left, right, top, bottom][side];
            let (from, to) = if is_upright { (top, bottom) } else { (left, right) };
            let covers = cells.iter().any(|(other, has)| {
                let (low, high) = if is_upright {
                    (other[2], other[3])
                } else {
                    (other[0], other[1])
                };
                has[facing] && (other[facing] - at).abs() < NEAR && low <= from + NEAR && high >= to - NEAR
            });
            // 두 칸이 나누어 갖는 변은 오른쪽이나 아래 칸이 한 번만 긋는다.
            let is_shared = side % 2 == 1
                && cells.iter().any(|(other, has)| {
                    let (low, high) = if is_upright {
                        (other[2], other[3])
                    } else {
                        (other[0], other[1])
                    };
                    !has[facing]
                        && (other[facing] - at).abs() < NEAR
                        && (low - from).abs() < NEAR
                        && (high - to).abs() < NEAR
                });
            if !has[side] && !covers && !is_shared {
                out.push(line);
            }
        }
    }
}

/// 네모의 왼쪽, 오른쪽, 위, 아래 변
fn around(left: f64, top: f64, right: f64, bottom: f64) -> [BareLine; 4] {
    let line = |x1, y1, x2, y2| BareLine { x1, y1, x2, y2 };
    [
        line(left, top, left, bottom),
        line(right, top, right, bottom),
        line(left, top, right, top),
        line(left, bottom, right, bottom),
    ]
}
