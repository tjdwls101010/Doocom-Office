//! 처음 보는 이가 읽는 글(도움말, 스키마, 보고)이 실제와 같은가.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use regex::Regex;
use serde_json::{Value, json};
use std::fs;

impl Folder {
    fn help(&self, command: &str) -> String {
        let (code, help) = self.doocom(&[command, "--help"], "");
        assert_eq!(code, 0);
        help.as_str().unwrap().to_owned()
    }

    fn command(&self, id: &str) -> Value {
        self.doocom(&["commands", id], "").1
    }

    fn ids(&self) -> Vec<String> {
        let (_, list) = self.doocom(&["commands"], "");
        let own = list["commands"].as_array().unwrap().iter();
        own.map(|own| own["id"].as_str().unwrap().to_owned()).collect()
    }

    fn make(&self, file: &str, ops: &Value) -> Value {
        let script = json!({ "ops": ops }).to_string();
        let (code, made) = self.doocom(&["run", "--new", "--script", "-", "--out", file], &script);
        assert_eq!(code, 0, "{made}");
        made
    }
}

/// `value`와 그 안의 모든 값
fn every<'a>(value: &'a Value, out: &mut Vec<&'a Value>) {
    out.push(value);
    match value {
        Value::Array(own) => own.iter().for_each(|own| every(own, out)),
        Value::Object(own) => own.values().for_each(|own| every(own, out)),
        _ => {}
    }
}

#[test]
fn 주소의_스키마가_이름도_받는다() {
    let f = Folder::new();
    let pattern = |id: &str, name: &str| {
        let own = f.command(id);
        Regex::new(own["params"]["$defs"][name]["pattern"].as_str().unwrap()).unwrap()
    };
    let paragraph = pattern("text.insert", "Address");
    for good in [
        "s1/p12",
        "s1/p12@5",
        "s1/p1/t1/r2c3/p1",
        "$글",
        "$글/p2",
        "$글/p2@5",
        "$글@5",
        "$표-1/r2c3/p1",
        "$표/caption/p1",
        "$각주/p1",
        "$글/p1/t1/r1c1/p1@0",
    ] {
        assert!(paragraph.is_match(good), "{good}");
    }
    for bad in [
        "p1",
        "s0/p1",
        "$",
        "$/p1",
        "$글/",
        "$글/r1c1",
        "$글 자/p1",
        "글/p1",
        "s1/p1/t1",
    ] {
        assert!(!paragraph.is_match(bad), "{bad}");
    }
    let object = pattern("cell.merge", "ObjectAddress");
    for good in ["s1/p4/t1", "$표", "$글/p2/t1", "$표/r1c1/p1/o2"] {
        assert!(object.is_match(good), "{good}");
    }
    for bad in ["s1/p4", "$글/p1", "$표/r1c1", "$"] {
        assert!(!object.is_match(bad), "{bad}");
    }
    // 스크립트의 예에 쓴 주소도 맞는다.
    let help = f.help("run");
    for own in Regex::new(r#""(?:at|from|to)": "([^"]+)""#)
        .unwrap()
        .captures_iter(&help)
    {
        assert!(paragraph.is_match(&own[1]), "{}", &own[1]);
    }
}

#[test]
fn 앱에서만_뜻이_있는_말이_없다() {
    let f = Folder::new();
    let app = Regex::new("이 앱|앱이|커서|셀 블록|되돌리|caret|클립보드|native|단축키|x-app").unwrap();
    let (_, list) = f.doocom(&["commands"], "");
    assert!(!app.is_match(&list.to_string()), "{:?}", app.find(&list.to_string()));
    for id in f.ids() {
        let own = f.command(&id);
        assert!(
            !app.is_match(&own.to_string()),
            "{id}: {:?}",
            app.find(&own.to_string())
        );
    }
    // 보이지 않는 인자는 오류도 말하지 않는다.
    let script = json!({ "ops": [{ "do": "text.paste", "with": { "from": "s1/p1" } }] }).to_string();
    let (_, value) = f.doocom(&["run", "--new", "--script", "-", "--dry-run"], &script);
    let told = value["error"]["message"].as_str().unwrap();
    assert!(told.contains("`html`") && !app.is_match(told), "{told}");
}

/// 도움말이 부분마다 쓸 수 있다고 말하는 것과 실제로 받아들이는 것이 같다.
#[test]
fn 범위를_좁히는_옵션마다의_부분_목록이_맞는다() {
    let f = Folder::new();
    let help = f.help("inspect");
    let parts = [
        "text", "outline", "tables", "styles", "objects", "fields", "layout", "check",
    ];
    let list = Regex::new(r"쓸 수 있는 부분: ([a-z, ]+)").unwrap();
    for (option, value) in [("--at", "s1/p1"), ("--pages", "1"), ("--query", "문단")] {
        let line = help.lines().find(|line| line.trim_start().starts_with(option)).unwrap();
        let told = list.captures(line).unwrap()[1].to_owned();
        let told: Vec<&str> = told.split(", ").map(str::trim).collect();
        let taken = parts.into_iter().filter(|part| {
            let (code, _) = f.doocom(&["inspect", "a.hwpx", "--part", part, option, value], "");
            code != 2
        });
        assert_eq!(told, taken.collect::<Vec<_>>(), "{option}");
    }
}

/// 저장 보고의 자리는 그대로 `inspect --at`에 줄 수 있다.
#[test]
fn 저장_보고의_자리가_주소다() {
    let f = Folder::new();
    f.make(
        "t.hwpx",
        &json!([
            { "do": "text.insert", "as": "a", "with": { "at": "s1/p1", "text": "하나\n\n셋\n" } },
            { "do": "table.create", "with": { "at": "$a/p2", "rows": 2, "columns": 2 } },
            { "do": "table.create", "as": "t", "with": { "at": "$a/p4", "rows": 1, "columns": 1 } },
            { "do": "table.create", "with": { "at": "$t/r1c1/p1", "rows": 1, "columns": 1 } },
        ]),
    );
    let ops = json!([
        { "do": "text.insert", "with": { "at": "s1/p2/t1/r2c1/p1", "text": "칸" } },
        { "do": "text.insert", "with": { "at": "s1/p3", "text": "!" } },
        { "do": "object.delete", "with": { "object": "s1/p4/t1" } },
    ]);
    let script = json!({ "rev": f.rev("t.hwpx"), "ops": ops }).to_string();
    let (code, made) = f.doocom(&["run", "t.hwpx", "--script", "-", "--out", "u.hwpx"], &script);
    assert_eq!(code, 0, "{made}");
    let rewritten: Vec<&Value> = made["save"]["rewritten"]
        .as_array()
        .unwrap()
        .iter()
        .map(|own| &own["at"])
        .collect();
    for at in ["s1/p2/t1/r2c1/p1", "s1/p3", "s1/p4"] {
        assert!(rewritten.contains(&&json!(at)), "{at}: {rewritten:?}");
    }
    for at in rewritten.iter().filter_map(|at| at.as_str()) {
        let (code, own) = f.doocom(&["inspect", "u.hwpx", "--at", at], "");
        assert_eq!(code, 0, "{at}: {own}");
    }
    assert_eq!(
        made["save"]["removed"],
        json!([{ "at": "s1/p4/t1", "what": "table" }]),
        "지운 것의 자리는 고치기 전의 것이고, 안에 든 표는 따로 적지 않는다"
    );
}

#[test]
fn 옮기지_못하는_것을_주소와_종류로_말한다() {
    let f = Folder::new();
    // 둘째 문단의 `가` 뒤에 확인 상자가 둘 있다. hwp로는 아직 옮기지 못한다.
    let form = "</hp:t></hp:run><hp:run charPrIDRef=\"0\"><hp:checkBtn name=\"c\" value=\"0\"/><hp:checkBtn name=\"d\" value=\"0\"/></hp:run><hp:run charPrIDRef=\"0\"><hp:t>나";
    fs::write(f.path("form.hwpx"), hwpx(&["첫", &format!("가{form}")])).unwrap();
    assert_eq!(
        f.doocom(&["inspect", "form.hwpx"], "").1["objects"],
        json!({ "form": 2 })
    );
    let (code, value) = f.doocom(&["convert", "form.hwpx", "form.hwp"], "");
    let error = &value["error"];
    assert_eq!((code, &error["kind"]), (3, &json!("save-refused")), "{value}");
    assert!(error["message"].as_str().unwrap().contains("--allow-loss"));
    let expected = |at: &str| json!({ "at": at, "what": "옮기지 못한 form(양식 개체)" });
    let lost = error["lost"].as_array().unwrap();
    assert!(
        lost.contains(&expected("s1/p2@1")) && lost.contains(&expected("s1/p2@2")),
        "{value}"
    );
    assert!(
        !value.to_string().contains("구역 1") && !value.to_string().contains("Form"),
        "{value}"
    );
    let (code, made) = f.doocom(&["convert", "form.hwpx", "form.hwp", "--allow-loss"], "");
    assert_eq!((code, &made["lost"]), (0, &error["lost"]));
}

#[test]
fn 여러_문단_칸을_도움말대로_통째로_바꾼다() {
    let f = Folder::new();
    f.make(
        "c.hwpx",
        &json!([{ "do": "table.create", "with": { "at": "s1/p1", "rows": 1, "columns": 1, "text": [["남\n여\n계"]] } }]),
    );
    let help = f.help("inspect");
    let line = help.lines().find(|line| line.starts_with("  tables  ")).unwrap();
    assert!(line.contains("paragraphs") && line.contains("text.delete"), "{line}");
    let (_, own) = f.doocom(&["inspect", "c.hwpx", "--part", "tables"], "");
    let cell = &own["tables"][0]["cells"][0];
    let (first, count) = (cell["at"].as_str().unwrap(), cell["paragraphs"].as_u64().unwrap());
    let last = first.replace("r1c1/p1", &format!("r1c1/p{count}"));
    let ops = json!([
        { "do": "text.delete", "with": { "from": first, "to": last } },
        { "do": "text.insert", "with": { "at": first, "text": "모두" } },
    ]);
    let script = json!({ "rev": own["rev"], "ops": ops }).to_string();
    let (code, made) = f.doocom(&["run", "c.hwpx", "--script", "-", "--in-place"], &script);
    assert_eq!(code, 0, "{made}");
    let (_, own) = f.doocom(&["inspect", "c.hwpx", "--part", "tables"], "");
    assert_eq!(own["tables"][0]["cells"][0], json!({ "at": first, "text": "모두" }));
}

#[test]
fn 글자_자리와_인자의_조건을_스키마가_말한다() {
    let f = Folder::new();
    f.make("n.hwpx", &json!([]));
    let (_, own) = f.doocom(&["inspect", "n.hwpx", "--part", "text"], "");
    let start = own["paragraphs"][0]["text"].as_str().unwrap().chars().count();
    assert!(start > 0);
    let line = f.help("run");
    let line = line.lines().find(|line| line.starts_with("새 문서(--new)")).unwrap();
    assert!(line.contains(&format!("s1/p1@{start}")), "{line}");
    for id in ["text.delete", "char.format"] {
        let told = f.command(id)["params"]["$defs"]["Address"]["description"].to_string();
        assert!(told.contains("U+FFFC"), "{id}: {told}");
    }
    let replace = f.command("text.replace");
    for name in ["from", "to"] {
        let told = replace["params"]["properties"][name]["description"].to_string();
        assert!(told.contains("함께"), "{told}");
    }
    let header = f.command("page.header").to_string();
    assert!(header.contains("`as`") && header.contains("$이름/p1"), "{header}");
}

/// 큰 묶음은 열쇠마다 한 줄로 줄이고, 적어 둔 명령으로 펼친다.
#[test]
fn 스키마가_짧고_펼쳐_볼_수_있다() {
    let f = Folder::new();
    let mut expanded = 0;
    for id in f.ids() {
        let own = f.command(&id);
        let size = serde_json::to_string_pretty(&own).unwrap().len();
        assert!(size < 9_000, "{id}: {size}바이트");
        let defs = own["params"]["$defs"].as_object().cloned().unwrap_or_default();
        assert!(
            !defs.keys().any(|name| name.ends_with(|c: char| c.is_ascii_digit())),
            "{id}: {:?}",
            defs.keys()
        );
        // 가리키는 정의는 모두 있고, 있는 정의는 모두 쓰인다.
        let mut all = vec![];
        every(&own["params"], &mut all);
        let used: Vec<&str> = all.iter().filter_map(|own| own["$ref"].as_str()).collect();
        for name in &used {
            assert!(
                defs.contains_key(name.strip_prefix("#/$defs/").unwrap()),
                "{id}: {name}"
            );
        }
        for name in defs.keys() {
            assert!(used.contains(&&format!("#/$defs/{name}")[..]), "{id}: 쓰지 않는 {name}");
        }
        for (name, def) in &defs {
            let Some(keys) = def["keys"].as_object() else { continue };
            let told = def["expand"].as_str().unwrap();
            let args: Vec<&str> = told.split(' ').skip(1).collect();
            let (code, whole) = f.doocom(&args, "");
            assert_eq!(code, 0, "{told}: {whole}");
            let full = whole["$defs"][name]["properties"].as_object().unwrap();
            assert_eq!(
                full.keys().collect::<Vec<_>>(),
                keys.keys().collect::<Vec<_>>(),
                "{told}"
            );
            assert!(
                keys.values()
                    .all(|own| own.as_str().is_some_and(|own| !own.contains('\n')))
            );
            expanded += 1;
        }
    }
    assert!(expanded >= 5);
    let (code, wrong) = f.doocom(&["commands", "char.format", "--expand", "Nope"], "");
    let told = wrong["error"]["message"].as_str().unwrap();
    assert!(code == 2 && told.contains("CharFormat"), "{told}");
    assert_eq!(f.doocom(&["commands", "--expand", "CharFormat"], "").0, 2);
}

#[test]
fn 도움말이_되풀이하지_않고_인자의_이름이_같다() {
    let f = Folder::new();
    let run = f.help("run");
    // 이름은 모두 있되, 설명은 `commands`에 맡긴다.
    let (_, list) = f.doocom(&["commands"], "");
    for own in list["commands"].as_array().unwrap() {
        let (area, name) = own["id"].as_str().unwrap().split_once('.').unwrap();
        let line = run
            .lines()
            .find(|line| line.starts_with(&format!("  {area}: ")))
            .unwrap();
        assert!(
            line[area.len() + 4..].split(' ').any(|own| own == name),
            "{area}.{name}: {line}"
        );
    }
    assert!(!run.contains("json-schema.org") && run.len() < 7_000, "{}", run.len());
    let inspect = f.help("inspect");
    let shared = run
        .lines()
        .filter(|line| line.chars().count() > 120 && inspect.contains(*line));
    assert_eq!(shared.count(), 0);
    let convert = f.help("convert");
    assert!(
        convert.contains("<OUTPUT>") && !Regex::new(r"\bOUT\b").unwrap().is_match(&convert),
        "{convert}"
    );
}

#[test]
fn 배열만_준_스크립트에는_꼴을_말해_준다() {
    let f = Folder::new();
    let script = r#"[{"do": "text.insert", "with": {"at": "s1/p1", "text": "가"}}]"#;
    let (code, value) = f.doocom(&["run", "--new", "--script", "-", "--out", "a.hwpx"], script);
    let message = value["error"]["message"].as_str().unwrap();
    assert!(code == 2 && message.contains(r#"{"ops": ["#), "{message}");
}
