//! 원본이 없는 문서를 얹을 빈 문서. 값은 한글이 저장한 개발용 문서 833개에서 가장 흔한 것이다(구역 설정은 395개, 단 설정은 744개가 이 값이다).

use crate::{WriteError, header, package};
use doocom_model::{
    document::{PageSetup, Section},
    style::Styles,
};
use std::{fmt::Write, sync::Arc};

const DECLARATION: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?>"#;
const VERSION: &str = r#"<hv:HCFVersion xmlns:hv="http://www.hancom.co.kr/hwpml/2011/version" tagetApplication="WORDPROCESSOR" major="5" minor="1" micro="1" buildNumber="0" os="1" xmlVersion="1.5"/>"#;
const SETTINGS: &str = r#"<ha:HWPApplicationSetting xmlns:ha="http://www.hancom.co.kr/hwpml/2011/app" xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0"><ha:CaretPosition listIDRef="0" paraIDRef="0" pos="0"/></ha:HWPApplicationSetting>"#;
const CONTAINER: &str = r#"<ocf:container xmlns:ocf="urn:oasis:names:tc:opendocument:xmlns:container" xmlns:hpf="http://www.hancom.co.kr/schema/2011/hpf"><ocf:rootfiles><ocf:rootfile full-path="Contents/content.hpf" media-type="application/hwpml-package+xml"/></ocf:rootfiles></ocf:container>"#;
const MANIFEST: &str = r#"<odf:manifest xmlns:odf="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"/>"#;
const NAMESPACES: &str = r#"xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph" xmlns:hp10="http://www.hancom.co.kr/hwpml/2016/paragraph" xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hc="http://www.hancom.co.kr/hwpml/2011/core" xmlns:hh="http://www.hancom.co.kr/hwpml/2011/head""#;
const BEFORE_PAGE: &str = r#"<hp:grid lineGrid="0" charGrid="0" wonggojiFormat="0"/><hp:startNum pageStartsOn="BOTH" page="0" pic="0" tbl="0" equation="0"/><hp:visibility hideFirstHeader="0" hideFirstFooter="0" hideFirstMasterPage="0" border="SHOW_ALL" fill="SHOW_ALL" hideFirstPageNum="0" hideFirstEmptyLine="0" showLineNumber="0"/><hp:lineNumberShape restartType="0" countBy="0" distance="0" startNumber="0"/>"#;
const NOTES: &str = r##"<hp:footNotePr><hp:autoNumFormat type="DIGIT" userChar="" prefixChar="" suffixChar=")" supscript="0"/><hp:noteLine length="-1" type="SOLID" width="0.12 mm" color="#000000"/><hp:noteSpacing betweenNotes="283" belowLine="567" aboveLine="850"/><hp:numbering type="CONTINUOUS" newNum="1"/><hp:placement place="EACH_COLUMN" beneathText="0"/></hp:footNotePr><hp:endNotePr><hp:autoNumFormat type="DIGIT" userChar="" prefixChar="" suffixChar=")" supscript="0"/><hp:noteLine length="14692344" type="SOLID" width="0.12 mm" color="#000000"/><hp:noteSpacing betweenNotes="0" belowLine="567" aboveLine="850"/><hp:numbering type="CONTINUOUS" newNum="1"/><hp:placement place="END_OF_DOCUMENT" beneathText="0"/></hp:endNotePr>"##;
const COLUMNS: &str =
    r#"<hp:ctrl><hp:colPr id="" type="NEWSPAPER" layout="LEFT" colCount="1" sameSz="1" sameGap="0"/></hp:ctrl>"#;

/// 구역마다 빈 문단 하나가 있는 꾸러미
pub fn package(styles: &Styles, sections: &[Arc<Section>]) -> Result<Vec<u8>, WriteError> {
    let mut parts: Vec<(String, String)> = vec![
        // 형식을 알아보는 파트라 맨 앞에 압축하지 않고 둔다.
        ("mimetype".into(), "application/hwp+zip".into()),
        ("version.xml".into(), format!("{DECLARATION}{VERSION}")),
        ("Contents/header.xml".into(), header::write(styles, sections.len())),
    ];
    let border = styles.no_border().map_or(0, |id| id.0);
    let bodies = sections.iter().enumerate();
    parts.extend(bodies.map(|(index, own)| (format!("Contents/section{index}.xml"), section(own, border))));
    parts.extend([
        ("settings.xml".into(), format!("{DECLARATION}{SETTINGS}")),
        ("Contents/content.hpf".into(), content(sections.len())),
        ("Preview/PrvText.txt".into(), String::new()),
        ("META-INF/container.xml".into(), format!("{DECLARATION}{CONTAINER}")),
        ("META-INF/manifest.xml".into(), format!("{DECLARATION}{MANIFEST}")),
    ]);
    package::create(&parts)
}

fn content(sections: usize) -> String {
    let (mut items, mut order) = (String::new(), String::new());
    let names = (0..sections).map(|index| format!("section{index}"));
    for name in std::iter::once("header".to_owned()).chain(names) {
        let _ = write!(
            items,
            r#"<opf:item id="{name}" href="Contents/{name}.xml" media-type="application/xml"/>"#
        );
        let _ = write!(order, r#"<opf:itemref idref="{name}" linear="yes"/>"#);
    }
    format!(
        r#"{DECLARATION}<opf:package xmlns:opf="http://www.idpf.org/2007/opf/" version="" unique-identifier="" id=""><opf:metadata><opf:title/><opf:language>ko</opf:language></opf:metadata><opf:manifest>{items}<opf:item id="settings" href="settings.xml" media-type="application/xml"/></opf:manifest><opf:spine>{order}</opf:spine></opf:package>"#
    )
}

fn section(own: &Section, border: u32) -> String {
    let outline = own.outline.map_or(0, |id| id.0);
    let borders: String = ["BOTH", "EVEN", "ODD"]
        .map(|kind| format!(r#"<hp:pageBorderFill type="{kind}" borderFillIDRef="{border}" textBorder="PAPER" headerInside="0" footerInside="0" fillArea="PAPER"><hp:offset left="1417" right="1417" top="1417" bottom="1417"/></hp:pageBorderFill>"#))
        .concat();
    let PageSetup {
        width,
        height,
        left,
        right,
        top,
        bottom,
        header,
        footer,
        gutter,
    } = own.page;
    let page = format!(
        r#"<hp:pagePr landscape="WIDELY" width="{}" height="{}" gutterType="LEFT_ONLY"><hp:margin header="{}" footer="{}" gutter="{}" left="{}" right="{}" top="{}" bottom="{}"/></hp:pagePr>"#,
        width.0, height.0, header.0, footer.0, gutter.0, left.0, right.0, top.0, bottom.0
    );
    format!(
        r#"{DECLARATION}<hs:sec {NAMESPACES}><hp:p id="0" paraPrIDRef="0" styleIDRef="0" pageBreak="0" columnBreak="0" merged="0"><hp:run charPrIDRef="0"><hp:secPr id="" textDirection="HORIZONTAL" spaceColumns="1134" tabStop="8000" tabStopVal="4000" tabStopUnit="HWPUNIT" outlineShapeIDRef="{outline}" memoShapeIDRef="0" textVerticalWidthHead="0" masterPageCnt="0">{BEFORE_PAGE}{page}{NOTES}{borders}</hp:secPr>{COLUMNS}</hp:run></hp:p></hs:sec>"#
    )
}
