//! 문서에 든 그림을 파일로 꺼내기

#![allow(clippy::unwrap_used)]

mod common;

use common::{HP, PNG, fonts, hwpx_with, workshop};
use doocom_engine::{Album, FileFormat, PictureFormat, SaveError, Session};
use std::io::{Cursor, Read, Write};

/// 5×4 화소라고 적은 JPEG의 머리
const JPG: &[u8] =
    b"\xff\xd8\xff\xe0\0\x10JFIF\0\x01\x01\0\0\x01\0\x01\0\0\xff\xc0\0\x0b\x08\0\x04\0\x05\x01\x01\x11\0\xff\xd9";
const GIF: &[u8] = b"GIF89a\x03\0\x02\0\0\0\0;";
/// 7×6 화소라고 적은 BMP의 머리
const BMP: &[u8] = b"BM\x1a\0\0\0\0\0\0\0\x1a\0\0\0\x28\0\0\0\x07\0\0\0\x06\0\0\0\x01\0\x18\0\0\0\0\0";
const PCX: &[u8] = b"\x0a\x05\x01\x01 pcx";
const WMF: &[u8] = b"\xd7\xcd\xc6\x9a wmf";

/// 개체 하나의 크기와 자리
const PLACE: &str = r#"<hp:orgSz width="3000" height="1500"/><hp:curSz width="3000" height="1500"/><hp:sz width="3000" widthRelTo="ABSOLUTE" height="1500" heightRelTo="ABSOLUTE"/><hp:pos treatAsChar="1" vertRelTo="PARA" horzRelTo="PARA" vertAlign="TOP" horzAlign="LEFT"/>"#;

fn pic(name: &str) -> String {
    format!(r#"<hp:pic id="2">{PLACE}<hc:img binaryItemIDRef="{name}"/></hp:pic>"#)
}

fn paragraph(inside: &str) -> String {
    format!(
        r#"<hp:subList><hp:p id="9" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0">{inside}</hp:run></hp:p></hp:subList>"#
    )
}

/// `files`(이름, 목차의 주소, 내용)를 담은 꾸러미. 내용이 없으면 목차에만 있다.
fn document(bodies: &[&str], files: &[(&str, &str, Option<&[u8]>)]) -> Vec<u8> {
    let bodies: Vec<(&str, &[(usize, i32)])> = bodies.iter().map(|own| (*own, &[][..])).collect();
    let plain = hwpx_with(&bodies, |section| section);
    let mut old = zip::ZipArchive::new(Cursor::new(plain)).unwrap();
    let mut new = zip::ZipWriter::new(Cursor::new(vec![]));
    let options = zip::write::SimpleFileOptions::default();
    for at in 0..old.len() {
        let mut file = old.by_index(at).unwrap();
        let name = file.name().unwrap().into_owned();
        let mut own = vec![];
        file.read_to_end(&mut own).unwrap();
        if name.starts_with("BinData/") {
            continue;
        }
        if name.ends_with("header.xml") {
            let fill = r#"<hh:borderFills itemCnt="1"><hh:borderFill id="1"><hc:fillBrush><hc:imgBrush mode="TILE"><hc:img binaryItemIDRef="ground"/></hc:imgBrush></hc:fillBrush></hh:borderFill></hh:borderFills>"#;
            let text = String::from_utf8(own).unwrap();
            own = text
                .replace("<hh:charProperties", &format!("{fill}<hh:charProperties"))
                .into_bytes();
        }
        if name.ends_with(".hpf") {
            let items: String = files
                .iter()
                .map(|(id, href, _)| {
                    let embedded = if href.starts_with("BinData/") { "1" } else { "0" };
                    format!(r#"<opf:item id="{id}" href="{href}" isEmbeded="{embedded}"/>"#)
                })
                .collect();
            own = format!(r#"<opf:package><opf:manifest><opf:item id="s" href="Contents/section0.xml"/>{items}</opf:manifest><opf:spine><opf:itemref idref="s"/></opf:spine></opf:package>"#).into_bytes();
        }
        new.start_file(name, options).unwrap();
        new.write_all(&own).unwrap();
    }
    for (_, href, own) in files {
        if let Some(own) = own {
            new.start_file(*href, options).unwrap();
            new.write_all(own).unwrap();
        }
    }
    new.finish().unwrap().into_inner()
}

/// (주소, 형식, 내용)
fn told(album: &Album) -> Vec<(String, PictureFormat, Vec<u8>)> {
    let own = album.pictures.iter().enumerate();
    own.map(|(index, own)| (own.at.clone(), own.format, album.content(index).unwrap()))
        .collect()
}

#[test]
fn every_picture_comes_out_once_as_the_bytes_that_were_put_in() {
    let cell = format!(
        r#"<hp:tbl id="1" rowCnt="1" colCnt="1">{PLACE}<hp:tr><hp:tc borderFillIDRef="1">{}<hp:cellAddr colAddr="0" rowAddr="0"/><hp:cellSpan colSpan="1" rowSpan="1"/><hp:cellSz width="3000" height="1500"/></hp:tc></hp:tr></hp:tbl>"#,
        paragraph(&pic("b"))
    );
    let group = format!(r#"<hp:container id="4">{PLACE}{}{}</hp:container>"#, pic("c"), pic("d"));
    let filled = format!(
        r#"<hp:rect id="5">{PLACE}<hc:fillBrush><hc:imgBrush mode="TILE"><hc:img binaryItemIDRef="e"/></hc:imgBrush></hc:fillBrush></hp:rect>"#
    );
    let header = format!(
        r#"<hp:ctrl><hp:header id="6" applyPageType="BOTH">{}</hp:header></hp:ctrl>"#,
        paragraph(&pic("f"))
    );
    let twice = pic("a") + &pic("copy");
    // 확장자가 내용과 다른 것도 있다.
    let files: Vec<(&str, &str, Option<&[u8]>)> = vec![
        ("a", "BinData/a.bmp", Some(&PNG)),
        ("b", "BinData/b.jpg", Some(JPG)),
        ("c", "BinData/c.gif", Some(GIF)),
        ("d", "BinData/d.bmp", Some(BMP)),
        ("e", "BinData/e.wmf", Some(WMF)),
        ("f", "BinData/f.tif", Some(b"II*\0 tiff")),
        ("ground", "BinData/ground.png", Some(PCX)),
        ("copy", "BinData/copy.png", Some(&PNG)),
        ("unused", "BinData/unused.png", Some(b"\x89PNG\r\n\x1a\n unused")),
    ];
    let bytes = document(&[&pic("a"), &cell, &group, &filled, &header, &twice], &files);
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    let album = session.album(None).unwrap();
    let expected = [
        ("s1/p1/o1", PictureFormat::Png, &PNG[..]),
        // 칸의 배경은 표의 것이다.
        ("s1/p2/t1", PictureFormat::Pcx, PCX),
        ("s1/p2/t1/r1c1/p1/o1", PictureFormat::Jpg, JPG),
        ("s1/p3/o1", PictureFormat::Gif, GIF),
        ("s1/p3/o1", PictureFormat::Bmp, BMP),
        ("s1/p4/o1", PictureFormat::Wmf, WMF),
        ("s1/p5/h1/p1/o1", PictureFormat::Tiff, b"II*\0 tiff"),
    ];
    assert_eq!(
        told(&album),
        expected.map(|(at, format, own)| (at.to_owned(), format, own.to_vec()))
    );
    assert!(album.skipped.is_empty(), "{:?}", album.skipped);
    assert_eq!(
        (
            album.pictures[0].page,
            album.pictures[0].width,
            album.pictures[0].height
        ),
        (Some(1), Some(1), Some(1))
    );
    // GIF의 머리에 적은 크기
    assert_eq!((album.pictures[3].width, album.pictures[3].height), (Some(3), Some(2)));
    assert_eq!(album.pictures[5].width, None);

    // 묶음 하나를 고르면 그 안의 것을 모두 준다.
    let one = session.album(Some(&"s1/p3/o1".to_owned().try_into().unwrap())).unwrap();
    assert_eq!(
        told(&one).iter().map(|own| own.1).collect::<Vec<_>>(),
        [PictureFormat::Gif, PictureFormat::Bmp]
    );
    // 표를 고르면 배경과 칸에 든 것이다. 하나만 꺼내도 번호는 문서 전체에서의 순번으로 바꿀 수 있다.
    let at = "s1/p2/t1".to_owned().try_into().unwrap();
    let mut table = session.album(Some(&at)).unwrap();
    assert_eq!(
        told(&table).iter().map(|own| own.1).collect::<Vec<_>>(),
        [PictureFormat::Pcx, PictureFormat::Jpg]
    );
    table.number_as(&album);
    assert_eq!(table.file_name(1, "보고서", "jpg"), "보고서-그림 03.jpg");
    assert_eq!(session.pictures_in(&at), (2, None));
    let missing = "s1/p1/o9".to_owned().try_into().unwrap();
    assert!(session.album(Some(&missing)).is_err());
    assert_eq!(session.pictures_in(&missing), (0, None));
}

#[test]
fn pictures_without_content_say_why() {
    let bodies = ["linked", "gone", "empty", "broken", "cut", "nowhere"].map(pic);
    let bodies = bodies.each_ref().map(|own| &own[..]);
    let files: Vec<(&str, &str, Option<&[u8]>)> = vec![
        ("linked", "C:/사진/산.jpg", None),
        ("gone", "BinData/gone.png", None),
        ("empty", "BinData/empty.png", Some(b"")),
        ("broken", "BinData/broken.png", Some(b"png?")),
        // 크기를 적은 머리까지만 남았다.
        ("cut", "BinData/cut.png", Some(&PNG[..33])),
    ];
    let mut session = Session::from_bytes(&document(&bodies, &files), fonts()).unwrap();
    let album = session.album(None).unwrap();
    assert!(album.pictures.is_empty());
    let told: Vec<(String, &str)> = album
        .skipped
        .iter()
        .map(|own| (own.at.clone(), &own.reason[..]))
        .collect();
    let missing = "그림의 내용이 문서에 없다";
    let expected = [
        (
            "s1/p1/o1",
            "문서에 넣지 않고 밖의 파일을 가리키기만 한 그림이다: C:/사진/산.jpg",
        ),
        ("s1/p2/o1", missing),
        ("s1/p3/o1", missing),
        ("s1/p4/o1", "내용이 손상되었거나 알 수 없는 형식의 그림이다"),
        ("s1/p5/o1", "내용이 손상되었거나 알 수 없는 형식의 그림이다"),
        ("s1/p6/o1", missing),
    ];
    assert_eq!(told, expected.map(|(at, reason)| (at.to_owned(), reason)));
    // 거듭 물어도 같은 답이다.
    for _ in 0..2 {
        let one = session.pictures_in(&"s1/p5/o1".to_owned().try_into().unwrap());
        assert_eq!(one, (0, Some("내용이 손상되었거나 알 수 없는 형식의 그림이다".into())));
    }
}

#[test]
fn files_are_numbered_and_never_half_made_over_existing_ones() {
    let files: Vec<(&str, &str, Option<&[u8]>)> =
        vec![("a", "BinData/a.png", Some(&PNG)), ("b", "BinData/b.jpg", Some(JPG))];
    let mut session = Session::from_bytes(&document(&[&pic("a"), &pic("b")], &files), fonts()).unwrap();
    let album = session.album(None).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let names = ["보고서-그림 01.png", "보고서-그림 02.jpg"].map(|own| folder.path().join(own));
    std::fs::write(&names[1], "있던 것").unwrap();
    assert!(
        matches!(album.save_all(folder.path(), "보고서", false), Err((made, SaveError::AlreadyExists(own))) if made.is_empty() && own == names[1])
    );
    assert!(!names[0].exists() && std::fs::read(&names[1]).unwrap() == "있던 것".as_bytes());
    assert_eq!(album.save_all(folder.path(), "보고서", true).unwrap(), names);
    assert_eq!(
        (std::fs::read(&names[0]).unwrap(), std::fs::read(&names[1]).unwrap()),
        (PNG.to_vec(), JPG.to_vec())
    );
    // 도중에 막히면 이미 만든 것을 함께 말한다. 없는 그림을 빈 파일로 덮지도 않는다.
    std::fs::remove_file(&names[1]).unwrap();
    std::fs::create_dir(&names[1]).unwrap();
    assert_eq!(
        album.save_all(folder.path(), "보고서", true).err().unwrap().0,
        [names[0].clone()]
    );
    assert!(album.save(9, &names[0], true).is_err());
    assert_eq!(std::fs::read(&names[0]).unwrap(), PNG);
}

#[test]
fn a_picture_just_put_in_comes_out_and_survives_the_other_format() {
    let mut session = workshop();
    session
        .run(
            "picture.insert",
            serde_json::json!({ "at": "s1/p7", "data": base64(GIF) }),
        )
        .unwrap();
    let album = session.album(None).unwrap();
    // 뒤에 문서를 되돌려도 떼어 낸 것은 그대로다.
    session.undo();
    let before = told(&album);
    assert_eq!(
        before.iter().map(|own| own.2.clone()).collect::<Vec<_>>(),
        [PNG.to_vec(), GIF.to_vec()]
    );
    session.redo();
    // hwp는 그림을 압축해 둔다.
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("가.hwp");
    session.save_as(&file, false, true).unwrap();
    let mut again = Session::open(&file, None, fonts()).unwrap();
    assert_eq!(again.format(), FileFormat::Hwp);
    assert_eq!(told(&again.album(None).unwrap()), before);
}

fn base64(bytes: &[u8]) -> String {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    STANDARD.encode(bytes)
}

const _: &str = HP;
