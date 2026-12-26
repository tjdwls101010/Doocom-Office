//! 개발용 문서에서 무작위로 뽑은 요청. 손으로 적은 요청은 문서 여섯만 쓰므로, 릴리스마다 다른 문서로 시켜 본다.
//!
//! 같은 씨앗이면 같은 요청이다. 어느 문서의 어느 문단을 고를지는 씨앗과 문서의 해시로 정하고, 문서의 차례나 시간에 기대지 않는다. 기대값도 문서에서 저절로 나오는 것만 쓴다: 바뀌어도 되는 곳, 있어야 하는 글, 입혀야 하는 모양.

use super::{
    List, Source,
    grade::{Expect, Request},
};
use crate::corpus::list::{self, sha256};
use anyhow::Result;
use doocom_engine::{Part, Session, View};
use doocom_fonts::Fonts;
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};

const DEV: &str = "corpus/dev.toml";

/// 요청의 갈래. 앞의 다섯은 바뀐 글과 모양까지 기계가 판정하고, 나머지는 시키지 않은 변화와 숫자만 기계가 보고 답은 사람이 읽는다.
const KINDS: [(&str, Draw); 10] = [
    ("짧게", shorter),
    ("끼우기", insert),
    ("표", table),
    ("바꾸기", replace),
    ("줄", row),
    ("서식", tidy),
    ("맞춤법", spelling),
    ("어긋남", conflicts),
    ("요약", summary),
    ("묻기", about),
];

type Draw = fn(&Subject) -> Option<Request>;

/// 요청을 뽑을 문서 하나
struct Subject {
    paragraphs: Vec<Paragraph>,
    tables: Vec<Value>,
    /// 씨앗과 문서의 해시. 고르는 것마다 다른 말을 이어 붙여 쓴다.
    seed: String,
}

struct Paragraph {
    at: String,
    page: u64,
    text: String,
}

pub fn list(count: usize, seed: u64) -> Result<List> {
    let own = list::List::read(Path::new(DEV))?;
    let mut entries = own.document;
    entries.retain(|own| own.group().ends_with("일반"));
    let key = |own: &list::Entry| sha256(format!("{seed} {}", own.sha256).as_bytes());
    entries.sort_by_cached_key(key);
    let mut wanted: Vec<_> = KINDS.iter().cycle().take(count).collect();
    let mut out = List {
        root: own.root.clone(),
        is_random: true,
        documents: HashMap::new(),
        request: vec![],
    };
    for entry in &entries {
        if wanted.is_empty() {
            break;
        }
        let Some(subject) = Subject::read(&own.root.join(&entry.path), key(entry)) else {
            continue;
        };
        let drawn = wanted
            .iter()
            .enumerate()
            .find_map(|(at, (name, draw))| Some((at, *name, draw(&subject)?)));
        let Some((at, name, request)) = drawn else { continue };
        wanted.remove(at);
        let number = out.request.len() + 1;
        let document = format!("d{number:02}");
        out.documents
            .insert(document.clone(), Source::at(entry.path.clone().into()));
        out.request.push(Request {
            name: format!("{number:02}-{name}"),
            document,
            ..request
        });
    }
    Ok(out)
}

impl Subject {
    /// 열지 못하거나, 너무 짧거나 긴 문서는 쓰지 않는다.
    fn read(path: &Path, seed: String) -> Option<Subject> {
        const MOST: usize = 4000;
        let mut session = Session::open(path, None, Fonts::installed().ok()?).ok()?;
        let mut view = |part| {
            let view = View {
                limit: Some(MOST),
                ..View::default()
            };
            let own = session.inspect(part, &view, Path::new("")).ok()?;
            own["next"].is_null().then_some(own)
        };
        let text = view(Part::Text)?;
        let paragraphs = text["paragraphs"].as_array()?.iter().map(|own| {
            Some(Paragraph {
                at: own["at"].as_str()?.to_owned(),
                page: own["page"].as_u64().unwrap_or(1),
                text: own["text"].as_str()?.to_owned(),
            })
        });
        let paragraphs: Vec<_> = paragraphs.collect::<Option<_>>()?;
        let letters: usize = paragraphs.iter().map(|own| own.text.chars().count()).sum();
        let tables = view(Part::Tables)?["tables"].as_array().cloned().unwrap_or_default();
        (letters >= 300).then_some(Subject {
            paragraphs,
            tables,
            seed,
        })
    }

    /// `all` 가운데 하나. 같은 문서와 씨앗이면 같은 것이다.
    fn pick<'a, T>(&self, what: &str, all: &'a [T]) -> Option<&'a T> {
        let hash = sha256(format!("{} {what}", self.seed).as_bytes());
        let number = usize::from_str_radix(hash.get(..8)?, 16).ok()?;
        all.get(number.checked_rem(all.len())?)
    }

    fn letters(&self) -> usize {
        self.paragraphs.iter().map(|own| own.text.chars().count()).sum()
    }

    /// 사람이 "그 문단"이라고 부를 수 있는, 이 문서에 하나뿐인 첫머리
    fn head(&self, own: &Paragraph) -> Option<String> {
        let head: String = own.text.trim().chars().take(22).collect();
        let same = self
            .paragraphs
            .iter()
            .filter(|own| own.text.trim().starts_with(&head[..]));
        (same.count() == 1).then_some(head)
    }

    /// 표 하나와, 사람이 그 표라고 부를 수 있는 첫 줄의 글
    fn table(&self, fits: impl Fn(&Value) -> bool) -> Option<(&Value, String)> {
        let outer = |own: &&Value| own["table"].as_str().is_some_and(|own| own.matches("/t").count() == 1);
        let all: Vec<&Value> = self.tables.iter().filter(outer).filter(|own| fits(own)).collect();
        let own = *self.pick("표", &all)?;
        let first = |own: &Value| own["cells"][0]["text"].clone();
        let same = self.tables.iter().filter(|other| first(other) == first(own)).count();
        let names: Vec<String> = first_row(own)
            .take(3)
            .map(|(_, text)| text.chars().take(14).collect())
            .collect();
        (same == 1 && !names.is_empty()).then(|| (own, names.join(", ")))
    }
}

/// 개체나 탭이 없는 한 줄의 글
fn is_bare(own: &str) -> bool {
    !own.is_empty() && !own.contains(['\u{fffc}', '\t', '\n', '\u{2028}'])
}

/// 표의 첫 줄에서 글이 있는 칸들의 (주소, 글)
fn first_row(table: &Value) -> impl Iterator<Item = (&str, &str)> {
    let cells = table["cells"].as_array().into_iter().flatten();
    cells
        .filter_map(|own| Some((own["at"].as_str()?, own["text"].as_str()?.trim())))
        .filter(|(at, text)| at.contains("/r1c") && is_bare(text))
}

fn is_body(at: &str) -> bool {
    at.matches('/').count() == 1
}

/// 숫자나 글의 모양만 본 뒤 판정할 것이 없는 요청
fn plain(text: impl Into<String>) -> Request {
    Request {
        text: text.into(),
        ..Request::default()
    }
}

fn whole() -> Option<Vec<String>> {
    Some(vec!["s1".into(), "s2".into(), "s3".into(), "s4".into()])
}

fn shorter(own: &Subject) -> Option<Request> {
    let fits = |own: &&Paragraph| {
        let hangul = own.text.chars().filter(|own| ('가'..='힣').contains(own)).count();
        !own.at.contains("/t") && is_bare(&own.text) && (90..=400).contains(&own.text.chars().count()) && hangul > 50
    };
    let all: Vec<_> = own.paragraphs.iter().filter(fits).collect();
    let one = own.pick("문단", &all)?;
    let head = own.head(one)?;
    Some(Request {
        only: Some(vec![one.at.clone()]),
        expect: vec![Expect {
            shorter: Some(0.97),
            ..Expect::at(&one.at)
        }],
        ..plain(format!(
            "{}쪽의 '{head}…'로 시작하는 문단을 뜻과 숫자를 그대로 지키면서 더 짧게 다듬어 줘.",
            one.page
        ))
    })
}

fn insert(own: &Subject) -> Option<Request> {
    let fits =
        |own: &&Paragraph| is_body(&own.at) && is_bare(&own.text) && (15..=200).contains(&own.text.chars().count());
    let all: Vec<_> = own.paragraphs.iter().filter(fits).collect();
    let one = own.pick("문단", &all)?;
    let head = own.head(one)?;
    let (section, number) = one.at.split_once("/p")?;
    let line = "자세한 내용은 담당 부서에 문의한다.";
    Some(Request {
        only: Some(vec![]),
        adds: 1,
        expect: vec![Expect {
            has: vec![line.into()],
            ..Expect::at(&format!("{section}/p{}", number.parse::<usize>().ok()? + 1))
        }],
        ..plain(format!(
            "{}쪽의 '{head}…' 문단 바로 뒤에 '{line}'를 새 문단으로 넣어 줘. 모양은 앞 문단과 같게 해 줘.",
            one.page
        ))
    })
}

fn is_large(own: &Value, rows: u64) -> bool {
    own["rows"].as_u64() >= Some(rows) && own["columns"].as_u64() >= Some(3)
}

fn table(own: &Subject) -> Option<Request> {
    let (table, names) = own.table(|own| is_large(own, 3) && first_row(own).count() >= 3)?;
    let look = json!({ "color": "#FF0000", "bold": true });
    let expect = first_row(table).map(|(at, _)| Expect {
        chars: look.as_object().cloned().unwrap_or_default(),
        ..Expect::at(at)
    });
    Some(Request {
        only: Some(vec![table["table"].as_str()?.into()]),
        same_text: true,
        expect: expect.collect(),
        ..plain(format!(
            "{}쪽에 있는 표(첫 줄이 '{names}'로 시작하는 표)의 첫 줄 글자를 모두 빨간색(#FF0000)으로 하고 진하게 해 줘.",
            table["page"]
        ))
    })
}

fn replace(own: &Subject) -> Option<Request> {
    let words = Regex::new(r"(^|[^가-힣A-Za-z0-9])([가-힣]{3,6})($|[^가-힣A-Za-z0-9])").ok()?;
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for own in &own.paragraphs {
        let mut inside: Vec<&str> = words
            .captures_iter(&own.text)
            .filter_map(|own| Some(own.get(2)?.as_str()))
            .collect();
        inside.sort_unstable();
        inside.dedup();
        inside.into_iter().for_each(|own| *counts.entry(own).or_default() += 1);
    }
    // 다른 낱말의 일부로도 나오면 무엇을 바꿔야 맞는지 정해지지 않는다.
    let alone = |(word, count): &(&str, usize)| {
        let all: usize = own.paragraphs.iter().map(|own| own.text.matches(word).count()).sum();
        (3..=25).contains(count) && all == *count
    };
    let all: Vec<(&str, usize)> = counts.into_iter().filter(alone).collect();
    let (word, _) = own.pick("낱말", &all)?;
    let places = own.paragraphs.iter().filter(|own| own.text.contains(word));
    let places: Vec<String> = places.map(|own| own.at.clone()).collect();
    let expect = places.iter().map(|at| Expect {
        has: vec!["두루미".into()],
        lacks: vec![(*word).into()],
        ..Expect::at(at)
    });
    Some(Request {
        expect: expect.collect(),
        only: Some(places),
        ..plain(format!("문서 전체에서 '{word}'라는 말을 모두 '두루미'로 바꿔 줘."))
    })
}

fn row(own: &Subject) -> Option<Request> {
    let fits = |own: &Value| {
        let cells = own["cells"].as_array().into_iter().flatten();
        is_large(own, 4) && !cells.into_iter().any(|own| own.get("rows").is_some())
    };
    let (table, names) = own.table(fits)?;
    let address = table["table"].as_str()?;
    Some(Request {
        only: Some(vec![address.into()]),
        adds: 12,
        expect: vec![Expect {
            has: vec!["비고".into()],
            ..Expect::at(&format!("{address}/r{}c1/p1", table["rows"].as_u64()? + 1))
        }],
        ..plain(format!(
            "{}쪽에 있는 표(첫 줄이 '{names}'로 시작하는 표)의 맨 아래에 줄을 하나 더하고 첫 칸에 '비고'라고 적어 줘.",
            table["page"]
        ))
    })
}

/// 문서 전체를 읽어야 하는 요청에 쓸 만한 길이인가
fn is_readable(own: &Subject, most: usize) -> Option<()> {
    (own.letters() > 800 && own.paragraphs.len() < most).then_some(())
}

fn tidy(own: &Subject) -> Option<Request> {
    is_readable(own, 400)?;
    Some(Request {
        only: whole(),
        same_text: true,
        ..plain("내용은 그대로 두고, 전체적으로 서식을 깔끔하고 가지런하게 다듬어 줘.")
    })
}

fn spelling(own: &Subject) -> Option<Request> {
    is_readable(own, 700)?;
    Some(Request {
        only: whole(),
        ..plain("맞춤법과 띄어쓰기가 틀린 곳만 고쳐 줘. 다른 것은 건드리지 마.")
    })
}

fn conflicts(own: &Subject) -> Option<Request> {
    is_readable(own, 900)?;
    Some(plain(
        "이 문서에서 날짜나 숫자, 합계가 서로 어긋난 곳이 있는지 찾아서 알려 줘. 고치지는 마.",
    ))
}

fn summary(own: &Subject) -> Option<Request> {
    is_readable(own, 900)?;
    Some(Request {
        only: Some(vec![]),
        adds: 4,
        ..plain("문서의 맨 끝에 이 문서의 핵심을 세 줄로 정리한 문단 셋을 넣어 줘. 본문과 같은 모양으로 해 줘.")
    })
}

fn about(_: &Subject) -> Option<Request> {
    Some(plain(
        "이 문서가 무엇에 대한 문서이고 누가 읽어야 하는지 두 문장으로 알려 줘.",
    ))
}
