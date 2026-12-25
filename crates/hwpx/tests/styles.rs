//! 모양 표의 읽기와 쓰기. 기대값은 손으로 쓴 XML과, 한글이 같은 문서를 두 형식으로 저장한 짝에서 확인한 뜻이다.

#![allow(clippy::unwrap_used)]

use doocom_geom::{color::Color, unit::HwpUnit};
use doocom_hwpx::{ReadError, read_styles, write_styles};
use doocom_model::style::*;

const RED: Color = Color {
    red: 255,
    green: 0,
    blue: 0,
};
const GREY: Color = Color {
    red: 0x99,
    green: 0x99,
    blue: 0x99,
};

fn head(tables: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?><hh:head xmlns:hh="http://www.hancom.co.kr/hwpml/2011/head" xmlns:hc="http://www.hancom.co.kr/hwpml/2011/core" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph" version="1.5" secCnt="1"><hh:refList>{tables}</hh:refList></hh:head>"#
    )
}

/// 손으로 쓴 표를 읽는다. 새로 쓴 것을 다시 읽어도 같은지 함께 본다.
fn styles(tables: &str) -> Styles {
    let styles = read_styles(&head(tables)).unwrap();
    assert_rewritten(&styles);
    styles
}

fn assert_rewritten(styles: &Styles) {
    let written = write_styles(styles);
    assert_eq!(&read_styles(&written).unwrap(), styles, "{written}");
}

fn char_shape(attributes: &str, children: &str) -> CharShape {
    let table = format!(
        r#"<hh:charProperties itemCnt="1"><hh:charPr id="0" {attributes}>{children}</hh:charPr></hh:charProperties>"#
    );
    styles(&table).char_shapes.remove(0)
}

fn para_shape(attributes: &str, children: &str) -> ParaShape {
    let table = format!(
        r#"<hh:paraProperties itemCnt="1"><hh:paraPr id="0" {attributes}>{children}</hh:paraPr></hh:paraProperties>"#
    );
    styles(&table).para_shapes.remove(0)
}

fn border_fill(attributes: &str, children: &str) -> BorderFill {
    let table = format!(
        r#"<hh:borderFills itemCnt="1"><hh:borderFill id="1" {attributes}>{children}</hh:borderFill></hh:borderFills>"#
    );
    styles(&table).border_fills.get(1).unwrap().clone()
}

fn fill(brushes: &str) -> Fill {
    border_fill("", &format!("<hc:fillBrush>{brushes}</hc:fillBrush>")).fill
}

fn border(kind: LineKind, width: u8, color: Color) -> Option<Border> {
    Some(Border { kind, width, color })
}

#[test]
fn 글꼴의_종류와_대신_쓸_글꼴을_읽는다() {
    let styles = styles(
        r#"<hh:fontfaces itemCnt="2"><hh:fontface lang="HANGUL" fontCnt="3"><hh:font id="0" face="함초롬바탕" type="TTF" isEmbedded="0"/><hh:font id="1" face="&quot;신&lt;명조" type="HFT" isEmbedded="0"><hh:substFont face="HCR Batang" type="TTF" isEmbedded="0" binaryItemIDRef=""/><hh:typeInfo familyType="FCAT_GOTHIC" weight="6"/></hh:font><hh:font id="2" face="대표" type="REP" isEmbedded="0"/></hh:fontface><hh:fontface lang="USER" fontCnt="1"><hh:font id="0" face="사용자" type="HFT" isEmbedded="0"/></hh:fontface></hh:fontfaces>"#,
    );
    let font = |name: &str, kind| FontFace {
        name: name.into(),
        kind,
        substitute: None,
    };
    assert_eq!(
        styles.fonts[Script::Hangul],
        [
            font("함초롬바탕", FontKind::TrueType),
            FontFace {
                substitute: Some(("HCR Batang".into(), FontKind::TrueType)),
                ..font("\"신<명조", FontKind::Hancom)
            },
            font("대표", FontKind::Unknown),
        ]
    );
    assert_eq!(styles.fonts[Script::User], [font("사용자", FontKind::Hancom)]);
    assert!(styles.fonts[Script::Latin].is_empty());
}

#[test]
fn 글자_모양의_모든_칸을_읽는다() {
    let shape = char_shape(
        r##"height="1600" textColor="#FF0000" shadeColor="#999999" useFontSpace="1" useKerning="1" symMark="DOT_ABOVE" borderFillIDRef="2""##,
        r##"<hh:fontRef hangul="1" latin="2" hanja="3" japanese="4" other="5" symbol="6" user="7"/><hh:ratio hangul="50" latin="90" hanja="100" japanese="110" other="120" symbol="130" user="200"/><hh:spacing hangul="-50" latin="-5" hanja="0" japanese="1" other="2" symbol="3" user="50"/><hh:relSz hangul="10" latin="70" hanja="100" japanese="103" other="150" symbol="200" user="250"/><hh:offset hangul="-100" latin="-10" hanja="0" japanese="1" other="2" symbol="3" user="100"/><hh:italic/><hh:bold/><hh:underline type="TOP" shape="DOUBLE_SLIM" color="#FF0000"/><hh:strikeout shape="SOLID" color="#999999"/><hh:outline type="DASH_DOT"/><hh:shadow type="CONTINUOUS" color="#999999" offsetX="10" offsetY="-5"/><hh:emboss/><hh:supscript/>"##,
    );
    assert_eq!(
        shape,
        CharShape {
            font: PerScript([1, 2, 3, 4, 5, 6, 7]),
            size: HwpUnit(1600),
            ratio: PerScript([50, 90, 100, 110, 120, 130, 200]),
            spacing: PerScript([-50, -5, 0, 1, 2, 3, 50]),
            relative_size: PerScript([10, 70, 100, 103, 150, 200, 250]),
            offset: PerScript([-100, -10, 0, 1, 2, 3, 100]),
            bold: true,
            italic: true,
            color: RED,
            shade: Some(GREY),
            underline: Some(Underline {
                place: UnderlinePlace::Above,
                kind: LineKind::Double,
                color: RED
            }),
            strike: Some(Strike {
                kind: LineKind::Solid,
                color: GREY
            }),
            outline: Some(Outline::DashDot),
            shadow: Some(Shadow {
                continuous: true,
                x: 10,
                y: -5,
                color: GREY
            }),
            relief: Some(Relief::Raised),
            script_position: Some(ScriptPosition::Superscript),
            emphasis: 1,
            font_space: true,
            kerning: true,
            border_fill: Some(BorderFillId(2)),
        }
    );
}

/// 한글 2020은 크기를 2000000000으로 적은 글자를 10pt로 놓고 찍는다(`issue10093/charpr_height_out_of_range`의 저장된 줄 226문단과 PDF). 명세의 범위는 4096pt까지다.
#[test]
fn 범위를_벗어난_글자_크기는_10pt로_본다() {
    for (written, size) in [
        ("2000000000", 1000),
        ("409601", 1000),
        ("-1", 1000),
        ("409600", 409_600),
        ("100", 100),
    ] {
        assert_eq!(
            char_shape(&format!(r#"height="{written}""#), "").size,
            HwpUnit(size),
            "{written}"
        );
    }
}

#[test]
fn 글자_모양의_다른_갈래() {
    let shape = char_shape(
        "",
        r##"<hh:underline type="BOTTOM" shape="SLIM_THICK" color="#000000"/><hh:shadow type="DROP" color="#000000" offsetX="0" offsetY="0"/><hh:engrave/><hh:subscript/>"##,
    );
    let underline = shape.underline.unwrap();
    assert_eq!(
        (underline.place, underline.kind),
        (UnderlinePlace::Below, LineKind::ThinThick)
    );
    assert!(!shape.shadow.unwrap().continuous);
    assert_eq!(shape.relief, Some(Relief::Sunken));
    assert_eq!(shape.script_position, Some(ScriptPosition::Subscript));
}

/// 한글은 긋지 않은 취소선을 `NONE`으로도 `3D`로도 적는다.
#[test]
fn 꺼진_꾸밈은_없는_것으로_읽는다() {
    let off = |strike: &str| {
        char_shape(
            r##"height="1000" textColor="#000000" shadeColor="none" useFontSpace="0" useKerning="0" symMark="NONE" borderFillIDRef="0""##,
            &format!(
                r##"<hh:underline type="NONE" shape="SOLID" color="#000000"/><hh:strikeout shape="{strike}" color="#000000"/><hh:outline type="NONE"/><hh:shadow type="NONE" color="#B2B2B2" offsetX="10" offsetY="10"/>"##
            ),
        )
    };
    assert_eq!(off("NONE"), CharShape::default());
    assert_eq!(off("3D"), CharShape::default());
}

/// 앞의 두 자리가 있는 색은 한글이 `none` 대신 적는 "색 없음"이다.
#[test]
fn 여덟_자리_색은_색이_없는_것이다() {
    assert_eq!(char_shape(r##"shadeColor="#FFFFFFFF""##, "").shade, None);
    assert_eq!(char_shape(r##"shadeColor="#00FF0000""##, "").shade, Some(RED));
}

const REAL: &str = r#"hp:required-namespace="http://www.hancom.co.kr/hwpml/2016/HwpUnitChar""#;

#[test]
fn 문단_모양의_모든_칸을_읽는다() {
    let shape = para_shape(
        r#"tabPrIDRef="3" condense="25" fontLineHeight="1" snapToGrid="1""#,
        &format!(
            r#"<hh:align horizontal="DISTRIBUTE_SPACE" vertical="CENTER"/><hh:heading type="NUMBER" idRef="2" level="4"/><hh:breakSetting breakLatinWord="HYPHENATION" breakNonLatinWord="KEEP_WORD" widowOrphan="1" keepWithNext="1" keepLines="1" pageBreakBefore="1" lineWrap="SQUEEZE"/><hh:autoSpacing eAsianEng="1" eAsianNum="1"/><hp:switch><hp:case {REAL}><hh:margin><hc:intent value="-1000" unit="HWPUNIT"/><hc:left value="1500" unit="HWPUNIT"/><hc:right value="200" unit="HWPUNIT"/><hc:prev value="300" unit="HWPUNIT"/><hc:next value="400" unit="HWPUNIT"/></hh:margin><hh:lineSpacing type="AT_LEAST" value="1800" unit="HWPUNIT"/></hp:case><hp:default><hh:margin/></hp:default></hp:switch><hh:border borderFillIDRef="7" offsetLeft="100" offsetRight="200" offsetTop="300" offsetBottom="400" connect="1" ignoreMargin="1"/>"#
        ),
    );
    assert_eq!(
        shape,
        ParaShape {
            alignment: Alignment::DistributeWords,
            indent: HwpUnit(-1000).into(),
            margin_left: HwpUnit(1500).into(),
            margin_right: HwpUnit(200).into(),
            space_before: HwpUnit(300).into(),
            space_after: HwpUnit(400).into(),
            line_spacing: LineSpacing::AtLeast(HwpUnit(1800)),
            hangul_break: BreakUnit::Character,
            latin_break: LatinBreak::Hyphen,
            condense: 25,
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
                numbering: NumberingId(2),
                level: 4
            },
            tab_stops: TabStopsId(3),
            border: ParaBorder {
                fill: Some(BorderFillId(7)),
                left: HwpUnit(100),
                right: HwpUnit(200),
                top: HwpUnit(300),
                bottom: HwpUnit(400),
                connect: true,
                ignore_margin: true,
            },
        }
    );
}

const DOUBLED: &str = r#"<hh:margin><hc:intent value="-2000" unit="HWPUNIT"/><hc:left value="3000" unit="HWPUNIT"/></hh:margin><hh:lineSpacing type="FIXED" value="3600" unit="HWPUNIT"/>"#;

#[test]
fn 실제_길이의_갈래가_없으면_길이를_반으로_읽는다() {
    let unknown = format!(
        r#"<hp:switch><hp:case hp:required-namespace="urn:unknown"><hh:margin><hc:left value="77"/></hh:margin></hp:case><hp:default>{DOUBLED}</hp:default></hp:switch>"#
    );
    for shape in [para_shape("", DOUBLED), para_shape("", &unknown)] {
        assert_eq!(
            (shape.indent, shape.margin_left),
            (HwpUnit(-1000).into(), HwpUnit(1500).into())
        );
        assert_eq!(shape.line_spacing, LineSpacing::Fixed(HwpUnit(1800)));
    }
}

/// 8수준부터는 옛 프로그램이 모르므로 한글이 갈래를 나눠 적는다. `level`은 0부터 센다.
#[test]
fn 깊은_개요_수준은_갈래에서_읽는다() {
    let shape = para_shape(
        "",
        r#"<hp:switch><hp:case hp:required-namespace="http://www.hancom.co.kr/hwpml/2016/paragraph"><hh:heading type="OUTLINE" idRef="0" level="8"/></hp:case><hp:default><hh:heading type="NONE" idRef="0" level="0"/></hp:default></hp:switch>"#,
    );
    assert_eq!(shape.heading, Heading::Outline { level: 8 });
}

#[test]
fn 문단_모양의_이름들() {
    let aligned = |horizontal: &str, vertical: &str| {
        let shape = para_shape(
            "",
            &format!(r#"<hh:align horizontal="{horizontal}" vertical="{vertical}"/>"#),
        );
        (shape.alignment, shape.vertical_alignment)
    };
    assert_eq!(
        aligned("JUSTIFY", "BASELINE"),
        (Alignment::Justify, VerticalAlignment::Baseline)
    );
    assert_eq!(aligned("LEFT", "TOP"), (Alignment::Left, VerticalAlignment::Top));
    assert_eq!(
        aligned("RIGHT", "BOTTOM"),
        (Alignment::Right, VerticalAlignment::Bottom)
    );
    assert_eq!(aligned("CENTER", "CENTER").0, Alignment::Center);
    assert_eq!(aligned("DISTRIBUTE", "CENTER").0, Alignment::Distribute);

    let broken = para_shape(
        "",
        r#"<hh:breakSetting breakLatinWord="BREAK_WORD" breakNonLatinWord="BREAK_WORD" lineWrap="BREAK"/>"#,
    );
    assert_eq!(broken.latin_break, LatinBreak::Character);
    assert_eq!(broken.hangul_break, BreakUnit::Word);
    assert_eq!(broken.wrap, Wrap::Break);
    let kept = para_shape("", r#"<hh:breakSetting lineWrap="KEEP"/>"#);
    assert_eq!(kept.wrap, Wrap::Overflow);

    let bullet = para_shape("", r#"<hh:heading type="BULLET" idRef="1" level="2"/>"#);
    assert_eq!(
        bullet.heading,
        Heading::Bullet {
            bullet: BulletId(1),
            level: 2
        }
    );
    let between = para_shape("", r#"<hh:lineSpacing type="BETWEEN_LINES" value="600"/>"#);
    assert_eq!(between.line_spacing, LineSpacing::BetweenLines(HwpUnit(300)));
    let percent = para_shape("", r#"<hh:lineSpacing type="PERCENT" value="130"/>"#);
    assert_eq!(percent.line_spacing, LineSpacing::Percent(130));
}

#[test]
fn 테두리의_모든_칸을_읽는다() {
    let fill = border_fill(
        r#"threeD="1" shadow="1" centerLine="NONE" breakCellSeparateLine="1""#,
        r##"<hh:slash type="CENTER_BELOW" Crooked="2" isCounter="1"/><hh:backSlash type="ALL" Crooked="1" isCounter="0"/><hh:leftBorder type="SOLID" width="0.1 mm" color="#000000"/><hh:rightBorder type="THICK_SLIM" width="0.12 mm" color="#FF0000"/><hh:topBorder type="CIRCLE" width="1.5 mm" color="#999999"/><hh:bottomBorder type="NONE" width="0.1 mm" color="#000000"/><hh:diagonal type="DASH" width="5.0 mm" color="#FF0000"/>"##,
    );
    assert_eq!(
        fill,
        BorderFill {
            left: border(LineKind::Solid, 0, Color::BLACK),
            right: border(LineKind::ThickThin, 1, RED),
            top: border(LineKind::Circle, 11, GREY),
            bottom: None,
            diagonal: border(LineKind::Dash, 15, RED),
            slash: Diagonal {
                shape: 0b011,
                crooked: 2,
                reversed: true
            },
            back_slash: Diagonal {
                shape: 0b111,
                crooked: 1,
                reversed: false
            },
            center_line: CenterLine::None,
            split_cell_line: true,
            three_d: true,
            shadow: true,
            fill: Fill::default(),
        }
    );
}

#[test]
fn 선의_종류와_굵기의_이름들() {
    let kinds = [
        ("SOLID", LineKind::Solid),
        ("DOT", LineKind::Dot),
        ("DASH", LineKind::Dash),
        ("DASH_DOT", LineKind::DashDot),
        ("DASH_DOT_DOT", LineKind::DashDotDot),
        ("LONG_DASH", LineKind::LongDash),
        ("CIRCLE", LineKind::Circle),
        ("DOUBLE_SLIM", LineKind::Double),
        ("SLIM_THICK", LineKind::ThinThick),
        ("THICK_SLIM", LineKind::ThickThin),
        ("SLIM_THICK_SLIM", LineKind::ThinThickThin),
        ("WAVE", LineKind::Wave),
        ("DOUBLEWAVE", LineKind::DoubleWave),
        ("THICK3D", LineKind::Thick3d),
        ("THICKREV3D", LineKind::Thick3dReversed),
        ("3D", LineKind::Thin3d),
        ("REV3D", LineKind::Thin3dReversed),
    ];
    for (name, kind) in kinds {
        let line = format!(r##"<hh:leftBorder type="{name}" width="0.4 mm" color="#000000"/>"##);
        assert_eq!(border_fill("", &line).left, border(kind, 6, Color::BLACK), "{name}");
    }
    // 소수점 아래를 다르게 적는 프로그램도 있다.
    let padded = r##"<hh:leftBorder type="SOLID" width="0.10 mm" color="#000000"/>"##;
    assert_eq!(border_fill("", padded).left, border(LineKind::Solid, 0, Color::BLACK));
}

#[test]
fn 단색과_무늬_채우기를_읽는다() {
    let solid = fill(r##"<hc:winBrush faceColor="#FF0000" hatchColor="#999999" alpha="51"/>"##);
    assert_eq!(
        solid,
        Fill {
            solid: Some(SolidFill {
                color: Some(RED),
                hatch: None,
                alpha: 51,
            }),
            ..Fill::default()
        }
    );
    let empty = r##"<hc:winBrush faceColor="none" hatchColor="#FF000000" alpha="0"/>"##;
    assert_eq!(fill(empty), Fill::default());
    // 번호는 한글이 HWP에 저장하는 값(0부터)에 1을 더한 명세의 번호다.
    for (name, pattern) in [
        ("HORIZONTAL", 1),
        ("VERTICAL", 2),
        ("SLASH", 3),
        ("BACK_SLASH", 4),
        ("CROSS", 5),
        ("CROSS_DIAGONAL", 6),
    ] {
        let brush = format!(r##"<hc:winBrush faceColor="none" hatchColor="#999999" hatchStyle="{name}" alpha="0"/>"##);
        let expected = SolidFill {
            color: None,
            hatch: Some(Hatch { pattern, color: GREY }),
            alpha: 0,
        };
        assert_eq!(fill(&brush).solid, Some(expected), "{name}");
    }
}

#[test]
fn 그러데이션을_읽는다() {
    let gradation = fill(
        r##"<hc:gradation type="CONICAL" angle="90" centerX="10" centerY="20" step="255" colorNum="2" stepCenter="44" alpha="7"><hc:color value="#FF0000"/><hc:color value="#999999"/></hc:gradation>"##,
    );
    assert_eq!(
        gradation,
        Fill {
            gradient: Some(Gradient {
                kind: GradientKind::Conical,
                angle: 90,
                center_x: 10,
                center_y: 20,
                steps: 255,
                step_center: 44,
                stops: vec![(RED, None), (GREY, None)],
                alpha: 7,
            }),
            ..Fill::default()
        }
    );
    for (name, kind) in [
        ("LINEAR", GradientKind::Linear),
        ("RADIAL", GradientKind::Radial),
        ("SQUARE", GradientKind::Square),
    ] {
        let brush = format!(r#"<hc:gradation type="{name}"/>"#);
        assert_eq!(fill(&brush).gradient.unwrap().kind, kind);
    }
}

#[test]
fn 단색_위에_겹친_그림을_읽는다() {
    let both = fill(
        r##"<hc:winBrush faceColor="#FF0000" hatchColor="#000000" alpha="0"/><hc:imgBrush mode="ZOOM"><hc:img binaryItemIDRef="image3" bright="50" contrast="-15" effect="GRAY_SCALE" alpha="9"/></hc:imgBrush>"##,
    );
    assert_eq!(both.solid.unwrap().color, Some(RED));
    assert_eq!(
        both.image,
        Some(ImageFill {
            image: Image {
                resource: ResourceId(3),
                brightness: 50,
                contrast: -15,
                effect: ImageEffect::Grayscale
            },
            alpha: 9,
            mode: 15,
        })
    );
    // 투명도는 채우기마다 따로다. 다른 프로그램은 1까지의 소수로도 적는다.
    assert_eq!(both.solid.unwrap().alpha, 0);
    let written = fill(r##"<hc:winBrush faceColor="#FF0000" hatchColor="#000000" alpha="0.64"/>"##);
    assert_eq!(written.solid.unwrap().alpha, 163);
    // `TOTAL`은 같은 문서의 HWP에 5로 적힌다. `FIT`은 옛 한글이 쓰는 같은 뜻의 이름이다.
    for (name, mode) in [
        ("TILE", 0),
        ("TILE_VERT_RIGHT", 4),
        ("TOTAL", 5),
        ("FIT", 5),
        ("CENTER", 6),
    ] {
        let brush = format!(r#"<hc:imgBrush mode="{name}"><hc:img binaryItemIDRef="image1"/></hc:imgBrush>"#);
        assert_eq!(fill(&brush).image.unwrap().mode, mode, "{name}");
    }
    for missing in ["", r#"<hc:img binaryItemIDRef="" bright="0"/>"#] {
        assert_eq!(
            fill(&format!(r#"<hc:imgBrush mode="TOTAL">{missing}</hc:imgBrush>"#)),
            Fill::default()
        );
    }
}

#[test]
fn 탭을_읽는다() {
    let item = |attributes: &str| format!("<hh:tabItem {attributes}/>");
    let real = item(r#"pos="4000" type="RIGHT" leader="DASH" unit="HWPUNIT""#);
    let doubled = item(r#"pos="8000" type="RIGHT" leader="DASH""#);
    let switched = format!("<hp:switch><hp:case {REAL}>{real}</hp:case><hp:default>{doubled}</hp:default></hp:switch>");
    let old_only = format!(
        r#"<hp:switch><hp:case hp:required-namespace="urn:unknown"/><hp:default>{}</hp:default></hp:switch>"#,
        item(r#"pos="12000" type="CENTER" leader="NONE""#)
    );
    let plain = item(r#"pos="20000" type="DECIMAL" leader="SOLID""#);
    let table = format!(
        r#"<hh:tabProperties itemCnt="2"><hh:tabPr id="0" autoTabLeft="1" autoTabRight="0"/><hh:tabPr id="1" autoTabLeft="0" autoTabRight="1">{switched}{old_only}{plain}</hh:tabPr></hh:tabProperties>"#
    );
    let stop = |position, alignment, leader| TabStop {
        position: HwpUnit(position).into(),
        alignment,
        leader,
    };
    assert_eq!(
        styles(&table).tab_stops,
        [
            TabStops {
                stops: vec![],
                auto_left: true,
                auto_right: false
            },
            TabStops {
                stops: vec![
                    stop(4000, TabAlignment::Right, Some(LineKind::Dash)),
                    stop(6000, TabAlignment::Center, None),
                    stop(10000, TabAlignment::Decimal, Some(LineKind::Solid)),
                ],
                auto_left: false,
                auto_right: true
            },
        ]
    );
}

/// 문단은 번호를 1부터 가리킨다.
#[test]
fn 번호를_읽는다() {
    let styles = styles(
        r#"<hh:numberings itemCnt="1"><hh:numbering id="1" start="3"><hh:paraHead start="2" level="1" align="CENTER" useInstWidth="1" autoIndent="1" widthAdjust="800" textOffsetType="HWPUNIT" textOffset="700" numFormat="HANGUL_SYLLABLE" charPrIDRef="4" checkable="1">&lt;^1&gt; </hh:paraHead><hh:paraHead start="1" level="2" align="RIGHT" useInstWidth="0" autoIndent="0" widthAdjust="-300" textOffsetType="PERCENT" textOffset="35" numFormat="DIGIT" charPrIDRef="4294967295" checkable="0"/></hh:numbering></hh:numberings>"#,
    );
    assert_eq!(
        styles.numberings.as_slice(),
        [Numbering {
            start: 3,
            levels: vec![
                NumberingLevel {
                    head: ParaHead {
                        alignment: HeadAlignment::Center,
                        number_kind: 8,
                        own_width: true,
                        auto_indent: true,
                        width_adjust: HwpUnit(800),
                        text_offset: TextOffset::Length(HwpUnit(700)),
                        char_shape: Some(CharShapeId(4)),
                    },
                    format: "<^1> ".into(),
                    start: 2,
                },
                NumberingLevel {
                    head: ParaHead {
                        alignment: HeadAlignment::Right,
                        width_adjust: HwpUnit(-300),
                        text_offset: TextOffset::Percent(35),
                        ..ParaHead::default()
                    },
                    format: String::new(),
                    start: 1,
                },
            ],
        }]
    );
}

#[test]
fn 번호의_꼴은_명세의_번호로_읽는다() {
    for (name, kind) in [
        ("CIRCLED_DIGIT", 1),
        ("ROMAN_CAPITAL", 2),
        ("LATIN_SMALL", 5),
        ("HANGUL_JAMO", 10),
        ("CIRCLED_IDEOGRAPH", 14),
        ("USER_CHAR", 0x81),
    ] {
        let table = format!(
            r#"<hh:numberings itemCnt="1"><hh:numbering id="1" start="0"><hh:paraHead level="1" numFormat="{name}"/></hh:numbering></hh:numberings>"#
        );
        assert_eq!(
            styles(&table).numberings.get(1).unwrap().levels[0].head.number_kind,
            kind,
            "{name}"
        );
    }
}

#[test]
fn 글머리표를_읽는다() {
    let head = r#"<hh:paraHead level="0" align="LEFT" useInstWidth="0" autoIndent="1" widthAdjust="0" textOffsetType="PERCENT" textOffset="50" numFormat="DIGIT" charPrIDRef="4294967295" checkable="1"/>"#;
    let styles = styles(&format!(
        r#"<hh:bullets itemCnt="2"><hh:bullet id="1" char="●" useImage="1"><hc:img binaryItemIDRef="image12" bright="1" contrast="2" effect="BLACK_WHITE" alpha="0"/>{head}</hh:bullet><hh:bullet id="2" char="&#xF06C;" checkedChar="☑" useImage="0">{head}</hh:bullet></hh:bullets>"#
    ));
    assert_eq!(styles.bullets.get(0), None);
    let head = ParaHead {
        auto_indent: true,
        ..ParaHead::default()
    };
    assert_eq!(
        styles.bullets.as_slice(),
        [
            Bullet {
                head,
                character: '●',
                image: Some(Image {
                    resource: ResourceId(12),
                    brightness: 1,
                    contrast: 2,
                    effect: ImageEffect::BlackWhite,
                }),
                checked_character: None,
            },
            Bullet {
                head,
                character: '\u{f06c}',
                image: None,
                checked_character: Some('☑'),
            },
        ]
    );
}

#[test]
fn 이름_있는_스타일을_읽는다() {
    let styles = styles(
        r#"<hh:styles itemCnt="2"><hh:style id="0" type="PARA" name="바탕글 &amp; &quot;본문&quot;" engName="Normal" paraPrIDRef="3" charPrIDRef="5" nextStyleIDRef="1" langID="1042" lockForm="0"/><hh:style id="1" type="CHAR" name="쪽 번호" engName="Page Number" paraPrIDRef="0" charPrIDRef="1" nextStyleIDRef="0" langID="1033" lockForm="1"/></hh:styles>"#,
    );
    assert_eq!(
        styles.named,
        [
            NamedStyle {
                name: "바탕글 & \"본문\"".into(),
                english_name: "Normal".into(),
                kind: StyleKind::Paragraph,
                para_shape: ParaShapeId(3),
                char_shape: CharShapeId(5),
                next: StyleId(1),
                language: 1042,
                locked: false,
            },
            NamedStyle {
                name: "쪽 번호".into(),
                english_name: "Page Number".into(),
                kind: StyleKind::Character,
                para_shape: ParaShapeId(0),
                char_shape: CharShapeId(1),
                next: StyleId(0),
                language: 1033,
                locked: true,
            },
        ]
    );
}

#[test]
fn 표의_차례가_아니라_번호로_놓는다() {
    let styles = styles(
        r#"<hh:charProperties itemCnt="2"><hh:charPr id="2" height="2000"/><hh:charPr id="0" height="500"/></hh:charProperties>"#,
    );
    let sizes: Vec<i32> = styles.char_shapes.iter().map(|shape| shape.size.0).collect();
    assert_eq!(sizes, [500, 1000, 2000]);
}

/// 옛 프로그램은 실제 길이의 갈래를 모르고 두 배로 적힌 갈래를 읽는다.
#[test]
fn 새로_쓴_길이는_옛_프로그램에게도_같다() {
    let mut styles = Styles::default();
    styles.para_shapes.push(ParaShape {
        indent: HwpUnit(-1001).into(),
        margin_left: HwpUnit(1501).into(),
        line_spacing: LineSpacing::Fixed(HwpUnit(1801)),
        heading: Heading::Outline { level: 6 },
        ..ParaShape::default()
    });
    styles.tab_stops.push(TabStops {
        stops: vec![TabStop {
            position: HwpUnit(4001).into(),
            alignment: TabAlignment::Left,
            leader: None,
        }],
        ..TabStops::default()
    });
    assert_rewritten(&styles);
    let old = write_styles(&styles).replace("2016/HwpUnitChar\"><", "unknown\"><");
    assert!(old.contains("/unknown\"><"));
    assert_eq!(read_styles(&old).unwrap(), styles);
}

/// XML은 속성 값의 줄바꿈을 빈칸으로 바꾸고 제어 글자는 아예 담지 못한다.
#[test]
fn 이름의_특별한_글자가_파일을_깨뜨리지_않는다() {
    let mut styles = Styles::default();
    styles.fonts.0[0].push(FontFace {
        name: "가\n나\t<\"&'>".into(),
        ..FontFace::default()
    });
    assert_rewritten(&styles);
    assert!(write_styles(&styles).contains("가&#10;나&#9;"));
    styles.fonts.0[0][0].name = "가\u{1}나\u{ffff}".into();
    let read = read_styles(&write_styles(&styles)).unwrap();
    assert_eq!(read.fonts.0[0][0].name, "가나");
}

#[test]
fn 빈_표도_쓰고_읽는다() {
    assert_rewritten(&Styles::default());
}

#[test]
fn 깨진_번호와_값이_메모리를_다_쓰거나_멈추지_않는다() {
    let huge = head(r#"<hh:bullets><hh:bullet id="4000000000" char="-"/></hh:bullets>"#);
    assert!(matches!(read_styles(&huge), Err(ReadError::Damaged(_))));
    let odd = styles(
        r#"<hh:numberings><hh:numbering id="1" start="-1"><hh:paraHead level="4000000000">^1</hh:paraHead><hh:paraHead level="0"/></hh:numbering></hh:numberings><hh:borderFills><hh:borderFill id="1"><hh:leftBorder type="SOLID" width="?" color="빨강"/></hh:borderFill></hh:borderFills>"#,
    );
    assert!(odd.numberings.get(1).unwrap().levels.len() <= 10);
    assert_eq!(
        odd.border_fills.get(1).unwrap().left,
        border(LineKind::Solid, 0, Color::BLACK)
    );
    let extreme = para_shape("", r#"<hh:margin><hc:left value="-2147483648"/></hh:margin>"#);
    assert_eq!(extreme.margin_left, HwpUnit(-1_073_741_824).into());
}

/// 두 갈래의 값은 한글이 저장한 문서(`행정업무운영 편람`의 왼쪽 여백 100과 201)에서 가져왔다.
#[test]
fn 글자_수로_정한_길이는_길이와_다르다() {
    let left = |value: i32, unit: &str| format!(r#"<hh:margin><hc:left value="{value}" unit="{unit}"/></hh:margin>"#);
    let both = format!(
        "<hp:switch><hp:case {REAL}>{}</hp:case><hp:default>{}</hp:default></hp:switch>",
        left(100, "CHAR"),
        left(201, "HWPUNIT")
    );
    for (xml, expected) in [
        (both, Measure::Characters(100)),
        // 갈래가 없는 옛 문서에는 두 배로 적힌 값만 있다.
        (left(201, "HWPUNIT"), Measure::Characters(100)),
        (left(200, "HWPUNIT"), Measure::Length(HwpUnit(100))),
        (left(-1001, "HWPUNIT"), Measure::Characters(-501)),
    ] {
        assert_eq!(para_shape("", &xml).margin_left, expected, "{xml}");
    }
}

#[test]
fn 가운데_밑줄은_취소선과_따로_읽는다() {
    let shape = char_shape(
        "",
        r##"<hh:underline type="CENTER" shape="SOLID" color="#FF0000"/><hh:strikeout shape="DOT" color="#999999"/>"##,
    );
    let underline = shape.underline.unwrap();
    assert_eq!((underline.place, underline.color), (UnderlinePlace::Center, RED));
    assert_eq!(shape.strike.unwrap().kind, LineKind::Dot);
}

/// 한글은 세로 중심선을 `Crooked="1"`과 함께 적는다. 꺾은선이 아니다.
#[test]
fn 중심선이_있으면_꺾은선으로_읽지_않는다() {
    let lines =
        r#"<hh:slash type="NONE" Crooked="1" isCounter="0"/><hh:backSlash type="NONE" Crooked="0" isCounter="0"/>"#;
    let read = border_fill(r#"centerLine="VERTICAL""#, lines);
    assert_eq!(
        (read.center_line, read.slash),
        (CenterLine::Vertical, Diagonal::default())
    );
    let styles = Styles {
        border_fills: vec![read].into(),
        ..Styles::default()
    };
    assert!(write_styles(&styles).contains(r#"<hh:slash type="NONE" Crooked="1""#));
}

/// 한글이 저장한 833개 문서에서 `checkable`이 1인 번호는 모두 꼴 번호가 홀수다.
#[test]
fn 체크할_수_있는지는_꼴_번호에서_나온다() {
    let level = |number_kind| NumberingLevel {
        head: ParaHead {
            number_kind,
            ..ParaHead::default()
        },
        format: String::new(),
        start: 1,
    };
    let styles = Styles {
        numberings: vec![Numbering {
            start: 0,
            levels: vec![level(8), level(9)],
        }]
        .into(),
        ..Styles::default()
    };
    let text = write_styles(&styles);
    assert!(text.contains(r#"numFormat="HANGUL_SYLLABLE" charPrIDRef="4294967295" checkable="0""#));
    assert!(text.contains(r#"numFormat="CIRCLED_HANGUL_SYLLABLE" charPrIDRef="4294967295" checkable="1""#));
}

/// 두 배한 값이 넘칠 때 홀수로 멈추면 옛 갈래에서 글자 수 단위로 바뀐다.
#[test]
fn 터무니없이_큰_길이는_옛_갈래에서도_길이다() {
    let styles = Styles {
        tab_stops: vec![TabStops {
            stops: vec![TabStop {
                position: HwpUnit(2_147_353_504).into(),
                alignment: TabAlignment::Left,
                leader: None,
            }],
            ..TabStops::default()
        }],
        ..Styles::default()
    };
    let old = write_styles(&styles).replace("2016/HwpUnitChar\"><", "unknown\"><");
    let read = read_styles(&old).unwrap();
    assert!(matches!(read.tab_stops[0].stops[0].position, Measure::Length(_)));
}

/// 굵은 외곽선은 보통 실선과 다른 값이고, 3D 계열의 취소선은 모두 긋지 않은 것이다.
#[test]
fn 굵은_외곽선과_긋지_않은_취소선() {
    let thick = char_shape("", r#"<hh:outline type="THICK"/>"#);
    assert_eq!(thick.outline, Some(Outline::Thick));
    for shape in ["3D", "REV3D", "THICK3D", "THICKREV3D"] {
        let strike = format!(r##"<hh:strikeout shape="{shape}" color="#FF0000"/>"##);
        assert_eq!(char_shape("", &strike).strike, None, "{shape}");
    }
}

/// 2KB가 안 되는 파일이 1GB를 쓰게 할 수 있었다. 한글은 이 번호를 HWP에 2바이트로 적는다.
#[test]
fn 번호_하나가_표를_크게_부풀리지_못한다() {
    let table = |id: u32| {
        head(&format!(
            r#"<hh:borderFills><hh:borderFill id="{id}"/></hh:borderFills>"#
        ))
    };
    assert!(read_styles(&table(65_535)).is_ok());
    assert!(matches!(read_styles(&table(65_536)), Err(ReadError::Damaged(_))));
}
