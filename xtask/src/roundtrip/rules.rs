//! 저장한 파일이 원본보다 구조 규칙(docs/validate.md)을 더 어겼는지 견준다.

use doocom_model::validate::Finding;
use std::collections::{BTreeMap, BTreeSet};

/// 어긋난 규칙마다 어긋난 곳들
pub type Broken = BTreeMap<&'static str, Vec<Finding>>;

/// 새로 어긋난 규칙과 그 예 하나
pub type Added = Vec<(&'static str, String)>;

/// 문서의 내용에 대한 규칙. 여기 없는 것은 꾸러미처럼 쓰는 쪽이 늘 새로 만드는 것의 규칙이라, 원본이 어겼어도 형식을 바꾼 결과가 어길 까닭이 되지 않는다. 한 줄은 같은 것을 두 형식에서 보는 규칙들이고, 앞이 hwp, 뒤가 hwpx다. 한쪽에만 있는 규칙은 다른 쪽이 비어 있다.
pub const CONTENT: &[(&[&str], &[&str])] = &[
    (&["문서 정보의 처음", "모양 표의 차례"], &["모양 표의 차례"]),
    (&["아이디 매핑의 수"], &["적힌 수와 자식의 수", "모양 표의 번호"]),
    (&["비어 있지 않은 모양 표"], &["비어 있지 않은 모양 표"]),
    (&["레코드의 수준"], &[]),
    (&["레코드의 길이"], &[]),
    (&[], &["문단 머리의 갈래"]),
    (&["머리말과 주석의 목록"], &[]),
    (&["메모의 자리"], &[]),
    (&["바탕 스타일은 문단 스타일"], &["스타일의 갈래"]),
    (
        &["글자 모양이 가리키는 글꼴"],
        &["글꼴의 언어", "글자 모양이 가리키는 글꼴"],
    ),
    (
        &[
            "글자 모양이 가리키는 테두리",
            "문단 모양이 가리키는 테두리",
            "쪽 테두리가 가리키는 테두리",
            "표가 가리키는 테두리",
        ],
        &["가리키는 테두리"],
    ),
    (
        &[
            "테두리가 가리키는 그림",
            "글머리표가 가리키는 그림",
            "개체가 가리키는 그림",
            "바이너리 데이터의 갈래",
            "바이너리 데이터의 아이디",
            "바이너리 데이터의 스트림",
            "바이너리 데이터의 압축",
        ],
        &["가리키는 그림", "목차의 파트"],
    ),
    (
        &["번호가 가리키는 글자 모양", "글머리표가 가리키는 글자 모양"],
        &["문단 머리가 가리키는 글자 모양"],
    ),
    (&["문단 모양이 가리키는 탭"], &["문단 모양이 가리키는 탭"]),
    (&["문단 모양이 가리키는 문단 머리"], &["문단 모양이 가리키는 문단 머리"]),
    (&["스타일이 가리키는 모양"], &["스타일이 가리키는 모양"]),
    (&[], &["번호의 수준"]),
    (&["첫 문단의 구역 정의"], &["첫 문단의 구역 정의"]),
    (&["구역 정의의 하위 레코드"], &["구역 정의의 자식"]),
    (&["구역이 가리키는 개요 번호"], &["구역이 가리키는 번호와 메모"]),
    (
        &[
            "구역은 문단의 목록",
            "목록의 문단 수",
            "마지막 문단 표시",
            "구역 끝의 목록",
        ],
        &["문단의 목록"],
    ),
    (
        &["문단의 하위 레코드", "문단의 글자 수"],
        &["문단의 속성", "문단의 자식"],
    ),
    (
        &["문단이 가리키는 모양", "겹친 글자가 가리키는 모양"],
        &[
            "가리키는 문단 모양",
            "가리키는 스타일",
            "가리키는 글자 모양",
            "가리키는 글자 스타일",
        ],
    ),
    (&["글의 제어 문자"], &["글의 제어 문자"]),
    (&["컨트롤 표시 비트"], &[]),
    (&["글자 모양 구간", "글자 모양 구간의 경계", "영역 표시"], &[]),
    (&["줄 정보"], &["줄 정보"]),
    (&["글 속의 컨트롤과 컨트롤 머리"], &["ctrl에 든 컨트롤"]),
    (&["필드의 끝"], &["필드의 끝"]),
    (&["메모의 수"], &[]),
    (&[], &["변경 추적의 사람"]),
    (
        &["표의 레코드", "표의 줄마다 칸 수", "표를 덮는 칸"],
        &["표의 줄 수", "칸의 자식", "표를 덮는 칸"],
    ),
    (&["표의 영역"], &["표의 영역"]),
    (
        &[
            "개체 요소",
            "개체 요소의 레코드",
            "개체 요소의 깊이",
            "묶음의 목록",
            "글상자의 표시",
            "개체의 캡션",
            "캡션의 표시",
            "수식의 레코드",
        ],
        &["개체의 틀", "개체의 자식", "묶음의 깊이"],
    ),
    (&[], &["번호의 꼴"]),
    (&["바탕쪽의 표시"], &["바탕쪽의 갈래"]),
    (&[], &["가리키는 차트"]),
    (&[], &["가리키는 바탕쪽"]),
];

/// 문단마다 보는 규칙. 어긋난 문단을 나누면 어긋난 문단이 둘이 된다.
const OF_PARAGRAPH: [&str; 15] = [
    "문단의 글자 수",
    "글의 제어 문자",
    "컨트롤 표시 비트",
    "문단의 하위 레코드",
    "문단이 가리키는 모양",
    "글자 모양 구간",
    "글자 모양 구간의 경계",
    "줄 정보",
    "영역 표시",
    "문단의 속성",
    "문단의 자식",
    "가리키는 문단 모양",
    "가리키는 스타일",
    "가리키는 글자 모양",
    "가리키는 글자 스타일",
];

pub fn by_rule(findings: Vec<Finding>) -> Broken {
    let mut broken = Broken::new();
    for finding in findings {
        broken.entry(finding.rule).or_default().push(finding);
    }
    broken
}

/// 같은 형식으로 저장했을 때 어긋난 곳이 늘어난 규칙. `split`은 문단 하나를 둘로 나눈 저장이다.
pub fn grown(original: &Broken, saved: &Broken, split: bool) -> Added {
    let mut added = vec![];
    for (rule, found) in saved {
        let before = original.get(rule).map_or(&[][..], Vec::as_slice);
        let doubled = split && !before.is_empty() && OF_PARAGRAPH.contains(rule);
        if found.len() > before.len() + usize::from(doubled) {
            added.push((*rule, example(before, found)));
        }
    }
    added
}

/// 형식을 바꾼 결과가 어긴 규칙. 원본이 같은 내용의 규칙을 이미 어겼으면 뺀다.
pub fn converted(original: &Broken, saved: &Broken) -> Added {
    let is_broken = |rule: &&str| original.contains_key(*rule);
    let excused: BTreeSet<&str> = CONTENT
        .iter()
        .filter(|(hwp, hwpx)| hwp.iter().chain(*hwpx).any(is_broken))
        .flat_map(|(hwp, hwpx)| hwp.iter().chain(*hwpx).copied())
        .collect();
    let own = saved.iter().filter(|(rule, _)| !excused.contains(*rule));
    own.map(|(rule, found)| (*rule, example(&[], found))).collect()
}

/// 원본에 없던 설명을 먼저 고른다. 자리는 앞의 문단이 바뀌면 밀리므로 견주지 않는다.
fn example(before: &[Finding], found: &[Finding]) -> String {
    let is_new = |own: &&Finding| before.iter().all(|old| old.detail != own.detail);
    let own = found.iter().find(is_new).or(found.last());
    let own = own.map_or_else(String::new, |own| format!("{}: {}", own.place, own.detail));
    format!("{}곳에서 {}곳. {own}", before.len(), found.len())
}
