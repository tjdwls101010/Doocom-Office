use crate::{ReadError, WriteError};
use std::io::{Cursor, Read, Write};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

/// 문서 하나에서 풀어 읽을 XML의 크기. 작은 파일이 메모리를 다 쓰게 만드는 압축 폭탄을 막는다. 개발용 문서에서 가장 큰 것이 13MB다.
pub const TEXT_LIMIT: u64 = 512 << 20;

/// zip 꾸러미. 바꾸지 않은 파트는 압축된 바이트까지 그대로 둔다.
#[derive(Debug)]
pub struct Package {
    bytes: Vec<u8>,
    pub names: Vec<String>,
}

impl Package {
    pub fn open(bytes: &[u8]) -> Result<Package, ReadError> {
        let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(damaged)?;
        let mut names = Vec::with_capacity(archive.len());
        for index in 0..archive.len() {
            let file = archive.by_index_raw(index).map_err(damaged)?;
            names.push(file.name().map_err(damaged)?.into_owned());
        }
        Ok(Package {
            bytes: bytes.to_vec(),
            names,
        })
    }

    pub fn has(&self, name: &str) -> bool {
        self.names.iter().any(|known| known == name)
    }

    /// `limit`은 앞으로 더 풀어도 되는 크기이고, 푼 만큼 줄어든다.
    pub fn read_text(&self, name: &str, limit: &mut u64) -> Result<String, ReadError> {
        let mut archive = ZipArchive::new(Cursor::new(&self.bytes[..])).map_err(damaged)?;
        let file = archive
            .by_name(name)
            .map_err(|error| ReadError::Damaged(format!("{name}: {error}")))?;
        let mut text = Vec::new();
        file.take(*limit + 1)
            .read_to_end(&mut text)
            .map_err(|error| ReadError::Damaged(format!("{name}: {error}")))?;
        let left = limit.checked_sub(text.len() as u64);
        *limit = left.ok_or_else(|| ReadError::Damaged(format!("{name}까지 푼 내용이 너무 크다")))?;
        String::from_utf8(text).map_err(|_| ReadError::Damaged(format!("{name}이 UTF-8이 아니다")))
    }

    /// `changed`에 있는 파트만 새 내용으로 바꾼 꾸러미
    pub fn with(&self, changed: &[(String, String)]) -> Result<Vec<u8>, WriteError> {
        if changed.is_empty() {
            return Ok(self.bytes.clone());
        }
        let mut input = ZipArchive::new(Cursor::new(&self.bytes[..])).map_err(unwritable)?;
        let mut output = ZipWriter::new(Cursor::new(Vec::with_capacity(self.bytes.len())));
        for (index, name) in self.names.iter().enumerate() {
            let file = input.by_index_raw(index).map_err(unwritable)?;
            match changed.iter().find(|(part, _)| part == name) {
                None => output.raw_copy_file(file).map_err(unwritable)?,
                Some((_, text)) => {
                    let modified = file.last_modified().unwrap_or_default();
                    let options = SimpleFileOptions::default()
                        .compression_method(CompressionMethod::Deflated)
                        .last_modified_time(modified);
                    output.start_file(name.as_str(), options).map_err(unwritable)?;
                    output.write_all(text.as_bytes()).map_err(unwritable)?;
                }
            }
        }
        Ok(output.finish().map_err(unwritable)?.into_inner())
    }
}

/// 새 꾸러미. 첫 파트는 압축하지 않는다.
pub fn create(parts: &[(String, String)]) -> Result<Vec<u8>, WriteError> {
    let mut output = ZipWriter::new(Cursor::new(vec![]));
    for (index, (name, text)) in parts.iter().enumerate() {
        let method = if index == 0 {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        let options = SimpleFileOptions::default().compression_method(method);
        output.start_file(name.as_str(), options).map_err(unwritable)?;
        output.write_all(text.as_bytes()).map_err(unwritable)?;
    }
    Ok(output.finish().map_err(unwritable)?.into_inner())
}

fn damaged(error: impl std::fmt::Display) -> ReadError {
    ReadError::Damaged(error.to_string())
}

fn unwritable(error: impl std::fmt::Display) -> WriteError {
    WriteError::Package(error.to_string())
}
