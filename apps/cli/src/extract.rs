//! `doocom extract`: 문서에 든 그림을 파일로.

use crate::{
    Secret, open,
    output::{self, Failure},
    whole_path,
};
use doocom_engine::{CommandError, ObjectAddress};
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(clap::Args)]
pub struct Extract {
    /// 그림을 꺼낼 문서
    file: PathBuf,
    #[command(flatten)]
    secret: Secret,
    /// 이 개체의 그림만. 묶음이나 표나 글상자면 그 안의 그림 모두다. 주소는 inspect --part objects가, 표의 것은 --part tables가 준다. 쪽과 문단의 배경 그림은 이것으로 고를 수 없다. 예: s1/p12/o1
    #[arg(long, value_name = "주소", value_parser = address)]
    at: Option<ObjectAddress>,
    /// 파일을 둘 폴더. 없으면 만든다.
    #[arg(long)]
    out: PathBuf,
    /// 같은 이름의 파일이 있어도 덮어쓴다.
    #[arg(long)]
    overwrite: bool,
}

fn address(text: &str) -> Result<ObjectAddress, String> {
    text.to_owned().try_into()
}

pub fn extract(args: &Extract) -> Result<Value, Failure> {
    let mut session = open(&args.file, &args.secret)?;
    let mut album = session.album(args.at.as_ref()).map_err(|error| match error {
        // 배포용 문서다.
        CommandError::Refused(_) => Failure::refused(error.to_string()),
        _ => Failure::run(error.to_string()),
    })?;
    if args.at.is_some()
        && let Ok(whole) = session.album(None)
    {
        album.number_as(&whole);
    }
    let mut made = vec![];
    if !album.pictures.is_empty() {
        std::fs::create_dir_all(&args.out)
            .map_err(|error| Failure::run(format!("폴더 {}를 만들지 못했다: {error}", args.out.display())))?;
        let name = args.file.file_stem().unwrap_or_default().to_string_lossy();
        let files = album.save_all(&whole_path(&args.out)?, &name, args.overwrite);
        made = files.map_err(|(made, error)| {
            let failure = Failure::save(&session, &error);
            match made.len() {
                0 => failure,
                count => failure.after(&format!(
                    "그림 {}개 가운데 {count}개를 만든 뒤 멈췄다",
                    album.pictures.len()
                )),
            }
        })?;
    }
    let pictures = album.pictures.iter().zip(made).map(|(own, file)| {
        let mut told = output::value(own)?;
        told["file"] = json!(args.out.join(file.file_name().unwrap_or_default()));
        Ok(told)
    });
    Ok(json!({ "pictures": pictures.collect::<Result<Vec<_>, Failure>>()?, "skipped": album.skipped }))
}
