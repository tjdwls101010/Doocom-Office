//! 저장한 파일의 어긋남을 원본과 견주는 법을 손으로 만든 예로 본다.

#![allow(clippy::unwrap_used)]

#[path = "../src/roundtrip/rules.rs"]
mod rules;

use doocom_model::validate::Finding;
use rules::{Added, Broken, CONTENT, by_rule, converted, grown};
use std::collections::BTreeSet;

/// 문서의 내용과 상관없이 쓰는 쪽이 늘 새로 만드는 것에 대한 규칙. 원본이 어겼어도 형식을 바꾼 결과가 어길 까닭이 되지 않는다.
const PACKAGE: [&str; 18] = [
    "파트 목록",
    "파일 인식 정보의 길이",
    "구역의 수",
    "구역 스트림의 이름",
    "암호 문서의 난수",
    "필수 파트",
    "파트의 이름",
    "mimetype의 자리",
    "mimetype의 압축",
    "mimetype의 내용",
    "뿌리 파일",
    "구역 파트의 이름",
    "목차의 항목",
    "목차에 있는 파트",
    "읽는 차례",
    "XML 선언",
    "뿌리 요소",
    "이름 공간",
];

/// 규칙마다 어긋난 곳의 수로 만든 결과
fn broken(counts: &[(&'static str, usize)]) -> Broken {
    let finding = |rule, at| Finding {
        place: format!("{at}번째"),
        rule,
        detail: format!("까닭 {at}"),
    };
    by_rule(
        counts
            .iter()
            .flat_map(|(rule, count)| (0..*count).map(move |at| finding(*rule, at)))
            .collect(),
    )
}

fn names(added: Added) -> Vec<&'static str> {
    added.into_iter().map(|(rule, _)| rule).collect()
}

#[test]
fn 이미_어긴_규칙도_어긋난_곳이_늘면_말한다() {
    let original = broken(&[("줄 정보", 2)]);
    assert_eq!(names(grown(&original, &broken(&[("줄 정보", 2)]), false)), [""; 0]);
    assert_eq!(names(grown(&original, &broken(&[("줄 정보", 1)]), false)), [""; 0]);
    let added = grown(&original, &broken(&[("줄 정보", 3)]), false);
    // 원본에 없던 셋째 것을 예로 든다.
    assert_eq!(added, [("줄 정보", "2곳에서 3곳. 2번째: 까닭 2".to_owned())]);
    let added = grown(&original, &broken(&[("줄 정보", 2), ("필드의 끝", 1)]), false);
    assert_eq!(names(added), ["필드의 끝"]);
}

#[test]
fn 문단을_나눈_저장은_어긋난_문단_하나만_더_허락한다() {
    let split = |rule, before, after| names(grown(&broken(&[(rule, before)]), &broken(&[(rule, after)]), true));
    assert_eq!(split("문단이 가리키는 모양", 1, 2), [""; 0]);
    assert_eq!(split("문단이 가리키는 모양", 1, 3), ["문단이 가리키는 모양"]);
    assert_eq!(split("문단이 가리키는 모양", 0, 1), ["문단이 가리키는 모양"]);
    assert_eq!(split("표를 덮는 칸", 1, 2), ["표를 덮는 칸"], "문단의 규칙이 아니다");
}

#[test]
fn 형식을_바꾼_결과는_원본이_어긴_내용의_규칙만_뺀다() {
    let saved = broken(&[("문단이 가리키는 모양", 1), ("표를 덮는 칸", 1)]);
    let both = ["문단이 가리키는 모양", "표를 덮는 칸"];
    let from = |rule| names(converted(&broken(&[(rule, 1)]), &saved));
    assert_eq!(names(converted(&broken(&[]), &saved)), both);
    assert_eq!(from("mimetype의 자리"), both);
    assert_eq!(from("가리키는 스타일"), ["표를 덮는 칸"]);
    assert_eq!(from("칸의 자식"), ["문단이 가리키는 모양"]);
    // hwp에서 hwpx로 바꿀 때도 같다.
    let saved = broken(&[("가리키는 테두리", 1), ("필수 파트", 1)]);
    let original = broken(&[("표가 가리키는 테두리", 1), ("구역의 수", 1)]);
    assert_eq!(names(converted(&original, &saved)), ["필수 파트"]);
}

/// 규칙을 더하면 꾸러미의 것인지 내용의 것인지도 정해야 한다. 이름은 docs/validate.md의 두 표에서 읽는다.
#[test]
fn 문서의_모든_규칙이_한_번씩_나뉘어_있다() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/validate.md")).unwrap();
    let listed = |format: &str| -> BTreeSet<String> {
        let from = text.split_once(&format!("\n## {format} 규칙 ")).unwrap().1;
        let table = from.split("\n## ").next().unwrap();
        let rows = table.lines().filter(|line| line.starts_with("| ")).skip(1);
        rows.map(|line| line.split('|').nth(1).unwrap().trim().to_owned())
            .collect()
    };
    let (hwp, hwpx) = (listed("hwp"), listed("hwpx"));
    for (documented, own) in [
        (&hwp, CONTENT.iter().flat_map(|(hwp, _)| *hwp).collect::<Vec<_>>()),
        (&hwpx, CONTENT.iter().flat_map(|(_, hwpx)| *hwpx).collect()),
    ] {
        let unique: BTreeSet<String> = own.iter().map(|rule| (**rule).to_owned()).collect();
        assert_eq!(unique.len(), own.len(), "두 번 적힌 규칙이 있다");
        let package = documented
            .iter()
            .filter(|rule| PACKAGE.contains(&rule.as_str()))
            .cloned();
        assert!(unique.iter().all(|rule| !PACKAGE.contains(&rule.as_str())));
        assert_eq!(&unique.into_iter().chain(package).collect::<BTreeSet<_>>(), documented);
    }
    assert!(PACKAGE.iter().all(|rule| hwp.contains(*rule) || hwpx.contains(*rule)));
}
