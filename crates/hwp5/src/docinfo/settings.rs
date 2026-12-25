//! 문서 전체의 설정: 문서 속성의 시작 번호, 호환 문서, 금칙 글자

use crate::record::{
    COMPATIBLE_DOCUMENT, FORBIDDEN_CHAR, LAYOUT_COMPATIBILITY, TRACKCHANGE, put, u16_at, u32_at, units,
};
use doocom_model::document_setup::{Compatibility, DocumentSetup, FirstNumbers, ForbiddenCharacters};
use std::sync::Arc;

/// 명세 표 55의 번호. 0은 지금의 한글이다.
const PROGRAMS: [Compatibility; 3] = [Compatibility::Current, Compatibility::Hangul2007, Compatibility::Word];
const LISTS: usize = 4;

/// 문서 속성에서 난수를 뺀 `data`의 시작 번호들. 0은 정하지 않은 것이라 1과 같다. 그런 문서의 HWPX 짝 5개에는 1이 적혀 있다.
pub fn first_numbers(data: &[u8]) -> FirstNumbers {
    // 구역의 수 뒤에 명세 표 14의 차례로 놓인다.
    let own = |at: usize| u16_at(data, 2 + at * 2).unwrap_or(1).max(1);
    FirstNumbers {
        page: own(0),
        footnote: own(1),
        endnote: own(2),
        figure: own(3),
        table: own(4),
        equation: own(5),
    }
}

pub fn first_number_bytes(own: FirstNumbers) -> Vec<u8> {
    let FirstNumbers {
        page,
        footnote,
        endnote,
        figure,
        table,
        equation,
    } = own;
    let numbers = [page, footnote, endnote, figure, table, equation];
    numbers.iter().flat_map(|own| own.to_le_bytes()).collect()
}

/// 문서 속성 말고 다른 레코드에 적힌 설정을 읽는다. 모델에 옮기지 못하는 것이면 그 이름을 준다.
pub fn read(setup: &mut DocumentSetup, tag: u16, data: &[u8]) -> Option<&'static str> {
    match tag {
        COMPATIBLE_DOCUMENT => {
            let known = PROGRAMS.get(u32_at(data, 0).unwrap_or(0) as usize);
            setup.compatibility = known.copied().unwrap_or_default();
            known.is_none().then_some("모르는 프로그램에 맞춘 호환 문서")
        }
        // 명세는 갈래 다섯의 이름만 말한다. 비트마다의 뜻은 HWPX의 짝이 없어 모른다.
        LAYOUT_COMPATIBILITY => data.iter().any(|own| *own != 0).then_some("레이아웃 호환성 설정"),
        FORBIDDEN_CHAR => {
            let lists = forbidden(data);
            let is_known = lists.is_some();
            setup.forbidden = lists
                .filter(|own| own.0.iter().any(|own| !own.is_empty()))
                .map(Arc::new);
            (!is_known).then_some("금칙 글자")
        }
        _ => None,
    }
}

/// 네 목록의 글자 수(4바이트씩) 뒤에 글자들이 이어진다. 명세에는 없고, `674.hwp`를 비롯한 세 문서의 HWPX 짝과 글자까지 같은 것을 확인했다.
fn forbidden(data: &[u8]) -> Option<ForbiddenCharacters> {
    let mut rest = data.get(LISTS * 4..)?;
    let mut lists: [String; LISTS] = Default::default();
    for (at, list) in lists.iter_mut().enumerate() {
        let length = (u32_at(data, at * 4)? as usize).checked_mul(2)?;
        let (own, after) = rest.split_at_checked(length)?;
        *list = String::from_utf16(&units(own)).ok()?;
        rest = after;
    }
    rest.is_empty().then_some(ForbiddenCharacters(lists))
}

/// 모양 표 뒤에 놓을 설정의 레코드들. 값은 한글이 저장한 개발용 문서에서 가장 흔한 것이고, 변경 추적은 5.0.3.2부터의 문서 460여 개에 모두 있다.
pub fn write(out: &mut Vec<u8>, setup: &DocumentSetup) {
    let lists = setup.forbidden.as_deref().cloned().unwrap_or_default().0;
    let lists = lists.map(|own| own.encode_utf16().collect::<Vec<u16>>());
    let mut forbidden: Vec<u8> = vec![];
    lists
        .iter()
        .for_each(|own| forbidden.extend((own.len() as u32).to_le_bytes()));
    forbidden.extend(lists.iter().flatten().flat_map(|unit| unit.to_le_bytes()));
    put(out, FORBIDDEN_CHAR, 1, &forbidden);
    let program = PROGRAMS.iter().position(|own| *own == setup.compatibility);
    put(
        out,
        COMPATIBLE_DOCUMENT,
        0,
        &(program.unwrap_or(0) as u32).to_le_bytes(),
    );
    put(out, LAYOUT_COMPATIBILITY, 1, &[0; 20]);
    let mut tracking = [0; 1032];
    tracking[0] = 0x38;
    put(out, TRACKCHANGE, 1, &tracking);
}
