# /// script
# dependencies = ["fonttools"]
# ///
"""시험용 글꼴 test.ttf를 만든다: uv run tests/fonts/make_test_font.py

기대값을 손으로 계산할 수 있게 폭을 정해 둔 글꼴이다. 1em = 1000이고 한글·한자·전각은 1000, 로마자와 숫자는 500, 빈칸과 문장 부호는 300이다. 글자 모양은 모두 네모다.
"""

from pathlib import Path

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen


def box(width: int):
    pen = TTGlyphPen(None)
    if width:
        pen.moveTo((50, 0))
        for point in ((50, 700), (width - 50, 700), (width - 50, 0)):
            pen.lineTo(point)
        pen.closePath()
    return pen.glyph()


wide = [*range(0xAC00, 0xD7A4), *range(0x3131, 0x3164), *range(0x4E00, 0x4F00), 0x3000, 0xFF01, 0x300C, 0x300D]
half = [*range(ord("0"), ord("9") + 1), *range(ord("A"), ord("Z") + 1), *range(ord("a"), ord("z") + 1)]
narrow = [ord(c) for c in " .,!?:;()[]'\"-"]
cmap = dict.fromkeys(wide, "wide") | dict.fromkeys(half, "half") | dict.fromkeys(narrow, "narrow") | {0x20: "space"}

builder = FontBuilder(1000, isTTF=True)
builder.setupGlyphOrder([".notdef", "space", "wide", "half", "narrow"])
builder.setupCharacterMap(cmap)
builder.setupGlyf({".notdef": box(1000), "space": box(0), "wide": box(1000), "half": box(500), "narrow": box(300)})
builder.setupHorizontalMetrics({".notdef": (1000, 50), "space": (300, 0), "wide": (1000, 50), "half": (500, 50), "narrow": (300, 50)})
builder.setupHorizontalHeader(ascent=850, descent=-150)
builder.setupOS2(sTypoAscender=850, sTypoDescender=-150, usWinAscent=850, usWinDescent=150)
builder.setupNameTable({"familyName": "Doocom Test", "styleName": "Regular"})
builder.setupPost()
builder.save(Path(__file__).with_name("test.ttf"))
