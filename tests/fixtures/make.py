"""시험용 문서를 만든다: python3 tests/fixtures/make.py

모두 이 저장소에서 직접 쓴 글이다. 줄 정보를 넣지 않아 우리 엔진이 스스로 조판한다.
"""

import zipfile
from pathlib import Path

SPACES = " ".join(f'xmlns:{p}="http://www.hancom.co.kr/hwpml/2011/{n}"' for p, n in (("hp", "paragraph"), ("hs", "section"), ("hh", "head"), ("hc", "core")))
PAGE = '<hp:secPr id=""><hp:pagePr landscape="WIDELY" width="59528" height="84186" gutterType="LEFT_ONLY"><hp:margin header="4252" footer="4252" gutter="0" left="8504" right="8504" top="5668" bottom="4252"/></hp:pagePr></hp:secPr>'
SCRIPTS = ("hangul", "latin", "hanja", "japanese", "other", "symbol", "user")


def char_shape(number: int, size: int, extra: str = "") -> str:
    fonts = " ".join(f'{s}="0"' for s in SCRIPTS)
    return f'<hh:charPr id="{number}" height="{size}" textColor="#000000"><hh:fontRef {fonts}/>{extra}</hh:charPr>'


def para_shape(number: int, align: str, before: int = 0) -> str:
    margin = "".join(f'<hc:{n} value="{v}" unit="HWPUNIT"/>' for n, v in (("intent", 0), ("left", 0), ("right", 0), ("prev", before), ("next", 0)))
    return f'<hh:paraPr id="{number}" condense="0"><hh:align horizontal="{align}" vertical="BASELINE"/><hh:breakSetting breakLatinWord="KEEP_WORD" breakNonLatinWord="BREAK_WORD"/><hh:margin>{margin}</hh:margin><hh:lineSpacing type="PERCENT" value="160" unit="HWPUNIT"/></hh:paraPr>'


HEADER = f'<?xml version="1.0" encoding="UTF-8" standalone="yes" ?><hh:head {SPACES} version="1.5" secCnt="1"><hh:refList><hh:fontfaces itemCnt="1"><hh:fontface lang="HANGUL" fontCnt="1"><hh:font id="0" face="함초롬바탕" type="TTF" isEmbedded="0"/></hh:fontface></hh:fontfaces><hh:charProperties itemCnt="2">{char_shape(0, 1000)}{char_shape(1, 1800, "<hh:bold/>")}</hh:charProperties><hh:paraProperties itemCnt="2">{para_shape(0, "JUSTIFY")}{para_shape(1, "CENTER", 1000)}</hh:paraProperties></hh:refList></hh:head>'
CONTENT = '<opf:package xmlns:opf="http://www.idpf.org/2007/opf/"><opf:manifest><opf:item id="header" href="Contents/header.xml" media-type="application/xml"/><opf:item id="section0" href="Contents/section0.xml" media-type="application/xml"/></opf:manifest><opf:spine><opf:itemref idref="header"/><opf:itemref idref="section0"/></opf:spine></opf:package>'


def document(name: str, paragraphs: list[tuple[int, int, str]]) -> None:
    """문단마다 (문단 모양, 글자 모양, 글)"""
    body = "".join(
        f'<hp:p id="{i}" paraPrIDRef="{para}" styleIDRef="0" pageBreak="0" columnBreak="0" merged="0"><hp:run charPrIDRef="{char}">{PAGE if i == 0 else ""}<hp:t>{text}</hp:t></hp:run></hp:p>'
        for i, (para, char, text) in enumerate(paragraphs)
    )
    section = f'<?xml version="1.0" encoding="UTF-8" standalone="yes" ?><hs:sec {SPACES}>{body}</hs:sec>'
    with zipfile.ZipFile(Path(__file__).with_name(name), "w") as package:
        for part, text in (("mimetype", "application/hwp+zip"), ("Contents/header.xml", HEADER), ("Contents/section0.xml", section), ("Contents/content.hpf", CONTENT)):
            # 날짜를 고정해 다시 만들어도 같은 파일이 되게 한다.
            entry = zipfile.ZipInfo(part, (2026, 1, 1, 0, 0, 0))
            entry.compress_type = zipfile.ZIP_STORED if part == "mimetype" else zipfile.ZIP_DEFLATED
            package.writestr(entry, text)


LONG = "두컴오피스는 한글 문서를 열고 고치고 저장하는 편집기다. 이 문단은 여러 줄에 걸쳐 이어지도록 길게 썼다. 가운데에 글자를 넣으면 뒤의 글자가 밀리고, 줄이 넘치면 다음 줄로 내려간다. English words and 1234 numbers are mixed in to check spacing."

document("typing.hwpx", [(1, 1, "글자 입력 시험"), (0, 0, LONG), (0, 0, "라마바"), (0, 0, ""), (0, 0, "사이에 😀 이모지"), (0, 0, LONG)])

EQUATION = '<hp:equation id="1" zOrder="0" numberingType="EQUATION" textWrap="TOP_AND_BOTTOM" textFlow="BOTH_SIDES" lock="0" version="Equation Version 60" baseLine="71" textColor="#000000" baseUnit="1000" lineMode="CHAR" font="HYhwpEQ"><hp:sz width="3850" widthRelTo="ABSOLUTE" height="2440" heightRelTo="ABSOLUTE" protect="0"/><hp:pos treatAsChar="1" affectLSpacing="0" flowWithText="1" allowOverlap="0" holdAnchorAndSO="0" vertRelTo="PARA" horzRelTo="PARA" vertAlign="TOP" horzAlign="LEFT" vertOffset="0" horzOffset="0"/><hp:outMargin left="0" right="0" top="0" bottom="0"/><hp:script>a over b</hp:script></hp:equation>'

document("equation.hwpx", [(0, 0, f"수식 </hp:t>{EQUATION}<hp:t> 뒤의 글")])

# 가운데 글자(U+FFFC)는 모델이 컨트롤의 자리로 쓰는 글자라, 이 문단을 고쳐 저장하면 잃는 것이 있다.
document("unsayable.hwpx", [(0, 0, "가\ufffc나")])
