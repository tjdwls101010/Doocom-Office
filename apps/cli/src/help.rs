//! 도움말의 글. `--help` 하나만 읽고 그 명령을 부를 수 있어야 하므로, 바뀔 수 있는 값은 코드에서 만든다.

use crate::output;
use doocom_engine::{FileFormat, Part, Session, commands};
use doocom_fonts::Fonts;

pub const MAP: &str = "\
있는 문서를 고칠 때: inspect로 요약과 rev를 받고 → inspect --part로 고칠 곳의 주소를 찾고 → commands로 명령의 인자를 보고 → run으로 실행하고 → render로 모습을 확인한다.
열 수 있는 것은 hwpx와 한글 5.0부터의 hwp다. 한글 3.x의 hwp는 열지 못하므로 한컴오피스에서 hwp나 hwpx로 다시 저장한 것을 준다.
새 문서를 만들 때: 보고서, 계획서, 공문, 회의록이면 run --new에 document.start 하나만 주어 템플릿을 깔고(고를 수 있는 것은 commands document.start), 그 파일을 읽어 다시 run으로 채운다. 그 밖에는 run --help의 예에서 시작해 run --new로 만든다.
사람이 두컴오피스에 열어 둔 문서면 inspect, run, render에 파일 대신 --open 이름을 준다. 저장하지 않은 지금 모습을 보고, 고친 것은 열린 창에 바로 들어가 확인할 곳으로 표시된다. 열린 문서의 파일을 직접 고치면 창이 모르고, 사람의 저장이 막힌다. 어떤 문서가 열려 있는지는 inspect --open이 알려 준다.

출력은 언제나 표준 출력의 JSON 하나다. 실패하면 {\"error\": {\"kind\", \"message\"}}이고(잃는 것이 있어 거부하면 lost도 있다) 종료 코드가 이유를 나눈다.
0 성공 · 1 실행 실패(파일을 열지 못함, 문서에 없는 주소나 필드, 명령이 할 수 없는 일) · 2 인자가 틀림(스크립트 안의 없는 명령, 틀린 인자, 없는 스타일도) · 3 저장을 거부함(열린 문서에 지금은 할 수 없는 일이면 kind가 refused다. 이미 있는 파일, 밖에서 바뀐 파일, 읽기 전용이거나 다른 프로그램이 저장하고 있는 파일, 잃는 것이 있음, 배포용 문서를 고치거나 바꾸려 함). kind가 saved-with-conflict면 저장은 됐고 그 순간 다른 프로그램도 저장한 것이다 · 4 암호가 필요하거나 틀림";

const ADDRESS: &str = "\
주소: s1/p12는 첫 구역의 12번째 문단, s1/p12@5는 그 문단의 다섯 글자 뒤다. 글자 자리만 0부터 UTF-16 단위로 세고 나머지는 1부터 센다. 모든 출력과 명령이 같은 꼴을 쓴다.

s1/p12/t1은 그 문단에 든 첫 표이고, s1/p12/t1/r2c3/p1은 그 표의 2행 3열 칸의 첫 문단이다. 행과 열은 화면에 보이는 대로이고, 합친 칸은 덮는 자리 어디로 불러도 된다. 표는 t, 그림·글상자·도형은 o, 수식은 e, 각주·미주는 n, 머리말·꼬리말은 h, 바탕쪽은 m, 글을 품은 다른 것은 x다. 글상자의 글은 s1/p12/o1/p1, 캡션은 s1/p12/t1/caption/p1, 묶인 도형의 둘째 글상자는 s1/p12/o1/b2/p1, 첫 구역의 둘째 바탕쪽은 s1/p1/m1/b2/p1이다.

주소를 적는 열쇠의 이름: at은 문단이나 글자 자리(칸과 필드는 그 첫 문단), from과 to는 범위의 두 끝, table은 표, object는 표까지 넣은 모든 개체, cells는 표 안의 칸들(r1c1:r2c3)이다. rows는 줄(행), columns는 칸(열)이고, 쪽 번호와 개체의 정렬에서 start와 end는 왼쪽(위)과 오른쪽(아래)이다.";

pub fn inspect() -> String {
    let parts: Vec<String> = Part::ALL
        .into_iter()
        .map(|part| format!("  {}  {}", part.name(), part.describes()))
        .collect();
    format!(
        "{ADDRESS}

--part에 쓸 수 있는 것:
{}

--part 없이 부르면 요약이다: format, rev, protection(암호나 배포용), pages, sections, paragraphs(본문의 문단 수), paragraphs_inside(표 칸·글상자·각주·머리말 안에 든 문단의 수. paragraphs에는 들지 않는다), characters(안에 든 것까지의 글자 수), objects(종류마다의 수. 종류의 이름은 --part objects의 kind와 같고 table, note, header_footer, field, form, bookmark도 든다), styles(쓰인 스타일), unfilled(템플릿에서 온 문서에 남은 것: count와 places는 아직 채우지 않은 안내 문장과 누름틀, samples는 보기로 넣은 줄이 남은 표와 보기로 넣은 차트. 다 채웠으면 없다), warnings, next(다음에 볼 것). rev는 이 파일 내용의 해시이고 run의 스크립트에 그대로 적는다.

--at, --pages, --query를 함께 주면 모두 맞는 것만 나온다. 부분마다 쓸 수 있는 것이 다르다. total은 그렇게 찾은 것의 수이고, next가 null이 아니면 뒤가 더 있다. 같은 명령에 --cursor로 next의 값을 붙이면 이어진다.

글은 글자 자리와 맞게 적는다. 표·그림·구역 정보 같은 것은 U+FFFC 한 글자, 문단 안의 줄 나눔은 U+2028이다. 구역의 첫 문단은 용지와 단의 설정이 앞에 있어 글이 @0이 아니라 U+FFFC들 뒤에서 시작한다.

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
    let blank = Fonts::installed().map(|fonts| Session::new(FileFormat::Hwpx, fonts));
    // 새 문서의 커서는 용지와 단의 설정 뒤, 글이 시작하는 자리에 있다.
    let start = blank.as_ref().map_or(0, |blank| blank.caret().offset);
    let styles: Vec<String> = blank.iter().flat_map(Session::styles).map(|own| own.name).collect();
    let mut areas: Vec<(&str, Vec<&str>)> = vec![];
    for (area, name) in commands().iter().filter_map(|own| own.id.split_once('.')) {
        match areas.iter_mut().find(|(known, _)| *known == area) {
            Some((_, names)) => names.push(name),
            None => areas.push((area, vec![name])),
        }
    }
    let areas: Vec<String> = areas
        .iter()
        .map(|(area, names)| format!("  {area}: {}", names.join(" ")))
        .collect();
    format!(
        "스크립트는 {{\"rev\": inspect가 준 값, \"ops\": [{{\"do\": 명령, \"as\": 만든 것에 붙일 이름, \"with\": {{인자}}}}, …]}}이다. as는 적지 않아도 된다.

주소는 s1/p12(첫 구역의 12번째 문단), s1/p12@5(그 다섯 글자 뒤), s1/p12/t1(그 문단의 첫 표), s1/p12/t1/r2c3/p1(그 표의 2행 3열 칸의 첫 문단) 꼴이고 inspect가 준다. 전체 문법은 inspect --help에 있다. 모두 문서를 연 시점의 것이라, 앞 명령이 문단을 늘리거나 줄여도 다시 계산하지 않는다. 앞 명령이 지운 문단이나 표를 가리키면 전체가 실패한다. 문단을 고쳐 쓰려면 text.rewrite에 새 글 전체를 준다. 달라진 낱말만 바꾸므로 나머지의 모양이 남는다. 문단을 없애거나 옮기려면 para.delete와 para.move를 부른다. 글을 지우고 다시 넣으면 모양을 잃는다.

앞 명령이 만든 것: 명령에 \"as\": \"이름\"을 적으면 뒤 명령이 주소 자리에 $이름을 쓴다. 이름에는 글자, 숫자, _, -를 쓰고 한 스크립트에서 한 번만 붙인다. 만든 것이 없는 명령에 붙이면 실패한다.
  표·그림·도형·각주·머리말을 넣는 명령의 이름은 그 개체다. $표는 표 자체, $표/r2c3/p1은 그 2행 3열 칸의 첫 문단, $각주/p1은 각주의 첫 문단이다.
  text.insert, text.paste, table.to_text의 이름은 글이 들어간 문단들이다. $글/p1(줄여서 $글)은 넣은 글의 첫 줄이 든 문단이고, 줄바꿈마다 $글/p2, $글/p3으로 이어진다. $글/p2@5처럼 글자 자리도 적는다.
  page.break, column.break, section.split의 이름은 새 쪽, 단, 구역이 시작하는 문단이다.
  table.insert_rows, table.insert_columns, cell.split의 이름은 그 표다. 끼운 뒤의 행과 열로 새 칸을 채운다: 1행 아래에 끼웠으면 $줄/r2c1/p1.
  이름 뒤의 주소는 그것을 만든 때의 것이다.

스타일은 이름으로 적는다. 새 문서에 있는 스타일: {}. 있는 문서의 것은 inspect --part styles에 있다. 개요 스타일은 앞에 번호(1. 가.)를 저절로 매기므로 글에는 번호를 적지 않는다. 그림의 상대 경로는 스크립트가 있는 폴더에서 찾고, 표준 입력이면 지금 폴더에서 찾는다.

새 문서(--new)는 A4 한 쪽이고 글이 없는 문단 s1/p1 하나뿐이다. rev는 적지 않는다. 구역의 첫 문단은 앞에 용지와 단의 설정이 U+FFFC로 들어 있어, 새 문서의 글은 s1/p1@{start}에서 시작한다. @를 적지 않으면 그 뒤부터 잡힌다.
{NEW}

있는 문서에는 rev가 반드시 있어야 한다.
{EDIT}

결과: saved(저장한 파일), rev(새 rev), pages_before와 pages_after(쪽수), first_moved(시작하는 쪽이 달라진 첫 문단이나 표), said(명령이 한 말), changed(바뀌거나 새로 생긴 문단. 새 표나 글상자는 놓인 문단만. 잘랐으면 모두의 수가 changed_total)와 changed_tables(바뀐 표)와 names(이름마다 만든 것)의 저장한 파일에서의 주소, merged_cells(op번째 명령이 부른 given이 합친 칸에 가려져 used를 고쳤다), substituted_fonts(이 컴퓨터에 없는 글꼴. 있던 문서면 새로 생긴 것만), save(원본에서 지킨 것의 수 preserved와, 다시 쓴 것 rewritten, 줄의 자리만 다시 적은 문단 relined, 지운 것 removed, 잃은 것 lost. 주소 at과 무엇인지 what의 목록이고, 한 곳이 아니면 at은 null이다. removed의 주소는 고치기 전의 것이다. 새 문서에는 lost만 있다), unfilled(템플릿의 글이 남은 곳), unknown(알 수 없는 것). first_moved, said, merged_cells, unfilled는 있을 때만 나온다. 이어서 고치려면 새 rev와 저장한 파일의 주소를 쓴다.

명령. 앞의 말에 점으로 이어 text.insert처럼 적는다. 인자는 doocom commands text.insert로 본다.
{}",
        numbered(&styles).join(", "),
        areas.join("\n")
    )
}

/// 부분마다 한 번에 주는 수
pub fn limits() -> String {
    // lines는 수가 아니라 글의 길이로 끊는다.
    let each: Vec<String> = Part::ALL
        .into_iter()
        .filter(|part| *part != Part::Lines)
        .map(|part| format!("{} {}", part.name(), part.usual()))
        .collect();
    format!(
        "한 번에 볼 수. 문단, 제목, 칸(tables), 쪽(layout)처럼 그 부분이 늘어놓는 것의 수다. 적지 않으면 {}. 가장 큰 수는 없다: 긴 문서를 한 번에 다 읽으려면 100000처럼 큰 수를 적는다. lines만은 이 수와 상관없이 글이 길면 끊는다",
        each.join(", ")
    )
}

pub fn full() -> String {
    format!(
        "목록을 자르지 않는다. 적지 않으면 changed는 {}개, unfilled는 {}개, save는 {}개까지다",
        output::MOST_CHANGED,
        output::MOST_UNFILLED,
        output::MOST_REWRITTEN
    )
}

/// 범위를 좁히는 옵션의 도움말. 쓸 수 있는 부분은 엔진이 받아들이는 그대로다.
pub fn narrowing(option: &str, told: &str) -> String {
    format!("{told}. 쓸 수 있는 부분: {}", Part::taking(option).join(", "))
}

pub const RENDER: &str = "\
결과: pages(문서의 쪽수), rendered(만든 그림마다의 page와 file).

예: doocom render 보고서.hwpx --pages 1-3 --out 그림";

pub const EXTRACT: &str = "\
넣은 때의 바이트 그대로다: 문서에서 자르거나 밝기를 바꾼 그림도 고치기 전의 온전한 그림이고, 옛 그림 wmf와 emf도 원본으로 나온다. 표의 칸, 머리말, 묶음 안의 그림, 도형을 채운 그림, 표와 칸과 쪽의 배경 그림도 꺼내고, 여러 번 쓰인 그림은 한 번만 꺼낸다. 차트와 OLE 개체는 그림이 아니라 빠진다.

파일의 이름은 문서이름-그림 01.png 꼴이고 번호는 문서에 나온 차례다. --at으로 하나만 꺼내도 번호는 같다. 같은 이름의 파일이 하나라도 있으면 아무것도 만들지 않는다. 배포용 문서는 거절한다. 암호 문서에서 꺼낸 그림에는 암호가 걸리지 않는다.

결과: pictures(꺼낸 그림마다 놓인 개체의 주소 at(쪽이나 문단의 배경이면 문단의 주소), 처음 보이는 쪽 page, 만든 파일 file, 파일의 실제 형식 format, 화소의 수 width와 height. wmf와 emf처럼 화소로 되지 않은 것은 null이다), skipped(문서에 내용이 없거나 깨져 꺼내지 못한 그림의 at과 까닭 reason).

예: doocom extract 보고서.hwpx --out 그림";

pub const CONVERT: &str = "\
OUTPUT의 확장자가 형식을 정한다. 옮기지 못하는 것이 있으면 만들지 않고 무엇인지 알려 준다. 그래도 되면 --allow-loss를 붙인다. md와 txt는 글과 표만 담으므로 글자의 꾸밈은 말없이 빠지고, 그림이나 도형은 옮기지 못하는 것으로 알린다. 암호 문서를 hwp나 hwpx로 바꾸면 같은 암호가 걸리고, pdf·md·txt에는 암호가 걸리지 않는다. 배포용 문서는 거절한다.

결과: saved(만든 파일), lost(옮기지 못한 것마다 원본에서의 주소 at과 무엇인지 what. 문서의 한 곳이 아니면 at은 null이다. pdf에는 lost가 없다), rev(hwp와 hwpx일 때), pages(pdf일 때), note(알아 둘 것이 있을 때).

예: doocom convert 보고서.hwp 보고서.pdf";

/// "개요 1", "개요 2", …, "개요 10"처럼 번호만 이어지는 이름을 "개요 1~10"으로 줄인다.
fn numbered(names: &[impl AsRef<str>]) -> Vec<String> {
    let mut out: Vec<(String, u32, u32)> = vec![];
    let mut plain: Vec<Option<String>> = vec![];
    for name in names {
        let name = name.as_ref();
        let own = name
            .rsplit_once(' ')
            .and_then(|(stem, number)| Some((stem, number.parse().ok()?)));
        match (own, out.last_mut(), plain.last()) {
            (Some((stem, number)), Some(last), Some(None)) if last.0 == stem && last.2 + 1 == number => last.2 = number,
            (Some((stem, number)), ..) => {
                out.push((stem.to_owned(), number, number));
                plain.push(None);
            }
            (None, ..) => plain.push(Some(name.to_owned())),
        }
    }
    let mut runs = out.into_iter().map(|(stem, first, last)| match first == last {
        true => format!("{stem} {first}"),
        false => format!("{stem} {first}~{last}"),
    });
    plain
        .into_iter()
        .filter_map(|own| own.or_else(|| runs.next()))
        .collect()
}
