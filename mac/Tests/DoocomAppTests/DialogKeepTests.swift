import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

extension Report {
    /// 대화상자마다 이미 정해 둔 것이 있는 보고서. 기본값과 다른 값만 써서, 화면이 지금 값을 빠뜨리면 드러난다.
    static func settled() throws -> EngineSession {
        let session = try make()
        func run(_ name: String, _ params: [String: JSONValue]) throws { try session.run([EngineOperation(name, params)]) }
        let here: [String: JSONValue] = ["from": .string(body), "to": .string(body)]
        try run("char.format", here.merging(["set": [
            "size": "11pt", "font": ["latin": "Arial"], "ratio": 95, "spacing": ["hangul": -5], "relative_size": 90, "offset": 5, "bold": true, "color": "#112233", "shade": "#FFFF00",
            "underline": ["kind": "dash", "place": "above", "color": "#FF0000"], "strike": ["kind": "double", "color": "#00FF00"], "shadow": ["x": 20, "y": -10, "color": "#445566", "continuous": true],
            "outline": "dot", "script": "superscript", "emphasis": 3, "kerning": true,
        ]]) { $1 })
        try run("para.format", here.merging(["set": [
            "alignment": "left", "margin_left": "20pt", "margin_right": "10pt", "indent": "-15pt", "line_spacing": ["fixed": "22pt"], "space_before": "3pt", "space_after": "4pt", "hangul_break": "word", "latin_break": "hyphen",
            "condense": 20, "widow_orphan": true, "keep_with_next": true, "vertical_alignment": "center", "tabs": ["stops": [["position": "100pt", "alignment": "right", "leader": "dot"], ["position": "200pt", "alignment": "decimal"]], "auto_left": true],
            "border": ["left": ["kind": "double", "width": "0.5mm", "color": "#0000FF"], "bottom": ["kind": "dash", "width": "1mm", "color": "#FF0000"], "fill": "#EEEEEE"], "border_padding": ["left": "2mm", "top": "1mm"], "border_connect": true,
        ]]) { $1 })
        try run("list.number", ["from": "s1/p11", "to": "s1/p13", "start": 3, "levels": [["format": "제^1장"], ["format": "제^2절"], ["format": "^3.", "number": "circled_digit"]]])
        try run("list.level", ["from": "s1/p12", "to": "s1/p12", "by": 1])
        try run("text.insert", ["at": "s1/p13", "text": "\n사과\n배\n감"])
        try run("list.remove", ["from": "s1/p14", "to": "s1/p16"])
        try run("list.bullet", ["from": "s1/p14", "to": "s1/p16", "character": "■"])
        try run("list.level", ["from": "s1/p15", "to": "s1/p15", "by": 2])
        try run("table.format", ["table": .string(table), "set": ["page_break": "between_cells", "padding": ["left": "3mm", "top": "1mm"], "spacing": "1mm", "fixed": true, "repeat_header": false]])
        try run("cell.format", ["table": .string(table), "cells": "r2c1:r3c2", "set": ["padding": ["left": "4mm", "right": "2mm", "top": "1mm", "bottom": "1mm"], "vertical_alignment": "bottom", "wrap": "squeeze", "fill": "#DDEEFF", "hatch": ["kind": "cross", "color": "#AA0000"], "editable": true, "header": true]])
        try run("cell.border", ["table": .string(table), "cells": "r2c1:r3c2", "edges": ["left", "top"], "line": ["kind": "double", "width": "0.7mm", "color": "#FF0000"]])
        try run("object.format", ["object": .string(table), "set": ["margin": ["left": "2mm", "top": "3mm"]]])
        try run("object.format", ["object": .string(picture), "set": ["as_character": false, "wrap": "square", "flow": "left", "horizontal": ["from": "page", "align": "end", "offset": "10mm"], "vertical": ["from": "paragraph", "align": "start", "offset": "5mm"], "margin": ["left": "2mm", "bottom": "3mm"], "allow_overlap": true, "keep_in_page": false]])
        try run("object.turn", ["object": .string(picture), "flip_horizontal": true])
        try run("picture.format", ["object": .string(picture), "set": ["brightness": 20, "contrast": -10, "opacity": 80, "effect": "grayscale"]])
        try run("picture.crop", ["object": .string(picture), "left": "3mm", "top": "2mm"])
        try run("object.caption", ["object": .string(picture), "caption": ["side": "right", "gap": "5mm", "width": "40mm"]])
        try run("shape.format", ["object": .string(box), "set": ["line": ["kind": "dash", "width": "1mm", "color": "#FF0000"], "fill": "#FFEEDD", "roundness": 20]])
        try run("object.format", ["object": .string(box), "set": ["wrap": "behind_text", "horizontal": ["from": "column", "align": "center", "offset": "2mm"]]])
        try run("page.setup", ["at": "s1/p1", "set": ["width": "200mm", "height": "280mm", "landscape": true, "left": "25mm", "right": "22mm", "top": "18mm", "bottom": "17mm", "header": "9mm", "footer": "8mm", "gutter": "5mm", "binding": "facing"]])
        try run("section.format", ["at": "s1/p1", "set": ["page_start": 5, "figure_start": 3, "table_start": 2, "hide_footer": true, "hide_master_page": true, "border": "except_first", "background": "only_first", "hide_empty_lines": true, "default_tab": "30pt"]])
        try run("column.format", ["at": "s1/p1", "set": ["count": 2, "gap": "12mm", "kind": "balanced", "order": "from_right", "line": ["kind": "dash", "width": "0.5mm", "color": "#00AA00"]]])
        try run("page.number", ["at": "s1/p1", "place": ["edge": "top", "align": "outside"], "number": "roman_small", "dash": false])
        try run("page.hide", ["at": .string(body), "header": true, "border": true])
        try run("note.format", ["at": "s1/p1", "kind": "footnote", "set": ["number": "circled_digit", "prefix": "(", "suffix": "none", "superscript": true, "restart": "each_section", "start": 4, "line": ["kind": "dash", "width": "0.3mm", "color": "#0000FF"], "line_length": ["length": "60mm"], "above_line": "4mm", "below_line": "3mm", "between_notes": "2mm", "place": "across_columns", "beneath_text": true]])
        try run("note.format", ["at": "s1/p1", "kind": "endnote", "set": ["number": "roman_capital", "prefix": "[", "suffix": "]", "line": "none", "above_line": "6mm", "place": "section_end"]])
        try run("document.information", ["set": ["title": "계획", "author": "성진", "subject": "사업", "keywords": "하나, 둘", "comments": "기타", "date": "2026년 12월"]])
        try FieldTests.addFields(to: session)
        try session.select(from: "s1/p3@0", to: "s1/p3@0")
        return session
    }
}

/// 이미 정해 둔 것은 손대지 않는 한 그대로여야 한다. 새 대화상자는 `making`에 적지 않는 한 고치는 것으로 보고 시험한다.
@MainActor
struct DialogKeepTests {
    /// 새로 만들거나 고른 일을 하는 것들. 확인이 곧 그 일이라 지금 값이 없다.
    nonisolated static let making: Set<DialogID> = [.styles, .createTable, .splitCell, .insertLines, .deleteLines, .insertPicture, .headerFooter, .replace, .goTo, .characters, .clickHere, .bookmark, .hyperlink, .pasteSpecial, .password]
    nonisolated static let editing = DialogID.allCases.filter { !making.contains($0) }

    /// 지금 값을 보이고 고치는 대화상자를 어디를 고르고 여는가
    private static func places(_ id: DialogID) -> [Bench.Pick] {
        switch id {
        case .numbering: [.span("s1/p11@0", "s1/p13@2"), .text("s1/p11", 0, 2), .text("s1/p13", 0, 2), .span("s1/p14@0", "s1/p16@1"), .text("s1/p15", 0, 1), .text(Report.heading, 0, 2), .text(Report.body, 0, 2), .span(Report.body, "s1/p15@1")]
        case .table, .cellBorder: [.cells("r2c1:r3c2"), .cells("r1c1:r3c4"), .cells("r2c1")]
        case .object: [.object(Report.picture), .object(Report.box)]
        case .editClickHere: [.caret(FieldTests.click)]
        case .editBookmark: [.caret(FieldTests.mark)]
        case .editHyperlink: [.caret(FieldTests.link)]
        default: [.text(Report.body, 0, 5), .span(Report.body, "s1/p4@2")]
        }
    }

    private func bench(_ pick: Bench.Pick, plain: Bool = false) throws -> Bench {
        let own = Bench(plain ? try Report.make() : try Report.settled())
        try own.pick(pick)
        return own
    }

    private func told(_ changes: [String], _ before: [String: JSONValue], _ after: [String: JSONValue]) -> [String] { changes.map { "\($0): \(before[$0] ?? "없음") → \(after[$0] ?? "없음")" } }

    @Test("정해 둔 것이 있는 문서에서 손대지 않고 확인하면 문서도 되돌리기 기록도 그대로다", arguments: DialogKeepTests.editing)
    func untouched(id: DialogID) throws {
        for pick in Self.places(id) {
            let bench = try bench(pick)
            let before = try bench.snapshot()
            let recorded = bench.session.recorded
            bench.window.present(id)
            let dialog = try #require(bench.window.dialog)
            dialog.confirm()
            #expect(bench.window.dialog == nil, "\(id) \(pick): \(dialog.view.model.problem ?? "닫히지 않았다")")
            #expect(bench.session.recorded == recorded, "\(id) \(pick): 되돌릴 일이 생겼다")
            let after = try bench.snapshot()
            let changed = Bench.changes(before, after)
            #expect(changed.isEmpty, "\(id) \(pick): \(told(changed, before, after))")
        }
    }

    // MARK: 하나만 바꾸기

    /// 그 칸의 지금 값과 다른 값. 고칠 것이 없는 칸이면 `nil`이다.
    private func other(_ field: Field, _ scope: FormScope) -> String? {
        func step(_ now: Double?, _ range: ClosedRange<Double>, _ step: Double, _ unit: MeasureUnit) -> String {
            let now = now ?? range.lowerBound
            return Measure.text(now + step <= range.upperBound ? now + step : now - step, unit)
        }
        let now = field.isPerLanguage ? scope.value(field.path, language: "all") : scope[field.path]
        switch field.kind {
        case .length(let unit, let range, let by): return step(now?.length(in: unit), range, by, unit)
        case .number(let unit, let range, let by): return step(now?.number, range, by, unit)
        case .optionalNumber: return "7"
        case .choice(let options): return options.first { $0.value != now }?.title
        case .icons(let options, _): return options.first { $0.value != now }?.title
        case .check, .presence: return ""
        case .line: return scope[field.path + ".kind"] == "solid" ? "파선" : "실선"
        case .color: return "#123456"
        case .font: return "맑은 고딕"
        case .text: return field.path.hasSuffix("fix") ? "<" : field.path == "character" ? "◆" : field.path.hasSuffix("target") ? "https://www.example.com" : "다른 말"
        case .secret, .fact, .note, .language, .custom: return nil
        }
    }

    /// 화면에서 한 칸을 찾는 이름과 순번. 같은 이름이 여럿이면 절의 이름까지 적는다.
    private func reach(_ tab: DialogSpec.Tab, _ section: Int, _ row: Int, _ column: Int) -> (name: String, number: Int) {
        let field = tab.sections[section].rows[row][column]
        func same(_ rows: [[Field]]) -> Int { rows.joined().filter { $0.label == field.label }.count }
        let own = tab.sections[section]
        let above = same(Array(own.rows.prefix(row))) + own.rows[row].prefix(column).filter { $0.label == field.label }.count
        guard let title = own.title else { return (field.label, tab.sections.prefix(section).reduce(0) { $0 + same($1.rows) } + above) }
        return ("\(title)/\(field.label)", above)
    }

    /// 한 값을 바꾸면 엔진이 함께 바꾸는 것이 당연한 것들. 표의 크기는 줄과 칸의 합이고, 개체의 크기는 비율을 지킨다.
    private static let along: [String: [String]] = [
        "table.resize.width": ["table.resize_columns"], "table.resize.height": ["table.resize_rows"], "table.resize_columns.width": ["table.resize", "table.resize_columns"], "table.resize_rows.height": ["table.resize"],
        "object.resize.width": ["object.resize.height"], "object.resize.height": ["object.resize.width"], "field.format.guide": ["글", "필드"], "field.format.name": ["필드"], "field.format.target": ["필드"], "field.format.kind": ["필드"], "field.fill.text": ["글", "필드"],
        "page.setup.landscape": ["page.setup.width", "page.setup.height"], "object.caption.caption.side": ["object.caption.caption"], "object.caption.text": ["글"],
        // 돌리면 차지하는 네모가, 자르면 보이는 크기가 달라진다.
        "object.turn.degrees": ["object.resize"], "picture.crop.left": ["object.resize"], "picture.crop.right": ["object.resize"], "picture.crop.top": ["object.resize"], "picture.crop.bottom": ["object.resize"],
        "table.format.spacing": ["table.resize"], "table.format.padding.top": ["cell.format.padding"], "table.format.padding.bottom": ["cell.format.padding"], "table.format.padding.left": ["cell.format.padding"], "table.format.padding.right": ["cell.format.padding"], "cell.format.name": ["field.format", "필드"],
        // 수준이 섞였던 목록이 한 수준이 되면 하나로 답할 수 있게 된다.
        "list.bullet.level": ["목록"], "list.number.level": ["목록"],
        // 감추기는 보이지 않는 부호 하나로 놓인다.
        "page.hide.header": ["글"], "page.hide.footer": ["글"], "page.hide.page_number": ["글"], "page.hide.master_page": ["글"], "page.hide.border": ["글"], "page.hide.background": ["글"],
        // 문단이 다른 쪽으로 넘어가면 그 쪽에서 감춘 것을 답한다.
        "para.format.page_break_before": ["page.hide"],
    ]

    /// 그 대화상자에만 있는 칸들. 탭, 이름, 넣을 것, 순번, 바뀌어야 하는 길
    private static let customs: [DialogID: [(tab: Int, name: String, input: String, number: Int, path: String)]] = [
        .paraShape: [(0, "줄 간격", "30", 0, "para.format.line_spacing.fixed"), (0, "줄 간격 종류", "최소", 0, "para.format.line_spacing"), (0, "최소 공백", "50", 0, "para.format.condense")],
        .tabs: [(0, "탭 자리", "90", 0, "para.format.tabs.stops"), (0, "종류", "가운데", 0, "para.format.tabs.stops"), (0, "채울 모양", "실선 ――", 1, "para.format.tabs.stops")],
        .paraBorder: [(0, "선을 그을 변/위", "", 0, "para.format.border.top"), (0, "선을 그을 변/왼쪽", "", 0, "para.format.border.left")],
        .numbering: [(1, "번호 모양", "①, ㉮, ⓐ", 0, "list.number.levels"), (0, "글머리표", "별", 0, "list.bullet.character")],
        .pageSetup: [(0, "세로", "", 0, "page.setup.landscape")],
        .pageNumber: [(0, "쪽 번호의 자리", "가운데 아래", 0, "page.number.place")],
        .noteShape: [(0, "구분선/구분선 길이", "80", 0, "note.footnote.line_length")],
        .cellBorder: [(0, "선을 그을 변/오른쪽", "", 0, "cell.border.lines.right"), (0, "무늬", "가로줄", 0, "cell.format.hatch")],
        .object: [(3, "캡션의 자리", "위", 0, "object.caption.caption.side")],
    ]

    /// 섞인 것의 이름은 그 값이 바뀌었을 때만 달라져야 한다.
    private func isAllowed(_ change: String, _ allowed: [String], _ before: [String: JSONValue], _ after: [String: JSONValue]) -> Bool {
        if change.hasSuffix(" 섞임") {
            let command = String(change.dropLast(3))
            let names = { (own: [String: JSONValue]) in Set(own[change]?.array?.compactMap(\.string) ?? []) }
            return names(before).symmetricDifference(names(after)).allSatisfy { name in allowed.contains { "\(command).\(name)".hasPrefix($0) } }
        }
        return allowed.contains { change == $0 || change.hasPrefix($0 + ".") }
    }

    @Test("정해 둔 것이 있는 문서에서 하나만 바꾸면 나머지는 그대로다", arguments: DialogKeepTests.editing)
    func onlyOne(id: DialogID) throws {
        let bench = try bench(Self.places(id)[0])
        for (index, pick) in Self.places(id).enumerated() {
            try bench.pick(pick)
            // 목록이 아닌 곳에서는 고르는 것마다 새 목록을 만드는 일이다.
            if id == .numbering, index > 4 { continue }
            let before = try bench.snapshot()
            func open() throws -> (DialogController, Hand) {
                bench.window.present(id)
                let dialog = try #require(bench.window.dialog)
                return (dialog, Hand(view: dialog.view))
            }
            /// 칸 하나를 고쳐 확인하고, 바뀐 것이 그것뿐인지 본 뒤 되돌린다.
            func change(_ tab: Int, _ name: String, _ number: Int, _ new: String, _ path: String) throws {
                let recorded = bench.session.recorded
                let (dialog, hand) = try open()
                dialog.view.select(tab)
                let what = "\(id) \(index) 탭 \(tab + 1) \(name)[\(number)] ← \(new)"
                do { try hand.set(name, new, number) } catch { dialog.close(); throw error }
                dialog.confirm()
                guard bench.window.dialog == nil else {
                    Issue.record("\(what): \(dialog.view.model.problem ?? "닫히지 않았다")")
                    dialog.close()
                    return try bench.pick(pick)
                }
                try bench.pick(pick)
                let after = try bench.snapshot()
                let changed = Bench.changes(before, after)
                let others = changed.filter { !isAllowed($0, [path] + (Self.along[path] ?? []), before, after) }
                #expect(others.isEmpty, "\(what): \(told(others, before, after))")
                // 모양이 같은 새 목록은 물어 볼 수 있는 것이 같다.
                #expect(!changed.isEmpty || path == "list.number.restart", "\(what): 아무것도 바뀌지 않았다")
                #expect(bench.session.recorded != recorded, "\(what): 되돌릴 일이 없다")
                if bench.session.recorded == recorded { return }
                #expect(bench.session.undo())
                try bench.pick(pick)
                let left = Bench.changes(before, try bench.snapshot())
                #expect(left.isEmpty, "\(what): 되돌리기 한 번으로 돌아오지 않았다: \(left)")
            }
            let (first, _) = try open()
            let (spec, shownTab) = (first.view.spec, first.view.model.tab)
            var plans: [(Int, String, Int, String, String)] = []
            for (tab, page) in spec.tabs.enumerated() {
                // 세 갈래의 목록은 하나만 쓰인다. 다른 갈래의 탭은 목록을 바꾸는 일이다.
                if id == .numbering, tab != shownTab { continue }
                for (section, own) in page.sections.enumerated() {
                    for (row, fields) in own.rows.enumerated() {
                        for (column, field) in fields.enumerated() {
                            let source = field.source ?? page.source
                            // 연결할 곳은 주소와 함께여야 뜻이 있다. 둘을 함께 고치는 것은 `FieldTests`가 본다.
                            guard source != .local, field.path != "set.kind" || id != .editHyperlink else { continue }
                            let scope = first.view.model.scope(source)
                            guard let new = other(field, scope), field.enabled?(scope) ?? true else { continue }
                            var (name, number) = reach(page, section, row, column)
                            if case .icons = field.kind { (name, number) = (own.title.map { "\($0)/\(new)" } ?? new, 0) }
                            let command = switch source { case .footnotes: "note.footnote"; case .endnotes: "note.endnote"; default: source.command?.rawValue ?? "" }
                            plans.append((tab, name, number, new, command + "." + (field.path.hasPrefix("set.") ? String(field.path.dropFirst(4)) : field.path)))
                        }
                    }
                }
            }
            first.close()
            for own in plans { try change(own.0, own.1, own.2, own.3, own.4) }
            for own in Self.customs[id] ?? [] where id == .numbering ? own.tab == shownTab : index == 0 { try change(own.tab, own.name, own.number, own.input, own.path) }
        }
    }

    @Test("모양이 서로 다른 목록에서 수준만 바꾸면 말없이 기본 모양으로 만들지 않고 고르라고 한다")
    func differentLists() throws {
        let bench = try bench(.span("s1/p14@0", "s1/p16@1"))
        try bench.session.run([EngineOperation("list.bullet", ["from": "s1/p16", "to": "s1/p16", "character": "★"])])
        try bench.pick(.span("s1/p14@0", "s1/p16@1"))
        let recorded = bench.session.recorded
        bench.window.present(.numbering)
        let dialog = try #require(bench.window.dialog)
        try Hand(view: dialog.view).set("수준", "2")
        dialog.confirm()
        #expect(bench.window.dialog != nil && dialog.view.model.problem?.contains("글머리표를 골라") == true)
        #expect(bench.session.recorded == recorded)
        try Hand(view: dialog.view).set("글머리표", "검은 네모")
        dialog.confirm()
        #expect(bench.value("list.bullet", "character") == "■" && bench.value("list.bullet", "level") == 2)
    }

    @Test("이미 있는 머리말을 빈 글로 덮지 않는다")
    func existingHeader() throws {
        let bench = try bench(.caret("s1/p1@8"))
        bench.window.present(.headerFooter)
        let dialog = try #require(bench.window.dialog)
        dialog.confirm()
        #expect(bench.session.paragraphs.contains { $0.at.contains("/h") && $0.text == "사업 추진 계획" }, "머리말의 글이 사라졌다")
        #expect(bench.window.dialog != nil && dialog.view.model.problem?.contains("머리말") == true)
        // 홀수 쪽의 것은 따로 있는 머리말이라 새로 만든다.
        try Hand(view: dialog.view).set("놓일 쪽", "홀수 쪽")
        dialog.confirm()
        #expect(bench.window.dialog == nil && bench.session.paragraphs.contains { $0.at.contains("/h") && $0.text == "사업 추진 계획" })
    }
}
