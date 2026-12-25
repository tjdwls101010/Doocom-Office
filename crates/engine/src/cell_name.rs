//! 표에서 한 칸이 무엇에 대한 칸인가. 찾은 곳의 목록과 화면을 읽어 주는 기능은 표를 눈으로 볼 수 없는 자리라, 몇 행 몇 열인지와 그 줄과 칸의 이름을 함께 말한다.

use doocom_model::{document::Document, position::ParagraphPath};
use serde::Serialize;

/// 칸의 자리(1부터)와, 첫 열과 첫 행에 적힌 이름. 이름의 칸 자신이거나 비어 있으면 없다.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CellName {
    pub row: usize,
    pub column: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column_name: Option<String>,
}

/// 이름으로 읽을 만큼만
const LONGEST: usize = 20;

impl CellName {
    /// 이 문단을 품은 가장 안쪽 표의 칸. 표의 밖이면 없다.
    pub fn of(document: &Document, path: &ParagraphPath) -> Option<CellName> {
        let mut around = std::iter::successors(path.owner(), |(owner, _)| owner.path.owner());
        around.find_map(|(owner, list)| {
            let paragraph = document.paragraph(&owner.path)?;
            let (_, control) = paragraph.controls().find(|(at, _)| *at == owner.offset)?;
            let table = control.table.as_deref()?;
            let own = table.cells.get(list)?;
            let name = |row: u16, column: u16| {
                let cell = table.cell_at(row, column).filter(|cell| *cell != list)?;
                let paragraphs = &control.lists.get(cell)?.paragraphs;
                let text: Vec<String> = paragraphs.iter().map(|own| own.plain_text()).collect();
                let text = text.join(" ").replace(['\u{FFFC}', '\n', '\t'], " ");
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let short: String = text.chars().take(LONGEST).collect();
                (!short.is_empty()).then_some(short)
            };
            Some(CellName {
                row: usize::from(own.row) + 1,
                column: usize::from(own.column) + 1,
                row_name: name(own.row, 0),
                column_name: name(0, own.column),
            })
        })
    }
}
