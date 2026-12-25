//! 글자 겹침, 덧말, 찾아보기의 컨트롤 머리(명세 표 149~151)와, 영역 태그의 갈래

use crate::{
    codes::Codes,
    docinfo,
    parameters::string,
    record::{u16_at, u32_at, units},
    track::Tracking,
};
use doocom_model::{
    mark::{Overlap, OverlapOutline, Ruby, RubyAlign, RubyPlace},
    paragraph::Setting,
    style::{CharShapeId, StyleId},
};

/// HWPX의 이름과 같은 차례다. 두 형식으로 저장한 문서에서 0, 1, 3, 4를 확인했다.
const OUTLINES: Codes<OverlapOutline> = Codes(&[
    (0, OverlapOutline::None),
    (1, OverlapOutline::Circle),
    (2, OverlapOutline::FilledCircle),
    (3, OverlapOutline::Rectangle),
    (4, OverlapOutline::FilledRectangle),
    (5, OverlapOutline::Triangle),
    (6, OverlapOutline::FilledTriangle),
    (7, OverlapOutline::Light),
    (8, OverlapOutline::Diamond),
    (9, OverlapOutline::FilledDiamond),
    (10, OverlapOutline::RoundedRectangle),
    (11, OverlapOutline::Recycle),
    (12, OverlapOutline::ThinRecycle),
    (13, OverlapOutline::ThickRecycle),
]);
/// 한글은 겹칠 글자의 수와 상관없이 글자 모양 열 개를 적는다.
const SHAPES: usize = 10;
const NO_SHAPE: u32 = u32::MAX;

const PLACES: Codes<RubyPlace> = Codes(&[(0, RubyPlace::Top), (1, RubyPlace::Bottom), (2, RubyPlace::Center)]);
const ALIGNS: Codes<RubyAlign> = Codes(&[
    (0, RubyAlign::Justify),
    (1, RubyAlign::Left),
    (2, RubyAlign::Right),
    (3, RubyAlign::Center),
    (4, RubyAlign::Distribute),
    (5, RubyAlign::DistributeSpace),
]);

/// 글자 수가 앞에 붙은 글과 그 뒤
fn text(data: &[u8]) -> Option<(String, &[u8])> {
    let end = 2 + 2 * usize::from(u16_at(data, 0)?);
    let own = String::from_utf16_lossy(&units(data.get(2..end)?));
    Some((own, &data[end..]))
}

/// 옛 판은 글만 적는다.
pub fn read_overlap(data: &[u8]) -> Option<Overlap> {
    let (text, rest) = text(data)?;
    let &[outline, size, overlapped, count, ref shapes @ ..] = rest else {
        return Some(Overlap {
            text,
            ..Overlap::default()
        });
    };
    let shapes = shapes.as_chunks::<4>().0.iter().take(count.into());
    let shape = |own: &[u8; 4]| Some(u32::from_le_bytes(*own)).filter(|own| *own != NO_SHAPE);
    let mut shapes: Vec<_> = shapes.map(|own| shape(own).map(CharShapeId)).collect();
    while shapes.pop_if(|last| last.is_none()).is_some() {}
    Some(Overlap {
        text,
        outline: OUTLINES.read(outline.into()).unwrap_or_default(),
        size: size.cast_signed(),
        spread: overlapped == 0,
        shapes,
    })
}

pub fn write_overlap(own: &Overlap) -> Vec<u8> {
    let mut out = string(&own.text);
    out.extend([
        OUTLINES.code(own.outline) as u8,
        own.size.cast_unsigned(),
        u8::from(!own.spread),
        SHAPES as u8,
    ]);
    let shapes = own.shapes.iter().map(|own| own.map_or(NO_SHAPE, |own| own.0));
    let shapes = shapes.chain(std::iter::repeat(NO_SHAPE)).take(SHAPES);
    out.extend(shapes.flat_map(u32::to_le_bytes));
    out
}

pub fn read_ruby(data: &[u8]) -> Option<Ruby> {
    let (body, rest) = text(data)?;
    let (above, rest) = text(rest)?;
    let word = |at: usize| u32_at(rest, at * 4).unwrap_or(0);
    Some(Ruby {
        text: body,
        above,
        place: PLACES.read(word(0)).unwrap_or_default(),
        size: word(1),
        option: word(2),
        style: StyleId(word(3)),
        align: ALIGNS.read(word(4)).unwrap_or_default(),
    })
}

pub fn write_ruby(own: &Ruby) -> Vec<u8> {
    let mut out = [string(&own.text), string(&own.above)].concat();
    for word in [
        PLACES.code(own.place),
        own.size,
        own.option,
        own.style.0,
        ALIGNS.code(own.align),
    ] {
        out.extend(word.to_le_bytes());
    }
    out
}

pub fn read_index(data: &[u8]) -> Option<(String, String)> {
    let (first, rest) = text(data)?;
    Some((first, text(rest).map_or(String::new(), |(second, _)| second)))
}

pub fn write_index(first: &str, second: &str) -> Vec<u8> {
    // 명세에는 뒤에 2바이트라고 하지만 한글은 4바이트를 적는다. 개발용 문서의 15개가 모두 그렇다.
    [string(first), string(second), vec![0; 4]].concat()
}

// 영역 태그의 앞 한 바이트가 갈래이고 나머지가 값이다. 명세에는 없고, 같은 문서의 HWPX와 견주어 알았다.
/// 글자 스타일이 있는 문단의 글 전체를 덮는다. 뜻이 없어 HWPX에는 아무것도 적히지 않는다. 427개 가운데 422개가 그렇다.
pub const WHOLE: u32 = 0;
const CHAR_STYLE: u32 = 1;
const HIGHLIGHT: u32 = 2;
const TRACKED: std::ops::RangeInclusive<u32> = 0x10..=0x13;
const VALUE: u32 = 0xFF_FFFF;

const TITLE_CODE: u16 = 8;
/// 글 속의 제목 차례 표시와 차례 숨기기의 이름
const LISTED: [u8; 4] = *b"titM";
const UNLISTED: [u8; 4] = *b"ngiM";

/// 여덟 단위로 적힌 제목 차례 표시
pub fn read_title(units: &[u16]) -> Option<Setting> {
    let name = [units.get(1)?.to_le_bytes(), units.get(2)?.to_le_bytes()].concat();
    let listed = name == LISTED;
    (listed || name == UNLISTED).then_some(Setting::TitleMark { listed })
}

pub fn title_units(listed: bool) -> Vec<u16> {
    let name = if listed { LISTED } else { UNLISTED };
    let name = units(&name);
    vec![TITLE_CODE, name[0], name[1], 0, 0, 0, 0, TITLE_CODE]
}

/// 영역 태그의 뜻. 모르는 갈래면 `None`이다.
pub fn read_range(tag: u32, covers_end: bool, tracking: &Tracking) -> Option<Setting> {
    let value = tag & VALUE;
    Some(match tag >> 24 {
        CHAR_STYLE => Setting::CharStyle(StyleId(value)),
        HIGHLIGHT => Setting::Highlight(docinfo::color(value)),
        kind if TRACKED.contains(&kind) => Setting::Tracked(tracking.get(kind, value, covers_end)?),
        _ => return None,
    })
}

/// `read_range`가 읽는 태그와, 문단 끝 표시까지 덮는지. 영역이 아닌 설정이면 `None`이다.
pub fn range_tag(setting: &Setting, tracking: &mut Tracking) -> Option<(u32, bool)> {
    Some(match setting {
        Setting::CharStyle(own) => (CHAR_STYLE << 24 | own.0 & VALUE, false),
        Setting::Highlight(color) => {
            let color = u32::from_le_bytes([color.red, color.green, color.blue, 0]);
            (HIGHLIGHT << 24 | color, false)
        }
        Setting::Tracked(own) => (tracking.tag(own), own.covers_break),
        _ => return None,
    })
}
