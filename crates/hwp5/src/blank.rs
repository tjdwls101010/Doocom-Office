//! 원본이 없는 문서를 얹을 빈 문서. 값은 한글이 저장한 개발용 문서 645개에서 가장 흔한 것이다.

use crate::{
    WriteError, container, docinfo,
    record::{CTRL_HEADER, PARA_CHAR_SHAPE, PARA_HEADER, PARA_TEXT, put},
    setup::{self, Definition},
};
use doocom_model::{document::Section, style::Styles};
use std::sync::Arc;

/// 모양 표 뒤에 놓이는 문서 설정의 태그와 수준과 길이와 첫 바이트. 나머지는 모두 0이다: 금칙 처리 글자, 호환 문서, 레이아웃 호환성, 변경 추적. 변경 추적은 5.0.3.2부터의 문서 460여 개에 모두 있다.
const SETTINGS: [(u16, u16, usize, u8); 4] = [(94, 1, 16, 0), (30, 0, 4, 0), (31, 1, 20, 0), (32, 1, 1032, 0x38)];
/// 첫 문단의 글: 구역 설정과 단 설정 컨트롤(8칸씩), 문단 끝
const TEXT: [u16; 17] = [2, 0x6364, 0x7365, 0, 0, 0, 0, 2, 2, 0x6C64, 0x636F, 0, 0, 0, 0, 2, 13];
const LAST_IN_LIST: u32 = 0x8000_0000;
/// 글 속의 구역·단 설정(2번 제어 문자)이 있다는 표시
const CONTROL_MASK: u32 = 1 << 2;

pub fn file(styles: &Styles, sections: &[Arc<Section>]) -> Result<Vec<u8>, WriteError> {
    let count = u16::try_from(sections.len()).map_err(|_| WriteError::Package("구역이 너무 많다".into()))?;
    let mut info = docinfo::write(styles, count, 0);
    for (tag, level, length, first) in SETTINGS {
        let mut data = vec![0; length];
        data[0] = first;
        put(&mut info, tag, level, &data);
    }
    let bodies: Vec<Vec<u8>> = sections.iter().map(|own| section(own)).collect();
    container::create(&info, &bodies)
}

fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

fn section(own: &Section) -> Vec<u8> {
    let mut out = vec![];
    let mut header = bytes(&[TEXT.len() as u32 | LAST_IN_LIST, CONTROL_MASK]);
    // 문단 모양 0, 스타일 0, 구역·단·쪽 나눔 없음, 글자 모양 구간 1개. 나머지는 0이다.
    header.extend([0, 0, 0, 0, 1, 0]);
    header.resize(24, 0);
    put(&mut out, PARA_HEADER, 0, &header);
    let text: Vec<u8> = TEXT.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    put(&mut out, PARA_TEXT, 1, &text);
    put(&mut out, PARA_CHAR_SHAPE, 1, &bytes(&[0, 0]));

    let definition = Definition {
        page: own.page,
        outline: own.outline,
        setup: own.setup,
    };
    // 담지 못하는 값은 이 구역을 저장할 때 다시 읽어 말한다.
    let (header, below) = setup::write(&definition, None, &mut vec![]);
    put(&mut out, CTRL_HEADER, 1, &header);
    below.iter().for_each(|(tag, data)| put(&mut out, *tag, 2, data));
    let mut columns = b"dloc".to_vec();
    // 신문 모양 1단, 너비 같게
    columns.extend([0x04, 0x10]);
    columns.resize(16, 0);
    put(&mut out, CTRL_HEADER, 1, &columns);
    out
}
