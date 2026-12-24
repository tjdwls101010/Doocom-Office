//! 원본이 없는 문서를 얹을 빈 문서. 값은 한글이 저장한 개발용 문서 645개에서 가장 흔한 것이다.

use crate::{
    WriteError, container, docinfo,
    record::{CTRL_HEADER, PAGE_DEF, PARA_CHAR_SHAPE, PARA_HEADER, PARA_TEXT, put},
};
use doocom_model::{
    document::{PageSetup, Section},
    style::Styles,
};
use std::sync::Arc;

const FOOTNOTE_SHAPE: u16 = 74;
const PAGE_BORDER_FILL: u16 = 75;
/// 모양 표 뒤에 놓이는 문서 설정의 태그와 수준과 길이. 내용은 모두 0이다: 금칙 처리 글자, 호환 문서, 레이아웃 호환성
const SETTINGS: [(u16, u16, usize); 3] = [(94, 1, 16), (30, 0, 4), (31, 1, 20)];
/// 첫 문단의 글: 구역 설정과 단 설정 컨트롤(8칸씩), 문단 끝
const TEXT: [u16; 17] = [2, 0x6364, 0x7365, 0, 0, 0, 0, 2, 2, 0x6C64, 0x636F, 0, 0, 0, 0, 2, 13];
const LAST_IN_LIST: u32 = 0x8000_0000;
/// 글 속의 구역·단 설정(2번 제어 문자)이 있다는 표시
const CONTROL_MASK: u32 = 1 << 2;

pub fn file(styles: &Styles, sections: &[Arc<Section>]) -> Result<Vec<u8>, WriteError> {
    let count = u16::try_from(sections.len()).map_err(|_| WriteError::Package("구역이 너무 많다".into()))?;
    let mut info = docinfo::write(styles, count, 0);
    for (tag, level, length) in SETTINGS {
        put(&mut info, tag, level, &vec![0; length]);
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

    let mut definition = b"dces".to_vec();
    definition.extend(bytes(&[0]));
    // 단 사이 1134, 줄과 글자 격자 없음, 기본 탭 8000
    definition.extend([0x6E, 0x04, 0, 0, 0, 0]);
    definition.extend(bytes(&[8000]));
    let outline = own.outline.and_then(|id| u16::try_from(id.0).ok());
    definition.extend(outline.unwrap_or(0).to_le_bytes());
    definition.resize(47, 0);
    put(&mut out, CTRL_HEADER, 1, &definition);
    let PageSetup {
        width,
        height,
        left,
        right,
        top,
        bottom,
        header,
        footer,
        gutter,
    } = own.page;
    let lengths = [width, height, left, right, top, bottom, header, footer, gutter];
    let mut setup = bytes(&lengths.map(|length| length.0.cast_unsigned()));
    setup.extend([0; 4]);
    put(&mut out, PAGE_DEF, 2, &setup);
    // 각주와 미주: 번호 뒤에 `)`, 1부터, 구분선 길이, 위아래 여백, 선의 종류와 굵기
    for (length, above, below, between) in [(0xFFFF_FFFF, 850, 567, 283), (0x00E0_2FF8, 850, 567, 0)] {
        let mut note = bytes(&[0]);
        for value in [0u16, 0, 0x29, 1] {
            note.extend(value.to_le_bytes());
        }
        note.extend(u32::to_le_bytes(length));
        for value in [above, below, between] {
            note.extend(u16::to_le_bytes(value));
        }
        note.extend([1, 1, 0, 0, 0, 0]);
        put(&mut out, FOOTNOTE_SHAPE, 2, &note);
    }
    // 쪽 테두리는 양쪽·짝수·홀수 쪽의 셋이고 종이에서 1417(5mm) 떨어져 있다. 1번 테두리에 선이 있는 문서도 있으므로 없음(0)으로 둔다.
    for _ in 0..3 {
        let mut fill = bytes(&[1]);
        for value in [1417u16, 1417, 1417, 1417, 0] {
            fill.extend(value.to_le_bytes());
        }
        put(&mut out, PAGE_BORDER_FILL, 2, &fill);
    }
    let mut columns = b"dloc".to_vec();
    // 신문 모양 1단, 너비 같게
    columns.extend([0x04, 0x10]);
    columns.resize(16, 0);
    put(&mut out, CTRL_HEADER, 1, &columns);
    out
}
