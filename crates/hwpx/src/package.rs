use crate::{
    ReadError, WriteError,
    cipher::{self, Lock},
    xml::parse,
};
use doocom_model::protection::{Password, Protection};
use std::{
    collections::HashSet,
    io::{BufReader, Cursor, Read, Seek, Write},
};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

/// 문서 하나에서 풀어 읽을 XML의 크기. 작은 파일이 메모리를 다 쓰게 만드는 압축 폭탄을 막는다. 개발용 문서에서 가장 큰 것이 13MB다.
pub const TEXT_LIMIT: u64 = 512 << 20;
/// 그림 하나를 푼 크기의 상한
const RESOURCE_LIMIT: u64 = 512 << 20;
const MANIFEST: &str = "META-INF/manifest.xml";
/// 여러 문서를 살필 때 암호 목록에서 읽을 만큼
const MANIFEST_LIMIT: u64 = 8 << 20;
/// 암호 목록의 뿌리. 암호 없는 문서에는 이것만 있다.
const MANIFEST_OPEN: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?><odf:manifest xmlns:odf="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0""#;
/// 암호 문서에서도 그대로 읽히는 파트. 한글이 저장한 문서가 그렇다.
const OPEN: [&str; 4] = ["mimetype", "version.xml", "META-INF/", "Contents/content.hpf"];
/// 암호 문서에는 두지 않는 미리보기 그림
pub const PREVIEW_IMAGE: &str = "Preview/PrvImage";

/// zip 꾸러미. 바꾸지 않은 파트는 압축된 바이트까지 그대로 둔다.
#[derive(Debug)]
pub struct Package {
    bytes: Vec<u8>,
    pub names: Vec<String>,
    known: HashSet<String>,
    pub protection: Protection,
    locks: Vec<Lock>,
}

/// 폴더 항목은 파트가 아니다. 다른 압축 프로그램이 넣는다.
fn is_open(name: &str) -> bool {
    name.ends_with('/') || OPEN.iter().any(|known| name.starts_with(known))
}

/// 암호가 걸린 파트가 있는가. 목차와 암호 목록만 읽는다. 폴더의 문서 수백 개를 살필 때 통째로 읽지 않게 한다.
pub fn is_locked(file: impl Read + Seek) -> Result<bool, ReadError> {
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(damaged)?;
    let Ok(manifest) = archive.by_name(MANIFEST) else {
        return Ok(false);
    };
    let mut text = String::new();
    manifest
        .take(MANIFEST_LIMIT)
        .read_to_string(&mut text)
        .map_err(|error| ReadError::Damaged(format!("{MANIFEST}: {error}")))?;
    let mut elements = crate::xml::ELEMENT_LIMIT;
    let locks = cipher::read(&parse(MANIFEST, &text, &mut elements)?, &text)?;
    Ok(locks.iter().any(|lock| archive.index_for_name(&lock.name).is_some()))
}

impl Package {
    pub fn open(bytes: &[u8], password: Option<&Password>) -> Result<Package, ReadError> {
        let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(damaged)?;
        let mut names = Vec::with_capacity(archive.len());
        for index in 0..archive.len() {
            let file = archive.by_index_raw(index).map_err(damaged)?;
            names.push(file.name().map_err(damaged)?.into_owned());
        }
        let mut package = Package {
            bytes: bytes.to_vec(),
            known: names.iter().cloned().collect(),
            names,
            protection: Protection::None,
            locks: vec![],
        };
        if package.has(MANIFEST) {
            let text = package.read_text(MANIFEST, &mut TEXT_LIMIT.clone())?;
            let mut elements = crate::xml::ELEMENT_LIMIT;
            package.locks = cipher::read(&parse(MANIFEST, &text, &mut elements)?, &text)?;
        }
        if let Some(lock) = package.locks.iter().find(|lock| package.has(&lock.name)) {
            let password = password.ok_or(ReadError::Encrypted)?;
            let data = package.raw(&lock.name, RESOURCE_LIMIT)?;
            lock.check(&data, password)?;
            package.protection = Protection::Password(password.clone());
        }
        Ok(package)
    }

    pub fn has(&self, name: &str) -> bool {
        self.known.contains(name)
    }

    /// `limit`은 앞으로 더 풀어도 되는 크기이고, 푼 만큼 줄어든다.
    pub fn read_text(&self, name: &str, limit: &mut u64) -> Result<String, ReadError> {
        let text = self.inflate(name, limit)?;
        String::from_utf8(text).map_err(|_| ReadError::Damaged(format!("{name}이 UTF-8이 아니다")))
    }

    pub fn read_bytes(&self, name: &str) -> Result<Vec<u8>, ReadError> {
        self.inflate(name, &mut RESOURCE_LIMIT.clone())
    }

    /// zip에서 꺼낸 바이트. 암호 문서면 아직 잠긴 것이다. 많아야 `limit`보다 하나 더 준다.
    fn raw(&self, name: &str, limit: u64) -> Result<Vec<u8>, ReadError> {
        let failed = |error: &dyn std::fmt::Display| ReadError::Damaged(format!("{name}: {error}"));
        let mut archive = ZipArchive::new(Cursor::new(&self.bytes[..])).map_err(damaged)?;
        let file = archive.by_name(name).map_err(|error| failed(&error))?;
        let mut data = Vec::new();
        file.take(limit + 1)
            .read_to_end(&mut data)
            .map_err(|error| failed(&error))?;
        Ok(data)
    }

    fn inflate(&self, name: &str, limit: &mut u64) -> Result<Vec<u8>, ReadError> {
        let mut data = self.raw(name, *limit)?;
        if let (Protection::Password(password), Some(lock)) =
            (&self.protection, self.locks.iter().find(|lock| lock.name == name))
        {
            let own = lock.open(&data, password, *limit + 1);
            data = own.ok_or_else(|| ReadError::Damaged(format!("{name}의 암호를 풀지 못했다")))?;
        }
        let left = limit.checked_sub(data.len() as u64);
        *limit = left.ok_or_else(|| ReadError::Damaged(format!("{name}까지 푼 내용이 너무 크다")))?;
        Ok(data)
    }

    /// `changed`에 있는 파트만 새 내용으로 바꾸고, 없던 파트는 끝에 더하고, `removed`의 파트를 뺀 꾸러미. 보호가 바뀌었으면 모든 파트를 새로 잠그거나 푼다.
    pub fn with(
        &self,
        changed: &[(String, Vec<u8>)],
        removed: &[String],
        protection: &Protection,
    ) -> Result<Vec<u8>, WriteError> {
        let same = *protection == self.protection;
        if same && changed.is_empty() && removed.is_empty() {
            return Ok(self.bytes.clone());
        }
        let password = match protection {
            Protection::None => None,
            Protection::Password(password) => Some(password),
            Protection::Distribution { .. } => return Err(WriteError::Distribution),
        };
        let locks = self
            .locks
            .iter()
            .filter(|lock| !removed.contains(&lock.name))
            .cloned()
            .collect();
        let mut writer = PackageWriter {
            zip: ZipWriter::new(Cursor::new(Vec::with_capacity(self.bytes.len()))),
            password,
            locks: if same { locks } else { vec![] },
        };
        // 암호 목록은 파트를 모두 잠근 뒤에 적는다.
        let lists_locks = !same || password.is_some();
        let mut input = ZipArchive::new(Cursor::new(&self.bytes[..])).map_err(unwritable)?;
        for (index, name) in self.names.iter().enumerate() {
            let file = input.by_index_raw(index).map_err(unwritable)?;
            let options = SimpleFileOptions::default().last_modified_time(file.last_modified().unwrap_or_default());
            let own = changed.iter().find(|(part, _)| part == name);
            // 암호를 걸어도 첫 쪽이 읽히면 안 된다.
            let hidden = !same && password.is_some() && name.starts_with(PREVIEW_IMAGE);
            if hidden || (lists_locks && name == MANIFEST) || removed.contains(name) {
                continue;
            } else if let Some((_, data)) = own {
                writer.put(name, data, options)?;
            } else if same || is_open(name) {
                writer.zip.raw_copy_file(file).map_err(unwritable)?;
            } else {
                writer.put(name, &self.read_bytes(name).map_err(unwritable)?, options)?;
            }
        }
        for (name, data) in changed.iter().filter(|(part, _)| !self.has(part)) {
            writer.put(name, data, SimpleFileOptions::default())?;
        }
        if lists_locks {
            let entries: String = writer.locks.iter().map(|lock| &lock.entry[..]).collect();
            let manifest = format!("{MANIFEST_OPEN}>{entries}</odf:manifest>");
            writer.put(MANIFEST, manifest.as_bytes(), SimpleFileOptions::default())?;
        }
        Ok(writer.zip.finish().map_err(unwritable)?.into_inner())
    }
}

/// 파트를 하나씩 적으며, 암호 문서면 잠그고 푸는 데 필요한 값을 모은다.
struct PackageWriter<'a> {
    zip: ZipWriter<Cursor<Vec<u8>>>,
    password: Option<&'a Password>,
    locks: Vec<Lock>,
}

impl PackageWriter<'_> {
    fn put(&mut self, name: &str, content: &[u8], options: SimpleFileOptions) -> Result<(), WriteError> {
        let Some(password) = self.password.filter(|_| !is_open(name)) else {
            let options = options.compression_method(CompressionMethod::Deflated);
            self.zip.start_file(name, options).map_err(unwritable)?;
            return self.zip.write_all(content).map_err(unwritable);
        };
        let (data, lock) = Lock::close(name, &media_type(name), content, password).map_err(unwritable)?;
        // 깨진 문서의 목록에는 같은 파트가 여러 번 있을 수 있다. 옛 값이 남으면 그 파트를 풀지 못한다.
        let at = self.locks.iter().position(|known| known.name == name);
        self.locks.retain(|known| known.name != name);
        self.locks.insert(at.unwrap_or(self.locks.len()), lock);
        // 잠그기 전에 이미 압축했다.
        let options = options.compression_method(CompressionMethod::Stored);
        self.zip.start_file(name, options).map_err(unwritable)?;
        self.zip.write_all(&data).map_err(unwritable)
    }
}

fn media_type(name: &str) -> String {
    let extension = name
        .rsplit_once('.')
        .map_or(String::new(), |(_, own)| own.to_lowercase());
    match &extension[..] {
        "xml" => "application/xml".into(),
        "txt" => "text/plain".into(),
        "ole" => "application/ole".into(),
        _ if name.starts_with("BinData/") => format!("image/{extension}"),
        _ => "application/octet-stream".into(),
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
