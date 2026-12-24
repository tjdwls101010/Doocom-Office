//! 공개 오류 타입과 결과 구조체.

use doocom_geom::drawing::Drawing;
use std::collections::BTreeMap;
use std::fmt;

/// 해석한 메타파일의 형식.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    Wmf,
    Emf,
    EmfPlus,
}

/// 메타파일 해석 결과. 일부만 그릴 수 있어도 그린 결과와 빠진 기록 목록을 함께 돌려준다.
#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub format: Format,
    pub drawing: Drawing,
    /// 그리지 못한 기록의 목록. 조용히 빠뜨리지 않고 종류·횟수·까닭을 남긴다.
    pub unsupported: Vec<UnsupportedRecord>,
}

/// 그리지 못한 기록 한 종류의 요약.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnsupportedRecord {
    pub code: u32,
    pub name: &'static str,
    pub count: usize,
    pub reason: &'static str,
}

/// 메타파일을 아예 읽지 못했을 때의 오류.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// 입력 바이트가 비어 있다.
    Empty,
    /// WMF·EMF 서명을 찾을 수 없다.
    UnknownFormat,
    /// 헤더나 필수 구조가 중간에 잘렸다.
    Truncated,
    /// 헤더 값이 규격에 어긋난다.
    InvalidHeader(&'static str),
    /// 안전 상한(기록 수·깊이·크기 등)을 넘겼다.
    LimitExceeded(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Empty => write!(f, "메타파일 입력이 비어 있다"),
            Error::UnknownFormat => write!(f, "WMF 또는 EMF 서명을 찾을 수 없다"),
            Error::Truncated => write!(f, "메타파일 헤더가 중간에 잘렸다"),
            Error::InvalidHeader(msg) => write!(f, "잘못된 메타파일 헤더: {msg}"),
            Error::LimitExceeded(msg) => write!(f, "메타파일 안전 상한 초과: {msg}"),
        }
    }
}

impl std::error::Error for Error {}

/// 미지원 기록을 `(code, name, reason)`별로 모아 두는 내부 수집기.
#[derive(Default)]
pub(crate) struct UnsupportedTracker {
    entries: BTreeMap<(u32, &'static str, &'static str), usize>,
}

impl UnsupportedTracker {
    pub(crate) fn record(&mut self, code: u32, name: &'static str, reason: &'static str) {
        *self.entries.entry((code, name, reason)).or_insert(0) += 1;
    }

    pub(crate) fn into_vec(self) -> Vec<UnsupportedRecord> {
        self.entries
            .into_iter()
            .map(|((code, name, reason), count)| UnsupportedRecord {
                code,
                name,
                count,
                reason,
            })
            .collect()
    }
}
