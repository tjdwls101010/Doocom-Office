//! 암호 문서와 배포용 문서의 스트림
//!
//! 암호 방식(파일 인식 정보에 4로 적힌 것)은 공식 명세에 없다. 한글 2024가 저장한 문서에서 확인한 것이다: AES-128을 한 비트씩 되먹이는 CFB이고 처음 값은 0이다. 스트림마다 (내용을 16바이트로 채운 것, 압축하기 전 내용의 CRC32, 그 길이)를 저마다 16바이트로 채워 암호화하고, 그 뒤에 표시 4바이트와 암호화하기 전 바이트 전체의 CRC32를 그대로 붙인다.

use crate::{
    ReadError,
    record::{self, u32_at},
};
use aes::{
    Aes128, Block,
    cipher::{Array, BlockCipherDecrypt, BlockCipherEncrypt, KeyInit},
};
use doocom_model::protection::Password;
use flate2::Crc;
use sha1::{Digest, Sha1};
use std::fmt;
use zeroize::Zeroizing;

const BLOCK: usize = 16;
/// 내용 뒤에 붙는 CRC32와 길이
const TRAILER: usize = 2 * BLOCK;
/// 암호문 뒤에 그대로 붙는 표시와 CRC32
const TAIL: usize = 8;
/// 표시의 뜻은 모른다. 원본에 있으면 그것을, 없으면 한글 2024의 문서에서 본 이 값을 쓴다.
const MARK: [u8; 4] = [0x38, 0xA4, 0xCE, 0x59];

pub struct Key(Aes128);

/// 열쇠가 기록에 섞이지 않게 한다.
impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(…)")
    }
}

/// 푼 스트림. `mark`는 뒤에 붙어 있던 표시이고 `sum`은 압축하기 전 내용의 CRC32다.
pub struct Unlocked {
    pub data: Vec<u8>,
    pub mark: Option<[u8; 4]>,
    pub sum: Option<u32>,
}

impl Key {
    /// 글자마다 앞 글자를 한 비트 돌린 것과 짝지어 SHA-1을 구한다.
    pub fn new(password: &Password) -> Key {
        let mut mixed = Zeroizing::new(vec![]);
        let mut previous = 0xECu8;
        for byte in password.as_str().bytes() {
            mixed.extend([previous.rotate_left(1), byte]);
            previous = byte;
        }
        let hash = Zeroizing::new(<[u8; 20]>::from(Sha1::digest(&*mixed)));
        Key::from_bytes(&*hash)
    }

    fn from_bytes(bytes: &[u8]) -> Key {
        let mut key = Zeroizing::new([0; BLOCK]);
        key.copy_from_slice(&bytes[..BLOCK]);
        Key(Aes128::new(&Array(*key)))
    }

    /// 푼 내용. 뒤에 붙은 CRC32가 맞지 않으면 암호가 틀린 것이다. 다른 프로그램이 만든 것에는 뒤에 붙는 것이 없어 판단하지 못한다.
    pub fn unlock(&self, data: &[u8]) -> Result<Unlocked, WrongKey> {
        let body = data
            .len()
            .checked_sub(TAIL)
            .filter(|length| *length >= TRAILER && length % BLOCK == 0);
        // 뒤에 붙은 것이 있는지는 풀어 보아야 안다. 앞에서부터 푸는 방식이라 뒤가 더 있어도 앞은 같다.
        let mut plain = self.decrypt(data);
        let Some(body) = body else {
            return Ok(Unlocked {
                data: plain,
                mark: None,
                sum: None,
            });
        };
        let marked = data[body..body + 4] == MARK;
        if u32_at(data, body + 4) != Some(crc(&plain[..body])) {
            return if marked {
                Err(WrongKey)
            } else {
                Ok(Unlocked {
                    data: plain,
                    mark: None,
                    sum: None,
                })
            };
        }
        let mark = data[body..body + 4].try_into().ok();
        let content = body - TRAILER;
        let (sum, length) = (u32_at(&plain, content), u32_at(&plain, content + BLOCK));
        plain.truncate(content);
        // 압축하지 않은 내용이면 채운 것을 떼고, 압축한 것이면 뒤의 0 몇 개는 푸는 쪽이 무시한다.
        let length = length.map_or(usize::MAX, |length| length as usize);
        if plain.get(..length).is_some_and(|own| Some(crc(own)) == sum) {
            plain.truncate(length);
        }
        Ok(Unlocked { data: plain, mark, sum })
    }

    /// `data`는 파일에 적을 바이트이고 `content`는 압축하기 전의 내용이다.
    pub fn lock(&self, data: &[u8], content: &[u8], mark: Option<[u8; 4]>) -> Vec<u8> {
        let mut plain = data.to_vec();
        for value in [crc(content), content.len() as u32] {
            plain.resize(plain.len().next_multiple_of(BLOCK), 0);
            plain.extend(value.to_le_bytes());
        }
        plain.resize(plain.len().next_multiple_of(BLOCK), 0);
        let mut out = self.encrypt(&plain);
        out.extend(mark.unwrap_or(MARK));
        out.extend(crc(&plain).to_le_bytes());
        out
    }

    /// 비트마다의 입력이 앞의 암호문 128비트라, 푸는 것은 여러 비트를 한꺼번에 할 수 있다.
    fn decrypt(&self, data: &[u8]) -> Vec<u8> {
        const AT_ONCE: usize = 64;
        let mut register = 0u128;
        let mut out = Vec::with_capacity(data.len());
        let mut blocks = [Block::default(); AT_ONCE * 8];
        for bytes in data.chunks(AT_ONCE) {
            let mut used = 0;
            for byte in bytes {
                for bit in (0..8).rev() {
                    blocks[used] = Array(register.to_be_bytes());
                    register = register << 1 | u128::from(byte >> bit & 1);
                    used += 1;
                }
            }
            self.0.encrypt_blocks(&mut blocks[..used]);
            let streams = blocks[..used].as_chunks::<8>().0;
            out.extend(
                bytes
                    .iter()
                    .zip(streams)
                    .map(|(byte, stream)| byte ^ stream.iter().fold(0, |all, block| all << 1 | block[0] >> 7)),
            );
        }
        out
    }

    fn encrypt(&self, data: &[u8]) -> Vec<u8> {
        let mut register = 0u128;
        let one = |byte: &u8| {
            (0..8).rev().fold(0u8, |out, bit| {
                let mut block = Array(register.to_be_bytes());
                self.0.encrypt_block(&mut block);
                let own = byte >> bit & 1 ^ block[0] >> 7;
                register = register << 1 | u128::from(own);
                out << 1 | own
            })
        };
        data.iter().map(one).collect()
    }
}

pub struct WrongKey;

pub fn crc(data: &[u8]) -> u32 {
    let mut crc = Crc::new();
    crc.update(data);
    crc.sum()
}

/// 배포용 문서의 스트림을 푼 것과 옵션(복사 방지, 인쇄 방지). 공식 명세 「배포용 문서」 2절을 따른다: 첫 레코드에 숨긴 해시의 앞 16바이트가 AES-128 ECB의 열쇠다.
pub fn open_distributed(name: &str, data: &[u8]) -> Result<(Vec<u8>, u16), ReadError> {
    const HIDDEN: usize = 256;
    const HASH: usize = 80;
    let damaged = || ReadError::Damaged(format!("{name}: 배포용 문서 데이터가 깨졌다"));
    let head = u32_at(data, 0).ok_or_else(damaged)?;
    if (head & 0x3FF) as u16 != record::DISTRIBUTE_DOC_DATA || head >> 20 != HIDDEN as u32 {
        return Err(damaged());
    }
    let mut hidden = data.get(4..4 + HIDDEN).ok_or_else(damaged)?.to_vec();
    let seed = u32_at(&hidden, 0).ok_or_else(damaged)?;
    // Visual C++의 `srand`와 `rand`
    let mut state = seed;
    let mut random = || {
        state = state.wrapping_mul(214_013).wrapping_add(2_531_011);
        state >> 16 & 0x7FFF
    };
    let mut at = 0;
    while at < HIDDEN {
        let value = (random() & 0xFF) as u8;
        let count = (random() & 0xF) as usize + 1;
        let end = (at + count).min(HIDDEN);
        hidden[at..end].iter_mut().for_each(|byte| *byte ^= value);
        at = end;
    }
    let start = 4 + (seed & 0xF) as usize;
    let options = record::u16_at(&hidden, start + HASH).ok_or_else(damaged)?;
    let key = Key::from_bytes(&hidden[start..]);
    let body = data[4 + HIDDEN..].as_chunks::<BLOCK>().0;
    let mut out = Vec::with_capacity(body.len() * BLOCK);
    for block in body {
        let mut block = Array(*block);
        key.0.decrypt_block(&mut block);
        out.extend(block.0);
    }
    Ok((out, options))
}
