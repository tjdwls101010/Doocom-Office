use crate::{document::Document, position::ParagraphPath, source_token::SourceToken};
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
    /// 이 문단과 그 안에 든 모든 글의 줄을 잊는다. 문단 앞에 무엇을 끼우면 안의 글을 부르는 길까지 밀려, 남겨 두면 다른 글의 줄이 된다. 한글은 줄이 없는 문단을 다시 조판한다.
    pub fn forget(&mut self, paragraph: &ParagraphPath) {
        self.lines.retain(|path, _| {
            let mut outer = Some(path.clone());
            while let Some(own) = outer {
                if own == *paragraph {
                    return false;
                }
                outer = own.owner().map(|(at, _)| at.path);
            }
            true
        });
    }
}
