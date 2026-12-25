//! 새 문서. 용지와 스타일은 한글이 새 문서에 두는 것이다.
//!
//! 값의 근거: 한글이 저장한 개발용 hwpx 477개에서 스타일의 이름마다 가장 흔한 모양을 셌다. 이 22개가 이 차례로 있는 문서가 152개로 가장 많고, "바탕글"과 개요의 모양은 250개가 넘는 문서에서 같다.

use crate::cmd::list::default_numbering;
use doocom_geom::{color::Color, unit::HwpUnit};
use doocom_model::{
    columns::Columns,
    document::{Document, PageSetup, Section},
    paragraph::{Control, ControlKind, Inline, Paragraph, Setting},
    section_setup::SectionSetup,
    style::{
        Alignment, BorderFill, BreakUnit, CharShape, FontFace, FontKind, Heading, LineSpacing, NamedStyle, ParaShape,
        PerScript, Script, StyleId, Styles, TabStops, TabStopsId,
    },
};
use std::sync::Arc;

/// 스타일 하나의 바탕글과 다른 점
struct Base {
    name: &'static str,
    english: &'static str,
    /// 함초롬돋움을 쓴다. 아니면 함초롬바탕이다.
    sans: bool,
    size: i32,
    para: ParaShape,
}

/// 저절로 생기는 탭이 없는 것, 내어쓰기한 자리의 것, 오른쪽 끝의 것
const TABS: [(bool, bool); 3] = [(false, false), (true, false), (false, true)];

const fn tabs(at: u32) -> TabStopsId {
    TabStopsId(at)
}

pub fn document() -> Document {
    let mut styles = Styles::default();
    let font = |name: &str| FontFace {
        name: name.to_owned(),
        kind: FontKind::TrueType,
        substitute: None,
    };
    for script in Script::ALL {
        // 언어 칸마다 0번이 돋움, 1번이 바탕이다.
        styles.intern_font(script, font("함초롬돋움"));
        styles.intern_font(script, font("함초롬바탕"));
    }
    styles.border_fills.push(BorderFill::default());
    for (auto_left, auto_right) in TABS {
        styles.tab_stops.push(TabStops {
            stops: vec![],
            auto_left,
            auto_right,
        });
    }
    let outline = styles.intern_numbering(default_numbering());
    for (at, own) in bases().into_iter().enumerate() {
        let mut shape = CharShape {
            font: PerScript([u16::from(!own.sans); 7]),
            size: HwpUnit(own.size),
            ..CharShape::default()
        };
        match own.name {
            "메모" => shape.spacing = PerScript([-5; 7]),
            "차례 제목" => {
                shape.color = Color {
                    red: 46,
                    green: 116,
                    blue: 181,
                };
            }
            _ => {}
        }
        let (char_shape, para_shape) = (styles.intern_char_shape(shape), styles.intern_para_shape(own.para));
        styles.named.push(NamedStyle {
            name: own.name.to_owned(),
            english_name: own.english.to_owned(),
            para_shape,
            char_shape,
            // 쪽 번호 다음에는 본문을 쓴다.
            next: StyleId(if own.name == "쪽 번호" { 0 } else { at as u32 }),
            language: 1042,
            ..NamedStyle::default()
        });
    }
    let base = &styles.named[0];
    let mut first = Paragraph::new(base.para_shape, StyleId(0), base.char_shape);
    let control = |kind, setting| {
        Inline::Control(Arc::new(Control {
            kind,
            pair: None,
            source: None,
            lists: vec![],
            table: None,
            frame: None,
            object: None,
            setting,
        }))
    };
    first.insert_inline(0, control(ControlKind::SectionStart, None), None);
    first.insert_inline(
        1,
        control(ControlKind::Columns, Some(Setting::Columns(Columns::default()))),
        None,
    );
    let section = Section {
        page: PageSetup::A4,
        outline: Some(outline),
        setup: SectionSetup::default(),
        paragraphs: vec![Arc::new(first)],
        source: None,
    };
    Document {
        sections: vec![Arc::new(section)],
        styles: Arc::new(styles),
        ..Document::default()
    }
}

/// 한글이 새 문서에 두는 스타일들
fn bases() -> Vec<Base> {
    let plain = ParaShape {
        hangul_break: BreakUnit::Character,
        snap_to_grid: true,
        ..ParaShape::default()
    };
    let left = |length: i32| HwpUnit(length).into();
    let base = |name, english, sans, size, para| Base {
        name,
        english,
        sans,
        size,
        para,
    };
    let body = ParaShape {
        margin_left: left(1500),
        ..plain.clone()
    };
    let mut out = vec![
        base("바탕글", "Normal", false, 1000, plain.clone()),
        base("본문", "Body", false, 1000, body),
    ];
    const OUTLINES: [(&str, &str); 10] = [
        ("개요 1", "Outline 1"),
        ("개요 2", "Outline 2"),
        ("개요 3", "Outline 3"),
        ("개요 4", "Outline 4"),
        ("개요 5", "Outline 5"),
        ("개요 6", "Outline 6"),
        ("개요 7", "Outline 7"),
        ("개요 8", "Outline 8"),
        ("개요 9", "Outline 9"),
        ("개요 10", "Outline 10"),
    ];
    for (level, (name, english)) in OUTLINES.into_iter().enumerate() {
        let para = ParaShape {
            margin_left: left(1000 * (level as i32 + 1)),
            heading: Heading::Outline { level: level as u8 },
            // 옛 판부터 있던 일곱 수준만 빈칸을 줄인다.
            condense: if level < 7 { 20 } else { 0 },
            tab_stops: tabs(1),
            ..plain.clone()
        };
        out.push(base(name, english, false, 1000, para));
    }
    let note = ParaShape {
        indent: left(-1310),
        line_spacing: LineSpacing::Percent(130),
        ..plain.clone()
    };
    let words = ParaShape {
        hangul_break: BreakUnit::Word,
        ..plain.clone()
    };
    let contents = |margin: i32| ParaShape {
        alignment: Alignment::Left,
        margin_left: left(margin),
        space_after: left(700),
        tab_stops: tabs(2),
        ..words.clone()
    };
    let header = ParaShape {
        line_spacing: LineSpacing::Percent(150),
        ..words.clone()
    };
    let memo = ParaShape {
        alignment: Alignment::Left,
        line_spacing: LineSpacing::Percent(130),
        ..words.clone()
    };
    let title = ParaShape {
        alignment: Alignment::Left,
        space_before: left(1200),
        space_after: left(300),
        condense: 20,
        tab_stops: tabs(1),
        ..words.clone()
    };
    let caption = ParaShape {
        space_after: left(800),
        line_spacing: LineSpacing::Percent(150),
        ..plain.clone()
    };
    out.extend([
        base("쪽 번호", "Page Number", true, 1000, plain),
        base("머리말", "Header", true, 900, header),
        base("각주", "Footnote", false, 900, note.clone()),
        base("미주", "Endnote", false, 900, note),
        base("메모", "Memo", true, 900, memo),
        base("차례 제목", "TOC Heading", true, 1600, title),
        base("차례 1", "TOC 1", true, 1100, contents(0)),
        base("차례 2", "TOC 2", true, 1100, contents(1100)),
        base("차례 3", "TOC 3", true, 1100, contents(2200)),
        base("캡션", "Caption", false, 1000, caption),
    ]);
    out
}
