import DesignSystem

extension CommandTable {
    static let page: [Command] = [
        Command("page.setup", "편집 용지…", "Page Setup", ["용지 크기", "여백", "가로 세로", "용지 방향", "세로 방향", "가로 방향"], icon: .symbol("doc"), .at(.page, 0), .dialog(.pageSetup, engine: [.pageSetup, .sectionSplit]), keys: [.hancom("F7")]),
        Command("page.section", "구역…", "Section", ["구역 설정"], icon: .section, .at(.page, 0), .dialog(.section, engine: [.sectionFormat]), keys: [.hancom("⌃N G")]),
        Command("page.columns", "단…", "Columns", ["다단", "단 설정"], icon: .columns, .at(.page, 0), .dialog(.columns, engine: [.columnFormat])),
        Command("page.header-footer", "머리말·꼬리말…", "Header and Footer", ["머릿말", "바닥글", "머리글"], icon: .headerFooter, .at(.page, 1), .dialog(.headerFooter, engine: [.pageHeader, .pageFooter]), keys: [.hancom("⌃N H")]),
        Command("page.number", "쪽 번호…", "Page Numbers", ["쪽 번호 매기기", "페이지 번호"], icon: .pageNumber, .at(.page, 1), .dialog(.pageNumber, engine: [.pageNumber, .numberRestart]), keys: [.hancom("⌃N P")]),
        Command("page.hide", "감추기…", "Hide on This Page", ["머리말 감추기", "쪽 번호 감추기"], icon: .symbol("eye.slash"), .at(.page, 1), .dialog(.hide, engine: [.pageHide]), keys: [.hancom("⌃N S")]),
        Command("page.note-shape", "각주·미주 모양…", "Footnote Format", ["주석 모양"], icon: .footnote, .at(.page, 1), .dialog(.noteShape, engine: [.noteFormat])),
        Command("page.break.page", "쪽 나누기", "Page Break", ["페이지 나누기"], icon: .symbol("arrow.down.to.line.compact"), .at(.page, 2), .engine(EngineCall(.pageBreak)), keys: [.mac("⌘↩"), .hancom("⌃↩"), .hancom("⌃J")]),
        Command("page.break.column", "단 나누기", "Column Break", [], icon: .symbol("arrow.right.to.line.compact"), .at(.page, 2), .engine(EngineCall(.columnBreak)), keys: [.hancom("⌃⇧↩")]),
        Command("page.break.section", "구역 나누기", "Section Break", [], icon: .symbol("square.split.1x2"), .at(.page, 2), .engine(EngineCall(.sectionSplit)), keys: [.hancom("⌥⇧↩")]),
    ]
}
