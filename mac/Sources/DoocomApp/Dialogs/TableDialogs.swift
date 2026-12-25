import AppKit
import DesignSystem
import DoocomKit

extension Dialogs {
    static func createTable(_ state: DocumentState) -> DialogSpec {
        // 칸이나 글상자, 머리말 안에서는 글과 함께 흐르는 것이 낫다. 엔진이 정하는 처음 값과 같다.
        let isInside = state.place.to.split(separator: "@")[0].split(separator: "/").count > 2
        return DialogSpec(
            title: "표 만들기", width: 420,
            tabs: [.init("", .tableCreate, [
                .init("줄과 칸", [[.number("rows", "줄", .count, 1...5000), .number("columns", "칸", .count, 1...250)]]),
                .init("크기", [
                    [.choice("width", "너비", [("fit", "본문 폭에 맞춤"), ("exact", "직접 정하기")]).from(.local), .length("width_value", "값", .millimeter, 5...1000, if: { $0.string("width") == "exact" }).from(.local)],
                    [.choice("height", "높이", [("fit", "글에 맞춰 자동"), ("exact", "직접 정하기")]).from(.local), .length("height_value", "값", .millimeter, 5...3500, if: { $0.string("height") == "exact" }).from(.local)],
                ]),
                .init("그 밖에", [[.check("as_character", "글자처럼 취급")], [.check("header", "첫 줄을 제목 줄로 하고 쪽마다 되풀이하기")]]),
            ])],
            preview: .init(height: 104, draw: drawGrid), confirm: "만들기",
            steps: { model in
                let (own, size) = (model.scope(.engine(.tableCreate)), model.scope(.local))
                var params = model.arguments(.engine(.tableCreate)) ?? [:]
                if size.string("width") == "exact" { params["width"] = size["width_value"] }
                // 엔진은 줄 하나의 높이를 받는다.
                if size.string("height") == "exact", let height = size["height_value"]?.length(in: .millimeter) { params["row_height"] = .millimeters(height / max(1, own.number("rows", 1))) }
                return [(.tableCreate, params)]
            },
            usual: [.engine(.tableCreate): ["rows": 3, "columns": 4, "as_character": .bool(isInside), "header": false], .local: ["width": "fit", "width_value": "150mm", "height": "fit", "height_value": "30mm"]]
        )
    }

    private static func drawGrid(_ model: FormModel, _ rect: CGRect) {
        let scope = model.scope(.engine(.tableCreate))
        let (rows, columns) = (max(1, Int(scope.number("rows", 1))), max(1, Int(scope.number("columns", 1))))
        // 많은 줄은 다 그리지 않는다. 몇 줄인지는 숫자가 말한다.
        let shownRows = min(rows, 7)
        let area = CGRect(x: rect.midX - 150, y: rect.minY, width: 300, height: min(rect.height, CGFloat(shownRows) * 18))
        if scope.bool("header") { NSColor(white: 0.90, alpha: 1).setFill(); CGRect(x: area.minX, y: area.minY, width: area.width, height: area.height / CGFloat(shownRows)).fill() }
        NSColor(white: 0.35, alpha: 1).setStroke()
        let path = NSBezierPath()
        for row in 0...shownRows { let y = area.minY + area.height * CGFloat(row) / CGFloat(shownRows); path.move(to: NSPoint(x: area.minX, y: y)); path.line(to: NSPoint(x: area.maxX, y: y)) }
        for column in 0...columns { let x = area.minX + area.width * CGFloat(column) / CGFloat(columns); path.move(to: NSPoint(x: x, y: area.minY)); path.line(to: NSPoint(x: x, y: area.maxY)) }
        path.lineWidth = columns > 30 ? 0.5 : 1
        path.stroke()
    }

    static let cellAlignments: [(JSONValue, String, Icon)] = [("top", "위", .symbol("align.vertical.top")), ("center", "가운데", .symbol("align.vertical.center")), ("bottom", "아래", .symbol("align.vertical.bottom"))]

    static let table = DialogSpec(
        title: "표·셀 속성", width: 460,
        tabs: [
            .init("표", .tableFormat, [
                .init("크기", [[.length("width", "너비", .millimeter, 5...2000).from(.tableResize), .length("height", "높이", .millimeter, 5...3500).from(.tableResize)], [.check("set.fixed", "셀 크기 고정: 글이 늘어도 칸이 커지지 않게")]]),
                .init("쪽 경계에서", [
                    [.choice("set.page_break", "나누기", [("inside_cells", "셀 안에서도 나누기"), ("between_cells", "줄 단위로 나누기"), ("none", "나누지 않기")])],
                    [.check("set.repeat_header", "제목 줄을 쪽마다 되풀이하기")],
                ]),
                .init("모든 셀의 안 여백", sides("set.padding")),
                .init("셀 사이", [[.length("set.spacing", "간격", .millimeter, 0...100, step: 0.5)]]),
            ]),
            .init("셀", .cellFormat, [
                .init("크기", [[.length("width", "너비", .millimeter, 1...2000, usual: 30).from(.tableResizeColumns), .length("height", "높이", .millimeter, 1...2000, usual: 10).from(.tableResizeRows)]]),
                .init("글 놓기", [
                    [.icons("set.vertical_alignment", "세로 정렬", cellAlignments),
                     .choice("set.direction", "글 방향", [("horizontal", "가로쓰기"), ("vertical", "세로쓰기(영문 눕힘)"), ("vertical_upright", "세로쓰기(영문 세움)")])],
                    [.choice("set.wrap", "줄이 넘치면", [("break", "줄을 바꿈"), ("squeeze", "한 줄에 좁혀 넣음"), ("overflow", "넘친 채로 둠")])],
                ]),
                .init("안 여백", [[.presence("set.padding", "이 셀만 따로 정하기", on: ["left": "1.8mm", "right": "1.8mm", "top": "0.5mm", "bottom": "0.5mm"])]] + sides("set.padding", if: { $0.isOn("set.padding") })),
                .init("쓰임", [[.check("set.header", "제목 셀")], [.check("set.protected", "셀 보호: 글을 고치지 못하게")], [.check("set.editable", "양식 모드에서 고칠 수 있게")], [.text("set.name", "필드 이름", placeholder: "이름으로 채울 때 씁니다")]]),
            ]),
            .init("배치", .objectFormat, placement),
        ]
    )

    static let cellBorder = DialogSpec(
        title: "셀 테두리·배경", width: 460,
        tabs: [.init("", .cellFormat, [
            .init("테두리", [[.custom(cellLines)]]),
            .init("배경", [
                [.color("set.fill", "면 색", allowsNone: true), .custom(hatch)],
                [.color("set.hatch.color", "무늬 색", if: { $0.isOn("set.hatch") })],
            ]),
        ])],
        steps: { model in
            // 같은 선을 그을 변끼리 한 번에 부른다. 그은 차례는 상관이 없다.
            let drawn = (model.scope(.local)["lines"]?.object ?? [:]).sorted { $0.key < $1.key }
            var groups: [(line: JSONValue, edges: [JSONValue])] = []
            for (edge, line) in drawn {
                if let at = groups.firstIndex(where: { $0.line == line }) { groups[at].edges.append(.string(edge)) } else { groups.append((line, [.string(edge)])) }
            }
            return groups.map { (.cellBorder, ["edges": .array($0.edges), "line": $0.line]) } + (model.arguments(.engine(.cellFormat)).map { [(.cellFormat, $0)] } ?? [])
        }
    )

    /// 지금 선은 `cell.border`의 `details.lines`에 있고, 새로 그은 선은 화면이 모아 둔다.
    private static func cellLines(_ scope: FormScope) -> NSView {
        let (given, drawn) = (scope.model.scope(.engine(.cellBorder)), scope.model.scope(.local))
        return BorderEditor(
            scope, BorderEditor.Side.allCases, fill: "set.fill",
            line: { drawn["lines.\($0.rawValue)"] ?? given.properties.details?[path: "lines.\($0.rawValue)"] }, draw: { drawn.set("lines.\($0.rawValue)", $1) },
            isDrawn: { given.properties.details?["drawn"]?.array?.contains(.string($0.rawValue)) == true }
        )
    }

    private static func hatch(_ scope: FormScope) -> NSView {
        let kinds = [("none", "없음"), ("horizontal", "가로줄"), ("vertical", "세로줄"), ("back_slash", "내린 빗금 ＼"), ("slash", "올린 빗금 ／"), ("cross", "십자"), ("cross_diagonal", "빗금 엇갈림")]
        let own = ChoiceField("무늬", kinds.map { .init($0.0, $0.1) }) { kind in
            scope.set("set.hatch", kind == "none" ? "none" : ["kind": .string(kind), "color": scope["set.hatch.color"] ?? "#808080"])
        }
        scope.model.watch { own.show(scope["set.hatch"] == "none" ? "none" : scope["set.hatch.kind"]?.string) }
        return row([Label("무늬", Typeface.body, Palette.secondaryText), own])
    }

    static func splitCell(_ state: DocumentState) -> DialogSpec {
        let span = state.context.cells.flatMap(CellSpan.init)
        let isMany = span.map { $0.rows.count * $0.columns.count > 1 } ?? false
        return DialogSpec(
            title: "셀 나누기", width: 340,
            tabs: [.init("", .cellSplit, [
                .init(nil, [[.number("rows", "줄 수", .count, 1...100), .number("columns", "칸 수", .count, 1...100)]]),
                .init(nil, [[Field.check("merge_first", "고른 셀을 합친 뒤 나누기", if: { _ in isMany }).from(.local)]]),
            ])],
            confirm: "나누기",
            steps: { model in (model.scope(.local).bool("merge_first") ? [(.cellMerge, [:])] : []) + [(.cellSplit, model.arguments(.engine(.cellSplit)) ?? [:])] },
            usual: [.engine(.cellSplit): ["rows": 1, "columns": 2]]
        )
    }

    static let insertLines = DialogSpec(
        title: "줄·칸 추가하기", width: 440,
        tabs: [.init("", .local, [.init(nil, [
            [.icons("side", "어디에", [("above", "위에 줄", .rowAbove), ("below", "아래에 줄", .rowBelow), ("left", "왼쪽에 칸", .columnLeft), ("right", "오른쪽에 칸", .columnRight)], named: true)], [.number("count", "몇 개", .count, 1...250)],
        ])])],
        confirm: "추가",
        steps: { model in
            let (side, count) = (model.scope(.local).string("side"), Int(model.scope(.local).number("count", 1)))
            return [(side == "above" || side == "below" ? .tableInsertRows : .tableInsertColumns, TableLines.insertion(model.state, side: side, count: count))]
        },
        usual: [.local: ["side": "below", "count": 1]]
    )

    static let deleteLines = DialogSpec(
        title: "줄·칸 지우기", width: 320,
        tabs: [.init("", .local, [.init(nil, [[.icons("what", "지울 것", [("row", "고른 줄", .deleteRow), ("column", "고른 칸", .deleteColumn)], named: true)]])])],
        confirm: "지우기",
        steps: { model in model.scope(.local).string("what") == "row" ? [(.tableDeleteRows, TableLines.rows(model.state))] : [(.tableDeleteColumns, TableLines.columns(model.state))] },
        usual: [.local: ["what": "row"]]
    )
}
