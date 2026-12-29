import DesignSystem
import DoocomKit

extension CommandTable {
    static let format: [Command] = shapes + character + colors + paragraph + lists + quickStyles

    private static let shapes: [Command] = [
        Command("char.shape", "글자 모양…", "Character Format", ["글꼴", "폰트", "서체", "글자 크기", "폰트 크기", "형광펜", "음영", "하이라이트"], icon: .symbol("textformat"), .at(.format, 0), .dialog(.charShape, engine: [.charFormat]), keys: [.hancom("⌥L")]),
        Command("para.shape", "문단 모양…", "Paragraph Format", ["들여쓰기", "여백", "정렬"], icon: .symbol("paragraphsign"), .at(.format, 0), .dialog(.paraShape, engine: [.paraFormat]), keys: [.hancom("⌥T")]),
        Command("style.dialog", "스타일…", "Styles", ["모양 이름", "서식 스타일"], icon: .styles, .at(.format, 0), .dialog(.styles, engine: [.styleApply, .styleCreate, .styleEdit, .styleDelete]), keys: [.hancom("F6")]),
        Command("para.numbering", "글머리표 및 문단 번호…", "Bullets and Numbering", ["번호 매기기", "문단 번호 모양", "개요 번호 모양"], icon: .symbol("list.bullet.rectangle"), .at(.format, 0), .dialog(.numbering, engine: [.listBullet, .listNumber, .listOutline, .listRemove]), keys: [.hancom("⌃K N"), .hancom("⌃K O")]),
        Command("para.tabs", "탭 설정…", "Tabs", ["탭 종류", "채울 모양"], icon: .symbol("arrow.right.to.line"), .at(.format, 0), .dialog(.tabs, engine: [.paraFormat])),
        Command("para.border", "문단 테두리·배경…", "Paragraph Borders and Shading", ["테두리", "배경색"], icon: .symbol("square.dashed"), .at(.format, 0), .dialog(.paraBorder, engine: [.paraFormat])),
    ]

    // MARK: 글자

    private static let character: [Command] = [
        toggle("char.bold", "진하게", "Bold", ["볼드", "굵게", "두껍게"], "bold", on: true, off: false, .symbol("bold"), [.mac("⌘B"), .hancom("⌥⇧B")]),
        toggle("char.italic", "기울임", "Italic", ["이탤릭", "기울이기"], "italic", on: true, off: false, .symbol("italic"), [.mac("⌘I"), .hancom("⌥⇧I"), .hancom("⌃I")]),
        toggle("char.underline", "밑줄", "Underline", ["언더라인"], "underline", on: ["kind": "solid", "place": "below"], .symbol("underline"), [.mac("⌘U"), .hancom("⌥⇧U"), .hancom("⌃U")]),
        toggle("char.strike", "취소선", "Strikethrough", ["가운데 줄"], "strike", on: ["kind": "solid"], .symbol("strikethrough"), [.mac("⇧⌘X")]),
        toggle("char.outline", "외곽선", "Outline", ["테두리 글자"], "outline", on: "solid", .outlined, []),
        toggle("char.shadow", "그림자", "Shadow", [], "shadow", on: ["x": 10, "y": 10], .shadowed, []),
        script("char.superscript", "위 첨자", "Superscript", ["지수"], "superscript", [.mac("⌃⌘="), .hancom("⌥⇧P")]),
        script("char.subscript", "아래 첨자", "Subscript", [], "subscript", [.mac("⌃⌘-"), .hancom("⌥⇧S")]),
        Command("char.plain", "보통 모양", "Plain Text", ["모양 지우기", "서식 지우기"], icon: .symbol("eraser"), .at(.format, 1, "글자"), .engine(EngineCall(.charFormat, with: ["set": [
            "bold": false, "italic": false, "underline": "none", "strike": "none", "outline": "none", "shadow": "none", "relief": "none", "script": "none", "emphasis": 0,
        ]])), keys: [.hancom("⌥⇧C")]),
        adjust("char.larger", "글자 크게", "Increase Font Size", ["글꼴 크기"], .symbol("textformat.size.larger"), ["size": "1pt"], [.mac("⌘]"), .hancom("⌥⇧E"), .hancom("⌃]")]),
        adjust("char.smaller", "글자 작게", "Decrease Font Size", ["글꼴 크기"], .symbol("textformat.size.smaller"), ["size": "-1pt"], [.mac("⌘["), .hancom("⌥⇧R"), .hancom("⌃[")]),
        adjust("char.spacing.wider", "자간 넓게", "Increase Letter Spacing", ["글자 사이"], .spacingWider, ["spacing": 1], [.hancom("⌥⇧W")]),
        adjust("char.spacing.narrower", "자간 좁게", "Decrease Letter Spacing", ["글자 사이"], .spacingNarrower, ["spacing": -1], [.hancom("⌥⇧N")]),
        adjust("char.ratio.wider", "장평 넓게", "Increase Character Width", ["글자 폭"], .ratioWider, ["ratio": 1], [.hancom("⌥⇧K")]),
        adjust("char.ratio.narrower", "장평 좁게", "Decrease Character Width", ["글자 폭"], .ratioNarrower, ["ratio": -1], [.hancom("⌥⇧J")]),
    ]

    private static let colors: [Command] = [
        ("black", "검정", "Black", "#000000", "K"), ("red", "빨강", "Red", "#FF0000", "R"), ("blue", "파랑", "Blue", "#0000FF", "B"), ("purple", "자주", "Purple", "#800080", "D"),
        ("green", "초록", "Green", "#008000", "G"), ("yellow", "노랑", "Yellow", "#FFFF00", "Y"), ("cyan", "청록", "Cyan", "#00FFFF", "C"), ("white", "흰색", "White", "#FFFFFF", "W"),
    ].map { id, title, english, color, key in
        Command(CommandID("char.color.\(id)"), "\(title) 글자 색", "\(english) Text", ["글자 색"], .at(.format, 1, "글자 색"), .engine(EngineCall(.charFormat, with: ["set": ["color": .string(color)]])),
                keys: [.hancom("⌃M \(key)")], check: { $0.char.check("color", is: color) })
    }

    // MARK: 문단

    private static let paragraph: [Command] = [
        align("justify", "양쪽 정렬", "Justify", [], "text.justify", "⌃⇧M"),
        align("left", "왼쪽 정렬", "Align Left", ["좌측 정렬"], "text.alignleft", "⌃⇧L"),
        align("center", "가운데 정렬", "Align Center", ["중앙 정렬"], "text.aligncenter", "⌃⇧C"),
        align("right", "오른쪽 정렬", "Align Right", ["우측 정렬"], "text.alignright", "⌃⇧R"),
        align("distribute", "배분 정렬", "Distribute", ["균등 분할"], "arrow.left.and.right.text.vertical", "⌃⇧T"),
        change("para.spacing.wider", "줄 간격 넓게", "Increase Line Spacing", ["행간"], .symbol("arrow.up.and.down.text.horizontal"), "line_spacing", { _ in 10 }, [.hancom("⌥⇧Z"), .hancom("⌃⇧W")]),
        change("para.spacing.narrower", "줄 간격 좁게", "Decrease Line Spacing", ["행간"], nil, "line_spacing", { _ in -10 }, [.hancom("⌥⇧A"), .hancom("⌃⇧Q")]),
        change("para.indent", "왼쪽 여백 늘리기", "Increase Indent", ["들여쓰기"], .symbol("increase.indent"), "margin_left", { .points($0.em) }, [.hancom("⌃⇧G")]),
        change("para.outdent", "왼쪽 여백 줄이기", "Decrease Indent", ["내어쓰기"], .symbol("decrease.indent"), "margin_left", { .points(-$0.em) }, [.hancom("⌃⇧E")]),
        change("para.right.wider", "오른쪽 여백 늘리기", "Increase Right Margin", [], nil, "margin_right", { .points($0.em) }, [.hancom("⌃⇧D")]),
        change("para.right.narrower", "오른쪽 여백 줄이기", "Decrease Right Margin", [], nil, "margin_right", { .points(-$0.em) }, [.hancom("⌃⇧F")]),
        change("para.first.indent", "첫 줄 들여쓰기", "Indent First Line", [], nil, "indent", { .points($0.em) }, [.hancom("⌃⇧I")]),
        change("para.first.outdent", "첫 줄 내어쓰기", "Hanging Indent", [], nil, "indent", { .points(-$0.em) }, [.hancom("⌃⇧O")]),
        Command("format.match", "서식 맞추기…", "Match Formatting", ["모양 통일", "서식 통일", "글자 크기 맞추기", "제목 모양 맞추기", "글머리 모양", "들쭉날쭉한 서식"], icon: .symbol("textformat"), .at(.format, 2), .screen(.matchLooks)),
        Command("para.tighten", "한 줄 당기기", "Pull Up One Line", ["한 줄 줄이기", "자간 줄이기", "줄 수 줄이기", "외톨이 글자"], .at(.format, 2, "문단"), .engine(EngineCall(.paraTighten)), keys: [.mac("⌥⌘J")]),
    ]

    // MARK: 목록

    // 한컴의 키는 Insert와 숫자판이라 맥북의 자판에 없다. 맥북에서 누를 수 있는 키를 하나씩 더 둔다.

    private static let lists: [Command] = [
        list("bullet", .listBullet, "글머리표", "Bulleted List", ["불릿", "점 목록"], .symbol("list.bullet"), "⌃⇧⌦", "⇧⌘8"),
        list("number", .listNumber, "문단 번호", "Numbered List", ["번호 목록"], .symbol("list.number"), "⌃⇧Insert", "⇧⌘7"),
        list("outline", .listOutline, "개요", "Outline Numbering", ["개요 번호"], .outline, "⌃Insert", "⇧⌘9"),
        Command("para.list.restart", "새 번호로 시작", "Restart Numbering", ["문단 번호 새로 시작"], .at(.format, 3, "목록"), .engine(EngineCall(.listNumber, with: ["restart": true])), keys: [.hancom("⌥⇧Insert"), .mac("⌥⇧⌘7")]),
        Command("para.level.up", "한 수준 위로", "Promote", ["수준 증가"], icon: .symbol("arrow.left.to.line"), .at(.format, 3, "목록"), .engine(EngineCall(.listLevel, with: ["by": -1])), keys: [.hancom("⌃Num-"), .mac("⌥⌘[")]),
        Command("para.level.down", "한 수준 아래로", "Demote", ["수준 감소"], icon: .symbol("arrow.right.to.line"), .at(.format, 3, "목록"), .engine(EngineCall(.listLevel, with: ["by": 1])), keys: [.hancom("⌃Num+"), .mac("⌥⌘]")]),
    ]

    /// 문서에 적힌 차례로 열 번째까지의 스타일
    private static let quickStyles: [Command] = (1...10).map { number in
        Command(CommandID("style.apply.\(number)"), "\(number)번째 스타일", "Apply Style \(number)", ["스타일 입히기", "스타일 바로 입히기"], .at(.format, 4, "스타일 바로 적용"), .engine(EngineCall(.styleApply) { state in
            ["style": .string(state.styles.indices.contains(number - 1) ? state.styles[number - 1].name : "")]
        }), keys: [.hancom("⌃\(number % 10)")], needs: [.style(number)], check: { $0.styles.indices.contains(number - 1) && $0.styles[number - 1].name == $0.style ? .on : .off })
    }

    // MARK: 줄여 적기

    /// 켜져 있으면 끄고, 꺼졌거나 섞였으면 켠다.
    private static func toggle(
        _ id: CommandID, _ title: String, _ english: String, _ terms: [String], _ key: String, on: JSONValue, off: JSONValue = "none", _ icon: Icon, _ keys: [DefaultShortcut]
    ) -> Command {
        Command(id, title, english, terms, icon: icon, .at(.format, 1, "글자"), .engine(EngineCall(.charFormat) { ["set": [key: $0.char.check(key) == .on ? off : on]] }), keys: keys, check: { $0.char.check(key) })
    }

    private static func script(_ id: CommandID, _ title: String, _ english: String, _ terms: [String], _ value: String, _ keys: [DefaultShortcut]) -> Command {
        Command(id, title, english, terms, icon: .symbol("textformat.\(value)"), .at(.format, 1, "글자"), .engine(EngineCall(.charFormat) { state in
            ["set": ["script": .string(state.char.check("script", is: value) == .on ? "none" : value)]]
        }), keys: keys, check: { $0.char.check("script", is: value) })
    }

    /// 섞인 값도 저마다 같은 만큼 달라지도록 차이만 보낸다.
    private static func adjust(_ id: CommandID, _ title: String, _ english: String, _ terms: [String], _ icon: Icon, _ by: JSONValue, _ keys: [DefaultShortcut]) -> Command {
        let key = by.object?.keys.first ?? ""
        return Command(id, title, english, terms, icon: icon, .at(.format, 1, "글자"), .engine(EngineCall(.charAdjust, with: ["by": by])), keys: keys, tells: { told($0, key) })
    }

    /// 단축키로 바꾸면 몇인지 보이는 곳이 없으므로 상태줄이 말한다.
    private static func told(_ state: DocumentState, _ key: String) -> String? {
        let name = ["size": "글자 크기", "spacing": "자간", "ratio": "장평"][key] ?? ""
        guard !state.char.isMixed(key), let value = state.char.hangul(key) else { return "\(name): 글자마다 다릅니다" }
        let shown = key == "size" ? value.length(in: .point).map { Measure.text($0, .point) } : value.number.map { Measure.text($0, .percent) }
        return shown.map { "\(name) \($0)" }
    }

    private static func align(_ value: String, _ title: String, _ english: String, _ terms: [String], _ symbol: String, _ key: String) -> Command {
        Command(CommandID("para.align.\(value)"), title, english, terms, icon: .symbol(symbol), .at(.format, 2, "문단"), .engine(EngineCall(.paraFormat, with: ["set": ["alignment": .string(value)]])),
                keys: [.hancom(key)], check: { $0.para["alignment"]?.string == value ? .on : .off })
    }

    private static func change(
        _ id: CommandID, _ title: String, _ english: String, _ terms: [String], _ icon: Icon?, _ key: String, _ by: @escaping @Sendable (DocumentState) -> JSONValue, _ keys: [DefaultShortcut]
    ) -> Command {
        Command(id, title, english, terms, icon: icon, .at(.format, 2, "문단"), .engine(EngineCall(.paraAdjust) { ["by": [key: by($0)]] }), keys: keys)
    }

    private static func list(_ kind: String, _ command: EngineName, _ title: String, _ english: String, _ terms: [String], _ icon: Icon, _ key: String, _ mac: String) -> Command {
        Command(CommandID("para.list.\(kind)"), title, english, terms, icon: icon, .at(.format, 3, "목록"), .engine(EngineCall([command, .listRemove]) { [($0.list == kind ? .listRemove : command, [:])] }),
                keys: [.hancom(key), .mac(mac)], check: { $0.list == kind ? .on : .off })
    }
}
