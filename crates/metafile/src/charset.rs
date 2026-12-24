//! Windows GDI `CharSet` 바이트를 UTF-8 문자열로 바꾼다.
//!
//! 특히 한국어 문서의 WMF/EMF에 자주 나오는 `HANGUL_CHARSET`(129)은 Windows 코드페이지 949(`EUC-KR` 확장)로 해석한다.

use encoding_rs::{
    BIG5, EUC_KR, GBK, SHIFT_JIS, WINDOWS_874, WINDOWS_1250, WINDOWS_1251, WINDOWS_1252, WINDOWS_1253, WINDOWS_1254,
    WINDOWS_1255, WINDOWS_1256, WINDOWS_1257, WINDOWS_1258,
};

pub(crate) const ANSI_CHARSET: u8 = 0;
pub(crate) const DEFAULT_CHARSET: u8 = 1;
pub(crate) const SYMBOL_CHARSET: u8 = 2;
pub(crate) const SHIFTJIS_CHARSET: u8 = 128;
pub(crate) const HANGUL_CHARSET: u8 = 129;
pub(crate) const GB2312_CHARSET: u8 = 134;
pub(crate) const CHINESEBIG5_CHARSET: u8 = 136;
pub(crate) const GREEK_CHARSET: u8 = 161;
pub(crate) const TURKISH_CHARSET: u8 = 162;
pub(crate) const VIETNAMESE_CHARSET: u8 = 163;
pub(crate) const HEBREW_CHARSET: u8 = 177;
pub(crate) const ARABIC_CHARSET: u8 = 178;
pub(crate) const BALTIC_CHARSET: u8 = 186;
pub(crate) const RUSSIAN_CHARSET: u8 = 204;
pub(crate) const THAI_CHARSET: u8 = 222;
pub(crate) const EASTEUROPE_CHARSET: u8 = 238;

/// GDI `CharSet` 값에 맞춰 바이트열을 문자열로 바꾼다.
pub(crate) fn decode_gdi_bytes(bytes: &[u8], charset: u8) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    if bytes.is_ascii() {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let encoding = match charset {
        // encoding_rs의 EUC_KR은 WHATWG 규격대로 CP949(확장 완성형) 전체를 포함한다.
        HANGUL_CHARSET => EUC_KR,
        SHIFTJIS_CHARSET => SHIFT_JIS,
        GB2312_CHARSET => GBK,
        CHINESEBIG5_CHARSET => BIG5,
        GREEK_CHARSET => WINDOWS_1253,
        TURKISH_CHARSET => WINDOWS_1254,
        VIETNAMESE_CHARSET => WINDOWS_1258,
        HEBREW_CHARSET => WINDOWS_1255,
        ARABIC_CHARSET => WINDOWS_1256,
        BALTIC_CHARSET => WINDOWS_1257,
        RUSSIAN_CHARSET => WINDOWS_1251,
        THAI_CHARSET => WINDOWS_874,
        EASTEUROPE_CHARSET => WINDOWS_1250,
        SYMBOL_CHARSET => return bytes.iter().map(|&b| char::from(b)).collect(),
        ANSI_CHARSET | DEFAULT_CHARSET => {
            // 한국어 윈도우에서 생성한 WMF는 CharSet=0/1에도 CP949 바이트를 넣는 경우가 있다.
            // 유효한 CP949(오류 없는 디코딩)이면서 한글 음절이 나오면 CP949로 읽는다.
            let (cow, _, had_errors) = EUC_KR.decode(bytes);
            if !had_errors && cow.chars().any(is_hangul_or_cjk) {
                return cow.into_owned();
            }
            WINDOWS_1252
        }
        _ => WINDOWS_1252,
    };
    let (cow, _, _) = encoding.decode(bytes);
    cow.into_owned()
}

/// 널 종단 바이트열(예: WMF `LogFont.FaceName`)을 `CharSet`으로 해석한다.
pub(crate) fn decode_cstr(bytes: &[u8], charset: u8) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    decode_gdi_bytes(&bytes[..end], charset)
}

/// UTF-16LE 바이트열을 문자열로 바꾼다.
pub(crate) fn decode_utf16le(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .collect();
    String::from_utf16_lossy(&units)
}

/// 널 종단 UTF-16LE 바이트열(예: EMF `LogFontW.FaceName`)을 문자열로 바꾼다.
pub(crate) fn decode_utf16le_z(bytes: &[u8]) -> String {
    let mut units = Vec::with_capacity(bytes.len() / 2);
    for &c in bytes.as_chunks::<2>().0 {
        let u = u16::from_le_bytes(c);
        if u == 0 {
            break;
        }
        units.push(u);
    }
    String::from_utf16_lossy(&units)
}

fn is_hangul_or_cjk(c: char) -> bool {
    matches!(c, '\u{AC00}'..='\u{D7A3}' | '\u{3131}'..='\u{318E}' | '\u{4E00}'..='\u{9FFF}')
}
