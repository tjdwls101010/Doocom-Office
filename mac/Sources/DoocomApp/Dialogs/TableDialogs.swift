import AppKit
import DesignSystem
import DoocomKit

extension Dialogs {
    static let createTable = DialogSpec(
        title: "표 만들기", width: 420,
        tabs: [.init("", .tableCreate, [
            .init("줄과 칸", [[.number("rows", "줄", .count, 1...500), .number("columns", "칸", .count, 1...63)]]),
            .init("크기", [
                [.choice("width_kind", "너비", [("column", "본문 폭에 맞춤"), ("exact", "직접 정하기")]), .number("width_mm", "값", .millimeter, 5...1000, if: { $0.string("width_kind") == "exact" })],
                [.choice("height_kind", "높이", [("auto", "글에 맞춰 자동"), ("exact", "직접 정하기")]), .number("height_mm", "값", .millimeter, 5...1000, if: { $0.string("height_kind") == "exact" })],
            ]),
            .init("그 밖에", [[.check("treat_as_char", "글자처럼 취급")], [.check("header_row", "첫 줄을 제목 줄로 하고 쪽마다 되풀이하기")]]),
        ])],
        preview: .init(height: 104, draw: drawGrid), confirm: "만들기", submit: .engine(.caret),
        usual: ["rows": 3, "columns": 4, "width_kind": "column", "height_kind": "auto", "treat_as_char": true, "header_row": false]
    )

    private static func drawGrid(_ model: FormModel, _ rect: CGRect) {
        let scope = model.scope(.tableCreate)
        let (rows, columns) = (Int(scope.number("rows", 1)), Int(scope.number("columns", 1)))
        // 많은 줄은 다 그리지 않는다. 몇 줄인지는 숫자가 말한다.
        let shownRows = min(rows, 7)
        let area = CGRect(x: rect.midX - 150, y: rect.minY, width: 300, height: min(rect.height, CGFloat(shownRows) * 18))
        if scope.bool("header_row") { NSColor(white: 0.90, alpha: 1).setFill(); CGRect(x: area.minX, y: area.minY, width: area.width, height: area.height / CGFloat(shownRows)).fill() }
        NSColor(white: 0.35, alpha: 1).setStroke()
        let path = NSBezierPath()
        for row in 0...shownRows { let y = area.minY + area.height * CGFloat(row) / CGFloat(shownRows); path.move(to: NSPoint(x: area.minX, y: y)); path.line(to: NSPoint(x: area.maxX, y: y)) }
        for column in 0...columns { let x = area.minX + area.width * CGFloat(column) / CGFloat(columns); path.move(to: NSPoint(x: x, y: area.minY)); path.line(to: NSPoint(x: x, y: area.maxY)) }
        path.lineWidth = columns > 30 ? 0.5 : 1
        path.stroke()
    }

    private static let four = { (prefix: String, range: ClosedRange<Double>) -> [[Field]] in
        [
            [.number("\(prefix)_left_mm", "왼쪽", .millimeter, range, step: 0.5), .number("\(prefix)_right_mm", "오른쪽", .millimeter, range, step: 0.5)],
            [.number("\(prefix)_top_mm", "위", .millimeter, range, step: 0.5), .number("\(prefix)_bottom_mm", "아래", .millimeter, range, step: 0.5)],
        ]
    }

    static let table = DialogSpec(
        title: "표·셀 속성", width: 460,
        tabs: [
            .init("표", .tableProperties, [
                .init("크기", [[.number("width_mm", "너비", .millimeter, 5...2000), .number("height_mm", "높이", .millimeter, 5...2000)], [.check("lock_size", "크기 고정")]]),
                .init("쪽 경계에서", [
                    [.choice("page_break", "나누기", [("cell", "셀 안에서도 나누기"), ("row", "줄 단위로 나누기"), ("none", "나누지 않기")])],
                    [.check("repeat_header", "제목 줄을 쪽마다 되풀이하기")],
                ]),
                .init("모든 셀의 안 여백", four("padding", 0...100)),
                .init("셀 사이", [[.number("cell_gap_mm", "간격", .millimeter, 0...100, step: 0.5)]]),
            ]),
            .init("셀", .cellProperties, [
                .init("크기", [[.number("width_mm", "너비", .millimeter, 1...2000), .number("height_mm", "높이", .millimeter, 1...2000)]]),
                .init("글 놓기", [
                    [.icons("vertical_align", "세로 정렬", [("top", "위", .symbol("align.vertical.top")), ("center", "가운데", .symbol("align.vertical.center")), ("bottom", "아래", .symbol("align.vertical.bottom"))]),
                     .choice("direction", "글 방향", [("horizontal", "가로쓰기"), ("vertical", "세로쓰기(영문 눕힘)"), ("vertical-upright", "세로쓰기(영문 세움)")])],
                    [.check("single_line", "한 줄로 입력(자간을 줄여 맞춤)")],
                ]),
                .init("안 여백", [[.check("own_padding", "이 셀만 따로 정하기")]] + fourIf("padding")),
                .init("쓰임", [[.check("is_header", "제목 셀")], [.check("protect", "셀 보호: 글을 고치지 못하게")], [.check("form_editable", "양식 모드에서 고칠 수 있게")], [.text("name", "필드 이름", placeholder: "이름으로 채울 때 씁니다", width: 240)]]),
            ]),
            .init("배치", .objectProperties, placement),
        ],
        submit: .custom { model, owner in
            // 셀의 속성은 고른 셀에, 표와 배치는 그 셀을 품은 표에 한다.
            for (command, params) in model.calls { try owner.runThrowing(EngineCall(command, on: command == .cellProperties ? .range : .table, with: params)) }
        }
    )

    private static func fourIf(_ prefix: String) -> [[Field]] {
        four(prefix, 0...100).map { $0.map { var own = $0; own.enabled = { $0.bool("own_padding") }; return own } }
    }

    static let cellBorder = DialogSpec(
        title: "셀 테두리·배경", width: 460,
        tabs: [.init("", .cellBorder, [
            .init("테두리", [[.custom { BorderEditor($0, inner: true) }]]),
            .init("배경", [
                [.color("fill", "면 색", allowsNone: true), .choice("pattern", "무늬", [("none", "없음"), ("horizontal", "가로줄"), ("vertical", "세로줄"), ("diagonal-down", "내린 빗금"), ("diagonal-up", "올린 빗금"), ("cross", "십자"), ("diagonal-cross", "빗금 엇갈림")])],
                [.color("pattern_color", "무늬 색", if: { $0.string("pattern", "none") != "none" })],
            ]),
            .init("입힐 곳", [[.choice("scope", "범위", [("each", "고른 셀마다"), ("block", "고른 셀을 한 덩이로")])]]),
        ])]
    )

    static let splitCell = DialogSpec(
        title: "셀 나누기", width: 340,
        tabs: [.init("", .cellSplit, [
            .init(nil, [[.number("rows", "줄 수", .count, 1...100), .number("columns", "칸 수", .count, 1...63)]]),
            .init(nil, [[.check("equal_heights", "줄 높이를 같게 나누기")], [.check("merge_first", "고른 셀을 합친 뒤 나누기")]]),
        ])],
        confirm: "나누기", usual: ["rows": 1, "columns": 2, "equal_heights": true, "merge_first": false]
    )
}
