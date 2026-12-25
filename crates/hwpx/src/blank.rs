//! 원본이 없는 문서를 얹을 빈 문서. 모델에 없는 값은 한글이 저장한 개발용 문서 833개에서 가장 흔한 것이다.

use crate::{
    WriteError,
    header::{self, ResourceNames},
    package,
    setup::{self, Definition},
    shell::Shell,
    xml::Writer,
};
use doocom_model::{
    document::Section,
    document_setup::DocumentSetup,
    style::{BorderFillId, Styles},
};
use std::{fmt::Write, sync::Arc};

const DECLARATION: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?>"#;
const VERSION: &str = r#"<hv:HCFVersion xmlns:hv="http://www.hancom.co.kr/hwpml/2011/version" tagetApplication="WORDPROCESSOR" major="5" minor="1" micro="1" buildNumber="0" os="1" xmlVersion="1.5"/>"#;
const SETTINGS: &str = r#"<ha:HWPApplicationSetting xmlns:ha="http://www.hancom.co.kr/hwpml/2011/app" xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0"><ha:CaretPosition listIDRef="0" paraIDRef="0" pos="0"/></ha:HWPApplicationSetting>"#;
const CONTAINER: &str = r#"<ocf:container xmlns:ocf="urn:oasis:names:tc:opendocument:xmlns:container" xmlns:hpf="http://www.hancom.co.kr/schema/2011/hpf"><ocf:rootfiles><ocf:rootfile full-path="Contents/content.hpf" media-type="application/hwpml-package+xml"/></ocf:rootfiles></ocf:container>"#;
const MANIFEST: &str = r#"<odf:manifest xmlns:odf="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"/>"#;
const NAMESPACES: &str = r#"xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph" xmlns:hp10="http://www.hancom.co.kr/hwpml/2016/paragraph" xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hc="http://www.hancom.co.kr/hwpml/2011/core" xmlns:hh="http://www.hancom.co.kr/hwpml/2011/head""#;
const COLUMNS: &str =
    r#"<hp:ctrl><hp:colPr id="" type="NEWSPAPER" layout="LEFT" colCount="1" sameSz="1" sameGap="0"/></hp:ctrl>"#;

/// 구역마다 빈 문단 하나가 있는 꾸러미
pub fn package(styles: &Styles, setup: &DocumentSetup, sections: &[Arc<Section>]) -> Result<Vec<u8>, WriteError> {
    let mut parts: Vec<(String, String)> = vec![
        // 형식을 알아보는 파트라 맨 앞에 압축하지 않고 둔다.
        ("mimetype".into(), "application/hwp+zip".into()),
        ("version.xml".into(), format!("{DECLARATION}{VERSION}")),
        (
            "Contents/header.xml".into(),
            header::write(styles, setup, sections.len()),
        ),
    ];
    let border = styles.no_border().unwrap_or(BorderFillId(0));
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

fn section(own: &Section, border: BorderFillId) -> String {
    let values = Definition {
        page: own.page,
        outline: own.outline,
        setup: own.setup,
    };
    let mut shell = Shell {
        writer: Writer { out: String::new() },
        names: &ResourceNames::Numbered,
        lists: &[],
        id: 0,
        page: own.page,
        no_border: border,
        uses_no_border: false,
        lost: vec![],
    };
    setup::write(&mut shell, &values, &[]);
    let definition = shell.writer.out;
    format!(
        r#"{DECLARATION}<hs:sec {NAMESPACES}><hp:p id="0" paraPrIDRef="0" styleIDRef="0" pageBreak="0" columnBreak="0" merged="0"><hp:run charPrIDRef="0">{definition}{COLUMNS}</hp:run></hp:p></hs:sec>"#
    )
}
