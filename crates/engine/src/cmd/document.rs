//! 문서 정보

use crate::registry::{Command, CommandError, Context};
use doocom_model::{information::Information, paragraph::storable, position::Position};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// 문서 정보. 적은 것만 바뀐다. 비우려면 빈 글을 준다.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InformationFormat {
    /// 제목
    pub title: Option<String>,
    /// 주제
    pub subject: Option<String>,
    /// 지은이
    pub author: Option<String>,
    /// 날짜. 사람이 읽는 꼴이면 무엇이든 된다.
    pub date: Option<String>,
    /// 키워드
    pub keywords: Option<String>,
    /// 기타
    pub comments: Option<String>,
}

impl InformationFormat {
    pub fn of(own: &Information) -> Self {
        InformationFormat {
            title: Some(own.title.clone()),
            subject: Some(own.subject.clone()),
            author: Some(own.author.clone()),
            date: Some(own.date.clone()),
            keywords: Some(own.keywords.clone()),
            comments: Some(own.comments.clone()),
        }
    }
}

/// 문서 정보
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EditInformation {
    /// 바꿀 것만 적는다.
    set: InformationFormat,
}

impl Command for EditInformation {
    const ID: &'static str = "document.information";
    const TITLE: &'static str = "문서 정보";
    const DESCRIPTION: &'static str = "문서의 제목, 주제, 지은이, 날짜, 키워드, 기타를 바꾼다. 본문은 바뀌지 않는다.";
    const EXAMPLE: &'static str = r#"{"set": {"title": "사업 보고서", "author": "성진"}}"#;
    const FAILURES: &'static [&'static str] =
        &["값은 모두 글이다. 수나 목록을 적으면 실패한다. 비우려면 빈 글을 적는다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let mut own = Information::clone(&context.draft.document.information);
        let set = self.set;
        for (given, place) in [
            (set.title, &mut own.title),
            (set.subject, &mut own.subject),
            (set.author, &mut own.author),
            (set.date, &mut own.date),
            (set.keywords, &mut own.keywords),
            (set.comments, &mut own.comments),
        ] {
            if let Some(given) = given {
                *place = storable(&given.replace("\r\n", "\n").replace('\r', "\n"));
            }
        }
        if own != *context.draft.document.information {
            context.draft.document.information = Arc::new(own);
        }
        Ok(context.caret.clone())
    }
}
