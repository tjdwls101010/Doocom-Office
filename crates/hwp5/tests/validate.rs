//! 구조 규칙마다 어긋난 파일을 만들어 그 규칙이 잡는지 본다. 바탕이 되는 파일은 명세의 표를 보고 손으로 적은 레코드다.

#![allow(clippy::unwrap_used)]

use doocom_hwp5::{ReadError, validate};
use doocom_model::protection::Password;
use std::{
    collections::BTreeSet,
    io::{Cursor, Write},
};

const LAST: u32 = 0x8000_0000;

/// 태그, 수준, 내용
type Record = (u32, u32, Vec<u8>);

struct File {
    info: Vec<Record>,
    body: Vec<Record>,
    /// 문서에 든 그림. 압축하지 않은 내용이다.
    image: Option<(&'static str, Vec<u8>)>,
    section: &'static str,
}

fn shorts(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn longs(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn string(text: &str) -> Vec<u8> {
    let units: Vec<u16> = text.encode_utf16().collect();
    [shorts(&[units.len() as u16]), shorts(&units)].concat()
}

fn padded(mut data: Vec<u8>, length: usize) -> Vec<u8> {
    data.resize(length, 0);
    data
}

fn reversed(id: &[u8; 4]) -> Vec<u8> {
    id.iter().rev().copied().collect()
}

/// 확장 컨트롤이 글 속에서 차지하는 여덟 칸
fn control(code: u16, id: &[u8; 4]) -> Vec<u16> {
    let pair = |high: u8, low: u8| u16::from(high) << 8 | u16::from(low);
    vec![code, pair(id[2], id[3]), pair(id[0], id[1]), 0, 0, 0, 0, code]
}

fn head(count: u32, mask: u32, runs: u16, ranges: u16, lines: u16) -> Vec<u8> {
    // 문단 모양 1, 스타일 1, 나눔 없음, 고유 번호 0
    [longs(&[count, mask]), shorts(&[1, 1, runs, ranges, lines]), vec![0; 4]].concat()
}

fn line(start: u32) -> Vec<u8> {
    longs(&[start, 0, 1000, 1000, 850, 600, 0, 42520, 0x6_0000])
}

/// 글이 없는 문단
fn empty(level: u32, last: bool) -> Vec<Record> {
    let count = if last { 1 | LAST } else { 1 };
    vec![(66, level, head(count, 0, 1, 0, 0)), (68, level + 1, longs(&[0, 0]))]
}

fn cell(column: u16, row: u16, column_span: u16, row_span: u16) -> Vec<Record> {
    let place = shorts(&[column, row, column_span, row_span]);
    let rest = [longs(&[1000, 1000]), shorts(&[0, 0, 0, 0, 1])].concat();
    let header = [longs(&[1, 0]), place, rest].concat();
    [vec![(72, 2, header)], empty(2, true)].concat()
}

/// 글꼴 1개씩, 테두리 2개, 글자 모양 2개, 탭 1개, 번호 1개, 글머리표 1개, 문단 모양 3개, 스타일 2개, 그림 1개
fn base() -> File {
    let level = [longs(&[0, 0, 1]), string("^1.")].concat();
    let numbering = [level.repeat(7), shorts(&[1])].concat();
    let bullet = padded(
        [longs(&[0, 0, u32::MAX]), shorts(&[0x25CF]), longs(&[1, 0])].concat(),
        25,
    );
    let bullet = with(bullet, 21, &[1, 0]);
    let picture_fill = [vec![0; 32], longs(&[2]), vec![0, 0, 0, 0, 1, 0], longs(&[0])].concat();
    let border_fill = padded(vec![], 40);
    let char_shape = with(padded(vec![100; 42], 74), 68, &[2, 0]);
    let char_shape = with(char_shape, 0, &[0; 14]);
    let para_shape = |kind: u32, id: u16| {
        let front = padded(longs(&[kind << 23]), 28);
        padded([front, shorts(&[0, id, 1])].concat(), 54)
    };
    let style = |name: &str| [string(name), string("Name"), vec![0, 0], shorts(&[1042, 2, 1])].concat();
    let info = vec![
        (16, 0, padded(shorts(&[1, 1, 1, 1, 1, 1, 1]), 26)),
        (17, 0, longs(&[1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 1, 1, 1, 3, 2, 0, 0, 0])),
        (18, 1, [shorts(&[1, 1]), string("PNG")].concat()),
    ];
    let fonts = (0..7).map(|_| (19, 1, [vec![0], string("바탕")].concat()));
    let rest = [
        (20, 1, border_fill),
        (20, 1, picture_fill),
        (21, 1, char_shape.clone()),
        (21, 1, char_shape),
        (22, 1, [longs(&[0, 1]), longs(&[8000, 0])].concat()),
        (23, 1, numbering),
        (24, 1, bullet),
        (25, 1, para_shape(0, 0)),
        (25, 1, para_shape(2, 1)),
        (25, 1, para_shape(3, 1)),
        (26, 1, style("바탕글")),
        (26, 1, style("본문")),
    ];

    // 구역 정의, 단 정의, "가", 필드 "나", 표, 그림, 수식
    let text = [
        control(2, b"secd"),
        control(2, b"cold"),
        vec![0xAC00],
        control(3, b"%%me"),
        vec![0xB098],
        vec![4, 0, 0, 0, 0, 0, 0, 4],
        control(11, b"tbl "),
        control(11, b"gso "),
        control(11, b"eqed"),
        vec![13],
    ]
    .concat();
    let mut section = padded(reversed(b"secd"), 47);
    section[18] = 1;
    let object = |id: &[u8; 4]| padded(reversed(id), 46);
    let field = [reversed(b"%unk"), vec![0; 5], string("메모"), vec![0; 4]].concat();
    let table = [
        longs(&[0]),
        shorts(&[2, 2, 0, 0, 0, 0, 0]),
        shorts(&[1, 2]),
        shorts(&[1, 1]),
        shorts(&[0, 0, 1, 1, 2]),
    ]
    .concat();
    // 이름 둘 뒤의 42바이트째에 행렬의 짝의 수가 있다.
    let component = with(padded([reversed(b"$pic"), reversed(b"$pic")].concat(), 196), 50, &[1]);
    let mut body = vec![
        (
            66,
            0,
            head(text.len() as u32, 1 << 2 | 1 << 3 | 1 << 4 | 1 << 11, 2, 1, 2),
        ),
        (67, 1, shorts(&text)),
        (68, 1, longs(&[0, 0, 16, 1])),
        (69, 1, [line(0), line(17)].concat()),
        (70, 1, longs(&[16, 25, 0x0200_0000])),
        (71, 1, section),
        (73, 2, vec![0; 40]),
        (74, 2, vec![0; 28]),
        (74, 2, vec![0; 28]),
        (75, 2, padded(vec![], 14)),
        (75, 2, padded(vec![], 14)),
        (75, 2, padded(vec![], 14)),
        (71, 1, padded(reversed(b"cold"), 16)),
        (71, 1, field),
        (71, 1, object(b"tbl ")),
        (77, 2, table),
    ];
    // 첫 줄은 두 칸을 합쳤다.
    for own in [cell(0, 0, 2, 1), cell(0, 1, 1, 1), cell(1, 1, 1, 1)] {
        body.extend(own);
    }
    body.extend([
        (71, 1, object(b"gso ")),
        (76, 2, component),
        (85, 3, with(vec![0; 91], 71, &[1, 0])),
        (71, 1, object(b"eqed")),
        (88, 2, [longs(&[0]), string("x")].concat()),
    ]);
    body.extend(empty(0, true));
    // 구역 끝의 메모
    body.push((93, 1, vec![0; 4]));
    body.push((72, 1, longs(&[1, 0])));
    body.extend(empty(1, true));
    File {
        info: [info, fonts.collect(), rest.to_vec()].concat(),
        body,
        image: Some(("/BinData/BIN0001.png", b"image".to_vec())),
        section: "/BodyText/Section0",
    }
}

fn with(mut data: Vec<u8>, at: usize, bytes: &[u8]) -> Vec<u8> {
    data[at..at + bytes.len()].copy_from_slice(bytes);
    data
}

fn deflate(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::best());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

fn stream(records: &[Record]) -> Vec<u8> {
    let record = |(tag, level, data): &Record| {
        assert!(data.len() < 4095);
        [longs(&[tag | level << 10 | (data.len() as u32) << 20]), data.clone()].concat()
    };
    records.iter().flat_map(record).collect()
}

fn pack(file: &File, flags: u32) -> Vec<u8> {
    let mut header = padded(b"HWP Document File".to_vec(), 32);
    header.extend(longs(&[0x0501_0001, flags]));
    let header = with(padded(header, 256), 44, &[4]);
    let mut out = cfb::CompoundFile::create(Cursor::new(vec![])).unwrap();
    out.create_storage("/BodyText").unwrap();
    out.create_storage("/BinData").unwrap();
    let mut put = |name: &str, bytes: &[u8]| out.create_stream(name).unwrap().write_all(bytes).unwrap();
    put("/FileHeader", &header);
    put("/DocInfo", &deflate(&stream(&file.info)));
    put(file.section, &deflate(&stream(&file.body)));
    if let Some((name, bytes)) = &file.image {
        put(name, &deflate(bytes));
    }
    out.flush().unwrap();
    out.into_inner().into_inner()
}

/// 어긋난 규칙들의 이름
fn broken(file: &File) -> BTreeSet<&'static str> {
    let findings = validate(&pack(file, 1), None).unwrap();
    findings.iter().map(|finding| finding.rule).collect()
}

/// 이 태그의 `nth`번째 레코드
fn nth(records: &mut [Record], tag: u32, nth: usize) -> &mut Record {
    records.iter_mut().filter(|record| record.0 == tag).nth(nth).unwrap()
}

fn set(records: &mut [Record], tag: u32, index: usize, at: usize, bytes: &[u8]) {
    let data = &mut nth(records, tag, index).2;
    data[at..at + bytes.len()].copy_from_slice(bytes);
}

fn cut(records: &mut [Record], tag: u32, index: usize, length: usize) {
    nth(records, tag, index).2.truncate(length);
}

fn drop_record(records: &mut Vec<Record>, tag: u32, index: usize) {
    let at = records.iter().enumerate().filter(|(_, own)| own.0 == tag).nth(index);
    let at = at.unwrap().0;
    records.remove(at);
}

/// 어긋날 규칙과, 그렇게 되도록 고치는 일
type Case = (&'static str, fn(&mut File));

/// 고칠 때마다 그 규칙만 어긋난다.
fn each_breaks_only(cases: &[Case]) {
    for (index, (rule, change)) in cases.iter().enumerate() {
        let mut file = base();
        change(&mut file);
        assert_eq!(broken(&file), BTreeSet::from([*rule]), "{index}번째");
    }
}

#[test]
fn 규칙을_지킨_파일은_어긋난_곳이_없다() {
    assert_eq!(validate(&pack(&base(), 1), None).unwrap(), []);
}

#[test]
fn 문서_정보의_수와_차례를_본다() {
    each_breaks_only(&[
        ("구역의 수", |file| set(&mut file.info, 16, 0, 0, &[2])),
        ("구역 스트림의 이름", |file| file.section = "/BodyText/Section1"),
        ("문서 정보의 처음", |file| file.info.swap(0, 1)),
        ("아이디 매핑의 수", |file| {
            set(&mut file.info, 17, 0, 9 * 4, &[3])
        }),
        ("아이디 매핑의 수", |file| set(&mut file.info, 17, 0, 0, &[2])),
        // 메모 모양은 표의 맨 끝에 있다.
        ("아이디 매핑의 수", |file| {
            set(&mut file.info, 17, 0, 15 * 4, &[1])
        }),
        ("모양 표의 차례", |file| nth(&mut file.info, 26, 1).1 = 0),
        ("모양 표의 차례", |file| {
            let last = file.info.len() - 1;
            file.info.swap(last, last - 2);
        }),
        ("레코드의 길이", |file| cut(&mut file.info, 21, 0, 60)),
        ("레코드의 길이", |file| set(&mut file.info, 22, 0, 4, &[2])),
        ("바탕 스타일은 문단 스타일", |file| {
            // 이름 "바탕글"(8바이트)과 "Name"(10바이트) 뒤
            set(&mut file.info, 26, 0, 18, &[1]);
        }),
    ]);
}

#[test]
fn 빈_모양_표를_본다() {
    let mut file = base();
    drop_record(&mut file.info, 22, 0);
    set(&mut file.info, 17, 0, 10 * 4, &[0]);
    let expected = ["문단 모양이 가리키는 탭", "비어 있지 않은 모양 표"];
    assert_eq!(broken(&file), BTreeSet::from(expected));
}

#[test]
fn 모양_표가_가리키는_번호를_본다() {
    each_breaks_only(&[
        ("글자 모양이 가리키는 글꼴", |file| {
            set(&mut file.info, 21, 1, 12, &[1])
        }),
        ("글자 모양이 가리키는 테두리", |file| {
            set(&mut file.info, 21, 1, 68, &[3])
        }),
        ("테두리가 가리키는 그림", |file| {
            set(&mut file.info, 20, 1, 40, &[2])
        }),
        ("번호가 가리키는 글자 모양", |file| {
            set(&mut file.info, 23, 0, 8, &[2])
        }),
        ("글머리표가 가리키는 글자 모양", |file| {
            set(&mut file.info, 24, 0, 8, &longs(&[2]))
        }),
        ("글머리표가 가리키는 그림", |file| {
            set(&mut file.info, 24, 0, 21, &[2])
        }),
        ("문단 모양이 가리키는 탭", |file| {
            set(&mut file.info, 25, 0, 28, &[1])
        }),
        ("문단 모양이 가리키는 문단 머리", |file| {
            set(&mut file.info, 25, 0, 30, &[1])
        }),
        ("문단 모양이 가리키는 문단 머리", |file| {
            set(&mut file.info, 25, 1, 30, &[2])
        }),
        ("문단 모양이 가리키는 문단 머리", |file| {
            set(&mut file.info, 25, 2, 30, &[2])
        }),
        ("문단 모양이 가리키는 테두리", |file| {
            set(&mut file.info, 25, 0, 32, &[3])
        }),
        ("스타일이 가리키는 모양", |file| {
            set(&mut file.info, 26, 0, 22, &[3])
        }),
        ("스타일이 가리키는 모양", |file| {
            set(&mut file.info, 26, 0, 24, &[2])
        }),
    ]);
}

#[test]
fn 바이너리_데이터를_본다() {
    each_breaks_only(&[
        ("바이너리 데이터의 갈래", |file| {
            set(&mut file.info, 18, 0, 0, &[3])
        }),
        ("바이너리 데이터의 스트림", |file| file.image = None),
        ("바이너리 데이터의 아이디", |file| {
            set(&mut file.info, 18, 0, 2, &[0]);
            file.image = Some(("/BinData/BIN0000.png", vec![1]));
        }),
        // 압축하지 않았다고 적으면 풀지 않고, 압축했다고 적힌 것은 풀려야 한다.
        ("아이디 매핑의 수", |file| {
            set(&mut file.info, 18, 0, 0, &[0x21]);
            set(&mut file.info, 17, 0, 0, &[0]);
        }),
    ]);
    let mut file = base();
    set(&mut file.info, 18, 0, 0, &[0x11]);
    let bytes = pack(&file, 1);
    let mut package = cfb::CompoundFile::open(Cursor::new(bytes)).unwrap();
    let mut stream = package.create_stream("/BinData/BIN0001.png").unwrap();
    stream.write_all(&[0xFF; 20]).unwrap();
    drop(stream);
    package.flush().unwrap();
    let findings = validate(&package.into_inner().into_inner(), None).unwrap();
    assert_eq!(
        findings.iter().map(|f| f.rule).collect::<Vec<_>>(),
        ["바이너리 데이터의 압축"]
    );
}

#[test]
fn 문단_머리와_하위_레코드를_본다() {
    each_breaks_only(&[
        ("레코드의 수준", |file| {
            // 첫 문단의 글 뒤에 두 수준 깊은 레코드를 둔다. 문단의 바로 아래가 아니다.
            file.body.insert(3, (87, 3, vec![]));
        }),
        ("마지막 문단 표시", |file| set(&mut file.body, 66, 0, 3, &[0x80])),
        ("마지막 문단 표시", |file| set(&mut file.body, 66, 1, 3, &[0])),
        ("문단의 글자 수", |file| set(&mut file.body, 66, 0, 0, &[60])),
        ("문단의 글자 수", |file| set(&mut file.body, 66, 1, 0, &[2])),
        ("문단이 가리키는 모양", |file| {
            set(&mut file.body, 66, 0, 8, &[3])
        }),
        ("문단이 가리키는 모양", |file| {
            set(&mut file.body, 66, 0, 10, &[2])
        }),
        ("문단이 가리키는 모양", |file| {
            set(&mut file.body, 68, 0, 4, &[2])
        }),
        ("문단의 하위 레코드", |file| file.body.swap(2, 3)),
        ("문단의 하위 레코드", |file| {
            file.body.insert(4, (69, 1, vec![]))
        }),
        ("글의 제어 문자", |file| {
            set(&mut file.body, 67, 0, 16 * 2, &[13, 0])
        }),
        ("컨트롤 표시 비트", |file| set(&mut file.body, 66, 0, 4, &[0])),
        ("글자 모양 구간", |file| set(&mut file.body, 66, 0, 12, &[1])),
        ("글자 모양 구간", |file| set(&mut file.body, 68, 0, 0, &[16])),
        ("글자 모양 구간", |file| set(&mut file.body, 68, 0, 8, &[59])),
        ("글자 모양 구간의 경계", |file| {
            set(&mut file.body, 68, 0, 8, &[15])
        }),
        ("줄 정보", |file| set(&mut file.body, 66, 0, 16, &[1])),
        ("줄 정보", |file| set(&mut file.body, 69, 0, 0, &[16])),
        ("줄 정보", |file| set(&mut file.body, 69, 0, 36, &[60])),
        ("줄 정보", |file| set(&mut file.body, 69, 0, 36, &[18])),
        ("영역 표시", |file| set(&mut file.body, 66, 0, 14, &[0])),
        ("영역 표시", |file| set(&mut file.body, 70, 0, 4, &[15])),
        ("영역 표시", |file| set(&mut file.body, 70, 0, 4, &[60])),
    ]);
}

#[test]
fn 한글이_저장하는_느슨한_값은_어긋난_것이_아니다() {
    let mut file = base();
    // 같은 자리에서 시작하는 줄과 구간, 글의 끝에서 시작하는 줄
    let count = u32::from_le_bytes(file.body[0].2[..4].try_into().unwrap());
    file.body[3].2 = [line(0), line(17), line(17), line(count)].concat();
    file.body[2].2 = longs(&[0, 0, 0, 1]);
    set(&mut file.body, 66, 0, 16, &[4]);
    assert_eq!(broken(&file), BTreeSet::new());
}

#[test]
fn 글_속의_컨트롤과_컨트롤_머리를_본다() {
    each_breaks_only(&[
        ("글 속의 컨트롤과 컨트롤 머리", |file| {
            // 단 정의를 지운다. 그림의 머리는 그대로다.
            drop_record(&mut file.body, 71, 1);
        }),
        ("글 속의 컨트롤과 컨트롤 머리", |file| {
            set(&mut file.body, 71, 1, 0, b"xxxx")
        }),
        ("필드의 끝", |file| {
            // 끝을 앞에 두고 시작을 뒤에 둔다. 글에서 필드는 17번째, "나"는 25번째, 끝은 26번째 칸이다.
            let text = &mut nth(&mut file.body, 67, 0).2;
            let (begin, end) = (text[17 * 2..25 * 2].to_vec(), text[26 * 2..34 * 2].to_vec());
            text[17 * 2..25 * 2].copy_from_slice(&end);
            text[26 * 2..34 * 2].copy_from_slice(&begin);
        }),
        ("레코드의 길이", |file| cut(&mut file.body, 71, 2, 16)),
        ("메모의 수", |file| {
            let memo = file.body.iter().position(|own| own.0 == 93).unwrap();
            file.body.truncate(memo);
        }),
        ("구역 끝의 목록", |file| {
            let last = file.body.len() - 4;
            assert_eq!(file.body[last].0, 93);
            // 메모 레코드가 목록의 뒤로 간다.
            let memo = file.body.remove(last);
            file.body.push(memo);
        }),
        ("첫 문단의 구역 정의", |file| {
            // 구역 정의가 둘째 문단으로 간 것처럼, 첫 문단에서는 단 정의로 바꾼다.
            set(&mut file.body, 71, 0, 0, b"dloc");
            cut(&mut file.body, 71, 0, 16);
            set(&mut file.body, 67, 0, 2, &shorts(&control(2, b"cold")[1..3]));
        }),
        ("구역은 문단의 목록", |file| {
            file.body.insert(0, (87, 0, vec![]))
        }),
        ("구역 정의의 하위 레코드", |file| {
            drop_record(&mut file.body, 75, 0)
        }),
        ("구역이 가리키는 개요 번호", |file| {
            set(&mut file.body, 71, 0, 18, &[2])
        }),
        ("쪽 테두리가 가리키는 테두리", |file| {
            set(&mut file.body, 75, 0, 12, &[3])
        }),
    ]);
}

#[test]
fn 목록과_표를_본다() {
    each_breaks_only(&[
        ("목록의 문단 수", |file| set(&mut file.body, 72, 0, 0, &[2])),
        ("표의 줄마다 칸 수", |file| {
            set(&mut file.body, 77, 0, 18, &[2, 0, 1, 0])
        }),
        ("표를 덮는 칸", |file| set(&mut file.body, 72, 0, 12, &[1])),
        ("표를 덮는 칸", |file| set(&mut file.body, 72, 1, 12, &[2])),
        ("표가 가리키는 테두리", |file| {
            set(&mut file.body, 77, 0, 22, &[0])
        }),
        ("표가 가리키는 테두리", |file| {
            set(&mut file.body, 72, 1, 32, &[3])
        }),
        ("표의 영역", |file| set(&mut file.body, 77, 0, 30, &[2])),
        ("레코드의 길이", |file| set(&mut file.body, 77, 0, 24, &[2])),
        ("표의 레코드", |file| {
            let table = nth(&mut file.body, 77, 0).clone();
            let at = file.body.iter().position(|own| own.0 == 77).unwrap();
            file.body.insert(at, table);
        }),
    ]);
}

#[test]
fn 개체의_레코드를_본다() {
    each_breaks_only(&[
        ("개체 요소", |file| {
            drop_record(&mut file.body, 85, 0);
            drop_record(&mut file.body, 76, 0);
        }),
        ("개체 요소의 레코드", |file| nth(&mut file.body, 85, 0).0 = 79),
        ("개체가 가리키는 그림", |file| {
            set(&mut file.body, 85, 0, 71, &[2])
        }),
        ("수식의 레코드", |file| drop_record(&mut file.body, 88, 0)),
        ("수식의 레코드", |file| set(&mut file.body, 88, 0, 4, &[2])),
    ]);
}

/// 명세의 자리(표 83, 84, 표 137)와 `docs/validate.md`의 근거로 하나씩 어긋나게 한다.
#[test]
fn 새로_쓴_개체와_바탕쪽이_어길_수_있는_것을_본다() {
    // 그림의 요소를 다른 이름의 요소와 그 레코드로 바꾼다.
    fn shape(file: &mut File, id: &[u8; 4], tag: u32, detail: Vec<u8>) {
        set(&mut file.body, 76, 0, 0, &[reversed(id), reversed(id)].concat());
        let own = nth(&mut file.body, 85, 0);
        (own.0, own.2) = (tag, detail);
    }
    each_breaks_only(&[
        // 이름 하나만 다르다.
        ("개체 요소의 깊이", |file| set(&mut file.body, 76, 0, 4, b"x")),
        // 이름 둘 뒤 8바이트째가 품은 묶음의 수, 42바이트째가 행렬의 짝의 수다.
        ("개체 요소의 깊이", |file| set(&mut file.body, 76, 0, 16, &[1])),
        ("개체 요소의 깊이", |file| set(&mut file.body, 76, 0, 50, &[0])),
        ("레코드의 길이", |file| set(&mut file.body, 76, 0, 50, &[2])),
        ("글상자의 표시", |file| {
            shape(file, b"$rec", 79, vec![0; 33]);
            // 이름 둘 뒤 28바이트째 속성의 24번 비트
            set(&mut file.body, 76, 0, 8 + 28 + 3, &[1]);
        }),
        ("레코드의 길이", |file| shape(file, b"$rec", 79, vec![0; 32])),
        ("레코드의 길이", |file| shape(file, b"$ell", 80, vec![0; 28])),
        // 점이 하나인데 좌표가 없다.
        ("레코드의 길이", |file| shape(file, b"$pol", 82, longs(&[1, 0]))),
        ("묶음의 목록", |file| {
            shape(file, b"$con", 76, vec![]);
            // 안에 그림이 하나 있는데 둘이라고 적는다.
            let inside = [reversed(b"$pic"), vec![0; 8], shorts(&[1, 1])].concat();
            let inside = with(padded(inside, 4 + 44 + 48 * 5), 4 + 42, &[2]);
            nth(&mut file.body, 76, 1).2 = inside;
            nth(&mut file.body, 76, 0)
                .2
                .extend([shorts(&[2]), reversed(b"$pic")].concat());
            let at = file.body.iter().position(|own| own.0 == 88).unwrap() - 1;
            file.body.insert(at, (85, 4, with(vec![0; 91], 71, &[1, 0])));
        }),
        ("개체의 캡션", |file| {
            set(&mut file.body, 71, 4, 7, &[1 << 5]);
            let at = file.body.iter().position(|own| own.0 == 76).unwrap();
            let caption = [vec![(72, 2, padded(longs(&[1]), 30))], empty(2, true)].concat();
            file.body.splice(at..at, [caption.clone(), caption].concat());
        }),
        // 캡션이 없는데 29번 비트가 켜져 있다.
        ("캡션의 표시", |file| set(&mut file.body, 71, 4, 7, &[1 << 5])),
        // 캡션이 있는데 29번 비트가 꺼져 있다.
        ("캡션의 표시", |file| {
            let at = file.body.iter().position(|own| own.0 == 76).unwrap();
            let caption = [vec![(72, 2, padded(longs(&[1]), 30))], empty(2, true)].concat();
            file.body.splice(at..at, caption);
        }),
        ("레코드의 길이", |file| {
            set(&mut file.body, 71, 4, 7, &[1 << 5]);
            let at = file.body.iter().position(|own| own.0 == 76).unwrap();
            let caption = [vec![(72, 2, padded(longs(&[1]), 8))], empty(2, true)].concat();
            file.body.splice(at..at, caption);
        }),
        // 짝수 쪽(30번 비트)의 바탕쪽이 있다고만 적는다.
        ("바탕쪽의 표시", |file| set(&mut file.body, 71, 0, 7, &[1 << 6])),
        // 구역 끝의 바탕쪽에 쓰이는 쪽이 없다.
        ("바탕쪽의 표시", |file| {
            let at = file.body.iter().position(|own| own.0 == 93).unwrap();
            let master = [vec![(72, 1, padded(longs(&[1]), 34))], empty(1, true)].concat();
            file.body.splice(at..at, master);
        }),
        // 단이 하나 모자란 단 정의
        ("레코드의 길이", |file| cut(&mut file.body, 71, 1, 14)),
    ]);
    // 겹침이 맞는 묶음과, 마지막 쪽(3)의 바탕쪽은 어긋난 것이 아니다.
    let mut file = base();
    set(
        &mut file.body,
        76,
        0,
        0,
        &[reversed(b"$con"), reversed(b"$con")].concat(),
    );
    nth(&mut file.body, 76, 0)
        .2
        .extend([shorts(&[1]), reversed(b"$pic"), vec![0; 4]].concat());
    let inside = [reversed(b"$pic"), vec![0; 8], shorts(&[1, 1])].concat();
    let inside = with(padded(inside, 4 + 44 + 48 * 5), 4 + 42, &[2]);
    let at = file.body.iter().position(|own| own.0 == 85).unwrap();
    file.body[at].1 = 4;
    file.body.insert(at, (76, 3, inside));
    let at = file.body.iter().position(|own| own.0 == 93).unwrap();
    let last = with(padded(longs(&[1]), 34), 18, &[3]);
    file.body.splice(at..at, [vec![(72, 1, last)], empty(1, true)].concat());
    assert_eq!(broken(&file), BTreeSet::new());
}

/// 암호 문서에만 있어야 하는 난수가 보통 문서에 남으면, 암호를 모르는 프로그램이 문서 속성을 잘못 읽는다.
#[test]
fn 암호를_푼_문서에_난수가_남으면_잡는다() {
    let mut file = base();
    let properties = nth(&mut file.info, 16, 0);
    properties.2 = [vec![7; 256], properties.2.clone()].concat();
    let rules: Vec<_> = validate(&pack(&file, 1), None).unwrap();
    assert!(
        rules.iter().any(|finding| finding.rule == "암호 문서의 난수"),
        "{rules:?}"
    );
}

#[test]
fn 어긋난_자리를_말한다() {
    let mut file = base();
    set(&mut file.body, 66, 1, 8, &[3]);
    let findings = validate(&pack(&file, 1), None).unwrap();
    // 레코드는 구역 안에서 0부터 센다. 표의 첫 칸에 든 문단의 머리다.
    assert_eq!(findings[0].place, "구역 1의 레코드 17");
}

#[test]
fn 풀_수_없는_문서는_통과가_아니다() {
    let locked = pack(&base(), 0b11);
    assert!(matches!(validate(&locked, None), Err(ReadError::Encrypted)));
    let password = Password::new("틀림");
    assert!(matches!(
        validate(&locked, Some(&password)),
        Err(ReadError::WrongPassword)
    ));
    assert!(matches!(validate(b"PK", None), Err(ReadError::NotHwp5)));
}

/// 짧은 레코드에서 없는 값을 0으로 읽으면 "없음"을 가리키는 것으로 보고 지나친다.
#[test]
fn 가리키는_번호의_자리까지_없는_레코드를_본다() {
    each_breaks_only(&[
        ("레코드의 길이", |file| cut(&mut file.body, 75, 0, 12)),
        // 그림 글머리표인데 그림의 번호가 없다.
        ("레코드의 길이", |file| cut(&mut file.info, 24, 0, 21)),
    ]);
}

/// 5.1부터는 번호의 일곱 수준 뒤에 수준마다의 시작 번호 일곱, 여덟째부터 열째 수준의 머리, 그 시작 번호 셋이 있다.
fn extended_numbering(file: &mut File, shape: u32) {
    let level = [longs(&[0, 0, shape]), string("^8.")].concat();
    let rest = [longs(&[1; 7]), level.repeat(3), longs(&[1; 3])].concat();
    nth(&mut file.info, 23, 0).2.extend(rest);
}

#[test]
fn 번호의_열째_수준까지_본다() {
    let mut whole = base();
    extended_numbering(&mut whole, 1);
    assert_eq!(broken(&whole), BTreeSet::new());
    each_breaks_only(&[
        ("번호가 가리키는 글자 모양", |file| {
            extended_numbering(file, 2)
        }),
        ("레코드의 길이", |file| {
            extended_numbering(file, 1);
            let length = nth(&mut file.info, 23, 0).2.len();
            cut(&mut file.info, 23, 0, length - 1);
        }),
    ]);
}

/// 구역 스트림이 하나도 없는 문서
#[test]
fn 구역이_없는_문서를_본다() {
    let mut file = base();
    set(&mut file.info, 16, 0, 0, &[0]);
    let mut package = cfb::CompoundFile::open(Cursor::new(pack(&file, 1))).unwrap();
    package.remove_stream(file.section).unwrap();
    package.flush().unwrap();
    let findings = validate(&package.into_inner().into_inner(), None).unwrap();
    assert_eq!(findings.iter().map(|f| f.rule).collect::<Vec<_>>(), ["구역의 수"]);
}

#[test]
fn 파일_인식_정보가_잘린_문서를_본다() {
    let mut package = cfb::CompoundFile::open(Cursor::new(pack(&base(), 1))).unwrap();
    package.open_stream("/FileHeader").unwrap().set_len(40).unwrap();
    package.flush().unwrap();
    let findings = validate(&package.into_inner().into_inner(), None).unwrap();
    let rules: Vec<_> = findings.iter().map(|f| f.rule).collect();
    assert_eq!(rules, ["파일 인식 정보의 길이"]);
}

/// 레코드의 앞 네 바이트가 우연히 컨트롤의 이름과 같아도 컨트롤이 아니다.
#[test]
fn 글이_구역_정의의_이름으로_시작해도_구역_정의가_아니다() {
    each_breaks_only(&[("첫 문단의 구역 정의", |file| {
        let letters = [b"dces".to_vec(), shorts(&[0x61; 6])].concat();
        set(&mut file.body, 67, 0, 0, &letters);
        // 구역 정의와 하위 레코드 여섯
        let at = file.body.iter().position(|own| own.0 == 71).unwrap();
        file.body.drain(at..at + 7);
    })]);
}

#[test]
fn 잘린_레코드를_본다() {
    each_breaks_only(&[
        ("레코드의 길이", |file| cut(&mut file.info, 20, 0, 39)),
        // 단색 채우기인데 색이 없다.
        ("레코드의 길이", |file| set(&mut file.info, 20, 0, 32, &[1])),
        ("레코드의 길이", |file| cut(&mut file.info, 24, 0, 13)),
        ("레코드의 길이", |file| {
            nth(&mut file.info, 17, 0).2.extend([0; 3])
        }),
        ("레코드의 길이", |file| {
            let length = nth(&mut file.info, 19, 0).2.len();
            cut(&mut file.info, 19, 0, length - 1);
        }),
        ("레코드의 길이", |file| nth(&mut file.info, 19, 0).2.push(0)),
        // 대체 글꼴이 있다고 적혀 있는데 없다.
        ("레코드의 길이", |file| set(&mut file.info, 19, 0, 0, &[0x80])),
        ("레코드의 길이", |file| nth(&mut file.body, 75, 0).2.push(0)),
        ("레코드의 길이", |file| cut(&mut file.body, 74, 0, 25)),
        // 이름까지 잘리면 어느 개체인지 몰라 하위 레코드도 보지 못한다.
        ("레코드의 길이", |file| {
            cut(&mut file.body, 76, 0, 0);
            drop_record(&mut file.body, 85, 0);
        }),
        ("레코드의 길이", |file| {
            cut(&mut file.body, 71, 1, 0);
            set(&mut file.body, 67, 0, 9 * 2, &[0; 4]);
        }),
        ("문서 정보의 처음", |file| nth(&mut file.info, 17, 0).1 = 1),
    ]);
}

/// 대체 글꼴, 글꼴 유형 정보 열 바이트, 기본 글꼴이 차례로 있는 글꼴(명세 표 19)
#[test]
fn 덧붙은_것이_다_있는_글꼴은_어긋난_것이_아니다() {
    let mut file = base();
    let whole = [
        vec![0xE0],
        string("바탕"),
        vec![1],
        string("Batang"),
        vec![0; 10],
        string("Serif"),
    ]
    .concat();
    nth(&mut file.info, 19, 0).2 = whole;
    assert_eq!(broken(&file), BTreeSet::new());
}

/// 단 정의를 `id`의 컨트롤로 바꾼다.
fn with_list_control(file: &mut File, code: u16, id: &[u8; 4], lists: usize) {
    set(&mut file.body, 67, 0, 8 * 2, &shorts(&control(code, id)));
    let mask = 1 << 2 | 1 << 3 | 1 << 4 | 1 << 11 | 1u32 << code;
    set(&mut file.body, 66, 0, 4, &longs(&[mask]));
    set(&mut file.body, 71, 1, 0, &reversed(id));
    cut(&mut file.body, 71, 1, if code == 16 { 12 } else { 16 });
    let own = file.body.iter().enumerate().filter(|(_, own)| own.0 == 71);
    let at = own.map(|(at, _)| at).nth(1).unwrap() + 1;
    let list = [vec![(72, 2, longs(&[1, 0]))], empty(2, true)].concat();
    file.body.splice(at..at, std::iter::repeat_n(list, lists).flatten());
}

#[test]
fn 머리말과_주석에_든_목록을_본다() {
    const RULE: &str = "머리말과 주석의 목록";
    for (code, id) in [
        (16, b"head"),
        (16, b"foot"),
        (17, b"fn  "),
        (17, b"en  "),
        (15, b"tcmt"),
    ] {
        for (lists, expected) in [
            (0, BTreeSet::from([RULE])),
            (1, BTreeSet::new()),
            (2, BTreeSet::from([RULE])),
        ] {
            let mut file = base();
            with_list_control(&mut file, code, id, lists);
            assert_eq!(broken(&file), expected, "{} {lists}개", String::from_utf8_lossy(id));
        }
    }
}

#[test]
fn 메모는_마지막_구역에_모여_있다() {
    let plain = || {
        let mut body = base().body;
        let memo = body.iter().position(|own| own.0 == 93).unwrap();
        body.truncate(memo);
        // 메모가 아닌 필드로 바꾼다.
        set(&mut body, 67, 0, 17 * 2, &shorts(&control(3, b"%clk")));
        body
    };
    let rules = |first: Vec<Record>, second: Vec<Record>| {
        let mut file = base();
        file.body = first;
        set(&mut file.info, 16, 0, 0, &[2]);
        let mut package = cfb::CompoundFile::open(Cursor::new(pack(&file, 1))).unwrap();
        let mut own = package.create_stream("/BodyText/Section1").unwrap();
        own.write_all(&deflate(&stream(&second))).unwrap();
        drop(own);
        package.flush().unwrap();
        let findings = validate(&package.into_inner().into_inner(), None).unwrap();
        findings.iter().map(|f| f.rule).collect::<Vec<_>>()
    };
    assert_eq!(rules(plain(), base().body), [""; 0]);
    assert_eq!(rules(base().body, plain()), ["메모의 자리"]);
}

/// 단 정의를 겹친 글자로 바꾼다. 이름, 글("가나"), 테두리의 종류·크기·펼침, 글자 모양의 수와 번호다. 모양까지 적지 않은 것도 있다.
fn with_composed(file: &mut File, tail: &[u8]) {
    set(&mut file.body, 67, 0, 8 * 2, &shorts(&control(23, b"tcps")));
    let mask = 1 << 2 | 1 << 3 | 1 << 4 | 1 << 11 | 1u32 << 23;
    set(&mut file.body, 66, 0, 4, &longs(&[mask]));
    nth(&mut file.body, 71, 1).2 = [reversed(b"tcps"), string("가나"), tail.to_vec()].concat();
}

#[test]
fn 겹친_글자를_본다() {
    let shapes = |second: u32| [vec![0, 0, 0, 2], longs(&[1, second])].concat();
    for tail in [vec![], shapes(u32::MAX), shapes(0)] {
        let mut file = base();
        with_composed(&mut file, &tail);
        assert_eq!(broken(&file), BTreeSet::new(), "{tail:?}");
    }
    let mut file = base();
    with_composed(&mut file, &shapes(2));
    assert_eq!(broken(&file), BTreeSet::from(["겹친 글자가 가리키는 모양"]));
    let mut file = base();
    with_composed(&mut file, &shapes(0)[..11]);
    assert_eq!(broken(&file), BTreeSet::from(["레코드의 길이"]));
}

#[test]
fn 바이너리_데이터의_길이를_본다() {
    each_breaks_only(&[
        ("레코드의 길이", |file| nth(&mut file.info, 18, 0).2.push(0)),
        // 연결한 그림은 절대 경로와 상대 경로가 있다.
        ("레코드의 길이", |file| {
            nth(&mut file.info, 18, 0).2 = [shorts(&[0]), string("그림.png")].concat();
        }),
    ]);
    let mut file = base();
    nth(&mut file.info, 18, 0).2 = [shorts(&[0]), string("D:/그림.png"), string("그림.png")].concat();
    assert_eq!(broken(&file), BTreeSet::new());
}
