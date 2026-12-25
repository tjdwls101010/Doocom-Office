//! 모양 표에 더하기. 값이 같은 모양이 이미 있으면 그 번호를 다시 쓴다.
//!
//! 규칙 "모양은 고치지 않고 더한다": 모양 하나를 바꾸는 일은 새 모양을 더하고 그것을 쓰던 문단이 새 번호를 가리키게 하는 것이다. 그래서 번호가 같으면 값도 같다는 약속이 스타일을 고친 뒤에도 남고, 저장된 줄이 아직 맞는지를 문단의 번호만 보고 안다.
//!
//! 성진: 한글이 저장한 문서의 넷 가운데 하나에는 값이 같은 모양이 둘 이상 있다. 그런 모양을 바꿨다가 손으로 원래대로 돌리면 번호가 앞의 것으로 바뀌어 그 문단의 줄을 다시 나눈다. 되돌리기는 옛 번호를 그대로 되살린다. 문제가 되면 `layout`이 번호 대신 값을 견주게 한다.

use crate::style::*;

impl Styles {
    pub fn intern_char_shape(&mut self, shape: CharShape) -> CharShapeId {
        CharShapeId(intern(&mut self.char_shapes, shape))
    }

    pub fn intern_para_shape(&mut self, shape: ParaShape) -> ParaShapeId {
        ParaShapeId(intern(&mut self.para_shapes, shape))
    }

    pub fn intern_tab_stops(&mut self, stops: TabStops) -> TabStopsId {
        TabStopsId(intern(&mut self.tab_stops, stops))
    }

    pub fn intern_border_fill(&mut self, fill: BorderFill) -> BorderFillId {
        BorderFillId(intern_from_one(&mut self.border_fills, fill))
    }

    pub fn intern_bullet(&mut self, bullet: Bullet) -> BulletId {
        BulletId(intern_from_one(&mut self.bullets, bullet))
    }

    /// 번호 목록은 같은 것끼리 번호를 함께 센다. 이어서 셀 것이면 이것을, 새로 셀 것이면 `push`를 쓴다.
    pub fn intern_numbering(&mut self, numbering: Numbering) -> NumberingId {
        NumberingId(intern_from_one(&mut self.numberings, numbering))
    }

    /// 언어 칸 하나에서 이 글꼴의 번호. 칸이 가득 찼으면(65,536개) `None`이다.
    pub fn intern_font(&mut self, script: Script, font: FontFace) -> Option<u16> {
        let fonts = &mut self.fonts.0[script as usize];
        let known = fonts.iter().position(|own| *own == font);
        let at = known.or_else(|| {
            (fonts.len() <= usize::from(u16::MAX)).then(|| {
                fonts.push(font);
                fonts.len() - 1
            })
        });
        at.and_then(|at| u16::try_from(at).ok())
    }
}

fn intern<T: PartialEq>(table: &mut Vec<T>, value: T) -> u32 {
    let known = table.iter().position(|own| *own == value);
    known.unwrap_or_else(|| {
        table.push(value);
        table.len() - 1
    }) as u32
}

fn intern_from_one<T: PartialEq>(table: &mut FromOne<T>, value: T) -> u32 {
    match table.as_slice().iter().position(|own| *own == value) {
        Some(at) => at as u32 + 1,
        None => table.push(value),
    }
}
