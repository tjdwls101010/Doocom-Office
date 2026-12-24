//! 파일의 번호와 자리에 붙인 이름표. 읽기와 쓰기가 같은 이름표를 보므로 둘이 어긋나지 않는다.

/// 번호와 뜻의 짝
pub struct Codes<T: 'static>(pub &'static [(u32, T)]);

impl<T: Copy + PartialEq> Codes<T> {
    pub fn read(&self, code: u32) -> Option<T> {
        self.0.iter().find(|(own, _)| *own == code).map(|(_, value)| *value)
    }

    /// 표에 없는 값이면 0이다. 그런 값은 저장한 것을 다시 읽어 견줄 때 드러난다.
    pub fn code(&self, value: T) -> u32 {
        self.0
            .iter()
            .find(|(_, own)| *own == value)
            .map_or(0, |(code, _)| *code)
    }
}

/// 속성의 몇 번째 비트부터 몇 개
#[derive(Clone, Copy)]
pub struct Bits(pub u32, pub u32);

impl Bits {
    pub const fn one(at: u32) -> Bits {
        Bits(at, 1)
    }

    fn mask(self) -> u32 {
        (1 << self.1) - 1
    }

    pub fn of(self, attributes: u32) -> u32 {
        attributes >> self.0 & self.mask()
    }

    pub fn is_set(self, attributes: u32) -> bool {
        self.of(attributes) != 0
    }

    /// 칸보다 큰 값은 잘린다.
    pub fn put(self, value: impl Into<u32>) -> u32 {
        (value.into() & self.mask()) << self.0
    }
}

/// `at`에 적는다. 모자라면 0으로 늘린다.
pub fn set(data: &mut Vec<u8>, at: usize, bytes: &[u8]) {
    let end = at + bytes.len();
    if data.len() < end {
        data.resize(end, 0);
    }
    data[at..end].copy_from_slice(bytes);
}
