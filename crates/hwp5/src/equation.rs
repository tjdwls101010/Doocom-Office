use crate::{
    docinfo,
    record::{EQEDIT, Record, i32_at, u16_at, u32_at, units},
    shape::below,
};
use doocom_geom::unit::HwpUnit;
use doocom_model::object::Equation;

/// 명세 표 105. 명세와 달리 기준선 뒤에 2바이트가 더 있고, 버전과 글꼴의 이름도 저마다 길이를 갖는다. 옛 문서에는 이름들이 없다.
pub fn read(stream: &[u8], records: &[Record]) -> Option<Equation> {
    let record = below(records).find(|own| own[0].tag == EQEDIT)?;
    let data = &stream[record[0].data.clone()];
    let (script, rest) = string(data.get(4..)?)?;
    let (version, names) = rest.get(12..).and_then(string).unwrap_or_default();
    let (font, _) = string(names).unwrap_or_default();
    Some(Equation {
        // HWPX의 XML에서는 줄바꿈이 `\n` 하나다.
        script: script.replace("\r\n", "\n").replace('\r', "\n"),
        size: HwpUnit(i32_at(rest, 0)?),
        color: docinfo::color(u32_at(rest, 4)?),
        baseline: u16_at(rest, 8)?.cast_signed(),
        whole_line: u32_at(data, 0)? & 1 != 0,
        version,
        font,
    })
}

/// 2바이트로 적은 글자 수와 글, 그 뒤의 바이트
fn string(data: &[u8]) -> Option<(String, &[u8])> {
    let length = usize::from(u16_at(data, 0)?) * 2;
    let (text, rest) = data[2..].split_at_checked(length)?;
    Some((String::from_utf16_lossy(&units(text)), rest))
}
