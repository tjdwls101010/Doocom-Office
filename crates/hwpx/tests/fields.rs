//! 필드, 책갈피, 메모, 변경 추적, 글자 겹침, 덧말, 찾아보기, 양식 개체, 개체의 설명문과 하이퍼링크. 기대하는 XML은 한글이 저장한 개발용 문서에서 떼어 온 요소다.

#![allow(clippy::unwrap_used)]

use doocom_hwpx::{Opened, read, write};
use doocom_model::{
    document::Document,
    field::FieldKind,
    form::{ButtonState, FormKind},
    mark::{ChangeKind, OverlapOutline, TrackedChange},
    number::Pages,
    object::Object,
    paragraph::{Control, ControlKind, Inline, ListRole, Paragraph, Setting},
    save::SaveReport,
    stored_layout::SettledLayout,
    style::{CharShapeId, StyleId},
};
use std::{
    io::{Cursor, Read, Write},
    sync::Arc,
};

const HEADER: &str = r##"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?><hh:head xmlns:hh="http://www.hancom.co.kr/hwpml/2011/head" version="1.5" secCnt="1"><hh:refList><hh:borderFills itemCnt="2"><hh:borderFill id="1" threeD="0" shadow="0" centerLine="NONE" breakCellSeparateLine="0"><hh:leftBorder type="NONE" width="0.1 mm" color="#000000"/></hh:borderFill><hh:borderFill id="2" threeD="0" shadow="0" centerLine="NONE" breakCellSeparateLine="0"><hh:leftBorder type="SOLID" width="0.1 mm" color="#000000"/></hh:borderFill></hh:borderFills><hh:charProperties itemCnt="1"><hh:charPr id="0" height="1000" textColor="#000000"/></hh:charProperties></hh:refList></hh:head>"##;
const CONTENT: &str = r#"<opf:package xmlns:opf="http://www.idpf.org/2007/opf/"><opf:metadata><opf:title/></opf:metadata><opf:manifest><opf:item id="header" href="Contents/header.xml" media-type="application/xml"/><opf:item id="section0" href="Contents/section0.xml" media-type="application/xml"/></opf:manifest><opf:spine><opf:itemref idref="section0"/></opf:spine></opf:package>"#;
const OPEN: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?><hs:sec xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph" xmlns:hc="http://www.hancom.co.kr/hwpml/2011/core">"#;
const CLOSE: &str = "</hs:sec>";
const LIST: &str = r#"<hp:subList id="" textDirection="HORIZONTAL" lineWrap="BREAK" vertAlign="TOP" linkListIDRef="0" linkListNextIDRef="0" textWidth="0" textHeight="0" hasTextRef="0" hasNumRef="0">"#;

fn open_with(section: &str, extra: &[(&str, &str)]) -> Opened {
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    let own = [
        ("Contents/header.xml", HEADER),
        ("Contents/section0.xml", section),
        ("Contents/content.hpf", CONTENT),
    ];
    let kept = own
        .iter()
        .filter(|(name, _)| !extra.iter().any(|(known, _)| known == name));
    for (name, body) in kept.chain(extra) {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    read(&zip.finish().unwrap().into_inner()).unwrap()
}

/// 문단 하나의 `run` 하나에 이것들이 든 문서
fn open(run: &str) -> Opened {
    open_with(&format!("{OPEN}{}{CLOSE}", paragraph_of(run)), &[])
}

fn paragraph_of(run: &str) -> String {
    format!(
        r#"<hp:p id="0" paraPrIDRef="0" styleIDRef="0" pageBreak="0" columnBreak="0" merged="0"><hp:run charPrIDRef="0">{run}</hp:run></hp:p>"#
    )
}

fn part(file: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut out = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut out).unwrap();
    out
}

fn save(opened: &Opened, document: &Document) -> (Vec<u8>, SaveReport) {
    let (source, inventory) = (Some(&opened.source), Some(&opened.inventory));
    write(document, &SettledLayout::default(), source, inventory).unwrap()
}

fn first(document: &mut Document) -> &mut Paragraph {
    Arc::make_mut(&mut Arc::make_mut(&mut document.sections[0]).paragraphs[0])
}

/// 변경 추적의 기록이 든 머리. 꼴은 `issue9026/press_release_orphan_hidden_end.hwpx`의 것이다.
const CHANGES: &str = r#"<hh:trackChanges itemCnt="2"><hh:trackChange type="Insert" date="2026-09-01T04:42:00Z" authorID="1" hide="0" id="1"/><hh:trackChange type="CharShape" date="2026-09-01T07:25:00Z" authorID="2" hide="0" id="2" charshapeID="0"/></hh:trackChanges><hh:trackChangeAuthors itemCnt="2"><hh:trackChangeAuthor name="NRC" mark="1" id="1"/><hh:trackChangeAuthor name="HM" mark="1" id="2"/></hh:trackChangeAuthors>"#;

fn controls(document: &Document) -> Vec<Arc<Control>> {
    let own = document.sections[0].paragraphs[0].controls();
    let own = own.filter(|(_, own)| !matches!(own.kind, ControlKind::SectionStart | ControlKind::Columns));
    own.map(|(_, own)| own.clone()).collect()
}

fn settings(document: &Document) -> Vec<Setting> {
    controls(document)
        .iter()
        .filter_map(|own| own.setting.clone())
        .collect()
}

/// 다른 형식으로 읽은 것처럼 모델만으로 새로 쓴 것. 첫 문단의 `run`들과 다시 읽은 것을 준다.
fn rewritten(opened: &Opened) -> (String, Opened) {
    let settled = SettledLayout::default();
    let (file, report) = write(&opened.document, &settled, None, Some(&opened.inventory)).unwrap();
    assert_eq!(report.lost, [""; 0]);
    let xml = part(&file, "Contents/section0.xml");
    let xml = xml.split_once("</hp:secPr>").unwrap().1;
    let xml = xml.split_once("<hp:linesegarray").map_or(xml, |(own, _)| own);
    (xml.to_owned(), read(&file).unwrap())
}

/// 새로 지은 번호를 `#`으로 바꾼 것
fn with_plain_ids(xml: &str) -> String {
    let names = [" id=\"", " beginIDRef=\"", " Id=\""];
    names.iter().fold(xml.to_owned(), |xml, name| {
        let mut pieces = xml.split(name);
        let head = pieces.next().unwrap().to_owned();
        pieces.fold(head, |out, piece| {
            format!("{out}{name}#\"{}", piece.split_once('"').unwrap().1)
        })
    })
}

/// 읽은 요소를 모델만으로 다시 적으면 한글이 적은 것과 글자까지 같다.
fn assert_same(run: &str) -> Vec<Setting> {
    let opened = open(run);
    let (xml, again) = rewritten(&opened);
    let (xml, expected) = (with_plain_ids(&xml), with_plain_ids(run));
    assert!(xml.contains(&expected), "\n  적은 것: {xml}\n  기대한 것: {expected}");
    assert_eq!(settings(&again.document), settings(&opened.document));
    settings(&opened.document)
}

const CLICK: &str = r#"<hp:ctrl><hp:fieldBegin id="2110609883" type="CLICK_HERE" name="myMsg01" editable="1" dirty="0" zorder="-1" fieldid="627272811"><hp:parameters cnt="3" name=""><hp:integerParam name="Prop">9</hp:integerParam><hp:stringParam name="Command" xml:space="preserve">Clickhere:set:48:Direction:wstring:6:여기에 입력 HelpState:wstring:0:  </hp:stringParam><hp:stringParam name="Direction">여기에 입력</hp:stringParam></hp:parameters></hp:fieldBegin></hp:ctrl><hp:t>여기에 입력</hp:t><hp:ctrl><hp:fieldEnd beginIDRef="2110609883" fieldid="627272811"/></hp:ctrl>"#;

/// `form-01.hwpx`, `2025 행정업무운영 편람(최종).hwpx`, `aift.hwpx`의 필드들
#[test]
fn 필드를_한글과_똑같이_적는다() {
    let own = assert_same(CLICK);
    let [Setting::Field(own)] = &own[..] else { panic!() };
    assert_eq!((own.kind, own.name.as_str()), (FieldKind::ClickHere, "myMsg01"));
    assert_eq!((own.form_editable, own.modified, own.number), (true, false, 0));
    assert_eq!(own.as_click_here().unwrap().guide, "여기에 입력");

    let link = r#"<hp:ctrl><hp:fieldBegin id="1583473308" type="HYPERLINK" name="" editable="0" dirty="1" zorder="-1" fieldid="627600491"><hp:parameters cnt="6" name=""><hp:integerParam name="Prop">0</hp:integerParam><hp:stringParam name="Command">http\://www.korean.go.kr);1;0;0;</hp:stringParam><hp:stringParam name="Path">http://www.korean.go.kr)</hp:stringParam><hp:stringParam name="Category">HWPHYPERLINK_TYPE_URL</hp:stringParam><hp:stringParam name="TargetType">HWPHYPERLINK_TARGET_BOOKMARK</hp:stringParam><hp:stringParam name="DocOpenType">HWPHYPERLINK_JUMP_CURRENTTAB</hp:stringParam></hp:parameters></hp:fieldBegin></hp:ctrl><hp:t>누리집</hp:t><hp:ctrl><hp:fieldEnd beginIDRef="1583473308" fieldid="627600491"/></hp:ctrl>"#;
    let [Setting::Field(own)] = &assert_same(link)[..] else {
        panic!()
    };
    assert_eq!(own.as_link().unwrap().target, "http://www.korean.go.kr)");

    assert_same(
        r#"<hp:ctrl><hp:fieldBegin id="2116835956" type="FORMULA" name="" editable="0" dirty="0" zorder="-1" fieldid="627469685"><hp:parameters cnt="5" name=""><hp:integerParam name="Prop">8</hp:integerParam><hp:stringParam name="Command">=SUM(H?:I?)??%g,;;1,000,000</hp:stringParam><hp:stringParam name="Formula">=SUM(H?:I?)</hp:stringParam><hp:stringParam name="ResultFormat">%g,</hp:stringParam><hp:stringParam name="LastResult">1,000,000</hp:stringParam></hp:parameters></hp:fieldBegin></hp:ctrl><hp:t>1,000,000</hp:t><hp:ctrl><hp:fieldEnd beginIDRef="2116835956" fieldid="627469685"/></hp:ctrl>"#,
    );
    assert_same(
        r#"<hp:ctrl><hp:fieldBegin id="2113393420" type="BOOKMARK" name="_top" editable="0" dirty="0" zorder="-1" fieldid="627207531"><hp:parameters cnt="1" name=""><hp:integerParam name="Prop">2</hp:integerParam></hp:parameters></hp:fieldBegin></hp:ctrl><hp:t>글</hp:t><hp:ctrl><hp:fieldEnd beginIDRef="2113393420" fieldid="627207531"/></hp:ctrl>"#,
    );
    assert_same(
        r#"<hp:ctrl><hp:fieldBegin id="1190733323" type="PROOFREADING_MARKS_ATTACH" name="" editable="0" dirty="1" zorder="1" fieldid="623192673"><hp:parameters cnt="2" name=""><hp:integerParam name="Prop">0</hp:integerParam><hp:stringParam name="Command">$RevisionAttach;</hp:stringParam></hp:parameters></hp:fieldBegin></hp:ctrl><hp:t>글</hp:t><hp:ctrl><hp:fieldEnd beginIDRef="1190733323" fieldid="623192673"/></hp:ctrl>"#,
    );
}

/// `aift.hwpx`의 메모. 글은 짧게 바꿨다.
#[test]
fn 메모의_글과_단_이를_한글과_똑같이_적는다() {
    let run = format!(
        r#"<hp:ctrl><hp:fieldBegin id="2135782115" type="MEMO" name="" editable="1" dirty="1" zorder="1" fieldid="623209829"><hp:parameters cnt="7" name=""><hp:integerParam name="Prop">0</hp:integerParam><hp:stringParam name="Command">MEMO/65535/1/1517431184/31247371/user/\;;</hp:stringParam><hp:stringParam name="ID">memo1</hp:stringParam><hp:integerParam name="Number">1</hp:integerParam><hp:stringParam name="Author">user</hp:stringParam><hp:stringParam name="MemoShapeIDRef">65535</hp:stringParam><hp:stringParam name="CreateDateTime">2026-04-14T21:36:44Z</hp:stringParam></hp:parameters>{LIST}{}</hp:subList></hp:fieldBegin></hp:ctrl><hp:t>글</hp:t><hp:ctrl><hp:fieldEnd beginIDRef="2135782115" fieldid="623209829"/></hp:ctrl>"#,
        paragraph_of("<hp:t>기업 소개</hp:t>")
    );
    assert_same(&run);
    let own = controls(&open(&run).document);
    assert_eq!(own[0].lists[0].role, ListRole::Memo);
    assert_eq!(own[0].lists[0].paragraphs[0].plain_text(), "기업 소개");
}

/// `HWP5-nopassword-123456.hwpx`, `k-water-rfp.hwpx`, `hancom-mac-dutmal.hwpx`의 것들
#[test]
fn 한_지점의_컨트롤들을_한글과_똑같이_적는다() {
    let empty = r#"<hp:charPr prIDRef="4294967295"/>"#.repeat(9);
    let own = assert_same(&format!(
        r#"<hp:ctrl><hp:bookmark name="글97의 사용 환경"/></hp:ctrl><hp:ctrl><hp:indexmark><hp:firstKey>입력기</hp:firstKey></hp:indexmark></hp:ctrl><hp:ctrl><hp:pageNumCtrl pageStartsOn="ODD"/></hp:ctrl><hp:t>글<hp:titleMark ignore="1"/></hp:t><hp:compose circleType="SHAPE_REVERSAL_RECTANGLE" charSz="-2" composeType="SPREAD" charPrCnt="10" composeText="3"><hp:charPr prIDRef="101"/>{empty}</hp:compose><hp:dutmal posType="TOP" szRatio="0" option="0" styleIDRef="0" align="CENTER"><hp:mainText>漢字</hp:mainText><hp:subText>한자</hp:subText></hp:dutmal><hp:t>나</hp:t>"#
    ));
    let [
        Setting::Bookmark(name),
        Setting::IndexMark { first, .. },
        Setting::PageParity(Pages::Odd),
        Setting::TitleMark { listed: true },
        Setting::Overlap(overlap),
        Setting::Ruby(ruby),
    ] = &own[..]
    else {
        panic!("{own:?}")
    };
    assert_eq!((name.as_str(), first.as_str()), ("글97의 사용 환경", "입력기"));
    assert_eq!(overlap.outline, OverlapOutline::FilledRectangle);
    assert_eq!((overlap.size, overlap.spread), (-2, true));
    assert_eq!(overlap.shapes, [Some(CharShapeId(101))]);
    assert_eq!((ruby.text.as_str(), ruby.above.as_str()), ("漢字", "한자"));
}

/// 구간을 두르는 것은 요소로도, `t`나 `run`의 속성으로도 적힌다.
#[test]
fn 구간을_두르는_표시를_옮기고_기록을_새로_적는다() {
    let header = HEADER.replace("</hh:refList>", &format!("{CHANGES}</hh:refList>"));
    let run = r##"<hp:t><hp:markpenBegin color="#FFFF00"/>형광<hp:markpenEnd/><hp:insertBegin Id="7" TcId="1"/>넣음<hp:insertEnd Id="7" TcId="1" paraend="1"/></hp:t></hp:run><hp:run charPrIDRef="0" charTcId="2"><hp:t>모양</hp:t></hp:run><hp:run charPrIDRef="0"><hp:t charStyleIDRef="30">스타일</hp:t>"##;
    let section = format!("{OPEN}{}{CLOSE}", paragraph_of(run));
    let opened = open_with(&section, &[("Contents/header.xml", &header)]);
    let own = settings(&opened.document);
    let [
        Setting::Highlight(_),
        Setting::Tracked(inserted),
        Setting::Tracked(shaped),
        Setting::CharStyle(StyleId(30)),
    ] = &own[..]
    else {
        panic!("{own:?}")
    };
    let expected = TrackedChange {
        kind: ChangeKind::Inserted,
        author: "NRC".into(),
        at: Some("2026-09-01T04:42:00Z".parse().unwrap()),
        hidden: false,
        covers_break: true,
    };
    assert_eq!(*inserted, expected);
    assert_eq!(
        (shaped.kind, shaped.author.as_str()),
        (ChangeKind::CharShape(CharShapeId(0)), "HM")
    );

    let (xml, again) = rewritten(&opened);
    assert_eq!(settings(&again.document), own);
    assert!(xml.contains(r#"<hp:t charStyleIDRef="30">스타일</hp:t>"#), "{xml}");
    assert!(xml.contains(r#" charTcId="2"><hp:t>모양</hp:t>"#), "{xml}");
    let settled = SettledLayout::default();
    let (file, _) = write(&opened.document, &settled, None, Some(&opened.inventory)).unwrap();
    let written = part(&file, "Contents/header.xml");
    assert!(written.contains(CHANGES), "{written}");
}

/// 누름틀의 값을 바꾸면 매개변수까지 함께 바뀌고, 모르는 속성은 남는다.
#[test]
fn 고친_필드는_매개변수도_새_값을_말한다() {
    let click = CLICK.replace(
        r#" fieldid="627272811"><hp:par"#,
        r#" fieldid="627272811" nnfield="1"><hp:par"#,
    );
    let opened = open(&click);
    let mut document = opened.document.clone();
    let Some(Setting::Field(own)) = &mut first(&mut document).control_mut(0).unwrap().setting else {
        panic!()
    };
    let guide = doocom_model::field::ClickHere {
        guide: "이름".into(),
        memo: "성명".into(),
    };
    own.command = guide.command();
    let (file, report) = save(&opened, &document);
    assert_eq!(report.lost, [""; 0]);
    let xml = part(&file, "Contents/section0.xml");
    assert!(
        xml.contains(r#"fieldid="627272811" nnfield="1"><hp:parameters cnt="4""#),
        "{xml}"
    );
    assert!(xml.contains(r#"<hp:stringParam name="Direction">이름</hp:stringParam><hp:stringParam name="HelpState">성명</hp:stringParam>"#), "{xml}");
    assert!(xml.contains(r#"<hp:fieldEnd beginIDRef="2110609883""#), "{xml}");
}

/// 한 문서 안에서 복사한 필드는 새 번호를 받고, 끝도 그 번호를 가리킨다.
#[test]
fn 새_필드의_끝은_새_번호를_가리킨다() {
    let opened = open(CLICK);
    let mut document = opened.document.clone();
    let [begin, end] = Control::new_pair(settings(&opened.document)[0].clone());
    let own = first(&mut document);
    own.insert_inline(own.len(), Inline::Control(Arc::new(begin)), None);
    own.insert_text(own.len(), "새 글", None);
    own.insert_inline(own.len(), Inline::Control(Arc::new(end)), None);
    let (file, report) = save(&opened, &document);
    assert_eq!(report.lost, [""; 0]);
    let xml = part(&file, "Contents/section0.xml");
    let numbers = |name: &str| -> Vec<String> {
        let after = xml.split(name).skip(1);
        after.map(|own| own.split('"').next().unwrap().to_owned()).collect()
    };
    let (begins, ends) = (numbers("<hp:fieldBegin id=\""), numbers("beginIDRef=\""));
    assert_eq!(begins, ends);
    assert_eq!((begins.len(), begins[0].as_str()), (2, "2110609883"));
    assert_ne!(begins[0], begins[1]);
}

/// `form-01.hwpx`의 양식 개체들
#[test]
fn 양식_개체를_한글과_똑같이_적는다() {
    let place = r#"<hp:sz width="7087" widthRelTo="ABSOLUTE" height="1984" heightRelTo="ABSOLUTE" protect="0"/><hp:pos treatAsChar="1" affectLSpacing="0" flowWithText="1" allowOverlap="1" holdAnchorAndSO="0" vertRelTo="PARA" horzRelTo="COLUMN" vertAlign="TOP" horzAlign="LEFT" vertOffset="0" horzOffset="0"/><hp:outMargin left="0" right="0" top="0" bottom="0"/>"#;
    let letters = r#"<hp:formCharPr charPrIDRef="0" followContext="0" autoSz="0" wordWrap="0"/>"#;
    let run = [
        r##"<hp:btn caption="명령 단추" value="UNCHECKED" radioGroupName="" triState="0" backStyle="TRANSPARENT" name="PushButton" foreColor="#000000" backColor="#F0F0F0" groupName="" tabStop="1" editable="1" tabOrder="1" enabled="1" borderTypeIDRef="4" drawFrame="1" printable="1" command="">{L}{P}</hp:btn>"##,
        r##"<hp:checkBtn caption="선택 상자" value="CHECKED" radioGroupName="" triState="0" backStyle="OPAQUE" name="CheckBox" foreColor="#000000" backColor="#FFFFFF" groupName="" tabStop="1" editable="1" tabOrder="2" enabled="1" borderTypeIDRef="0" drawFrame="1" printable="1" command="">{L}{P}</hp:checkBtn>"##,
        r##"<hp:comboBox listBoxRows="4" listBoxWidth="0" editEnable="1" selectedValue="" name="ComboBox" foreColor="#000000" backColor="#F0F0F0" groupName="" tabStop="1" editable="1" tabOrder="3" enabled="1" borderTypeIDRef="5" drawFrame="1" printable="1" command="">{L}<hp:listItem displayText="" value="계절 선택"/>{P}</hp:comboBox>"##,
        r##"<hp:edit multiLine="0" passwordChar="" maxLength="2147483647" scrollBars="NONE" tabKeyBehavior="NEXT_OBJECT" numOnly="0" readOnly="0" alignText="LEFT" name="Edit" foreColor="#000000" backColor="#F0F0F0" groupName="" tabStop="1" editable="1" tabOrder="5" enabled="1" borderTypeIDRef="5" drawFrame="1" printable="1" command="">{L}<hp:text></hp:text>{P}</hp:edit>"##,
    ];
    let run: String = run.concat().replace("{L}", letters).replace("{P}", place);
    assert_same(&run);
    let own = controls(&open(&run).document);
    let forms: Vec<_> = own
        .iter()
        .map(|own| match own.object.as_deref() {
            Some(Object::Form(own)) => own.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    let texts: Vec<&str> = forms.iter().map(|own| own.text.as_str()).collect();
    assert_eq!(texts, ["명령 단추", "선택 상자", "계절 선택", ""]);
    assert!(matches!(&forms[1].kind, FormKind::CheckBox(own) if own.state == ButtonState::On));
}

#[test]
fn 앞_문단에_이어진_문단의_표시를_읽고_적는다() {
    let own = paragraph_of("<hp:t>나</hp:t>").replace("merged=\"0\"", "merged=\"1\"");
    let section = format!("{OPEN}{}{own}{CLOSE}", paragraph_of("<hp:t>가</hp:t>"));
    let opened = open_with(&section, &[]);
    let marks = |own: &Opened| -> Vec<bool> {
        own.document.sections[0]
            .paragraphs
            .iter()
            .map(|own| own.merged)
            .collect()
    };
    assert_eq!(marks(&opened), [false, true]);
    let (_, again) = rewritten(&opened);
    assert_eq!(marks(&again), [false, true]);
    let mut document = opened.document.clone();
    first(&mut document).merged = true;
    let (file, _) = save(&opened, &document);
    assert_eq!(part(&file, "Contents/section0.xml").matches("merged=\"1\"").count(), 2);
}
