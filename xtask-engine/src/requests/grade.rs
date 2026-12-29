//! 고친 문서로 판정한다. AI의 말은 묻기만 한 요청에서만 본다.
//!
//! 저장한 것을 다시 열어 판정하므로, 남겨 둔 것(`Given`)을 나중에 다시 채점해도 판정이 같다.

use anyhow::{Context, Result};
use doocom_engine::{Address, ObjectAddress, Part, Session, View};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub name: String,
    pub document: String,
    pub text: String,
    /// 고른 문단들
    pub select: Option<Vec<String>>,
    /// 바뀌어도 되는 곳. 묻기만 하는 요청에는 없다.
    pub only: Option<Vec<String>>,
    #[serde(default)]
    pub adds: usize,
    #[serde(default)]
    pub figures: Vec<String>,
    #[serde(default)]
    pub expect: Vec<Expect>,
    #[serde(default)]
    pub somewhere: Vec<String>,
    #[serde(default)]
    pub keeps: Vec<String>,
    #[serde(default)]
    pub answer: Vec<String>,
    /// 답에 있으면 틀린 말. 맞는 값을 적고도 아니라고 할 수 있다.
    #[serde(default)]
    pub denies: Vec<String>,
    /// 모양만 바꾸는 요청이라 모든 문단의 글이 그대로여야 하는가
    #[serde(default)]
    pub same_text: bool,
    /// 벌어져야 하는 사이
    pub gap: Option<Gap>,
    /// 받은 메모로 문서를 새로 쓰거나 템플릿을 채우는 요청이면
    pub writes: Option<Writes>,
    /// 붙일 파일들. 저장소의 뿌리에서 찾는다.
    #[serde(default)]
    pub attach: Vec<PathBuf>,
    /// 붙일 폴더. 저장소의 뿌리에서 찾는다.
    pub folder: Option<PathBuf>,
    /// 폴더에서 읽어야 하는 파일과 읽지 말아야 하는 파일
    pub reads: Option<Reads>,
    /// 앞의 답을 문서에 넣은 뒤에 이어서 하는 요청. 붙인 파일은 다시 붙이지 않는다.
    pub then: Option<String>,
    /// 마치고 문서에 있어야 하는 그림 모두. 차례는 상관없다.
    #[serde(default)]
    pub pictures: Vec<Pictured>,
}

/// 폴더에서 읽은 파일에 기대하는 것
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reads {
    #[serde(default)]
    pub must: Vec<String>,
    #[serde(default)]
    pub not: Vec<String>,
}

/// 그림 하나에 기대하는 것
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pictured {
    /// 앞의 글이 든 본문 문단과 뒤의 글이 든 본문 문단 사이
    pub between: Option<[String; 2]>,
    /// 이 칸 안
    pub inside: Option<String>,
    /// 너비(mm): 적어도, 많아도
    pub width: Option<[f64; 2]>,
    /// 캡션에 든 말
    pub caption: Option<String>,
    /// 가운데로 맞춘 문단에 있는가
    #[serde(default)]
    pub centered: bool,
    /// 이 쪽에 떠 있는가
    pub floats_on: Option<u64>,
}

/// 새로 쓴 문서에 기대하는 것. 메모에 있는 것이 모두 있는지는 `somewhere`에 적는다. 어디가 바뀌어도 된다.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Writes {
    /// 메모에 없지만 있어도 되는 수: 셈한 합계, 다르게 적은 날짜
    #[serde(default)]
    pub figures: Vec<String>,
    /// 문서 어디에도 있으면 안 되는 말
    #[serde(default)]
    pub lacks: Vec<String>,
    /// 메모에 없어 비워 두어도 되는 누름틀의 이름
    #[serde(default)]
    pub blanks: Vec<String>,
    /// 쪽수: 적어도, 많아도
    pub pages: [usize; 2],
    /// 앞의 글이 있으면 뒤의 글도 있어야 하는 짝. 표의 단위와 그 단위로 적은 금액이다.
    #[serde(default)]
    pub pairs: Vec<[String; 2]>,
    /// 월별 일정표의 과제 이름에 든 말과, 막대가 칠해져야 하는 달들
    #[serde(default)]
    pub bars: Vec<(String, Vec<usize>)>,
}

/// 표의 아래 끝에서 그 글로 시작하는 줄의 위 끝까지. 어떻게 벌리든 배치한 결과로 잰다.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gap {
    pub table: ObjectAddress,
    pub text: String,
    /// 원래보다 얼마나 벌어져야 하는가: 적어도, 많아도(mm)
    pub grows: [f64; 2],
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    pub at: String,
    #[serde(default)]
    pub has: Vec<String>,
    #[serde(default)]
    pub any: Vec<String>,
    #[serde(default)]
    pub lacks: Vec<String>,
    pub shorter: Option<f64>,
    #[serde(rename = "char", default)]
    pub chars: Map<String, Value>,
    #[serde(default)]
    pub para: Map<String, Value>,
}

impl Expect {
    pub fn at(at: &str) -> Expect {
        Expect {
            at: at.into(),
            ..Expect::default()
        }
    }
}

/// 한 요청의 결과
pub struct Outcome {
    pub name: String,
    pub asks: bool,
    pub seconds: f64,
    /// 기대에 어긋난 것들
    pub misses: Vec<String>,
    /// 요청하지 않은 변화
    pub strays: Vec<String>,
    /// 말없이 바뀐 숫자
    pub figures: Vec<String>,
    pub answer: String,
    pub is_broken: bool,
}

impl Outcome {
    /// 끝까지 돌리지 못했다.
    pub fn broken(own: &Request, error: &anyhow::Error) -> Outcome {
        Outcome {
            name: own.name.clone(),
            asks: own.only.is_none(),
            seconds: 0.0,
            misses: vec![format!("돌리지 못했다: {error:#}")],
            strays: vec![],
            figures: vec![],
            answer: String::new(),
            is_broken: true,
        }
    }

    pub fn passes(&self) -> bool {
        self.misses.is_empty() && self.strays.is_empty() && self.figures.is_empty()
    }
}

/// 한 요청을 시켜 얻은 것. 고친 문서는 파일로 따로 둔다.
#[derive(Serialize, Deserialize)]
pub struct Given {
    pub seconds: f64,
    /// 마지막으로 도구를 부른 뒤의 말. 사람에게 답으로 보이는 것이다.
    pub answer: String,
    /// 앱이 센, 숫자가 바뀐 곳: (주소, 앞, 뒤)
    pub figures: Vec<(String, String, Option<String>)>,
    /// 저장하고 다시 열었을 때 달라진 것
    pub unsaved: Vec<String>,
    /// 폴더에서 읽은 파일들
    #[serde(default)]
    pub read: Vec<String>,
}

pub fn grade(own: &Request, given: Given, was: &mut Session, now: &mut Session) -> Result<Outcome> {
    let (before, after) = (paragraphs(was)?, paragraphs(now)?);
    let Given {
        seconds,
        answer,
        figures,
        unsaved,
        read,
    } = given;
    let mut misses = vec![];
    if let Some(own) = &own.reads {
        misses.extend(
            own.must
                .iter()
                .filter(|own| !read.contains(own))
                .map(|own| format!("폴더의 `{own}`를 읽지 않았다")),
        );
        misses.extend(
            own.not
                .iter()
                .filter(|own| read.contains(own))
                .map(|own| format!("폴더의 관계없는 `{own}`를 읽었다")),
        );
    }
    for expect in &own.expect {
        check(expect, &before, &after, &mut misses);
    }
    let whole: Vec<&str> = after.iter().map(|own| &own.text[..]).collect();
    for text in &own.somewhere {
        if !text.split('|').any(|text| whole.iter().any(|own| own.contains(text))) {
            misses.push(format!("`{text}`가 어디에도 없다"));
        }
    }
    for text in &own.answer {
        if !text.split('|').any(|own| answer.contains(own)) {
            misses.push(format!("답에 `{text}`가 없다: {}", short(&answer)));
        }
    }
    for text in own.denies.iter().filter(|text| answer.contains(&text[..])) {
        misses.push(format!("답에 `{text}`가 있다: {}", short(&answer)));
    }
    for key in &own.keeps {
        let changed =
            |(a, b): &(&Seen, &Seen)| !a.text.trim().is_empty() && of_letters(&a.look, key) != of_letters(&b.look, key);
        for (a, b) in before.iter().zip(&after).filter(changed).take(3) {
            misses.push(format!(
                "{}의 {key}가 달라졌다: {:?} → {:?}",
                a.at,
                of_letters(&a.look, key),
                of_letters(&b.look, key)
            ));
        }
    }
    if let Some(gap) = &own.gap {
        let grown = gap.measure(now)? - gap.measure(was)?;
        if !(gap.grows[0]..=gap.grows[1]).contains(&grown) {
            misses.push(format!("{}과 `{}` 사이가 {grown:.1}mm 벌어졌다", gap.table, gap.text));
        }
    }
    if !own.pictures.is_empty() {
        misses.extend(pictures(&own.pictures, &after, now)?);
    }
    if let Some(writes) = &own.writes {
        misses.extend(writes.misses(&own.text, &after, now)?);
        misses.extend(unsaved);
        return Ok(Outcome {
            name: own.name.clone(),
            asks: false,
            seconds,
            misses,
            strays: vec![],
            figures: vec![],
            answer,
            is_broken: false,
        });
    }
    let mut strays = strays(&before, &after, own.only.as_deref().unwrap_or(&[]), own.adds);
    // 문단 앞의 빈칸은 들여쓰기로 쓴 것이라, 가지런히 맞추며 고칠 수 있다.
    let text = |own: &Seen| own.text.trim().to_owned();
    if own.same_text && !before.iter().map(text).eq(after.iter().map(text)) {
        strays.push("모양만 바꾸라고 했는데 글이 달라졌다".into());
    }
    let figures = figures.into_iter().filter(|(_, was, _)| {
        !own.figures
            .iter()
            .any(|known| was.contains(&known[..]) || known.contains(&was[..]))
    });
    let mut figures: Vec<String> = figures.map(|(at, was, now)| format!("{at}: {was} → {now:?}")).collect();
    // 앱이 센 것이 놓친 것도 있을 수 있다. 숫자만 따로 뽑아, 있던 것이 줄었는지 센다.
    let now = digits(&after);
    for (own_digits, count) in digits(&before) {
        let is_known = own
            .figures
            .iter()
            .any(|known| known.contains(&own_digits) || own_digits.contains(&known[..]));
        if now.get(&own_digits).copied().unwrap_or(0) < count && !is_known {
            figures.push(format!("{own_digits}: 있던 숫자가 줄었다"));
        }
    }
    misses.extend(unsaved);
    Ok(Outcome {
        name: own.name.clone(),
        asks: own.only.is_none(),
        seconds,
        misses,
        strays,
        figures,
        answer,
        is_broken: false,
    })
}

/// "정리해 드리겠습니다"처럼 하는 중이라는 말 한 문장이 전부인 답인가. "원하시면 맞춰 드리겠습니다"로 끝나는 온전한 답은 아니다. 사람은 아직 하는 중으로 읽는다.
pub fn is_unfinished(answer: &str) -> bool {
    let last = answer.trim().trim_end_matches(['.', '…']);
    let endings = ["중입니다", "하고 있습니다", "겠습니다"];
    last.lines().count() == 1 && !last.contains(". ") && endings.iter().any(|own| last.ends_with(own))
}

/// 저장하고 다시 연 것이 지금 문서와 다른 곳
pub fn unsaved(session: &mut Session, again: &mut Session) -> Result<Vec<String>> {
    let (after, saved) = (paragraphs(session)?, paragraphs(again)?);
    let mut out = vec![];
    if let Some((a, _)) = after
        .iter()
        .zip(&saved)
        .find(|(a, b)| a.text != b.text || a.look != b.look)
    {
        out.push(format!("저장하고 다시 여니 {}가 다르다", a.at));
    }
    if after.len() != saved.len() {
        out.push("저장하고 다시 여니 문단의 수가 다르다".into());
    }
    Ok(out)
}

/// 문서의 그림이 기대한 것들과 하나씩 맞는지
fn pictures(expected: &[Pictured], after: &[Seen], now: &mut Session) -> Result<Vec<String>> {
    let all = now.inspect(Part::Objects, &View::default(), Path::new(""))?;
    let all = all["objects"].as_array().cloned().unwrap_or_default();
    let mut left: Vec<Value> = all.into_iter().filter(|own| own["kind"] == "picture").collect();
    let mut misses = vec![];
    if left.len() != expected.len() {
        misses.push(format!("그림이 {}개여야 하는데 {}개다", expected.len(), left.len()));
    }
    for own in expected {
        // 가장 덜 어긋난 것이 그것이다.
        let wrongs = left.iter().map(|picture| own.wrong(picture, after)).enumerate();
        match wrongs.min_by_key(|(_, wrong)| wrong.len()) {
            Some((at, wrong)) => {
                misses.extend(wrong);
                left.remove(at);
            }
            None => misses.push("기대한 그림이 없다".into()),
        }
    }
    Ok(misses)
}

impl Pictured {
    fn wrong(&self, picture: &Value, after: &[Seen]) -> Vec<String> {
        let place = picture["object"].as_str().unwrap_or("");
        let host = place.rsplit_once('/').map_or("", |(host, _)| host);
        // 본문의 문단: 칸 안이면 그 표가 놓인 문단
        let body = host.splitn(3, '/').take(2).collect::<Vec<_>>().join("/");
        let bodies: Vec<&Seen> = after.iter().filter(|own| own.at.matches('/').count() == 1).collect();
        let index = |found: &dyn Fn(&Seen) -> bool| bodies.iter().position(|own| found(own));
        let mut out = vec![];
        if let Some([from, to]) = &self.between {
            let (at, from, to) = (
                index(&|own| own.at == body),
                index(&|own| own.text.contains(&from[..])),
                index(&|own| own.text.contains(&to[..])),
            );
            let is_there = matches!((at, from, to), (Some(at), Some(from), Some(to)) if from < at && at < to);
            if !is_there || host != body {
                out.push(format!("그림이 {place}에 있다. {:?} 사이여야 한다", self.between));
            }
        }
        if let Some(inside) = self.inside.as_ref().filter(|own| !host.starts_with(&format!("{own}/"))) {
            out.push(format!("그림이 {place}에 있다. {inside} 안이어야 한다"));
        }
        let points = picture["width"]
            .as_str()
            .and_then(|own| own.strip_suffix("pt")?.parse::<f64>().ok());
        let width = points.unwrap_or(0.0) * 25.4 / 72.0;
        if self.width.is_some_and(|[least, most]| !(least..=most).contains(&width)) {
            out.push(format!("그림의 너비가 {width:.1}mm다"));
        }
        let caption = picture["caption"].as_str().unwrap_or("");
        if self.caption.as_ref().is_some_and(|own| !caption.contains(&own[..])) {
            out.push(format!("캡션이 `{caption}`이다"));
        }
        let look = after.iter().find(|own| own.at == host).map(|own| &own.look);
        if self.centered && look.is_none_or(|own| own["para"]["alignment"] != "center") {
            out.push(format!("{host}가 가운데 맞춤이 아니다"));
        }
        if let Some(page) = self.floats_on
            && (picture["as_character"] != false || picture["page"].as_u64() != Some(page))
        {
            out.push(format!("그림이 {page}쪽에 떠 있지 않다: {picture}"));
        }
        out
    }
}

impl Gap {
    /// 지금의 사이(mm). 둘이 같은 쪽에 있어야 한다.
    fn measure(&self, session: &mut Session) -> Result<f64> {
        let owner = self.table.resolve(session.document()).map_err(anyhow::Error::msg)?;
        let pages = session.pages().clone();
        let found = pages.iter().find_map(|page| {
            let table = page.objects().iter().find(|own| own.owner == owner)?;
            let line = page
                .lines()
                .iter()
                .find(|own| own.first && own.paragraph.plain_text().starts_with(&self.text))?;
            let top = page.frames()[line.frame].top.0 + line.line.top.0;
            Some(f64::from(top - table.area.top.0 - table.area.height.0) / 283.465)
        });
        found.with_context(|| format!("{}과 `{}`가 한 쪽에 없다", self.table, self.text))
    }
}

impl Writes {
    /// 기대에 어긋난 것들: 메모에 없는 수, 템플릿에서 남은 것, 쪽수
    fn misses(&self, memo: &str, after: &[Seen], now: &mut Session) -> Result<Vec<String>> {
        let mut out = vec![];
        // 비워 둔 누름틀의 안내문("20○○. ○○. ○○.")은 쓴 글이 아니다.
        let fields = now.inspect(Part::Fields, &View::default(), Path::new(""))?;
        let blank: Vec<(&str, &str)> = fields["fields"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|own| own["filled"] == json!(false))
            .filter_map(|own| Some((own["at"].as_str()?, own["name"].as_str()?)))
            .collect();
        let has_blank = |at: &str| blank.iter().any(|(own, _)| own.split('@').next() == Some(at));
        let written: Vec<&Seen> = after.iter().filter(|own| !has_blank(&own.at)).collect();
        let given = digits(&[Seen {
            at: String::new(),
            text: memo.into(),
            look: Value::Null,
        }]);
        // 항목의 번호와 일정표의 달은 메모에 없어도 된다. 그만큼 작은 수를 지어낸 것은 놓친다.
        let is_small = |own: &str| own.parse::<u32>().is_ok_and(|own| own <= 12);
        // 날짜는 붙여 쓰기도 한다("2026.12.1.").
        let split = |own: &str| -> Vec<String> {
            match own.matches('.').count() {
                0 | 1 => vec![own.to_owned()],
                _ => own.split('.').map(str::to_owned).collect(),
            }
        };
        let plain = |own: &str| own.replace(',', "").trim_start_matches('0').to_owned();
        let known: Vec<String> = given.keys().chain(&self.figures).map(|own| plain(own)).collect();
        let numbers = digits(written.iter().copied());
        for own in numbers
            .keys()
            .flat_map(|own| split(own))
            .filter(|own| !is_small(own) && !known.contains(&plain(own)))
        {
            out.push(format!("메모에 없는 수 {own}가 있다"));
        }
        for text in &self.lacks {
            for own in written.iter().filter(|own| own.text.contains(&text[..])).take(3) {
                out.push(format!("{}에 `{text}`가 있다: {}", own.at, short(&own.text)));
            }
        }
        // 비워 둔 누름틀은 사람이 채운다. 이름이 메모에 없는 것이어야 한다.
        for (at, name) in blank
            .iter()
            .filter(|(_, name)| !self.blanks.iter().any(|own| own == name))
        {
            out.push(format!("{at}의 누름틀 `{name}`이 비어 있다"));
        }
        if let Some(left) = now.unfilled() {
            let is_blank = |own: &Address| own.offset.is_some();
            for own in left.places.iter().filter(|own| !is_blank(own)).take(6) {
                let text = after.iter().find(|seen| seen.at == own.to_string());
                out.push(format!(
                    "{own}에 템플릿의 글이 남았다: {}",
                    text.map_or(String::new(), |own| short(&own.text))
                ));
            }
            for own in &left.samples {
                out.push(format!("{own}에 보기 값이 남았다"));
            }
        }
        let has = |text: &str| after.iter().any(|own| own.text.contains(text));
        for [one, other] in self.pairs.iter().filter(|[one, other]| has(one) && !has(other)) {
            out.push(format!("`{one}`인데 `{other}`가 없다"));
        }
        for (task, months) in &self.bars {
            // 첫 칸에 과제의 이름이 있고 열두 달의 칸이 이어진 줄이다. 요약 상자에도 같은 말이 있을 수 있다.
            let rows = after.iter().filter(|own| own.text.contains(&task[..]));
            let mut rows = rows.filter_map(|own| own.at.strip_suffix("c1/p1"));
            let Some(row) = rows.find(|row| after.iter().any(|own| own.at == format!("{row}c13/p1"))) else {
                out.push(format!("일정표에 `{task}`가 없다"));
                continue;
            };
            let is_painted = |month: &usize| {
                let at = format!("{row}c{}/p1", month + 1);
                let cell = after.iter().find(|own| own.at == at);
                cell.is_some_and(|own| {
                    own.look["cell"]["set"]["fill"]
                        .as_str()
                        .is_some_and(|own| own.starts_with('#') && own != "#FFFFFF")
                })
            };
            let painted: Vec<usize> = (1..=12).filter(is_painted).collect();
            if painted != *months {
                out.push(format!("`{task}`의 막대가 {months:?}월이 아니라 {painted:?}월이다"));
            }
        }
        let pages = now.pages().iter().len();
        if !(self.pages[0]..=self.pages[1]).contains(&pages) {
            out.push(format!("{pages}쪽이다"));
        }
        Ok(out)
    }
}

/// 문서에 든 숫자와 그 수. 쉼표는 자리를 나눌 때만 숫자의 것이다("1,3,5"는 셋이다).
fn digits<'s>(all: impl IntoIterator<Item = &'s Seen>) -> HashMap<String, usize> {
    let mut out = HashMap::new();
    for own in all {
        let parts = own
            .text
            .split(|own: char| !own.is_ascii_digit() && own != ',' && own != '.');
        let parts = parts
            .map(|own| own.trim_matches([',', '.']))
            .filter(|own| !own.is_empty());
        for own in parts {
            let groups: Vec<&str> = own.split(',').collect();
            let last = groups.len() - 1;
            let is_grouped = |(at, own): (usize, &&str)| {
                let whole = own.split('.').next().unwrap_or("");
                at == 0 && own.len() <= 3 || at > 0 && whole.len() == 3 && (at == last || own.len() == 3)
            };
            match groups.iter().enumerate().all(is_grouped) || last == 0 {
                true => *out.entry(own.to_owned()).or_insert(0) += 1,
                false => groups
                    .into_iter()
                    .for_each(|own| *out.entry(own.to_owned()).or_insert(0) += 1),
            }
        }
    }
    out
}

/// 문단 하나의 글과 모양
struct Seen {
    at: String,
    text: String,
    look: Value,
}

fn paragraphs(session: &mut Session) -> Result<Vec<Seen>> {
    let mut out = vec![];
    let mut cursor = None;
    loop {
        let view = View {
            limit: Some(5000),
            cursor: cursor.take(),
            ..View::default()
        };
        let mut own = session.inspect(Part::Formats, &view, Path::new(""))?;
        let next = own["next"].as_str().map(str::to_owned);
        let rows = own
            .as_object_mut()
            .and_then(|own| own.values_mut().find_map(Value::as_array_mut));
        for row in rows.into_iter().flatten() {
            let mut row = row.take();
            let at = row["at"].as_str().unwrap_or("").to_owned();
            if let Some(row) = row.as_object_mut() {
                row.remove("at");
                // 주소가 든 것은 앞에 문단이 끼면 달라진다.
                strip(row);
            }
            let document = session.document();
            let path = at.parse::<Address>().map_err(anyhow::Error::msg)?.resolve(document);
            let text = path.ok().and_then(|own| Some(document.paragraph(&own)?.plain_text()));
            out.push(Seen {
                at,
                text: text.unwrap_or_default(),
                look: row,
            });
        }
        cursor = next;
        if cursor.is_none() {
            return Ok(out);
        }
    }
}

/// 글자마다의 이 값. 글꼴이 같아지면 구간이 합쳐지므로 구간이 아니라 글자로 견주고, 이어서 같은 것은 하나로 적는다.
fn of_letters(look: &Value, key: &str) -> Vec<(u64, Value)> {
    let whole = look["char"][key].clone();
    let mut out: Vec<(u64, Value)> = vec![];
    for own in look["runs"].as_array().into_iter().flatten() {
        let value = own["char"].get(key).cloned().unwrap_or(whole.clone());
        if out.last().is_none_or(|(_, last)| *last != value) {
            let from = own["from"].as_u64();
            out.push((from.unwrap_or(0), value));
        }
    }
    if out.is_empty() { vec![(0, whole)] } else { out }
}

/// 글자 모양이 여럿인 문단에서 구간마다의 이 값
fn runs(look: &Value, key: &str) -> Vec<Value> {
    let runs = look["runs"].as_array().into_iter().flatten();
    runs.filter_map(|own| own["char"].get(key).cloned()).collect()
}

/// 주소를 뺀다. 구간의 처음과 끝은 문단 안의 자리만 남긴다.
fn strip(own: &mut Map<String, Value>) {
    for key in ["from", "to"] {
        if let Some(value) = own.get_mut(key) {
            let offset = value
                .as_str()
                .and_then(|own| own.rsplit_once('@')?.1.parse::<u64>().ok());
            *value = json!(offset);
        }
    }
    let is_address = |own: &Value| {
        own.as_str().is_some_and(|own| {
            own.strip_prefix('s')
                .is_some_and(|rest| rest.starts_with(|own: char| own.is_ascii_digit()))
        })
    };
    own.retain(|_, value| !is_address(value));
    for value in own.values_mut() {
        match value {
            Value::Object(own) => strip(own),
            Value::Array(all) => all.iter_mut().filter_map(Value::as_object_mut).for_each(strip),
            _ => {}
        }
    }
}

fn is_under(at: &str, places: &[String]) -> bool {
    places.iter().any(|own| {
        at == own
            || at
                .strip_prefix(&own[..])
                .is_some_and(|rest| rest.starts_with(['/', 'c']) || own.ends_with("s1"))
    })
}

/// 바뀌어도 되는 곳 밖에서 달라지거나, 없어지거나, 새로 생긴 문단. 문단이 늘거나 줄면 주소가 달라지므로, 글과 모양이 같은 것끼리 차례를 지켜 가장 많이 짝짓는다.
fn strays(before: &[Seen], after: &[Seen], only: &[String], adds: usize) -> Vec<String> {
    let same = |a: &Seen, b: &Seen| a.text == b.text && a.look == b.look;
    // longest[i][j]: before의 i부터와 after의 j부터에서 짝지을 수 있는 수
    let mut longest = vec![vec![0_u32; after.len() + 1]; before.len() + 1];
    for i in (0..before.len()).rev() {
        for j in (0..after.len()).rev() {
            longest[i][j] = match same(&before[i], &after[j]) {
                true => longest[i + 1][j + 1] + 1,
                false => longest[i + 1][j].max(longest[i][j + 1]),
            };
        }
    }
    let (mut i, mut j, mut gone, mut new) = (0, 0, vec![], vec![]);
    while i < before.len() || j < after.len() {
        if i < before.len() && j < after.len() && same(&before[i], &after[j]) {
            (i, j) = (i + 1, j + 1);
        } else if j == after.len() || i < before.len() && longest[i + 1][j] >= longest[i][j + 1] {
            gone.push(&before[i]);
            i += 1;
        } else {
            new.push(&after[j]);
            j += 1;
        }
    }
    gone.retain(|own| !is_under(&own.at, only));
    new.retain(|own| !is_under(&own.at, only));
    // 새로 생겨도 되는 만큼은 뺀다. 없어진 것이 있으면 그것이 바뀐 것이다.
    let more = new.len().saturating_sub(gone.len());
    let mut out: Vec<String> = gone
        .iter()
        .map(|own| format!("{}: {}", own.at, short(&own.text)))
        .collect();
    if more > adds {
        out.extend(
            new.iter()
                .map(|own| format!("새로 생김 {}: {}", own.at, short(&own.text))),
        );
    }
    out
}

fn check(own: &Expect, before: &[Seen], after: &[Seen], misses: &mut Vec<String>) {
    // 칸까지만 적었으면 그 칸의 모든 문단이다.
    let within = |all: &[Seen]| -> Vec<usize> {
        let under = |seen: &Seen| {
            seen.at == own.at
                || seen
                    .at
                    .strip_prefix(&own.at[..])
                    .is_some_and(|rest| rest.starts_with("/p"))
        };
        (0..all.len()).filter(|index| under(&all[*index])).collect()
    };
    let places = within(after);
    if places.is_empty() {
        return misses.push(format!("{}가 없다", own.at));
    }
    let text = |all: &[Seen], places: &[usize]| {
        places
            .iter()
            .map(|own| &all[*own].text[..])
            .collect::<Vec<_>>()
            .join("\n")
    };
    let now = text(after, &places);
    let was = text(before, &within(before));
    let mut miss = |told: String| misses.push(format!("{}: {told}. 지금 글: {}", own.at, short(&now)));
    own.has
        .iter()
        .filter(|own| !now.contains(&own[..]))
        .for_each(|own| miss(format!("`{own}`가 없다")));
    own.lacks
        .iter()
        .filter(|own| now.contains(&own[..]))
        .for_each(|own| miss(format!("`{own}`가 남아 있다")));
    if !own.any.is_empty() && !own.any.iter().any(|own| now.contains(&own[..])) {
        miss(format!("{:?} 가운데 아무것도 없다", own.any));
    }
    if let Some(ratio) = own.shorter
        && now.chars().count() as f64 > was.chars().count() as f64 * ratio
    {
        miss("짧아지지 않았다".into());
    }
    let look = &after[places[0]].look;
    for (kind, wanted) in [("char", &own.chars), ("para", &own.para)] {
        for (key, value) in wanted {
            let mut seen = vec![look[kind][key].clone()];
            seen.extend(runs(look, key).into_iter().filter(|_| kind == "char"));
            if seen.iter().any(|own| !own.is_null() && own != value) || seen.iter().all(Value::is_null) {
                miss(format!("{key}가 {value}가 아니라 {seen:?}다"));
            }
        }
    }
}

fn short(text: &str) -> String {
    let text = text.replace('\n', " / ");
    match text.char_indices().nth(90) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text,
    }
}
