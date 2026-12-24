use crate::{
    ReadError, WriteError,
    record::{u16_at, u32_at},
};
use cfb::CompoundFile;
use flate2::{Compression, Crc, Decompress, FlushDecompress, Status, write::DeflateEncoder};
use std::io::{Cursor, Read, Write};

/// 문서 하나에서 푼 스트림을 모두 더한 크기의 상한. 작은 파일이 메모리를 다 쓰게 만드는 압축 폭탄을 막는다.
const INFLATED_LIMIT: usize = 512 << 20;

const MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
const FILE_HEADER: &str = "/FileHeader";
const SIGNATURE: &[u8] = b"HWP Document File";
const COMPRESSED: u32 = 1;
const PASSWORD: u32 = 1 << 1;
const DISTRIBUTION: u32 = 1 << 2;

/// 여러 스트림을 담은 복합 파일. 바꾸지 않은 스트림은 건드리지 않는다.
#[derive(Debug)]
pub struct Container {
    bytes: Vec<u8>,
    pub names: Vec<String>,
    compressed: bool,
}

/// 푼 스트림
#[derive(Debug)]
pub struct Stream {
    pub bytes: Vec<u8>,
    /// 압축된 내용 뒤에 원본의 CRC32와 길이가 붙어 있는가. 한글의 여러 판이 이렇게 적는다.
    checksum: bool,
}

type File<'a> = CompoundFile<Cursor<&'a [u8]>>;

impl Container {
    pub fn open(bytes: &[u8]) -> Result<Container, ReadError> {
        if !bytes.starts_with(&MAGIC) {
            return Err(ReadError::NotHwp5);
        }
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
        if flags & PASSWORD != 0 {
            return Err(ReadError::Encrypted);
        }
        if flags & DISTRIBUTION != 0 {
            return Err(ReadError::Distribution);
        }
        let streams = file.walk().filter(cfb::Entry::is_stream);
        Ok(Container {
            names: streams.map(|entry| entry.path().display().to_string()).collect(),
            bytes: bytes.to_vec(),
            compressed: flags & COMPRESSED != 0,
        })
    }

    /// 이름대로 읽어 푼다. 크기의 상한은 모두 더한 것에 건다.
    pub fn read(&self, names: &[String]) -> Result<Vec<Stream>, ReadError> {
        let mut file = CompoundFile::open(Cursor::new(&self.bytes[..])).map_err(damaged)?;
        let mut left = INFLATED_LIMIT;
        let mut streams = vec![];
        for name in names {
            let data = raw(&mut file, name, self.bytes.len())?;
            let stream = if self.compressed {
                inflate(name, &data, left)?
            } else {
                Stream {
                    bytes: data,
                    checksum: false,
                }
            };
            left = left.checked_sub(stream.bytes.len()).ok_or_else(|| too_big(name))?;
            streams.push(stream);
        }
        Ok(streams)
    }

    /// 압축하지 않는 스트림
    pub fn read_plain(&self, name: &str) -> Result<Vec<u8>, ReadError> {
        let mut file = CompoundFile::open(Cursor::new(&self.bytes[..])).map_err(damaged)?;
        raw(&mut file, name, self.bytes.len())
    }

    /// 그림이나 OLE 개체 하나. `compressed`가 없으면 파일 전체를 따른다.
    pub fn read_binary(&self, name: &str, compressed: Option<bool>) -> Result<Vec<u8>, ReadError> {
        let mut file = CompoundFile::open(Cursor::new(&self.bytes[..])).map_err(damaged)?;
        let data = raw(&mut file, name, self.bytes.len())?;
        if compressed.unwrap_or(self.compressed) {
            return Ok(inflate(name, &data, INFLATED_LIMIT)?.bytes);
        }
        Ok(data)
    }

    /// `changed`에 있는 스트림만 새 내용으로 바꾸고 그림과 OLE 개체를 더한 파일. `plain`은 압축하지 않는 스트림이다.
    pub fn with(
        &self,
        changed: &[(&str, &Stream, Vec<u8>)],
        added: &[(String, Vec<u8>)],
        plain: &[(&str, Vec<u8>)],
    ) -> Result<Vec<u8>, WriteError> {
        const BINARIES: &str = "/BinData";
        let mut bytes = self.bytes.clone();
        if changed.is_empty() && added.is_empty() && plain.is_empty() {
            return Ok(bytes);
        }
        bytes.truncate(covered_length(&bytes));
        let mut file = CompoundFile::open(Cursor::new(bytes)).map_err(unwritable)?;
        for (name, original, content) in changed {
            let data = if self.compressed {
                deflate(content, original.checksum).map_err(unwritable)?
            } else {
                content.clone()
            };
            let mut stream = file.create_stream(name).map_err(unwritable)?;
            stream.write_all(&data).map_err(unwritable)?;
            stream.flush().map_err(unwritable)?;
        }
        for (name, content) in plain {
            let mut stream = file.create_stream(name).map_err(unwritable)?;
            stream.write_all(content).map_err(unwritable)?;
            stream.flush().map_err(unwritable)?;
        }
        if !added.is_empty() && !file.is_storage(BINARIES) {
            file.create_storage(BINARIES).map_err(unwritable)?;
        }
        for (name, content) in added {
            let data = match self.compressed {
                true => &deflate(content, false).map_err(unwritable)?,
                false => content,
            };
            let mut stream = file.create_new_stream(name).map_err(unwritable)?;
            stream.write_all(data).map_err(unwritable)?;
            stream.flush().map_err(unwritable)?;
        }
        file.flush().map_err(unwritable)?;
        Ok(file.into_inner().into_inner())
    }
}

/// 압축한 새 파일
pub fn create(info: &[u8], sections: &[Vec<u8>]) -> Result<Vec<u8>, WriteError> {
    // 버전 5.1.0.1과, 한글이 새 문서에 적는 암호 방식 번호
    const VERSION: u32 = 0x0501_0001;
    const ENCRYPTION_VERSION: u8 = 4;
    let mut header = SIGNATURE.to_vec();
    header.resize(32, 0);
    header.extend(VERSION.to_le_bytes());
    header.extend(COMPRESSED.to_le_bytes());
    header.resize(44, 0);
    header.push(ENCRYPTION_VERSION);
    header.resize(256, 0);
    let mut file = CompoundFile::create(Cursor::new(vec![])).map_err(unwritable)?;
    let mut streams = vec![
        (FILE_HEADER.to_owned(), header),
        ("/PrvText".into(), vec![]),
        ("/DocInfo".into(), deflate(info, false).map_err(unwritable)?),
    ];
    file.create_storage("/BodyText").map_err(unwritable)?;
    for (index, section) in sections.iter().enumerate() {
        streams.push((
            format!("/BodyText/Section{index}"),
            deflate(section, false).map_err(unwritable)?,
        ));
    }
    for (name, data) in streams {
        let mut stream = file.create_stream(name).map_err(unwritable)?;
        stream.write_all(&data).map_err(unwritable)?;
        stream.flush().map_err(unwritable)?;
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
