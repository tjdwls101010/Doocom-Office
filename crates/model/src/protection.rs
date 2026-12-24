//! 문서를 여는 데 필요한 암호와, 고치지 못하게 막은 배포용 문서

use std::{fmt, sync::Arc};
use zeroize::Zeroizing;

/// 파일에 걸린 보호. 문서와 함께 다니므로 다른 이름이나 다른 형식으로 저장해도 유지된다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Protection {
    #[default]
    None,
    Password(Password),
    /// 읽기만 하게 배포한 문서. 만든 이의 뜻이므로 고치거나 다른 형식으로 바꾸지 않는다.
    Distribution {
        no_copy: bool,
        no_print: bool,
    },
}

impl Protection {
    pub fn password(&self) -> Option<&Password> {
        match self {
            Protection::Password(password) => Some(password),
            _ => None,
        }
    }
}

/// 마지막 사본을 버릴 때 메모리에서도 지운다.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(Arc<Zeroizing<String>>);

impl Password {
    pub fn new(text: impl Into<String>) -> Self {
        Password(Arc::new(Zeroizing::new(text.into())))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// 기록이나 오류 문구에 암호가 섞이지 않게 한다.
impl fmt::Debug for Password {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Password(…)")
    }
}
