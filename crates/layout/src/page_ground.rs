//! 쪽의 테두리와 배경. 규칙은 `docs/layout-rules.md`의 「쪽의 테두리와 배경」에 있다.

use crate::{
    decor::{DOT, Edges, borders, corners, fills},
    pages::Frame,
    running::Face,
    scene::Mark,
};
use doocom_model::{
    document::Section,
    section_setup::{BackgroundArea, BorderBase, PageBorder},
    style::{BorderFill, Styles},
};

/// `body`는 이 쪽의 본문이 놓이는 네모다.
pub(crate) fn page_ground(section: &Section, face: &Face, body: Frame, styles: &Styles) -> Vec<Mark> {
    let own = &section.setup.borders;
    let one_side = if face.is_even() { own.even } else { own.odd };
    let shown = |own: PageBorder| {
        let fill = styles.border_fills.get(own.border_fill?.0)?;
        (!fill.is_invisible()).then_some((own, fill))
    };
    // 성진: 짝수나 홀수 쪽의 것이 보이면 양쪽의 것을 대신한다고 본다. 둘이 다르게 보이는 문서가 없어 재지 못했다.
    let Some((own, fill)) = one_side.and_then(shown).or(own.every.and_then(shown)) else {
        return vec![];
    };
    let mut out = vec![];
    let around = edges(section, &own, body);
    if face.background {
        let area = match own.background {
            BackgroundArea::Paper => paper(section, DOT),
            // 성진: 쪽만 칠하는 배경은 본문의 네모로 어림했다. 그런 문서를 보지 못했다.
            BackgroundArea::Page => body.into(),
            BackgroundArea::Border => around,
        };
        out.extend(fills(&corners(area), area.into(), &fill.fill));
    }
    if face.border {
        out.extend(lines(around, fill));
    }
    out
}

fn lines(area: Edges, fill: &BorderFill) -> impl Iterator<Item = Mark> + use<> {
    borders(area, fill, true).into_iter().map(Mark::Item)
}

/// 종이 전체. 가장자리에 틈이 보이지 않게 사방으로 `more`만큼 넓힌다.
fn paper(section: &Section, more: f64) -> Edges {
    Edges {
        left: -more,
        top: -more,
        right: f64::from(section.page.width.0) + more,
        bottom: f64::from(section.page.height.0) + more,
    }
}

/// 규칙 "쪽 테두리의 자리": 종이가 기준이면 종이에서 안쪽으로, 본문이 기준이면 본문에서 바깥쪽으로 간격만큼 떨어진다.
fn edges(section: &Section, own: &PageBorder, body: Frame) -> Edges {
    let [left, top, right, bottom] =
        [own.margin.left, own.margin.top, own.margin.right, own.margin.bottom].map(|own| f64::from(own.0));
    if own.from == BorderBase::Paper {
        let paper = paper(section, 0.0);
        return Edges {
            left: paper.left + left,
            top: paper.top + top,
            right: paper.right - right,
            bottom: paper.bottom - bottom,
        };
    }
    let page = &section.page;
    let body = Edges::from(body);
    let more = |shown: bool, own: doocom_geom::unit::HwpUnit| if shown { f64::from(own.0) } else { 0.0 };
    Edges {
        left: body.left - left,
        top: body.top - top - more(own.around_header, page.header),
        right: body.right + right,
        bottom: body.bottom + bottom + more(own.around_footer, page.footer),
    }
}
