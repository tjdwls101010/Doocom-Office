//! 표·그림·도형에 함께 쓰는 명령: 크기, 배치, 캡션, 지우기

use super::table::{first_of, paragraphs_of_text, plain_paragraph};
use crate::{
    address::ObjectAddress,
    format::{
        object::{CaptionFormat, ObjectFormat},
        value::{Length, OrNone, Within},
    },
    registry::{Command, CommandError, Context},
    target::bad_object,
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    document::Document,
    frame::{Caption, CaptionSide, Extent},
    number::{AutoNumber, NumberKind},
    object::{Flip, Object, Size},
    paragraph::{Control, ControlKind, Inline, List, ListRole, Paragraph, Setting},
    position::Position,
    step::ListPlace,
    style::StyleId,
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::sync::Arc;

/// 개체 속성
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Format {
    /// 표, 그림, 도형, 수식
    object: ObjectAddress,
    /// 바꿀 것만 적는다.
    set: ObjectFormat,
}

impl Command for Format {
    const ID: &'static str = "object.format";
    const TITLE: &'static str = "개체 속성";
    const DESCRIPTION: &'static str =
        "표, 그림, 도형, 수식의 배치를 바꾼다: 글자처럼 취급, 본문과의 배치, 자리, 바깥 여백, 앞뒤 차례.";
    const EXAMPLE: &'static str = r#"{"object": "s1/p4/t1", "set": {"as_character": false, "wrap": "square", "horizontal": {"from": "page", "align": "end", "offset": "0pt"}}}"#;
    const FAILURES: &'static [&'static str] = &[
        "그 자리에 표나 그림이 없으면 실패하고, 그 문단에 든 것의 수를 말한다.",
        "각주나 머리말처럼 크기와 자리가 없는 것이면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = framed(context, &self.object)?;
        let frame = context.draft.control(&at).and_then(|own| own.frame.as_deref());
        let mut frame = frame.cloned().unwrap_or_default();
        self.set.apply(&mut frame).map_err(CommandError::BadParams)?;
        context.draft.edit_control(&at, |own| own.frame = Some(Box::new(frame)));
        Ok(after(&at))
    }
}

/// 개체 크기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Resize {
    /// 그림이나 도형
    object: ObjectAddress,
    /// 너비. 높이만 적으면 비율을 지켜 정한다.
    width: Option<Length>,
    /// 높이. 너비만 적으면 비율을 지켜 정한다.
    height: Option<Length>,
}

impl Command for Resize {
    const ID: &'static str = "object.resize";
    const TITLE: &'static str = "개체 크기";
    const DESCRIPTION: &'static str =
        "그림과 도형의 크기를 바꾼다. 하나만 적으면 가로세로 비율을 지킨다. 표의 크기는 `table.resize`로 바꾼다.";
    const EXAMPLE: &'static str = r#"{"object": "s1/p5/o1", "width": "40pt"}"#;
    const FAILURES: &'static [&'static str] = &[
        "표면 실패한다. 표의 크기는 `table.resize`로 바꾼다.",
        "`width`와 `height`를 둘 다 적지 않거나 너무 작으면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = framed(context, &self.object)?;
        let control = context.draft.control(&at);
        let Some((control, Object::Shape(shape))) = control.and_then(|own| Some((own, own.object.as_deref()?))) else {
            let table = control.is_some_and(|own| own.kind == ControlKind::Table);
            return Err(bad_object(
                &self.object,
                match table {
                    true => "표의 크기는 `table.resize`로 바꾼다".into(),
                    false => "그림이나 도형이 아니라 크기를 바꿀 수 없다. 수식의 크기는 글자 크기가 정한다".into(),
                },
            ));
        };
        let now = size_of(control).ok_or_else(|| {
            bad_object(
                &self.object,
                "크기를 쪽이나 단에 대한 비율로 정한 개체라 길이로 바꿀 수 없다".into(),
            )
        })?;
        let ratio = |given: HwpUnit, now: HwpUnit| f64::from(given.0) / f64::from(now.0);
        let size = match (self.width, self.height) {
            (Some(width), Some(height)) => (width.0, height.0),
            (Some(width), None) if now.0 <= HwpUnit::ZERO => (width.0, now.1),
            (Some(width), None) => (width.0, scaled(now.1, ratio(width.0, now.0))),
            (None, Some(height)) if now.1 <= HwpUnit::ZERO => (now.0, height.0),
            (None, Some(height)) => (scaled(now.0, ratio(height.0, now.1)), height.0),
            (None, None) => {
                return Err(CommandError::BadParams(
                    "`width`와 `height` 가운데 하나는 적어야 한다".into(),
                ));
            }
        };
        // 곧은 선은 너비나 높이가 0이다.
        let flat = |now: HwpUnit, new: HwpUnit| new < LEAST && !(now == new && now >= HwpUnit::ZERO);
        if flat(now.0, size.0) || flat(now.1, size.1) {
            return Err(CommandError::BadParams(format!(
                "{}pt × {}pt는 너무 작다. 너비와 높이는 {}pt부터다",
                size.0.to_points(),
                size.1.to_points(),
                LEAST.to_points()
            )));
        }
        let x = if now.0 > HwpUnit::ZERO {
            ratio(size.0, now.0)
        } else {
            1.0
        };
        let y = if now.1 > HwpUnit::ZERO {
            ratio(size.1, now.1)
        } else {
            1.0
        };
        let mut shape = shape.stretched(x, y).ok_or_else(|| {
            bad_object(
                &self.object,
                "돌린 개체가 들어 있어 가로와 세로를 다르게 늘일 수 없다. `width`나 `height` 하나만 적어 비율을 지킨다"
                    .into(),
            )
        })?;
        if now.0 <= HwpUnit::ZERO && size.0 > HwpUnit::ZERO {
            shape.current.width = size.0;
            shape.rotation.center.x = HwpUnit(size.0.0 / 2);
            if let doocom_model::object::ShapeKind::Line { start, end, .. } = &mut shape.kind
                && start.x == end.x
            {
                end.x = size.0;
                shape.original.width = size.0;
            }
        }
        if now.1 <= HwpUnit::ZERO && size.1 > HwpUnit::ZERO {
            shape.current.height = size.1;
            shape.rotation.center.y = HwpUnit(size.1.0 / 2);
            if let doocom_model::object::ShapeKind::Line { start, end, .. } = &mut shape.kind
                && start.y == end.y
            {
                end.y = size.1;
                shape.original.height = size.1;
            }
        }
        context.draft.edit_control(&at, |own| {
            own.object = Some(Box::new(Object::Shape(shape)));
            if let Some(frame) = &mut own.frame {
                (frame.width, frame.height) = (Extent::Length(size.0), Extent::Length(size.1));
            }
        });
        Ok(after(&at))
    }
}

/// 개체의 가장 작은 크기
pub const LEAST: HwpUnit = HwpUnit(50);

fn scaled(length: HwpUnit, by: f64) -> HwpUnit {
    HwpUnit((f64::from(length.0) * by).round().clamp(0.0, 1e6) as i32)
}

pub fn size_of(control: &Control) -> Option<(HwpUnit, HwpUnit)> {
    let frame = control.frame.as_deref()?;
    match (frame.width, frame.height) {
        (Extent::Length(width), Extent::Length(height)) => Some((width, height)),
        _ => None,
    }
}

/// 옮길 차례
#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Order {
    /// 맨 앞으로
    Front,
    /// 앞으로
    Forward,
    /// 뒤로
    Backward,
    /// 맨 뒤로
    Back,
}

/// 개체의 앞뒤 차례
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reorder {
    /// 표, 그림, 도형, 수식
    object: ObjectAddress,
    /// 옮길 차례
    to: Order,
}

impl Command for Reorder {
    const ID: &'static str = "object.order";
    const TITLE: &'static str = "개체 순서";
    const DESCRIPTION: &'static str = "겹친 개체의 앞뒤를 바꾼다. 같은 구역의 개체들과 견준다. `forward`와 `backward`는 바로 앞이나 뒤의 것과 자리를 바꾸고, 이미 끝이면 그대로 둔다.";
    const EXAMPLE: &'static str = r#"{"object": "s1/p5/o1", "to": "front"}"#;
    const FAILURES: &'static [&'static str] = &[
        "그 자리에 표나 그림이 없으면 실패하고, 그 문단에 든 것의 수를 말한다.",
        "각주나 머리말처럼 크기와 자리가 없는 것이면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = framed(context, &self.object)?;
        let mut others: Vec<(i32, Position)> = vec![];
        for (path, own) in context.draft.document.every_paragraph() {
            if path.section() != at.path.section() {
                continue;
            }
            for (offset, control) in own.controls() {
                let here = Position {
                    path: path.clone(),
                    offset,
                };
                if let Some(frame) = control.frame.as_deref().filter(|_| here != at) {
                    others.push((frame.z_order, here));
                }
            }
        }
        // 같은 값끼리는 문서에서 뒤에 있는 것이 위에 그려진다.
        others.sort();
        let frame = context.draft.control(&at).and_then(|own| own.frame.as_deref());
        let mut own = (frame.map_or(0, |own| own.z_order), at.clone());
        let above = others.partition_point(|other| *other < own);
        let place = match self.to {
            Order::Front => others.len(),
            Order::Back => 0,
            Order::Forward => (above + 1).min(others.len()),
            Order::Backward => above.saturating_sub(1),
        };
        if place == above {
            return Ok(after(&at));
        }
        // 끝으로 갈 때는 이것의 값만 바꾼다. 가운데로 갈 때는 새 차례에 어긋나는 것만 값을 올린다.
        match self.to {
            Order::Front => own.0 = others.last().map_or(0, |(highest, _)| highest.saturating_add(1)),
            Order::Back => own.0 = others.first().map_or(0, |(lowest, _)| lowest.saturating_sub(1).max(0)),
            Order::Forward | Order::Backward => own.0 = others[place.min(others.len() - 1)].0,
        }
        others.insert(place, own);
        let mut below: Option<(i32, Position)> = None;
        for mut own in others {
            if let Some(below) = below.as_ref().filter(|below| **below >= own) {
                own.0 = below.0.saturating_add(i32::from(own.1 < below.1));
            }
            context.draft.edit_control(&own.1, |control| {
                if let Some(frame) = &mut control.frame {
                    frame.z_order = own.0;
                }
            });
            below = Some(own);
        }
        Ok(after(&at))
    }
}

/// 돌리기와 뒤집기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Turn {
    /// 그림이나 도형
    object: ObjectAddress,
    /// 돌린 각도. 시계 방향의 도이고, 지금 각도에 더하는 것이 아니라 새 각도다.
    degrees: Option<Within<-360, 360>>,
    /// 좌우 대칭
    flip_horizontal: Option<bool>,
    /// 상하 대칭
    flip_vertical: Option<bool>,
}

impl Command for Turn {
    const ID: &'static str = "object.turn";
    const TITLE: &'static str = "개체 돌리기·뒤집기";
    const DESCRIPTION: &'static str = "그림이나 도형을 가운데를 중심으로 돌리고 뒤집는다. 개체가 차지하는 네모는 돌린 모양에 맞게 바뀐다. 묶은 개체는 돌릴 수 없다.";
    const EXAMPLE: &'static str = r#"{"object": "s1/p5/o1", "degrees": 90}"#;
    const FAILURES: &'static [&'static str] = &["표, 수식, 묶은 개체면 실패한다. 그림과 도형만 돌린다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = framed(context, &self.object)?;
        let control = context.draft.control(&at);
        let shape = control.and_then(|own| match own.object.as_deref() {
            Some(Object::Shape(shape)) => Some((own, shape)),
            _ => None,
        });
        let (control, shape) = shape.ok_or_else(|| bad_object(&self.object, "그림이나 도형이 아니다".into()))?;
        let degrees = self.degrees.map_or(shape.rotation.degrees, |own| own.0 % 360);
        let flip = Flip {
            horizontal: self.flip_horizontal.unwrap_or(shape.flip.horizontal),
            vertical: self.flip_vertical.unwrap_or(shape.flip.vertical),
        };
        if (degrees, flip) == (shape.rotation.degrees, shape.flip) {
            return Ok(after(&at));
        }
        // 돌리지 않은 도형은 개체의 크기가 곧 도형의 크기다. 돌린 도형의 크기는 도형에 적혀 있다.
        let plain = shape.rotation.degrees % 360 == 0;
        let size = match size_of(control).filter(|_| plain) {
            Some((width, height)) => Size { width, height },
            None => shape.current,
        };
        let turned = shape.turned(size, degrees, flip);
        let (shape, whole) = turned.ok_or_else(|| {
            bad_object(
                &self.object,
                "묶은 개체이거나 크기가 깨져 있어 돌릴 수 없다. 묶음을 풀고 하나씩 돌린다".into(),
            )
        })?;
        context.draft.edit_control(&at, |own| {
            own.object = Some(Box::new(Object::Shape(shape)));
            if let Some(frame) = &mut own.frame {
                (frame.width, frame.height) = (Extent::Length(whole.width), Extent::Length(whole.height));
            }
        });
        Ok(after(&at))
    }
}

/// 개체 지우기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Delete {
    /// 지울 표, 그림, 도형, 수식, 각주, 미주, 머리말, 꼬리말
    object: ObjectAddress,
}

impl Command for Delete {
    const ID: &'static str = "object.delete";
    const TITLE: &'static str = "개체 지우기";
    const DESCRIPTION: &'static str = "개체 하나를 그 안의 글과 함께 지운다. 개체가 놓인 문단은 남는다.";
    const EXAMPLE: &'static str = r#"{"object": "s1/p5/o1"}"#;
    const FAILURES: &'static [&'static str] = &[
        "그 자리에 표나 그림이 없으면 실패하고, 그 문단에 든 것의 수를 말한다.",
        "바탕쪽이 든 구역 설정이나, 시작과 끝이 짝을 이루는 것이면 실패한다. 필드는 `field.remove`로 푼다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = context.object(&self.object)?;
        let control = context.draft.control(&at);
        if control.is_some_and(|own| own.kind == ControlKind::SectionStart || own.pair.is_some()) {
            return Err(bad_object(
                &self.object,
                "구역 설정이나 시작과 끝이 짝을 이루는 것이라 하나만 지울 수 없다".into(),
            ));
        }
        context.draft.replace(&at.path, at.offset..at.offset + 1, "", None);
        Ok(at)
    }
}

/// 캡션 넣기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetCaption {
    /// 표, 그림, 도형, 수식
    object: ObjectAddress,
    /// 캡션의 틀. `"none"`이면 캡션을 글과 함께 없앤다.
    caption: OrNone<CaptionFormat>,
    /// 캡션의 글. 번호(`표 1`)는 저절로 앞에 붙으므로 적지 않는다. 캡션이 이미 있으면 그 글을 모두 바꾼다.
    text: Option<String>,
}

impl Command for SetCaption {
    const ID: &'static str = "object.caption";
    const TITLE: &'static str = "캡션";
    const DESCRIPTION: &'static str = "개체에 캡션을 달거나, 캡션의 자리를 바꾸거나, 없앤다. 새 캡션은 `표 1`이나 `그림 1`처럼 저절로 매겨지는 번호로 시작한다.";
    const EXAMPLE: &'static str = r#"{"object": "s1/p5/o1", "caption": {"side": "bottom"}, "text": "분기별 매출"}"#;
    const FAILURES: &'static [&'static str] = &[
        "`caption`을 `\"none\"`으로 하면서 `text`를 적으면 실패한다.",
        "각주나 머리말처럼 크기와 자리가 없는 것이면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = framed(context, &self.object)?;
        let Some(control) = context.draft.control(&at).cloned() else {
            return Err(CommandError::Internal("개체가 없다".into()));
        };
        let known = control.lists.iter().position(|list| list.role == ListRole::Caption);
        let frame = control.frame.as_deref().cloned().unwrap_or_default();
        let given = match self.caption {
            OrNone::Some(given) => given,
            OrNone::None if self.text.is_some() => {
                return Err(CommandError::BadParams(
                    "캡션을 없애면서(\"none\") `text`를 줄 수는 없다".into(),
                ));
            }
            OrNone::None => {
                context.draft.remove_captions(&at);
                return Ok(after(&at));
            }
        };
        let numbering = frame.numbering.unwrap_or(match control.kind {
            ControlKind::Table => NumberKind::Table,
            ControlKind::Equation => NumberKind::Equation,
            _ => NumberKind::Figure,
        });
        let start = Caption {
            side: match control.kind {
                ControlKind::Table => CaptionSide::Top,
                _ => CaptionSide::Bottom,
            },
            width: SIDE_WIDTH,
            gap: GAP,
            ..Caption::default()
        };
        let caption = given
            .over(frame.caption.unwrap_or(start))
            .map_err(CommandError::BadParams)?;
        let text = match (known, self.text) {
            (Some(_), None) => None,
            (_, text) => Some(caption_text(
                &context.draft.document,
                &at,
                numbering,
                &text.unwrap_or_default(),
            )),
        };
        if let (Some(list), Some(_)) = (known, &text) {
            // 글을 통째로 바꾸므로 그 글을 가리키던 주소는 사라진다.
            context.draft.drop_list(&at, list);
        }
        context.draft.edit_control(&at, |own| {
            if let Some(paragraphs) = text {
                own.lists.push(List {
                    role: ListRole::Caption,
                    paragraphs,
                });
            }
            if let Some(frame) = &mut own.frame {
                frame.caption = Some(caption);
                frame.numbering = Some(numbering);
            }
        });
        let own = context.draft.control(&at);
        let list = own.and_then(|own| own.lists.iter().position(|list| list.role == ListRole::Caption));
        let mut end = first_of(&at, list.unwrap_or(0));
        end.offset = context.draft.paragraph(&end.path).map_or(0, |own| own.len());
        Ok(end)
    }
}

/// 캡션을 왼쪽이나 오른쪽에 놓을 때의 너비. 한글의 기본값 30mm다.
const SIDE_WIDTH: HwpUnit = HwpUnit(8504);

/// 캡션과 개체의 간격(3mm). 개발용 hwpx의 표 캡션 47개 가운데 42개가 이 값이다.
const GAP: HwpUnit = HwpUnit(850);

/// "표 1 제목" 꼴의 캡션
pub fn caption_text(document: &Document, at: &Position, kind: NumberKind, text: &str) -> Vec<Arc<Paragraph>> {
    let blank = styled_paragraph(document, at, "캡션");
    let mut paragraphs = paragraphs_of_text(&blank, text);
    let name = match kind {
        NumberKind::Table => "표 ",
        NumberKind::Equation => "수식 ",
        _ => "그림 ",
    };
    if let Some(first) = paragraphs.first_mut().map(Arc::make_mut) {
        let number = Setting::AutoNumber(AutoNumber {
            kind,
            number: 1,
            ..AutoNumber::default()
        });
        first.insert_text(0, " ", None);
        first.insert_inline(0, Inline::Control(Arc::new(setting(ControlKind::Number, number))), None);
        first.insert_text(0, name, None);
    }
    paragraphs
}

/// 새 개체의 아래에 캡션을 단다.
pub fn add_caption(control: &mut Control, paragraphs: Vec<Arc<Paragraph>>) {
    add_caption_on(control, paragraphs, CaptionSide::Bottom);
}

/// 새 개체의 지정한 쪽에 캡션을 단다.
pub fn add_caption_on(control: &mut Control, paragraphs: Vec<Arc<Paragraph>>, side: CaptionSide) {
    control.lists.push(List {
        role: ListRole::Caption,
        paragraphs,
    });
    if let Some(frame) = &mut control.frame {
        frame.caption = Some(Caption {
            side,
            width: SIDE_WIDTH,
            gap: GAP,
            ..Caption::default()
        });
    }
}

/// 이 이름의 스타일을 쓰는 빈 문단. 그런 스타일이 없으면 바탕글이다.
pub fn styled_paragraph(document: &Document, at: &Position, name: &str) -> Paragraph {
    let styles = &document.styles;
    let mut out = plain_paragraph(document, &at.path);
    if let Some(id) = styles.named.iter().position(|own| own.name == name) {
        let own = &styles.named[id];
        // 스타일이 없는 모양을 가리키면 보통 문단의 모양을 쓴다.
        let para = styles
            .para_shape(own.para_shape)
            .map_or(out.para_shape, |_| own.para_shape);
        let char = styles
            .char_shape(own.char_shape)
            .map_or(out.shape_at(0), |_| own.char_shape);
        out = Paragraph::new(para, StyleId(id as u32), char);
    }
    out
}

/// 조판을 정하는 컨트롤 하나
pub fn setting(kind: ControlKind, setting: Setting) -> Control {
    Control {
        kind,
        pair: None,
        source: None,
        lists: vec![],
        table: None,
        frame: None,
        object: None,
        setting: Some(setting),
    }
}

/// 크기와 자리를 갖는 개체인지 확인한다.
pub fn framed(context: &Context<'_>, address: &ObjectAddress) -> Result<Position, CommandError> {
    let at = context.object(address)?;
    let has_frame = context.draft.control(&at).is_some_and(|own| own.frame.is_some());
    has_frame
        .then_some(at)
        .ok_or_else(|| bad_object(address, "크기와 자리가 있는 표, 그림, 도형, 수식이 아니다".into()))
}

/// 개체의 바로 뒤
pub fn after(at: &Position) -> Position {
    Position {
        path: at.path.clone(),
        offset: at.offset + 1,
    }
}

impl crate::edit::Draft {
    /// 목록 하나를 글과 함께 없앤다.
    fn drop_list(&mut self, at: &Position, list: usize) {
        let count = self.control(at).map_or(0, |own| own.lists.len());
        self.rearrange(at, |own| {
            own.lists.remove(list);
            let place = |old: usize| match old.cmp(&list) {
                std::cmp::Ordering::Equal => ListPlace::Gone,
                order => ListPlace::At {
                    list: old - usize::from(order.is_gt()),
                    after: 0,
                },
            };
            (0..count).map(place).collect()
        });
    }

    fn remove_captions(&mut self, at: &Position) {
        while let Some(list) = self
            .control(at)
            .and_then(|own| own.lists.iter().position(|list| list.role == ListRole::Caption))
        {
            self.drop_list(at, list);
        }
        self.edit_control(at, |own| {
            if let Some(frame) = &mut own.frame {
                frame.caption = None;
            }
        });
    }
}
