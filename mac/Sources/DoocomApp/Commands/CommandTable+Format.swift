import DesignSystem
import DoocomKit

extension CommandTable {
    static let format: [Command] = [
        Command("char.shape", "글자 모양…", "Character Format", ["글꼴", "폰트", "서체"], icon: .symbol("textformat"), .at(.format, 0), .dialog(.charShape, engine: .charShape), keys: [.hancom("⌥L")]),
        Command("para.shape", "문단 모양…", "Paragraph Format", ["들여쓰기", "여백", "정렬"], icon: .symbol("paragraphsign"), .at(.format, 0), .dialog(.paraShape, engine: .paraShape), keys: [.hancom("⌥T")]),
        Command("style.dialog", "스타일…", "Styles", ["모양 이름", "서식 스타일"], icon: .symbol("textformat.alt"), .at(.format, 0), .dialog(.styles, engine: .styleApply), keys: [.hancom("F6")]),
        Command("para.numbering", "글머리표 및 문단 번호…", "Bullets and Numbering", ["번호 매기기", "문단 번호 모양", "개요 번호 모양"], icon: .symbol("list.bullet.rectangle"), .at(.format, 0), .dialog(.numbering, engine: .paraNumbering), keys: [.hancom("⌃K N")]),
        Command("para.tabs", "탭 설정…", "Tabs", ["탭 종류", "채울 모양"], icon: .symbol("arrow.right.to.line"), .at(.format, 0), .dialog(.tabs, engine: .paraTabs)),
        Command("para.border", "문단 테두리·배경…", "Paragraph Borders and Shading", ["테두리", "배경색"], icon: .symbol("square.dashed"), .at(.format, 0), .dialog(.paraBorder, engine: .paraBorder)),

        toggle("char.bold", "진하게", "Bold", ["볼드", "굵게", "두껍게"], "bold", "bold", [.mac("⌘B"), .hancom("⌥⇧B")]),
        toggle("char.italic", "기울임", "Italic", ["이탤릭", "기울이기"], "italic", "italic", [.mac("⌘I"), .hancom("⌥⇧I")]),
        toggle("char.underline", "밑줄", "Underline", ["언더라인"], "underline", "underline", [.mac("⌘U"), .hancom("⌥⇧U")]),
        toggle("char.strike", "취소선", "Strikethrough", ["가운데 줄"], "strike", "strikethrough", [.mac("⇧⌘X")]),
        toggle("char.outline", "외곽선", "Outline", ["테두리 글자"], "outline", "a.square", []),
        toggle("char.shadow", "그림자", "Shadow", [], "shadow", "shadow", []),
        choice("char.superscript", "위 첨자", "Superscript", ["지수"], .symbol("textformat.superscript"), "script", "super", else: "none", [.mac("⌃⌘="), .hancom("⌥⇧P")]),
        choice("char.subscript", "아래 첨자", "Subscript", [], .symbol("textformat.subscript"), "script", "sub", else: "none", [.mac("⌃⌘-"), .hancom("⌥⇧S")]),
        Command("char.plain", "보통 모양", "Plain Text", ["모양 지우기", "서식 지우기"], icon: .symbol("eraser"), .at(.format, 1, "글자"), .engine(EngineCall(.charShape) { _ in
            ["bold": false, "italic": false, "underline": false, "strike": false, "outline": false, "shadow": false, "script": "none"]
        }), keys: [.hancom("⌥⇧C")]),
        adjust("char.larger", "글자 크게", "Increase Font Size", ["글꼴 크기"], .symbol("textformat.size.larger"), "size_pt", 1, [.mac("⌘]"), .hancom("⌥⇧E")]),
        adjust("char.smaller", "글자 작게", "Decrease Font Size", ["글꼴 크기"], .symbol("textformat.size.smaller"), "size_pt", -1, [.mac("⌘["), .hancom("⌥⇧R")]),
        adjust("char.spacing.wider", "자간 넓게", "Increase Letter Spacing", ["글자 사이"], .spacingWider, "spacing", 1, [.hancom("⌥⇧W")]),
        adjust("char.spacing.narrower", "자간 좁게", "Decrease Letter Spacing", ["글자 사이"], .spacingNarrower, "spacing", -1, [.hancom("⌥⇧N")]),
        adjust("char.ratio.wider", "장평 넓게", "Increase Character Width", ["글자 폭"], .ratioWider, "ratio", 1, [.hancom("⌥⇧K")]),
        adjust("char.ratio.narrower", "장평 좁게", "Decrease Character Width", ["글자 폭"], .ratioNarrower, "ratio", -1, [.hancom("⌥⇧J")]),

        align("justify", "양쪽 정렬", "Justify", [], "text.justify", "⌃⇧M"),
        align("left", "왼쪽 정렬", "Align Left", ["좌측 정렬"], "text.alignleft", "⌃⇧L"),
        align("center", "가운데 정렬", "Align Center", ["중앙 정렬"], "text.aligncenter", "⌃⇧C"),
        align("right", "오른쪽 정렬", "Align Right", ["우측 정렬"], "text.alignright", "⌃⇧R"),
        align("distribute", "배분 정렬", "Distribute", ["균등 분할"], "arrow.left.and.right.text.vertical", "⌃⇧T"),
        Command("para.spacing.wider", "줄 간격 넓게", "Increase Line Spacing", ["행간"], icon: .symbol("arrow.up.and.down.text.horizontal"), .at(.format, 2, "문단"), .engine(EngineCall(.paraAdjust, with: ["line_spacing": 10])), keys: [.hancom("⌥⇧Z")]),
        Command("para.spacing.narrower", "줄 간격 좁게", "Decrease Line Spacing", ["행간"], .at(.format, 2, "문단"), .engine(EngineCall(.paraAdjust, with: ["line_spacing": -10])), keys: [.hancom("⌥⇧A")]),
        Command("para.indent", "왼쪽 여백 늘리기", "Increase Indent", ["들여쓰기"], icon: .symbol("increase.indent"), .at(.format, 2, "문단"), .engine(EngineCall(.paraAdjust) { state in ["left_pt": .number(state.em)] }), keys: [.hancom("⌃⇧G")]),
        Command("para.outdent", "왼쪽 여백 줄이기", "Decrease Indent", ["내어쓰기"], icon: .symbol("decrease.indent"), .at(.format, 2, "문단"), .engine(EngineCall(.paraAdjust) { state in ["left_pt": .number(-state.em)] }), keys: [.hancom("⌃⇧E")]),

        list("bullet", "글머리표", "Bulleted List", ["불릿", "점 목록"], .symbol("list.bullet")),
        list("number", "문단 번호", "Numbered List", ["번호 목록"], .symbol("list.number")),
        list("outline", "개요", "Outline Numbering", ["개요 번호"], .outline),
        Command("para.level.up", "한 수준 위로", "Promote", ["수준 증가"], icon: .symbol("arrow.left.to.line"), .at(.format, 3, "목록"), .engine(EngineCall(.paraAdjust, with: ["level": -1]))),
        Command("para.level.down", "한 수준 아래로", "Demote", ["수준 감소"], icon: .symbol("arrow.right.to.line"), .at(.format, 3, "목록"), .engine(EngineCall(.paraAdjust, with: ["level": 1]))),
    ]

    private static func toggle(_ id: CommandID, _ title: String, _ english: String, _ terms: [String], _ key: String, _ symbol: String, _ keys: [DefaultShortcut]) -> Command {
        Command(id, title, english, terms, icon: .symbol(symbol), .at(.format, 1, "글자"), .engine(EngineCall(.charShape) { state in
            [key: .bool(state.char?.check(key) != .on)]
        }), keys: keys, check: { $0.char?.check(key) ?? .off })
    }

    private static func choice(
        _ id: CommandID, _ title: String, _ english: String, _ terms: [String], _ icon: Icon, _ key: String, _ value: String, else other: String, _ keys: [DefaultShortcut]
    ) -> Command {
        Command(id, title, english, terms, icon: icon, .at(.format, 1, "글자"), .engine(EngineCall(.charShape) { state in
            [key: .string(state.char?.check(key, is: value) == .on ? other : value)]
        }), keys: keys, check: { $0.char?.check(key, is: value) ?? .off })
    }

    /// 섞인 값도 저마다 같은 만큼 달라지도록 차이만 보낸다.
    private static func adjust(_ id: CommandID, _ title: String, _ english: String, _ terms: [String], _ icon: Icon, _ key: String, _ by: Double, _ keys: [DefaultShortcut]) -> Command {
        Command(id, title, english, terms, icon: icon, .at(.format, 1, "글자"), .engine(EngineCall(.charAdjust, with: [key: .number(by)])), keys: keys)
    }

    private static func align(_ value: String, _ title: String, _ english: String, _ terms: [String], _ symbol: String, _ key: String) -> Command {
        Command(CommandID("para.align.\(value)"), title, english, terms, icon: .symbol(symbol), .at(.format, 2, "문단"), .engine(EngineCall(.paraShape, with: ["align": .string(value)])),
                keys: [.hancom(key)], check: { $0.para?.string("align") == value ? .on : .off })
    }

    private static func list(_ kind: String, _ title: String, _ english: String, _ terms: [String], _ icon: Icon) -> Command {
        Command(CommandID("para.list.\(kind)"), title, english, terms, icon: icon, .at(.format, 3, "목록"), .engine(EngineCall(.paraNumbering) { state in
            ["kind": .string(state.para?.string("list") == kind ? "none" : kind)]
        }), check: { $0.para?.string("list") == kind ? .on : .off })
    }
}
