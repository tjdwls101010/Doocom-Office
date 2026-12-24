#![allow(clippy::unwrap_used)]

use doocom_ole::contents;
use std::io::{Cursor, Write};

/// 스트림들을 담은 저장소. 한글처럼 앞에 길이 4바이트를 붙인다.
fn storage(streams: &[(&str, &[u8])]) -> Vec<u8> {
    let mut file = cfb::CompoundFile::create(Cursor::new(vec![])).unwrap();
    for (name, data) in streams {
        file.create_stream(name).unwrap().write_all(data).unwrap();
    }
    let own = file.into_inner().into_inner();
    let mut out = u32::try_from(own.len()).unwrap().to_le_bytes().to_vec();
    out.extend(own);
    out
}

/// MS-OLEDS 2.3.4 `OLEPresentationStream`: 형식의 표시와 번호, 대상 장치(자기 4바이트뿐), 보기, 순번, 조언, 예약, 너비, 높이, 크기, 그림
fn presentation(format: u32, picture: &[u8]) -> Vec<u8> {
    let head = [
        0xFFFF_FFFF,
        format,
        4,
        1,
        0xFFFF_FFFF,
        2,
        0,
        10_583,
        1429,
        picture.len() as u32,
    ];
    let mut out: Vec<u8> = head.iter().flat_map(|own| own.to_le_bytes()).collect();
    out.extend(picture);
    out
}

const PICTURE: &str = "/\u{2}OlePres000";

#[test]
fn 새_차트_자료가_옛것보다_먼저다() {
    let both = storage(&[("/Contents", b"old"), ("/OOXMLChartContents", b"<new/>")]);
    assert_eq!(contents(&both).unwrap().chart.as_deref(), Some(&b"<new/>"[..]));
    let old = storage(&[("/Contents", b"old")]);
    assert_eq!(contents(&old).unwrap().chart.as_deref(), Some(&b"old"[..]));
    // 길이가 앞에 없는 저장소도 읽는다.
    assert_eq!(contents(&old[4..]), contents(&old));
}

#[test]
fn 개체가_그려_둔_모습을_꺼낸다() {
    for format in [3, 14] {
        let own = storage(&[(PICTURE, &presentation(format, b"metafile"))]);
        assert_eq!(contents(&own).unwrap().presentation.as_deref(), Some(&b"metafile"[..]));
    }
    // 비트맵(8)은 꺼내지 않는다.
    let bitmap = storage(&[(PICTURE, &presentation(8, b"bitmap"))]);
    assert_eq!(contents(&bitmap).unwrap().presentation, None);
}

#[test]
fn 깨진_것은_없는_것으로_본다() {
    assert_eq!(contents(b""), None);
    assert_eq!(contents(b"\xFF\xD8\xFF\xDB JPEG"), None);
    let mut short = presentation(3, b"metafile");
    short.truncate(44);
    let mut huge = presentation(3, b"metafile");
    huge[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    for own in [&short[..], &huge[..], &short[..20]] {
        assert_eq!(contents(&storage(&[(PICTURE, own)])).unwrap().presentation, None);
    }
}
