//! L1. WMF·EMF·EMF+ 옛 그림을 그리기 명령으로 바꾼다.

mod charset;
mod clip;
mod dib;
mod emf;
mod emfplus;
mod error;
mod gdi;
mod limits;
mod wmf;

pub use error::{Error, Format, Output, UnsupportedRecord};

use limits::MAX_INPUT_BYTES;

/// WMF 또는 EMF(EMF+ 포함) 파일 바이트를 `Drawing`으로 바꾼다.
///
/// 일부 기록을 그리지 못해도 그릴 수 있는 것은 모두 그린 뒤 `Output::unsupported`에 빠진 기록을 남긴다.
pub fn parse(bytes: &[u8]) -> Result<Output, Error> {
    if bytes.is_empty() {
        return Err(Error::Empty);
    }
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(Error::LimitExceeded("입력 크기가 64 MiB를 넘는다"));
    }
    // EMF: 첫 4바이트가 EMR_HEADER(1)이고 오프셋 40에 " EMF" 서명이 있다.
    if bytes.len() >= 44
        && u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) == 1
        && &bytes[40..44] == b" EMF"
    {
        return emf::parse_emf(bytes);
    }
    // WMF (Aldus placeable 헤더: 0x9AC6CDD7)
    if bytes.len() >= 22 && bytes[0..4] == [0xD7, 0xCD, 0xC6, 0x9A] {
        return wmf::parse_wmf(bytes);
    }
    // 표준 WMF 헤더 (mtType in {1, 2}, mtHeaderSize == 9, mtVersion in {0x0100, 0x0300})
    if bytes.len() >= 18 {
        let mt_type = u16::from_le_bytes([bytes[0], bytes[1]]);
        let hdr_size = u16::from_le_bytes([bytes[2], bytes[3]]);
        let version = u16::from_le_bytes([bytes[4], bytes[5]]);
        if matches!(mt_type, 1 | 2) && hdr_size >= 9 && matches!(version, 0x0100 | 0x0300) {
            return wmf::parse_wmf(bytes);
        }
    }
    Err(Error::UnknownFormat)
}
