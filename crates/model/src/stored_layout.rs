use crate::{
    document::Document,
    position::{ParagraphPath, Position},
    source_token::SourceToken,
    step::{Moved, Side, Step},
};
use doocom_geom::unit::HwpUnit;
use std::{collections::HashMap, sync::Arc};

/// 줄 하나의 배치. 어울림 개체 옆에서는 한 줄이 여럿으로 나뉘기도 한다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Line {
    /// 이 줄이 시작하는 글자 자리(문단의 UTF-16 단위)
    pub start: usize,
    /// 단의 위쪽 끝에서 줄의 위쪽 끝까지
    pub top: HwpUnit,
    pub height: HwpUnit,
    pub text_height: HwpUnit,
    /// 줄의 위쪽 끝에서 기준선까지
    pub baseline: HwpUnit,
    /// 줄 아래에 두는 간격
    pub spacing: HwpUnit,
    /// 단의 왼쪽 끝에서 줄의 왼쪽 끝까지
    pub left: HwpUnit,
    pub width: HwpUnit,
    /// 한글이 줄마다 적는 표시. 두 파일 형식이 같은 비트를 쓴다.
    pub flags: u32,
}

/// 파일에 저장돼 있던 줄 배치와, 그 배치가 유효한 입력
///
/// 저장된 줄은 "입력이 같을 때만 유효한 캐시"다. 무엇이 같아야 하는지는 `layout`이 정하고, 여기에는 비교할 처음 상태를 함께 둔다.
#[derive(Clone, Debug, Default)]
pub struct StoredLayout {
    pub opened: Document,
    pub lines: HashMap<SourceToken, Arc<[Line]>>,
}

/// 저장할 때 파일에 적을 줄 배치
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettledLayout {
    pub lines: HashMap<ParagraphPath, Arc<[Line]>>,
}

impl SettledLayout {
    /// 문단의 `at`에 폭이 없는 것 하나를 끼웠다. 그 뒤에서 시작하는 줄과, 그 뒤의 컨트롤 안에 든 문단의 길을 하나씩 민다.
    pub fn shift(&mut self, paragraph: &ParagraphPath, at: usize) {
        let step = Step::Text {
            path: paragraph.clone(),
            at,
            removed: 0,
            inserted: 1,
        };
        let moved = |(path, mut lines): (ParagraphPath, Arc<[Line]>)| {
            if path == *paragraph {
                // 첫 줄은 끼운 것까지 품는다.
                let later = lines.iter().any(|line| line.start > 0 && line.start >= at);
                if later {
                    let own = Arc::make_mut(&mut lines).iter_mut();
                    own.filter(|line| line.start > 0 && line.start >= at)
                        .for_each(|line| line.start += 1);
                }
                return (path, lines);
            }
            match step.map(&Position { path, offset: 0 }, Side::After) {
                Moved::To(own) | Moved::Deleted(own) => (own.path, lines),
            }
        };
        self.lines = std::mem::take(&mut self.lines).into_iter().map(moved).collect();
    }
}
