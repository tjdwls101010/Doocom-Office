//! 비정상 종료에 대비한 사본. 떼어 내는 일은 값싸서 편집하는 스레드가 하고, 쓰는 일은 다른 스레드가 한다. 어디에 언제 둘지는 앱이 정한다.

use crate::{
    files::{self, OpenError, Origin},
    save_guard::{self, Expect, SaveError},
    session::Session,
};
use doocom_fonts::Fonts;
use doocom_model::{
    document::Document,
    protection::{Password, Protection},
    stored_layout::SettledLayout,
};
use std::path::Path;

/// 한 순간의 문서. 세션이 그 뒤로 바뀌어도 그대로다.
pub struct Snapshot {
    document: Document,
    origin: Origin,
    settled: SettledLayout,
    revision: String,
    /// 저장하지 않은 채 암호를 푼 문서라, 저장된 파일의 암호를 도로 걸었는가
    relocked: bool,
}

impl Session {
    /// 지금 문서를 떼어 낸다. 조합 중인 글자는 아직 문서의 것이 아니어서 빠지고, 조합은 이어진다.
    pub fn snapshot(&mut self) -> Snapshot {
        // 입혀 보는 중이면 붙든 문서와 그 배치를 짝지어 뜬다. 조합 중이면 화면의 배치에 조합 중인 글자가 들어 있다. 섞으면 줄 정보가 글과 어긋난다.
        let held = self.trial.as_ref().and_then(|own| own.held.pages.clone());
        let pages = match (held, self.composing()) {
            (Some(own), _) => own,
            (None, Some(_)) => self.settled_pages(),
            (None, None) => self.pages().clone(),
        };
        let settled = pages.settled().clone();
        let mut document = self.kept().clone();
        let mut relocked = false;
        if let (Protection::None, Protection::Password(password)) = (&document.protection, self.saved_protection()) {
            document.protection = Protection::Password(password.clone());
            relocked = true;
        }
        Snapshot {
            document,
            origin: self.origin().clone(),
            settled,
            revision: self.revision().to_owned(),
            relocked,
        }
    }

    /// 사본에서 문서를 되살린다. 저장하지 않은 내용이므로 처음부터 고친 상태다. `path`와 `revision`은 사본을 떼어 낸 문서의 것이고, 그사이 원본이 바뀌었으면 저장이 막힌다.
    pub fn recover(
        bytes: &[u8],
        password: Option<&Password>,
        path: Option<&Path>,
        revision: &str,
        fonts: Fonts,
    ) -> Result<Session, OpenError> {
        let mut session = Session::from_locked_bytes(bytes, password, fonts)?;
        session.never_saved(path, revision);
        Ok(session)
    }
}

impl Snapshot {
    /// 떼어 낸 문서를 마지막으로 열거나 저장한 파일의 `revision`
    pub fn revision(&self) -> &str {
        &self.revision
    }

    /// 아무것도 없는 자리에 쓰고, 다시 열리는지 확인한다. 돌려주는 것은 사본에 담지 못한 것들이다.
    ///
    /// 저장과 달리 내용이 조금 달라도 쓴다. 그런 문서는 저장도 막혀 있을 것이라, 거절하면 갑자기 끝났을 때 모두 잃는다.
    pub fn write(&self, path: &Path) -> Result<Vec<String>, SaveError> {
        let format = self.origin.format;
        let written = self.origin.write(&self.document, &self.settled, format);
        let (bytes, mut report) = written.map_err(SaveError::Verification)?;
        let mut differs = None;
        save_guard::save(path, &bytes, Expect::Nothing, |written| {
            let checked = self.origin.check(written, &self.document, &report, format);
            differs = checked.err();
            files::load(written, self.document.protection.password())
                .map(drop)
                .map_err(|error| error.to_string())
        })?;
        report.lost.extend(differs);
        if self.relocked {
            report.lost.insert(0, "문서의 암호를 푼 것".into());
        }
        Ok(report.lost)
    }
}
