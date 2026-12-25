//! 구역 설정(`secPr`)

use crate::{
    frame::{sides, write_sides},
    header::{LINE_KINDS, Names, bit, border, color_text, measure, measure_text, name, value, width_text},
    setting::{PAGES, number_format, write_number_format},
    shell::{Shell, named},
    sub_list::DIRECTIONS,
    xml::{Attributes, Element},
};
use doocom_geom::{color::Color, unit::HwpUnit};
use doocom_model::{
    document::PageSetup,
    number::{MasterPage, MasterPages},
    section_setup::{
        BackgroundArea, Binding, BorderBase, FirstPage, NoteLineLength, NoteNumbering, NotePlace, NoteShape,
        PageBorder, PageBorders, SectionSetup, Shown, StartNumbers,
    },
    style::{BorderFillId, NumberingId},
    table::Sides,
};

const BINDINGS: &Names<Binding> = &[
    ("LEFT_ONLY", Binding::Left),
    ("LEFT_RIGHT", Binding::Facing),
    ("TOP_BOTTOM", Binding::Top),
];

const SHOWN: &Names<Shown> = &[
    ("SHOW_ALL", Shown::EveryPage),
    ("HIDE_FIRST", Shown::ExceptFirst),
    ("SHOW_FIRST", Shown::OnlyFirst),
];

const NUMBERINGS: &Names<NoteNumbering> = &[
    ("CONTINUOUS", NoteNumbering::Continuous),
    ("ON_SECTION", NoteNumbering::EachSection),
    ("ON_PAGE", NoteNumbering::EachPage),
];

const FOOTNOTE_PLACES: &Names<NotePlace> = &[
    ("EACH_COLUMN", NotePlace::EachColumn),
    ("MERGED_COLUMN", NotePlace::AcrossColumns),
    ("RIGHT_MOST_COLUMN", NotePlace::RightmostColumn),
];

const ENDNOTE_PLACES: &Names<NotePlace> = &[
    ("END_OF_DOCUMENT", NotePlace::DocumentEnd),
    ("END_OF_SECTION", NotePlace::SectionEnd),
];

/// 이름과 반대다. 한글은 `PAPER`면 본문에서, `CONTENT`면 종이에서 잰다.
const BORDER_BASES: &Names<BorderBase> = &[("PAPER", BorderBase::Body), ("CONTENT", BorderBase::Paper)];

const BACKGROUND_AREAS: &Names<BackgroundArea> = &[
    ("PAPER", BackgroundArea::Paper),
    ("PAGE", BackgroundArea::Page),
    ("BORDER", BackgroundArea::Border),
];

/// 임의 쪽(`OPTIONAL_PAGE`)은 몇 번째 쪽인지를 `pageNumber`에 따로 적는다.
const MASTER_PAGES: &Names<MasterPages> = &[
    ("BOTH", MasterPages::Every),
    ("EVEN", MasterPages::Even),
    ("ODD", MasterPages::Odd),
    ("LAST_PAGE", MasterPages::Last),
];
const ONE_PAGE: &str = "OPTIONAL_PAGE";

/// 구역 정의 하나가 정하는 것
#[derive(Clone, Debug, PartialEq)]
pub struct Definition {
    pub page: PageSetup,
    pub outline: Option<NumberingId>,
    pub setup: SectionSetup,
}

impl Definition {
    /// 구역 정의가 없으면 기본값이다.
    pub fn read(element: Option<&Element>) -> Definition {
        let outline = element.map_or(0, |own| own.number("outlineShapeIDRef"));
        Definition {
            page: element.and_then(|own| own.child("pagePr")).map_or(PageSetup::A4, page),
            outline: (outline != 0).then_some(NumberingId(outline)),
            setup: element.map(read).unwrap_or_default(),
        }
    }

    /// 적은 것을 다시 읽은 이것이 `expected`와 달라진 것들의 이름. 이 형식은 쪽 테두리 셋을 늘 적고 `no_border`로 없음을 나타낸다.
    pub fn differences(&self, expected: &Definition, no_border: BorderFillId) -> Vec<&'static str> {
        let borders = |own: &Definition| {
            let own = own.setup.borders;
            [own.every, own.even, own.odd].map(|own| {
                own.map(|own| PageBorder {
                    border_fill: own.border_fill.filter(|id| *id != no_border),
                    ..own
                })
            })
        };
        let rest = |own: &Definition| SectionSetup {
            borders: PageBorders::default(),
            ..own.setup
        };
        let same_border =
            |(own, expected): (&Option<PageBorder>, &Option<PageBorder>)| expected.is_none() || own == expected;
        let found = [
            ("편집 용지", self.page != expected.page),
            ("개요 번호", self.outline != expected.outline),
            ("구역 설정", rest(self) != rest(expected)),
            (
                "쪽 테두리",
                !borders(self).iter().zip(&borders(expected)).all(same_border),
            ),
        ];
        found
            .into_iter()
            .filter(|(_, differs)| *differs)
            .map(|(name, _)| name)
            .collect()
    }
}

/// 바탕쪽 파트의 뿌리에 적힌 쓰이는 곳
pub fn read_master(root: &Element) -> MasterPage {
    let one = root.attribute("type") == Some(ONE_PAGE);
    MasterPage {
        pages: if one {
            MasterPages::At(root.number("pageNumber"))
        } else {
            value(MASTER_PAGES, root, "type").unwrap_or_default()
        },
        overlaps: root.flag("pageDuplicate"),
        in_front: root.flag("pageFront"),
    }
}

/// 바탕쪽 파트의 뿌리에 적을 속성
pub fn master_attributes(own: MasterPage) -> [(&'static str, String); 4] {
    let number = match own.pages {
        MasterPages::At(number) => number,
        _ => 0,
    };
    [
        ("type", name(MASTER_PAGES, &own.pages).unwrap_or(ONE_PAGE).to_owned()),
        ("pageNumber", number.to_string()),
        ("pageDuplicate", bit(own.overlaps).to_string()),
        ("pageFront", bit(own.in_front).to_string()),
    ]
}

fn read(element: &Element) -> SectionSetup {
    let defaults = SectionSetup::default();
    let page = element.child("pagePr");
    let grid = |name: &str| element.child("grid").map(|e| e.length(name));
    let grid = |name: &str| grid(name).filter(|length| *length > HwpUnit::ZERO);
    let start = element.child("startNum");
    let number = |name: &str| start.map(|e| e.number(name)).filter(|number| *number != 0);
    let first = element.child("visibility");
    let hides = |name: &str| first.is_some_and(|e| e.flag(name));
    let shown = |name: &str| first.and_then(|e| value(SHOWN, e, name)).unwrap_or_default();
    let note = |name: &str, defaults: NoteShape, places| {
        let own = element.child(name);
        own.map_or(defaults, |own| note(own, defaults, places))
    };
    let starts_on = start.and_then(|e| value(PAGES, e, "pageStartsOn"));
    SectionSetup {
        landscape: page.is_some_and(is_turned),
        binding: page.and_then(|e| value(BINDINGS, e, "gutterType")).unwrap_or_default(),
        starts_on: starts_on.unwrap_or_default(),
        start_numbers: StartNumbers {
            // 이어서 매기거나(`BOTH`) 짝수·홀수에 맞추는 구역이면 한글은 적힌 번호를 쓰지 않는다.
            page: number("page").filter(|_| starts_on.is_none()),
            figure: number("pic"),
            table: number("tbl"),
            equation: number("equation"),
        },
        first_page: FirstPage {
            hide_header: hides("hideFirstHeader"),
            hide_footer: hides("hideFirstFooter"),
            hide_master_page: hides("hideFirstMasterPage"),
            hide_page_number: hides("hideFirstPageNum"),
            border: shown("border"),
            background: shown("fill"),
        },
        hide_empty_lines: hides("hideFirstEmptyLine"),
        line_grid: grid("lineGrid"),
        character_grid: grid("charGrid"),
        column_gap: match element.attribute("spaceColumns") {
            Some(_) => element.length("spaceColumns"),
            None => defaults.column_gap,
        },
        // `tabStop`은 HWP처럼 두 배이고, 새 한글은 실제 길이를 `tabStopVal`에 함께 적는다.
        default_tab: if element.attribute("tabStopVal").is_some() {
            measure(element.number("tabStopVal"), 1, element.attribute("tabStopUnit"))
        } else if element.attribute("tabStop").is_some() {
            measure(element.number("tabStop"), 2, None)
        } else {
            defaults.default_tab
        },
        direction: value(DIRECTIONS, element, "textDirection").unwrap_or_default(),
        footnotes: note("footNotePr", defaults.footnotes, FOOTNOTE_PLACES),
        endnotes: note("endNotePr", defaults.endnotes, ENDNOTE_PLACES),
        borders: PageBorders {
            every: page_border(element, "BOTH"),
            even: page_border(element, "EVEN"),
            odd: page_border(element, "ODD"),
        },
    }
}

/// WIDELY는 적힌 그대로, NARROWLY는 돌려 쓰는 용지다.
fn is_turned(page: &Element) -> bool {
    page.attribute("landscape") == Some("NARROWLY")
}

fn page(page: &Element) -> PageSetup {
    let length = |element: &Element, name: &str| HwpUnit(element.number(name));
    let (width, height) = (length(page, "width"), length(page, "height"));
    let (width, height) = if is_turned(page) {
        (height, width)
    } else {
        (width, height)
    };
    let mut setup = PageSetup {
        width,
        height,
        ..PageSetup::default()
    };
    if let Some(margin) = page.child("margin") {
        setup.left = length(margin, "left");
        setup.right = length(margin, "right");
        setup.top = length(margin, "top");
        setup.bottom = length(margin, "bottom");
        setup.header = length(margin, "header");
        setup.footer = length(margin, "footer");
        setup.gutter = length(margin, "gutter");
    }
    setup
}

/// 없는 자식의 값은 `defaults`를 따른다.
fn note(element: &Element, defaults: NoteShape, places: &Names<NotePlace>) -> NoteShape {
    let line = element.child("noteLine");
    let spacing = element.child("noteSpacing");
    let space = |name: &str, default| {
        let own = spacing.filter(|e| e.attribute(name).is_some());
        own.map_or(default, |e| e.length(name))
    };
    let numbering = element.child("numbering");
    let place = element.child("placement");
    NoteShape {
        format: match element.child("autoNumFormat") {
            Some(_) => number_format(element),
            None => defaults.format,
        },
        line: line.map_or(defaults.line, border),
        line_length: line.map_or(defaults.line_length, |e| line_length(e.length("length"))),
        above_line: space("aboveLine", defaults.above_line),
        below_line: space("belowLine", defaults.below_line),
        between_notes: space("betweenNotes", defaults.between_notes),
        numbering: numbering
            .and_then(|e| value(NUMBERINGS, e, "type"))
            .unwrap_or(defaults.numbering),
        start: numbering
            .filter(|e| e.attribute("newNum").is_some())
            .map_or(defaults.start, |e| e.number("newNum")),
        place: place.and_then(|e| value(places, e, "place")).unwrap_or(defaults.place),
        beneath_text: place.is_some_and(|e| e.flag("beneathText")),
    }
}

/// 음수는 한글의 선택 상자에 있는 길이다: 5cm, 2cm, 단의 1/3, 단. 5cm는 한글 PDF에 그려진 선으로 확인했다.
fn line_length(length: HwpUnit) -> NoteLineLength {
    match length.0 {
        -1 => NoteLineLength::Length(NoteLineLength::FIVE_CENTIMETERS),
        -2 => NoteLineLength::Length(NoteLineLength::TWO_CENTIMETERS),
        -3 => NoteLineLength::ThirdOfColumn,
        -4 => NoteLineLength::Column,
        _ => NoteLineLength::Length(length.max(HwpUnit::ZERO)),
    }
}

fn page_border(section: &Element, pages: &str) -> Option<PageBorder> {
    let mut borders = section.elements().filter(|e| e.name == "pageBorderFill");
    let own = borders.find(|e| e.attribute("type") == Some(pages))?;
    let border_fill = own.number("borderFillIDRef");
    Some(PageBorder {
        border_fill: (border_fill != 0).then_some(BorderFillId(border_fill)),
        from: value(BORDER_BASES, own, "textBorder").unwrap_or_default(),
        margin: own.child("offset").map(sides).unwrap_or_default(),
        around_header: own.flag("headerInside"),
        around_footer: own.flag("footerInside"),
        background: value(BACKGROUND_AREAS, own, "fillArea").unwrap_or_default(),
    })
}

/// 구역 정의. `masters`는 바탕쪽 파트의 이름들이다. 모델에 담지 않는 줄 번호와 원고지, 메모 모양은 한글이 새 문서에 적는 값으로 쓴다.
pub fn write(shell: &mut Shell, own: &Definition, masters: &[String]) {
    let Definition { page, outline, setup } = own;
    let (doubled, _) = measure_text(setup.default_tab, 2);
    let (tab, unit) = measure_text(setup.default_tab, 1);
    let attributes: Attributes<'_> = &[
        ("id", &""),
        ("textDirection", &named(DIRECTIONS, &setup.direction, "HORIZONTAL")),
        ("spaceColumns", &setup.column_gap.0),
        ("tabStop", &doubled),
        ("tabStopVal", &tab),
        ("tabStopUnit", &unit),
        ("outlineShapeIDRef", &outline.map_or(0, |id| id.0)),
        ("memoShapeIDRef", &0),
        ("textVerticalWidthHead", &0),
        ("masterPageCnt", &masters.len()),
    ];
    shell.element("hp:secPr", attributes, |shell| {
        let grid = |own: Option<HwpUnit>| own.map_or(0, |own| own.0);
        let grids: Attributes<'_> = &[
            ("lineGrid", &grid(setup.line_grid)),
            ("charGrid", &grid(setup.character_grid)),
            ("wonggojiFormat", &0),
        ];
        shell.leaf("hp:grid", grids);
        let StartNumbers {
            page: first,
            figure,
            table,
            equation,
        } = setup.start_numbers;
        let number = |own: Option<u16>| own.unwrap_or(0);
        let starts: Attributes<'_> = &[
            ("pageStartsOn", &named(PAGES, &setup.starts_on, "BOTH")),
            ("page", &number(first)),
            ("pic", &number(figure)),
            ("tbl", &number(table)),
            ("equation", &number(equation)),
        ];
        shell.leaf("hp:startNum", starts);
        let first = setup.first_page;
        let hides: Attributes<'_> = &[
            ("hideFirstHeader", &bit(first.hide_header)),
            ("hideFirstFooter", &bit(first.hide_footer)),
            ("hideFirstMasterPage", &bit(first.hide_master_page)),
            ("border", &named(SHOWN, &first.border, "SHOW_ALL")),
            ("fill", &named(SHOWN, &first.background, "SHOW_ALL")),
            ("hideFirstPageNum", &bit(first.hide_page_number)),
            ("hideFirstEmptyLine", &bit(setup.hide_empty_lines)),
            ("showLineNumber", &0),
        ];
        shell.leaf("hp:visibility", hides);
        let lines: Attributes<'_> = &[
            ("restartType", &0),
            ("countBy", &0),
            ("distance", &0),
            ("startNumber", &0),
        ];
        shell.leaf("hp:lineNumberShape", lines);
        write_page(shell, *page, setup);
        write_notes(shell, "hp:footNotePr", &setup.footnotes, FOOTNOTE_PLACES);
        write_notes(shell, "hp:endNotePr", &setup.endnotes, ENDNOTE_PLACES);
        let borders = setup.borders;
        for (pages, own) in [("BOTH", borders.every), ("EVEN", borders.even), ("ODD", borders.odd)] {
            write_page_border(shell, pages, own);
        }
        for master in masters {
            shell.leaf("hp:masterPage", &[("idRef", master)]);
        }
    });
}

fn write_page(shell: &mut Shell, page: PageSetup, setup: &SectionSetup) {
    let (turned, width, height) = if setup.landscape {
        ("NARROWLY", page.height, page.width)
    } else {
        ("WIDELY", page.width, page.height)
    };
    let attributes: Attributes<'_> = &[
        ("landscape", &turned),
        ("width", &width.0),
        ("height", &height.0),
        ("gutterType", &named(BINDINGS, &setup.binding, "LEFT_ONLY")),
    ];
    shell.element("hp:pagePr", attributes, |shell| {
        let margin: Attributes<'_> = &[
            ("header", &page.header.0),
            ("footer", &page.footer.0),
            ("gutter", &page.gutter.0),
            ("left", &page.left.0),
            ("right", &page.right.0),
            ("top", &page.top.0),
            ("bottom", &page.bottom.0),
        ];
        shell.leaf("hp:margin", margin);
    });
}

fn write_notes(shell: &mut Shell, tag: &str, own: &NoteShape, places: &Names<NotePlace>) {
    shell.element(tag, &[], |shell| {
        write_number_format(shell, own.format);
        let length = match own.line_length {
            NoteLineLength::Length(NoteLineLength::FIVE_CENTIMETERS) => -1,
            NoteLineLength::Length(NoteLineLength::TWO_CENTIMETERS) => -2,
            NoteLineLength::ThirdOfColumn => -3,
            NoteLineLength::Column => -4,
            NoteLineLength::Length(length) => length.0,
        };
        let line: Attributes<'_> = &[
            ("length", &length),
            (
                "type",
                &own.line.map_or("NONE", |line| named(LINE_KINDS, &line.kind, "SOLID")),
            ),
            ("width", &width_text(own.line.map_or(0, |line| line.width))),
            ("color", &color_text(own.line.map_or(Color::BLACK, |line| line.color))),
        ];
        shell.leaf("hp:noteLine", line);
        let spacing: Attributes<'_> = &[
            ("betweenNotes", &own.between_notes.0),
            ("belowLine", &own.below_line.0),
            ("aboveLine", &own.above_line.0),
        ];
        shell.leaf("hp:noteSpacing", spacing);
        let numbering: Attributes<'_> = &[
            ("type", &named(NUMBERINGS, &own.numbering, "CONTINUOUS")),
            ("newNum", &own.start),
        ];
        shell.leaf("hp:numbering", numbering);
        let place: Attributes<'_> = &[
            ("place", &named(places, &own.place, places[0].0)),
            ("beneathText", &bit(own.beneath_text)),
        ];
        shell.leaf("hp:placement", place);
    });
}

/// 한글은 쓰지 않는 것까지 셋을 모두 적는다. 없는 것은 새 문서의 값으로 쓴다.
fn write_page_border(shell: &mut Shell, pages: &str, own: Option<PageBorder>) {
    const MARGIN: HwpUnit = HwpUnit(1417);
    let own = own.unwrap_or(PageBorder {
        margin: Sides {
            left: MARGIN,
            right: MARGIN,
            top: MARGIN,
            bottom: MARGIN,
        },
        ..PageBorder::default()
    });
    let attributes: Attributes<'_> = &[
        ("type", &pages),
        ("borderFillIDRef", &shell.border(own.border_fill)),
        ("textBorder", &named(BORDER_BASES, &own.from, "PAPER")),
        ("headerInside", &bit(own.around_header)),
        ("footerInside", &bit(own.around_footer)),
        ("fillArea", &named(BACKGROUND_AREAS, &own.background, "PAPER")),
    ];
    shell.element("hp:pageBorderFill", attributes, |shell| {
        write_sides(shell, "hp:offset", own.margin);
    });
}

/// 저장 목록에서 구역의 메모 모양을 부르는 이름
pub const MEMO_SHAPE: &str = "구역의 메모 모양";

/// 구역 정의에 적혔지만 모델에 담지 않는 것
pub fn unmodeled(element: &Element) -> Vec<&'static str> {
    let used = |element: Option<&Element>, names: &[&str]| {
        element.is_some_and(|own| names.iter().any(|name| own.number::<i64>(name) != 0))
    };
    let found = [
        (MEMO_SHAPE, used(Some(element), &["memoShapeIDRef"])),
        ("원고지", used(element.child("grid"), &["wonggojiFormat"])),
        (
            "줄 번호",
            used(element.child("visibility"), &["showLineNumber"])
                || used(
                    element.child("lineNumberShape"),
                    &["restartType", "countBy", "distance", "startNumber"],
                ),
        ),
        // 한글은 쓰지 않는 문서에도 기본값을 적는다. 화면 전환 효과나 저절로 넘기기가 있어야 사용자가 정한 것이다.
        (
            "프레젠테이션 설정",
            element.child("presentation").is_some_and(|own| {
                own.attribute("effect").is_some_and(|effect| effect != "none") || own.flag("autoshow")
            }),
        ),
    ];
    found
        .into_iter()
        .filter(|(_, has)| *has)
        .map(|(name, _)| name)
        .collect()
}
