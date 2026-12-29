import DesignSystem

extension CommandTable {
    static let insert: [Command] = [
        Command("insert.picture", "그림…", "Picture", ["그림 넣기", "사진", "이미지", "그림 삽입", "사진 넣기"], icon: .symbol("photo"), .at(.insert, 0), .dialog(.insertPicture, engine: [.pictureInsert]), keys: [.hancom("⌃N I")]),
        Command("insert.textbox", "글상자", "Text Box", ["글 상자"], icon: .symbol("character.textbox"), .at(.insert, 0), .engine(shape("text_box", 60, 20)), keys: [.hancom("⌃N B")]),
        Command("insert.shape.rectangle", "사각형", "Rectangle", ["네모", "도형"], icon: .symbol("rectangle"), .at(.insert, 0, "도형"), .engine(shape("rectangle", 40, 25))),
        Command("insert.shape.ellipse", "타원", "Ellipse", ["원", "동그라미", "도형"], icon: .symbol("circle"), .at(.insert, 0, "도형"), .engine(shape("ellipse", 40, 25))),
        Command("insert.shape.line", "직선", "Line", ["선", "도형"], icon: .symbol("line.diagonal"), .at(.insert, 0, "도형"), .engine(shape("line", 40, 0))),
        Command("insert.shape.arc", "호", "Arc", ["곡선", "도형"], .at(.insert, 0, "도형"), .engine(shape("arc", 30, 30))),
        Command("insert.character", "문자표…", "Special Characters", ["특수 문자", "기호", "문자 넣기"], icon: .characters, .at(.insert, 1), .dialog(.characters, engine: [.textInsert]), keys: [.hancom("⌃F10")]),
        Command("insert.footnote", "각주", "Footnote", ["주석", "각주 달기"], icon: .footnote, .at(.insert, 2), .engine(EngineCall(.noteInsert, with: ["kind": "footnote"])), keys: [.hancom("⌃N N")]),
        Command("insert.endnote", "미주", "Endnote", ["주석", "미주 달기"], icon: .endnote, .at(.insert, 2), .engine(EngineCall(.noteInsert, with: ["kind": "endnote"])), keys: [.hancom("⌃N E")]),
        Command("insert.click-here", "누름틀…", "Click-Here Field", ["필드 입력", "양식 칸"], icon: .clickHere, .at(.insert, 3), .dialog(.clickHere, engine: [.fieldClickHere]), keys: [.hancom("⌃K E")], needs: [.writing]),
        Command("insert.bookmark", "책갈피…", "Bookmark", ["북마크"], icon: .symbol("bookmark"), .at(.insert, 3), .dialog(.bookmark, engine: [.fieldBookmark]), keys: [.hancom("⌃K B")], needs: [.writing]),
        Command("insert.hyperlink", "하이퍼링크…", "Hyperlink", ["링크", "주소 연결"], icon: .symbol("link"), .at(.insert, 3), .dialog(.hyperlink, engine: [.fieldHyperlink]), keys: [.hancom("⌃K H")], needs: [.writing]),
        Command("field.link.open", "하이퍼링크 열기", "Open Link", ["링크 열기", "하이퍼링크 가기", "주소 열기"], .at(.insert, 3, "필드 고치기"), .screen(.openLink), needs: [.field("hyperlink")]),
        Command("field.link.edit", "하이퍼링크 고치기…", "Edit Link", ["링크 고치기", "주소 바꾸기"], .at(.insert, 3, "필드 고치기"), .dialog(.editHyperlink, engine: [.fieldFormat, .fieldFill]), needs: [.field("hyperlink")]),
        Command("field.link.remove", "하이퍼링크 제거", "Remove Link", ["링크 풀기", "하이퍼링크 지우기", "하이퍼링크 풀기"], .at(.insert, 3, "필드 고치기"), .engine(EngineCall(.fieldRemove)), needs: [.field("hyperlink")]),
        Command("field.click-here.edit", "누름틀 고치기…", "Edit Click-Here Field", ["안내문 바꾸기", "필드 이름"], .at(.insert, 3, "필드 고치기"), .dialog(.editClickHere, engine: [.fieldFormat]), needs: [.field("click_here")]),
        Command("field.click-here.remove", "누름틀 지우기", "Remove Click-Here Field", ["필드 지우기"], .at(.insert, 3, "필드 고치기"), .engine(EngineCall(.fieldRemove)), needs: [.field("click_here")]),
        Command("field.bookmark.edit", "책갈피 이름 바꾸기…", "Rename Bookmark", ["북마크 고치기"], .at(.insert, 3, "필드 고치기"), .dialog(.editBookmark, engine: [.fieldFormat]), needs: [.field("bookmark")]),
        Command("field.bookmark.remove", "책갈피 지우기", "Remove Bookmark", ["북마크 지우기"], .at(.insert, 3, "필드 고치기"), .engine(EngineCall(.fieldRemove)), needs: [.field("bookmark")]),
        Command("object.properties", "개체 속성…", "Object Properties", ["그림 속성", "도형 속성", "배치", "본문과의 배치", "고치기"], icon: .symbol("slider.horizontal.3"), .at(.insert, 4, "개체"), .dialog(.object, engine: [.objectFormat, .objectResize]), keys: [.hancom("⌃N K")], needs: [.figure]),
        Command("object.caption", "캡션 넣기", "Insert Caption", ["그림 번호", "표 번호"], icon: .symbol("text.below.photo"), .at(.insert, 4, "개체"), .engine(EngineCall(.objectCaption, with: ["caption": ["side": "bottom"]])), keys: [.hancom("⌃N C")], needs: [.object]),
        Command("object.picture", "그림을 파일로 저장…", "Save Picture As", ["그림 꺼내기", "그림 추출", "원본 그림", "사진 저장", "그림 저장", "그림 파일", "그림 내보내기", "이미지 저장", "이미지 추출", "이미지 내보내기", "사진 내보내기"], icon: .symbol("photo.badge.arrow.down"), .at(.insert, 4, "개체"), .screen(.savePicture), needs: [.picture]),
        Command("object.front", "맨 앞으로", "Bring to Front", ["순서"], icon: .symbol("square.3.layers.3d.top.filled"), .at(.insert, 4, "개체"), .engine(order("front")), keys: [.hancom("⇧⇞", in: .object)], needs: [.object]),
        Command("object.forward", "앞으로", "Bring Forward", ["순서"], icon: .symbol("square.2.layers.3d.top.filled"), .at(.insert, 4, "개체"), .engine(order("forward")), needs: [.object]),
        Command("object.backward", "뒤로", "Send Backward", ["순서"], icon: .symbol("square.2.layers.3d.bottom.filled"), .at(.insert, 4, "개체"), .engine(order("backward")), needs: [.object]),
        Command("object.back", "맨 뒤로", "Send to Back", ["순서"], icon: .symbol("square.3.layers.3d.bottom.filled"), .at(.insert, 4, "개체"), .engine(order("back")), keys: [.hancom("⇧⇟", in: .object)], needs: [.object]),
        Command("object.over-text", "글 앞으로", "In Front of Text", ["본문과의 배치"], icon: .overText, .at(.insert, 4, "개체"), .engine(wrap("in_front_of_text")), keys: [.hancom("⇧↖", in: .object)], needs: [.object]),
        Command("object.behind-text", "글 뒤로", "Behind Text", ["본문과의 배치"], icon: .behindText, .at(.insert, 4, "개체"), .engine(wrap("behind_text")), keys: [.hancom("⇧↘", in: .object)], needs: [.object]),
        Command("object.delete", "개체 지우기", "Delete Object", ["그림 지우기", "도형 삭제"], icon: .symbol("trash"), .at(.insert, 4, "개체"), .engine(EngineCall(.objectDelete)), needs: [.figure]),
    ]

    /// 처음 크기(mm). 넣은 뒤 손잡이로 바꾼다.
    private static func shape(_ kind: String, _ width: Double, _ height: Double) -> EngineCall {
        EngineCall(.shapeInsert, with: ["kind": .string(kind), "width": .millimeters(width), "height": .millimeters(height)])
    }
    private static func order(_ to: String) -> EngineCall { EngineCall(.objectOrder, with: ["to": .string(to)]) }
    /// 글자처럼 취급하는 동안에는 앞뒤가 없다.
    private static func wrap(_ to: String) -> EngineCall { EngineCall(.objectFormat, with: ["set": ["as_character": false, "wrap": .string(to)]]) }
}
