use crate::{
    ReadError, WriteError,
    cipher::{self, Key, Unlocked, WrongKey},
    docinfo,
    record::{u16_at, u32_at},
    sectors,
};
use cfb::{CompoundFile, Version};
use doocom_model::{
    protection::{Password, Protection},
    save,
};
use flate2::{Compression, Crc, Decompress, FlushDecompress, Status, write::DeflateEncoder};
use std::{
    borrow::Cow,
    io::{BufReader, Cursor, Read, Seek, Write},
    panic::{AssertUnwindSafe, catch_unwind},
};

/// 문서 하나에서 푼 스트림을 모두 더한 크기의 상한. 작은 파일이 메모리를 다 쓰게 만드는 압축 폭탄을 막는다.
const INFLATED_LIMIT: usize = 512 << 20;

const MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
const FILE_HEADER: &str = "/FileHeader";
const SIGNATURE: &[u8] = b"HWP Document File";
const COMPRESSED: u32 = 1;
const PASSWORD: u32 = 1 << 1;
const DISTRIBUTION: u32 = 1 << 2;
/// 변경 추적 문서. 켜져 있으면 한글은 `REVIEW`에 둔 본문을 읽고 `/BodyText`를 보지 않는다.
const TRACKED: u32 = 1 << 14;
/// 우리가 풀 수 없는 보안(명세 표 3)과, 그것을 부르는 말
const SEALED: [(u32, &str); 3] = [
    (1 << 4, "DRM 보안 문서"),
    (1 << 8, "공인 인증서로 암호화한 문서"),
    (1 << 10, "공인 인증서 DRM 보안 문서"),
];
/// 배포용 문서의 진짜 본문이나, 변경 추적 문서의 지운 글까지 든 본문이 있는 곳
const REVIEW: &str = "/ViewText";
/// 파일 인식 정보에서 암호 방식의 번호가 있는 자리와, 지원하는 번호(한글 7.0부터)
const METHOD_AT: usize = 44;
const METHOD: u32 = 4;
const DOC_INFO: &str = "/DocInfo";
/// 암호 문서에서도 그대로 읽히는 스트림. 한글 2024가 저장한 문서가 그렇다.
const OPEN: [&str; 3] = [FILE_HEADER, "/\u{5}HwpSummaryInformation", "/DocOptions/"];
/// 암호 문서에는 두지 않는 미리보기
pub const PREVIEWS: [&str; 2] = ["/PrvText", PREVIEW_IMAGE];
pub const PREVIEW_IMAGE: &str = "/PrvImage";

const SCRIPT: &str = "/Scripts/DefaultJScript";
/// 이어 찍을 문서의 길. 첫 글자가 비면 없는 것이고, 한글은 그 뒤에 지난 길을 남겨 두기도 한다.
const LINKED: &str = "/DocOptions/_LinkDoc";

/// 한글이 늘 만드는, 내용이 빈 스트림과 압축 여부: 글이 없는 스크립트, 그 판, 이어 찍을 문서가 없는 설정. 개발용 문서 645개 가운데 622개에 있다.
const EMPTY_STREAMS: [(&str, &[u8], bool); 3] = [
    (
        SCRIPT,
        &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF],
        true,
    ),
    ("/Scripts/JScriptVersion", &[1, 0, 0, 0, 0, 0, 0, 0], true),
    (LINKED, &[0; 524], false),
];

/// 글자 수와 UTF-16 글이 네 번(머리, 본문, 앞에 할 일, 뒤에 할 일) 이어지고 -1로 끝난다.
fn is_idle_script(bytes: &[u8]) -> bool {
    let mut rest = bytes;
    for _ in 0..4 {
        let Some((count, after)) = rest.split_first_chunk::<4>() else {
            return false;
        };
        let length = (u32::from_le_bytes(*count) as usize).checked_mul(2);
        let Some((text, after)) = length.and_then(|length| after.split_at_checked(length)) else {
            return false;
        };
        let units: Vec<u16> = text
            .as_chunks::<2>()
            .0
            .iter()
            .map(|own| u16::from_le_bytes(*own))
            .collect();
        if !save::is_idle_macro(&String::from_utf16_lossy(&units)) {
            return false;
        }
        rest = after;
    }
    rest == [0xFF; 4]
}

/// 여러 스트림을 담은 복합 파일. 바꾸지 않은 스트림은 건드리지 않는다.
#[derive(Debug)]
pub struct Container {
    bytes: Vec<u8>,
    pub names: Vec<String>,
    /// 파일 인식 정보의 길이
    pub header_size: usize,
    compressed: bool,
    /// 지운 글까지 든 본문을 `REVIEW`에 따로 둔 변경 추적 문서인가
    is_tracked: bool,
    pub protection: Protection,
    /// 암호 문서의 열쇠와, 스트림 뒤에 붙어 있던 표시
    key: Option<Key>,
    mark: Option<[u8; 4]>,
}

/// 푼 스트림
#[derive(Debug)]
pub struct Stream {
    pub bytes: Vec<u8>,
    /// 압축된 내용 뒤에 원본의 CRC32와 길이가 붙어 있는가. 한글의 여러 판이 이렇게 적는다.
    checksum: bool,
}

fn is_open(name: &str) -> bool {
    OPEN.iter().chain(&PREVIEWS).any(|known| name.starts_with(known))
}

/// 새 내용으로 바꾸거나 새로 만들 스트림
#[derive(Debug)]
pub struct Changed {
    pub name: String,
    content: Vec<u8>,
    /// 압축한 내용 뒤에 CRC32와 길이를 붙인다.
    checksum: bool,
}

impl Changed {
    pub fn new(name: &str, original: Option<&Stream>, content: Vec<u8>) -> Self {
        Changed {
            name: name.into(),
            content,
            checksum: original.is_some_and(|original| original.checksum),
        }
    }
}

type File<'a> = CompoundFile<Cursor<&'a [u8]>>;
/// 스트림의 이름, 파일에 적을 바이트, 압축하기 전의 내용을 받아 잠근다.
type Lock<'a> = dyn Fn(&str, Vec<u8>, &[u8]) -> Vec<u8> + 'a;

/// 암호가 걸렸는가. 표시만으로 알 수 없으면 없다.
pub fn is_locked(file: impl Read + Seek) -> Option<bool> {
    let mut file = CompoundFile::open(BufReader::new(file)).ok()?;
    let mut header = vec![];
    file.open_stream(FILE_HEADER)
        .ok()?
        .take(256)
        .read_to_end(&mut header)
        .ok()?;
    let flags = u32_at(&header, 36).filter(|_| header.starts_with(SIGNATURE))?;
    let is_sealed = SEALED.iter().any(|(bit, _)| flags & bit != 0);
    (!is_sealed).then_some(flags & PASSWORD != 0)
}

impl Container {
    pub fn open(bytes: &[u8], password: Option<&Password>) -> Result<Container, ReadError> {
        if !bytes.starts_with(&MAGIC) {
            return Err(ReadError::NotHwp5);
        }
        let mended = match CompoundFile::open(Cursor::new(bytes)) {
            Ok(_) => None,
            Err(error) => Some(sectors::mended(bytes).ok_or_else(|| damaged(error))?),
        };
        let bytes = mended.as_deref().unwrap_or(bytes);
        let mut file = CompoundFile::open(Cursor::new(bytes)).map_err(damaged)?;
        if !file.is_stream(FILE_HEADER) {
            return Err(ReadError::NotHwp5);
        }
        let header = raw(&mut file, FILE_HEADER, bytes.len())?;
        // 버전은 0xMMnnPPrr이고 MM이 다르면 구조가 다른 형식이다.
        if !header.starts_with(SIGNATURE) || header.get(35) != Some(&5) {
            return Err(ReadError::NotHwp5);
        }
        let flags = u32_at(&header, 36).ok_or_else(|| ReadError::Damaged("파일 인식 정보가 잘렸다".into()))?;
        let streams = file.walk().filter(cfb::Entry::is_stream);
        let mut container = Container {
            names: streams.map(|entry| entry.path().display().to_string()).collect(),
            header_size: header.len(),
            bytes: bytes.to_vec(),
            compressed: flags & COMPRESSED != 0,
            is_tracked: flags & (TRACKED | DISTRIBUTION) == TRACKED,
            protection: Protection::None,
            key: None,
            mark: None,
        };
        // 표시만 남고 잠기지 않은 문서는 연다.
        if let Some((_, name)) = SEALED.iter().find(|(bit, _)| flags & bit != 0)
            && !container.has_plain_info()
        {
            return Err(ReadError::UnknownEncryption((*name).into()));
        }
        if flags & PASSWORD != 0 {
            let method = u32_at(&header, METHOD_AT).unwrap_or(0);
            if method != METHOD {
                return Err(ReadError::UnknownEncryption(format!("암호 방식 {method}번")));
            }
            let password = password.ok_or(ReadError::Encrypted)?;
            let key = Key::new(password);
            // 문서 정보가 깨졌으면 본문의 확인값으로 암호를 가린다.
            let section = container.names.iter().find(|name| name.starts_with("/BodyText/"));
            for name in [DOC_INFO].into_iter().chain(section.map(|name| &name[..])) {
                let data = raw(&mut file, name, bytes.len())?;
                container.mark = key.unlock(&data).map_err(|WrongKey| ReadError::WrongPassword)?.mark;
                if container.mark.is_some() {
                    break;
                }
            }
            container.key = Some(key);
            container.protection = Protection::Password(password.clone());
            // 뒤에 붙은 확인값이 없는 문서는 풀린 내용이 말이 되는지로 안다.
            if container.mark.is_none() && !container.has_plain_info() {
                return Err(ReadError::WrongPassword);
            }
        }
        if flags & DISTRIBUTION != 0 {
            let sections = container.names.iter().find(|name| name.starts_with("/ViewText/"));
            let first = sections.ok_or_else(|| ReadError::Damaged("배포용 문서에 본문이 없다".into()))?;
            let (_, options) = cipher::open_distributed(first, &raw(&mut file, first, bytes.len())?)?;
            container.protection = Protection::Distribution {
                no_copy: options & 1 != 0,
                no_print: options & 2 != 0,
            };
        }
        Ok(container)
    }

    /// 문서 정보가 말이 되는 내용으로 풀리는가. 문서 속성의 레코드로 시작한다.
    fn has_plain_info(&self) -> bool {
        let info = self.read(&[DOC_INFO.into()]);
        info.is_ok_and(|info| info.iter().all(|info| info.bytes.starts_with(&[0x10, 0])))
    }

    /// 구역 스트림이 있는 곳. 배포용 문서는 진짜 본문을 따로 숨겨 두고 이 자리에는 안내 글을 둔다.
    pub fn section_folder(&self) -> &'static str {
        match self.protection {
            Protection::Distribution { .. } => REVIEW,
            _ => "/BodyText",
        }
    }

    /// 변경 추적 문서가 따로 둔, 지운 글까지 든 본문
    pub fn is_review(&self, name: &str) -> bool {
        self.is_tracked && name.strip_prefix(REVIEW).is_some_and(|rest| rest.starts_with('/'))
    }

    /// 암호를 푼 스트림
    fn unlocked(&self, file: &mut File, name: &str) -> Result<Unlocked, ReadError> {
        let data = raw(file, name, self.bytes.len())?;
        let plain = |data| Unlocked {
            data,
            mark: None,
            sum: None,
        };
        if matches!(self.protection, Protection::Distribution { .. }) && name.starts_with("/ViewText/") {
            return Ok(plain(cipher::open_distributed(name, &data)?.0));
        }
        match &self.key {
            Some(key) if !is_open(name) => {
                let own = key.unlock(&data);
                own.map_err(|WrongKey| ReadError::Damaged(format!("{name}의 암호를 풀지 못했다")))
            }
            _ => Ok(plain(data)),
        }
    }

    /// 스트림의 내용. 암호 문서는 압축하지 않는다고 적힌 그림도 압축해 넣으므로, 암호문과 함께 적힌 CRC32로 가린다.
    fn content(&self, name: &str, own: &Unlocked, compressed: bool, limit: usize) -> Result<Stream, ReadError> {
        let whole = || Stream {
            bytes: own.data.clone(),
            checksum: false,
        };
        match own.sum {
            _ if compressed => inflate(name, &own.data, limit),
            Some(sum) => {
                let content = inflate(name, &own.data, limit).ok();
                Ok(content
                    .filter(|content| cipher::crc(&content.bytes) == sum)
                    .unwrap_or_else(whole))
            }
            None => Ok(whole()),
        }
    }

    /// 이름대로 읽어 푼다. 크기의 상한은 모두 더한 것에 건다.
    pub fn read(&self, names: &[String]) -> Result<Vec<Stream>, ReadError> {
        let mut file = CompoundFile::open(Cursor::new(&self.bytes[..])).map_err(damaged)?;
        let mut left = INFLATED_LIMIT;
        let mut streams = vec![];
        for name in names {
            let own = self.unlocked(&mut file, name)?;
            let stream = self.content(name, &own, self.compressed, left)?;
            left = left.checked_sub(stream.bytes.len()).ok_or_else(|| too_big(name))?;
            streams.push(stream);
        }
        Ok(streams)
    }

    /// 한글이 늘 만드는 스트림이고 내용이 없는가. 그러면 내용이 아니라 뼈대다.
    pub fn is_empty_stream(&self, name: &str) -> bool {
        let known = EMPTY_STREAMS.iter().find(|(own, ..)| *own == name);
        let Some((_, content, compressed)) = known else {
            return false;
        };
        let own = self.read_binary(name, Some(*compressed && self.compressed));
        own.is_ok_and(|own| {
            own == *content
                || match name {
                    LINKED => own.starts_with(&[0, 0]),
                    SCRIPT => is_idle_script(&own),
                    _ => false,
                }
        })
    }

    /// 압축하지 않는 스트림
    pub fn read_plain(&self, name: &str) -> Result<Vec<u8>, ReadError> {
        let mut file = CompoundFile::open(Cursor::new(&self.bytes[..])).map_err(damaged)?;
        raw(&mut file, name, self.bytes.len())
    }

    /// 그림이나 OLE 개체 하나. `compressed`가 없으면 파일 전체를 따른다.
    pub fn read_binary(&self, name: &str, compressed: Option<bool>) -> Result<Vec<u8>, ReadError> {
        let mut file = CompoundFile::open(Cursor::new(&self.bytes[..])).map_err(damaged)?;
        let own = self.unlocked(&mut file, name)?;
        let compressed = compressed.unwrap_or(self.compressed);
        Ok(self.content(name, &own, compressed, INFLATED_LIMIT)?.bytes)
    }

    /// `changed`에 있는 스트림만 새 내용으로 바꾸고, `removed`를 지우고, 그림과 OLE 개체를 더한 파일. `plain`은 압축하지 않는 스트림이다. 보호가 바뀌었으면 모든 스트림을 새로 잠그거나 푼다. `uncompressed`는 파일과 달리 압축하지 않는다고 적힌 그림들이다.
    pub fn with(
        &self,
        changed: &[Changed],
        removed: &[String],
        added: &[(String, Vec<u8>)],
        plain: &[(&str, Vec<u8>)],
        protection: &Protection,
        uncompressed: &[&str],
    ) -> Result<Vec<u8>, WriteError> {
        // `cfb`는 할당표가 깨진 파일의 옛 자리를 비우다가 패닉한다. 읽히는 문서라 여기까지 온다.
        let write = AssertUnwindSafe(|| self.rebuilt(changed, removed, added, plain, protection, uncompressed));
        catch_unwind(write).unwrap_or_else(|_| {
            Err(WriteError::Package(
                "파일의 뼈대가 깨져 고쳐 쓰지 못한다. 다른 형식으로 저장한다".into(),
            ))
        })
    }

    fn rebuilt(
        &self,
        changed: &[Changed],
        removed: &[String],
        added: &[(String, Vec<u8>)],
        plain: &[(&str, Vec<u8>)],
        protection: &Protection,
        uncompressed: &[&str],
    ) -> Result<Vec<u8>, WriteError> {
        const BINARIES: &str = "/BinData";
        let same = *protection == self.protection;
        if same && changed.is_empty() && removed.is_empty() && added.is_empty() && plain.is_empty() {
            return Ok(self.bytes.clone());
        }
        let distributed = |protection: &Protection| matches!(protection, Protection::Distribution { .. });
        if distributed(&self.protection) || distributed(protection) {
            return Err(WriteError::Distribution);
        }
        let new_key = protection.password().filter(|_| !same).map(Key::new);
        let key = if same { self.key.as_ref() } else { new_key.as_ref() };
        let lock = |name: &str, data: Vec<u8>, content: &[u8]| match key {
            Some(key) if !is_open(name) => key.lock(&data, content, self.mark),
            _ => data,
        };
        let mut bytes = match same {
            true if sectors::is_sound(&self.bytes) => self.bytes.clone(),
            // 스트림들이 섹터를 나누어 쓰는 파일은 하나를 고치면 다른 것이 깨진다. 빈 파일에 하나씩 옮긴 다음 고친다.
            true => self.apart()?,
            false => self.relocked(&lock, protection, uncompressed)?,
        };
        bytes.truncate(covered_length(&bytes));
        let mut file = CompoundFile::open(Cursor::new(bytes)).map_err(unwritable)?;
        // 암호를 걸면서 이미 뺀 미리보기는 없다.
        let was_dropped = |name: &str| !same && protection.password().is_some() && PREVIEWS.contains(&name);
        for name in removed.iter().filter(|name| !was_dropped(name)) {
            wipe(&mut file, name)?;
            file.remove_stream(name).map_err(unwritable)?;
        }
        if removed.iter().any(|name| self.is_review(name)) {
            file.remove_storage(REVIEW).map_err(unwritable)?;
            let mut header = vec![];
            let mut own = file.open_stream(FILE_HEADER).map_err(unwritable)?;
            own.read_to_end(&mut header).map_err(unwritable)?;
            let flags = u32_at(&header, 36).unwrap_or(0) & !TRACKED;
            header[36..40].copy_from_slice(&flags.to_le_bytes());
            put(&mut file, FILE_HEADER, &header)?;
        }
        for Changed {
            name,
            content,
            checksum,
        } in changed
        {
            let fitted = match name == DOC_INFO && !same {
                true => docinfo::with_noise(content, key.is_some()).map_err(unwritable)?,
                false => None,
            };
            let content = fitted.map_or(Cow::Borrowed(content), Cow::Owned);
            let data = if self.compressed {
                deflate(&content, *checksum).map_err(unwritable)?
            } else {
                content.to_vec()
            };
            put(&mut file, name, &lock(name, data, &content))?;
        }
        let hidden = |name: &str| key.is_some() && PREVIEWS.contains(&name);
        for (name, content) in plain.iter().filter(|(name, _)| !hidden(name)) {
            put(&mut file, name, content)?;
        }
        if !added.is_empty() && !file.is_storage(BINARIES) {
            file.create_storage(BINARIES).map_err(unwritable)?;
        }
        for (name, content) in added {
            let data = match self.compressed {
                true => deflate(content, false).map_err(unwritable)?,
                false => content.clone(),
            };
            put(&mut file, name, &lock(name, data, content))?;
        }
        file.flush().map_err(unwritable)?;
        Ok(file.into_inner().into_inner())
    }

    /// 스트림마다 제 섹터를 따로 가진 파일. 내용은 그대로다.
    fn apart(&self) -> Result<Vec<u8>, WriteError> {
        let mut original = CompoundFile::open(Cursor::new(&self.bytes[..])).map_err(unwritable)?;
        let mut file = empty()?;
        for storage in original.walk().filter(|entry| !entry.is_stream() && !entry.is_root()) {
            file.create_storage(storage.path()).map_err(unwritable)?;
            file.set_storage_clsid(storage.path(), *storage.clsid())
                .map_err(unwritable)?;
        }
        for name in &self.names {
            let own = raw(&mut original, name, self.bytes.len());
            let own = own.map_err(|error| WriteError::Package(error.to_string()))?;
            put(&mut file, name, &own)?;
        }
        file.flush().map_err(unwritable)?;
        Ok(file.into_inner().into_inner())
    }

    /// 모든 스트림의 보호를 바꾼 파일. 옛 파일 위에 덮어쓰면 빈 섹터에 암호를 걸기 전의 내용이 남으므로 빈 파일에 새로 담는다.
    fn relocked(&self, lock: &Lock<'_>, protection: &Protection, uncompressed: &[&str]) -> Result<Vec<u8>, WriteError> {
        let unreadable = |error: ReadError| WriteError::Package(error.to_string());
        let locks = protection.password().is_some();
        let mut original = CompoundFile::open(Cursor::new(&self.bytes[..])).map_err(unwritable)?;
        let mut file = empty()?;
        for storage in original.walk().filter(|entry| !entry.is_stream()) {
            if !storage.is_root() {
                file.create_storage(storage.path()).map_err(unwritable)?;
            }
            file.set_storage_clsid(storage.path(), *storage.clsid())
                .map_err(unwritable)?;
        }
        for name in &self.names {
            if name == FILE_HEADER {
                let mut header = raw(&mut original, name, self.bytes.len()).map_err(unreadable)?;
                let flags = u32_at(&header, 36).unwrap_or(0) & !PASSWORD | if locks { PASSWORD } else { 0 };
                header.resize(header.len().max(METHOD_AT + 4), 0);
                header[36..40].copy_from_slice(&flags.to_le_bytes());
                header[METHOD_AT..METHOD_AT + 4].copy_from_slice(&METHOD.to_le_bytes());
                put(&mut file, name, &header)?;
            } else if is_open(name) {
                // 암호를 걸면 첫 쪽이 읽히지 않게 미리보기를 뺀다.
                if !(locks && PREVIEWS.contains(&&name[..])) {
                    let own = raw(&mut original, name, self.bytes.len()).map_err(unreadable)?;
                    put(&mut file, name, &own)?;
                }
            } else {
                let own = self.unlocked(&mut original, name).map_err(unreadable)?;
                let compressed = self.compressed && !uncompressed.contains(&&name[..]);
                let (data, content) = match self.content(name, &own, compressed, INFLATED_LIMIT) {
                    Ok(mut content) => {
                        if name == DOC_INFO {
                            let fitted = docinfo::with_noise(&content.bytes, locks).map_err(unreadable)?;
                            content.bytes = fitted.unwrap_or(content.bytes);
                        }
                        let data = match compressed || (locks && self.compressed) {
                            true => deflate(&content.bytes, content.checksum).map_err(unwritable)?,
                            false => content.bytes.clone(),
                        };
                        (data, content.bytes)
                    }
                    // 다른 프로그램이 넣은 스트림이나 압축했다고 잘못 적힌 그림이다. 바이트 그대로 잠근다.
                    Err(_) => (own.data.clone(), own.data),
                };
                let own = lock(name, data, &content);
                put(&mut file, name, &own)?;
            }
        }
        file.flush().map_err(unwritable)?;
        Ok(file.into_inner().into_inner())
    }
}

/// 스트림의 내용을 0으로 덮는다. `cfb`는 지운 스트림의 섹터를 비었다고만 적고 내용은 두어서, 지운 글이나 그림이 파일에 남는다.
fn wipe(file: &mut CompoundFile<Cursor<Vec<u8>>>, name: &str) -> Result<(), WriteError> {
    let mut stream = file.open_stream(name).map_err(unwritable)?;
    let length = stream.len();
    std::io::copy(&mut std::io::repeat(0).take(length), &mut stream).map_err(unwritable)?;
    stream.flush().map_err(unwritable)
}

fn put(file: &mut CompoundFile<Cursor<Vec<u8>>>, name: &str, data: &[u8]) -> Result<(), WriteError> {
    if file.is_stream(name) {
        wipe(file, name)?;
    }
    let mut stream = file.create_stream(name).map_err(unwritable)?;
    stream.write_all(data).map_err(unwritable)?;
    stream.flush().map_err(unwritable)
}

/// 빈 복합 파일. 한글이 저장한 파일은 모두 섹터가 512바이트인 3판이다.
fn empty() -> Result<CompoundFile<Cursor<Vec<u8>>>, WriteError> {
    CompoundFile::create_with_version(Version::V3, Cursor::new(vec![])).map_err(unwritable)
}

/// 압축한 새 파일
pub fn create(info: &[u8], sections: &[Vec<u8>]) -> Result<Vec<u8>, WriteError> {
    // 버전 5.1.0.1. 암호 방식 번호는 한글이 암호 없는 새 문서에도 적는다.
    const VERSION: u32 = 0x0501_0001;
    let mut header = SIGNATURE.to_vec();
    header.resize(32, 0);
    header.extend(VERSION.to_le_bytes());
    header.extend(COMPRESSED.to_le_bytes());
    header.resize(METHOD_AT, 0);
    header.push(METHOD as u8);
    header.resize(256, 0);
    let mut file = empty()?;
    let mut streams = vec![
        (FILE_HEADER.to_owned(), header),
        ("/PrvText".into(), vec![]),
        (DOC_INFO.into(), deflate(info, false).map_err(unwritable)?),
    ];
    file.create_storage("/BodyText").map_err(unwritable)?;
    for (index, section) in sections.iter().enumerate() {
        streams.push((
            format!("/BodyText/Section{index}"),
            deflate(section, false).map_err(unwritable)?,
        ));
    }
    for storage in ["/Scripts", "/DocOptions"] {
        file.create_storage(storage).map_err(unwritable)?;
    }
    for (name, content, compressed) in EMPTY_STREAMS {
        let data = match compressed {
            true => deflate(content, true).map_err(unwritable)?,
            false => content.to_vec(),
        };
        streams.push((name.into(), data));
    }
    for (name, data) in streams {
        put(&mut file, &name, &data)?;
    }
    file.flush().map_err(unwritable)?;
    Ok(file.into_inner().into_inner())
}

fn raw(file: &mut File, name: &str, file_size: usize) -> Result<Vec<u8>, ReadError> {
    let failed = |error| ReadError::Damaged(format!("{name}: {error}"));
    let mut stream = file.open_stream(name).map_err(failed)?;
    if stream.len() > file_size as u64 {
        return Err(ReadError::Damaged(format!("{name}이 파일보다 크다고 적혀 있다")));
    }
    let mut data = vec![];
    stream.read_to_end(&mut data).map_err(failed)?;
    Ok(data)
}

fn inflate(name: &str, data: &[u8], limit: usize) -> Result<Stream, ReadError> {
    let failed = |what: String| ReadError::Damaged(format!("{name}: {what}"));
    let mut decoder = Decompress::new(false);
    let mut bytes = vec![];
    // `read::DeflateDecoder`는 중간에서 잘린 입력을 정상적인 끝으로 돌려주므로 직접 돌린다.
    loop {
        bytes.reserve(64 << 10);
        let before = (decoder.total_in(), bytes.len());
        let rest = data.get(before.0 as usize..).unwrap_or_default();
        let status = decoder
            .decompress_vec(rest, &mut bytes, FlushDecompress::None)
            .map_err(|error| failed(error.to_string()))?;
        if bytes.len() > limit {
            return Err(too_big(name));
        }
        if status == Status::StreamEnd {
            break;
        }
        if before == (decoder.total_in(), bytes.len()) {
            return Err(failed("압축된 내용이 잘렸다".into()));
        }
    }
    let rest = data.get(decoder.total_in() as usize..).unwrap_or_default();
    let checksum = rest == trailer(&bytes);
    Ok(Stream { bytes, checksum })
}

fn deflate(content: &[u8], checksum: bool) -> std::io::Result<Vec<u8>> {
    let mut encoder = DeflateEncoder::new(vec![], Compression::default());
    encoder.write_all(content)?;
    let mut data = encoder.finish()?;
    if checksum {
        data.extend(trailer(content));
    }
    Ok(data)
}

fn trailer(content: &[u8]) -> [u8; 8] {
    let mut crc = Crc::new();
    crc.update(content);
    let mut out = [0; 8];
    out[..4].copy_from_slice(&crc.sum().to_le_bytes());
    out[4..].copy_from_slice(&(content.len() as u32).to_le_bytes());
    out
}

/// 섹터 할당표가 다루는 곳까지의 길이. 그 뒤의 바이트는 어느 스트림의 것도 아닌데, 남겨 두면 `cfb`가 새 섹터를 할당하다가 표 밖을 가리켜 패닉한다.
fn covered_length(bytes: &[u8]) -> usize {
    const FREE: u32 = 0xFFFF_FFFF;
    const HEADER_ENTRIES: usize = 109;
    let sector = 1usize << u16_at(bytes, 30).unwrap_or(9).min(12);
    let entries = |start: usize, count: usize| (0..count).filter_map(move |i| u32_at(bytes, start + i * 4));
    let mut tables = entries(76, HEADER_ENTRIES).filter(|entry| *entry != FREE).count();
    let mut next = u32_at(bytes, 68).unwrap_or(FREE);
    // 이미 `cfb`로 연 파일이라 사슬이 돌지 않지만, 여기서도 파일에 들어갈 수 있는 수까지만 따라간다.
    for _ in 0..bytes.len() / sector {
        let Some(start) = (next as usize).checked_add(1).and_then(|n| n.checked_mul(sector)) else {
            break;
        };
        if start >= bytes.len() {
            break;
        }
        let own = sector / 4 - 1;
        tables += entries(start, own).filter(|entry| *entry != FREE).count();
        next = u32_at(bytes, start + own * 4).unwrap_or(FREE);
    }
    (tables * (sector / 4) + 1).saturating_mul(sector).min(bytes.len())
}

fn too_big(name: &str) -> ReadError {
    ReadError::Damaged(format!("{name}까지 푼 내용이 너무 크다"))
}

fn damaged(error: impl std::fmt::Display) -> ReadError {
    ReadError::Damaged(error.to_string())
}

fn unwritable(error: impl std::fmt::Display) -> WriteError {
    WriteError::Package(error.to_string())
}
