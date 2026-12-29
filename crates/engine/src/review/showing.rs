//! 따로 저장한 두 파일을 견줄 때, 보이지 않는 차이를 뺀다. hwp와 hwpx는 같은 문서도 다르게 적는다: hwpx에는 구역과 단을 여기서 새로 시작한다는 표시가 없고, 아무것도 그리지 않는 쪽 테두리를 적는다. 한 프로그램 안의 지난 문서와 견줄 때는 쓰지 않는다. 거기서 달라진 것은 사람이 한 일이다.

use super::{Change, Review, style_name};
use crate::settings::{SettingKey, draws_nothing, masters};
use doocom_model::{
    document::{Document, Section},
    object::{Object, Placing, Shape, ShapeKind},
    paragraph::{Control, ControlKind, Inline, Paragraph},
    section_setup::PageBorder,
    source_token::SourceToken,
    style::{BorderFillId, CharShape, Styles},
};
use std::{collections::HashMap, hash::Hash, sync::Arc};

impl Review {
    /// 눈에 보이지 않는 차이를 빼고 그 수를 준다. `from`은 견주는 파일의 문서이고 `styles`는 두 문서의 모양을 모두 담은 표다. 문단의 번호는 모두 이 표의 것이다.
    ///
    /// `pictures`는 지금 문서의 그림마다 내용이 같은 첫 그림의 자리다. 같은 그림이 두 번 들었으면 어느 번호로 가리켜도 같은 그림이다.
    pub(super) fn drop_unseen(&mut self, from: &Document, styles: &Styles, pictures: &[usize]) -> usize {
        let to = self.after.clone();
        let plain = Plain::of(styles, pictures);
        let mut count = 0;
        self.entries.retain(|own| {
            let (Change::Edited { was, .. }, Some(now)) = (&own.change, to.paragraph(&own.at)) else {
                return true;
            };
            let is_seen = plain.seen(&was.own, &was.styles) != plain.seen(now, &to.styles);
            // 원본의 이름표만 다른 것은 사람이 보기에 처음부터 차이가 아니다.
            count += usize::from(!is_seen && (was.own.breaks != now.breaks || was.own.units() != now.units()));
            is_seen
        });
        let settings = self.settings.len();
        self.settings.retain(|own| match &own.key {
            // 만든 사람과 때는 종이에 나오지 않는다.
            SettingKey::Information => false,
            SettingKey::Section(at) => match (from.sections.get(own.section), to.sections.get(*at)) {
                (Some(a), Some(b)) => {
                    !works_alike((a, from), (b, &to)) || masters(from, own.section) != masters(&to, *at)
                }
                _ => true,
            },
            _ => true,
        });
        count + settings - self.settings.len()
    }
}

/// 뜻이 같은 모양이면 같은 번호를 주는 표. 아무것도 그리지 않는 테두리는 없는 것과 같다.
struct Plain {
    chars: Vec<usize>,
    paras: Vec<usize>,
    borders: Vec<Option<usize>>,
    pictures: Vec<usize>,
}

/// 문단에서 사람이 보는 것
#[derive(PartialEq)]
struct Seen {
    text: Vec<u16>,
    para: usize,
    style: Option<String>,
    breaks: (bool, bool),
    /// 글자 모양이 이어지는 길이와 번호
    chars: Vec<(usize, usize)>,
    things: Vec<Thing>,
    /// 형광펜과 글자 스타일이 덮는 글
    marks: Vec<(usize, usize, String)>,
}

/// 글자 사이에 놓인 것
#[derive(PartialEq)]
enum Thing {
    Tab(u8, u8),
    Control(Box<Control>, Vec<Option<usize>>, Vec<Vec<Seen>>),
}

/// 같은 것마다 처음 나온 자리
pub(super) fn firsts<T: Hash + Eq>(all: impl IntoIterator<Item = T>) -> Vec<usize> {
    let mut seen = HashMap::new();
    let own = all.into_iter().enumerate();
    own.map(|(at, own)| *seen.entry(own).or_insert(at)).collect()
}

impl Plain {
    fn of(styles: &Styles, pictures: &[usize]) -> Plain {
        let fills = styles.border_fills.as_slice();
        let borders: Vec<Option<usize>> = firsts(fills)
            .into_iter()
            .map(|at| (!draws_nothing(&fills[at])).then_some(at))
            .collect();
        let border = |id: Option<BorderFillId>| {
            let at = (id?.0 as usize).checked_sub(1)?;
            let first = (*borders.get(at)?)?;
            Some(BorderFillId(first as u32 + 1))
        };
        let chars = styles.char_shapes.iter().map(|own| CharShape {
            border_fill: border(own.border_fill),
            ..own.clone()
        });
        let paras = styles.para_shapes.iter().map(|own| {
            let mut own = own.clone();
            own.border.fill = border(own.border.fill);
            own
        });
        Plain {
            chars: firsts(chars),
            paras: firsts(paras),
            borders,
            pictures: pictures.to_vec(),
        }
    }

    fn border(&self, id: Option<BorderFillId>) -> Option<usize> {
        *self.borders.get((id?.0 as usize).checked_sub(1)?)?
    }

    /// 보이는 것만 남긴 문단. `named`는 스타일의 이름을 볼 표다.
    fn seen(&self, own: &Paragraph, named: &Styles) -> Seen {
        let mut bare = own.clone();
        let all: Vec<(usize, Arc<Control>)> = own.controls().map(|(at, own)| (at, own.clone())).collect();
        // 형광펜과 글자 스타일의 짝은 덮는 글로 본다. 글을 하나도 덮지 않은 짝과, 한자리에 모인 것들의 차례는 보이지 않는다.
        let hidden: Vec<usize> = all
            .iter()
            .filter(|(_, own)| matches!(own.kind, ControlKind::Mark | ControlKind::SectionStart))
            .map(|(at, _)| *at)
            .collect();
        let place = |at: usize| at - hidden.partition_point(|own| *own < at);
        let mut open: HashMap<Option<SourceToken>, (usize, String)> = HashMap::new();
        let mut marks: Vec<(usize, usize, String)> = vec![];
        for (at, own) in all.iter().filter(|(_, own)| own.kind == ControlKind::Mark) {
            match open.remove(&own.pair) {
                Some((start, told)) => marks.push((start, place(*at), told)),
                None => _ = open.insert(own.pair, (place(*at), format!("{:?}", own.setting))),
            }
        }
        // 다른 문단에서 시작했거나 끝나는 것
        marks.extend(open.into_values().map(|(at, told)| (at, usize::MAX, told)));
        marks.retain(|(start, end, _)| start < end);
        marks.sort_unstable();
        // 같은 것이 이어지면 하나로 적기도 하고 나누어 적기도 한다.
        marks.dedup_by(|next, last| {
            let joins = last.1 == next.0 && last.2 == next.2;
            if joins {
                last.1 = next.1;
            }
            joins
        });
        for at in hidden.iter().rev() {
            bare.remove(*at..at + 1);
        }
        let mut chars: Vec<(usize, usize)> = vec![];
        for (range, id) in bare.shapes_in(0..bare.len()) {
            let own = self.chars.get(id.0 as usize).copied().unwrap_or(usize::MAX);
            match chars.last_mut().filter(|(_, last)| *last == own) {
                Some((length, _)) => *length += range.len(),
                None => chars.push((range.len(), own)),
            }
        }
        let things = bare.inlines().iter().map(|own| match own {
            // 탭의 폭은 조판의 결과다.
            Inline::Tab(own) => Thing::Tab(own.leader, own.kind),
            Inline::Control(own) => self.thing(own, named),
        });
        Seen {
            text: bare.units().to_vec(),
            para: self
                .paras
                .get(bare.para_shape.0 as usize)
                .copied()
                .unwrap_or(usize::MAX),
            style: style_name(&bare, named),
            breaks: (bare.breaks.page, bare.breaks.column),
            chars,
            things: things.collect(),
            marks,
        }
    }

    fn thing(&self, own: &Control, named: &Styles) -> Thing {
        let mut bare = own.clone();
        // 원본의 어느 조각인지는 파일마다 다르다.
        (bare.source, bare.pair) = (None, None);
        crate::clip::pictures(&mut bare, &mut |id| {
            let first = (id.0 as usize).checked_sub(1).and_then(|at| self.pictures.get(at));
            id.0 = first.map_or(id.0, |at| *at as u32 + 1);
        });
        let lists = std::mem::take(&mut bare.lists);
        let lists = lists
            .iter()
            .map(|own| own.paragraphs.iter().map(|own| self.seen(own, named)).collect());
        if let Some(Object::Shape(own)) = bare.object.as_deref_mut() {
            forget_details(own);
        }
        if let Some(own) = bare.frame.as_deref_mut().filter(|own| own.as_character) {
            // 글자처럼 놓이면 쓰이지 않는 값들이다.
            (own.wrap, own.flow, own.z_order) = Default::default();
            (own.horizontal, own.vertical, own.allow_overlap) = Default::default();
        }
        // 대체 텍스트는 종이에 나오지 않는다.
        if let Some(own) = bare.frame.as_deref_mut() {
            own.description.clear();
        }
        let mut borders = vec![];
        if let Some(own) = bare.table.as_deref_mut() {
            borders.push(self.border(own.border_fill.take()));
            borders.extend(own.cells.iter_mut().map(|own| self.border(own.border_fill.take())));
            borders.extend(own.zones.iter_mut().map(|own| self.border(own.border_fill.take())));
        }
        Thing::Control(Box::new(bare), borders, lists.collect())
    }
}

/// 도형에서 적는 법만 다른 것을 지운다.
fn forget_details(own: &mut Shape) {
    // 번호는 연결선이 도형을 가리킬 때만 쓴다.
    own.id = 0;
    // 몇 단계로 나누어 적었든 합친 것이 같으면 같은 자리다.
    if let Some(whole) = Placing::new(own.placing.whole(), vec![]) {
        own.placing = whole;
    }
    match &mut own.kind {
        ShapeKind::Group(all) => all.iter_mut().for_each(forget_details),
        ShapeKind::Picture(own) => {
            // 원본 전체를 보이는 것은 자르지 않은 것이다.
            let is_whole = own.crop.zip(own.source).is_some_and(|(crop, source)| {
                (crop.left.0, crop.top.0) == (0, 0) && (crop.right, crop.bottom) == (source.width, source.height)
            });
            if is_whole {
                own.crop = None;
            }
        }
        _ => {}
    }
}

/// 두 구역의 설정이 하는 일이 같은가. 테두리와 번호는 문서마다의 표에 있다.
fn works_alike((a, from): (&Section, &Document), (b, to): (&Section, &Document)) -> bool {
    let borders = |own: &Section, styles: &Styles| {
        let all = [own.setup.borders.every, own.setup.borders.even, own.setup.borders.odd];
        all.map(|own| {
            let own = own?;
            let fill = styles.border_fills.get(own.border_fill?.0)?;
            (!draws_nothing(fill)).then(|| {
                (
                    fill.clone(),
                    PageBorder {
                        border_fill: None,
                        ..own
                    },
                )
            })
        })
    };
    let rest = |own: &Section, document: &Document| {
        let mut setup = own.setup;
        setup.borders = Default::default();
        // 첫 구역의 쪽 번호는 적지 않아도 1부터다.
        let is_first = document
            .sections
            .first()
            .is_some_and(|first| std::ptr::eq(&**first, own));
        if is_first && setup.start_numbers.page == Some(1) {
            setup.start_numbers.page = None;
        }
        setup
    };
    let outline = |own: &Section, styles: &Styles| own.outline.and_then(|id| styles.numberings.get(id.0).cloned());
    rest(a, from) == rest(b, to)
        && borders(a, &from.styles) == borders(b, &to.styles)
        && outline(a, &from.styles) == outline(b, &to.styles)
}
