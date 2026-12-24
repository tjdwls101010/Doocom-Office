//! 파일 하나가 한글이 늘 지키는 구조 규칙을 지키는지 본 결과. 규칙은 형식 crate에 있고 목록은 docs/validate.md에 있다.

use std::collections::BTreeMap;

/// 규칙에 어긋난 곳 하나
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// 사람이 찾아갈 수 있는 자리. "구역 1의 레코드 12"처럼 적는다.
    pub place: String,
    pub rule: &'static str,
    pub detail: String,
}

/// 어긋난 것을 모은다.
#[derive(Debug, Default)]
pub struct Findings(pub Vec<Finding>);

impl Findings {
    /// `ok`가 아니면 적는다. 설명은 그때만 만든다. 지켜졌는지를 돌려준다.
    pub fn check(&mut self, ok: bool, rule: &'static str, place: &str, detail: impl FnOnce() -> String) -> bool {
        if !ok {
            self.0.push(Finding {
                place: place.to_owned(),
                rule,
                detail: detail(),
            });
        }
        ok
    }
}

/// 파일에 적힌 칸 하나의 자리와 합친 크기
#[derive(Clone, Copy, Debug)]
pub struct CellPlace {
    pub row: usize,
    pub column: usize,
    pub row_span: usize,
    pub column_span: usize,
}

/// 칸들이 줄과 열의 순서대로 놓여 표를 빈틈도 겹침도 없이 덮지 않으면 그 까닭
pub fn tiling_problem(rows: usize, columns: usize, cells: &[CellPlace]) -> Option<String> {
    if rows == 0 || columns == 0 {
        return Some(format!("{rows}×{columns} 표에는 줄이나 열이 없다"));
    }
    // 이어진 열의 첫 열마다, 그 끝과 그 열들을 덮은 마지막 칸이 끝나는 줄. 파일에 적힌 크기가 아니라 칸의 수만큼만 자란다.
    let mut filled: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
    let mut area = 0;
    let mut before = None;
    for cell in cells {
        let CellPlace {
            row,
            column,
            row_span,
            column_span,
        } = *cell;
        let name = format!("{row}줄 {column}열의 칸({row_span}×{column_span})");
        if row_span == 0 || column_span == 0 {
            return Some(format!("{name}이 비었다"));
        }
        let bottom = row.checked_add(row_span).filter(|bottom| *bottom <= rows);
        let right = column.checked_add(column_span).filter(|right| *right <= columns);
        let (Some(bottom), Some(right)) = (bottom, right) else {
            return Some(format!("{name}이 {rows}×{columns} 표를 벗어난다"));
        };
        if before.is_some_and(|before| before >= (row, column)) {
            return Some(format!("{name}이 차례에 맞지 않는다"));
        }
        before = Some((row, column));
        let left = filled.range(..column).next_back().filter(|(_, (end, _))| *end > column);
        let first = left.map_or(column, |(start, _)| *start);
        let under: Vec<_> = filled.range(first..right).map(|(start, own)| (*start, *own)).collect();
        if under.iter().any(|(_, (_, filled_to))| *filled_to > row) {
            return Some(format!("{name}이 다른 칸과 겹친다"));
        }
        // 양옆으로 비어져 나온 열은 그대로 남는다.
        for (start, (end, filled_to)) in under {
            filled.remove(&start);
            if start < column {
                filled.insert(start, (column, filled_to));
            }
            if end > right {
                filled.insert(right, (end, filled_to));
            }
        }
        filled.insert(column, (right, bottom));
        area += row_span as u128 * column_span as u128;
    }
    (area != rows as u128 * columns as u128).then(|| format!("{rows}×{columns} 표에서 {area}자리만 덮었다"))
}
