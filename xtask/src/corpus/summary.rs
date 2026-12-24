use super::{
    Scored,
    engine::{Answer, Edit},
    score::Score,
};
use serde::Serialize;
use std::{collections::BTreeMap, fmt::Write};

/// 맞은 수와 분모. 열지 못한 문서도 분모에 들어간다.
#[derive(Default, Serialize)]
pub struct Ratio {
    right: usize,
    total: usize,
}

impl Ratio {
    fn add(&mut self, right: usize, total: usize) {
        self.right += right;
        self.total += total;
    }

    fn show(&self) -> String {
        if self.total == 0 {
            return "-".into();
        }
        format!(
            "{}/{} ({:.1}%)",
            self.right,
            self.total,
            100.0 * self.right as f64 / self.total as f64
        )
    }
}

#[derive(Default, Serialize)]
pub struct Layouts {
    failed: usize,
    pages_equal: Ratio,
    /// 정답이 5쪽 이상인 문서만
    pages_equal_long: Ratio,
    text_pages: Ratio,
    lines: Ratio,
}

#[derive(Default, Serialize)]
pub struct Edits {
    failed: usize,
    lines_same: Ratio,
    pages_unchanged: Ratio,
    save_failed: usize,
    saved_pages_kept: Ratio,
    saved_content_same: Ratio,
    /// 문서마다 구한 95번째 백분위의 가운데 값과 가장 느린 값
    insert_p95_median_ms: Option<f64>,
    insert_p95_worst_ms: Option<f64>,
}

#[derive(Default, Serialize)]
pub struct Group {
    group: String,
    documents: usize,
    layout: Layouts,
    stripped: Layouts,
    edit: Edits,
}

pub fn summarize(scored: &[Scored]) -> Vec<Group> {
    let mut groups: BTreeMap<&str, Vec<&Scored>> = BTreeMap::new();
    for document in scored {
        groups.entry(&document.group).or_default().push(document);
    }
    groups
        .into_iter()
        .map(|(name, documents)| Group {
            group: name.to_owned(),
            documents: documents.len(),
            layout: layouts(documents.iter().map(|d| (*d, &d.layout))),
            stripped: layouts(documents.iter().filter_map(|d| Some((*d, d.stripped.as_ref()?)))),
            edit: edits(documents.iter().filter_map(|d| d.edit.as_ref())),
        })
        .collect()
}

fn layouts<'a>(answers: impl Iterator<Item = (&'a Scored, &'a Answer<Score>)>) -> Layouts {
    let mut out = Layouts::default();
    for (document, answer) in answers {
        let score = answer.done();
        out.failed += usize::from(score.is_none());
        let equal = usize::from(score.is_some_and(|s| s.pages_equal));
        out.pages_equal.add(equal, 1);
        if document.pdf_pages >= 5 {
            out.pages_equal_long.add(equal, 1);
        }
        match score {
            None => {
                out.text_pages.add(0, document.pdf_text_pages);
                out.lines.add(0, document.pdf_lines);
            }
            Some(s) => {
                out.text_pages.add(s.text_pages_right, s.text_pages_total);
                out.lines.add(s.lines_right, s.lines_pdf.max(s.lines_engine));
            }
        }
    }
    out
}

fn edits<'a>(answers: impl Iterator<Item = &'a Answer<Edit>>) -> Edits {
    let mut out = Edits::default();
    let mut slow = vec![];
    for answer in answers {
        let Some(edit) = answer.done() else {
            // 무엇도 지키지 못한 한 번의 시도로 센다.
            out.failed += 1;
            for gate in [
                &mut out.lines_same,
                &mut out.pages_unchanged,
                &mut out.saved_pages_kept,
                &mut out.saved_content_same,
            ] {
                gate.add(0, 1);
            }
            continue;
        };
        out.lines_same.add(edit.lines_same, edit.tested);
        out.pages_unchanged.add(edit.tested - edit.pages_changed, edit.tested);
        let save = edit.save.done();
        out.save_failed += usize::from(save.is_none());
        out.saved_pages_kept
            .add(usize::from(save.is_some_and(|s| s.pages_before == s.pages_after)), 1);
        out.saved_content_same
            .add(usize::from(save.is_some_and(|s| s.content_same)), 1);
        slow.extend(percentile(&edit.insert_ms, 0.95));
    }
    out.insert_p95_median_ms = percentile(&slow, 0.5);
    out.insert_p95_worst_ms = percentile(&slow, 1.0);
    out
}

fn percentile(values: &[f64], at: f64) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted.get((sorted.len().checked_sub(1)? as f64 * at) as usize).copied()
}

/// 표의 줄 이름과, 그 줄에 적을 값을 고르는 함수
type Row = (&'static str, fn(&Layouts) -> &Ratio);

pub fn table(groups: &[Group]) -> String {
    let mut out = String::new();
    for g in groups {
        let _ = writeln!(out, "## {} ({}개)\n", g.group, g.documents);
        let _ = writeln!(out, "| 조판 | 저장 줄 그대로 | 저장 줄 지움 |\n|---|---|---|");
        let _ = writeln!(out, "| 열기 실패 | {} | {} |", g.layout.failed, g.stripped.failed);
        let rows: [Row; 4] = [
            ("쪽수 일치", |l| &l.pages_equal),
            ("쪽수 일치(5쪽 이상)", |l| &l.pages_equal_long),
            ("쪽별 글자 일치", |l| &l.text_pages),
            ("줄 끝 일치", |l| &l.lines),
        ];
        for (name, pick) in rows {
            let _ = writeln!(
                out,
                "| {name} | {} | {} |",
                pick(&g.layout).show(),
                pick(&g.stripped).show()
            );
        }
        let e = &g.edit;
        if e.lines_same.total + e.saved_pages_kept.total + e.failed + e.save_failed > 0 {
            let ms = |value: Option<f64>| value.map_or("-".into(), |ms| format!("{ms:.1}ms"));
            let _ = writeln!(out, "\n| 편집 | |\n|---|---|");
            let _ = writeln!(out, "| 실패 / 저장 실패 | {} / {} |", e.failed, e.save_failed);
            let _ = writeln!(out, "| 헛편집 뒤 줄바꿈 유지 | {} |", e.lines_same.show());
            let _ = writeln!(out, "| 헛편집 뒤 쪽수 유지 | {} |", e.pages_unchanged.show());
            let _ = writeln!(out, "| 저장 후 쪽수 유지 | {} |", e.saved_pages_kept.show());
            let _ = writeln!(out, "| 저장 후 내용 개수 유지 | {} |", e.saved_content_same.show());
            let _ = writeln!(
                out,
                "| 글자 입력 p95 가운데 / 최악 | {} / {} |",
                ms(e.insert_p95_median_ms),
                ms(e.insert_p95_worst_ms)
            );
        }
        out.push('\n');
    }
    out
}
