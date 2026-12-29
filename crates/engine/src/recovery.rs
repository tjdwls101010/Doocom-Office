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
    /// 떼어 낸 문서의 암호. `document`에는 파일의 암호를 도로 걸어 두었을 수 있다.
    own: Protection,
    /// 저장하지 않은 채 암호를 푼 문서라, 저장된 파일의 암호를 도로 걸었는가
    relocked: bool,
    /// 떼어 낼 때까지 한 일의 번호
    after: u64,
}

/// 파일에 암호가 걸려 있으면 사본에도 건다. 저장하지 않은 채 암호를 푼 글이 디스크에 그냥 남지 않게 한다. 걸었으면 참이다.
fn lock_like(document: &mut Document, saved: &Protection) -> bool {
    let (Protection::None, Protection::Password(password)) = (&document.protection, saved) else {
        return false;
    };
    document.protection = Protection::Password(password.clone());
    true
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
        let own = document.protection.clone();
        let relocked = lock_like(&mut document, self.saved_protection());
        Snapshot {
            document,
            origin: self.origin().clone(),
            settled,
            revision: self.revision().to_owned(),
            own,
            relocked,
            after: self.done_so_far(),
        }
    }

    /// 작업 기록에서 이 사본을 뜬 때보다 앞으로 가 있는가. 거기서 새 일을 해 뒤의 것을 버렸으면 아니다.
    pub fn is_before(&self, snapshot: &Snapshot) -> bool {
        self.has_undone(snapshot.after)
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

    /// 떼어 낸 뒤에 `session`이 저장했다. 같은 글이 그 새 파일을 잇는 사본을 준다. 옛 파일을 잇는 채로 되살리면 다른 프로그램이 바꾼 줄 알고 저장을 막는다.
    pub fn following(&self, session: &Session) -> Snapshot {
        let mut document = self.document.clone();
        document.protection = self.own.clone();
        let relocked = lock_like(&mut document, session.saved_protection());
        Snapshot {
            document,
            origin: session.origin().clone(),
            settled: self.settled.clone(),
            revision: session.revision().to_owned(),
            own: self.own.clone(),
            relocked,
            after: self.after,
        }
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
