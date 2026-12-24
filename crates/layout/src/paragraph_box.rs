//! 문단의 테두리와 배경. 규칙은 `docs/layout-rules.md`의 「문단의 테두리와 배경」에 있다.

use crate::{
    decor::{Edges, borders, corners, fills},
    pages::{Page, PageLine},
    scene::Mark,
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    paragraph::Paragraph,
    style::{BorderFill, ParaShape, Styles},
};
use std::sync::Arc;

/// 규칙 "이어진 문단": 이어진 두 문단이 같은 테두리를 쓰고 둘 다 잇기를 켰으면 한 네모로 두른다. 네모의 좌우가 다르면 이을 수 없다.
pub(crate) fn share_box(one: &Paragraph, other: &Paragraph, styles: &Styles) -> bool {
    let own = |paragraph: &Paragraph| {
        let shape = styles.para_shape(paragraph.para_shape)?;
        let border = shape.border;
        let beside = border
            .ignore_margin
            .then(|| (styles.length(shape.margin_left), styles.length(shape.margin_right)));
        let kind = (border.fill?, border.left, border.right, border.ignore_margin, beside);
        border.connect.then_some(kind)
    };
    own(one).is_some_and(|one| own(other) == Some(one))
}

/// 줄들이 속한 문단의 배경과 테두리. 배경과 선 모두 글보다 먼저 그린다.
pub(crate) fn draw(page: &Page, lines: &[&PageLine], out: &mut Vec<Mark>) {
    let styles = page.styles();
    let mut left = lines;
    while let Some(first) = left.first() {
        let shape = styles.para_shape(first.paragraph.para_shape);
        let fill = shape.and_then(|shape| styles.border_fills.get(shape.border.fill?.0));
        let follows = |pair: &[&PageLine]| {
            let (one, next) = (pair[0], pair[1]);
            one.frame == next.frame
                && if one.last {
                    one.joined.1
                } else {
                    Arc::ptr_eq(&one.paragraph, &next.paragraph)
                }
        };
        let count = 1 + left.windows(2).take_while(|pair| follows(pair)).count();
        let (run, rest) = left.split_at(count);
        left = rest;
        // 성진: 세로로 쓴 문단의 테두리는 그리지 않는다. 그런 문서를 보지 못했다.
        let upright = page.vertical(first.frame).is_none();
        if let (Some(shape), Some(fill)) = (shape, fill.filter(|own| upright && !own.is_invisible())) {
            boxed(page, run, shape, fill, out);
        }
    }
}

/// 한 틀에 이어진 줄들을 두른 네모
fn boxed(page: &Page, run: &[&PageLine], shape: &ParaShape, fill: &BorderFill, out: &mut Vec<Mark>) {
    let (Some(first), Some(last)) = (run.first(), run.last()) else {
        return;
    };
    let styles = page.styles();
    let frame = page.frame_of(first);
    let border = &shape.border;
    // 규칙 "문단 여백 무시": 켜면 문단 여백을 뺀 글만, 끄면 단의 너비와 문단의 위아래 간격과 줄 간격까지 두른다.
    let outside = |own: HwpUnit| if border.ignore_margin { HwpUnit::ZERO } else { own };
    let inside = |own: HwpUnit| own - outside(own);
    // 규칙 "쪽을 넘는 문단": 넘는 자리에는 가로선을 긋지 않고, 네모는 줄에서 끝난다.
    let opens = !(first.first && !first.joined.0);
    let goes_on = !(last.last && !last.joined.1);
    let above = match opens {
        true => HwpUnit::ZERO,
        // 단의 맨 위에서는 문단 위의 간격이 없다.
        false => outside(styles.length(shape.space_before)).min(first.line.top.max(HwpUnit::ZERO)) + border.top,
    };
    let after = styles
        .para_shape(last.paragraph.para_shape)
        .map_or(HwpUnit::ZERO, |own| styles.length(own.space_after));
    let below = match goes_on {
        true => last.line.spacing,
        false => outside(last.line.spacing + after) + border.bottom,
    };
    let bottom = run
        .iter()
        .map(|own| own.line.top + own.line.height)
        .fold(HwpUnit::ZERO, HwpUnit::max);
    let at = |own: HwpUnit| f64::from(own.0);
    let area = Edges {
        left: at(frame.left + inside(styles.length(shape.margin_left)) - border.left),
        right: at(frame.left + frame.width - inside(styles.length(shape.margin_right)) + border.right),
        top: at(frame.top + first.line.top - above),
        bottom: at(frame.top + bottom + below),
    };
    let own = BorderFill {
        top: fill.top.filter(|_| !opens),
        bottom: fill.bottom.filter(|_| !goes_on),
        ..fill.clone()
    };
    out.extend(fills(&corners(area), area.into(), &own.fill));
    out.extend(borders(area, &own, true).into_iter().map(Mark::Item));
}
