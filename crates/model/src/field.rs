//! 필드: 누름틀, 하이퍼링크, 블록 책갈피, 계산식, 메모처럼 본문의 한 구간에 뜻을 붙이는 것
//!
//! 구간은 `ControlKind::FieldBegin`과 `FieldEnd` 한 쌍이 두르고, 뜻은 시작하는 쪽에만 있다. 한글은 필드마다의 값을 한 줄의 명령 글로 적고 두 형식이 그 글을 똑같이 쓴다. 그래서 수식의 스크립트처럼 글을 그대로 갖고, 아는 갈래의 값은 물을 때 푼다. 모르는 갈래와 모르는 꼴도 이 글이 있어 잃지 않는다.

use crate::information::Timestamp;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Field {
    pub kind: FieldKind,
    /// 누름틀과 책갈피의 이름
    pub name: String,
    pub command: String,
    /// 읽기 전용이거나 양식 모드인 문서에서도 고칠 수 있다.
    pub form_editable: bool,
    /// 사용자가 내용을 고쳤다. 거짓인 누름틀 안의 글은 안내문이다.
    pub modified: bool,
    /// 메모와 교정 부호의 번호. 다른 필드는 0이다.
    pub number: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FieldKind {
    /// 누름틀
    ClickHere,
    Hyperlink,
    /// 블록 책갈피. 한 지점의 책갈피는 `Setting::Bookmark`다.
    Bookmark,
    /// 표의 계산식
    Formula,
    /// 상호 참조
    CrossReference,
    Date,
    /// 문서를 만들거나 고친 날짜
    DocumentDate,
    /// 파일의 이름과 경로
    Path,
    /// 문서 요약
    Summary,
    UserInformation,
    MailMerge,
    /// 메모의 글은 시작하는 컨트롤의 `ListRole::Memo` 목록에 있다.
    Memo,
    Proofreading(Proofreading),
    /// 가린 개인 정보
    PrivateInformation,
    TableOfContents,
    Citation,
    Bibliography,
    Metadata,
    #[default]
    Unknown,
}

/// 교정 부호
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proofreading {
    Sign,
    Delete,
    Attach,
    Clipping,
    Sawtooth,
    Thinking,
    Praise,
    Line,
    SimpleChange,
    Hyperlink,
    LineAttach,
    LineLink,
    LineTransfer,
    RightMove,
    LeftMove,
    Transfer,
    SimpleInsert,
    Split,
    Change,
}

/// 누름틀의 값
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClickHere {
    /// 내용을 채우기 전에 보이는 글
    pub guide: String,
    /// 누름틀에 커서가 있을 때 상황선에 보이는 설명
    pub memo: String,
}

/// 하이퍼링크가 가리키는 곳
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub kind: LinkKind,
    /// 주소, `mailto:`를 뺀 전자우편, 책갈피의 이름, 파일의 경로
    pub target: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    Web,
    Mail,
    /// 이 문서 안의 책갈피나 개체
    Bookmark,
    File,
}

/// 메모를 누가 언제 달았는가
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoStamp {
    pub author: String,
    pub created: Option<Timestamp>,
}

const MAIL: &str = "mailto:";

impl ClickHere {
    /// 옛 한글은 `안내문;메모;`로 적었다. 새 꼴은 길이를 함께 적어 안내문에 어떤 글자가 있어도 된다.
    pub fn parse(command: &str) -> ClickHere {
        let modern = || {
            let (_, rest) = command.strip_prefix("Clickhere:set:")?.split_once(':')?;
            let (guide, rest) = counted(rest.strip_prefix("Direction:wstring:")?)?;
            let memo = rest.trim_start().strip_prefix("HelpState:wstring:").and_then(counted);
            Some(ClickHere {
                guide,
                memo: memo.map_or(String::new(), |(memo, _)| memo),
            })
        };
        modern().unwrap_or_else(|| {
            let mut parts = split(command).into_iter();
            ClickHere {
                guide: parts.next().unwrap_or_default(),
                memo: parts.next().unwrap_or_default(),
            }
        })
    }

    /// 한글이 적는 꼴. 한글이 저장한 누름틀 1,797개의 글과 한 글자도 다르지 않다.
    pub fn command(&self) -> String {
        let length = |text: &str| text.encode_utf16().count();
        let body = format!(
            "Direction:wstring:{}:{} HelpState:wstring:{}:{} ",
            length(&self.guide),
            self.guide,
            length(&self.memo),
            self.memo
        );
        format!("Clickhere:set:{}:{body} ", length(&body))
    }
}

/// `6:여기에 입력 …`에서 센 만큼의 글과 그 뒤
fn counted(text: &str) -> Option<(String, &str)> {
    let (count, rest) = text.split_once(':')?;
    let count: usize = count.parse().ok()?;
    let mut units = 0;
    let end = rest.char_indices().find(|(_, own)| {
        let is_past = units >= count;
        units += own.len_utf16();
        is_past
    });
    let (own, rest) = rest.split_at(end.map_or(rest.len(), |(at, _)| at));
    Some((own.to_owned(), rest))
}

/// `;`로 나뉜 값들. `\` 뒤의 글자는 그 글자 그대로다.
fn split(command: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut characters = command.chars();
    while let Some(own) = characters.next() {
        match own {
            ';' => out.push(String::new()),
            '\\' => out
                .last_mut()
                .into_iter()
                .for_each(|last| last.extend(characters.next())),
            own => out.last_mut().into_iter().for_each(|last| last.push(own)),
        }
    }
    out
}

fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for own in text.chars() {
        if matches!(own, '\\' | ':' | ';' | '?' | '#') {
            out.push('\\');
        }
        out.push(own);
    }
    out
}

impl Link {
    /// 하이퍼링크의 명령 글. 개체에 건 하이퍼링크도 같은 글이다.
    ///
    /// 주소 다음의 값이 갈래다. 1은 웹, 2는 전자우편, 0은 한글 문서이고, 문서의 이름 없이 `?`로 시작하면 이 문서 안이다.
    pub fn parse(command: &str) -> Link {
        let mut parts = split(command).into_iter();
        let target = parts.next().unwrap_or_default();
        let (kind, target) = match parts.next().as_deref() {
            Some("2") => (LinkKind::Mail, target.strip_prefix(MAIL).unwrap_or(&target).to_owned()),
            Some("0") => match target.strip_prefix('?').filter(|_| command.starts_with('?')) {
                Some(inside) => (LinkKind::Bookmark, inside.to_owned()),
                None => (LinkKind::File, target),
            },
            _ => (LinkKind::Web, target),
        };
        Link { kind, target }
    }

    pub fn command(&self) -> String {
        let target = escaped(&self.target);
        match self.kind {
            LinkKind::Web => format!("{target};1;0;0;"),
            LinkKind::Mail => format!("{MAIL}{target};2;0;0"),
            LinkKind::Bookmark => format!("?{target};0;0;0;"),
            LinkKind::File => format!("{target};0;0;1;"),
        }
    }
}

impl MemoStamp {
    /// `MEMO/모양/번호/시각의 아래 32비트/위 32비트/만든 이/…`. 시각은 1601년부터 센 100나노초다.
    pub fn parse(command: &str) -> Option<MemoStamp> {
        const EPOCH: i64 = 11_644_473_600;
        let mut parts = command.strip_prefix("MEMO/")?.split('/').skip(2);
        let low = parts.next()?.parse::<u32>().ok();
        let high = parts.next()?.parse::<u32>().ok();
        let ticks = low.zip(high).map(|(low, high)| u64::from(high) << 32 | u64::from(low));
        let seconds = ticks.and_then(|own| i64::try_from(own / 10_000_000).ok());
        Some(MemoStamp {
            author: parts.next().unwrap_or_default().to_owned(),
            created: seconds.map(|own| Timestamp(own - EPOCH)),
        })
    }
}

impl Field {
    pub fn click_here(name: &str, own: &ClickHere, form_editable: bool) -> Field {
        Field {
            kind: FieldKind::ClickHere,
            name: name.to_owned(),
            command: own.command(),
            form_editable,
            ..Field::default()
        }
    }

    pub fn hyperlink(link: &Link) -> Field {
        Field {
            kind: FieldKind::Hyperlink,
            command: link.command(),
            ..Field::default()
        }
    }

    /// 누름틀이면 그 안내문과 메모
    pub fn as_click_here(&self) -> Option<ClickHere> {
        (self.kind == FieldKind::ClickHere).then(|| ClickHere::parse(&self.command))
    }

    pub fn as_link(&self) -> Option<Link> {
        (self.kind == FieldKind::Hyperlink).then(|| Link::parse(&self.command))
    }

    pub fn as_memo(&self) -> Option<MemoStamp> {
        MemoStamp::parse(&self.command).filter(|_| self.kind == FieldKind::Memo)
    }
}
