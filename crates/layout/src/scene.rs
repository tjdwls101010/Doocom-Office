//! 쪽에 그릴 것을 그릴 차례대로 늘어놓는다. 화면, 인쇄, PDF, PNG가 이것만 그린다.

use crate::pages::{Glyph, Page, PageLine, PageObject};
use doocom_geom::drawing::{Item, Rect, Segment, Transform};
use doocom_model::{
    frame::TextWrap,
    object::{Crop, Equation, Object, Size},
    position::{ParagraphPath, Position},
    style::{Image, ResourceId},
};
use std::collections::HashMap;

/// 그릴 것 하나. 좌표는 쪽의 왼쪽 위에서 잰 HWPUNIT이다.
///
/// 그림 파일을 풀거나 수식을 짜는 일은 그리는 쪽이 한다. 여기서는 무엇을 어디에 놓을지만 정한다.
#[derive(Clone, Debug)]
pub enum Mark {
    Item(Item),
    Glyph(Glyph),
    Picture(PictureMark),
    Backdrop(BackdropMark),
    Embedded(EmbeddedMark),
    Equation(EquationMark),
}

/// 문서에 든 그림
#[derive(Clone, Debug)]
pub struct PictureMark {
    /// 가리키는 그림이 문서에 없으면 `None`이다.
    pub image: Option<Image>,
    pub opacity: f64,
    /// 원본에서 보일 부분과, 그 좌표로 센 원본의 크기. 크기를 모르면 한 화소가 75다.
    pub crop: Option<(Crop, Option<Size>)>,
    /// 너비와 높이가 1인 네모를 그림이 놓일 자리로 옮긴다.
    pub place: Transform,
}

/// 면을 채우는 그림
#[derive(Clone, Debug)]
pub struct BackdropMark {
    pub image: Image,
    pub opacity: f64,
    /// 명세의 이미지 채우기 유형 번호(0~15)
    pub mode: u8,
    pub outline: Vec<Segment>,
    /// 그 면을 두르는 네모
    pub area: Rect,
}

/// OLE 개체나 차트
#[derive(Clone, Debug)]
pub struct EmbeddedMark {
    pub resource: Option<ResourceId>,
    /// 따로 둔 차트 자료. 있으면 이것을 그린다.
    pub chart: Option<ResourceId>,
    /// 너비와 높이가 `width`와 `height`인 네모를 놓일 자리로 옮긴다.
    pub place: Transform,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug)]
pub struct EquationMark {
    pub equation: Equation,
    pub area: Rect,
    /// 글자처럼 줄 안에 놓였다. 이때만 수식의 기준선을 줄의 기준선에 맞춘다.
    pub in_line: bool,
}

impl Page {
    /// 이 쪽에 그릴 것들. 앞의 것부터 그린다.
    ///
    /// 규칙 "겹치는 차례": 글 뒤로 보낸 개체, 글 사이에 놓인 개체, 글, 글 앞으로 보낸 개체의 차례이고, 앞뒤로 보낸 것끼리는 `z_order`가 큰 것이 위에 온다. 개체 안의 글과 개체도 그 안에서 같은 차례를 따른다.
    pub fn scene(&self) -> Vec<Mark> {
        let owners = self.objects().iter().enumerate();
        let owners: HashMap<&Position, usize> = owners.map(|(index, own)| (&own.owner, index)).collect();
        // 각주처럼 개체가 아닌 것 안에 있으면 그것을 품은 곳에 그린다.
        let home = |path: &ParagraphPath| {
            let mut owner = path.owner()?.0;
            loop {
                if let Some(index) = owners.get(&owner) {
                    return Some(*index);
                }
                owner = owner.path.owner()?.0;
            }
        };
        let mut inside = Inside::default();
        for line in self.lines() {
            inside.lines.entry(home(&line.path)).or_default().push(line);
        }
        for (index, object) in self.objects().iter().enumerate() {
            inside.objects.entry(home(&object.owner.path)).or_default().push(index);
        }
        let mut out = self.ground().to_vec();
        out.extend(self.running().iter().flat_map(|own| own.scene()));
        out.extend(self.rules().iter().cloned().map(Mark::Item));
        self.fill_in(None, &inside, &mut out);
        out.extend(self.overlays().iter().flat_map(|own| own.scene()));
        out
    }

    /// 개체 하나나 쪽의 본문에 놓인 것들
    fn fill_in(&self, home: Option<usize>, inside: &Inside<'_>, out: &mut Vec<Mark>) {
        let objects = inside.objects.get(&home).map_or(&[][..], Vec::as_slice);
        let layer = |index: &usize| {
            let frame = self.objects()[*index].control.frame.as_deref();
            match frame
                .filter(|frame| !frame.as_character)
                .map(|frame| (frame.wrap, frame.z_order))
            {
                Some((TextWrap::BehindText, z)) => (0, z),
                Some((TextWrap::InFrontOfText, z)) => (2, z),
                _ => (1, 0),
            }
        };
        let mut ordered = objects.to_vec();
        ordered.sort_by_key(layer);
        let front = ordered.split_off(ordered.partition_point(|index| layer(index).0 < 2));
        let among = ordered.split_off(ordered.partition_point(|index| layer(index).0 < 1));
        let draw = |index: usize, out: &mut Vec<Mark>| {
            self.object(&self.objects()[index], out);
            self.fill_in(Some(index), inside, out);
        };
        for index in ordered {
            draw(index, out);
        }
        // 글자처럼 놓인 표나 그림이 문단의 배경에 가리지 않게 먼저 칠한다.
        if let Some(lines) = inside.lines.get(&home) {
            crate::paragraph_box::draw(self, lines, out);
        }
        for index in among {
            draw(index, out);
        }
        if let Some(lines) = inside.lines.get(&home) {
            let text = self.text_of(lines);
            out.extend(text.behind);
            out.extend(text.glyphs.into_iter().map(Mark::Glyph));
            out.extend(text.front.into_iter().map(Mark::Item));
        }
        for index in front {
            draw(index, out);
        }
    }

    /// 개체 자신의 선과 면과 그림. 안의 글은 들지 않는다.
    fn object(&self, object: &PageObject, out: &mut Vec<Mark>) {
        if let Some(table) = object.control.table.as_deref() {
            crate::decor::table(object, table, self.styles(), out);
        }
        match object.control.object.as_deref() {
            Some(Object::Shape(shape)) => crate::figure::draw(shape, object.area, out),
            Some(Object::Equation(equation)) => out.push(Mark::Equation(EquationMark {
                equation: equation.clone(),
                area: object.area.into(),
                in_line: object.control.frame.as_deref().is_some_and(|frame| frame.as_character),
            })),
            Some(Object::Form(form)) => self.form(form, object, out),
            None => {}
        }
    }
}

/// 품은 개체마다의 줄과 개체. `None`은 쪽의 본문이다.
#[derive(Default)]
struct Inside<'a> {
    lines: HashMap<Option<usize>, Vec<&'a PageLine>>,
    objects: HashMap<Option<usize>, Vec<usize>>,
}
