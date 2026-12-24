//! 세로로 쓴 글. 줄을 눕힌 네모에서 짜고, 그린 것을 시계 방향으로 90도 돌려 첫 줄이 오른쪽에 오게 한다. 한글과 한자는 다시 세운다.

use crate::{
    pages::{Frame, Glyph, TextLayer},
    scene::Mark,
};
use doocom_geom::drawing::{Group, Item, Point, Transform};
use doocom_model::table::TextDirection;

/// 글자 상자의 가운데가 기준선에서 올라간 거리(글자 크기에 대한 비율). 상자는 위 0.85, 아래 0.15다.
const MIDDLE: f64 = 0.35;

impl TextLayer {
    /// `started`부터 뒤에 더해진 음영, 글자, 밑줄을 세운다. `frame`은 눕힌 네모다.
    pub fn stand_up(&mut self, [behind, glyphs, front]: [usize; 3], frame: Frame, direction: TextDirection) {
        let (left, top) = (f64::from(frame.left.0), f64::from(frame.top.0));
        // 줄이 나아가는 쪽이 아래가 되고, 줄이 쌓이는 쪽이 왼쪽이 된다.
        let turn = Transform {
            a: 0.0,
            b: 1.0,
            c: -1.0,
            d: 0.0,
            tx: left + f64::from(frame.height.0) + top,
            ty: top - left,
        };
        let turned = |item: Item| {
            Item::Group(Group {
                transform: turn,
                clip: None,
                items: vec![item],
            })
        };
        for mark in &mut self.behind[behind..] {
            if let Mark::Item(item) = mark {
                *item = turned(item.clone());
            }
        }
        for item in &mut self.front[front..] {
            *item = turned(item.clone());
        }
        for glyph in &mut self.glyphs[glyphs..] {
            if direction == TextDirection::VerticalUpright || stands(glyph.character) {
                upright(glyph, &turn);
            } else {
                let at = turn.apply(Point { x: glyph.x, y: glyph.y });
                (glyph.x, glyph.y, glyph.sideways) = (at.x, at.y, true);
            }
        }
    }
}

/// 글자 상자의 가운데를 돌린 자리에 바로 세운다.
fn upright(glyph: &mut Glyph, turn: &Transform) {
    let half = glyph
        .drawing
        .map_or(glyph.size, |own| own.em * glyph.size * glyph.stretch)
        / 2.0;
    let middle = turn.apply(Point {
        x: glyph.x + half,
        y: glyph.y - MIDDLE * glyph.size,
    });
    glyph.x = middle.x - half;
    glyph.y = middle.y + MIDDLE * glyph.size;
}

/// 영문을 눕혀도 서 있는 글자: 한글, 한자, 가나와 전각 기호
fn stands(c: char) -> bool {
    matches!(c, '\u{1100}'..='\u{11ff}' | '\u{2460}'..='\u{27bf}' | '\u{2e80}'..='\u{d7ff}' | '\u{f900}'..='\u{faff}' | '\u{ff01}'..='\u{ff60}' | '\u{20000}'..)
}
