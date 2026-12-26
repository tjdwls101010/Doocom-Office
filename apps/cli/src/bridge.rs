//! `--open`: 두컴오피스에 열려 있는 문서. 읽을 때는 지금 문서를 바이트로 받아 파일처럼 열고, 고칠 때는 스크립트를 앱에 보내 거기서 넣게 한다.

use crate::{
    Source, fonts,
    output::{self, Failure},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use doocom_assist::{NoDoor, Refusal, Refused, Visitor};
use doocom_engine::{Script, Session, commands};
use serde_json::{Value, json};
use std::path::PathBuf;

/// 앱이 문의 자리를 적어 두는 곳. 앱의 것과 같아야 한다.
fn folder() -> PathBuf {
    let brand: Option<toml::Table> = include_str!("../../../brand.toml").parse().ok();
    let id = brand
        .as_ref()
        .and_then(|own| own.get("bundle_id")?.as_str())
        .unwrap_or("");
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    home.join("Library/Application Support").join(id).join("Assistant")
}

fn no_door(own: NoDoor) -> Failure {
    Failure::run(own.to_string())
}

fn refused((why, told): Refused) -> Failure {
    match why {
        Refusal::Wrong => Failure::usage(told),
        Refusal::Refused => Failure::not_now(told),
        Refusal::Failed => Failure::run(told),
    }
}

/// 열린 문서들. 하나씩 이름, 경로, 고친 뒤 저장하지 않았는지, 읽을 수 있는지를 적는다.
fn list(visitor: &Visitor) -> Result<Vec<Value>, Failure> {
    let own = visitor.list().map_err(no_door)?.map_err(refused)?;
    match own {
        Value::Array(own) if !own.is_empty() => Ok(own),
        _ => Err(Failure::run("두컴오피스에 열려 있는 문서가 없다".into())),
    }
}

/// 이름을 적지 않았는데 창이 여럿이면 그 목록이다.
pub enum Found {
    One(Box<Session>, Source),
    Many(Vec<Value>),
}

/// 열린 문서를 지금 모습대로 받아 연다. 저장하지 않은 고침도 들어 있다.
pub fn open(name: Option<&str>) -> Result<Found, Failure> {
    let visitor = Visitor::find(&folder()).map_err(no_door)?;
    if name.is_none() {
        let all = list(&visitor)?;
        if all.len() > 1 {
            return Ok(Found::Many(all));
        }
    }
    let copy = visitor.read(name).map_err(no_door)?.map_err(refused)?;
    let session = Session::from_bytes(&copy.bytes, fonts()?).map_err(|error| Failure::run(error.to_string()))?;
    Ok(Found::One(Box::new(session), Source::Open(Some(copy.name))))
}

/// 여럿 가운데 고르지 않아 할 수 없다.
pub fn choose(all: &[Value]) -> Failure {
    let names = all.iter().filter_map(|own| own["name"].as_str()).collect::<Vec<_>>();
    Failure::usage(format!(
        "열린 문서가 여럿이다. --open 뒤에 이름을 적는다: {}",
        names.join(", ")
    ))
}

/// 스크립트를 열린 문서에 넣는다. 저장하지 않는다.
pub fn run(name: Option<&str>, script: &str, full: bool) -> Result<Value, Failure> {
    let source = Source::Open(name.map(str::to_owned));
    let mut script = crate::read_script(script, Some(&source))?;
    carry_files(&mut script)?;
    let visitor = Visitor::find(&folder()).map_err(no_door)?;
    if name.is_none() {
        let all = list(&visitor)?;
        if all.len() > 1 {
            return Err(choose(&all));
        }
    }
    let ops = script
        .ops
        .iter()
        .map(|own| json!({ "do": own.command, "as": own.name, "with": own.with }));
    let rev = script.rev.unwrap_or_default();
    let mut result = visitor
        .edit(name, &rev, &json!(ops.collect::<Vec<_>>()))
        .map_err(no_door)?
        .map_err(refused)?;
    let most = if full { usize::MAX } else { output::MOST_CHANGED };
    output::shorten(&mut result, "changed", most);
    let mut out = json!({ "saved": null });
    if let (Some(out), Value::Object(own)) = (out.as_object_mut(), result) {
        out.extend(own);
    }
    out["note"] = json!(format!(
        "열린 문서에 넣었고 저장하지 않았다. 사람이 앱에서 고친 곳마다 확인하고 저장한다. 이어서 고치려면 `doocom inspect {}`로 새 rev를 받는다",
        source.told()
    ));
    Ok(out)
}

/// 그림 같은 파일은 여기서 읽어 보낸다. 앱이 열면 앱이 그 폴더를 볼 수 있는지 사람에게 묻게 된다.
fn carry_files(script: &mut Script) -> Result<(), Failure> {
    for own in &mut script.ops {
        let Some(info) = commands().iter().find(|known| known.id == own.command) else {
            continue;
        };
        let Some(with) = own.with.as_object_mut() else { continue };
        for name in info.files() {
            let Some(Value::String(file)) = with.remove(&name) else {
                continue;
            };
            let bytes = std::fs::read(&file).map_err(|error| Failure::run(format!("{file}을 읽지 못했다: {error}")))?;
            with.insert("data".into(), json!(STANDARD.encode(bytes)));
        }
    }
    Ok(())
}
