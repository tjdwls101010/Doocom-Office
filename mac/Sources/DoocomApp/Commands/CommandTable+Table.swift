import DesignSystem
import DoocomKit

extension CommandTable {
    static let table: [Command] = [
        Command("table.create", "표 만들기…", "Insert Table", ["표 넣기", "표 삽입", "표 그리기"], icon: .symbol("tablecells"), .at(.table, 0), .dialog(.createTable, engine: [.tableCreate]), keys: [.hancom("⌃N T")]),
        Command("table.from-text", "글을 표로 바꾸기", "Convert Text to Table", ["문자열을 표로"], icon: .textToTable, .at(.table, 0), .engine(EngineCall(.tableFromText)), needs: [.selection]),
        Command("table.to-text", "표를 글로 바꾸기", "Convert Table to Text", ["표를 문자열로"], icon: .tableToText, .at(.table, 0), .engine(EngineCall(.tableToText)), needs: [.table]),
        Command("table.block", "셀 블록", "Select Cells", ["셀 고르기", "칸 블록"], icon: .symbol("rectangle.dashed"), .at(.table, 1), .screen(.selectBlock), keys: [.hancom("F5")], needs: [.table]),
        Command("table.block.column", "칸 전체 블록", "Select Column", ["열 고르기"], .at(.table, 1), .screen(.selectColumns), keys: [.hancom("F7", in: .cells)], needs: [.table]),
        Command("table.block.row", "줄 전체 블록", "Select Row", ["행 고르기"], .at(.table, 1), .screen(.selectRows), keys: [.hancom("F8", in: .cells)], needs: [.table]),
        Command("table.properties", "표·셀 속성…", "Table Properties", ["셀 속성", "표 크기", "쪽 경계에서", "제목 줄 반복", "제목 행 반복", "머리글 행"], icon: .symbol("slider.horizontal.3"), .at(.table, 1), .dialog(.table, engine: [.tableFormat, .tableResize, .cellFormat, .tableResizeRows, .tableResizeColumns, .objectFormat]), keys: [.hancom("P", in: .cells)], needs: [.table]),
        Command("cell.border", "셀 테두리·배경…", "Cell Borders and Shading", ["선 모양", "셀 배경색", "대각선"], icon: .symbol("square.grid.2x2"), .at(.table, 1), .dialog(.cellBorder, engine: [.cellBorder, .cellFormat]), keys: [.hancom("L", in: .cells), .hancom("C", in: .cells)], needs: [.table]),
        Command("table.insert", "줄·칸 추가하기…", "Insert Rows or Columns", ["행 삽입", "열 삽입", "행 추가", "열 추가", "줄 추가", "칸 추가"], .at(.table, 2), .dialog(.insertLines, engine: [.tableInsertRows, .tableInsertColumns]), keys: [.hancom("⌥Insert", in: .table), .mac("⌥⌘T")], needs: [.table]),
        add("above", .tableInsertRows, "위에 줄 추가", "Insert Row Above", .rowAbove),
        add("below", .tableInsertRows, "아래에 줄 추가", "Insert Row Below", .rowBelow, [.hancom("⌃↩", in: .table)]),
        add("left", .tableInsertColumns, "왼쪽에 칸 추가", "Insert Column Left", .columnLeft),
        add("right", .tableInsertColumns, "오른쪽에 칸 추가", "Insert Column Right", .columnRight),
        Command("table.delete.lines", "줄·칸 지우기…", "Delete Rows or Columns", ["행 삭제", "열 삭제"], .at(.table, 3), .dialog(.deleteLines, engine: [.tableDeleteRows, .tableDeleteColumns]), keys: [.hancom("⌥⌦", in: .table)], needs: [.table]),
        Command("table.delete.row", "줄 지우기", "Delete Row", ["행 삭제"], icon: .deleteRow, .at(.table, 3), .engine(EngineCall(.tableDeleteRows) { TableLines.rows($0) }), keys: [.hancom("⌃⌫", in: .table)], needs: [.table]),
        Command("table.delete.column", "칸 지우기", "Delete Column", ["열 삭제"], icon: .deleteColumn, .at(.table, 3), .engine(EngineCall(.tableDeleteColumns) { TableLines.columns($0) }), needs: [.table]),
        Command("table.delete", "표 지우기", "Delete Table", ["표 삭제"], icon: .symbol("trash"), .at(.table, 3), .engine(EngineCall(.objectDelete) { state in state.context.table.map { ["object": .string($0)] } ?? [:] }), needs: [.table]),
        Command("cell.merge", "셀 합치기", "Merge Cells", ["칸 합치기", "병합", "셀 병합"], icon: .mergeCell, .at(.table, 4), .engine(EngineCall(.cellMerge)), keys: [.hancom("M", in: .cells)], needs: [.cells]),
        Command("cell.split", "셀 나누기…", "Split Cells", ["칸 나누기", "분할", "셀 분할"], icon: .splitCell, .at(.table, 4), .dialog(.splitCell, engine: [.cellSplit, .cellMerge]), keys: [.hancom("S", in: .cells)], needs: [.table]),
        Command("table.equalize.widths", "셀 너비를 같게", "Distribute Columns", ["칸 너비 같게"], icon: .equalWidths, .at(.table, 4), .engine(EngineCall(.tableEqualizeColumns)), keys: [.hancom("W", in: .cells)], needs: [.cells]),
        Command("table.equalize.heights", "셀 높이를 같게", "Distribute Rows", ["줄 높이 같게"], icon: .equalHeights, .at(.table, 4), .engine(EngineCall(.tableEqualizeRows)), keys: [.hancom("H", in: .cells)], needs: [.cells]),
        nudge("wider", "너비 1mm 늘리기", "Widen Columns", "column", 1, "⌥→"),
        nudge("narrower", "너비 1mm 줄이기", "Narrow Columns", "column", -1, "⌥←"),
        nudge("taller", "높이 1mm 늘리기", "Heighten Rows", "row", 1, "⌥↓"),
        nudge("shorter", "높이 1mm 줄이기", "Shorten Rows", "row", -1, "⌥↑"),
        Command("table.sum", "블록 합계", "Sum of Selected Cells", ["더하기", "합산", "계산", "블록 계산식", "계산식"], icon: .symbol("sum"), .at(.table, 5), .engine(EngineCall(.tableSum)), keys: [.hancom("⌃⇧S", in: .cells)], needs: [.cells]),
        Command("table.average", "블록 평균", "Average of Selected Cells", ["평균값", "계산", "블록 계산식"], .at(.table, 5), .engine(EngineCall(.tableSum, with: ["kind": "average"])), keys: [.hancom("⌃⇧A", in: .cells)], needs: [.cells]),
    ]

    /// 고른 칸들이 걸친 줄이나 칸을 저마다 키우거나 줄인다. 셀 블록에서만 듣는다. 글을 치는 동안의 ⌥화살표는 낱말과 문단을 건너간다.
    private static func nudge(_ name: String, _ title: String, _ english: String, _ axis: String, _ by: Double, _ key: String) -> Command {
        Command(CommandID("cell.\(name)"), title, english, axis == "column" ? ["칸 너비", "열 너비"] : ["줄 높이", "행 높이"], .at(.table, 4, "셀 크기"),
                .engine(EngineCall(.tableMoveBorder) { TableLines.nudge($0, axis, by) }), keys: [.hancom(key, in: .cells)], needs: [.table])
    }

    private static func add(_ side: String, _ command: EngineName, _ title: String, _ english: String, _ icon: Icon, _ keys: [DefaultShortcut] = []) -> Command {
        Command(CommandID("table.insert.\(side)"), title, english, [command == .tableInsertRows ? "행 삽입" : "열 삽입"], icon: icon, .at(.table, 2),
                .engine(EngineCall(command) { TableLines.insertion($0, side: side, count: 1) }), keys: keys, needs: [.table])
    }
}

/// 고른 칸들에서 줄과 칸의 번호를 뽑아 표 명령의 인자로
enum TableLines {
    static func rows(_ state: DocumentState) -> [String: JSONValue] { range(state) { $0.rows } }
    static func columns(_ state: DocumentState) -> [String: JSONValue] { range(state) { $0.columns } }

    private static func range(_ state: DocumentState, _ pick: (CellSpan) -> ClosedRange<Int>) -> [String: JSONValue] {
        guard let own = state.context.cells.flatMap(CellSpan.init).map(pick) else { return [:] }
        return ["from": .number(Double(own.lowerBound)), "to": .number(Double(own.upperBound))]
    }

    /// 고른 줄이나 칸이 저마다 `by`mm만큼 커진다.
    static func nudge(_ state: DocumentState, _ axis: String, _ by: Double) -> [String: JSONValue] {
        guard let span = state.context.cells.flatMap(CellSpan.init) else { return [:] }
        let lines = axis == "column" ? span.columns : span.rows
        return ["axis": .string(axis), "from": .number(Double(lines.lowerBound)), "border": .number(Double(lines.upperBound)), "by": .millimeters(by)]
    }

    /// 위나 왼쪽이면 고른 첫 줄의 앞에, 아래나 오른쪽이면 마지막 줄의 뒤에 넣는다.
    static func insertion(_ state: DocumentState, side: String, count: Int) -> [String: JSONValue] {
        guard let span = state.context.cells.flatMap(CellSpan.init) else { return [:] }
        let isRow = side == "above" || side == "below"
        let lines = isRow ? span.rows : span.columns
        let at = side == "above" || side == "left" ? lines.lowerBound : lines.upperBound
        return [isRow ? "row" : "column": .number(Double(at)), "side": .string(side), "count": .number(Double(count))]
    }
}
