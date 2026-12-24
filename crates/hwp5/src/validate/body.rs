//! 본문: 문단 머리와 하위 레코드, 글 속의 컨트롤과 컨트롤 머리, 문단 목록, 표

use super::Tables;
use crate::record::{
    CTRL_HEADER, LIST_HEADER, MEMO_LIST, PAGE_DEF, PARA_CHAR_SHAPE, PARA_HEADER, PARA_LINE_SEG, PARA_RANGE_TAG,
    PARA_TEXT, Record, TABLE, u16_at, u32_at, units, words,
};
use doocom_model::validate::{CellPlace, Findings, tiling_problem};

const FOOTNOTE_SHAPE: u16 = 74;
const PAGE_BORDER_FILL: u16 = 75;
const SHAPE_COMPONENT: u16 = 76;
const EQUATION: u16 = 88;
/// 바로 아래에 문단의 목록이 하나 있는 컨트롤: 머리말, 꼬리말, 각주, 미주, 숨은 설명
const WITH_LIST: [&[u8; 4]; 5] = [b"head", b"foot", b"fn  ", b"en  ", b"tcmt"];
/// 바탕쪽의 목록 머리에서 쓰이는 쪽의 자리. 3은 마지막 쪽이고 4부터는 1쪽부터의 번호다. 이런 바탕쪽은 구역 끝에만 있다.
const EXTENDED_AT: usize = 18;
const LAST_PAGE: usize = 3;
const MEMO_FIELD: &[u8; 4] = b"%%me";
/// 한글이 모르는 필드의 컨트롤 머리. 글 속에는 제 이름이 남아 있다.
const UNKNOWN_FIELD: &[u8; 4] = b"%unk";
const PARAGRAPH_END: u16 = 13;
/// 겹친 글자의 모양을 정하지 않았다는 표시
const NO_SHAPE: u32 = u32::MAX;

/// 문서 전체에서 센 메모 필드와 메모 목록
#[derive(Default)]
pub struct Memos {
    pub fields: usize,
    pub lists: usize,
}

/// 레코드와 바로 아래 수준의 레코드들
pub(super) struct Node<'a> {
    pub tag: u16,
    pub data: &'a [u8],
    pub children: Vec<usize>,
}

pub(super) struct Checking<'a> {
    place: &'a str,
    pub nodes: Vec<Node<'a>>,
    pub tables: &'a Tables,
    memos: &'a mut Memos,
    findings: &'a mut Findings,
}

pub(super) fn short(data: &[u8], at: usize) -> usize {
    u16_at(data, at).unwrap_or(0).into()
}

/// 파일에는 네 글자의 이름이 거꾸로 적혀 있다.
pub(super) fn name_at(data: &[u8], at: usize) -> [u8; 4] {
    let mut name = [0; 4];
    if let Some(own) = data.get(at..at + 4) {
        name.copy_from_slice(own);
    }
    name.reverse();
    name
}

pub fn check(
    place: &str,
    stream: &[u8],
    records: &[Record],
    tables: &Tables,
    memos: &mut Memos,
    findings: &mut Findings,
) {
    let node = |record: &Record| Node {
        tag: record.tag,
        data: &stream[record.data.clone()],
        children: vec![],
    };
    let mut nodes: Vec<Node> = records.iter().map(node).collect();
    let mut roots = vec![];
    let mut parents = vec![];
    let mut open: Vec<usize> = vec![];
    for (at, record) in records.iter().enumerate() {
        while open.pop_if(|last| records[*last].level >= record.level).is_some() {}
        match open.last() {
            Some(parent) => nodes[*parent].children.push(at),
            None => roots.push(at),
        }
        parents.push(open.last().copied());
        open.push(at);
    }
    let mut checking = Checking {
        place,
        nodes,
        tables,
        memos,
        findings,
    };
    checking.section(&roots);
    for at in 0..checking.nodes.len() {
        match checking.nodes[at].tag {
            // 문단은 그 목록이 본다.
            PARA_HEADER => {}
            CTRL_HEADER => checking.control(at),
            _ => {
                let children = checking.nodes[at].children.clone();
                checking.lists(&children);
            }
        }
        if checking.nodes[at].tag == SHAPE_COMPONENT {
            // 묶음 안에 들어온 겹의 수. 요소의 위는 묶음의 요소이거나 컨트롤 머리다.
            let is_component = |at: &usize| checking.nodes[*at].tag == SHAPE_COMPONENT;
            let parents = std::iter::successors(parents[at], |parent| parents[*parent]);
            checking.component(at, parents.take_while(is_component).count());
        }
    }
}

impl Checking<'_> {
    pub fn report(&mut self, ok: bool, rule: &'static str, at: usize, detail: impl FnOnce() -> String) -> bool {
        if ok {
            return true;
        }
        self.findings
            .check(false, rule, &format!("{}의 레코드 {at}", self.place), detail)
    }

    pub fn tags(&self, nodes: &[usize]) -> Vec<u16> {
        nodes.iter().map(|at| self.nodes[*at].tag).collect()
    }

    /// 1부터 세고 0은 없다는 뜻인 번호
    pub fn one_based(&mut self, rule: &'static str, at: usize, id: usize, count: usize) {
        self.report(id <= count, rule, at, || format!("{id}번을 가리키는데 {count}개뿐이다"));
    }

    fn section(&mut self, roots: &[usize]) {
        let tags = self.tags(roots);
        let whole = !tags.is_empty() && tags.iter().all(|tag| *tag == PARA_HEADER);
        self.report(whole, "구역은 문단의 목록", 0, || {
            format!("바깥 레코드의 태그 {tags:?}")
        });
        // 구역 끝의 바탕쪽과 메모는 마지막 문단의 하위 레코드처럼 적혀 있다.
        if let Some(last) = roots.last() {
            let children = &mut self.nodes[*last].children;
            let own = children.clone();
            let is_tail = |at: &usize| matches!(self.nodes[*at].tag, LIST_HEADER | MEMO_LIST);
            let start = own.iter().position(is_tail).unwrap_or(own.len());
            self.nodes[*last].children.truncate(start);
            self.tail(&own[start..]);
        }
        let paragraphs: Vec<usize> = roots
            .iter()
            .copied()
            .filter(|at| self.nodes[*at].tag == PARA_HEADER)
            .collect();
        self.paragraphs(&paragraphs);
        let Some(first) = paragraphs.first() else { return };
        let children = self.nodes[*first].children.iter().map(|at| &self.nodes[*at]);
        let controls = children
            .filter(|own| own.tag == CTRL_HEADER)
            .map(|own| name_at(own.data, 0));
        let sections = controls.filter(|name| name == b"secd").count();
        self.report(sections == 1, "첫 문단의 구역 정의", *first, || {
            format!("{sections}개")
        });
    }

    fn tail(&mut self, nodes: &[usize]) {
        let tags = self.tags(nodes);
        self.memos.lists += tags.iter().filter(|tag| **tag == MEMO_LIST).count();
        let known = tags
            .iter()
            .all(|tag| matches!(*tag, LIST_HEADER | MEMO_LIST | PARA_HEADER));
        let follows = |(at, tag): (usize, &u16)| *tag != MEMO_LIST || tags.get(at + 1) == Some(&LIST_HEADER);
        let paired = tags.iter().enumerate().all(follows);
        let first = nodes.first().copied().unwrap_or(0);
        let whole = self.report(known && paired, "구역 끝의 목록", first, || {
            format!("태그 {tags:?}")
        });
        for (index, at) in nodes.iter().enumerate().filter(|_| whole) {
            let is_master = tags[index] == LIST_HEADER && (index == 0 || tags[index - 1] != MEMO_LIST);
            let code = short(self.nodes[*at].data, EXTENDED_AT);
            self.report(!is_master || code >= LAST_PAGE, "바탕쪽의 표시", *at, || {
                format!("구역 끝의 바탕쪽이 쓰이는 쪽이 {code}번이다")
            });
        }
        self.lists(nodes);
    }

    /// 이어진 레코드에서 목록 머리와 그 뒤의 문단들을 본다.
    fn lists(&mut self, nodes: &[usize]) {
        let mut rest = nodes;
        while let Some((&at, after)) = rest.split_first() {
            rest = after;
            if self.nodes[at].tag == PARA_HEADER {
                self.report(false, "목록의 문단 수", at, || "앞에 목록 머리가 없다".into());
                continue;
            }
            if self.nodes[at].tag != LIST_HEADER {
                continue;
            }
            let own = after
                .iter()
                .take_while(|at| self.nodes[**at].tag == PARA_HEADER)
                .count();
            let (paragraphs, after) = after.split_at(own);
            rest = after;
            let data = self.nodes[at].data;
            let written = short(data, 0);
            self.report(data.len() >= 6, "레코드의 길이", at, || {
                format!("목록 머리가 {}바이트", data.len())
            });
            self.report(written == own && own > 0, "목록의 문단 수", at, || {
                format!("{written}개라 적혀 있고 문단은 {own}개다")
            });
            self.paragraphs(paragraphs);
        }
    }

    fn paragraphs(&mut self, paragraphs: &[usize]) {
        // 필드는 문단을 넘지만 목록을 넘지는 않는다. 끝나지 않은 필드는 한글이 저장한 문서에도 있다.
        let mut fields = 0;
        for (index, at) in paragraphs.iter().enumerate() {
            self.paragraph(*at, index + 1 == paragraphs.len(), &mut fields);
        }
    }

    fn paragraph(&mut self, at: usize, last: bool, fields: &mut usize) {
        let head = self.nodes[at].data;
        if !self.report(head.len() >= 22, "레코드의 길이", at, || {
            format!("문단 머리가 {}바이트", head.len())
        }) {
            return;
        }
        let (Some(count), Some(mask)) = (u32_at(head, 0), u32_at(head, 4)) else {
            return;
        };
        self.report((count >> 31 == 1) == last, "마지막 문단 표시", at, || {
            format!("표시 {}, 마지막 문단인가 {last}", count >> 31)
        });
        let count = (count & 0x7FFF_FFFF) as usize;
        let (shape, style) = (short(head, 8), usize::from(head[10]));
        let shapes = (self.tables.para_shapes, self.tables.styles);
        self.report(
            shape < shapes.0 && style < shapes.1,
            "문단이 가리키는 모양",
            at,
            || {
                format!(
                    "문단 모양 {shape}번(모두 {}개), 스타일 {style}번(모두 {}개)",
                    shapes.0, shapes.1
                )
            },
        );
        let children = self.nodes[at].children.clone();
        let tags = self.tags(&children);
        let own = |tag: &u16| (PARA_TEXT..=CTRL_HEADER).contains(tag);
        let alone = |pair: &[u16]| pair[0] < pair[1] || pair == [CTRL_HEADER; 2];
        let ordered = tags.iter().all(own) && tags.windows(2).all(alone) && tags.contains(&PARA_CHAR_SHAPE);
        self.report(ordered, "문단의 하위 레코드", at, || format!("태그 {tags:?}"));
        let child = |tag: u16| {
            let found = children.iter().find(|at| self.nodes[**at].tag == tag);
            found.map(|at| self.nodes[*at].data)
        };
        let [runs, lines, ranges] =
            [PARA_CHAR_SHAPE, PARA_LINE_SEG, PARA_RANGE_TAG].map(|tag| child(tag).unwrap_or_default());
        let text = child(PARA_TEXT);
        // 문단 끝만 있는 문단에는 글 레코드가 없다.
        let written = text.map_or(1, <[u8]>::len);
        let whole = count >= 1 && text.is_some() == (count > 1) && (text.is_none() || written == count * 2);
        self.report(whole, "문단의 글자 수", at, || {
            format!("{count}자라 적혀 있고 글은 {written}바이트")
        });
        let text = text.map_or_else(|| vec![PARAGRAPH_END], units);
        let scanned = Scanned::new(&text);
        self.report(scanned.problem.is_none(), "글의 제어 문자", at, || {
            scanned.problem.clone().unwrap_or_default()
        });
        self.report(mask == scanned.mask, "컨트롤 표시 비트", at, || {
            format!("{mask:#x}라 적혀 있고 글에는 {:#x}가 있다", scanned.mask)
        });
        let memos = scanned.controls.iter().filter(|(_, name)| name == MEMO_FIELD);
        self.memos.fields += memos.count();
        for begins in &scanned.fields {
            let left = if *begins {
                Some(*fields + 1)
            } else {
                fields.checked_sub(1)
            };
            self.report(left.is_some(), "필드의 끝", at, || {
                "시작하지 않은 필드가 끝난다".into()
            });
            *fields = left.unwrap_or(0);
        }
        let headers = children.iter().filter(|at| self.nodes[**at].tag == CTRL_HEADER);
        let headers: Vec<[u8; 4]> = headers.map(|at| name_at(self.nodes[*at].data, 0)).collect();
        let same = |((code, own), header): (&(u16, [u8; 4]), &[u8; 4])| {
            own == header || (*code == 3 && header == UNKNOWN_FIELD)
        };
        let matched = headers.len() == scanned.controls.len() && scanned.controls.iter().zip(&headers).all(same);
        self.report(matched, "글 속의 컨트롤과 컨트롤 머리", at, || {
            let names = |own: Vec<&[u8; 4]>| {
                own.iter()
                    .map(|own| String::from_utf8_lossy(&own[..]) + " ")
                    .collect::<String>()
            };
            let inside = names(scanned.controls.iter().map(|(_, name)| name).collect());
            format!("글에는 {inside}/ 머리는 {}", names(headers.iter().collect()))
        });
        self.runs(at, short(head, 12), &words(runs), runs.len(), &scanned);
        self.lines(at, short(head, 16), &words(lines), lines.len(), &scanned);
        self.ranges(at, short(head, 14), &words(ranges), ranges.len(), &scanned);
    }

    fn runs(&mut self, at: usize, count: usize, values: &[u32], length: usize, text: &Scanned) {
        let runs = values.as_chunks::<2>().0;
        let starts: Vec<usize> = runs.iter().map(|run| run[0] as usize).collect();
        // 같은 자리에서 시작하는 구간이 둘 있는 문서가 있다.
        let ordered = starts.first() == Some(&0) && starts.is_sorted() && starts.last() < Some(&text.length);
        self.report(count * 8 == length && ordered, "글자 모양 구간", at, || {
            format!(
                "{count}개라 적혀 있고 {length}바이트, 시작 {starts:?}, 글자 {}",
                text.length
            )
        });
        let known = self.tables.char_shapes;
        self.report(
            runs.iter().all(|run| (run[1] as usize) < known),
            "문단이 가리키는 모양",
            at,
            || format!("글자 모양은 {known}개인데 구간은 {runs:?}"),
        );
        self.report(
            starts.iter().all(|start| text.is_boundary(*start)),
            "글자 모양 구간의 경계",
            at,
            || format!("컨트롤 한가운데에서 바뀐다: {starts:?}"),
        );
    }

    fn lines(&mut self, at: usize, count: usize, values: &[u32], length: usize, text: &Scanned) {
        let starts: Vec<usize> = values.as_chunks::<9>().0.iter().map(|line| line[0] as usize).collect();
        // 한 자리에서 시작하는 줄이 둘이거나(그림 양옆) 마지막 줄이 글의 끝에서 시작하는(빈 줄) 문서가 있다.
        let ordered = starts.first().is_none_or(|first| *first == 0)
            && starts.is_sorted()
            && starts.iter().all(|start| text.is_boundary(*start));
        self.report(count * 36 == length && ordered, "줄 정보", at, || {
            format!(
                "{count}개라 적혀 있고 {length}바이트, 시작 {starts:?}, 글자 {}",
                text.length
            )
        });
    }

    fn ranges(&mut self, at: usize, count: usize, values: &[u32], length: usize, text: &Scanned) {
        let ranges = values.as_chunks::<3>().0;
        let inside = |[start, end, _]: &[u32; 3]| {
            start <= end && text.is_boundary(*start as usize) && text.is_boundary(*end as usize)
        };
        self.report(
            count * 12 == length && ranges.iter().all(inside),
            "영역 표시",
            at,
            || {
                format!(
                    "{count}개라 적혀 있고 {length}바이트, 영역 {ranges:?}, 글자 {}",
                    text.length
                )
            },
        );
    }

    fn control(&mut self, at: usize) {
        let data = self.nodes[at].data;
        let children = self.nodes[at].children.clone();
        let tags = self.tags(&children);
        self.report(data.len() >= 4, "레코드의 길이", at, || {
            format!("컨트롤 머리가 {}바이트", data.len())
        });
        let name = name_at(data, 0);
        if WITH_LIST.contains(&&name) {
            let lists = tags.iter().filter(|tag| **tag == LIST_HEADER).count();
            self.report(lists == 1, "머리말과 주석의 목록", at, || {
                format!("{}에 목록이 {lists}개다", String::from_utf8_lossy(&name))
            });
        }
        self.setting(at, &name, data);
        let table = tags.iter().position(|tag| *tag == TABLE);
        if matches!(&name, b"tbl " | b"gso " | b"eqed") {
            let own = children[..table.unwrap_or(children.len())].iter().copied();
            let captions: Vec<usize> = own.filter(|at| self.nodes[*at].tag == LIST_HEADER).collect();
            self.report(captions.len() <= 1, "개체의 캡션", at, || {
                format!("캡션이 {}개다", captions.len())
            });
            let marked = u32_at(data, 4).is_some_and(|attributes| attributes >> 29 & 1 != 0);
            self.report(marked == !captions.is_empty(), "캡션의 표시", at, || {
                format!("표시는 {}이고 캡션은 {}개다", u8::from(marked), captions.len())
            });
            for caption in captions {
                let length = self.nodes[caption].data.len();
                self.report(length >= 22, "레코드의 길이", caption, || {
                    format!("캡션이 {length}바이트")
                });
            }
        }
        match &name {
            b"secd" => self.section_definition(at, data, &children),
            b"tbl " => {
                let alone = tags.iter().filter(|tag| **tag == TABLE).count() == 1;
                self.report(alone, "표의 레코드", at, || format!("태그 {tags:?}"));
            }
            b"gso " => {
                let alone = tags.iter().filter(|tag| **tag == SHAPE_COMPONENT).count() == 1;
                self.report(alone, "개체 요소", at, || format!("태그 {tags:?}"));
            }
            b"eqed" => {
                let own = children.iter().filter(|at| self.nodes[**at].tag == EQUATION);
                let own: Vec<&[u8]> = own.map(|at| self.nodes[*at].data).collect();
                let whole = matches!(own[..], [data] if data.len() >= 6 + short(data, 4) * 2);
                self.report(whole, "수식의 레코드", at, || format!("태그 {tags:?}"));
            }
            b"tcps" => self.composed(at, data),
            [b'%', ..] => {
                // 이름, 속성, 기타 속성, 명령의 길이, 명령, 고유 번호. 메모 번호는 없기도 하다.
                let end = 11 + short(data, 9) * 2 + 4;
                let whole = data.len() == end || data.len() == end + 4;
                self.report(whole, "레코드의 길이", at, || {
                    format!("필드가 {}바이트", data.len())
                });
            }
            _ => {}
        }
        if matches!(&name, b"tbl " | b"gso " | b"eqed" | b"form") {
            self.report(data.len() >= 40, "레코드의 길이", at, || {
                format!("개체가 {}바이트", data.len())
            });
        }
        if let Some(table) = table {
            // 표 레코드 앞의 목록은 캡션이고 뒤의 목록이 칸이다.
            let cells = children[table..].iter().copied();
            let cells: Vec<usize> = cells.filter(|at| self.nodes[*at].tag == LIST_HEADER).collect();
            self.table(children[table], &cells);
        }
        self.lists(&children);
    }

    /// 단, 번호, 감추기, 머리말, 주석의 머리
    fn setting(&mut self, at: usize, name: &[u8; 4], data: &[u8]) {
        let columns = short(data, 4) >> 2 & 0xFF;
        // 너비가 저마다인 단은 너비와 간격을 번갈아 적는다.
        let listed = match short(data, 4) >> 12 & 1 != 0 || columns <= 1 {
            true => 0,
            false => columns * 2 - 1,
        };
        let expected: &[usize] = match name {
            b"cold" => &[16 + listed * 2],
            b"atno" | b"pgnp" => &[16],
            b"nwno" => &[10],
            b"pghd" => &[8],
            b"head" | b"foot" => &[8, 12],
            b"fn  " | b"en  " => &[16, 20],
            _ => return,
        };
        self.report(expected.contains(&data.len()), "레코드의 길이", at, || {
            format!("{}가 {}바이트", String::from_utf8_lossy(name), data.len())
        });
    }

    /// 겹친 글자: 이름, 글, 그리고 있으면 테두리의 종류·크기·펼침(3바이트), 글자 모양의 수와 번호
    fn composed(&mut self, at: usize, data: &[u8]) {
        let end = 6 + short(data, 4) * 2;
        let count = data.get(end + 3).map_or(0, |count| usize::from(*count));
        let whole = data.len() == end || data.len() == end + 4 + count * 4;
        if !self.report(whole, "레코드의 길이", at, || {
            format!("겹친 글자가 {}바이트", data.len())
        }) {
            return;
        }
        let known = self.tables.char_shapes;
        let shapes = words(data.get(end + 4..).unwrap_or_default());
        let ok = shapes.iter().all(|id| *id == NO_SHAPE || (*id as usize) < known);
        self.report(ok, "겹친 글자가 가리키는 모양", at, || {
            format!("글자 모양은 {known}개인데 {shapes:?}를 가리킨다")
        });
    }

    fn section_definition(&mut self, at: usize, data: &[u8], children: &[usize]) {
        self.report(data.len() >= 20, "레코드의 길이", at, || {
            format!("구역 정의가 {}바이트", data.len())
        });
        self.one_based("구역이 가리키는 개요 번호", at, short(data, 18), self.tables.numberings);
        let settings = |tag: &u16| (PAGE_DEF..=PAGE_BORDER_FILL).contains(tag);
        let tags: Vec<u16> = self.tags(children).into_iter().filter(settings).collect();
        const EXPECTED: [u16; 6] = [
            PAGE_DEF,
            FOOTNOTE_SHAPE,
            FOOTNOTE_SHAPE,
            PAGE_BORDER_FILL,
            PAGE_BORDER_FILL,
            PAGE_BORDER_FILL,
        ];
        self.report(tags == EXPECTED, "구역 정의의 하위 레코드", at, || {
            format!("태그 {tags:?}")
        });
        let masters: Vec<usize> = children
            .iter()
            .copied()
            .filter(|at| self.nodes[*at].tag == LIST_HEADER)
            .collect();
        let marked = (u32_at(data, 4).unwrap_or(0) >> 29).count_ones() as usize;
        let plain = masters
            .iter()
            .all(|at| short(self.nodes[*at].data, EXTENDED_AT) < LAST_PAGE);
        self.report(marked == masters.len() && plain, "바탕쪽의 표시", at, || {
            format!("표시는 {marked}개이고 목록은 {}개다", masters.len())
        });
        for child in children {
            let data = self.nodes[*child].data;
            match self.nodes[*child].tag {
                PAGE_DEF => {
                    self.report(data.len() == 40, "레코드의 길이", *child, || {
                        format!("용지가 {}바이트", data.len())
                    });
                }
                FOOTNOTE_SHAPE => {
                    self.report(data.len() >= 26, "레코드의 길이", *child, || {
                        format!("각주 모양이 {}바이트", data.len())
                    });
                }
                PAGE_BORDER_FILL => {
                    self.report(data.len() == 14, "레코드의 길이", *child, || {
                        format!("쪽 테두리가 {}바이트", data.len())
                    });
                    let fills = self.tables.border_fills;
                    self.one_based("쪽 테두리가 가리키는 테두리", *child, short(data, 12), fills);
                }
                _ => {}
            }
        }
    }

    /// 표 레코드는 속성·줄·열·칸 사이·안쪽 여백(18바이트), 줄마다의 칸 수, 테두리, 영역의 수, 영역이다.
    fn table(&mut self, at: usize, headers: &[usize]) {
        let data = self.nodes[at].data;
        let (rows, columns) = (short(data, 4), short(data, 6));
        let tail = 18 + rows * 2;
        let zones = short(data, tail + 2);
        // 5.0.1.0보다 옛 문서에는 영역의 수가 없다.
        let whole = data.len() == tail + 2 || data.len() == tail + 4 + zones * 10;
        if !self.report(whole, "레코드의 길이", at, || {
            format!("{rows}줄 표가 {}바이트", data.len())
        }) {
            return;
        }
        let fills = self.tables.border_fills;
        let border = short(data, tail);
        self.report(
            (1..=fills).contains(&border),
            "표가 가리키는 테두리",
            at,
            || format!("표가 {border}번을 가리키고 모두 {fills}개다"),
        );
        for zone in 0..zones {
            let value = |index: usize| short(data, tail + 4 + zone * 10 + index * 2);
            let [first_row, first_column, last_row, last_column, border] = [0, 1, 2, 3, 4].map(value);
            let inside =
                first_row <= last_row && last_row < rows && first_column <= last_column && last_column < columns;
            self.report(inside, "표의 영역", at, || {
                format!("{first_row}줄 {first_column}열부터 {last_row}줄 {last_column}열까지, 표는 {rows}×{columns}")
            });
            self.report(
                (1..=fills).contains(&border),
                "표가 가리키는 테두리",
                at,
                || format!("영역이 {border}번을 가리키고 모두 {fills}개다"),
            );
        }
        let mut cells = vec![];
        for header in headers {
            let data = self.nodes[*header].data;
            if !self.report(data.len() >= 34, "레코드의 길이", *header, || {
                format!("칸이 {}바이트", data.len())
            }) {
                return;
            }
            let [column, row, column_span, row_span] = [8, 10, 12, 14].map(|at| short(data, at));
            self.one_based("표가 가리키는 테두리", *header, short(data, 32), fills);
            cells.push(CellPlace {
                row,
                column,
                row_span,
                column_span,
            });
        }
        let mut counts = vec![0; rows];
        for cell in &cells {
            if let Some(count) = counts.get_mut(cell.row) {
                *count += 1;
            }
        }
        let written: Vec<usize> = (0..rows).map(|row| short(data, 18 + row * 2)).collect();
        let total: usize = written.iter().sum();
        self.report(
            written == counts && total == cells.len(),
            "표의 줄마다 칸 수",
            at,
            || format!("{written:?}라 적혀 있고 칸은 {counts:?}이다"),
        );
        let problem = tiling_problem(rows, columns, &cells);
        let problem = problem.or_else(|| cells.is_empty().then(|| "칸이 없다".into()));
        self.report(problem.is_none(), "표를 덮는 칸", at, || {
            problem.unwrap_or_default()
        });
    }
}

/// 글을 앞에서부터 한 번 훑은 것
struct Scanned {
    length: usize,
    /// 여덟 칸짜리 제어 문자의 안쪽 칸
    inside: Vec<usize>,
    mask: u32,
    /// 확장 컨트롤의 코드와 이름
    controls: Vec<(u16, [u8; 4])>,
    /// 필드의 시작(참)과 끝(거짓)의 차례
    fields: Vec<bool>,
    problem: Option<String>,
}

impl Scanned {
    fn new(text: &[u16]) -> Scanned {
        let mut scanned = Scanned {
            length: text.len(),
            inside: vec![],
            mask: 0,
            controls: vec![],
            fields: vec![],
            problem: None,
        };
        let mut at = 0;
        while let Some(&code) = text.get(at) {
            let next = scanned.unit(text, at, code);
            at = next;
        }
        if text.last() != Some(&PARAGRAPH_END) {
            scanned.fail("문단 끝 표시가 없다".into());
        }
        scanned
    }

    fn fail(&mut self, problem: String) {
        self.problem.get_or_insert(problem);
    }

    /// 다음 글자의 자리. 갈래는 명세 표 6을 따른다.
    fn unit(&mut self, text: &[u16], at: usize, code: u16) -> usize {
        // 문단 끝은 모든 문단에 있어 표시하지 않는다.
        if code < 32 && code != PARAGRAPH_END {
            self.mask |= 1 << code;
        }
        match code {
            1..=9 | 11 | 12 | 14..=23 => {
                let Some(cells) = text.get(at..at + 8).filter(|cells| cells[7] == code) else {
                    self.fail(format!("{at}번째 칸의 {code}번이 여덟 칸이 아니다"));
                    return at + 1;
                };
                self.inside.extend(at + 1..at + 8);
                if matches!(code, 3 | 4) {
                    self.fields.push(code == 3);
                }
                if !matches!(code, 4..=9 | 19 | 20) {
                    let bytes: Vec<u8> = cells[1..3].iter().flat_map(|unit| unit.to_le_bytes()).collect();
                    self.controls.push((code, name_at(&bytes, 0)));
                }
                at + 8
            }
            PARAGRAPH_END if at + 1 != text.len() => {
                self.fail(format!("{at}번째 칸에서 문단이 끝난다"));
                at + 1
            }
            0 | 25..=29 => {
                self.fail(format!("{at}번째 칸에 쓰지 않는 제어 문자 {code}번이 있다"));
                at + 1
            }
            _ => at + 1,
        }
    }

    fn is_boundary(&self, at: usize) -> bool {
        at <= self.length && self.inside.binary_search(&at).is_err()
    }
}
