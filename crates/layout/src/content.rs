//! 놓을 것과 놓인 것. `flow`가 받고 내는 것이고, `layouter`가 쪽으로 펼친다.

use crate::{
    object::{Margins, Object},
    table::{Fragment, Piece, Slice},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{columns::Columns, paragraph::Paragraph, position::ParagraphPath, stored_layout::Line, style::Wrap};
use std::sync::Arc;

/// 놓을 차례가 된 문단
#[derive(Clone, Debug)]
pub(crate) struct Item {
    /// 다른 목록에서 온 문단(미주)의 길. 없으면 지금 놓는 목록에서 순번이 같은 문단이다.
    pub path: Option<ParagraphPath>,
    pub paragraph: Arc<Paragraph>,
    pub lines: Arc<[Line]>,
    pub rules: Rules,
    /// 글자처럼 취급하지 않는 개체와 그 자리
    pub objects: Vec<(usize, Arc<Object>)>,
    /// 이 문단과 그 안의 줄에 든 개체에 달린 각주. 앞의 것은 이 문단에서의 자리다.
    pub footnotes: Vec<(usize, Remark)>,
    /// 글자처럼 취급한 개체의 자리와 높이
    pub inlines: Vec<(usize, HwpUnit)>,
    pub wrap: Wrap,
    /// 줄을 나눈 단의 너비
    pub column: HwpUnit,
    pub columns: Vec<Arc<Columns>>,
    pub known: Known,
    /// 앞에 더 두는 간격. 미주의 것이다.
    pub gap: HwpUnit,
}

/// 문단 모양에서 배치가 쓰는 것
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Rules {
    pub before: HwpUnit,
    pub after: HwpUnit,
    pub margins: Margins,
    pub widow_orphan: bool,
    pub keep_with_next: bool,
    pub keep_lines: bool,
    pub starts_page: bool,
    pub starts_column: bool,
    /// 글이 없다.
    pub blank: bool,
    /// 글도 개체도 없다.
    pub empty: bool,
    /// 글이 없어도 줄이 개체에 밀린다: 들여쓰기, 문단 머리, 글자처럼 취급한 개체가 있다.
    pub yields: bool,
}

/// 저장된 배치에서 아는 것
#[derive(Clone, Debug)]
pub(crate) enum Known {
    /// 새로 나눈 줄이다. 연 순간의 이웃이 그대로면 앞 문단과의 차이는 안다.
    Ours(Option<Shift>),
    /// `lines`가 저장된 줄이고 이제 차이를 배운다.
    Stored,
    /// 저장된 줄과 배운 차이. 앞 문단이 달라졌으면 첫 줄의 것은 `first`에 없다.
    Learned {
        shifts: Arc<[Shift]>,
        first: Option<Shift>,
        /// 연 순간에 놓은 자리의 줄. 지금도 같으면 파일의 줄 정보를 그대로 둔다.
        placed: Arc<[Line]>,
        /// 이 목록에 저장된 자리를 믿지 않고 다시 놓은 줄이 있다.
        redone: bool,
    },
}

impl Default for Known {
    fn default() -> Self {
        Known::Ours(None)
    }
}

impl Known {
    pub fn at(&self, line: usize) -> Option<Shift> {
        match self {
            Known::Learned { shifts, .. } if line > 0 => shifts.get(line).copied(),
            Known::Learned { first, .. } | Known::Ours(first) if line == 0 => *first,
            _ => None,
        }
    }
}

/// 줄 하나의 저장된 자리와 우리 예측의 차이
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Shift {
    pub down: HwpUnit,
    /// 단의 맨 앞에 놓인 줄이라 `down`이 단의 위 끝에서 잰 것이다.
    pub opens: bool,
    /// `down`을 잴 때 줄이 막혀서 지나 내려온 개체의 수. 이것이 달라지면 `down`은 다른 곳에서 잰 것이다.
    pub passed: usize,
    /// `down`을 개체들의 밑이 아니라 거기 밀리기 전의 자리에서 쟀다. 개체에 밀리지 않고 제자리에 남는 빈 줄이고, 저장된 자리가 거기에 더 가깝다.
    pub unpushed: bool,
    pub turn: Turn,
    /// 단을 바꾼 것이 줄뿐이고, 거기 달린 개체는 앞 단에 남는가. 줄이 들어가지 않아 바꾼 것이면 모른다.
    pub apart: Option<bool>,
    /// 쪽 끝에서 넘친 빈 줄을 감추었는가. 감출 줄이 아니었으면 없다.
    pub hidden: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Turn {
    /// 우리 규칙대로다.
    #[default]
    Agreed,
    /// 한글도 우리도 이 줄에서 단을 바꾼다.
    Here,
    /// 들어갈 자리가 있는데 한글은 이 줄에서 단을 바꾼다.
    Forced,
    /// 줄은 들어가지만 거기 달린 개체가 통째로는 들어가지 않아 한글이 함께 넘겼다. 자리가 나면 넘기지 않는다.
    Whole,
    /// 넘친다고 보았는데 한글은 이 자리에 두었다. 이보다 아래로 밀리면 넘긴다.
    Stays(HwpUnit),
}

impl Turn {
    /// 한글이 이 줄에서 단을 바꾸었는가
    pub fn turns(self) -> bool {
        matches!(self, Turn::Here | Turn::Forced | Turn::Whole)
    }
}

/// 놓인 결과. 끝이 없는 단이면 `columns`가 하나다.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sheet {
    pub columns: Vec<Column>,
}

/// 단 하나에 놓인 것. 세로 자리는 단의 위 끝에서, 가로 자리는 단의 왼쪽 끝에서 잰다.
#[derive(Clone, Debug, Default)]
pub(crate) struct Column {
    pub page: usize,
    /// 본문의 왼쪽 위 끝에서 단까지
    pub left: HwpUnit,
    pub top: HwpUnit,
    pub width: HwpUnit,
    pub lines: Vec<Placed>,
    pub objects: Vec<Hung>,
    pub notes: Vec<Note>,
    /// 단 설정이 바뀔 때마다 늘어난다.
    pub block: usize,
    pub setting: Arc<Columns>,
}

/// 놓인 줄
#[derive(Clone, Debug)]
pub(crate) struct Placed {
    /// 놓은 문단들에서의 순번
    pub item: usize,
    pub line: Line,
    pub end: usize,
    pub first: bool,
    pub last: bool,
}

/// 놓인 개체. 자리는 바깥 여백과 캡션을 뺀 개체의 왼쪽 위 끝이다.
#[derive(Clone, Debug)]
pub(crate) struct Hung {
    pub item: usize,
    pub offset: usize,
    pub object: Arc<Object>,
    pub left: HwpUnit,
    pub top: HwpUnit,
    /// 쪽에서 나뉘는 표의 조각
    pub fragment: Option<Fragment>,
    /// 앞 쪽에서 이어진 조각
    pub continued: bool,
    /// 뒤 쪽으로 이어지는 조각
    pub goes_on: bool,
}

/// 각주 하나와 그것이 달린 곳
#[derive(Clone, Debug)]
pub(crate) struct Remark {
    /// 각주가 달린 문단
    pub paragraph: Arc<Paragraph>,
    /// 놓는 문단에서 각주가 달린 문단까지 거쳐 가는 개체들: 개체의 자리, 그 목록, 목록의 문단
    pub route: Vec<(usize, usize, usize)>,
    pub offset: usize,
    pub block: Arc<Block>,
}

/// 단의 아래에 놓인 각주 한 조각
#[derive(Clone, Debug)]
pub(crate) struct Note {
    pub item: usize,
    pub remark: Remark,
    /// `remark.block`의 줄 가운데 여기에 놓이는 것
    pub lines: std::ops::Range<usize>,
    pub height: HwpUnit,
}

impl Note {
    pub fn whole(item: usize, remark: Remark) -> Self {
        Note {
            item,
            lines: 0..remark.block.lines.len(),
            remark,
            height: HwpUnit::ZERO,
        }
    }
}

/// 끝이 없는 단에 놓인 문단 목록 하나
#[derive(Clone, Debug, Default)]
pub(crate) struct Block {
    pub items: Vec<Item>,
    pub lines: Vec<Placed>,
    pub objects: Vec<Hung>,
    pub height: HwpUnit,
    pub width: HwpUnit,
    /// 저장된 줄에서 쪽이 바뀐 자리. 그 뒤에 오는 줄의 순번이다.
    pub cuts: Vec<usize>,
    /// 달린 각주와 그것이 달린 문단
    pub remarks: Vec<(usize, Remark)>,
    /// 표가 나뉠 때 갈라지지 않는 것들. 위에서부터다.
    pub pieces: Vec<(Piece, Part)>,
}

/// `Block::pieces`의 하나가 무엇인가. 값은 `Block::lines`나 `Block::objects`의 순번이다.
#[derive(Clone, Debug)]
pub(crate) enum Part {
    Line(usize),
    Object(usize),
    /// 안에 든 표의 조각. 품은 칸이 쪽에서 나뉘면 안의 표도 나뉜다.
    Slice(usize, Slice),
}

impl Block {
    /// 표가 나뉠 때 갈라지지 않는 것들을 위에서부터 늘어놓는다.
    pub fn split(&mut self) {
        let lines = self.lines.iter().enumerate().map(|(index, placed)| {
            let lead = match placed.first {
                true => self.items[placed.item].rules.before,
                false => HwpUnit::ZERO,
            };
            let piece = Piece {
                top: placed.line.top,
                bottom: placed.line.top + placed.line.height,
                lead,
                tail: HwpUnit::ZERO,
                hangs: HwpUnit::ZERO,
            };
            (piece, Part::Line(index))
        });
        let mut out: Vec<(Piece, Part)> = lines.collect();
        let objects = self.objects.iter().enumerate();
        for (index, hung) in objects.filter(|(_, hung)| hung.object.fills_cell()) {
            let object = &hung.object;
            let top = (hung.top - object.body_top()).max(HwpUnit::ZERO);
            let bottom = top + object.outer_height();
            let hangs = object.frame.margin.bottom;
            let slices = object.slices();
            if slices.len() < 2 {
                let piece = Piece {
                    top,
                    bottom,
                    lead: HwpUnit::ZERO,
                    tail: HwpUnit::ZERO,
                    hangs,
                };
                out.push((piece, Part::Object(index)));
                continue;
            }
            let last = slices.len() - 1;
            for (at, own) in slices.into_iter().enumerate() {
                let piece = Piece {
                    top: if at == 0 { top } else { hung.top + own.top },
                    bottom: if at == last { bottom } else { hung.top + own.bottom },
                    // 이어지는 조각에도 표의 바깥 위 여백이 있다.
                    lead: if at == 0 {
                        HwpUnit::ZERO
                    } else {
                        object.frame.margin.top + own.lead
                    },
                    tail: own.tail,
                    hangs: own.hangs + if at == last { hangs } else { HwpUnit::ZERO },
                };
                out.push((piece, Part::Slice(index, own)));
            }
        }
        // 줄은 순번의 차례를 지킨다. 겹치거나 나란히 놓인 줄도 앞의 것부터 떼어 내야 나뉜 칸의 글이 이어진다.
        let mut reached = HwpUnit::ZERO;
        let mut keyed: Vec<(HwpUnit, (Piece, Part))> = vec![];
        for (piece, part) in out {
            if matches!(part, Part::Line(_)) {
                reached = reached.max(piece.top);
                keyed.push((reached, (piece, part)));
            } else {
                keyed.push((piece.top, (piece, part)));
            }
        }
        keyed.sort_by_key(|(key, (_, part))| (*key, !matches!(part, Part::Line(_))));
        self.pieces = keyed.into_iter().map(|(_, own)| own).collect();
    }

    /// 줄마다의 위아래 끝. 마지막 줄의 줄 간격은 세지 않는다.
    pub fn rows(&self) -> Vec<(HwpUnit, HwpUnit)> {
        let rows = self.lines.iter();
        rows.map(|placed| (placed.line.top, placed.line.top + placed.line.text_height))
            .collect()
    }
}
