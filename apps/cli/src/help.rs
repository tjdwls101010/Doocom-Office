//! 도움말의 글. `--help` 하나만 읽고 그 명령을 부를 수 있어야 하므로, 바뀔 수 있는 값은 코드에서 만든다.

use doocom_engine::{FileFormat, Part, Script, Session, commands};
use doocom_fonts::Fonts;

pub const MAP: &str = "\
있는 문서를 고칠 때: inspect로 요약과 rev를 받고 → inspect --part로 고칠 곳의 주소를 찾고 → commands로 명령의 인자를 보고 → run으로 실행하고 → render로 모습을 확인한다.
새 문서를 만들 때: run --help의 예에서 시작해 run --new로 만든다.

출력은 언제나 표준 출력의 JSON 하나다. 실패하면 {\"error\": {\"kind\", \"message\"}}이고 종료 코드가 이유를 나눈다.
0 성공 · 1 실행 실패 · 2 인자가 틀림 · 3 저장을 거부함(이미 있는 파일, 밖에서 바뀐 파일, 잃는 것이 있음, 배포용 문서) · 4 암호가 필요하거나 틀림";

const ADDRESS: &str = "\
주소: s1/p12는 첫 구역의 12번째 문단, s1/p12@5는 그 문단의 다섯 글자 뒤다. 글자 자리만 0부터 UTF-16 단위로 세고 나머지는 1부터 센다. 모든 출력과 명령이 같은 꼴을 쓴다.

s1/p12/t1은 그 문단에 든 첫 표이고, s1/p12/t1/r2c3/p1은 그 표의 2행 3열 칸의 첫 문단이다. 행과 열은 화면에 보이는 대로이고, 합친 칸은 덮는 자리 어디로 불러도 된다. 표는 t, 그림·글상자·도형은 o, 수식은 e, 각주·미주는 n, 머리말·꼬리말은 h, 바탕쪽은 m, 글을 품은 다른 것은 x다. 글상자의 글은 s1/p12/o1/p1, 캡션은 s1/p12/t1/caption/p1, 묶인 도형의 둘째 글상자는 s1/p12/o1/b2/p1, 첫 구역의 둘째 바탕쪽은 s1/p1/m1/b2/p1이다.";

pub fn inspect() -> String {
    let parts: Vec<String> = Part::ALL
        .into_iter()
        .map(|part| format!("  {}  {}", part.name(), part.describes()))
        .collect();
    format!(
        "{ADDRESS}

--part에 쓸 수 있는 것:
{}

--part 없이 부르면 요약이다: 형식, rev, 쪽·구역·문단의 수, 개체의 수, 쓰인 스타일, 경고, 다음에 볼 것. rev는 이 파일 내용의 해시이고 run의 스크립트에 그대로 적는다.

--at, --pages, --query를 함께 주면 모두 맞는 것만 나온다. total은 그렇게 찾은 것의 수이고, next가 null이 아니면 뒤가 더 있다. 같은 명령에 --cursor로 next의 값을 붙이면 이어진다.

글은 글자 자리와 맞게 적는다. 표·그림·구역 정보 같은 것은 U+FFFC 한 글자, 문단 안의 줄 나눔은 U+2028이다. 첫 문단의 글은 보통 U+FFFC 뒤에서 시작한다.

예: doocom inspect 보고서.hwpx --query 예산
    doocom inspect 양식.hwp --part tables --at s1/p3/t1",
        parts.join("\n")
    )
}

/// 도움말의 예. 시험이 그대로 실행한다.
const NEW: &str = r##"{"ops": [
  {"do": "text.insert", "as": "글", "with": {"at": "s1/p1", "text": "분기 보고\n매출이 늘었다.\n\n"}},
  {"do": "style.apply", "with": {"from": "$글/p1", "to": "$글/p1", "style": "개요 1"}},
  {"do": "table.create", "as": "표", "with": {"at": "$글/p3", "rows": 2, "columns": 2, "text": [["항목", "금액"], ["매출", ""]], "header": true}},
  {"do": "text.insert", "with": {"at": "$표/r2c2/p1", "text": "120"}},
  {"do": "cell.format", "with": {"table": "$표", "cells": "r1c1:r1c2", "set": {"fill": "#EEEEEE"}}},
  {"do": "picture.insert", "as": "그림", "with": {"at": "$글/p4", "file": "로고.png", "width": "40mm"}}
]}"##;

const EDIT: &str = r##"{"rev": "inspect가 준 rev", "ops": [
  {"do": "text.replace", "with": {"find": {"text": "2024년"}, "replace": "2025년", "from": "s1/p2", "to": "s1/p2"}},
  {"do": "text.insert", "with": {"at": "s1/p4/t1/r2c2/p1", "text": "홍길동"}}
]}"##;

pub fn run() -> String {
    let schema = schemars::schema_for!(Script);
    let schema = serde_json::to_string_pretty(&schema).unwrap_or_default();
    let blank = Fonts::installed().map(|fonts| Session::new(FileFormat::Hwpx, fonts).styles());
    let styles: Vec<String> = blank.into_iter().flatten().map(|own| own.name).collect();
    let known: Vec<String> = commands().iter().map(|c| format!("  {}  {}", c.id, c.title)).collect();
    format!(
        "{ADDRESS}

주소는 모두 문서를 연 시점의 것이다. 앞 명령이 문단을 늘리거나 줄여도 다시 계산하지 말고 inspect가 준 주소를 그대로 쓴다. 앞 명령이 지운 문단이나 표를 가리키면 전체가 실패한다. 문단의 글을 통째로 바꾸려면 text.delete로 그 문단의 글을 지우고 같은 주소에 text.insert로 넣는다. 글만 지운 문단은 남아 있다.

앞 명령이 만든 것: 명령에 \"as\": \"이름\"을 적으면 뒤 명령이 주소 자리에 $이름을 쓴다. 이름에는 글자, 숫자, _, -를 쓰고 한 스크립트에서 한 번만 붙인다.
  표·그림·도형·각주·머리말을 넣는 명령의 이름은 그 개체다. $표는 표 자체, $표/r2c3/p1은 그 2행 3열 칸의 첫 문단, $각주/p1은 각주의 첫 문단이다.
  text.로 시작하는 명령의 이름은 글이 들어간 문단들이다. $글/p1(줄여서 $글)은 넣은 글의 첫 줄이 든 문단이고, 줄바꿈마다 $글/p2, $글/p3으로 이어진다. $글/p2@5처럼 글자 자리도 적는다.
  이름 뒤의 주소는 그것을 만든 때의 것이다. 그 뒤에 줄을 끼웠어도 다시 계산하지 않는다.

스타일은 이름으로 적는다. 새 문서에 있는 스타일: {}. 있는 문서의 것은 inspect --part styles에 있다. 개요 스타일은 앞에 번호(1. 가.)를 저절로 매기므로 글에는 번호를 적지 않는다. 그림의 상대 경로는 스크립트 파일이 있는 폴더에서 찾고, 표준 입력으로 준 스크립트면 지금 폴더에서 찾는다.

새 문서(--new)는 A4 한 쪽이고 빈 문단 s1/p1 하나뿐이다. rev는 적지 않는다.
{NEW}

있는 문서에는 rev가 반드시 있어야 한다.
{EDIT}

결과: saved(저장한 파일), rev(저장한 파일의 새 rev), pages_before와 pages_after(쪽수), changed(바뀐 문단)와 changed_tables(바뀐 표)와 names(이름마다 만든 것)의 저장한 파일에서의 주소, substituted_fonts(이 컴퓨터에 없어 다른 것으로 그린 글꼴), save(원본에서 지킨 것, 다시 쓴 것, 지운 것, 잃은 것), unknown(이 결과로는 알 수 없는 것). 이어서 또 고치려면 새 rev와 저장한 파일에서의 주소를 쓴다.

쓸 수 있는 명령 (인자의 뜻과 예는 doocom commands 이름):
{}

스크립트의 스키마:
{schema}",
        styles.join(", "),
        known.join("\n")
    )
}

pub const RENDER: &str = "\
결과: pages(문서의 쪽수), rendered(만든 그림마다의 page와 file).

예: doocom render 보고서.hwpx --pages 1-3 --out 그림";

pub const CONVERT: &str = "\
OUT의 확장자가 형식을 정한다. 옮기지 못하는 것이 있으면 만들지 않고 무엇인지 알려 준다. 그래도 되면 --allow-loss를 붙인다. md와 txt는 글과 표만 담으므로 글자의 꾸밈은 말없이 빠지고, 그림이나 도형은 옮기지 못하는 것으로 알린다. 암호 문서를 hwp나 hwpx로 바꾸면 같은 암호가 걸리고, pdf·md·txt에는 암호가 걸리지 않는다. 배포용 문서는 거절한다.

결과: saved(만든 파일), lost(옮기지 못한 것. pdf에는 없다), rev(hwp와 hwpx일 때), pages(pdf일 때), note(알아 둘 것이 있을 때).

예: doocom convert 보고서.hwp 보고서.pdf";
