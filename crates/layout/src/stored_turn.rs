//! 저장된 줄의 자리에서 쪽이 바뀌는 곳을 읽는다. 놓는 쪽도 이 규칙으로 되읽어, 저장하고 다시 열어도 쪽이 같게 한다.

use crate::content::Item;
use doocom_geom::unit::HwpUnit;
use doocom_model::stored_layout::Line;

/// 규칙 "쪽 되돌림": 저장된 두 줄 사이에서 쪽이 바뀌는가. 파일에는 쪽이 어디서 바뀌는지 적혀 있지 않아 줄의 자리로 안다.
///
/// 위로 돌아가면 새 쪽이다. 높이가 같을 때는 대개 이어진 줄이다. 간격이 없어 겹친 줄, 쪽 끝에서 넘치는 빈 문단이 앞줄과 같은 자리에 적히고, 한 문단의 줄은 그림 양옆으로 나뉘기도 한다. 둘 다 쪽의 맨 위에 있거나, 뒤가 개체를 거느린 다른 문단이면 새 쪽이다.
pub(crate) fn turns_page(above: &Line, below: &Line, ours: HwpUnit, follows: Follows) -> bool {
    let at_top = below.top == HwpUnit::ZERO;
    let level_turn = match follows {
        Follows::Line => at_top && !is_beside(above, below),
        // 위 간격은 쪽의 맨 위에서도 남으므로 거기까지가 맨 위다.
        Follows::Paragraph { before } => below.top <= before,
        Follows::ParagraphWithObject => true,
    };
    below.top < above.top || below.top == above.top && ours > HwpUnit::ZERO && level_turn
}

/// 줄이 앞줄과 어떤 사이인가
#[derive(Clone, Copy)]
pub(crate) enum Follows {
    /// 같은 문단
    Line,
    /// 다른 문단. `before`는 그 문단의 위 간격이다.
    Paragraph { before: HwpUnit },
    /// 표나 그림을 거느린 다른 문단
    ParagraphWithObject,
}

impl Follows {
    pub fn of(item: &Item) -> Self {
        let mut controls = item.paragraph.controls();
        if controls.any(|(_, control)| control.kind.is_object()) {
            Follows::ParagraphWithObject
        } else {
            Follows::Paragraph {
                before: item.rules.before,
            }
        }
    }
}

/// 앞줄이 끝나는 곳보다 오른쪽에 놓인 줄인가. 왼쪽 끝만 견주면 들여 쓴 문단을 옆에 놓인 것으로 잘못 알고, 너비가 0으로 적힌 줄은 끝나는 곳이 곧 왼쪽 끝이다.
pub(crate) fn is_beside(above: &Line, below: &Line) -> bool {
    below.left > above.left && below.left >= above.left + above.width
}
