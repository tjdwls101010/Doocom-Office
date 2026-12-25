//! 저장한 것을 다시 읽은 문서가 저장하려던 문서와 같은가. 쓰는 쪽의 잘못이 사용자의 파일에 닿기 전에 저장을 멈추게 한다.

use crate::{
    document::Document,
    object::{Object, Shape, ShapeKind},
    paragraph::{Breaks, Control, ControlKind, Inline, Paragraph, has_inline},
    position::{ParagraphPath, Position},
    save::{SaveReport, place},
    style::ResourceId,
};
use std::{borrow::Cow, collections::HashSet, sync::Arc};

/// 견줄 문서 하나
pub struct Compared<'a> {
    pub document: &'a Document,
    /// 그림 목록의 차례대로, 내용을 가리는 값. 내용을 모르면 `None`이다.
    pub contents: Vec<Option<String>>,
}

/// 원본에 고친 것만 써 넣은 문서가 저장하려던 문서와 같은 뜻인가. 다르면 무엇이 다른지 말한다. `marks_starts`는 구역과 단이 바뀐다는 표시가 형식에 따로 있는가다.
pub fn compare_edited(
    saved: &Compared,
    expected: &Compared,
    report: &SaveReport,
    marks_starts: bool,
) -> Result<(), String> {
    let mut contents = saved.contents.iter().zip(&expected.contents);
    let changed = contents.position(|(saved, expected)| expected.is_some() && saved != expected);
    let (saved, expected) = (saved.document, expected.document);
    let own = |document: &Document| -> Vec<usize> { document.sections.iter().map(|s| s.paragraphs.len()).collect() };
    let count = |document: &Document| document.every_paragraph().count();
    if own(saved) != own(expected) || count(saved) != count(expected) {
        return Err("구역이나 문단의 수가 다르다".into());
    }
    if saved.protection != expected.protection {
        return Err("암호가 다르게 걸렸다".into());
    }
    if saved.information != expected.information {
        return Err("문서 정보가 다르다".into());
    }
    if saved.resources.as_slice().len() != expected.resources.as_slice().len() {
        return Err("그림의 수가 다르다".into());
    }
    if let Some(at) = changed {
        return Err(format!("{}번 그림의 내용이 다르다", at + 1));
    }
    let breaks = |own: &Paragraph| Breaks {
        section: marks_starts && own.breaks.section,
        columns: marks_starts && own.breaks.columns,
        ..own.breaks
    };
    for ((_, saved), (path, expected)) in saved.every_paragraph().zip(expected.every_paragraph()) {
        let saved = &*without_added_definition(saved, expected, &path);
        // 문단의 스타일을 잃는 것은 보고가 이미 말했고 사용자가 허락했다. 그 문단도 다른 것은 모두 같아야 한다.
        let is_told = || {
            let own = format!("{}: 스타일 번호", place(&path));
            report.lost.iter().any(|lost| lost.starts_with(&own))
        };
        let same_style = saved.style == expected.style || is_told();
        if !same_meaning(saved, expected) || !same_style || breaks(saved) != breaks(expected) {
            return Err(format!("{}의 내용이 다르다", place(&path)));
        }
    }
    Ok(())
}

/// 구역 정의가 없던 문서의 구역 설정을 바꾸면 쓰는 쪽이 첫 문단에 정의를 놓는다. 그것을 뺀, 저장된 문단
fn without_added_definition<'a>(
    saved: &'a Paragraph,
    expected: &Paragraph,
    path: &ParagraphPath,
) -> Cow<'a, Paragraph> {
    let defines = |own: &Paragraph| own.controls().any(|(_, own)| own.kind == ControlKind::SectionStart);
    if !(path.is_body() && path.index() == 0 && defines(saved) && !defines(expected)) {
        return Cow::Borrowed(saved);
    }
    let mut own = without(saved, |kind| kind == ControlKind::SectionStart).into_owned();
    // 정의를 놓은 문단에는 거기서 나눈다는 표시도 함께 적힌다.
    (own.breaks.section, own.breaks.columns) = (expected.breaks.section, expected.breaks.columns);
    Cow::Owned(own)
}

/// 처음부터 새로 쓴 문서가 저장하려던 문서와 같은 글인가. 표와 개체의 속은 형식 crate가 쓰면서 견주어 잃은 것으로 알리므로, 여기서는 글과 모양과 그림이 제자리에 있는지만 본다. 잃은 것이 있다고 보고에 나온 문단은 글만 견준다.
pub fn compare_rewritten(saved: &Compared, expected: &Compared, report: &SaveReport) -> Result<(), String> {
    if saved.document.protection != expected.document.protection {
        return Err("암호가 다르게 걸렸다".into());
    }
    let (own, wanted) = (&saved.document.sections, &expected.document.sections);
    if own.len() != wanted.len() {
        return Err("구역의 수가 다르다".into());
    }
    if report.lost.is_empty() && saved.document.setup != expected.document.setup {
        return Err("문서 전체의 설정이 다르다".into());
    }
    let told = report.lost.iter().any(|own| own.contains("채우기와 글머리표"));
    if !told && !same_images(&saved.in_styles(), &expected.in_styles()) {
        return Err("채우기나 글머리표의 그림이 다르다".into());
    }
    let rewritten = Rewritten {
        saved,
        expected,
        told: report.lost.iter().filter_map(|own| told_place(own)).collect(),
    };
    for (index, (own, wanted)) in own.iter().zip(wanted).enumerate() {
        let name = format!("구역 {}", index + 1);
        let path = |at| ParagraphPath::body(index, at);
        rewritten.list(&own.paragraphs, &wanted.paragraphs, &name, &path)?;
    }
    Ok(())
}

/// 보고의 한 줄이 말하는 문단의 자리. 문서 전체의 것이면 `None`이다.
fn told_place(lost: &str) -> Option<&str> {
    let (own, _) = lost.split_once(": ")?;
    let control = own.rsplit_once("의 ").filter(|(_, nth)| nth.ends_with("번째 컨트롤"));
    Some(control.map_or(own, |(paragraph, _)| paragraph))
}

struct Rewritten<'a> {
    saved: &'a Compared<'a>,
    expected: &'a Compared<'a>,
    told: HashSet<&'a str>,
}

impl Rewritten<'_> {
    fn list(
        &self,
        saved: &[Arc<Paragraph>],
        expected: &[Arc<Paragraph>],
        name: &str,
        path: &dyn Fn(usize) -> ParagraphPath,
    ) -> Result<(), String> {
        if saved.len() != expected.len() {
            return Err(format!("{name}의 문단의 수가 다르다"));
        }
        let mut pairs = saved.iter().zip(expected).enumerate();
        pairs.try_for_each(|(at, (saved, expected))| self.paragraph(saved, expected, &path(at)))
    }

    fn paragraph(&self, saved: &Paragraph, expected: &Paragraph, path: &ParagraphPath) -> Result<(), String> {
        let is_told = !self.told.is_empty() && self.told.contains(&place(path)[..]);
        if is_told {
            if saved.plain_text() != expected.plain_text() {
                return Err(format!("{}의 글이 다르다", place(path)));
            }
        } else {
            // 구역의 첫 문단에 구역 정의나 단 설정이 없으면 새로 쓰면서 놓는다.
            let is_added = |kind: ControlKind| {
                kind == ControlKind::Mark
                    || path.is_body()
                        && path.index() == 0
                        && matches!(kind, ControlKind::SectionStart | ControlKind::Columns)
            };
            let (a, b) = (without(saved, is_added), without(expected, is_added));
            // 구역과 단이 바뀐다는 표시는 hwp에만 따로 있다. hwpx는 구역 정의와 단 설정이 그 뜻이다.
            let shapes = |own: &Paragraph| (own.para_shape, own.style, own.breaks.page, own.breaks.column);
            if a.units() != b.units() || a.shapes() != b.shapes() || shapes(&a) != shapes(&b) {
                return Err(format!("{}의 내용이 다르다", place(path)));
            }
            if !same_images(&self.saved.in_paragraph(saved), &self.expected.in_paragraph(expected)) {
                return Err(format!("{}의 그림이 다르다", place(path)));
            }
        }
        let lists = |own: &Paragraph| own.controls().map(|(_, own)| own.lists.len()).sum::<usize>();
        if lists(saved) != lists(expected) {
            // 컨트롤이 빠졌으면 안의 글도 어느 것이 어느 것인지 알 수 없다.
            return match is_told {
                true => Ok(()),
                false => Err(format!("{} 안의 글의 수가 다르다", place(path))),
            };
        }
        // 새로 쓰면서 첫 문단의 앞에 놓은 정의만큼 밀린 자리로 보고에 적혀 있다.
        let definitions = |own: &Paragraph| {
            let own = own.controls();
            own.filter(|(_, own)| matches!(own.kind, ControlKind::SectionStart | ControlKind::Columns))
                .count()
        };
        let is_first = path.is_body() && path.index() == 0;
        let added = if is_first {
            definitions(saved).saturating_sub(definitions(expected))
        } else {
            0
        };
        let mut inside = saved.controls().flat_map(|(_, own)| &own.lists);
        for (offset, control) in expected.controls() {
            let offset = offset + added;
            let at = Position {
                path: path.clone(),
                offset,
            };
            for ((list, wanted), own) in control.lists.iter().enumerate().zip(&mut inside) {
                let name = format!("{} 안의 {}번째 글", place(path), list + 1);
                let path = |index| ParagraphPath::inside(&at, list, index);
                self.list(&own.paragraphs, &wanted.paragraphs, &name, &path)?;
            }
        }
        Ok(())
    }
}

/// 그림을 가리키는 자리 하나
enum Shown<'a> {
    Image(Option<&'a str>),
    /// 견주지 않는 자리
    Skipped,
}

impl Compared<'_> {
    fn content(&self, id: ResourceId) -> Option<&str> {
        self.contents.get((id.0 as usize).checked_sub(1)?)?.as_deref()
    }

    /// 문단에 놓인 개체들이 가리키는 그림과 OLE 개체. 안의 글에 든 것은 뺀다.
    fn in_paragraph(&self, paragraph: &Paragraph) -> Vec<Shown<'_>> {
        fn add<'a>(own: &'a Compared, shape: &Shape, out: &mut Vec<Shown<'a>>) {
            out.push(Shown::Image(
                shape.fill.image.and_then(|fill| own.content(fill.image.resource)),
            ));
            match &shape.kind {
                ShapeKind::Picture(picture) => out.push(Shown::Image(
                    picture.image.and_then(|image| own.content(image.resource)),
                )),
                // hwp에는 차트의 자료가 저장소 안에 들어가 저장소의 내용이 달라진다.
                ShapeKind::Embedded(own) if own.chart.is_some() => out.push(Shown::Skipped),
                ShapeKind::Embedded(object) => {
                    out.push(Shown::Image(object.resource.and_then(|id| own.content(id))));
                }
                ShapeKind::Group(children) => children.iter().for_each(|child| add(own, child, out)),
                _ => {}
            }
        }
        let mut out = vec![];
        for (_, control) in paragraph.controls() {
            if let Some(Object::Shape(shape)) = control.object.as_deref() {
                add(self, shape, &mut out);
            }
        }
        out
    }

    fn in_styles(&self) -> Vec<Shown<'_>> {
        let styles = &self.document.styles;
        let fills = styles.border_fills.as_slice().iter();
        let fills = fills.map(|own| own.fill.image.map(|fill| fill.image));
        let bullets = styles.bullets.as_slice().iter().map(|own| own.image);
        // 새로 쓴 문서의 끝에는 보이지 않는 테두리가 더 있을 수 있어서, 있는 것만 차례로 견준다.
        let images = fills.chain(bullets).flatten();
        let contents = images.filter_map(|image| self.content(image.resource));
        contents.map(|own| Shown::Image(Some(own))).collect()
    }
}

/// 저장하려던 것의 내용을 아는 자리마다 같은 그림이 있는가
fn same_images(saved: &[Shown], expected: &[Shown]) -> bool {
    let same = |(saved, expected): (&Shown, &Shown)| match (saved, expected) {
        (_, Shown::Skipped | Shown::Image(None)) => true,
        (Shown::Image(saved), Shown::Image(expected)) => saved == expected,
        (Shown::Skipped, _) => false,
    };
    saved.len() == expected.len() && saved.iter().zip(expected).all(same)
}

/// 안에 든 글은 몇 개씩인지만 본다. 그 글의 뜻과 스타일과 나누는 표시는 `compare_edited`가 문단마다 견준다.
fn same_meaning(a: &Paragraph, b: &Paragraph) -> bool {
    let (a, b) = (without_marks(a), without_marks(b));
    let same = |(a, b): (&Inline, &Inline)| match (a, b) {
        // 저장한 것을 다시 읽으면 이름표는 새로 붙는다.
        (Inline::Control(a), Inline::Control(b)) => {
            let lists = |control: &Control| -> Vec<_> {
                let lists = control.lists.iter();
                lists.map(|list| (list.role, list.paragraphs.len())).collect()
            };
            a.kind == b.kind && a.table == b.table && lists(a) == lists(b)
        }
        (Inline::Tab(a), Inline::Tab(b)) => (a.width, a.leader, a.kind) == (b.width, b.leader, b.kind),
        _ => false,
    };
    a.units() == b.units()
        && a.shapes() == b.shapes()
        && a.inlines().len() == b.inlines().len()
        && a.inlines().iter().zip(b.inlines()).all(same)
        && a.para_shape == b.para_shape
}

/// 형광펜처럼 폭 없는 표시를 뺀 문단. hwp는 표시한 영역을 문단마다 따로 적어서, 영역 가운데서 문단을 나누면 한 쌍이던 표시가 두 쌍이 된다. 영역이 사라지지 않았는지는 표시를 아는 `hwp5`와 `hwpx`가 저장한 결과에서 센다.
fn without_marks(paragraph: &Paragraph) -> Cow<'_, Paragraph> {
    without(paragraph, |kind| kind == ControlKind::Mark)
}

fn without(paragraph: &Paragraph, is_left_out: impl Fn(ControlKind) -> bool) -> Cow<'_, Paragraph> {
    let is_mark = |inline: &Inline| matches!(inline, Inline::Control(c) if is_left_out(c.kind));
    if !paragraph.inlines().iter().any(is_mark) {
        return Cow::Borrowed(paragraph);
    }
    let places = (0..paragraph.len()).filter(|at| has_inline(paragraph.units()[*at]));
    let marks = places.zip(paragraph.inlines()).filter(|(_, inline)| is_mark(inline));
    let marks: Vec<usize> = marks.map(|(at, _)| at).collect();
    let mut plain = paragraph.clone();
    marks.into_iter().rev().for_each(|at| plain.remove(at..at + 1));
    Cow::Owned(plain)
}
