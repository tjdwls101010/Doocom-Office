//! 모양이 섞인 문단을 글로 적는 꼴과, 그 꼴의 글을 읽는 법. 읽는 것과 `text.rewrite`가 함께 쓴다.
//!
//! 문단에서 가장 많은 글자가 가진 모양은 그냥 적고, 나머지는 나온 차례로 번호를 매겨 `⟦1⟧굵은 글⟦/1⟧`처럼 감싼다. 글 사이에 놓인 표, 그림, 각주는 `⟦t1⟧`처럼 주소의 마지막 마디로 적는다. 글 속의 `⟦`는 둘을 잇달아 적는다.

use crate::{
    address::{Address, ObjectAddress},
    edit::{floats, is_character, is_visible},
    format::char::CharFormat,
    registry::CommandError,
    session::Session,
};
use doocom_model::{
    document::Document,
    paragraph::{LINE_BREAK, OBJECT, Paragraph, storable},
    position::{ParagraphPath, Position},
    shown::blanks,
    style::{CharShape, CharShapeId, Styles},
};
use std::{collections::HashMap, ops::Range};

const OPEN: char = '⟦';
const CLOSE: char = '⟧';
/// 새 문단이 시작하는 곳. 문단 안의 줄 나눔과 다르다.
pub(crate) const PARAGRAPH: u16 = 0x2029;

/// 새 글이 건드리지 않고 그 자리에 두는 것
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Anchor {
    pub range: Range<usize>,
    /// `t1`이나 `n2`
    pub name: String,
}

/// 문단 하나를 표식으로 적는 데 쓰는 것
pub(crate) struct Marks<'d> {
    styles: &'d Styles,
    own: &'d Paragraph,
    /// 표식 없이 적는 모양이 처음이고, 그 뒤로 1번부터다.
    pub looks: Vec<CharShapeId>,
    /// `looks`마다의 견줄 값
    formats: Vec<CharFormat>,
    pub anchors: Vec<Anchor>,
}

/// 표식을 푼 글의 한 토막. 앵커와 앵커 사이다.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Stretch {
    pub units: Vec<u16>,
    /// 글자마다 감싼 표식의 번호. 감싸지 않았으면 0이다.
    pub looks: Vec<usize>,
    /// 이 토막의 뒤에 놓인 앵커의 이름. 마지막 토막에는 없다.
    pub then: Option<String>,
}

pub(crate) struct Parsed {
    pub stretches: Vec<Stretch>,
    /// 모양의 표식을 하나라도 적었는가
    pub has_looks: bool,
}

impl Session {
    /// 문단의 글을 `text.rewrite`에 그대로 돌려줄 수 있는 꼴로. 모양이 섞였으면 표식으로 감싸고, 글 사이의 각주나 그림도 표식으로 적는다.
    pub fn marked_text(&self, at: &Address) -> Result<String, CommandError> {
        let bad = |reason: String| CommandError::BadAddress {
            address: at.to_string(),
            reason,
        };
        let path = at.resolve(self.document()).map_err(bad)?;
        let own = self.document().paragraph(&path);
        let own = own.ok_or_else(|| bad("없는 문단이다".into()))?;
        Ok(Marks::of(self.document(), &path, own).text())
    }
}

impl<'d> Marks<'d> {
    pub fn of(document: &'d Document, path: &ParagraphPath, own: &'d Paragraph) -> Marks<'d> {
        let anchors = anchors(document, path, own);
        let mut out = Marks {
            styles: &document.styles,
            own,
            looks: vec![],
            formats: vec![],
            anchors,
        };
        // 모양마다의 견줄 값과, 그 모양인 번호마다의 글자 수
        let mut groups: Vec<(CharFormat, Vec<(CharShapeId, usize)>)> = vec![];
        let mut known: HashMap<CharShapeId, (usize, usize)> = HashMap::new();
        for (at, id) in out.letters() {
            let (group, member) = *known.entry(id).or_insert_with(|| {
                let format = compared(&document.styles, id);
                let group = groups.iter().position(|(own, _)| *own == format).unwrap_or_else(|| {
                    groups.push((format, vec![]));
                    groups.len() - 1
                });
                groups[group].1.push((id, 0));
                (group, groups[group].1.len() - 1)
            });
            // 빈칸만의 모양은 보이지 않는다. 표식으로 적으면 글이 어수선해질 뿐이다.
            groups[group].1[member].1 += usize::from(!is_space(own.units()[at]));
        }
        let size = |own: &[(CharShapeId, usize)]| own.iter().map(|(_, count)| *count).sum::<usize>();
        groups.retain(|(_, own)| size(own) > 0);
        let most = groups.iter().map(|(_, own)| size(own)).max();
        if let Some(base) = groups.iter().position(|(_, own)| Some(size(own)) == most) {
            groups[..=base].rotate_right(1);
        }
        for (format, own) in groups {
            // 새 글자는 이 모양을 받는다. 몇 글자만 가진 자간이 번지지 않게 가장 많은 것을 고른다.
            let most = own.iter().rev().max_by_key(|(_, count)| *count);
            out.looks.extend(most.map(|(id, _)| *id));
            out.formats.push(format);
        }
        if out.looks.is_empty() {
            let id = own.shape_at(own.len());
            out.looks.push(id);
            out.formats.push(compared(&document.styles, id));
        }
        out
    }

    /// 모양의 번호. 빈칸만의 모양처럼 번호가 없는 것도 있다.
    pub fn look_of(&self, id: CharShapeId) -> Option<usize> {
        let known = self.looks.iter().position(|own| *own == id);
        known.or_else(|| {
            let own = compared(self.styles, id);
            self.formats.iter().position(|format| *format == own)
        })
    }

    /// 앵커가 아닌 글자들의 자리와 모양
    pub(crate) fn letters(&self) -> impl Iterator<Item = (usize, CharShapeId)> + '_ {
        let ends = 0..=self.anchors.len();
        ends.flat_map(|nth| self.letters_of(nth))
            .map(|at| (at, self.own.shape_at(at)))
    }

    /// `nth`번째 앵커의 앞에 놓인 토막에서 글자들의 자리. 책갈피처럼 보이지 않는 것은 빠진다.
    pub fn letters_of(&self, nth: usize) -> Vec<usize> {
        let range = self.stretch(nth);
        range.filter(|at| self.own.units()[*at] != OBJECT).collect()
    }

    /// `nth`번째 앵커의 앞에 놓인 토막
    pub fn stretch(&self, nth: usize) -> Range<usize> {
        let start = nth
            .checked_sub(1)
            .map_or(self.own.text_start(), |own| self.anchors[own].range.end);
        start..self.anchors.get(nth).map_or(self.own.len(), |own| own.range.start)
    }

    /// 글자마다 그것을 감싼 표식의 번호. 감싸지 않았으면 0이다. 번호가 없는 모양(빈칸)은 앞 글자를 잇는다.
    pub fn written(&self) -> Vec<(usize, usize)> {
        let mut last: Option<(CharShapeId, usize)> = None;
        let own = self.letters().map(|(at, id)| {
            let look = match last {
                Some((known, look)) if known == id => look,
                _ => self.look_of(id).or(last.map(|(_, look)| look)).unwrap_or(0),
            };
            last = Some((id, look));
            (at, look)
        });
        own.collect()
    }

    /// 표식으로 적은 글
    pub fn text(&self) -> String {
        let mut out: Vec<u16> = vec![];
        let put = |out: &mut Vec<u16>, text: String| out.extend(text.encode_utf16());
        let mut now = 0;
        let mut letters = self.written().into_iter().peekable();
        for nth in 0..=self.anchors.len() {
            let end = self.stretch(nth).end;
            while let Some((at, look)) = letters.next_if(|(at, _)| *at < end) {
                if look != now {
                    if now > 0 {
                        put(&mut out, format!("{OPEN}/{now}{CLOSE}"));
                    }
                    if look > 0 {
                        put(&mut out, format!("{OPEN}{look}{CLOSE}"));
                    }
                    now = look;
                }
                match self.own.units()[at] {
                    LINE_BREAK => out.push(0x2028),
                    unit if unit == OPEN as u16 => out.extend([unit, unit]),
                    unit => out.push(unit),
                }
            }
            if let Some(own) = self.anchors.get(nth) {
                put(&mut out, format!("{OPEN}{}{CLOSE}", own.name));
            }
        }
        if now > 0 {
            put(&mut out, format!("{OPEN}/{now}{CLOSE}"));
        }
        String::from_utf16_lossy(&out)
    }

    /// 있는 표식들. 틀린 표식에 답할 때 쓴다.
    fn known(&self) -> String {
        let looks = (1..self.looks.len()).map(|own| format!("{OPEN}{own}{CLOSE}…{OPEN}/{own}{CLOSE}"));
        let anchors = self.anchors.iter().map(|own| format!("{OPEN}{}{CLOSE}", own.name));
        let own: Vec<_> = looks.chain(anchors).collect();
        match own.is_empty() {
            true => "없음".into(),
            false => own.join(", "),
        }
    }

    /// 표식으로 적은 글을 푼다. 앵커는 문단에 있는 것이 그 차례대로 모두 있어야 한다.
    pub fn parse(&self, text: &str) -> Result<Parsed, String> {
        let text = text.replace("\r\n", "\n").replace(['\r', '\u{2029}'], "\n");
        let text = storable(&text);
        let (mut stretches, mut last) = (vec![], Stretch::default());
        let mut has_looks = false;
        let mut open: Vec<usize> = vec![];
        let mut rest = &text[..];
        let mut unit = [0; 2];
        while let Some(letter) = rest.chars().next() {
            rest = &rest[letter.len_utf8()..];
            let letter = match letter {
                OPEN if rest.starts_with(OPEN) => {
                    rest = &rest[OPEN.len_utf8()..];
                    OPEN
                }
                OPEN => {
                    let unknown = |name: &str| {
                        format!(
                            "`{OPEN}{name}{CLOSE}`라는 표식은 이 문단에 없다. 있는 표식: {}. 글 속의 `{OPEN}`는 `{OPEN}{OPEN}`로 적는다",
                            self.known()
                        )
                    };
                    let (name, after) = rest
                        .split_once(CLOSE)
                        .ok_or_else(|| unknown(&rest.chars().take(8).collect::<String>()))?;
                    rest = after;
                    if self.anchors.iter().any(|own| own.name == name) {
                        last.then = Some(name.to_owned());
                        stretches.push(std::mem::take(&mut last));
                        continue;
                    }
                    let look = |name: &str| name.parse().ok().filter(|own| (1..self.looks.len()).contains(own));
                    has_looks = true;
                    match name.strip_prefix('/') {
                        Some(name) => {
                            let own = look(name).ok_or_else(|| unknown(name))?;
                            if open.pop() != Some(own) {
                                return Err(format!(
                                    "`{OPEN}/{own}{CLOSE}`에 맞는 여는 표식이 없다. 연 차례의 거꾸로 닫는다"
                                ));
                            }
                        }
                        None => open.push(look(name).ok_or_else(|| unknown(name))?),
                    }
                    continue;
                }
                '\n' => '\u{2029}',
                '\u{2028}' => char::from(LINE_BREAK as u8),
                letter => letter,
            };
            for own in letter.encode_utf16(&mut unit) {
                last.units.push(*own);
                last.looks.push(open.last().copied().unwrap_or(0));
            }
        }
        if let Some(own) = open.last() {
            return Err(format!(
                "`{OPEN}{own}{CLOSE}`을 닫지 않았다. 끝에 `{OPEN}/{own}{CLOSE}`을 적는다"
            ));
        }
        stretches.push(last);
        let given: Vec<&str> = stretches.iter().filter_map(|own| own.then.as_deref()).collect();
        let anchors: Vec<&str> = self.anchors.iter().map(|own| &own.name[..]).collect();
        if given != anchors {
            let names: Vec<_> = anchors.iter().map(|own| format!("`{OPEN}{own}{CLOSE}`")).collect();
            return Err(format!(
                "이 문단의 글 사이에 놓인 것은 새 글에도 그 차례대로 한 번씩 있어야 한다: {}. 지우려면 먼저 `object.delete`를, 누름틀을 채우려면 `field.fill`을 부른다",
                names.join(", ")
            ));
        }
        Ok(Parsed { stretches, has_looks })
    }
}

/// 두 글자의 모양이 같은지 견줄 값. 명령으로 적을 수 있는 이름으로 견준다: 파일에는 같은 글꼴이 다른 번호로 여러 번 있기도 하다.
///
/// 자간과 장평은 뺀다. 공문서에서는 줄을 맞추려고 낱말마다 조금씩 바꾸므로, 그것까지 표식으로 적으면 문장이 잘게 갈라져 읽을 수 없다. 말하지 않아도 고치지 않은 글자는 제 자간을 지킨다.
pub(crate) fn compared(styles: &Styles, id: CharShapeId) -> CharFormat {
    CharFormat {
        spacing: None,
        ratio: None,
        ..CharFormat::of(&shape(styles, id), styles)
    }
}

pub(crate) fn shape(styles: &Styles, id: CharShapeId) -> CharShape {
    styles.char_shape(id).cloned().unwrap_or_default()
}

pub(crate) fn is_space(unit: u16) -> bool {
    char::from_u32(unit.into()).is_some_and(char::is_whitespace)
}

/// 글 사이에 보이게 놓인 것들. 떠 있는 표와 그림은 달린 자리가 보이지 않으므로 책갈피처럼 말없이 남긴다. 채우지 않은 누름틀은 안내문까지 하나로 본다.
fn anchors(document: &Document, path: &ParagraphPath, own: &Paragraph) -> Vec<Anchor> {
    let blanks = blanks(own);
    let mut out: Vec<Anchor> = vec![];
    let (mut fields, mut others) = (0, 0);
    let count = |own: &mut usize| {
        *own += 1;
        *own
    };
    for (at, control) in own.controls().filter(|(at, _)| *at >= own.text_start()) {
        if let Some(blank) = blanks.iter().find(|own| own.begin == at) {
            let name = format!("f{}", count(&mut fields));
            out.push(Anchor {
                range: blank.begin..blank.end + 1,
                name,
            });
            continue;
        }
        let inside = out.last().is_some_and(|own| own.range.contains(&at));
        if inside || floats(control) || !(is_visible(control) || is_character(control)) {
            continue;
        }
        let address = ObjectAddress::of(
            document,
            &Position {
                path: path.clone(),
                offset: at,
            },
        );
        let name = address.map(|own| own.to_string());
        let name = name
            .as_deref()
            .and_then(|own| own.rsplit('/').next())
            .map(str::to_owned);
        out.push(Anchor {
            range: at..at + 1,
            name: name.unwrap_or_else(|| format!("c{}", count(&mut others))),
        });
    }
    out
}
