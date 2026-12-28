//! 채점기를 손으로 셀 수 있는 예로 확인한다. 엔진 자리에는 정해진 답을 내는 셸 스크립트를 둔다.

#![allow(clippy::unwrap_used)]

use serde_json::{Value, json};
use std::{
    fs,
    io::{Cursor, Read, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

const SECTION: &str = r#"<hs:sec xmlns:hs="s" xmlns:hp="p"><hp:p id="1"><hp:run><hp:t>가나</hp:t></hp:run><hp:linesegarray><hp:lineseg textpos="0"/></hp:linesegarray></hp:p><hp:p id="2"><hp:linesegarray/></hp:p></hs:sec>"#;

fn xtask(args: &[&str], paths: &[&Path]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask-engine"))
        .args(args)
        .args(paths)
        .output()
        .unwrap()
}

#[track_caller]
fn succeed(out: Output) -> String {
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

fn hwpx(extra: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let files = [
        ("mimetype", "application/hwp+zip"),
        ("Contents/section0.xml", SECTION),
        ("Contents/header.xml", "<hp:linesegarray/>"),
    ];
    for (name, text) in files.iter().chain(extra) {
        zip.start_file(*name, stored).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// 레코드 하나: 태그 10비트, 단계 10비트, 크기 12비트(4095면 뒤에 진짜 크기 4바이트)
fn record(tag: u32, level: u32, data: &[u8]) -> Vec<u8> {
    let size = (data.len() as u32).min(0xFFF);
    let mut out = (tag | level << 10 | size << 20).to_le_bytes().to_vec();
    if size == 0xFFF {
        out.extend((data.len() as u32).to_le_bytes());
    }
    out.extend(data);
    out
}

const PARA_HEADER: u32 = 66;
const PARA_TEXT: u32 = 67;
const PARA_LINE_SEG: u32 = 69;

/// 줄 개수 자리(16~17바이트)만 다른 문단 머리
fn para_header(lines: u16) -> Vec<u8> {
    let mut data = vec![7u8; 22];
    data[16..18].copy_from_slice(&lines.to_le_bytes());
    data
}

fn deflate(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::default());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

fn inflate(data: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    flate2::read::DeflateDecoder::new(data).read_to_end(&mut out).unwrap();
    out
}

fn hwp(flags: u32, section: &[u8]) -> Vec<u8> {
    let mut file = cfb::CompoundFile::create(Cursor::new(vec![])).unwrap();
    let mut header = vec![0u8; 256];
    header[..17].copy_from_slice(b"HWP Document File");
    header[32..36].copy_from_slice(&0x0500_0300u32.to_le_bytes());
    header[36..40].copy_from_slice(&flags.to_le_bytes());
    file.create_stream("/FileHeader").unwrap().write_all(&header).unwrap();
    file.create_storage("/BodyText").unwrap();
    file.create_stream("/BodyText/Section0")
        .unwrap()
        .write_all(section)
        .unwrap();
    file.create_stream("/PrvText").unwrap().write_all(b"preview").unwrap();
    file.create_stream("/RhwpLineSegTags")
        .unwrap()
        .write_all(b"lines")
        .unwrap();
    file.into_inner().into_inner()
}

fn stream(file: &[u8], path: &str) -> Vec<u8> {
    let mut out = vec![];
    cfb::CompoundFile::open(Cursor::new(file))
        .unwrap()
        .open_stream(path)
        .unwrap()
        .read_to_end(&mut out)
        .unwrap();
    out
}

/// 쪽마다 (y, 글) 줄들을 적은 PDF. 글꼴 이름의 공백을 그대로 적는 것은 한글이 만든 PDF에 실제로 있는 문법 위반이다.
fn pdf(producer: &str, pages: &[&[(u32, &str)]]) -> Vec<u8> {
    pdf_in("/HCI Poppy", "", producer, pages)
}

/// `font`는 글꼴의 이름이고 `meanings`는 글자마다의 뜻을 적은 `ToUnicode`의 짝들이다.
fn pdf_in(font: &str, meanings: &str, producer: &str, pages: &[&[(u32, &str)]]) -> Vec<u8> {
    let kids: String = (0..pages.len()).map(|i| format!("{} 0 R ", 10 + i * 2)).collect();
    let mut objects = vec![
        (1, "<</Type/Catalog/Pages 2 0 R>>".to_owned()),
        (
            2,
            format!(
                "<</Type/Pages/Kids[{kids}]/Count {}/MediaBox[0 0 595 842]>>",
                pages.len()
            ),
        ),
        (
            3,
            format!(
                "<</Type/Font/Subtype/Type1/BaseFont {font} /Encoding /WinAnsiEncoding/FirstChar 32/LastChar 255/Widths[{}]{}>>",
                "600 ".repeat(224),
                if meanings.is_empty() { "" } else { "/ToUnicode 5 0 R" }
            ),
        ),
        (4, format!("<</Producer({producer})>>")),
    ];
    let map = format!(
        "/CIDInit /ProcSet findresource begin 12 dict begin begincmap 1 begincodespacerange <00> <FF> endcodespacerange {} beginbfchar {meanings} endbfchar endcmap end end",
        meanings.split_whitespace().count() / 2
    );
    objects.push((5, format!("<</Length {}>>stream\n{map}\nendstream", map.len())));
    for (i, lines) in pages.iter().enumerate() {
        let text: String = lines
            .iter()
            .map(|(y, s)| format!("BT /F 10 Tf 1 0 0 1 50 {y} Tm ({s}) Tj ET\n"))
            .collect();
        let id = 10 + i * 2;
        objects.push((
            id,
            format!(
                "<</Type/Page/Parent 2 0 R/Resources<</Font<</F 3 0 R>>>>/Contents {} 0 R>>",
                id + 1
            ),
        ));
        objects.push((id + 1, format!("<</Length {}>>stream\n{text}endstream", text.len())));
    }
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut xref = String::from("xref\n0 1\n0000000000 65535 f \n");
    for (id, body) in &objects {
        xref += &format!("{id} 1\n{:010} 00000 n \n", out.len());
        out.extend(format!("{id} 0 obj{body}endobj\n").bytes());
    }
    let at = out.len();
    out.extend(format!("{xref}trailer<</Root 1 0 R/Info 4 0 R/Size 100>>\nstartxref\n{at}\n%%EOF").bytes());
    out
}

/// 엔진 규약의 글리프: 줄마다 6 간격으로 늘어놓는다.
fn glyphs(lines: &[(u32, &str)]) -> Value {
    let glyph = |(y, text): &(u32, &str)| -> Vec<Value> {
        text.chars()
            .enumerate()
            .map(|(i, c)| json!([50 + 6 * i, 842 - y, 10, c.to_string()]))
            .collect()
    };
    lines.iter().flat_map(glyph).collect()
}

struct Corpus {
    dir: TempDir,
}

impl Corpus {
    fn new() -> Self {
        Corpus {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn write(&self, name: &str, data: &[u8]) -> PathBuf {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, data).unwrap();
        path
    }

    fn list(&self) -> (String, String) {
        let list = self.path("list.toml");
        let out = xtask(
            &["corpus-list", "--from"],
            &[self.dir.path(), Path::new("--out"), &list],
        );
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        succeed(out);
        (fs::read_to_string(&list).unwrap(), stderr)
    }

    /// `script`를 엔진으로 삼아 채점하고 결과 JSON을 돌려준다.
    fn score(&self, script: &str) -> Value {
        self.score_within("60", script)
    }

    fn score_within(&self, seconds: &str, script: &str) -> Value {
        self.list();
        let engine = self.write("engine.sh", format!("#!/bin/sh\n{script}\n").as_bytes());
        fs::set_permissions(&engine, fs::Permissions::from_mode(0o755)).unwrap();
        let out = self.path("result.json");
        succeed(xtask(
            &["corpus", "--timeout", seconds, "--list"],
            &[
                &self.path("list.toml"),
                Path::new("--engine-command"),
                &engine,
                Path::new("--out"),
                &out,
            ],
        ));
        serde_json::from_str(&fs::read_to_string(out).unwrap()).unwrap()
    }
}

#[test]
fn hwpx에서_저장된_줄만_지운다() {
    let c = Corpus::new();
    let master = "<m><hp:linesegarray><hp:lineseg/></hp:linesegarray></m>";
    let input = c.write(
        "in.hwpx",
        &hwpx(&[("Contents/masterpage0.xml", master), ("META-INF/rhwp-hwp5-origin", "x")]),
    );
    let output = c.path("out.hwpx");
    succeed(xtask(&["corpus-strip"], &[&input, &output]));
    let mut zip = zip::ZipArchive::new(fs::File::open(output).unwrap()).unwrap();
    let mut text = |name: &str| std::io::read_to_string(zip.by_name(name).unwrap()).unwrap();
    assert_eq!(
        text("Contents/section0.xml"),
        r#"<hs:sec xmlns:hs="s" xmlns:hp="p"><hp:p id="1"><hp:run><hp:t>가나</hp:t></hp:run></hp:p><hp:p id="2"></hp:p></hs:sec>"#
    );
    assert_eq!(text("Contents/masterpage0.xml"), "<m></m>");
    assert_eq!(text("mimetype"), "application/hwp+zip");
    assert!(
        zip.index_for_name("META-INF/rhwp-hwp5-origin").is_none(),
        "rhwp가 남긴 표시에 답이 들어 있을 수 있다"
    );
    assert_eq!(zip.by_index(0).unwrap().name().unwrap(), "mimetype");
}

#[test]
fn hwp에서_줄_레코드를_지우고_줄_개수를_0으로_고친다() {
    let long_text = vec![9u8; 5000];
    let before = [
        record(PARA_HEADER, 0, &para_header(2)),
        record(PARA_TEXT, 1, &long_text),
        record(PARA_LINE_SEG, 1, &[1; 72]),
        record(PARA_HEADER, 1, &para_header(1)),
        record(PARA_LINE_SEG, 2, &[2; 36]),
    ]
    .concat();
    let after = [
        record(PARA_HEADER, 0, &para_header(0)),
        record(PARA_TEXT, 1, &long_text),
        record(PARA_HEADER, 1, &para_header(0)),
    ]
    .concat();
    let c = Corpus::new();
    let output = c.path("out.hwp");

    succeed(xtask(
        &["corpus-strip"],
        &[&c.write("in.hwp", &hwp(1, &deflate(&before))), &output],
    ));
    let file = fs::read(&output).unwrap();
    assert_eq!(inflate(&stream(&file, "/BodyText/Section0")), after);
    assert_eq!(stream(&file, "/PrvText"), b"preview");
    assert!(
        !cfb::CompoundFile::open(Cursor::new(&file))
            .unwrap()
            .exists("/RhwpLineSegTags")
    );

    succeed(xtask(
        &["corpus-strip"],
        &[&c.write("plain.hwp", &hwp(0, &before)), &output],
    ));
    assert_eq!(stream(&fs::read(&output).unwrap(), "/BodyText/Section0"), after);
}

#[test]
fn 암호_문서의_줄은_지울_수_없다고_말한다() {
    let c = Corpus::new();
    let out = xtask(
        &["corpus-strip"],
        &[&c.write("in.hwp", &hwp(0b10, b"??")), &c.path("out.hwp")],
    );
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("암호"));
}

#[test]
fn 짝은_폴더와_형식과_연도_순으로_고르고_애매하면_뺀다() {
    let c = Corpus::new();
    let hancom = |text: &str| pdf("Hancom PDF 1.3.0.550", &[&[(700, text)]]);
    let doc = |id: &str| hwpx(&[("id", id)]);
    // 같은 폴더의 2020이 다른 폴더의 2024보다 앞선다.
    c.write("samples/a/one.hwpx", &doc("1"));
    c.write("pdf/a/one-2020.pdf", &hancom("near"));
    c.write("pdf/one-2024.pdf", &hancom("far"));
    // 형식 표시가 같은 것이 표시 없는 것보다 앞서고, 다른 형식의 것은 쓰지 않는다.
    c.write("samples/two.hwpx", &doc("2"));
    c.write("pdf/two-hwpx-2020.pdf", &hancom("mine"));
    c.write("pdf/two-hwp-2024.pdf", &hancom("other"));
    c.write("pdf/two-2024.pdf", &hancom("plain"));
    // 다른 폴더에 똑같은 자격의 것이 둘이면 뺀다.
    c.write("samples/three.hwpx", &doc("3"));
    c.write("pdf/x/three-2022.pdf", &hancom("x"));
    c.write("pdf/y/three-2022.pdf", &hancom("y"));
    // 한글이 만들지 않은 PDF는 정답이 아니다.
    c.write("samples/four.hwpx", &doc("4"));
    c.write("pdf/four-2024.pdf", &pdf("cairo 1.18.0", &[&[(700, "no")]]));
    // 인쇄할 때 찍힌 머리글이 든 PDF는 문서의 조판이 아니다.
    c.write("samples/nine.hwpx", &doc("9"));
    let printed = pdf(
        "Hancom PDF 1.3.0.550",
        &[&[(800, "nine.hwp 2026-11-20 8:57 1 / 1"), (700, "nine")]],
    );
    c.write("pdf/nine-2024.pdf", &printed);
    // 내용이 같은 문서는 한 번만 센다.
    c.write("samples/z/one.hwpx", &doc("1"));
    // Mac에서 만든 파일은 이름의 한글이 자모로 풀려 있기도 하다.
    c.write("samples/\u{1100}\u{1161}.hwpx", &doc("8"));
    c.write("pdf/가-2024.pdf", &hancom("8"));
    // 형식은 확장자가 아니라 내용으로 정한다.
    c.write("samples/five.hwpx", &hwp(0b100, b""));
    c.write("pdf/five-2024.pdf", &hancom("5"));
    c.write("samples/six.hwp", b"HWP Document File V3.00 \x1a\x01\x02\x03\x04\x05");
    c.write("pdf/six-2024.pdf", &hancom("6"));
    c.write(
        "samples/seven.hwpx",
        &hwpx(&[("META-INF/manifest.xml", "<odf:encryption-data/>")]),
    );
    c.write("pdf/seven-2024.pdf", &hancom("7"));

    let (text, stderr) = c.list();
    let list: toml::Table = text.parse().unwrap();
    let rows: Vec<[&str; 4]> = list["document"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| ["path", "pdf", "format", "protection"].map(|key| d[key].as_str().unwrap()))
        .collect();
    assert_eq!(
        rows,
        [
            ["samples/a/one.hwpx", "pdf/a/one-2020.pdf", "hwpx", "none"],
            ["samples/five.hwpx", "pdf/five-2024.pdf", "hwp", "distribution"],
            ["samples/seven.hwpx", "pdf/seven-2024.pdf", "hwpx", "password"],
            ["samples/six.hwp", "pdf/six-2024.pdf", "out-of-scope", "none"],
            ["samples/two.hwpx", "pdf/two-hwpx-2020.pdf", "hwpx", "none"],
            ["samples/\u{1100}\u{1161}.hwpx", "pdf/가-2024.pdf", "hwpx", "none"],
        ]
    );
    // 시험용 hwp에는 rhwp가 다시 저장했다는 표시가 있고 hwpx에는 없다.
    let resaved = list["document"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d.get("saved_by_rhwp").is_some());
    assert_eq!(
        resaved.map(|d| d["path"].as_str().unwrap()).collect::<Vec<_>>(),
        ["samples/five.hwpx"]
    );
    for reason in [
        "인쇄 머리글이 찍힌 PDF: 1",
        "정답 PDF가 여럿이라 고를 수 없음: 1",
        "한글이 만든 PDF가 아님: 1",
        "내용이 같은 문서: 1",
    ] {
        assert!(stderr.contains(reason), "`{reason}`가 없다:\n{stderr}");
    }
}

/// 정답: 1쪽 두 줄, 2쪽 한 줄
fn three_line_corpus() -> Corpus {
    let c = Corpus::new();
    c.write("samples/doc.hwpx", &hwpx(&[]));
    c.write(
        "pdf/doc-2024.pdf",
        &pdf(
            "Hancom PDF 1.3.0.550",
            &[&[(700, "Hello world"), (680, "second line")], &[(700, "third")]],
        ),
    );
    c
}

#[test]
fn 쪽과_글자와_줄_끝을_정답과_비교한다() {
    let c = three_line_corpus();
    let right = json!({"open_ms": 1.0, "pages": [glyphs(&[(700, "Hello world"), (680, "second line")]), glyphs(&[(700, "third")])]});
    // 저장된 줄이 없으면 "second line"을 두 줄로 나눠 세 쪽이 되는 엔진
    let wrong = json!({"open_ms": 1.0, "pages": [glyphs(&[(700, "Hello world"), (680, "second")]), glyphs(&[(700, "line")]), glyphs(&[(700, "third")])]});
    let edit = json!({"tested": 4, "lines_same": 3, "pages_changed": 1, "insert_ms": [1.0, 2.0],
        "save": {"pages_before": 2, "pages_after": 2, "content_same": true}});
    c.write("right.json", right.to_string().as_bytes());
    c.write("wrong.json", wrong.to_string().as_bytes());
    c.write("edit.json", edit.to_string().as_bytes());
    let result = c.score(
        r#"cd "$(dirname "$0")"; case "$1" in edit) cat edit.json;; layout) if unzip -p "$2" Contents/section0.xml | grep -q linesegarray; then cat right.json; else cat wrong.json; fi;; esac"#,
    );
    let doc = &result["documents"][0];
    assert_eq!(doc["pdf_pages"], 2);
    let right = json!({"pages": 2, "pages_equal": true, "text_pages_right": 2, "text_pages_total": 2, "lines_right": 3, "lines_pdf": 3, "lines_engine": 3, "open_ms": 1.0});
    assert_eq!(doc["layout"], right);
    // 1쪽은 "line"이 빠져 틀리고, 2쪽도 다르고, 3쪽은 정답에 없다. 줄 끝은 "orld" "hird"만 맞고 "cond"는 틀린다.
    // "line" 줄은 끝 네 글자가 정답 "secondline"과 같아 맞은 것으로 센다.
    let wrong = json!({"pages": 3, "pages_equal": false, "text_pages_right": 0, "text_pages_total": 3, "lines_right": 3, "lines_pdf": 3, "lines_engine": 4, "open_ms": 1.0});
    assert_eq!(doc["stripped"], wrong);
    assert_eq!(doc["edit"], edit);
}

#[test]
fn 겹쳐_찍힌_글자와_공백과_표기_차이는_틀린_것이_아니다() {
    let c = Corpus::new();
    c.write("samples/doc.hwpx", &hwpx(&[]));
    // 그림자처럼 거의 같은 자리에 두 번 찍힌 글
    c.write(
        "pdf/doc-2024.pdf",
        &pdf("Hancom PDF 1.3.0.550", &[&[(700, "AB 12"), (699, "AB 12")]]),
    );
    let fullwidth = json!({"open_ms": 1.0, "pages": [glyphs(&[(700, "☑ＡB\u{200b}１·─\u{e000}2")])]});
    c.write("out.json", fullwidth.to_string().as_bytes());
    let doc = &c.score(ANSWER_LAYOUT_ONLY)["documents"][0];
    assert_eq!(doc["layout"]["text_pages_right"], 1);
    assert_eq!(doc["layout"]["lines_right"], 1);
}

#[test]
fn 기호_글꼴의_글자와_원화_표시와_옛한글_낱자는_표기만_다르다() {
    let c = Corpus::new();
    c.write("samples/doc.hwpx", &hwpx(&[]));
    // 8진수 237은 Windows-1252에서 Ÿ이고 134는 역슬래시다. 한글은 기호 글꼴의 9F를 이렇게 적는다.
    let truth = pdf("Hancom PDF 1.3.0.550", &[&[(700, "\\237 \\134 1")]]);
    c.write("pdf/doc-2024.pdf", &truth);
    let own = json!({"open_ms": 1.0, "pages": [glyphs(&[(700, "\u{f09f} ₩ 1\u{1112}\u{119e}")])]});
    c.write("out.json", own.to_string().as_bytes());
    let doc = &c.score(ANSWER_LAYOUT_ONLY)["documents"][0];
    assert_eq!(doc["layout"]["text_pages_right"], 1);
    assert_eq!(doc["layout"]["lines_right"], 1);
}

#[test]
fn 한글의_수식_글꼴이_전용_코드로_적은_글자를_읽는다() {
    let c = Corpus::new();
    c.write("samples/doc.hwpx", &hwpx(&[]));
    // A는 y, B는 =, C는 2, D는 α의 전용 코드이고 E는 글자가 아닌 분수선이다.
    let meanings = "<41> <E0FD> <42> <E047> <43> <E035> <44> <E09D> <45> <E06D>";
    let own = json!({"open_ms": 1.0, "pages": [glyphs(&[(700, "y=2α")])]});
    c.write("out.json", own.to_string().as_bytes());
    let right = |font: &str| {
        let truth = pdf_in(font, meanings, "Hancom PDF 1.3.0.550", &[&[(700, "ABCDE")]]);
        c.write("pdf/doc-2024.pdf", &truth);
        c.score(ANSWER_LAYOUT_ONLY)["documents"][0]["layout"]["text_pages_right"].clone()
    };
    assert_eq!(right("/ABCDEF+HYhwpEQ"), 1);
    // 다른 글꼴의 같은 코드는 뜻을 모른다.
    assert_eq!(right("/ABCDEF+Other"), 0);
}

#[test]
fn 그림_안의_글자는_정답에_있어도_없어도_된다() {
    let c = Corpus::new();
    c.write("samples/doc.hwpx", &hwpx(&[]));
    // 같은 그림의 글자를 한글은 1쪽에서는 글자로 두었고 2쪽에서는 그림으로 굳혔다.
    let truth = pdf(
        "Hancom PDF 1.3.0.550",
        &[&[(700, "text"), (600, "figure")], &[(700, "text")]],
    );
    c.write("pdf/doc-2024.pdf", &truth);
    let mut page = glyphs(&[(700, "text")]);
    let inside = glyphs(&[(600, "figure")]);
    for glyph in inside.as_array().unwrap() {
        let mut glyph = glyph.clone();
        glyph.as_array_mut().unwrap().push(json!(true));
        page.as_array_mut().unwrap().push(glyph);
    }
    let own = json!({"open_ms": 1.0, "pages": [page, page]});
    c.write("out.json", own.to_string().as_bytes());
    let doc = &c.score(ANSWER_LAYOUT_ONLY)["documents"][0];
    assert_eq!(doc["layout"]["text_pages_right"], 2);
}

/// 1쪽에 "chart", 2쪽에 "third"를 그리는 엔진의 답
fn two_pages() -> String {
    json!({"open_ms": 1.0, "pages": [glyphs(&[(700, "chart")]), glyphs(&[(700, "third")])]}).to_string()
}

const ANSWER_LAYOUT_ONLY: &str =
    r#"case "$1" in edit) echo '{"error":"-"}';; *) cat "$(dirname "$0")/out.json";; esac"#;

#[test]
fn 정답_쪽에_글자가_없으면_그_쪽의_글자는_비교하지_않는다() {
    let c = Corpus::new();
    c.write("samples/doc.hwpx", &hwpx(&[]));
    // 한글은 차트가 있는 쪽을 통째로 이미지로 뽑는다.
    c.write(
        "pdf/doc-2024.pdf",
        &pdf("Hancom PDF 1.3.0.550", &[&[], &[(700, "third")]]),
    );
    c.write("out.json", two_pages().as_bytes());
    let doc = &c.score(ANSWER_LAYOUT_ONLY)["documents"][0];
    let expected = json!({"pages": 2, "pages_equal": true, "text_pages_right": 1, "text_pages_total": 1, "lines_right": 1, "lines_pdf": 1, "lines_engine": 1, "open_ms": 1.0});
    assert_eq!(doc["layout"], expected);
}

#[test]
fn 읽지_못한_정답의_글자는_틀린_것으로_센다() {
    let c = Corpus::new();
    c.write("samples/doc.hwpx", &hwpx(&[]));
    let good = pdf("Hancom PDF 1.3.0.550", &[&[(700, "chart")], &[(700, "third")]]);
    // 같은 길이로 바꿔 xref를 지킨다. Encoding이 없는 Type0 글꼴은 읽을 수 없다.
    let broken = String::from_utf8(good)
        .unwrap()
        .replace("/Subtype/Type1/", "/Subtype/Type0/");
    c.write("pdf/doc-2024.pdf", broken.as_bytes());
    c.write("out.json", two_pages().as_bytes());
    let result = c.score(ANSWER_LAYOUT_ONLY);
    let doc = &result["documents"][0];
    assert!(doc["pdf_unreadable"].is_string(), "{doc}");
    assert_eq!(doc["layout"]["pages_equal"], true);
    assert_eq!(
        result["summary"][0]["layout"]["text_pages"],
        json!({"right": 0, "total": 2})
    );
    // 줄이 몇 개인지 모르므로 엔진이 낸 줄 수로 분모를 대신하지 않는다.
    assert_eq!(result["summary"][0]["layout"]["lines"], json!({"right": 0, "total": 0}));
}

#[test]
fn 저장이나_편집에_실패한_문서는_유지하지_못한_것으로_센다() {
    let c = three_line_corpus();
    let edit = r#"{"tested": 2, "lines_same": 2, "pages_changed": 0, "insert_ms": [1.0], "save": {"error": "깨짐"}}"#;
    let saved = &c.score(&format!("echo '{edit}'; test $1 = edit"))["summary"][0]["edit"];
    assert_eq!(saved["save_failed"], 1);
    assert_eq!(saved["saved_pages_kept"], json!({"right": 0, "total": 1}));
    assert_eq!(saved["saved_content_same"], json!({"right": 0, "total": 1}));
    let crashed = &c.score("exit 1")["summary"][0]["edit"];
    assert_eq!(crashed["failed"], 1);
    for gate in [
        "lines_same",
        "pages_unchanged",
        "saved_pages_kept",
        "saved_content_same",
    ] {
        assert_eq!(crashed[gate], json!({"right": 0, "total": 1}), "{gate}");
    }
}

#[test]
fn 긴_쪽에서_한_줄만_넘어가도_틀린_쪽이다() {
    let c = Corpus::new();
    c.write("samples/doc.hwpx", &hwpx(&[]));
    // 30자 줄 50개 = 1,500자. 한 줄은 2%다.
    let line = "abcdefghijklmnopqrstuvwxyzabcd";
    let lines: Vec<(u32, &str)> = (0..50).map(|i| (800 - 14 * i, line)).collect();
    c.write(
        "pdf/doc-2024.pdf",
        &pdf("Hancom PDF 1.3.0.550", &[&lines, &[(700, "next")]]),
    );
    let pushed = json!({"open_ms": 1.0, "pages": [glyphs(&lines[..49]), glyphs(&[(714, line), (700, "next")])]});
    c.write("out.json", pushed.to_string().as_bytes());
    let doc = &c.score(ANSWER_LAYOUT_ONLY)["documents"][0];
    assert_eq!(doc["layout"]["text_pages_right"], 0);
    assert_eq!(doc["layout"]["lines_right"], 51);
}

#[test]
fn 실패와_시간_초과는_분모에서_빠지지_않는다() {
    let c = three_line_corpus();
    let result = c.score_within("2", r#"case "$1" in edit) echo '{"error":"save: 깨짐"}';; *) case "$2" in *samples*) sleep 30;; *) exit 3;; esac;; esac"#);
    let doc = &result["documents"][0];
    assert!(doc["layout"]["error"].as_str().unwrap().contains("시간 초과"), "{doc}");
    assert!(
        doc["stripped"]["error"].as_str().unwrap().contains("exit status: 3"),
        "{doc}"
    );
    assert_eq!(doc["edit"]["error"], "save: 깨짐");
    let group = &result["summary"][0];
    assert_eq!(group["group"], "hwpx 일반");
    assert_eq!(group["documents"], 1);
    assert_eq!(group["layout"]["failed"], 1);
    assert_eq!(group["layout"]["pages_equal"], json!({"right": 0, "total": 1}));
    // 열지 못한 문서의 정답 쪽과 줄도 틀린 것으로 센다.
    assert_eq!(group["layout"]["text_pages"], json!({"right": 0, "total": 2}));
    assert_eq!(group["layout"]["lines"], json!({"right": 0, "total": 3}));
}

#[test]
fn 목록과_다른_파일로는_채점하지_않는다() {
    let c = three_line_corpus();
    c.list();
    c.write("samples/doc.hwpx", &hwpx(&[("new", "content")]));
    let out = xtask(
        &["corpus", "--engine-command", "/usr/bin/true", "--list"],
        &[&c.path("list.toml")],
    );
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("samples/doc.hwpx의 내용이 목록을 만들 때와 다르다"),
        "{stderr}"
    );
}

#[test]
fn 목록에_적힌_보호_상태가_실제와_다르면_멈춘다() {
    let c = Corpus::new();
    c.write(
        "samples/doc.hwpx",
        &hwpx(&[("META-INF/manifest.xml", "<odf:encryption-data/>")]),
    );
    c.write("pdf/doc-2024.pdf", &pdf("Hancom PDF 1.3.0.550", &[&[(700, "a")]]));
    let (list, _) = c.list();
    c.write("list.toml", list.replace("password", "none").as_bytes());
    let out = xtask(
        &["corpus", "--engine-command", "/usr/bin/false", "--list"],
        &[&c.path("list.toml")],
    );
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("보호 상태"));
}
