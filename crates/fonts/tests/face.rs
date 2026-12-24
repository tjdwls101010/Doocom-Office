#![allow(clippy::unwrap_used)]

use doocom_fonts::Fonts;

fn test_font() -> Fonts {
    Fonts::from_file(std::fs::read("../../tests/fonts/test.ttf").unwrap().into(), 0).unwrap()
}

#[test]
fn 글자의_폭은_글꼴_파일에_적힌_값이다() {
    let fonts = test_font();
    let width = |c| fonts.glyph(c).map(|(_, width)| width);
    assert_eq!((width('가'), width('a'), width(' ')), (Some(1.0), Some(0.5), Some(0.3)));
    assert_eq!(width('ㅿ'), None);
}

#[test]
fn 글꼴이_아닌_파일은_거부한다() {
    assert!(Fonts::from_file(b"not a font".as_slice().into(), 0).is_err());
    assert!(Fonts::from_file(std::fs::read("../../tests/fonts/test.ttf").unwrap().into(), 3).is_err());
}
