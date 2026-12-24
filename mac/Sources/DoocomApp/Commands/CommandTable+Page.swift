import DesignSystem

extension CommandTable {
    static let page: [Command] = [
        Command("page.setup", "편집 용지…", "Page Setup", ["용지 크기", "여백", "가로 세로"], icon: .symbol("doc"), .at(.page, 0), .dialog(.pageSetup, engine: .pageSetup), keys: [.hancom("F7")]),
        Command("page.section", "구역…", "Section", ["구역 설정"], icon: .section, .at(.page, 0), .dialog(.section, engine: .pageSection), keys: [.hancom("⌃N G")]),
        Command("page.columns", "단…", "Columns", ["다단", "단 설정"], icon: .columns, .at(.page, 0), .dialog(.columns, engine: .pageColumns)),
        Command("page.header-footer", "머리말·꼬리말…", "Header and Footer", ["머릿말", "바닥글", "머리글"], icon: .headerFooter, .at(.page, 1), .dialog(.headerFooter, engine: .headerFooter), keys: [.hancom("⌃N H")]),
        Command("page.number", "쪽 번호…", "Page Numbers", ["쪽 번호 매기기", "페이지 번호"], icon: .pageNumber, .at(.page, 1), .dialog(.pageNumber, engine: .pageNumber), keys: [.hancom("⌃N P")]),
        Command("page.note-shape", "각주·미주 모양…", "Footnote Format", ["주석 모양"], icon: .footnote, .at(.page, 1), .dialog(.noteShape, engine: .noteShape)),
        pageBreak("page", "쪽 나누기", "Page Break", ["페이지 나누기"], "arrow.down.to.line.compact", [.mac("⌘↩"), .hancom("⌃↩")]),
        pageBreak("column", "단 나누기", "Column Break", [], "arrow.right.to.line.compact", [.hancom("⌃⇧↩")]),
        pageBreak("section", "구역 나누기", "Section Break", [], "square.split.1x2", [.hancom("⌥⇧↩")]),
    ]

    private static func pageBreak(_ kind: String, _ title: String, _ english: String, _ terms: [String], _ symbol: String, _ keys: [DefaultShortcut]) -> Command {
        Command(CommandID("page.break.\(kind)"), title, english, terms, icon: .symbol(symbol), .at(.page, 2), .engine(EngineCall(.pageBreak, on: .caret, with: ["kind": .string(kind)])), keys: keys)
    }
}
