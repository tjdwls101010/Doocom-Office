import DesignSystem

extension CommandTable {
    static let insert: [Command] = [
        Command("insert.picture", "그림…", "Picture", ["그림 넣기", "사진", "이미지"], icon: .symbol("photo"), .at(.insert, 0), .dialog(.insertPicture, engine: .pictureInsert), keys: [.hancom("⌃N I")]),
        Command("insert.textbox", "글상자", "Text Box", ["글 상자"], icon: .symbol("character.textbox"), .at(.insert, 0), .engine(shape("textbox")), keys: [.hancom("⌃N B")]),
        Command("insert.shape.rectangle", "사각형", "Rectangle", ["네모", "도형"], icon: .symbol("rectangle"), .at(.insert, 0, "도형"), .engine(shape("rectangle"))),
        Command("insert.shape.ellipse", "타원", "Ellipse", ["원", "동그라미", "도형"], icon: .symbol("circle"), .at(.insert, 0, "도형"), .engine(shape("ellipse"))),
        Command("insert.shape.line", "직선", "Line", ["선", "도형"], icon: .symbol("line.diagonal"), .at(.insert, 0, "도형"), .engine(shape("line"))),
        Command("insert.character", "문자표…", "Special Characters", ["특수 문자", "기호", "문자 넣기"], icon: .symbol("command.square"), .at(.insert, 1), .dialog(.characters, engine: .textInsert), keys: [.hancom("⌃F10")]),
        Command("insert.footnote", "각주", "Footnote", ["주석", "각주 달기"], icon: .footnote, .at(.insert, 2), .engine(EngineCall(.noteInsert, on: .caret, with: ["kind": "footnote"])), keys: [.hancom("⌃N N")]),
        Command("insert.endnote", "미주", "Endnote", ["주석", "미주 달기"], icon: .endnote, .at(.insert, 2), .engine(EngineCall(.noteInsert, on: .caret, with: ["kind": "endnote"])), keys: [.hancom("⌃N E")]),
        Command("insert.click-here", "누름틀…", "Click-Here Field", ["필드 입력", "양식 칸"], icon: .clickHere, .at(.insert, 3), .dialog(.clickHere, engine: .fieldClickHere), keys: [.hancom("⌃K E")]),
        Command("insert.bookmark", "책갈피…", "Bookmark", ["북마크"], icon: .symbol("bookmark"), .at(.insert, 3), .dialog(.bookmark, engine: .fieldBookmark), keys: [.hancom("⌃K B")]),
        Command("insert.hyperlink", "하이퍼링크…", "Hyperlink", ["링크", "주소 연결"], icon: .symbol("link"), .at(.insert, 3), .dialog(.hyperlink, engine: .fieldHyperlink), keys: [.hancom("⌃K H")]),
        Command("object.properties", "그림·도형 속성…", "Object Properties", ["개체 속성", "그림 속성", "배치", "본문과의 배치"], icon: .symbol("slider.horizontal.3"), .at(.insert, 4, "그림·도형"), .dialog(.object, engine: .objectProperties), needs: [.object]),
        Command("object.front", "맨 앞으로", "Bring to Front", ["순서"], icon: .symbol("square.3.layers.3d.top.filled"), .at(.insert, 4, "그림·도형"), .engine(order("front")), needs: [.object]),
        Command("object.forward", "앞으로", "Bring Forward", ["순서"], icon: .symbol("square.2.layers.3d.top.filled"), .at(.insert, 4, "그림·도형"), .engine(order("forward")), needs: [.object]),
        Command("object.backward", "뒤로", "Send Backward", ["순서"], icon: .symbol("square.2.layers.3d.bottom.filled"), .at(.insert, 4, "그림·도형"), .engine(order("backward")), needs: [.object]),
        Command("object.back", "맨 뒤로", "Send to Back", ["순서"], icon: .symbol("square.3.layers.3d.bottom.filled"), .at(.insert, 4, "그림·도형"), .engine(order("back")), needs: [.object]),
        Command("object.delete", "그림·도형 지우기", "Delete Object", ["개체 삭제"], icon: .symbol("trash"), .at(.insert, 4, "그림·도형"), .engine(EngineCall(.objectDelete, on: .object)), needs: [.object]),
    ]

    private static func shape(_ kind: String) -> EngineCall { EngineCall(.shapeInsert, on: .caret, with: ["kind": .string(kind)]) }
    private static func order(_ to: String) -> EngineCall { EngineCall(.objectOrder, on: .object, with: ["to": .string(to)]) }
}
