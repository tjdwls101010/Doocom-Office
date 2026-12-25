#![allow(clippy::unwrap_used)]

use doocom_fonts::{FontKind, Fonts, Request, Widths};

fn test_font() -> Fonts {
    Fonts::from_file(std::fs::read("../../tests/fonts/test.ttf").unwrap().into(), 0).unwrap()
}

#[test]
fn 글자의_폭은_글꼴_파일에_적힌_값이다() {
    let fonts = test_font();
    let face = fonts.face(Request::default());
    let width = |c| {
        let own = fonts.advance(face, c);
        (own.em, own.known)
    };
    assert_eq!(
        (width('가'), width('a'), width(' ')),
        ((1.0, true), (0.5, true), (0.3, true))
    );
    // 모르는 글자는 전각으로 본다.
    assert_eq!(width('ㅿ'), (1.0, false));
    assert_eq!(fonts.drawing(face, 'ㅿ'), None);
}

#[test]
fn 글꼴이_아닌_파일은_거부한다() {
    assert!(Fonts::from_file(b"not a font".as_slice().into(), 0).is_err());
    assert!(Fonts::from_file(std::fs::read("../../tests/fonts/test.ttf").unwrap().into(), 3).is_err());
}

/// 이름, 종류, 문서가 적어 둔 대체 글꼴로 고른 글꼴에서 글자의 폭
fn width(name: &str, kind: FontKind, substitute: Option<(&str, FontKind)>, c: char) -> f64 {
    let fonts = Fonts::installed().unwrap();
    let face = fonts.face(Request {
        name,
        kind,
        substitute,
        ..Request::default()
    });
    fonts.advance(face, c).em
}

const TTF: FontKind = FontKind::TrueType;
const HFT: FontKind = FontKind::Hancom;

/// 기대값은 한글이 만든 PDF에 적힌 폭(1/1000 em으로 내린 값)이다.
#[test]
fn 이_컴퓨터에_없는_글꼴의_폭도_안다() {
    let pdf = |name, c| (width(name, TTF, None, c) * 1000.0).floor();
    assert_eq!((pdf("함초롬바탕", '가'), pdf("함초롬바탕", 'A')), (970.0, 706.0));
    assert_eq!((pdf("맑은 고딕", '가'), pdf("맑은 고딕", ' ')), (1000.0, 351.0));
    assert_eq!(
        (pdf("KoPub돋움체 Light", '가'), pdf("KoPub바탕체 Light", '가')),
        (872.0, 936.0)
    );
    // 영문 이름으로 적힌 문서도 있다.
    assert_eq!(pdf("HCR Batang", '가'), 970.0);
}

/// 한글은 저장할 때 글꼴이 없었던 문서에 대체 글꼴을 적는다. 다만 한글 글꼴을 영문 이름으로는 찾지 못해 원래 글꼴로 잰다.
#[test]
fn 적힌_대체_글꼴의_폭으로_잰다() {
    let kopub = |substitute| width("KoPub돋움체 Light", TTF, substitute, '가');
    assert_eq!(kopub(Some(("한컴바탕", TTF))), 1.0);
    assert_eq!(kopub(Some(("HCR Batang", TTF))), 0.872);
    // 모르는 글꼴은 한컴바탕으로 잰다.
    let default = |c| width("한컴바탕", TTF, None, c);
    assert_eq!(width("세상에 없는 글꼴", TTF, None, 'a'), default('a'));
}

/// 맑은 고딕에는 `・`가 없다. 한글은 함초롬돋움으로 그린다(PDF 83곳).
#[test]
fn 글꼴에_없는_글자는_정해진_글꼴로_잰다() {
    let dotum = width("함초롬돋움", TTF, None, '・');
    assert_eq!(width("맑은 고딕", TTF, None, '・'), dotum);
}

/// 한글 2020의 PDF 넷(`issue3587`의 네 문서)은 😀를 Segoe UI Emoji로 찍고, 그 안에 적힌 폭이 1373/1000이다.
#[test]
fn 이모지는_글꼴과_상관없이_한글이_대신_쓰는_글꼴의_폭이다() {
    for name in ["함초롬바탕", "맑은 고딕", "없는 글꼴"] {
        assert_eq!(width(name, FontKind::TrueType, None, '😀'), 1.373, "{name}");
    }
}

#[test]
fn 한글의_글꼴만_굵게_하면_넓어진다() {
    let fonts = Fonts::installed().unwrap();
    let widens = |name, kind| {
        let face = fonts.face(Request {
            name,
            kind,
            bold: true,
            ..Request::default()
        });
        fonts.advance(face, 'A').widens_when_bold
    };
    assert!(widens("한양신명조", HFT));
    assert!(!widens("HCI Poppy", HFT) && !widens("바탕", TTF));
}

/// 저장된 줄로 알아낸 방법을 주면 규칙과 다르게 잰다.
#[test]
fn 어느_폭으로_쟀는지_정해_줄_수_있다() {
    let fonts = Fonts::installed().unwrap();
    let request = Request {
        name: "KoPub돋움체 Light",
        kind: TTF,
        substitute: Some(("한컴바탕", TTF)),
        ..Request::default()
    };
    assert_eq!(fonts.readings(request), [Widths::ByRule, Widths::TrueType]);
    let own = fonts.face(Request {
        widths: Widths::TrueType,
        ..request
    });
    assert_eq!(fonts.advance(own, '가').em, 0.872);
}

/// macOS에 늘 있는 글꼴로만 본다.
#[cfg(target_os = "macos")]
mod installed {
    use doocom_fonts::{FontKind, Fonts, Request, Widths};

    /// 그리는 글꼴의 이름과, 그것이 이미 굵은가
    fn drawn(name: &str, bold: bool, c: char) -> (String, bool) {
        let fonts = Fonts::installed().unwrap();
        let face = fonts.face(Request {
            name,
            bold,
            ..Request::default()
        });
        let own = fonts.drawing(face, c).unwrap();
        (fonts.file(own.file).name().to_owned(), own.bold)
    }

    #[test]
    fn 설치된_글꼴로_그리고_굵은_글꼴이_있으면_그것을_쓴다() {
        assert_eq!(drawn("Arial", false, 'a'), ("ArialMT".into(), false));
        assert_eq!(drawn("Arial", true, 'a'), ("Arial-BoldMT".into(), true));
        assert_eq!(drawn("arial", false, 'a'), ("ArialMT".into(), false));
    }

    /// 없는 글꼴은 이름의 갈래(고딕, 명조)에 맞는 것으로 그린다. 글꼴에 없는 글자도 마찬가지다.
    #[test]
    fn 없는_글꼴은_비슷한_것으로_그린다() {
        assert_eq!(drawn("없는 고딕", false, '가').0, "AppleSDGothicNeo-Regular");
        assert_eq!(drawn("없는 명조", false, '가').0, "AppleMyungjo");
        assert_eq!(drawn("Arial", false, '가').0, "AppleSDGothicNeo-Regular");
        assert_eq!(drawn("없는 명조", false, '😀').0, "AppleColorEmoji");
    }

    /// 굵기의 차례는 한글의 PDF에 심긴 글꼴의 농도에서 왔다: 돋움 0.20, 휴먼고딕 0.23, 태고딕 0.29, 맑은 고딕 굵게 0.36, HY견고딕 0.40.
    #[test]
    fn 굵은_글꼴이_없으면_굵기가_가까운_것으로_그린다() {
        let weight = |name, bold| {
            let (own, already) = drawn(name, bold, '가');
            (own.replace("AppleSDGothicNeo-", ""), already)
        };
        assert_eq!(weight("돋움", false), ("Regular".into(), false));
        // 돋움에는 굵은 글꼴이 없어 한글도 획을 덧그린다.
        assert_eq!(weight("돋움", true), ("Regular".into(), false));
        assert_eq!(weight("휴먼고딕", false), ("Medium".into(), false));
        assert_eq!(weight("신명 태고딕", false), ("Bold".into(), false));
        assert_eq!(weight("맑은 고딕", true), ("ExtraBold".into(), true));
        assert_eq!(weight("HY견고딕", false), ("Heavy".into(), false));
        assert_eq!(weight("HY헤드라인M", false), ("Heavy".into(), false));
    }

    /// 저장된 줄이 한컴바탕의 폭과 맞으면 한글도 그 글꼴이 없어 한컴바탕으로 그린 것이다. `2025 행정업무운영 편람`의 KoPub돋움체가 한글 PDF에서 그렇다.
    #[test]
    fn 한글이_바꿔_쓴_글꼴이면_바뀐_글꼴의_갈래로_그린다() {
        let fonts = Fonts::installed().unwrap();
        let name = |widths| {
            let face = fonts.face(Request {
                name: "KoPub돋움체 Bold",
                widths,
                ..Request::default()
            });
            fonts.file(fonts.drawing(face, '가').unwrap().file).name().to_owned()
        };
        assert_eq!(name(Widths::ByRule), "AppleSDGothicNeo-Bold");
        assert_eq!(name(Widths::Default), "AppleMyungjo");
    }

    /// 한컴의 글꼴에만 있는 문자는 같은 모양의 표준 문자로 그린다.
    #[test]
    fn 한글만_쓰는_문자는_같은_모양의_글리프로_그린다() {
        let fonts = Fonts::installed().unwrap();
        let face = fonts.face(Request {
            name: "없는 명조",
            ..Request::default()
        });
        for (own, standard) in [
            ('\u{f0854}', '『'),
            ('\u{f0288}', '⓪'),
            ('\u{f0291}', '⑨'),
            ('\u{f03c5}', '▢'),
        ] {
            assert_eq!(fonts.drawing(face, own), fonts.drawing(face, standard));
            assert!(fonts.drawing(face, own).is_some(), "{standard}");
        }
        assert_eq!(fonts.drawing(face, '\u{f0700}'), None);
    }

    /// 전각으로 그려진 따옴표는 폭의 반 넘게 비어 있다.
    #[test]
    fn 글리프의_잉크가_놓인_자리를_안다() {
        let fonts = Fonts::installed().unwrap();
        let face = fonts.face(Request {
            name: "AppleMyungjo",
            ..Request::default()
        });
        let quote = fonts.drawing(face, '‘').unwrap();
        let (left, right) = fonts.ink(&quote).unwrap();
        assert!(quote.em > 0.9 && left > 0.5 && right - left < 0.3, "{left} {right}");
        let blank = fonts.drawing(face, ' ').unwrap();
        assert_eq!(fonts.ink(&blank), None);
    }

    /// 글머리 기호는 흔히 기호 글꼴의 자리(U+F09F 같은 것)로 적혀 있다.
    #[test]
    fn 기호_글꼴의_자리에_적힌_글자는_그_글꼴로_그린다() {
        assert_eq!(drawn("바탕", false, '\u{f09f}').0, "Wingdings-Regular");
    }

    #[test]
    fn 문서가_적어_둔_대신_쓸_글꼴을_먼저_쓴다() {
        let fonts = Fonts::installed().unwrap();
        let face = fonts.face(Request {
            name: "없는 글꼴",
            substitute: Some(("Times New Roman", FontKind::TrueType)),
            ..Request::default()
        });
        let own = fonts.drawing(face, 'a').unwrap();
        assert_eq!(fonts.file(own.file).name(), "TimesNewRomanPSMT");
        assert_eq!(own.em, 909.0 / 2048.0);
    }

    /// 어느 글꼴에도 없는 글자에 엉뚱한 모양을 주지 않는다.
    #[test]
    fn 어디에도_없는_글자는_그리지_않는다() {
        let fonts = Fonts::installed().unwrap();
        let face = fonts.face(Request::default());
        assert_eq!(fonts.drawing(face, '\u{10abcd}'), None);
    }
}

#[test]
#[cfg(target_os = "macos")]
fn 폭_없는_표시_문자를_물어도_멈추지_않는다() {
    // CFString은 U+FEFF를 지우므로 빈 글에서 글꼴을 묻게 된다. `issue8842`의 보고서에 이 글자가 있다.
    let fonts = Fonts::installed().unwrap();
    let face = fonts.face(Request {
        name: "없는 글꼴",
        ..Request::default()
    });
    for character in ['\u{feff}', '\0', '\u{ffff}', '\u{10ffff}'] {
        let _ = fonts.drawing(face, character);
    }
    assert!(fonts.drawing(face, '가').is_some());
}
