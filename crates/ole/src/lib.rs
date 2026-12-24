//! L1. 문서에 든 OLE 개체의 저장소에서 그릴 수 있는 것을 꺼낸다. 개체를 만든 프로그램은 부르지 않는다.

use std::io::{Cursor, Read};

/// 저장소에서 꺼낸 것
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contents {
    /// 한글 차트의 자료. 새것(OOXML)이 있으면 그것이고 없으면 옛것이다.
    pub chart: Option<Vec<u8>>,
    /// 개체가 스스로 그려 둔 모습(WMF나 EMF). 개체를 만든 프로그램이 없어도 보이게 하는 것이다.
    pub presentation: Option<Vec<u8>>,
}

const SIGNATURE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
/// 스트림 하나에서 읽는 양의 한도
const LIMIT: u64 = 64 * 1024 * 1024;

/// OLE 저장소가 아니면 `None`이다. 한글은 저장소 앞에 4바이트(길이)를 더 적는다.
pub fn contents(bytes: &[u8]) -> Option<Contents> {
    let storage = [0, 4].iter().find_map(|skip| {
        let own = bytes.get(*skip..)?;
        own.starts_with(&SIGNATURE).then_some(own)
    })?;
    let mut storage = cfb::CompoundFile::open(Cursor::new(storage)).ok()?;
    let mut read = |name: &str| {
        let mut out = vec![];
        let stream = storage.open_stream(name).ok()?;
        stream.take(LIMIT).read_to_end(&mut out).ok()?;
        (!out.is_empty()).then_some(out)
    };
    let chart = read("/OOXMLChartContents");
    let chart = match chart {
        None => read("/Contents"),
        new => new,
    };
    let presentation = ["/\u{2}OlePres000", "/\u{2}OlePres001"].into_iter();
    let presentation = presentation.filter_map(&mut read).find_map(|own| picture(&own));
    Some(Contents { chart, presentation })
}

/// `OlePres` 스트림의 그림. 클립보드 형식, 대상 장치, 보기와 크기가 앞에 있다(MS-OLEDS 2.3.4).
fn picture(stream: &[u8]) -> Option<Vec<u8>> {
    const METAFILE: u32 = 3;
    const ENHANCED_METAFILE: u32 = 14;
    let number = |at: usize| Some(u32::from_le_bytes(stream.get(at..at + 4)?.try_into().ok()?));
    // 이름이 아니라 번호로 적은 형식이다.
    if number(0)? != 0xFFFF_FFFF || !matches!(number(4)?, METAFILE | ENHANCED_METAFILE) {
        return None;
    }
    // 대상 장치의 크기는 자기 4바이트를 넣어 센 것이다.
    let device = usize::try_from(number(8)?).ok()?.max(4);
    let size_at = 8usize.checked_add(device)?.checked_add(24)?;
    let length = usize::try_from(number(size_at)?).ok()?;
    let start = size_at + 4;
    let own = stream.get(start..start.checked_add(length)?)?;
    (!own.is_empty()).then(|| own.to_vec())
}
