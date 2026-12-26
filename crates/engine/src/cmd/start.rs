//! 템플릿에서 시작하기

use crate::{
    registry::{Command, CommandError, Context},
    templates::{Template, is_untouched, templates},
};
use doocom_model::{
    position::{ParagraphPath, Position},
    step::Step,
};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::Deserialize;
use std::borrow::Cow;

/// 템플릿의 이름. 고를 수 있는 것과 하는 일은 템플릿의 목록이 정한다.
#[derive(Deserialize)]
#[serde(transparent)]
struct Key(String);

impl JsonSchema for Key {
    fn schema_name() -> Cow<'static, str> {
        "TemplateKey".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        let keys: Vec<&str> = templates().iter().map(|own| own.key).collect();
        let told = templates()
            .iter()
            .map(|own| format!("{}: {}. {}. {}", own.key, own.name, own.about, own.parts));
        json_schema!({ "type": "string", "enum": keys, "description": told.collect::<Vec<_>>().join("\n") })
    }
}

/// 템플릿에서 시작하기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Start {
    /// 깔 템플릿
    template: Key,
}

impl Command for Start {
    const ID: &'static str = "document.start";
    const TITLE: &'static str = "템플릿에서 시작하기";
    const DESCRIPTION: &'static str = "방금 만든 빈 문서를 템플릿으로 바꾼다. 템플릿의 글은 무엇을 어떻게 적는지 말하는 글이라, 채우거나 지워 하나도 남기지 않는다. 문단 앞의 기호(□, ㅇ, -, ❶, 가., 1., ⇒, ❖)는 저절로 붙는 것이 아니라 글자이니, 새로 쓸 때도 그대로 적는다. 메모에 없는 것은 지어내지 않는다. 결재자, 시행 번호, 날짜처럼 있어야 하는데 모르는 것은 누름틀을 비워 두고 무엇을 비웠는지 말하고, 나머지는 지운다: 해당 없는 누름틀은 field.remove로 없애고 그 앞의 이름(팩스, 장소)과 빗금도 함께 지운다. 줄은 para.delete, 표의 줄은 table.delete_rows다. 읽을 때 ⟦1⟧로 감싸 온 굵은 앞머리는 새 말도 그렇게 감싼다. 차트의 값은 고칠 수 없으니 차트도 지운다. 월별 일정표의 막대는 칸의 배경색이다. 과제를 바꾸면 cell.format의 fill로 막대도 그 기간에 맞춘다. 표의 단위(백만 원)도 넣은 값에 맞춘다. 문서가 통째로 바뀌어 앞의 주소가 모두 끊기므로 이 명령만 홀로 실행하고, 문서를 다시 읽어 그 주소로 채운다.";
    const EXAMPLE: &'static str = r#"{"template": "short-report"}"#;
    const FAILURES: &'static [&'static str] = &[
        "방금 만든 빈 문서가 아니면 실패한다. 글을 지워 비운 문서나 용지만 바꾼 문서도 그렇다. 새 문서를 만들어 부른다.",
        "다른 명령과 함께 부르면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let Key(key) = &self.template;
        let template = Template::find(key).ok_or_else(|| {
            let known: Vec<&str> = templates().iter().map(|own| own.key).collect();
            CommandError::BadParams(format!("`{key}`라는 템플릿은 없다. 있는 것: {}", known.join(", ")))
        })?;
        if !context.draft.steps.is_empty() || !is_untouched(&context.draft.document) {
            return Err(CommandError::Refused(
                "템플릿은 방금 만든 빈 문서에만 깐다. 이 문서에는 글이나 표, 바꾼 용지처럼 이미 만든 것이 있거나 저장한 적이 있다. 새 문서를 만들어 부르거나, 템플릿 없이 바로 쓴다"
                    .into(),
            ));
        }
        let document = template.document().map_err(CommandError::Internal)?;
        let first = ParagraphPath::body(0, 0);
        let count = document.sections.first().map_or(0, |own| own.paragraphs.len());
        let offset = document.paragraph(&first).map_or(0, |own| own.text_start());
        context.draft.document = document;
        // 옛 빈 문단은 지워지고 새 문단들이 들어왔다. 둘을 같은 문단으로 이으면 템플릿의 첫 문단이 '고친 곳'이 된다.
        context.draft.steps.push(Step::Insert {
            path: first.clone(),
            count,
        });
        context.draft.steps.push(Step::Remove {
            path: first.with_index(count),
        });
        Ok(Position { path: first, offset })
    }
}
