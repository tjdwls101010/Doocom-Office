//! 암호 문서의 파트. OpenDocument의 암호 방식이다: 파트마다 압축한 내용을 AES-256 CBC로 잠그고, 푸는 데 필요한 값을 `META-INF/manifest.xml`에 적는다. 열쇠는 암호의 SHA-256을 PBKDF2(HMAC-SHA1)로 늘린 것이다.

use crate::{
    ReadError,
    xml::{Element, escape_attribute},
};
use aes::{
    Aes256,
    cipher::{Array, BlockCipherDecrypt, BlockCipherEncrypt, KeyInit},
};
use base64::{Engine, prelude::BASE64_STANDARD};
use doocom_model::protection::Password;
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use zeroize::Zeroizing;

const BLOCK: usize = 16;
const ROUNDS: u32 = 1024;
/// 열쇠를 늘리는 횟수의 상한. 깨진 파일이 끝없이 셈하게 하지 못한다.
const ROUND_LIMIT: u32 = 100_000;
/// 확인값은 내용의 처음 이만큼에서 구한다.
const CHECKED: usize = 1024;
const AES: &str = "http://www.w3.org/2001/04/xmlenc#aes256-cbc";
const PBKDF2: &str = "urn:oasis:names:tc:opendocument:xmlns:manifest:1.0#pbkdf2";
const SHA256: &str = "http://www.w3.org/2000/09/xmldsig#sha256";
const CHECKSUM: &str = "urn:oasis:names:tc:opendocument:xmlns:manifest:1.0#sha256-1k";

/// 잠긴 파트 하나를 푸는 데 필요한 값
#[derive(Clone, Debug)]
pub struct Lock {
    pub name: String,
    salt: Vec<u8>,
    start: [u8; BLOCK],
    rounds: u32,
    checksum: Vec<u8>,
    /// `manifest.xml`에 적힌 요소
    pub entry: String,
}

/// 목록에서 잠긴 파트들. 우리가 모르는 방식이 있으면 무엇인지 말한다.
pub fn read(manifest: &Element, text: &str) -> Result<Vec<Lock>, ReadError> {
    let mut locks = vec![];
    for entry in manifest.descendants().filter(|e| e.name == "file-entry") {
        let Some(data) = entry.child("encryption-data") else {
            continue;
        };
        let of = |child: &str, name: &str| data.child(child).and_then(|e| e.attribute(name)).unwrap_or_default();
        let sizes = ["key-derivation", "start-key-generation"].map(|child| of(child, "key-size"));
        if let Some(size) = sizes.into_iter().find(|size| !["", "32"].contains(size)) {
            return Err(ReadError::UnknownEncryption(format!("열쇠 {size}바이트")));
        }
        for (known, own) in [
            (AES, of("algorithm", "algorithm-name")),
            (PBKDF2, of("key-derivation", "key-derivation-name")),
            (SHA256, of("start-key-generation", "start-key-generation-name")),
            (CHECKSUM, data.attribute("checksum-type").unwrap_or_default()),
        ] {
            if known != own {
                return Err(ReadError::UnknownEncryption(own.to_owned()));
            }
        }
        let damaged = || ReadError::Damaged("암호 정보가 깨졌다".into());
        let bytes = |text: &str| BASE64_STANDARD.decode(text).map_err(|_| damaged());
        let rounds = of("key-derivation", "iteration-count").parse().map_err(|_| damaged())?;
        if rounds == 0 || rounds > ROUND_LIMIT {
            return Err(damaged());
        }
        let start = bytes(of("algorithm", "initialisation-vector"))?;
        locks.push(Lock {
            name: entry.attribute("full-path").ok_or_else(damaged)?.to_owned(),
            salt: bytes(of("key-derivation", "salt"))?,
            start: start.try_into().map_err(|_| damaged())?,
            rounds,
            checksum: bytes(data.attribute("checksum").unwrap_or_default())?,
            entry: text[entry.range.clone()].to_owned(),
        });
    }
    Ok(locks)
}

impl Lock {
    fn cipher(&self, password: &Password) -> Aes256 {
        let first = Zeroizing::new(<[u8; 32]>::from(Sha256::digest(password.as_str())));
        let mut key = Zeroizing::new([0; 32]);
        pbkdf2::pbkdf2_hmac::<Sha1>(&*first, &self.salt, self.rounds, &mut *key);
        Aes256::new(&Array(*key))
    }

    /// 암호가 맞는지 본다. 확인값이 다루는 곳까지만 푼다.
    pub fn check(&self, data: &[u8], password: &Password) -> Result<(), ReadError> {
        if !data.len().is_multiple_of(BLOCK) {
            return Err(ReadError::Damaged(format!("{}의 암호문이 잘렸다", self.name)));
        }
        let own = self.open(data, password, CHECKED as u64);
        own.map(drop).ok_or(ReadError::WrongPassword)
    }

    /// 푼 내용. 암호가 틀리거나 깨졌으면 `None`이다. `limit`보다 크면 거기까지만 풀어 준다.
    pub fn open(&self, data: &[u8], password: &Password, limit: u64) -> Option<Vec<u8>> {
        let (blocks, []) = data.as_chunks::<BLOCK>() else {
            return None;
        };
        let cipher = self.cipher(password);
        let mut before = self.start;
        let mut plain = Vec::with_capacity(data.len());
        for own in blocks {
            let mut block = Array(*own);
            cipher.decrypt_block(&mut block);
            plain.extend(block.iter().zip(before).map(|(byte, before)| byte ^ before));
            before = *own;
        }
        let mut out = vec![];
        DeflateDecoder::new(&plain[..]).take(limit).read_to_end(&mut out).ok()?;
        (checksum(&out)[..] == self.checksum[..]).then_some(out)
    }

    /// 새로 잠근 내용과 그것을 푸는 값
    pub fn close(name: &str, media: &str, content: &[u8], password: &Password) -> std::io::Result<(Vec<u8>, Lock)> {
        let random = || {
            let mut bytes = [0; BLOCK];
            getrandom::fill(&mut bytes)
                .map(|()| bytes)
                .map_err(std::io::Error::other)
        };
        let mut lock = Lock {
            name: name.to_owned(),
            salt: random()?.to_vec(),
            start: random()?,
            rounds: ROUNDS,
            checksum: checksum(content).to_vec(),
            entry: String::new(),
        };
        let mut encoder = DeflateEncoder::new(vec![], Compression::default());
        encoder.write_all(content)?;
        let mut data = encoder.finish()?;
        // 압축한 내용은 스스로 끝을 알므로 0으로 채운다.
        data.resize(data.len().next_multiple_of(BLOCK), 0);
        let cipher = lock.cipher(password);
        let mut before = lock.start;
        for own in data.as_chunks_mut::<BLOCK>().0 {
            let mut block = Array(*own);
            block.iter_mut().zip(before).for_each(|(byte, before)| *byte ^= before);
            cipher.encrypt_block(&mut block);
            *own = block.0;
            before = *own;
        }
        lock.entry = lock.describe(media, content.len());
        Ok((data, lock))
    }

    fn describe(&self, media: &str, size: usize) -> String {
        let [checksum, start, salt] =
            [&self.checksum[..], &self.start, &self.salt].map(|own| BASE64_STANDARD.encode(own));
        let (mut path, mut kind) = (String::new(), String::new());
        escape_attribute(&self.name, &mut path);
        escape_attribute(media, &mut kind);
        let rounds = self.rounds;
        format!(
            r#"<odf:file-entry full-path="{path}" media-type="{kind}" size="{size}"><odf:encryption-data checksum-type="{CHECKSUM}" checksum="{checksum}"><odf:algorithm algorithm-name="{AES}" initialisation-vector="{start}"/><odf:key-derivation key-derivation-name="{PBKDF2}" key-size="32" iteration-count="{rounds}" salt="{salt}"/><odf:start-key-generation start-key-generation-name="{SHA256}" key-size="32"/></odf:encryption-data></odf:file-entry>"#
        )
    }
}

fn checksum(content: &[u8]) -> [u8; 32] {
    Sha256::digest(&content[..content.len().min(CHECKED)]).into()
}
