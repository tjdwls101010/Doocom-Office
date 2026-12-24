import DesignSystem

extension CommandTable {
    static let table: [Command] = [
        Command("table.create", "표 만들기…", "Insert Table", ["표 넣기"], icon: .symbol("tablecells"), .at(.table, 0), .dialog(.createTable, engine: .tableCreate), keys: [.hancom("⌃N T")]),
        Command("table.from-text", "글을 표로 바꾸기", "Convert Text to Table", ["문자열을 표로"], icon: .symbol("tablecells.badge.ellipsis"), .at(.table, 0), .engine(EngineCall(.tableFromText)), needs: [.selection]),
        Command("table.to-text", "표를 글로 바꾸기", "Convert Table to Text", ["표를 문자열로"], icon: .symbol("text.alignleft"), .at(.table, 0), .engine(EngineCall(.tableToText, on: .table)), needs: [.table]),
        Command("table.block", "셀 블록", "Select Cells", ["셀 고르기", "칸 블록"], icon: .symbol("rectangle.dashed"), .at(.table, 1), .engine(EngineCall(.selectionBlock)), keys: [.hancom("F5")], needs: [.table]),
        Command("table.properties", "표·셀 속성…", "Table Properties", ["셀 속성", "표 크기", "쪽 경계에서"], icon: .symbol("slider.horizontal.3"), .at(.table, 1), .dialog(.table, engine: .tableProperties), keys: [.cells("P")], needs: [.table]),
        Command("cell.border", "셀 테두리·배경…", "Cell Borders and Shading", ["선 모양", "셀 배경색", "대각선"], icon: .symbol("square.grid.2x2"), .at(.table, 1), .dialog(.cellBorder, engine: .cellBorder), keys: [.cells("L"), .cells("C")], needs: [.table]),
        lines("row", "above", "위에 줄 추가", "Insert Row Above", .rowAbove),
        lines("row", "below", "아래에 줄 추가", "Insert Row Below", .rowBelow),
        lines("column", "left", "왼쪽에 칸 추가", "Insert Column Left", .columnLeft),
        lines("column", "right", "오른쪽에 칸 추가", "Insert Column Right", .columnRight),
        remove("row", "줄 지우기", "Delete Row", ["행 삭제"], .deleteRow),
        remove("column", "칸 지우기", "Delete Column", ["열 삭제"], .deleteColumn),
        Command("table.delete", "표 지우기", "Delete Table", ["표 삭제"], icon: .symbol("trash"), .at(.table, 3), .engine(EngineCall(.tableDelete, on: .table)), needs: [.table]),
        Command("cell.merge", "셀 합치기", "Merge Cells", ["칸 합치기", "병합"], icon: .mergeCell, .at(.table, 4), .engine(EngineCall(.cellMerge)), keys: [.cells("M")], needs: [.cells]),
        Command("cell.split", "셀 나누기…", "Split Cells", ["칸 나누기", "분할"], icon: .splitCell, .at(.table, 4), .dialog(.splitCell, engine: .cellSplit), keys: [.cells("S")], needs: [.table]),
        Command("table.equalize.widths", "셀 너비를 같게", "Distribute Columns", ["칸 너비 같게"], icon: .equalWidths, .at(.table, 4), .engine(EngineCall(.tableEqualize, with: ["what": "width"])), keys: [.cells("W")], needs: [.cells]),
        Command("table.equalize.heights", "셀 높이를 같게", "Distribute Rows", ["줄 높이 같게"], icon: .equalHeights, .at(.table, 4), .engine(EngineCall(.tableEqualize, with: ["what": "height"])), keys: [.cells("H")], needs: [.cells]),
    ]

    private static func lines(_ what: String, _ side: String, _ title: String, _ english: String, _ icon: Icon) -> Command {
        Command(CommandID("table.insert.\(side)"), title, english, [what == "row" ? "행 삽입" : "열 삽입"], icon: icon, .at(.table, 2),
                .engine(EngineCall(.tableInsertLines, with: ["what": .string(what), "side": .string(side)])), needs: [.table])
    }

    private static func remove(_ what: String, _ title: String, _ english: String, _ terms: [String], _ icon: Icon) -> Command {
        Command(CommandID("table.delete.\(what)"), title, english, terms, icon: icon, .at(.table, 3), .engine(EngineCall(.tableDeleteLines, with: ["what": .string(what)])), needs: [.table])
    }
}
