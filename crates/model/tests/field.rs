//! 필드의 명령 글. 기대값은 한글이 저장한 문서에 적힌 글이다.

#![allow(clippy::unwrap_used)]

use doocom_model::field::{ClickHere, Field, FieldKind, Link, LinkKind, MemoStamp};

fn click(guide: &str, memo: &str) -> ClickHere {
    ClickHere {
        guide: guide.into(),
        memo: memo.into(),
    }
}

/// `form-01`, `mois-child-safety-2022`, `80168_regulatory_analysis`에 적힌 글이다.
#[test]
fn 누름틀의_명령_글을_풀고_한글과_똑같이_적는다() {
    for (command, own) in [
        (
            "Clickhere:set:48:Direction:wstring:6:여기에 입력 HelpState:wstring:0:  ",
            click("여기에 입력", ""),
        ),
        (
            "Clickhere:set:77:Direction:wstring:26:이곳을 마우스로 누르고 본문 내용을 입력하세요. HelpState:wstring:8:본문 내용 입력  ",
            click("이곳을 마우스로 누르고 본문 내용을 입력하세요.", "본문 내용 입력"),
        ),
        (
            "Clickhere:set:45:Direction:wstring:3:안건명 HelpState:wstring:0:  ",
            click("안건명", ""),
        ),
    ] {
        assert_eq!(ClickHere::parse(command), own);
        assert_eq!(own.command(), command);
    }
}

/// 길이는 UTF-16 단위로 세므로, 두 단위가 드는 글자와 구분 글자가 안내문에 있어도 풀린다.
#[test]
fn 안내문에_어떤_글자가_있어도_되돌아온다() {
    let own = click("a:b; HelpState:wstring:3:\u{1F600}", "줄\r\n바꿈;:");
    assert_eq!(ClickHere::parse(&own.command()), own);
}

/// 옛 한글이 적은 꼴. `2025 행정업무운영 편람(최종)`의 것이다.
#[test]
fn 옛_누름틀은_안내문과_메모를_차례로_적는다() {
    assert_eq!(
        ClickHere::parse("본문을 입력하십시오;본문내용;"),
        click("본문을 입력하십시오", "본문내용")
    );
    assert_eq!(
        ClickHere::parse("0000-000000;0000-000000\\;charshape=b;"),
        click("0000-000000", "0000-000000;charshape=b")
    );
}

#[test]
fn 하이퍼링크의_갈래와_주소를_안다() {
    let link = |kind, target: &str| Link {
        kind,
        target: target.into(),
    };
    for (command, own) in [
        (
            "http\\://www.hancom.co.kr;1;0;0;",
            link(LinkKind::Web, "http://www.hancom.co.kr"),
        ),
        ("mailto:mosfpr@korea.kr;2;0;0", link(LinkKind::Mail, "mosfpr@korea.kr")),
        (
            "?예제 \\: 배포용 문서 만들기;0;0;0;",
            link(LinkKind::Bookmark, "예제 : 배포용 문서 만들기"),
        ),
        (".\\\\Textmail.hwp;0;0;1;", link(LinkKind::File, ".\\Textmail.hwp")),
    ] {
        assert_eq!(Link::parse(command), own);
        assert_eq!(own.command(), command);
    }
    // 개체를 가리키는 것은 뒤의 값이 다르지만 이 문서 안이다.
    assert_eq!(
        Link::parse("?#966863430;0;1;0;"),
        link(LinkKind::Bookmark, "#966863430")
    );
    assert_eq!(
        Link::parse("https\\://www.law.go.kr/a.do\\?b=1&c=\\#AJAX;1;5;0;").target,
        "https://www.law.go.kr/a.do?b=1&c=#AJAX"
    );
}

/// `aift.hwpx`의 메모. 같은 필드에 `Author`가 user로, `CreateDateTime`이 한국 시각인 2026-04-14T21:36:44Z로 적혀 있다.
#[test]
fn 메모를_단_이와_때를_안다() {
    let own = MemoStamp::parse("MEMO/65535/1/1517431184/31247371/user/\\;;").unwrap();
    assert_eq!(own.author, "user");
    assert_eq!(own.created.unwrap().to_string(), "2026-04-14T12:36:44Z");
    assert_eq!(MemoStamp::parse("$RevisionDelete;"), None);
}

#[test]
fn 갈래가_다른_필드의_글은_풀지_않는다() {
    let own = Field {
        kind: FieldKind::Formula,
        command: "=SUM(?2:?5)??%g,;;4,319".into(),
        ..Field::default()
    };
    assert_eq!((own.as_click_here(), own.as_link(), own.as_memo()), (None, None, None));
}
