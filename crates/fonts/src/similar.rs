//! 이 Mac에 없는 글꼴 대신 그릴 글꼴을 고른다. 획의 굵기가 가까운 것을 앞에 둔다.
//!
//! 굵기는 한글이 PDF에 심은 글꼴과 macOS의 글꼴로 같은 글자를 그려, 1em 네모에서 잉크가 차지하는 비율로 견준 것이다(`docs/layout-rules.md`의 「없는 글꼴의 모양」).

use crate::table::normalized;

/// macOS에 늘 있는 글꼴
const SERIF: &str = "AppleMyungjo";
const SANS: &str = "Apple SD Gothic Neo";
/// macOS가 내려받게 해 주는 글꼴. 없을 수도 있다.
const NANUM: &str = "NanumMyeongjo";

/// 대신 그릴 글꼴들. 앞의 것부터 찾고, 참이면 그것이 이미 굵은 것이라 획을 덧그리지 않는다.
pub(crate) struct Similar {
    pub letters: Vec<(&'static str, bool)>,
    /// 영문과 숫자
    pub latin: Vec<(&'static str, bool)>,
    /// 네모, 동그라미, 원문자 같은 도형 문자
    pub symbols: Vec<(&'static str, bool)>,
}

pub(crate) fn similar(name: &str, bold: bool) -> Similar {
    let name = normalized(name);
    let has = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    let mut letters: Vec<(&'static str, bool)> = vec![];
    let mut latin: Vec<(&'static str, bool)> = vec![];
    let is_sans = is_sans(&name);
    if has(&["헤드라인", "headline"]) {
        letters.push(("AppleSDGothicNeo-Heavy", false));
    } else if has(&["궁서", "gungsuh", "해서", "haeseo"]) {
        letters.push(("GungSeo", false));
    } else if is_sans {
        letters.extend(sans(&name, bold, &has));
    } else {
        // 바탕과 신명조 가족은 굵게 해도 가는 획에 테두리를 덧그릴 뿐이라 여기에 들지 않는다.
        let modern = has(&["함초롬", "hcr", "휴먼명조", "나눔", "nanum"]);
        if has(&["hy견명조"]) || bold && modern {
            letters.push(("NanumMyeongjoExtraBold", bold));
        } else if has(&["견명조", "태명조", "견출명조"]) {
            letters.push(("NanumMyeongjoBold", false));
        } else {
            latin.extend([(NANUM, false), ("Times New Roman", false)]);
        }
        if modern && !bold {
            letters.push((NANUM, false));
        }
    }
    letters.extend(if is_sans {
        [(SANS, false), (SERIF, false)]
    } else {
        [(SERIF, false), (SANS, false)]
    });
    Similar {
        letters,
        latin,
        symbols: vec![(NANUM, false), (SANS, false)],
    }
}

/// 고딕의 굵기
fn sans(name: &str, bold: bool, has: &dyn Fn(&[&str]) -> bool) -> Option<(&'static str, bool)> {
    let plain = |own: &'static str| Some((own, false));
    if has(&[
        "hy견고딕",
        "울릉도b",
        "목각파임b",
        "수평선b",
        "로케트",
        "튼튼",
        "black",
        "heavy",
    ]) {
        return plain("AppleSDGothicNeo-Heavy");
    }
    if has(&["견고딕", "extrabold"]) {
        return plain("AppleSDGothicNeo-ExtraBold");
    }
    if has(&["태고딕", "울릉도", "엑스포", "윤고딕 24", "윤고딕 25"]) {
        return plain("AppleSDGothicNeo-Bold");
    }
    if bold {
        // 굵은 글꼴이 따로 있는 가족. 나머지는 한글도 획을 덧그린다.
        return match () {
            () if has(&["맑은", "malgun"]) => Some(("AppleSDGothicNeo-ExtraBold", true)),
            () if has(&["함초롬", "hcr", "나눔", "nanum", "한컴 고딕", "noto", "pretendard"]) => {
                Some(("AppleSDGothicNeo-Bold", true))
            }
            () => None,
        };
    }
    if name.ends_with("semibold") {
        return plain("AppleSDGothicNeo-SemiBold");
    }
    if name.ends_with("bold") {
        return plain("AppleSDGothicNeo-Bold");
    }
    if has(&[
        "함초롬돋움",
        "hcrdotum",
        "한컴돋움",
        "haansoftdotum",
        "휴먼고딕",
        "medium",
    ]) {
        return plain("AppleSDGothicNeo-Medium");
    }
    if has(&["light"]) {
        return plain("AppleSDGothicNeo-Light");
    }
    None
}

/// 획의 굵기가 고른 글꼴인가. 이름으로 안다.
fn is_sans(name: &str) -> bool {
    const SANS: [&str; 27] = [
        "고딕",
        "돋움",
        "굴림",
        "헤드라인",
        "headline",
        "그래픽",
        "산세리프",
        "시스템",
        "디나루",
        "울릉도",
        "엑스포",
        "목각파임",
        "수평선",
        "로케트",
        "튼튼",
        "스퀘어",
        "pretendard",
        "malgun",
        "gothic",
        "dotum",
        "gulim",
        "sans",
        "arial",
        "helvetica",
        "verdana",
        "tahoma",
        "calibri",
    ];
    SANS.iter().any(|part| name.contains(part))
}

/// 도형 문자. 문서의 글꼴이 없으면 글자와 다른 글꼴에서 찾는다.
pub(crate) fn is_drawn(c: char) -> bool {
    matches!(c, '※' | '\u{2460}'..='\u{24ff}' | '\u{25a0}'..='\u{25ff}' | '★' | '☆' | '\u{2776}'..='\u{277f}' | '\u{3260}'..='\u{327f}')
}
