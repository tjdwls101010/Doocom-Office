//! 모양 표의 기대값은 명세와 한글 저장본의 레코드 배치를 보고 손으로 적었다.

#![allow(clippy::unwrap_used)]

use doocom_geom::{color::Color, unit::HwpUnit};
use doocom_hwp5::{read_styles, write_styles};
use doocom_model::style::*;

fn 레코드(out: &mut Vec<u8>, tag: u32, payload: &[u8]) {
    out.extend((tag | (payload.len() as u32) << 20).to_le_bytes());
    out.extend(payload);
}

fn 문자열(out: &mut Vec<u8>, value: &str) {
    out.extend((value.encode_utf16().count() as u16).to_le_bytes());
    for unit in value.encode_utf16() {
        out.extend(unit.to_le_bytes());
    }
}

fn 왕복한다(bytes: &[u8], expected: &Styles) {
    assert_eq!(&read_styles(bytes).unwrap(), expected);
    assert_eq!(&read_styles(&write_styles(expected, 1, 3)).unwrap(), expected);
}

#[test]
fn 언어별_글꼴과_대체_글꼴을_읽고_쓴다() {
    let mut bytes = vec![];
    레코드(
        &mut bytes,
        17,
        &[0, 1, 1, 0, 0, 0, 0, 0]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    let mut font = vec![0x81];
    문자열(&mut font, "바탕");
    font.push(2);
    문자열(&mut font, "한글");
    레코드(&mut bytes, 19, &font);
    레코드(&mut bytes, 19, &[2, 1, 0, b'A', 0]);

    let mut expected = Styles::default();
    expected.fonts.0[0].push(FontFace {
        name: "바탕".into(),
        kind: FontKind::TrueType,
        substitute: Some(("한글".into(), FontKind::Hancom)),
    });
    expected.fonts.0[1].push(FontFace {
        name: "A".into(),
        kind: FontKind::Hancom,
        substitute: None,
    });
    왕복한다(&bytes, &expected);
}

#[test]
fn 글자와_문단_모양의_속성과_길이를_읽고_쓴다() {
    let mut bytes = vec![];
    let mut ch = vec![];
    for id in 0..7u16 {
        ch.extend(id.to_le_bytes());
    }
    ch.extend([95; 7]);
    ch.extend([254; 7]);
    ch.extend([110; 7]);
    ch.extend([3; 7]);
    ch.extend(1200i32.to_le_bytes());
    ch.extend(
        (3u32
            | 3 << 2
            | 2 << 4
            | 4 << 8
            | 2 << 11
            | 1 << 14
            | 1 << 16
            | 1 << 18
            | 5 << 21
            | 1 << 25
            | 3 << 26
            | 1 << 30)
            .to_le_bytes(),
    );
    ch.extend([250, 7]);
    ch.extend([1, 2, 3, 0, 4, 5, 6, 0, 7, 8, 9, 0, 10, 11, 12, 0, 2, 0, 13, 14, 15, 0]);
    레코드(&mut bytes, 21, &ch);
    let mut pa =
        (5u32 << 2 | 1 << 5 | 1 << 7 | 1 << 8 | 12 << 9 | 15 << 16 | 2 << 20 | 1 << 22 | 2 << 23 | 4 << 25 | 3 << 28)
            .to_le_bytes()
            .to_vec();
    for value in [200i32, 300, -400, 500, 600, 160] {
        pa.extend(value.to_le_bytes());
    }
    for value in [5i16, 3, 2, -10, 20, 30, 40] {
        pa.extend(value.to_le_bytes());
    }
    for value in [0x31i32, 3, 2400] {
        pa.extend(value.to_le_bytes());
    }
    레코드(&mut bytes, 25, &pa);

    let rgb = |red, green, blue| Color { red, green, blue };
    let expected = Styles {
        char_shapes: vec![CharShape {
            font: PerScript([0, 1, 2, 3, 4, 5, 6]),
            ratio: PerScript([95; 7]),
            spacing: PerScript([-2; 7]),
            relative_size: PerScript([110; 7]),
            offset: PerScript([3; 7]),
            size: HwpUnit(1200),
            bold: true,
            italic: true,
            color: rgb(1, 2, 3),
            shade: Some(rgb(7, 8, 9)),
            underline: Some(Underline {
                place: UnderlinePlace::Above,
                kind: LineKind::Dash,
                color: rgb(4, 5, 6),
            }),
            strike: Some(Strike {
                kind: LineKind::DashDot,
                color: rgb(13, 14, 15),
            }),
            outline: Some(Outline::Dash),
            shadow: Some(Shadow {
                continuous: true,
                x: -6,
                y: 7,
                color: rgb(10, 11, 12),
            }),
            relief: Some(Relief::Sunken),
            script_position: Some(ScriptPosition::Subscript),
            emphasis: 5,
            font_space: true,
            kerning: true,
            border_fill: Some(BorderFillId(2)),
        }],
        para_shapes: vec![ParaShape {
            alignment: Alignment::DistributeWords,
            indent: HwpUnit(-200).into(),
            margin_left: HwpUnit(100).into(),
            margin_right: HwpUnit(150).into(),
            space_before: HwpUnit(250).into(),
            space_after: HwpUnit(300).into(),
            line_spacing: LineSpacing::AtLeast(HwpUnit(1200)),
            hangul_break: BreakUnit::Character,
            latin_break: LatinBreak::Hyphen,
            condense: 12,
            vertical_alignment: VerticalAlignment::Center,
            font_line_height: true,
            snap_to_grid: true,
            wrap: Wrap::Squeeze,
            space_hangul_latin: true,
            space_hangul_digit: true,
            widow_orphan: true,
            keep_with_next: true,
            keep_lines: true,
            page_break_before: true,
            heading: Heading::Number {
                numbering: NumberingId(3),
                level: 4,
            },
            tab_stops: TabStopsId(5),
            border: ParaBorder {
                fill: Some(BorderFillId(2)),
                left: HwpUnit(-10),
                right: HwpUnit(20),
                top: HwpUnit(30),
                bottom: HwpUnit(40),
                connect: true,
                ignore_margin: true,
            },
        }],
        ..Styles::default()
    };
    왕복한다(&bytes, &expected);
}

#[test]
fn 테두리와_겹친_채우기의_그림_번호를_읽고_쓴다() {
    let mut bytes = vec![];
    let mut border = (3u16 | 2 << 2 | 3 << 5 | 2 << 8 | 1 << 11).to_le_bytes().to_vec();
    border.extend([
        1, 3, 1, 2, 3, 0, 0, 0, 0, 0, 0, 0, 3, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 8, 1, 0, 0, 0, 0,
    ]);
    for value in [7i32, -1, 0x030201, 5] {
        border.extend(value.to_le_bytes());
    }
    border.push(2);
    for value in [45i32, 20, 70, 30, 3, 0, 35, 100, 0, 0xff, 0xffffff] {
        border.extend(value.to_le_bytes());
    }
    border.extend([5, 251, 4, 4, 3, 0, 1, 0, 0, 0, 60, 17, 18, 19]);
    레코드(&mut bytes, 20, &border);

    let expected = Styles {
        border_fills: vec![BorderFill {
            left: Some(Border {
                kind: LineKind::Solid,
                width: 3,
                color: Color {
                    red: 1,
                    green: 2,
                    blue: 3,
                },
            }),
            top: Some(Border {
                kind: LineKind::Dash,
                width: 2,
                color: Color::BLACK,
            }),
            diagonal: Some(Border {
                kind: LineKind::Double,
                width: 1,
                color: Color::BLACK,
            }),
            slash: Diagonal {
                shape: 2,
                crooked: 2,
                reversed: true,
            },
            back_slash: Diagonal {
                shape: 3,
                ..Diagonal::default()
            },
            three_d: true,
            shadow: true,
            fill: Fill {
                solid: Some(SolidFill {
                    color: None,
                    hatch: Some(Hatch {
                        pattern: 6,
                        color: Color {
                            red: 1,
                            green: 2,
                            blue: 3,
                        },
                    }),
                    alpha: 17,
                }),
                gradient: Some(Gradient {
                    kind: GradientKind::Radial,
                    angle: 45,
                    center_x: 20,
                    center_y: 70,
                    steps: 30,
                    step_center: 60,
                    stops: vec![
                        (Color::BLACK, Some(0)),
                        (
                            Color {
                                red: 255,
                                green: 0,
                                blue: 0,
                            },
                            Some(35),
                        ),
                        (
                            Color {
                                red: 255,
                                green: 255,
                                blue: 255,
                            },
                            Some(100),
                        ),
                    ],
                    alpha: 18,
                }),
                image: Some(ImageFill {
                    image: Image {
                        resource: ResourceId(3),
                        brightness: 4,
                        contrast: -5,
                        effect: ImageEffect::Pattern,
                    },
                    mode: 5,
                    alpha: 19,
                }),
            },
            ..BorderFill::default()
        }]
        .into(),
        ..Styles::default()
    };
    왕복한다(&bytes, &expected);
}

#[test]
fn 탭과_번호와_글머리표와_이름_있는_스타일을_읽고_쓴다() {
    let mut bytes = vec![];
    레코드(&mut bytes, 22, &[3, 0, 0, 0, 1, 0, 0, 0, 64, 6, 0, 0, 3, 2, 0, 0]);
    let head = [0x9e, 0, 0, 0, 0xf8, 0xff, 32, 0, 0, 0, 0, 0];
    let mut number = vec![];
    for _ in 0..7 {
        number.extend(head);
        문자열(&mut number, "^1.");
    }
    number.extend(3u16.to_le_bytes());
    레코드(&mut bytes, 23, &number);
    let mut bullet = head.to_vec();
    bullet.extend([0x22, 0x20, 1, 0, 0, 0, 4, 251, 1, 3, 1, 0x13, 0x27]);
    레코드(&mut bytes, 24, &bullet);
    let mut named = vec![];
    문자열(&mut named, "바탕글");
    문자열(&mut named, "Normal");
    named.extend([5, 2, 18, 4, 4, 0, 5, 0, 0, 0]);
    레코드(&mut bytes, 26, &named);

    let head = ParaHead {
        alignment: HeadAlignment::Right,
        number_kind: 4,
        own_width: true,
        auto_indent: true,
        width_adjust: HwpUnit(-8),
        text_offset: TextOffset::Length(HwpUnit(32)),
        char_shape: Some(CharShapeId(0)),
    };
    let mut levels = vec![
        NumberingLevel {
            head,
            format: "^1.".into(),
            start: 1
        };
        7
    ];
    levels[0].start = 3;
    let expected = Styles {
        tab_stops: vec![TabStops {
            stops: vec![TabStop {
                position: HwpUnit(800).into(),
                alignment: TabAlignment::Decimal,
                leader: Some(LineKind::Dot),
            }],
            auto_left: true,
            auto_right: true,
        }],
        numberings: vec![Numbering { start: 3, levels }].into(),
        bullets: vec![Bullet {
            head,
            character: '•',
            image: Some(Image {
                resource: ResourceId(259),
                brightness: -5,
                contrast: 4,
                effect: ImageEffect::Grayscale,
            }),
            checked_character: Some('✓'),
        }]
        .into(),
        named: vec![NamedStyle {
            name: "바탕글".into(),
            english_name: "Normal".into(),
            kind: StyleKind::Character,
            para_shape: ParaShapeId(4),
            char_shape: CharShapeId(5),
            next: StyleId(2),
            language: 1042,
            locked: true,
        }],
        ..Styles::default()
    };
    왕복한다(&bytes, &expected);
}

#[test]
fn 짧은_글자와_문단_레코드도_읽는다() {
    let mut bytes = vec![];
    let mut character = [0; 68];
    character[46..50].copy_from_slice(&(1u32 << 18).to_le_bytes());
    character[52..56].copy_from_slice(&[3, 2, 1, 0]);
    character[60..64].fill(255);
    레코드(&mut bytes, 21, &character);
    let mut paragraph = [0; 42];
    paragraph[0] = 1;
    paragraph[24..28].copy_from_slice(&2000i32.to_le_bytes());
    레코드(&mut bytes, 25, &paragraph);

    let styles = read_styles(&bytes).unwrap();
    assert_eq!(styles.char_shapes[0].border_fill, None);
    assert_eq!(styles.char_shapes[0].shade, None);
    assert_eq!(
        styles.char_shapes[0].strike,
        Some(Strike {
            kind: LineKind::Solid,
            color: Color {
                red: 3,
                green: 2,
                blue: 1
            },
        })
    );
    assert_eq!(styles.para_shapes[0].line_spacing, LineSpacing::Fixed(HwpUnit(1000)));
}

#[test]
fn 쓰는_번호와_개수와_확장_수준이_명세의_자리에_있다() {
    let head = ParaHead {
        char_shape: None,
        ..ParaHead::default()
    };
    let mut levels = vec![
        NumberingLevel {
            head,
            format: String::new(),
            start: 1
        };
        10
    ];
    levels[7].format = "^8".into();
    levels[9].start = 23;
    let styles = Styles {
        numberings: vec![Numbering { start: 7, levels }].into(),
        ..Styles::default()
    };
    let encoded = write_styles(&styles, 2, 3);
    // 26바이트 문서 속성에는 구역 수, 72바이트 아이디 매핑에는 그림 수와 11번 칸의 문단 번호 수가 온다.
    assert_eq!(&encoded[..6], &[16, 0, 0xa0, 1, 2, 0]);
    assert_eq!(&encoded[30..38], &[17, 0, 0x80, 4, 3, 0, 0, 0]);
    assert_eq!(&encoded[78..82], &[1, 0, 0, 0]);
    // 처음 일곱 머리 98바이트, 시작 번호 2바이트, 수준별 시작 번호 28바이트 뒤에 확장 수준을 쓴다.
    let number = &encoded[110..];
    assert_eq!(&number[98..100], &[7, 0]);
    assert_eq!(&number[140..146], &[2, 0, b'^', 0, b'8', 0]);
    assert_eq!(&number[182..184], &[23, 0]);
    assert_eq!(read_styles(&encoded).unwrap(), styles);
}

fn 글자_레코드(attributes: u32, underline: [u8; 4], strike: [u8; 4]) -> CharShape {
    let mut data = [0; 74];
    data[46..50].copy_from_slice(&attributes.to_le_bytes());
    data[56..60].copy_from_slice(&underline);
    data[70..74].copy_from_slice(&strike);
    let mut bytes = vec![];
    레코드(&mut bytes, 21, &data);
    let styles = read_styles(&bytes).unwrap();
    assert_eq!(read_styles(&write_styles(&styles, 1, 0)).unwrap(), styles);
    styles.char_shapes[0].clone()
}

/// 속성 값은 한글이 저장한 문서에서, 뜻은 같은 문서의 HWPX와 인쇄에서 가져왔다.
#[test]
fn 취소선을_베낀_가운데_밑줄은_밑줄이_아니다() {
    const RED: [u8; 4] = [255, 0, 0, 0];
    const BLUE: [u8; 4] = [0, 0, 255, 0];
    let kinds = |shape: &CharShape| {
        (
            shape.underline.map(|line| (line.place, line.kind)),
            shape.strike.map(|line| line.kind),
        )
    };
    // 취소선 하나. 가운데 밑줄에 같은 모양과 색이 적힌다.
    assert_eq!(
        kinds(&글자_레코드(0x0004_0008, RED, RED)),
        (None, Some(LineKind::Solid))
    );
    // 긋지 않은 취소선(HWPX의 `3D`)
    assert_eq!(kinds(&글자_레코드(0x3C04_00F8, RED, RED)), (None, None));
    // 취소선 없이 가운데 밑줄만
    let center = Some((UnderlinePlace::Center, LineKind::Solid));
    assert_eq!(kinds(&글자_레코드(0x0000_0008, BLUE, RED)), (center, None));
    // 가운데 밑줄과 취소선이 따로 있다.
    assert_eq!(
        kinds(&글자_레코드(0x0804_0008, BLUE, RED)),
        (center, Some(LineKind::Dash))
    );
}

#[test]
fn 취소선은_가운데_밑줄에도_적는다() {
    let shape = CharShape {
        strike: Some(Strike {
            kind: LineKind::Double,
            color: Color {
                red: 1,
                green: 2,
                blue: 3,
            },
        }),
        ..CharShape::default()
    };
    let styles = Styles {
        char_shapes: vec![shape],
        ..Styles::default()
    };
    let bytes = write_styles(&styles, 1, 0);
    // 문서 속성 30바이트와 아이디 매핑 76바이트, 레코드 머리 4바이트 뒤가 글자 모양이다.
    let data = &bytes[110..];
    assert_eq!(data[46..50], (2u32 << 2 | 7 << 4 | 1 << 18 | 7 << 26).to_le_bytes());
    assert_eq!(data[56..60], [1, 2, 3, 0]);
}

/// 홀수면 길이가 아니라 글자 수다. 201은 `행정업무운영 편람`의 왼쪽 여백이고 HWPX에는 `100 CHAR`다.
#[test]
fn 두_배한_값의_맨_아래_비트는_글자_수_단위다() {
    let mut data = [0; 54];
    data[4..8].copy_from_slice(&201i32.to_le_bytes());
    data[8..12].copy_from_slice(&200i32.to_le_bytes());
    data[12..16].copy_from_slice(&(-1001i32).to_le_bytes());
    let mut bytes = vec![];
    레코드(&mut bytes, 25, &data);
    레코드(&mut bytes, 22, &[0, 0, 0, 0, 1, 0, 0, 0, 0x21, 3, 0, 0, 0, 0, 0, 0]);
    let styles = read_styles(&bytes).unwrap();
    let shape = &styles.para_shapes[0];
    assert_eq!(shape.margin_left, Measure::Characters(100));
    assert_eq!(shape.margin_right, Measure::Length(HwpUnit(100)));
    assert_eq!(shape.indent, Measure::Characters(-501));
    assert_eq!(styles.tab_stops[0].stops[0].position, Measure::Characters(400));
    assert_eq!(read_styles(&write_styles(&styles, 1, 0)).unwrap(), styles);
}

/// 한글은 채우지 않은 테두리에도 색과 무늬가 모두 없는 단색 칸을 남긴다. 체크 글자가 없는 글머리표에는 빈칸을 적는다.
#[test]
fn 비어_있다고_적은_칸은_없는_것이다() {
    let mut border = [0; 53];
    border[32] = 1;
    border[36..40].fill(255);
    border[44..48].fill(255);
    let mut bytes = vec![];
    레코드(&mut bytes, 20, &border);
    let mut bullet = [0; 25];
    bullet[12..14].copy_from_slice(&[0x6C, 0xF0]);
    bullet[23] = b' ';
    레코드(&mut bytes, 24, &bullet);
    let styles = read_styles(&bytes).unwrap();
    assert_eq!(styles.border_fills.get(1), Some(&BorderFill::default()));
    assert_eq!(styles.bullets.get(1).unwrap().checked_character, None);
}

/// 두 배한 값이 넘칠 때 홀수로 멈추면 글자 수 단위로 바뀐다. 실제 문서의 탭 자리에 2147353504가 있다.
#[test]
fn 터무니없이_큰_길이도_길이로_남는다() {
    let mut styles = Styles::default();
    for value in [2_147_353_504, i32::MIN] {
        styles.para_shapes = vec![ParaShape {
            margin_left: HwpUnit(value).into(),
            ..ParaShape::default()
        }];
        let read = read_styles(&write_styles(&styles, 1, 0)).unwrap();
        assert!(matches!(read.para_shapes[0].margin_left, Measure::Length(_)), "{value}");
    }
}

/// 한글이 저장한 8~10수준의 문단 모양 465개가 모두 이렇게 적혀 있다: 속성의 세 비트는 6에서 멈추고 레코드의 끝에 실제 수준이 있다.
#[test]
fn 깊은_수준은_레코드의_끝에_적는다() {
    for (level, flag) in [(2, 2), (6, 6), (7, 6), (9, 6)] {
        let styles = Styles {
            para_shapes: vec![ParaShape {
                heading: Heading::Outline { level },
                ..ParaShape::default()
            }],
            ..Styles::default()
        };
        let bytes = write_styles(&styles, 1, 0);
        let data = &bytes[110..];
        assert_eq!(data.len(), 58);
        assert_eq!((data[3] >> 1 & 7, data[54]), (flag, level));
        assert_eq!(read_styles(&bytes).unwrap(), styles);
    }
}

/// 개발용 문서에서 꺾은선 비트(10번)가 켜진 테두리 27개는 모두 역슬래시 대각선이 없다. 같은 문서의 HWPX에는 `breakCellSeparateLine="1"`이다.
#[test]
fn 대각선_없이_켜진_꺾은선_비트는_나뉜_표의_경계선이다() {
    let read = |flags: u16| {
        let mut border = [0; 40];
        border[..2].copy_from_slice(&flags.to_le_bytes());
        let mut bytes = vec![];
        레코드(&mut bytes, 20, &border);
        let styles = read_styles(&bytes).unwrap();
        assert_eq!(read_styles(&write_styles(&styles, 1, 0)).unwrap(), styles);
        styles.border_fills.get(1).unwrap().clone()
    };
    let split = read(0x0400);
    assert!(split.split_cell_line && split.back_slash == Diagonal::default());
    let crooked = read(0x0400 | 2 << 5);
    assert!(!crooked.split_cell_line && crooked.back_slash.crooked == 1);
    assert_eq!(read(0x2400).center_line, CenterLine::Horizontal);
}

/// 자르면 엉뚱한 항목을 가리킨다.
#[test]
fn 담지_못하는_번호가_다른_항목을_가리키지_않는다() {
    let styles = Styles {
        named: vec![NamedStyle {
            next: StyleId(257),
            char_shape: CharShapeId(65_537),
            ..NamedStyle::default()
        }],
        numberings: vec![Numbering {
            start: 0,
            levels: vec![NumberingLevel {
                head: ParaHead {
                    // HWPX의 `2DIGIT`
                    number_kind: 0x84,
                    ..ParaHead::default()
                },
                format: String::new(),
                start: 1,
            }],
        }]
        .into(),
        ..Styles::default()
    };
    let read = read_styles(&write_styles(&styles, 1, 0)).unwrap();
    assert_eq!(
        (read.named[0].next, read.named[0].char_shape),
        (StyleId(0), CharShapeId(0))
    );
    assert_eq!(read.numberings.get(1).unwrap().levels[0].head.number_kind, 0);
}

#[test]
fn 깨진_표_하나가_문서를_막지_않고_번호도_밀지_않는다() {
    let mut bytes = vec![];
    // 한 바이트뿐인 탭 정의, 그림 정보가 모자란 글머리표, 멀쩡한 글머리표
    레코드(&mut bytes, 22, &[1]);
    레코드(&mut bytes, 22, &[2, 0, 0, 0, 0, 0, 0, 0]);
    let mut short = vec![0; 12];
    short.extend([0x22, 0x20, 0, 0, 0, 0, 0, 0]);
    레코드(&mut bytes, 24, &short);
    레코드(&mut bytes, 24, &[]);
    let mut last = [0; 23];
    last[12] = b'-';
    레코드(&mut bytes, 24, &last);
    let styles = read_styles(&bytes).unwrap();
    assert_eq!(styles.tab_stops[0], TabStops::default());
    assert!(styles.tab_stops[1].auto_right);
    let characters: Vec<char> = styles.bullets.as_slice().iter().map(|b| b.character).collect();
    assert_eq!(characters, ['•', '\0', '-']);
}
