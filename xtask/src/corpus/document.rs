//! 채점에 필요한 만큼만 아는 두 파일 형식: 무엇인지 알아내기와, 저장된 줄 정보 지우기.
//!
//! 제품의 hwp5·hwpx crate를 쓰지 않는다. 채점기가 채점 대상의 실수를 물려받으면 안 되기 때문이다.

use anyhow::{Context, Result, bail};
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use regex::bytes::Regex;
use serde::{Deserialize, Serialize};
use std::{
    io::{Cursor, Read, Write},
    path::Path,
};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Format {
    Hwp,
    Hwpx,
    /// HWP 3.x, HML, 또는 한글 문서가 아닌 것
    OutOfScope,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Protection {
    None,
    Password,
    Distribution,
}

const FLAG_COMPRESSED: u32 = 1;
const FLAG_PASSWORD: u32 = 1 << 1;
const FLAG_DISTRIBUTION: u32 = 1 << 2;

/// 확장자가 아니라 내용으로 판별한다.
pub fn identify(bytes: &[u8]) -> (Format, Protection) {
    if let Ok(mut zip) = ZipArchive::new(Cursor::new(bytes)) {
        if zip.index_for_name("Contents/section0.xml").is_none() {
            return (Format::OutOfScope, Protection::None);
        }
        let encrypted = zip
            .by_name("META-INF/manifest.xml")
            .ok()
            .and_then(|file| std::io::read_to_string(file).ok())
            .is_some_and(|manifest| manifest.contains("encryption-data"));
        return (
            Format::Hwpx,
            if encrypted {
                Protection::Password
            } else {
                Protection::None
            },
        );
    }
    match hwp_flags(bytes) {
        Ok(flags) if flags & FLAG_PASSWORD != 0 => (Format::Hwp, Protection::Password),
        Ok(flags) if flags & FLAG_DISTRIBUTION != 0 => (Format::Hwp, Protection::Distribution),
        Ok(_) => (Format::Hwp, Protection::None),
        Err(_) => (Format::OutOfScope, Protection::None),
    }
}

fn hwp_flags(bytes: &[u8]) -> Result<u32> {
    let mut header = [0u8; 40];
    cfb::CompoundFile::open(Cursor::new(bytes))?
        .open_stream("/FileHeader")?
        .read_exact(&mut header)?;
    if !header.starts_with(b"HWP Document File") {
        bail!("HWP 5.0 문서가 아니다");
    }
    Ok(u32::from_le_bytes([header[36], header[37], header[38], header[39]]))
}

/// 한글이 저장한 줄 정보를 지운 사본. 스스로 조판하는 실력만 재는 데 쓴다.
pub fn strip_stored_lines(bytes: &[u8]) -> Result<Vec<u8>> {
    match identify(bytes) {
        (_, Protection::Password) => bail!("암호 문서의 줄 정보는 지울 수 없다"),
        (_, Protection::Distribution) => bail!("배포용 문서의 줄 정보는 지울 수 없다"),
        (Format::Hwpx, _) => strip_hwpx(bytes),
        (Format::Hwp, _) => strip_hwp(bytes),
        (Format::OutOfScope, _) => bail!("HWP 5.0이나 HWPX가 아니다"),
    }
}

/// rhwp가 저장한 파일에 자기가 다시 읽으려고 남기는 표시. 한글이 저장한 파일에는 없다.
fn left_by_rhwp(entry: &str) -> bool {
    ["META-INF/rhwp-", "RhwpLineSegTags", "RhwpHwpxOrigin", "XhwpHwpxOrigin"]
        .iter()
        .any(|mark| entry.starts_with(mark))
}

fn entry_name(path: &Path) -> String {
    path.to_string_lossy().trim_start_matches('/').to_owned()
}

/// 한글이 아니라 rhwp가 마지막으로 저장한 문서인가. 한글의 저장 습관을 배울 때는 써서 안 된다.
/// 성진: 표시를 남기지 않던 옛 rhwp의 파일은 알아보지 못한다. 한글이 저장한 문서의 규칙이 몇 개의 예외로 깨지면 그 파일을 먼저 의심한다.
pub fn saved_by_rhwp(bytes: &[u8]) -> bool {
    if let Ok(mut zip) = ZipArchive::new(Cursor::new(bytes)) {
        return (0..zip.len()).any(|i| {
            zip.by_index(i)
                .is_ok_and(|f| f.name().is_ok_and(|name| left_by_rhwp(&name)))
        });
    }
    cfb::CompoundFile::open(Cursor::new(bytes)).is_ok_and(|file| {
        file.read_root_storage()
            .any(|entry| left_by_rhwp(&entry_name(entry.path())))
    })
}

fn strip_hwpx(bytes: &[u8]) -> Result<Vec<u8>> {
    let has_paragraphs = regex::Regex::new(r"(^|/)(section|masterpage)\d+\.xml$")?;
    let lines = Regex::new(r"(?s)<(?:\w+:)?linesegarray\b[^>]*/>|<(?:\w+:)?linesegarray\b.*?</(?:\w+:)?linesegarray>")?;
    let mut input = ZipArchive::new(Cursor::new(bytes))?;
    let mut output = ZipWriter::new(Cursor::new(vec![]));
    for index in 0..input.len() {
        let mut file = input.by_index(index)?;
        let name = file.name()?.into_owned();
        if left_by_rhwp(&name) {
            continue;
        }
        if !has_paragraphs.is_match(&name) {
            output.raw_copy_file(file)?;
            continue;
        }
        let mut xml = vec![];
        file.read_to_end(&mut xml)?;
        output.start_file(
            name,
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
        )?;
        output.write_all(&lines.replace_all(&xml, &b""[..]))?;
    }
    Ok(output.finish()?.into_inner())
}

const PARA_HEADER: u32 = 66;
const PARA_LINE_SEG: u32 = 69;
/// 문단 머리에서 줄 개수(2바이트)의 자리
const LINE_COUNT_AT: usize = 16;

fn strip_hwp(bytes: &[u8]) -> Result<Vec<u8>> {
    let compressed = hwp_flags(bytes)? & FLAG_COMPRESSED != 0;
    let mut file = cfb::CompoundFile::open(Cursor::new(bytes.to_vec()))?;
    let sections: Vec<_> = file
        .read_storage("/BodyText")?
        .map(|entry| entry.path().to_owned())
        .collect();
    for path in sections {
        let mut data = vec![];
        file.open_stream(&path)?.read_to_end(&mut data)?;
        if compressed {
            let mut plain = vec![];
            DeflateDecoder::new(&data[..])
                .read_to_end(&mut plain)
                .context("구역의 압축을 풀지 못했다")?;
            data = plain;
        }
        let mut data = strip_records(&data)?;
        if compressed {
            let mut encoder = DeflateEncoder::new(vec![], Compression::default());
            encoder.write_all(&data)?;
            data = encoder.finish()?;
        }
        file.create_stream(&path)?.write_all(&data)?;
    }
    // 배포용이 아닌 문서에 남은 ViewText는 본문의 옛 사본이다.
    let leftovers: Vec<_> = file
        .walk()
        .filter(|entry| entry.is_stream())
        .map(|entry| entry.path().to_owned())
        .filter(|path| left_by_rhwp(&entry_name(path)) || path.starts_with("/ViewText"))
        .collect();
    for path in leftovers {
        file.remove_stream(path)?;
    }
    file.flush()?;
    Ok(file.into_inner().into_inner())
}

fn strip_records(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len());
    let mut at = 0;
    while at < data.len() {
        let start = at;
        let word = u32::from_le_bytes(take(data, &mut at)?);
        let mut size = (word >> 20) as usize;
        if size == 0xFFF {
            size = u32::from_le_bytes(take(data, &mut at)?) as usize;
        }
        let body = at;
        at = body
            .checked_add(size)
            .filter(|end| *end <= data.len())
            .context("레코드가 구역 끝을 넘는다")?;
        let tag = word & 0x3FF;
        if tag == PARA_LINE_SEG {
            continue;
        }
        let copied = out.len();
        out.extend_from_slice(&data[start..at]);
        if tag == PARA_HEADER && size >= LINE_COUNT_AT + 2 {
            let count = copied + (body - start) + LINE_COUNT_AT;
            out[count..count + 2].fill(0);
        }
    }
    Ok(out)
}

fn take(data: &[u8], at: &mut usize) -> Result<[u8; 4]> {
    let bytes = data.get(*at..*at + 4).context("레코드 머리가 잘렸다")?;
    *at += 4;
    Ok(bytes.try_into()?)
}
