//! 구조 규칙마다 어긋난 파일을 만들어 그 규칙이 잡는지 본다. 바탕이 되는 파일은 한글이 적는 꼴을 보고 손으로 쓴 XML이다.

#![allow(clippy::unwrap_used)]

use doocom_hwpx::{ReadError, validate};
use std::{
    collections::BTreeSet,
    io::{Cursor, Write},
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

const DECLARATION: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?>"#;
const NAMESPACES: &str = r#"xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph" xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hc="http://www.hancom.co.kr/hwpml/2011/core" xmlns:hh="http://www.hancom.co.kr/hwpml/2011/head""#;
const VERSION: &str = r#"<hv:HCFVersion xmlns:hv="http://www.hancom.co.kr/hwpml/2011/version" major="5"/>"#;
const SETTINGS: &str = r#"<ha:HWPApplicationSetting xmlns:ha="http://www.hancom.co.kr/hwpml/2011/app"/>"#;
/// 묶음 밖의 개체가 갖는 크기와 자리
const FRAME: &str = "<hp:sz/><hp:pos/><hp:outMargin/>";
const HEADER: &str = "Contents/header.xml";
const RELATIONS: &str = "META-INF/container.rdf";
const SECTION: &str = "Contents/section0.xml";
const CONTENT: &str = "Contents/content.hpf";

struct Part {
    name: String,
    text: String,
    method: CompressionMethod,
}

type File = Vec<Part>;

fn header() -> String {
    let font = r#"<hh:font id="0" face="바탕" type="TTF" isEmbedded="0"/>"#;
    let faces = ["HANGUL", "LATIN", "HANJA", "JAPANESE", "OTHER", "SYMBOL", "USER"];
    let faces = faces.map(|lang| format!(r#"<hh:fontface lang="{lang}" fontCnt="1">{font}</hh:fontface>"#));
    let faces = faces.concat();
    let fill =
        r#"<hc:fillBrush><hc:imgBrush mode="TILE"><hc:img binaryItemIDRef="image1"/></hc:imgBrush></hc:fillBrush>"#;
    let shape = |id: u8| {
        format!(
            r#"<hh:charPr id="{id}" height="1000" borderFillIDRef="1"><hh:fontRef hangul="0" latin="0" hanja="0" japanese="0" other="0" symbol="0" user="0"/></hh:charPr>"#
        )
    };
    let levels: String = (1..=7)
        .map(|level| format!(r#"<hh:paraHead level="{level}" charPrIDRef="4294967295">^{level}.</hh:paraHead>"#))
        .collect();
    let para = |id: u8, kind: &str, number: u8| {
        format!(
            r#"<hh:paraPr id="{id}" tabPrIDRef="0"><hh:heading type="{kind}" idRef="{number}" level="0"/><hh:border borderFillIDRef="1"/></hh:paraPr>"#
        )
    };
    let paras = [para(0, "NONE", 0), para(1, "NUMBER", 1), para(2, "BULLET", 1)].concat();
    let style = |id: u8, kind: &str| {
        format!(
            r#"<hh:style id="{id}" type="{kind}" name="바탕글" engName="Normal" paraPrIDRef="0" charPrIDRef="0" nextStyleIDRef="0" langID="1042" lockForm="0"/>"#
        )
    };
    let styles = [style(0, "PARA"), style(1, "CHAR")].concat();
    format!(
        r#"{DECLARATION}<hh:head {NAMESPACES} version="1.5" secCnt="1"><hh:beginNum page="1"/><hh:refList><hh:fontfaces itemCnt="7">{faces}</hh:fontfaces><hh:borderFills itemCnt="2"><hh:borderFill id="1"/><hh:borderFill id="2">{fill}</hh:borderFill></hh:borderFills><hh:charProperties itemCnt="2">{}{}</hh:charProperties><hh:tabProperties itemCnt="1"><hh:tabPr id="0"/></hh:tabProperties><hh:numberings itemCnt="1"><hh:numbering id="1" start="0">{levels}</hh:numbering></hh:numberings><hh:bullets itemCnt="1"><hh:bullet id="1" char="●"><hh:paraHead level="0" charPrIDRef="1"/></hh:bullet></hh:bullets><hh:paraProperties itemCnt="3">{paras}</hh:paraProperties><hh:styles itemCnt="2">{styles}</hh:styles><hh:trackChanges itemCnt="1"><hh:trackChange id="1" authorID="1"/></hh:trackChanges><hh:trackChangeAuthors itemCnt="1"><hh:trackChangeAuthor id="1" name="가"/></hh:trackChangeAuthors></hh:refList></hh:head>"#,
        shape(0),
        shape(1)
    )
}

fn paragraph(runs: &str, starts: &[u32]) -> String {
    let line = |start: &u32| {
        format!(
            r#"<hp:lineseg textpos="{start}" vertpos="0" vertsize="1000" textheight="1000" baseline="850" spacing="600" horzpos="0" horzsize="42520" flags="393216"/>"#
        )
    };
    let lines: String = starts.iter().map(line).collect();
    format!(
        r#"<hp:p id="0" paraPrIDRef="0" styleIDRef="0" pageBreak="0" columnBreak="0" merged="0">{runs}<hp:linesegarray>{lines}</hp:linesegarray></hp:p>"#
    )
}

fn list(text: &str) -> String {
    let inside = paragraph(
        &format!(r#"<hp:run charPrIDRef="0"><hp:t>{text}</hp:t></hp:run>"#),
        &[0],
    );
    format!(r#"<hp:subList id="">{inside}</hp:subList>"#)
}

fn section() -> String {
    let borders =
        ["BOTH", "EVEN", "ODD"].map(|kind| format!(r#"<hp:pageBorderFill type="{kind}" borderFillIDRef="1"/>"#));
    let definition = format!(
        r#"<hp:secPr id="" outlineShapeIDRef="1" memoShapeIDRef="0" masterPageCnt="1"><hp:pagePr width="59528" height="84186"/><hp:footNotePr/><hp:endNotePr/>{}<hp:masterPage idRef="masterpage0"/></hp:secPr><hp:ctrl><hp:colPr id="" colCount="1"/></hp:ctrl>"#,
        borders.concat()
    );
    let cell = |row: u8, column: u8, span: u8| {
        format!(
            r#"<hp:tc borderFillIDRef="1">{}<hp:cellAddr colAddr="{column}" rowAddr="{row}"/><hp:cellSpan colSpan="{span}" rowSpan="1"/><hp:cellSz width="1000" height="1000"/><hp:cellMargin left="0"/></hp:tc>"#,
            list("칸")
        )
    };
    // 첫 줄은 두 칸을 합쳤다.
    let rows = format!(
        "<hp:tr>{}</hp:tr><hp:tr>{}{}</hp:tr>",
        cell(0, 0, 2),
        cell(1, 0, 1),
        cell(1, 1, 1)
    );
    let zone = r#"<hp:cellzoneList><hp:cellzone startRowAddr="0" startColAddr="0" endRowAddr="1" endColAddr="1" borderFillIDRef="2"/></hp:cellzoneList>"#;
    let table = format!(r#"<hp:tbl id="1" rowCnt="2" colCnt="2" borderFillIDRef="1">{FRAME}{zone}{rows}</hp:tbl>"#);
    let shape = r#"<hp:offset/><hp:orgSz/><hp:curSz/><hp:flip/><hp:rotationInfo/><hp:renderingInfo><hc:transMatrix/><hc:scaMatrix/><hc:rotMatrix/></hp:renderingInfo>"#;
    let line = format!(r#"<hp:line groupLevel="1">{shape}</hp:line>"#);
    let group = format!(r#"<hp:container groupLevel="0">{shape}{line}{FRAME}</hp:container>"#);
    let number = r#"<hp:ctrl><hp:autoNum num="1"><hp:autoNumFormat type="DIGIT"/></hp:autoNum></hp:ctrl>"#;
    let others = format!(
        r#"<hp:pic id="2" groupLevel="0">{shape}<hc:img binaryItemIDRef="image1"/>{FRAME}</hp:pic><hp:switch><hp:case><hp:chart id="3" chartIDRef="Chart/chart1.xml">{FRAME}</hp:chart></hp:case></hp:switch>{group}{number}<hp:compose charPrCnt="2"><hp:charPr prIDRef="1"/><hp:charPr prIDRef="4294967295"/></hp:compose>"#
    );
    // 구역과 단이 16칸, "가"가 1칸, 필드 시작이 8칸이다.
    let first = format!(
        r#"<hp:run charPrIDRef="0">{definition}</hp:run><hp:run charPrIDRef="1"><hp:t charStyleIDRef="1">가</hp:t><hp:ctrl><hp:fieldBegin id="7" type="MEMO"><hp:parameters cnt="1"><hp:integerParam name="n">1</hp:integerParam></hp:parameters></hp:fieldBegin></hp:ctrl><hp:t>나<hp:tab width="1"/><hp:markpenEnd/>다</hp:t><hp:ctrl><hp:fieldEnd beginIDRef="7"/></hp:ctrl>{table}{others}</hp:run>"#
    );
    let body = [
        paragraph(&first, &[0, 25, 34]),
        paragraph(r#"<hp:run charPrIDRef="0"/>"#, &[0]),
    ]
    .concat();
    format!("{DECLARATION}<hs:sec {NAMESPACES}>{body}</hs:sec>")
}

fn base() -> File {
    let item = |id: &str, path: &str, kind: &str| format!(r#"<opf:item id="{id}" href="{path}" media-type="{kind}"/>"#);
    let xml = "application/xml";
    let items = [
        item("header", HEADER, xml),
        item("masterpage0", "Contents/masterpage0.xml", xml),
        item("image1", "BinData/image1.png", "image/png"),
        item("section0", SECTION, xml),
        item("settings", "settings.xml", xml),
    ];
    let content = format!(
        r#"{DECLARATION}<opf:package xmlns:opf="http://www.idpf.org/2007/opf/"><opf:manifest>{}<opf:item id="link" href="D:\그림.png" media-type="image/png" isEmbeded="0"/></opf:manifest><opf:spine><opf:itemref idref="header"/><opf:itemref idref="masterpage0"/><opf:itemref idref="section0"/></opf:spine></opf:package>"#,
        items.concat()
    );
    let container = r#"<ocf:container xmlns:ocf="urn:oasis:names:tc:opendocument:xmlns:container"><ocf:rootfiles><ocf:rootfile full-path="Contents/content.hpf"/></ocf:rootfiles></ocf:container>"#;
    let relations = r#"<rdf:RDF xmlns:rdf="r" xmlns:p="p"><p:hasPart rdf:resource="Contents/header.xml"/><p:hasPart rdf:resource="Contents/section0.xml"/></rdf:RDF>"#;
    let page = format!(
        r#"{DECLARATION}<masterPage {NAMESPACES} id="masterpage0" type="LAST_PAGE" pageNumber="0" pageDuplicate="0" pageFront="0">{}</masterPage>"#,
        list("바탕쪽")
    );
    let parts = [
        ("mimetype", "application/hwp+zip".to_owned()),
        ("version.xml", DECLARATION.to_owned() + VERSION),
        (HEADER, header()),
        ("BinData/image1.png", "그림".to_owned()),
        ("Contents/masterpage0.xml", page),
        (SECTION, section()),
        ("Chart/chart1.xml", "<c/>".to_owned()),
        ("settings.xml", DECLARATION.to_owned() + SETTINGS),
        (CONTENT, content),
        ("META-INF/container.xml", DECLARATION.to_owned() + container),
        (RELATIONS, relations.to_owned()),
    ];
    let part = |(name, text): (&str, String)| Part {
        name: name.to_owned(),
        text,
        method: if name == "mimetype" {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        },
    };
    parts.into_iter().map(part).collect()
}

fn pack(file: &File) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(vec![]));
    for part in file {
        let options = SimpleFileOptions::default().compression_method(part.method);
        zip.start_file(&part.name[..], options).unwrap();
        zip.write_all(part.text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn broken(file: &File) -> BTreeSet<&'static str> {
    let findings = validate(&pack(file), None).unwrap();
    findings.iter().map(|finding| finding.rule).collect()
}

/// 파트의 글에서 `from`이 처음 나오는 곳을 `to`로 바꾼다. 없으면 시험이 틀린 것이다.
fn replaced(part: &str, from: &str, to: &str) -> File {
    let mut file = base();
    let own = file.iter_mut().find(|own| own.name == part).unwrap();
    assert!(own.text.contains(from), "{part}에 {from}이 없다");
    own.text = own.text.replacen(from, to, 1);
    file
}

fn each_breaks_only(part: &str, cases: &[(&'static str, &str, &str)]) {
    for (rule, from, to) in cases {
        assert_eq!(
            broken(&replaced(part, from, to)),
            BTreeSet::from([*rule]),
            "{from} → {to}"
        );
    }
}

fn without(name: &str) -> File {
    let mut file = base();
    file.retain(|part| part.name != name);
    file
}

#[test]
fn 규칙을_지킨_파일은_어긋난_곳이_없다() {
    assert_eq!(validate(&pack(&base()), None).unwrap(), []);
}

#[test]
fn 꾸러미의_파트를_본다() {
    let only = |rule: &'static str, file: File| assert_eq!(broken(&file), BTreeSet::from([rule]), "{rule}");
    only("필수 파트", without("version.xml"));
    let mut file = base();
    file.swap(0, 1);
    only("mimetype의 자리", file);
    let mut file = base();
    file[0].method = CompressionMethod::Deflated;
    only("mimetype의 압축", file);
    let mut file = base();
    file[0].text.push('\n');
    only("mimetype의 내용", file);
    let mut file = base();
    file.push(Part {
        name: "Preview/".into(),
        text: String::new(),
        method: CompressionMethod::Stored,
    });
    only("파트의 이름", file);
    let mut file = base();
    file.push(Part {
        name: "BinData/image2.png".into(),
        text: String::new(),
        method: CompressionMethod::Stored,
    });
    only("목차에 있는 파트", file);
    each_breaks_only(
        "META-INF/container.xml",
        &[("뿌리 파일", "Contents/content.hpf", "content.hpf")],
    );
}

#[test]
fn 구역의_수와_이름을_본다() {
    each_breaks_only(HEADER, &[("구역의 수", r#"secCnt="1""#, r#"secCnt="2""#)]);
    let mut file = base();
    let extra = base().into_iter().find(|part| part.name == SECTION).unwrap();
    file.push(Part {
        name: "Contents/section2.xml".into(),
        ..extra
    });
    let expected = ["구역 파트의 이름", "목차에 있는 파트"];
    assert_eq!(broken(&file), BTreeSet::from(expected));
}

#[test]
fn 목차를_본다() {
    each_breaks_only(
        CONTENT,
        &[
            (
                "목차의 항목",
                r#"href="settings.xml" media-type="application/xml""#,
                r#"href="settings.xml" media-type="""#,
            ),
            ("목차의 항목", r#"<opf:item id="link""#, r#"<opf:item id="settings""#),
            ("목차의 파트", r#"isEmbeded="0""#, ""),
            (
                "읽는 차례",
                r#"<opf:itemref idref="header"/><opf:itemref idref="masterpage0"/>"#,
                r#"<opf:itemref idref="masterpage0"/><opf:itemref idref="none"/><opf:itemref idref="header"/>"#,
            ),
            ("읽는 차례", r#"<opf:itemref idref="section0"/>"#, ""),
        ],
    );
}

#[test]
fn 선언과_이름_공간을_본다() {
    for part in [HEADER, SECTION] {
        each_breaks_only(
            part,
            &[
                ("XML 선언", "<?xml", "\u{feff}<?xml"),
                (
                    "이름 공간",
                    r#" xmlns:hc="http://www.hancom.co.kr/hwpml/2011/core""#,
                    "",
                ),
            ],
        );
    }
    each_breaks_only(
        SECTION,
        &[
            ("이름 공간", "2011/paragraph", "2016/paragraph"),
            ("이름 공간", r#"<hp:pic id="2""#, r#"<hp:pic id="2" x:lock="0""#),
        ],
    );
    let mut page = replaced("Contents/masterpage0.xml", "<masterPage", "<page");
    page[4].text = page[4].text.replace("</masterPage>", "</page>");
    assert_eq!(broken(&page), BTreeSet::from(["뿌리 요소"]));
}

#[test]
fn 모양_표의_수와_번호를_본다() {
    each_breaks_only(
        HEADER,
        &[
            (
                "적힌 수와 자식의 수",
                r#"<hh:charProperties itemCnt="2""#,
                r#"<hh:charProperties itemCnt="3""#,
            ),
            ("적힌 수와 자식의 수", r#"fontCnt="1""#, r#"fontCnt="2""#),
            ("모양 표의 번호", r#"<hh:paraPr id="2""#, r#"<hh:paraPr id="5""#),
            ("모양 표의 번호", r#"<hh:font id="0""#, r#"<hh:font id="1""#),
            (
                "모양 표의 차례",
                "<hh:trackChanges",
                r#"<hh:memoProperties itemCnt="0"/><hh:binDataList/><hh:trackChanges"#,
            ),
        ],
    );
}

#[test]
fn 빈_모양_표와_없는_언어를_본다() {
    let tabs = r#"<hh:tabProperties itemCnt="1"><hh:tabPr id="0"/></hh:tabProperties>"#;
    let expected = ["문단 모양이 가리키는 탭", "비어 있지 않은 모양 표"];
    assert_eq!(broken(&replaced(HEADER, tabs, "")), BTreeSet::from(expected));
    let expected = ["글꼴의 언어", "글자 모양이 가리키는 글꼴"];
    let file = replaced(HEADER, r#"lang="HANJA""#, r#"lang="HANZI""#);
    assert_eq!(broken(&file), BTreeSet::from(expected));
}

#[test]
fn 모양_표가_가리키는_번호를_본다() {
    each_breaks_only(
        HEADER,
        &[
            ("글자 모양이 가리키는 글꼴", r#"user="0""#, r#"user="1""#),
            ("가리키는 테두리", r#"borderFillIDRef="1""#, r#"borderFillIDRef="0""#),
            (
                "가리키는 테두리",
                r#"<hh:border borderFillIDRef="1""#,
                r#"<hh:border borderFillIDRef="3""#,
            ),
            (
                "가리키는 그림",
                r#"binaryItemIDRef="image1""#,
                r#"binaryItemIDRef="image2""#,
            ),
            ("번호의 수준", r#"level="7""#, r#"level="8""#),
            (
                "문단 머리가 가리키는 글자 모양",
                r#"charPrIDRef="4294967295""#,
                r#"charPrIDRef="2""#,
            ),
            ("문단 모양이 가리키는 탭", r#"tabPrIDRef="0""#, r#"tabPrIDRef="1""#),
            (
                "문단 모양이 가리키는 문단 머리",
                r#"type="NONE" idRef="0""#,
                r#"type="NONE" idRef="1""#,
            ),
            (
                "문단 모양이 가리키는 문단 머리",
                r#"type="NUMBER" idRef="1""#,
                r#"type="NUMBER" idRef="2""#,
            ),
            (
                "문단 모양이 가리키는 문단 머리",
                r#"type="BULLET" idRef="1""#,
                r#"type="BULLET" idRef="2""#,
            ),
            ("스타일의 갈래", r#"type="CHAR""#, r#"type="TABLE""#),
            ("스타일이 가리키는 모양", r#"paraPrIDRef="0""#, r#"paraPrIDRef="3""#),
            (
                "스타일이 가리키는 모양",
                r#"nextStyleIDRef="0""#,
                r#"nextStyleIDRef="2""#,
            ),
            ("변경 추적의 사람", r#"authorID="1""#, r#"authorID="2""#),
        ],
    );
}

#[test]
fn 문단과_줄_정보를_본다() {
    each_breaks_only(
        SECTION,
        &[
            ("문단의 속성", r#" merged="0""#, ""),
            (
                "문단의 자식",
                "</hp:run><hp:linesegarray>",
                "</hp:run><hp:memo/><hp:linesegarray>",
            ),
            ("문단의 목록", "</hs:sec>", "<hp:tail/></hs:sec>"),
            ("가리키는 문단 모양", r#"paraPrIDRef="0""#, r#"paraPrIDRef="3""#),
            ("가리키는 스타일", r#"styleIDRef="0""#, r#"styleIDRef="2""#),
            (
                "가리키는 글자 모양",
                r#"<hp:run charPrIDRef="1""#,
                r#"<hp:run charPrIDRef="2""#,
            ),
            ("가리키는 글자 모양", r#"prIDRef="1""#, r#"prIDRef="2""#),
            ("가리키는 글자 스타일", r#"charStyleIDRef="1""#, r#"charStyleIDRef="2""#),
            ("글의 제어 문자", "칸", "칸&#9;"),
            (
                "ctrl에 든 컨트롤",
                r#"<hp:ctrl><hp:fieldEnd"#,
                r#"<hp:ctrl><hp:bookmark/><hp:fieldEnd"#,
            ),
            ("필드의 끝", r#"beginIDRef="7""#, r#"beginIDRef="8""#),
            // 25칸째는 "나", 34칸째는 "다"다. 그 사이는 탭이다.
            ("줄 정보", r#"textpos="34""#, r#"textpos="33""#),
            ("줄 정보", r#"textpos="34""#, r#"textpos="17""#),
            ("줄 정보", r#"textpos="0""#, r#"textpos="16""#),
            ("줄 정보", r#" flags="393216""#, ""),
        ],
    );
}

#[test]
fn 구역_정의와_컨트롤이_가리키는_것을_본다() {
    each_breaks_only(
        SECTION,
        &[
            (
                "구역 정의의 자식",
                r#"<hp:footNotePr/><hp:endNotePr/>"#,
                r#"<hp:endNotePr/><hp:footNotePr/>"#,
            ),
            ("구역 정의의 자식", r#"type="ODD""#, r#"type="BOTH""#),
            (
                "구역이 가리키는 번호와 메모",
                r#"outlineShapeIDRef="1""#,
                r#"outlineShapeIDRef="2""#,
            ),
            (
                "구역이 가리키는 번호와 메모",
                r#"memoShapeIDRef="0""#,
                r#"memoShapeIDRef="1""#,
            ),
            (
                "첫 문단의 구역 정의",
                r#"<hp:ctrl><hp:colPr id="" colCount="1"/></hp:ctrl>"#,
                "<hp:t>12345678</hp:t>",
            ),
            ("적힌 수와 자식의 수", r#"masterPageCnt="1""#, r#"masterPageCnt="0""#),
            ("적힌 수와 자식의 수", r#"charPrCnt="2""#, r#"charPrCnt="1""#),
            (
                "적힌 수와 자식의 수",
                r#"<hp:parameters cnt="1""#,
                r#"<hp:parameters cnt="2""#,
            ),
            ("가리키는 바탕쪽", r#"idRef="masterpage0""#, r#"idRef="masterpage1""#),
            (
                "가리키는 그림",
                r#"binaryItemIDRef="image1""#,
                r#"binaryItemIDRef="image2""#,
            ),
            ("가리키는 차트", "Chart/chart1.xml", "Chart/chart2.xml"),
        ],
    );
}

#[test]
fn 개체의_틀과_자식과_번호의_꼴을_본다() {
    each_breaks_only(
        SECTION,
        &[
            ("개체의 틀", "<hp:sz/>", ""),
            ("개체의 틀", "<hp:outMargin/></hp:pic>", "</hp:pic>"),
            ("개체의 틀", "<hp:pos/><hp:outMargin/></hp:chart>", "</hp:chart>"),
            ("개체의 틀", "</hp:line>", "<hp:sz/></hp:line>"),
            ("개체의 자식", "<hp:curSz/>", ""),
            ("개체의 자식", "<hc:transMatrix/>", ""),
            ("개체의 자식", "<hc:scaMatrix/><hc:rotMatrix/>", ""),
            (
                "개체의 자식",
                "<hc:scaMatrix/><hc:rotMatrix/>",
                "<hc:rotMatrix/><hc:scaMatrix/>",
            ),
            ("묶음의 깊이", r#"groupLevel="1""#, r#"groupLevel="0""#),
            ("번호의 꼴", r#"<hp:autoNumFormat type="DIGIT"/>"#, ""),
        ],
    );
}

#[test]
fn 바탕쪽의_갈래와_파트_목록을_본다() {
    each_breaks_only(
        "Contents/masterpage0.xml",
        &[
            ("바탕쪽의 갈래", "LAST_PAGE", "FIRST_PAGE"),
            ("바탕쪽의 갈래", r#"pageFront="0""#, ""),
        ],
    );
    let own = r#"<p:hasPart rdf:resource="Contents/section0.xml"/>"#;
    each_breaks_only(RELATIONS, &[("파트 목록", own, "")]);
    assert_eq!(broken(&without(RELATIONS)), BTreeSet::new());
}

#[test]
fn 표를_본다() {
    each_breaks_only(
        SECTION,
        &[
            ("표의 줄 수", "</hp:tbl>", "<hp:tr/></hp:tbl>"),
            ("칸의 자식", r#"<hp:cellMargin left="0"/>"#, ""),
            ("칸의 자식", r#"rowAddr="1""#, r#"rowAddr="0""#),
            ("표를 덮는 칸", r#"colSpan="2""#, r#"colSpan="1""#),
            ("표를 덮는 칸", r#"colAddr="1""#, r#"colAddr="0""#),
            ("표의 영역", r#"endRowAddr="1""#, r#"endRowAddr="2""#),
            (
                "가리키는 테두리",
                r#"endColAddr="1" borderFillIDRef="2""#,
                r#"endColAddr="1" borderFillIDRef="3""#,
            ),
        ],
    );
}

#[test]
fn 한글이_저장하는_느슨한_값은_어긋난_것이_아니다() {
    // 같은 자리에서 시작하는 줄, 글이 끝난 뒤에서 시작하는 줄, 그림을 정하지 않은 개체, 번호 없는 번호 문단
    let whole =
        |part: &str, from: &str, to: &str| assert_eq!(broken(&replaced(part, from, to)), BTreeSet::new(), "{to}");
    whole(SECTION, r#"textpos="34""#, r#"textpos="25""#);
    whole(SECTION, r#"textpos="34""#, r#"textpos="900""#);
    whole(SECTION, r#"binaryItemIDRef="image1""#, r#"binaryItemIDRef="""#);
    whole(HEADER, r#"type="NUMBER" idRef="1""#, r#"type="NUMBER" idRef="0""#);
}

#[test]
fn 풀_수_없는_문서는_통과가_아니다() {
    let lock = r#"<odf:manifest xmlns:odf="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><odf:file-entry full-path="Contents/section0.xml" media-type="application/xml" size="10"><odf:encryption-data checksum-type="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0#sha256-1k" checksum="AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="><odf:algorithm algorithm-name="http://www.w3.org/2001/04/xmlenc#aes256-cbc" initialisation-vector="AAAAAAAAAAAAAAAAAAAAAA=="/><odf:key-derivation key-derivation-name="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0#pbkdf2" key-size="32" iteration-count="1024" salt="AAAAAAAAAAAAAAAAAAAAAA=="/><odf:start-key-generation start-key-generation-name="http://www.w3.org/2000/09/xmldsig#sha256" key-size="32"/></odf:encryption-data></odf:file-entry></odf:manifest>"#;
    let mut file = base();
    file.push(Part {
        name: "META-INF/manifest.xml".into(),
        text: lock.into(),
        method: CompressionMethod::Deflated,
    });
    assert!(matches!(validate(&pack(&file), None), Err(ReadError::Encrypted)));
    assert!(matches!(validate(b"PK", None), Err(ReadError::Damaged(_))));
    let broken_xml = replaced(SECTION, "</hs:sec>", "");
    assert!(matches!(validate(&pack(&broken_xml), None), Err(ReadError::Damaged(_))));
}

/// 있어야 할 속성이 아예 없는 것도 어긋난 것이다.
#[test]
fn 속성이_빠진_것을_본다() {
    each_breaks_only(
        HEADER,
        &[
            (
                "적힌 수와 자식의 수",
                r#"<hh:charProperties itemCnt="2""#,
                "<hh:charProperties",
            ),
            ("적힌 수와 자식의 수", r#" fontCnt="1""#, ""),
            ("가리키는 테두리", r#" height="1000" borderFillIDRef="1""#, ""),
            ("가리키는 테두리", r#"<hh:border borderFillIDRef="1"/>"#, "<hh:border/>"),
            ("가리키는 테두리", r#"<hh:border borderFillIDRef="1"/>"#, ""),
            ("가리키는 그림", r#" binaryItemIDRef="image1""#, ""),
            (
                "문단 모양이 가리키는 문단 머리",
                r#"<hh:heading type="NONE" idRef="0" level="0"/>"#,
                "",
            ),
        ],
    );
    each_breaks_only(
        SECTION,
        &[
            ("적힌 수와 자식의 수", r#" masterPageCnt="1""#, ""),
            ("적힌 수와 자식의 수", r#" charPrCnt="2""#, ""),
            ("적힌 수와 자식의 수", r#"<hp:parameters cnt="1""#, "<hp:parameters"),
            (
                "가리키는 테두리",
                r#"type="BOTH" borderFillIDRef="1""#,
                r#"type="BOTH""#,
            ),
            ("가리키는 테두리", r#"colCnt="2" borderFillIDRef="1""#, r#"colCnt="2""#),
            ("가리키는 테두리", r#"<hp:tc borderFillIDRef="1""#, "<hp:tc"),
            (
                "가리키는 테두리",
                r#"endColAddr="1" borderFillIDRef="2""#,
                r#"endColAddr="1""#,
            ),
            ("가리키는 그림", r#" binaryItemIDRef="image1""#, ""),
            ("가리키는 차트", r#" chartIDRef="Chart/chart1.xml""#, ""),
        ],
    );
    // 시작과 끝이 모두 번호를 잃으면 서로 맞는 것처럼 보인다.
    let mut file = replaced(SECTION, r#"<hp:fieldBegin id="7""#, "<hp:fieldBegin");
    let own = file.iter_mut().find(|own| own.name == SECTION).unwrap();
    own.text = own.text.replace(r#" beginIDRef="7""#, "");
    assert_eq!(broken(&file), BTreeSet::from(["필드의 끝"]));
}

#[test]
fn 줄_정보의_값과_목록_밖의_문단을_본다() {
    each_breaks_only(
        SECTION,
        &[
            ("줄 정보", r#"vertpos="0""#, r#"vertpos="위""#),
            ("줄 정보", "<hp:lineseg ", "<hp:line "),
            (
                "문단의 목록",
                "<hp:cellzoneList>",
                "<hp:cellzoneList/><hp:caption><hp:p/></hp:caption><hp:cellzoneList>",
            ),
        ],
    );
    let mut page = base();
    let own = page
        .iter_mut()
        .find(|own| own.name == "Contents/masterpage0.xml")
        .unwrap();
    own.text = own.text.replace(&list("바탕쪽"), "");
    assert_eq!(broken(&page), BTreeSet::from(["문단의 목록"]));
}

#[test]
fn 본문이_아닌_파트도_깨진_xml이면_통과가_아니다() {
    for name in ["version.xml", "settings.xml", "Chart/chart1.xml"] {
        let mut file = base();
        file.iter_mut()
            .find(|own| own.name == name)
            .unwrap()
            .text
            .push_str("<open>");
        assert!(
            matches!(validate(&pack(&file), None), Err(ReadError::Damaged(_))),
            "{name}"
        );
    }
}

#[test]
fn 판과_설정_파트의_뿌리를_본다() {
    for (part, root, space) in [
        ("version.xml", "hv:HCFVersion", "2011/version"),
        ("settings.xml", "ha:HWPApplicationSetting", "2011/app"),
    ] {
        each_breaks_only(
            part,
            &[
                ("뿌리 요소", root, &format!("{root}x")),
                ("이름 공간", space, "2011/none"),
                ("XML 선언", "<?xml", "\u{feff}<?xml"),
            ],
        );
    }
}

#[test]
fn 뿌리의_이름_공간을_본다() {
    let wrong = "http://wrong.example/";
    each_breaks_only(
        "Contents/masterpage0.xml",
        &[("이름 공간", "<masterPage ", &format!(r#"<masterPage xmlns="{wrong}" "#))],
    );
    each_breaks_only(CONTENT, &[("이름 공간", "http://www.idpf.org/2007/opf/", wrong)]);
    each_breaks_only(
        "META-INF/container.xml",
        &[("이름 공간", "urn:oasis:names:tc:opendocument:xmlns:container", wrong)],
    );
}

#[test]
fn 열이_없는_표와_모르는_문단_머리와_바탕쪽의_문단을_본다() {
    let empty = r#"<hp:tbl id="999" rowCnt="1" colCnt="0" borderFillIDRef="1"><hp:sz/><hp:pos/><hp:outMargin/><hp:tr/></hp:tbl><hp:tbl id="1""#;
    each_breaks_only(SECTION, &[("표를 덮는 칸", r#"<hp:tbl id="1""#, empty)]);
    each_breaks_only(
        HEADER,
        &[(
            "문단 머리의 갈래",
            r#"type="NONE" idRef="0""#,
            r#"type="GARBAGE" idRef="0""#,
        )],
    );
    each_breaks_only(
        "Contents/masterpage0.xml",
        &[(
            "문단의 목록",
            "</masterPage>",
            r#"<hp:p paraPrIDRef="99999"/></masterPage>"#,
        )],
    );
}
