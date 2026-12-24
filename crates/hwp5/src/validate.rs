//! 파일 하나가 한글이 저장한 문서라면 늘 지키는 규칙을 지키는지 본다. 규칙마다의 근거와 확인한 수는 docs/validate.md에 있다.
//!
//! 읽기 코드가 명세를 잘못 알고 있으면 쓰기도 같이 틀리므로, 압축과 암호를 풀고 레코드로 나누는 것만 함께 쓰고 레코드의 내용은 여기서 따로 읽는다.

mod body;
mod info;
mod object;

use crate::{
    ReadError,
    container::Container,
    record::{self, Record},
};
use doocom_model::{
    protection::Password,
    validate::{Finding, Findings},
};

const PIECE_LIMIT: usize = 1 << 22;

/// 스트림의 내용과 그것을 나눈 레코드
type Parsed = (Vec<u8>, Vec<Record>);

/// 본문이 가리킬 수 있는 것의 수
#[derive(Default)]
struct Tables {
    binaries: usize,
    border_fills: usize,
    char_shapes: usize,
    numberings: usize,
    para_shapes: usize,
    styles: usize,
}

/// 어긋난 곳이 없으면 빈 목록이다. 압축이나 암호를 풀 수 없거나 레코드로 나눌 수 없는 파일은 오류다.
pub fn validate(bytes: &[u8], password: Option<&Password>) -> Result<Vec<Finding>, ReadError> {
    const DOC_INFO: &str = "/DocInfo";
    let container = Container::open(bytes, password)?;
    let folder = format!("{}/", container.section_folder());
    let sections = container.names.iter().filter(|name| name.starts_with(&folder)).count();
    let names: Vec<String> = (0..sections).map(|index| format!("{folder}Section{index}")).collect();
    let mut findings = Findings::default();
    let named = names.iter().all(|name| container.names.contains(name));
    findings.check(named, "구역 스트림의 이름", &folder, || {
        format!("{:?}", container.names)
    });

    findings.check(
        container.header_size == 256,
        "파일 인식 정보의 길이",
        "FileHeader",
        || format!("{}바이트", container.header_size),
    );

    // 푼 크기의 상한이 문서 전체에 걸리도록 한꺼번에 읽는다.
    let present = names.into_iter().filter(|name| container.names.contains(name));
    let streams: Vec<String> = std::iter::once(DOC_INFO.to_owned()).chain(present).collect();
    let mut contents = streams.iter().zip(container.read(&streams)?);
    let mut limit = PIECE_LIMIT;
    let mut next = || -> Result<Option<Parsed>, ReadError> {
        let Some((name, stream)) = contents.next() else {
            return Ok(None);
        };
        let records = record::parse(name, &stream.bytes, &mut limit)?;
        Ok(Some((stream.bytes, records)))
    };
    let (stream, records) = next()?.unwrap_or_default();
    levels("DocInfo", &records, &mut findings);
    let tables = info::check(&stream, &records, sections, &container, &mut findings);
    let mut memos = body::Memos::default();
    // 메모가 있는 구역들의 차례
    let mut with_memos = vec![];
    let mut index = 0;
    while let Some((stream, records)) = next()? {
        index += 1;
        let place = format!("구역 {index}");
        let before = memos.lists;
        levels(&place, &records, &mut findings);
        body::check(&place, &stream, &records, &tables, &mut memos, &mut findings);
        if memos.lists > before {
            with_memos.push(index);
        }
    }
    let gathered = with_memos.iter().all(|own| *own == index);
    findings.check(gathered, "메모의 자리", "본문", || {
        format!("구역 {index}개 가운데 {with_memos:?}번째에 메모가 있다")
    });
    let detail = || format!("메모 필드 {}개, 메모 {}개", memos.fields, memos.lists);
    findings.check(memos.fields == memos.lists, "메모의 수", "본문", detail);
    Ok(findings.0)
}

/// 레코드의 수준은 0에서 시작하고 한 번에 하나씩만 깊어진다.
fn levels(place: &str, records: &[Record], findings: &mut Findings) {
    let mut before = -1;
    for (index, record) in records.iter().enumerate() {
        let level = i32::from(record.level);
        findings.check(
            level <= before + 1,
            "레코드의 수준",
            &format!("{place}의 레코드 {index}"),
            || format!("{before}에서 {level}로 깊어진다"),
        );
        before = level;
    }
}
