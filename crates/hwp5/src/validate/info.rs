//! 문서 정보: 모양 표의 수와 차례, 표끼리 가리키는 번호

use super::Tables;
use crate::{
    container::Container,
    record::{
        BIN_DATA, BORDER_FILL, BULLET, CHAR_SHAPE, DOCUMENT_PROPERTIES, FACE_NAME, ID_MAPPINGS, NUMBERING, PARA_SHAPE,
        Record, STYLE, TAB_DEF, u16_at, u32_at, words,
    },
};
use doocom_model::validate::Findings;
use std::collections::BTreeSet;

const MEMO_SHAPE: u16 = 92;
const TRACK_CHANGE: u16 = 96;
const TRACK_CHANGE_AUTHOR: u16 = 97;
/// 아이디 매핑에서 글꼴 일곱 언어 뒤의 칸과 그 레코드(명세 표 16)
const COUNTED: [(usize, u16); 10] = [
    (8, BORDER_FILL),
    (9, CHAR_SHAPE),
    (10, TAB_DEF),
    (11, NUMBERING),
    (12, BULLET),
    (13, PARA_SHAPE),
    (14, STYLE),
    (15, MEMO_SHAPE),
    (16, TRACK_CHANGE),
    (17, TRACK_CHANGE_AUTHOR),
];
const LANGUAGES: usize = 7;
/// 글자 모양을 정하지 않았다는 표시
const NO_SHAPE: usize = 0xFFFF_FFFF;

fn short(data: &[u8], at: usize) -> Option<usize> {
    u16_at(data, at).map(usize::from)
}

fn long(data: &[u8], at: usize) -> Option<usize> {
    u32_at(data, at).map(|value| value as usize)
}

/// 길이(2바이트)를 앞세운 글의 바로 뒤
fn after_string(data: &[u8], at: usize) -> Option<usize> {
    let end = at + 2 + short(data, at)? * 2;
    (end <= data.len()).then_some(end)
}

pub fn check(
    stream: &[u8],
    records: &[Record],
    sections: usize,
    container: &Container,
    findings: &mut Findings,
) -> Tables {
    let of = |tag: u16| {
        let own = records.iter().filter(move |record| record.tag == tag);
        own.map(|record| &stream[record.data.clone()])
    };
    let count = |tag: u16| of(tag).count();
    let tables = Tables {
        binaries: count(BIN_DATA),
        border_fills: count(BORDER_FILL),
        char_shapes: count(CHAR_SHAPE),
        numberings: count(NUMBERING),
        para_shapes: count(PARA_SHAPE),
        styles: count(STYLE),
    };
    let first: Vec<u16> = records.iter().take(2).map(|record| record.tag).collect();
    let levels: Vec<u16> = records.iter().take(2).map(|record| record.level).collect();
    let alone = count(DOCUMENT_PROPERTIES) == 1 && count(ID_MAPPINGS) == 1;
    let ok = first == [DOCUMENT_PROPERTIES, ID_MAPPINGS] && alone;
    findings.check(ok && levels == [0, 0], "문서 정보의 처음", "DocInfo", || {
        format!("첫 레코드들의 태그 {first:?}, 수준 {levels:?}")
    });
    if !ok {
        return tables;
    }
    let properties = of(DOCUMENT_PROPERTIES).next().unwrap_or_default();
    // 한컴은 암호 문서면 속성 앞의 256바이트를 언제나 건너뛴다. 없으면 암호를 받아들이고도 빈 문서로 연다.
    let locked = container.protection.password().is_some();
    let noise = properties.len().saturating_sub(26);
    findings.check(
        locked == (noise == 256),
        "암호 문서의 난수",
        "문서 속성",
        || format!("암호 {locked}, 속성 앞에 {noise}바이트"),
    );
    let known = properties.len() == 26 || properties.len() == 26 + 256;
    findings.check(known, "레코드의 길이", "문서 속성", || {
        format!("{}바이트", properties.len())
    });
    let written = short(properties, noise).unwrap_or(0);
    findings.check(
        written == sections && sections > 0,
        "구역의 수",
        "문서 속성",
        || format!("{written}개라 적혀 있고 스트림은 {sections}개다"),
    );

    let mapping = of(ID_MAPPINGS).next().unwrap_or_default();
    findings.check(
        mapping.len().is_multiple_of(4),
        "레코드의 길이",
        "아이디 매핑",
        || format!("{}바이트", mapping.len()),
    );
    let mapping: Vec<usize> = words(mapping).into_iter().map(|count| count as usize).collect();
    let written = |at: usize| mapping.get(at).copied().unwrap_or(0);
    let fonts: Vec<usize> = (1..=LANGUAGES).map(written).collect();
    let counted = COUNTED.iter().map(|(at, tag)| (*tag, written(*at)));
    for (tag, written) in counted.chain([(BIN_DATA, written(0)), (FACE_NAME, fonts.iter().sum())]) {
        let own = count(tag);
        findings.check(written == own, "아이디 매핑의 수", "아이디 매핑", || {
            format!("태그 {tag}가 {written}개라 적혀 있고 레코드는 {own}개다")
        });
    }
    let shapes: Vec<&Record> = records.iter().filter(|r| (BIN_DATA..=STYLE).contains(&r.tag)).collect();
    let ordered = shapes.is_sorted_by_key(|record| record.tag) && shapes.iter().all(|record| record.level == 1);
    findings.check(ordered, "모양 표의 차례", "DocInfo", || {
        format!(
            "{:?}",
            shapes
                .iter()
                .map(|record| (record.tag, record.level))
                .collect::<Vec<_>>()
        )
    });
    // 테두리가 하나도 없는 옛 문서는 있다.
    for tag in [FACE_NAME, CHAR_SHAPE, TAB_DEF, PARA_SHAPE, STYLE] {
        findings.check(count(tag) > 0, "비어 있지 않은 모양 표", "DocInfo", || {
            format!("태그 {tag}가 없다")
        });
    }

    let mut check = |tag: u16, name: &str, own: &dyn Fn(&[u8], &mut References) -> Option<()>| {
        for (index, data) in of(tag).enumerate() {
            let place = format!("{name} {index}");
            let mut references = References(vec![]);
            let whole = own(data, &mut references).is_some();
            findings.check(whole, "레코드의 길이", &place, || format!("{}바이트", data.len()));
            for (rule, id, limit) in references.0 {
                findings.check(id < limit, rule, &place, || {
                    format!("{id}번을 가리키는데 {limit}번 앞까지만 있다")
                });
            }
        }
    };
    let (tabs, bullets) = (count(TAB_DEF), count(BULLET));
    check(FACE_NAME, "글꼴", &|data, _| face_name(data));
    check(BORDER_FILL, "테두리", &|data, to| border_fill(data, &tables, to));
    check(CHAR_SHAPE, "글자 모양", &|data, to| {
        char_shape(data, &tables, &fonts, to)
    });
    check(TAB_DEF, "탭 정의", &|data, _| {
        (data.len() == 8 + 8 * long(data, 4)?).then_some(())
    });
    check(NUMBERING, "번호", &|data, to| numbering(data, &tables, to));
    check(BULLET, "글머리표", &|data, to| bullet(data, &tables, to));
    check(PARA_SHAPE, "문단 모양", &|data, to| {
        para_shape(data, &tables, tabs, bullets, to)
    });
    check(STYLE, "스타일", &|data, to| style(data, &tables, to));
    let is_character = |data: &[u8]| Some(data.get(after_string(data, after_string(data, 0)?)?)? & 7 != 0);
    let base = of(STYLE).next().and_then(is_character);
    findings.check(
        base != Some(true),
        "바탕 스타일은 문단 스타일",
        "스타일 0",
        || "글자 스타일이다".into(),
    );
    binaries(of(BIN_DATA), container, findings);
    tables
}

/// 레코드 하나가 가리키는 것: 규칙, 번호, 그 표의 끝
struct References(Vec<(&'static str, usize, usize)>);

impl References {
    /// 0부터 세는 표
    fn zero_based(&mut self, rule: &'static str, id: usize, count: usize) {
        self.0.push((rule, id, count));
    }

    /// 1부터 세고 0은 없다는 뜻인 표
    fn one_based(&mut self, rule: &'static str, id: usize, count: usize) {
        self.0.push((rule, id, count + 1));
    }

    fn head_shape(&mut self, rule: &'static str, id: usize, tables: &Tables) {
        if id != NO_SHAPE {
            self.zero_based(rule, id, tables.char_shapes);
        }
    }
}

/// 속성과 이름 뒤에, 속성이 말하는 대로 대체 글꼴(종류와 이름), 글꼴 유형 정보(10바이트), 기본 글꼴의 이름이 있다(명세 표 19).
fn face_name(data: &[u8]) -> Option<()> {
    let attributes = *data.first()?;
    let mut at = after_string(data, 1)?;
    if attributes & 0x80 != 0 {
        at = after_string(data, at + 1)?;
    }
    if attributes & 0x40 != 0 {
        at += 10;
    }
    if attributes & 0x20 != 0 {
        at = after_string(data, at)?;
    }
    (at == data.len()).then_some(())
}

/// 채우기는 명세 표 28의 차례로 색, 그러데이션, 그림이고, 그 뒤에 추가 정보의 크기가 있다.
fn border_fill(data: &[u8], tables: &Tables, to: &mut References) -> Option<()> {
    let kind = long(data, 32)?;
    let mut at = 36;
    if kind & 1 != 0 {
        at += 12;
    }
    if kind & 4 != 0 {
        let colors = long(data, at + 17)?;
        let positions = if colors > 2 { colors } else { 0 };
        at = at
            .checked_add(21)?
            .checked_add(colors.checked_add(positions)?.checked_mul(4)?)?;
    }
    if kind & 2 != 0 {
        // 밝기, 명암, 효과 앞에 채우는 방식이 있다.
        to.one_based(
            "테두리가 가리키는 그림",
            short(data, at.checked_add(4)?)?,
            tables.binaries,
        );
        at = at.checked_add(6)?;
    }
    long(data, at).map(|_| ())
}

fn char_shape(data: &[u8], tables: &Tables, fonts: &[usize], to: &mut References) -> Option<()> {
    data.get(..68)?;
    for (language, count) in fonts.iter().enumerate() {
        to.zero_based("글자 모양이 가리키는 글꼴", short(data, language * 2)?, *count);
    }
    // 5.0.2.1보다 옛 문서에는 테두리가 없다.
    if let Some(border) = short(data, 68) {
        to.one_based("글자 모양이 가리키는 테두리", border, tables.border_fills);
    }
    Some(())
}

/// 수준 일곱의 머리: 속성·너비·거리(8바이트), 글자 모양, 번호의 꼴. 그 뒤에 시작 번호, 수준마다의 시작 번호 일곱, 여덟째부터 열째 수준의 머리, 그 시작 번호 셋이 있다. 옛 문서에는 뒤의 것이 차례로 없다.
fn numbering(data: &[u8], tables: &Tables, to: &mut References) -> Option<()> {
    let mut heads = |mut at: usize, count: usize| {
        for _ in 0..count {
            to.head_shape("번호가 가리키는 글자 모양", long(data, at + 8)?, tables);
            at = after_string(data, at + 12)?;
        }
        Some(at)
    };
    let end = heads(0, 7)? + 2;
    let starts = end + 7 * 4;
    if data.len() == end || data.len() == starts {
        return Some(());
    }
    (data.len() == heads(starts, 3)? + 3 * 4).then_some(())
}

fn bullet(data: &[u8], tables: &Tables, to: &mut References) -> Option<()> {
    data.get(..14)?;
    to.head_shape("글머리표가 가리키는 글자 모양", long(data, 8)?, tables);
    // 그림 글머리표가 아니어도 그림의 자리는 있다. 옛 문서에는 없다.
    if long(data, 14).is_some_and(|image| image != 0) {
        to.one_based("글머리표가 가리키는 그림", short(data, 21)?, tables.binaries);
    }
    Some(())
}

fn para_shape(data: &[u8], tables: &Tables, tabs: usize, bullets: usize, to: &mut References) -> Option<()> {
    data.get(..42)?;
    to.zero_based("문단 모양이 가리키는 탭", short(data, 28)?, tabs);
    // 문단 머리의 갈래: 없음, 개요, 번호, 글머리표
    let limit = match long(data, 0)? >> 23 & 3 {
        0 => 0,
        3 => bullets,
        _ => tables.numberings,
    };
    to.one_based("문단 모양이 가리키는 문단 머리", short(data, 30)?, limit);
    to.one_based("문단 모양이 가리키는 테두리", short(data, 32)?, tables.border_fills);
    Some(())
}

/// 이름 둘 뒤의 속성, 다음 스타일, 언어(2바이트), 문단 모양, 글자 모양. 다음 스타일은 한글이 저장한 문서에서도 표 밖을 가리켜 보지 않는다.
fn style(data: &[u8], tables: &Tables, to: &mut References) -> Option<()> {
    let at = after_string(data, after_string(data, 0)?)?;
    to.zero_based("스타일이 가리키는 모양", short(data, at + 4)?, tables.para_shapes);
    to.zero_based("스타일이 가리키는 모양", short(data, at + 6)?, tables.char_shapes);
    Some(())
}

fn binaries<'a>(records: impl Iterator<Item = &'a [u8]>, container: &Container, findings: &mut Findings) {
    let mut known = BTreeSet::new();
    for (index, data) in records.enumerate() {
        let place = format!("바이너리 데이터 {}", index + 1);
        let attributes = short(data, 0).unwrap_or(0xF);
        let kind = attributes & 0xF;
        if !findings.check(kind <= 2, "바이너리 데이터의 갈래", &place, || {
            format!("갈래 {kind}")
        }) {
            continue;
        }
        // 연결은 절대 경로와 상대 경로, 나머지는 아이디와 확장자다.
        let second = if kind == 0 { after_string(data, 2) } else { Some(4) };
        let end = second.and_then(|at| after_string(data, at));
        findings.check(end == Some(data.len()), "레코드의 길이", &place, || {
            format!("{}바이트", data.len())
        });
        if kind == 0 {
            continue;
        }
        let id = short(data, 2).unwrap_or(0);
        findings.check(
            id > 0 && known.insert(id),
            "바이너리 데이터의 아이디",
            &place,
            || format!("{id}번이 0이거나 되풀이된다"),
        );
        let extension = after_string(data, 4).map_or(&[][..], |end| &data[6..end]);
        let extension = String::from_utf16_lossy(&crate::record::units(extension));
        let name = format!("/BinData/BIN{id:04X}.{extension}").to_lowercase();
        // 확장자는 글자의 크기가 다르기도 하다.
        let own = container.names.iter().find(|known| known.to_lowercase() == name);
        if !findings.check(own.is_some(), "바이너리 데이터의 스트림", &place, || {
            format!("{name}이 없다")
        }) {
            continue;
        }
        let compressed = match attributes >> 4 & 3 {
            0 => None,
            how => Some(how == 1),
        };
        let read = own.map(|name| container.read_binary(name, compressed));
        findings.check(
            !matches!(read, Some(Err(_))),
            "바이너리 데이터의 압축",
            &place,
            || format!("{name}이 적힌 대로 풀리지 않는다"),
        );
    }
}
