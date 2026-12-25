//! 신뢰할 수 없는 입력에서 메모리 폭주와 끝없는 반복을 막기 위한 상한.

/// 입력 바이트 최대 크기 (64 MiB).
pub(crate) const MAX_INPUT_BYTES: usize = 64 * 1024 * 1024;

/// 파일 하나에서 처리할 수 있는 최대 기록 수.
pub(crate) const MAX_RECORDS: usize = 500_000;

/// DC 저장 스택 최대 깊이.
pub(crate) const MAX_DC_DEPTH: usize = 256;

/// 객체 표 최대 핸들 수.
pub(crate) const MAX_HANDLES: usize = 65_536;

/// 도형·다각형·경로 하나에 허용하는 최대 꼭짓점 수.
pub(crate) const MAX_POINTS_PER_RECORD: usize = 100_000;

/// 다중 다각형(PolyPolygon/PolyPolyline) 하나의 최대 도형 수.
pub(crate) const MAX_POLYS_PER_RECORD: usize = 16_384;

/// 비트맵(DIB) 한 변 최대 픽셀 수.
pub(crate) const MAX_IMAGE_DIM: u32 = 8_192;

/// 비트맵(DIB) 하나의 최대 픽셀 수 (16M px = RGBA 64 MiB).
pub(crate) const MAX_IMAGE_PIXELS: usize = 16_777_216;

/// 파일 전체에서 누적할 수 있는 최대 RGBA 픽셀 바이트 수 (128 MiB).
pub(crate) const MAX_TOTAL_PIXEL_BYTES: usize = 128 * 1024 * 1024;

/// 출력 `Drawing` 항목 누적 상한.
pub(crate) const MAX_OUTPUT_ITEMS: usize = 200_000;

/// 텍스트 기록 하나의 최대 바이트/문자 길이.
pub(crate) const MAX_TEXT_LEN: usize = 65_536;

/// EMF+ 객체 표 크기(MS-EMFPLUS 2.2.1 규격상 0..=63).
pub(crate) const EMFPLUS_MAX_OBJECTS: usize = 64;

/// EMF+ 연속 객체 조각 조립 최대 크기 (16 MiB).
pub(crate) const MAX_EMFPLUS_CONT_BYTES: usize = 16 * 1024 * 1024;

/// DC 하나에 쌓을 수 있는 최대 자르기 단계 수.
pub(crate) const MAX_CLIP_LAYERS: usize = 256;

/// 그리지 않고 쌓고 있는 경로 하나의 최대 세그먼트 수.
pub(crate) const MAX_PATH_SEGMENTS: usize = 1_000_000;

/// 파일 전체에서 자르기 경로에 허용하는 누적 세그먼트 수.
pub(crate) const MAX_TOTAL_CLIP_SEGMENTS: usize = 500_000;
