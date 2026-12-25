import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 손이 닿는 곳에서 말없이 달라지던 것들: 섞인 값의 화살표, 눈금자, 손잡이, 찾기, 초점, 두 단계 키, 붙이기
@MainActor
struct HandsTests {
    private func open(_ pick: Bench.Pick = .caret("s1/p3@0"), inspector: Bool = false) throws -> Bench {
        let own = Bench(try Report.make(), view: ViewOptions(inspector: inspector))
        own.resize(CGSize(width: 1240, height: 900))
        try own.pick(pick)
        return own
    }

    private func press(_ selector: Selector, in field: NumberField) { _ = field.control(field.input, textView: NSTextView(), doCommandBy: selector) }
    private let up = #selector(NSResponder.moveUp(_:))
    private let down = #selector(NSResponder.moveDown(_:))

    private func values(_ bench: Bench, _ command: String, _ path: String, _ places: [String]) throws -> [JSONValue?] {
        try places.map { at in
            try bench.pick(.text(at, 0, 2))
            return bench.value(command, path)
        }
    }

    // MARK: 섞인 값

    /// 칸, 명령, 문단마다의 처음 값, 위쪽 화살표를 한 번 누른 뒤의 값
    nonisolated static let arrows: [(name: String, path: String, before: [JSONValue], after: [JSONValue])] = [
        ("장평", "char.format|ratio", [90, 110], [91, 111]), ("자간", "char.format|spacing", [-5, 3], [-4, 4]), ("글자 크기", "char.format|size", ["20pt", "12pt"], ["21pt", "13pt"]),
        ("왼쪽 여백", "para.format|margin_left", ["10pt", "30pt"], ["15pt", "35pt"]), ("오른쪽 여백", "para.format|margin_right", ["0pt", "20pt"], ["5pt", "25pt"]),
        ("첫 줄 들여쓰기. 음수면 내어쓰기", "para.format|indent", ["-10pt", "20pt"], ["-5pt", "25pt"]), ("줄 간격", "para.format|line_spacing", [["percent": 130], ["percent": 200]], [["percent": 140], ["percent": 210]]),
        // 엔진에 더하는 명령이 없는 것은 보통의 값에서 시작한다.
        ("글자 위치", "char.format|offset", [-20, 10], [5, 5]), ("상대 크기", "char.format|relative_size", [80, 120], [105, 105]), ("문단 위 간격", "para.format|space_before", ["3pt", "9pt"], ["1pt", "1pt"]),
    ]

    @Test("값이 섞인 칸에서 화살표를 누르면 저마다의 지금 값에서 한 걸음이다", arguments: HandsTests.arrows.indices)
    func mixedArrows(index: Int) throws {
        let own = Self.arrows[index]
        let bench = try open(inspector: true)
        let parts = own.path.split(separator: "|").map(String.init)
        let (command, key) = (parts[0], parts[1])
        for (at, value) in zip(["s1/p3", "s1/p5"], own.before) { try bench.session.run([EngineOperation(command, ["from": .string(at), "to": .string(at), "set": .object([key: value])])]) }
        try bench.pick(.span("s1/p3@0", "s1/p5@5"))
        bench.window.workspace.inspector.select(command == "char.format" ? 0 : 1)
        bench.window.refreshNow()
        let field = try #require(bench.window.workspace.inspector.descendants(NumberField.self).first { $0.input.accessibilityLabel() == own.name })
        #expect(field.value == nil && field.input.stringValue == "", "섞였으면 비어 있다")
        press(up, in: field)
        let path = "set.\(key)" + (["ratio", "spacing", "offset", "relative_size"].contains(key) ? ".hangul" : "")
        #expect(try values(bench, command, path, ["s1/p3", "s1/p5"]) == own.after)
    }

    @Test("한 문단 안에서 언어마다 장평이 달라도 화살표는 저마다의 값을 옮긴다")
    func arrowsPerLanguage() throws {
        let bench = try open(.text(Report.body, 0, 5), inspector: true)
        bench.window.run(EngineCall(.charFormat, with: ["set": ["ratio": ["latin": 80]]]))
        bench.window.refreshNow()
        let field = try #require(bench.window.workspace.inspector.descendants(NumberField.self).first { $0.input.accessibilityLabel() == "장평" })
        press(down, in: field)
        #expect(bench.value("char.format", "set.ratio.hangul") == 99 && bench.value("char.format", "set.ratio.latin") == 79)
        // 같은 칸을 이어 눌러도 그렇고, 친 수는 모두에 넣는다.
        bench.window.refreshNow()
        press(down, in: field)
        #expect(bench.value("char.format", "set.ratio.latin") == 78)
        field.input.stringValue = "120"
        press(up, in: field)
        #expect(bench.value("char.format", "set.ratio.hangul") == 121 && bench.value("char.format", "set.ratio.latin") == 121)
    }

    @Test("표에 들어가면 마지막 장이 표가 되고, 셀의 크기와 안 여백과 세로 정렬을 바로 고친다. 보던 장은 그대로다")
    func tablePanel() throws {
        let bench = try open(inspector: true)
        let panel = bench.window.workspace.inspector
        let strip = try #require(panel.descendants(TabStrip.self).first)
        let names = { (strip.accessibilityChildren() ?? []).compactMap { ($0 as? NSAccessibilityElement)?.accessibilityLabel() } }
        #expect(names() == ["글자", "문단", "쪽", "개체"] && strip.accessibilityLabel() == "속성")
        try bench.pick(.cells("r2c2:r3c2"))
        #expect(names() == ["글자", "문단", "쪽", "표"] && strip.selected == 0)
        panel.select(3)
        func field(_ name: String) throws -> NumberField { try #require(panel.descendants(NumberField.self).first { $0.input.accessibilityLabel() == name }) }
        func type(_ name: String, _ text: String) throws {
            let own = try field(name)
            own.input.stringValue = text
            own.controlTextDidEndEditing(Notification(name: NSControl.textDidEndEditingNotification))
            bench.window.refreshNow()
        }
        let width = try field("셀 너비")
        try type("셀 너비", "30")
        #expect(bench.value("table.resize_columns", "width")?.length(in: .millimeter).map { abs($0 - 30) < 0.05 } == true)
        #expect(try field("셀 너비") === width, "값을 고쳐도 칸을 다시 만들지 않아야 초점이 남는다")
        try type("셀 높이", "15")
        #expect(bench.value("table.resize_rows", "height")?.length(in: .millimeter).map { abs($0 - 15) < 0.05 } == true)
        // 칸이 따로 정하지 않았으면 표의 안 여백을 보이고, 한 변을 고치면 나머지는 그 값을 지킨다.
        #expect(bench.value("cell.format", "set.padding") == "none")
        let table = try #require(bench.value("table.format", "set.padding.right")?.length(in: .millimeter))
        #expect(try field("셀 안 여백 오른쪽").value.map { abs($0 - table) < 0.01 } == true)
        try type("셀 안 여백 왼쪽", "4")
        #expect(bench.value("cell.format", "set.padding.left")?.length(in: .millimeter).map { abs($0 - 4) < 0.05 } == true)
        #expect(bench.value("cell.format", "set.padding.right") == bench.value("table.format", "set.padding.right"))
        let align = try #require(panel.descendants(IconPicker.self).first)
        #expect(align.value == bench.value("cell.format", "set.vertical_alignment")?.string)
        try #require(align.descendants(ToolButton.self).first { $0.toolTip == "아래" }).accessibilityPerformPress()
        bench.window.refreshNow()
        #expect(bench.value("cell.format", "set.vertical_alignment") == "bottom" && align.value == "bottom")
        // 그림을 고르면 다시 개체다.
        try bench.pick(.object(Report.picture))
        #expect(names() == ["글자", "문단", "쪽", "개체"] && panel.descendants(NumberField.self).isEmpty)
    }

    @Test("패널에 치던 값은 단추를 누르기 전에 그 칸에 들어가고, 섞인 값은 비어 보이며 화살표로 저마다 옮긴다")
    func tablePanelEdges() throws {
        let bench = try open(.caret("\(Report.table)/r2c2/p1"), inspector: true)
        let panel = bench.window.workspace.inspector
        panel.select(3)
        func field(_ name: String) throws -> NumberField { try #require(panel.descendants(NumberField.self).first { $0.input.accessibilityLabel() == name }) }
        func height(_ row: Int) throws -> Double {
            try bench.pick(.cells("r\(row)c1:r\(row)c1"))
            return try #require(bench.value("table.resize_rows", "height")?.length(in: .millimeter))
        }
        // 치다가 Return 없이 줄을 더한다.
        let own = try field("셀 높이")
        bench.window.window?.makeFirstResponder(own.input)
        own.input.currentEditor()?.string = "30"
        bench.window.perform("table.insert.below")
        // 새 줄은 기준이 된 줄의 높이를 따른다. 그 아래에 있던 줄은 그대로다.
        let (second, last) = (try height(2), try height(4))
        #expect(abs(second - 30) < 0.05 && last < 10, "\(second) \(last)")
        // 다른 장을 눌러도 받는다.
        try bench.pick(.caret("\(Report.table)/r1c1/p1"))
        let other = try field("셀 높이")
        bench.window.window?.makeFirstResponder(other.input)
        other.input.currentEditor()?.string = "20"
        panel.select(0)
        #expect(try abs(height(1) - 20) < 0.05)
        // 너비가 다른 두 칸에서 화살표를 누르면 저마다 1mm다.
        panel.select(3)
        try bench.session.run([EngineOperation("table.resize_columns", ["table": .string(Report.table), "from": 1, "width": "50mm"])])
        try bench.pick(.cells("r2c1:r2c2"))
        func widths() throws -> [Double] {
            let own = try #require(bench.session.geometry(ofPage: 0)?.tables.first { $0.table == Report.table })
            return zip(own.columns.dropFirst(), own.columns).map { ($0.at - $1.at) / 72 * 25.4 }
        }
        let before = try widths()
        #expect(try field("셀 너비").value == nil)
        press(up, in: try field("셀 너비"))
        let after = try widths()
        #expect(zip(after, before).prefix(2).allSatisfy { abs($0 - $1 - 1) < 0.05 }, "\(before) → \(after)")
        // 안 여백이 서로 다르면 표의 값을 지금 값처럼 보이지 않는다.
        try bench.session.run([EngineOperation("cell.format", ["table": .string(Report.table), "cells": "r2c1", "set": ["padding": ["left": "9mm"]]])])
        try bench.pick(.cells("r2c1:r2c2"))
        #expect(try field("셀 안 여백 왼쪽").value == nil)
        try bench.pick(.cells("r3c1:r3c2"))
        #expect(try field("셀 안 여백 왼쪽").value != nil)
    }

    @Test("합친 칸의 너비는 그 칸의 너비고, 패널과 창에서 고친 만큼 된다")
    func mergedCellWidth() throws {
        let bench = try open(.caret("s1/p3@0"), inspector: true)
        try bench.session.run([EngineOperation("cell.merge", ["table": .string(Report.table), "cells": "r1c1:r1c3"])])
        try bench.pick(.caret("\(Report.table)/r1c1/p1"))
        let panel = bench.window.workspace.inspector
        panel.select(3)
        func shown() throws -> Double {
            let own = try #require(bench.session.geometry(ofPage: 0)?.tables.first { $0.table == Report.table })
            return (own.columns[3].at - own.columns[0].at) / 72 * 25.4
        }
        let field = try #require(panel.descendants(NumberField.self).first { $0.input.accessibilityLabel() == "셀 너비" })
        let (told, real) = (try #require(field.value), try shown())
        #expect(abs(told - real) < 0.05)
        field.input.stringValue = "90"
        field.controlTextDidEndEditing(Notification(name: NSControl.textDidEndEditingNotification))
        #expect(try abs(shown() - 90) < 0.05)
        bench.window.refreshNow()
        bench.window.present(.table)
        let dialog = try #require(bench.window.dialog)
        dialog.view.select(1)
        let hand = Hand(view: dialog.view)
        #expect(hand.shown("너비") == "90 mm")
        try hand.set("너비", "60")
        dialog.confirm()
        let last = try shown()
        #expect(abs(last - 60) < 0.05, "\(last)")
    }

    /// 이 Mac에 무엇이 깔렸는지와 상관없이 늘 없는 글꼴을 쓴다.
    @Test("이 Mac에 없는 글꼴은 글꼴 칸과 상태줄에서 드러나고, 누르면 그 글꼴로 쓴 첫 글로 간다. 없으면 아무것도 보이지 않는다")
    func missingFonts() throws {
        let bench = try open(.caret("s1/p1@0"))
        let session = bench.session
        // 처음에는 모두 이 Mac에 있는 글꼴이다.
        try session.run([EngineOperation("char.format", ["from": "s1/p1", "to": .string(try #require(session.paragraphs.last { $0.at.split(separator: "/").count == 2 }).at), "set": ["font": "Apple SD Gothic Neo"]])])
        try bench.pick(.caret("s1/p3@1"))
        let field = try #require(bench.window.workspace.ribbon.descendants(FontField.self).first)
        #expect(field.text == "Apple SD Gothic Neo" && field.substitute == nil)
        try session.run([EngineOperation("char.format", ["from": "s1/p3@2", "to": "s1/p3@5", "set": ["font": "없는 글꼴"]])])
        bench.page.refresh(contentChanged: true)
        bench.window.readFonts()
        try bench.pick(.caret("s1/p3@4"))
        #expect(field.text == "없는 글꼴" && field.substitute != nil && field.toolTip?.contains("이 Mac에 없는 글꼴입니다") == true)
        #expect((field.accessibilityValue() as? String)?.contains("이 Mac에 없는") == true)
        let count = bench.window.state.missingFonts.count
        #expect(bench.window.workspace.status.descendants(ToolButton.self).contains { $0.title == "대체 글꼴 \(count)" })
        try bench.pick(.caret("s1/p1@0"))
        var menus: [NSMenu] = []
        let popUp = DocumentWindowController.popUp
        defer { DocumentWindowController.popUp = popUp }
        DocumentWindowController.popUp = { menu, _, _ in menus.append(menu) }
        bench.window.perform("tools.missing-fonts")
        let menu = try #require(menus.first)
        let index = try #require(menu.items.firstIndex { $0.title.hasPrefix("없는 글꼴 → ") })
        #expect(menu.items.contains { $0.title == "줄과 쪽은 원래 글꼴의 폭으로 나눕니다" })
        menu.performActionForItem(at: index)
        #expect(session.place?.from == "s1/p3@2" && session.place?.to == "s1/p3@5")
        // 모두 있으면 말할 것이 없다.
        let plain = Bench(try EngineSession(newDocument: "hwpx"))
        plain.resize(CGSize(width: 1240, height: 760))
        try plain.session.run([EngineOperation("text.insert", ["at": "s1/p1", "text": "글"])])
        try plain.session.run([EngineOperation("char.format", ["from": "s1/p1", "to": "s1/p1", "set": ["font": "Apple SD Gothic Neo"]])])
        plain.page.refresh(contentChanged: true)
        plain.window.readFonts()
        plain.window.refreshNow()
        #expect(!plain.window.workspace.status.descendants(ToolButton.self).contains { $0.title.hasPrefix("대체 글꼴") })
        #expect(CommandTable["tools.missing-fonts"].unavailable(in: plain.window.state) != nil)
    }

    @Test("언어마다 글꼴이 다르면 도구와 글자 모양 창이 똑같이 한글 글꼴과 '외'로 말한다")
    func fontsPerLanguage() throws {
        let bench = try open(.text("s1/p3", 0, 5), inspector: true)
        try bench.session.run([EngineOperation("char.format", ["from": "s1/p3@0", "to": "s1/p3@5", "set": ["font": ["hangul": "휴먼명조", "latin": "Times New Roman"]]])])
        try bench.pick(.text("s1/p3", 0, 5))
        let field = try #require(bench.window.workspace.inspector.descendants(FontField.self).first)
        #expect(field.text == "휴먼명조 외")
        bench.window.present(.charShape)
        let dialog = try #require(bench.window.dialog)
        #expect(dialog.view.form.descendants(FontField.self).first?.text == "휴먼명조 외")
        dialog.close()
    }

    @Test("쪽 장의 여백을 바로 고치고, 엔진이 거절한 값은 남기지 않는다")
    func pageMargins() throws {
        let bench = try open(inspector: true)
        let panel = bench.window.workspace.inspector
        panel.select(2)
        let field = try #require(panel.descendants(NumberField.self).first { $0.input.accessibilityLabel() == "왼쪽 여백" })
        let before = try #require(field.value)
        func type(_ text: String) {
            field.input.stringValue = text
            field.controlTextDidEndEditing(Notification(name: NSControl.textDidEndEditingNotification))
            bench.window.refreshNow()
        }
        type("25")
        #expect(bench.value("page.setup", "set.left")?.length(in: .millimeter).map { abs($0 - 25) < 0.05 } == true && before != 25)
        type("400")
        #expect(bench.value("page.setup", "set.left")?.length(in: .millimeter).map { abs($0 - 25) < 0.05 } == true)
        #expect(field.input.stringValue == "25 mm")
        #expect(bench.session.undo())
        bench.window.refreshNow()
        #expect(field.value == before)
    }

    @Test("대화상자의 섞인 칸은 보통의 값에서 시작한다", arguments: [(DialogID.charShape, "장평", "101%"), (.charShape, "자간", "1%"), (.charShape, "크기", "11 pt"), (.paraShape, "첫 줄", "5 pt"), (.paraShape, "왼쪽", "5 pt"), (.paraShape, "줄 간격", "170%")])
    func mixedArrowsInDialog(id: DialogID, name: String, expected: String) throws {
        let bench = try open()
        try bench.session.run([
            EngineOperation("char.format", ["from": "s1/p3", "to": "s1/p3", "set": ["ratio": 90, "spacing": -5, "size": "20pt"]]),
            EngineOperation("para.format", ["from": "s1/p3", "to": "s1/p3", "set": ["indent": "20pt", "margin_left": "30pt", "line_spacing": ["percent": 130]]]),
        ])
        try bench.pick(.span("s1/p3@0", "s1/p5@5"))
        bench.window.present(id)
        let dialog = try #require(bench.window.dialog)
        let field = try #require(dialog.view.form.descendants(NumberField.self).first { !$0.isHiddenOrHasHiddenAncestor && $0.input.accessibilityLabel() == name })
        #expect(field.input.stringValue == "")
        press(up, in: field)
        #expect(field.input.stringValue == expected)
        dialog.close()
    }

    @Test("눈금자의 왼쪽 여백을 끌어도 서로 다른 첫 줄 들여쓰기는 저마다 제자리다")
    func rulerKeepsIndents() throws {
        let bench = try open()
        for (at, indent) in [("s1/p3", "10pt"), ("s1/p5", "30pt")] { try bench.session.run([EngineOperation("para.format", ["from": .string(at), "to": .string(at), "set": ["indent": .string(indent), "margin_left": "20pt"]])]) }
        try bench.pick(.span("s1/p3@0", "s1/p5@5"))
        try bench.session.run([EngineOperation("para.format", ["from": "s1/p4", "to": "s1/p4", "set": ["indent": "0pt", "margin_left": "20pt"]])])
        try bench.pick(.span("s1/p3@0", "s1/p5@5"))
        let ruler = bench.window.workspace.ruler
        ruler.follow(pageLeft: 100, zoom: 1)
        // 왼쪽 여백 30mm = 85.04pt에 문단의 20pt를 더한 자리를 본문에서 10mm(28.35pt) 떨어진 곳으로
        for (type, x) in [(NSEvent.EventType.leftMouseDown, 205.04), (.leftMouseDragged, 213.4), (.leftMouseUp, 213.4)] {
            let event = try #require(NSEvent.mouseEvent(with: type, location: ruler.convert(CGPoint(x: x, y: 18), to: nil), modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
            switch type { case .leftMouseDown: ruler.mouseDown(with: event); case .leftMouseDragged: ruler.mouseDragged(with: event); default: ruler.mouseUp(with: event) }
        }
        #expect(try values(bench, "para.format", "set.margin_left", ["s1/p3", "s1/p5"]) == ["28.35pt", "28.35pt"])
        // 첫 줄은 본문에서 30pt와 50pt 떨어진 채다: 30 - 28.35, 50 - 28.35
        #expect(try values(bench, "para.format", "set.indent", ["s1/p3", "s1/p5"]) == ["1.65pt", "21.65pt"])
    }

    // MARK: 손잡이

    private func event(_ type: NSEvent.EventType, _ point: CGPoint, page: Int, clicks: Int = 1, _ modifiers: NSEvent.ModifierFlags = [], in bench: Bench) throws -> NSEvent {
        let view = bench.page
        let place = view.viewRect(PagePlace(page: page, rect: CGRect(origin: point, size: .zero))).origin
        return try #require(NSEvent.mouseEvent(with: type, location: view.convert(place, to: nil), modifierFlags: modifiers, timestamp: 0, windowNumber: bench.window.window?.windowNumber ?? 0, context: nil, eventNumber: 0, clickCount: clicks, pressure: 1))
    }

    private func object(_ bench: Bench, where fits: (PageGeometry.Object) -> Bool) throws -> (page: Int, address: String, rect: CGRect) {
        for page in 0..<bench.session.pageCount { if let own = bench.session.geometry(ofPage: page)?.objects.first(where: fits) { return (page, own.object, own.rect) } }
        throw EngineError(reason: "개체가 없다")
    }
    private func object(_ kind: String, _ bench: Bench) throws -> (page: Int, address: String, rect: CGRect) { try object(bench) { $0.kind == kind } }

    /// 끌고 놓는다. 놓기 직전에 보이던 네모를 준다.
    private func drag(_ page: Int, _ from: CGPoint, by: CGSize, _ modifiers: NSEvent.ModifierFlags = [], in bench: Bench) throws -> CGRect? {
        let to = CGPoint(x: from.x + by.width, y: from.y + by.height)
        bench.page.mouseDown(with: try event(.leftMouseDown, from, page: page, modifiers, in: bench))
        bench.page.mouseDragged(with: try event(.leftMouseDragged, to, page: page, modifiers, in: bench))
        let shown = bench.page.handles.preview
        bench.page.mouseUp(with: try event(.leftMouseUp, to, page: page, modifiers, in: bench))
        bench.window.refreshNow()
        return shown
    }

    @Test("가로와 세로 직선은 길이를 바꿔도 기울지 않고, 비스듬히 끌면 끈 만큼 기운다", arguments: [("40mm", "0mm"), ("0mm", "40mm")])
    func straightLine(width: String, height: String) throws {
        let bench = try open(.caret("s1/p13@4"))
        bench.window.run(EngineCall(.shapeInsert, with: ["kind": "line", "width": .string(width), "height": .string(height), "as_character": false]))
        let isFlat = height == "0mm"
        let line = try object("line", bench)
        try bench.pick(.object(line.address))
        let (thin, long) = isFlat ? ("height", "width") : ("width", "height")
        #expect(bench.value("object.resize", thin) == "0pt")
        let end = CGPoint(x: line.rect.maxX, y: line.rect.maxY)
        // 손이 조금 떨려도 곧다.
        let shown = try drag(line.page, end, by: isFlat ? CGSize(width: 30, height: 1) : CGSize(width: 1, height: 30), in: bench)
        #expect(bench.value("object.resize", thin) == "0pt", "기울어졌다")
        // 40mm = 113.39pt
        #expect(abs((bench.value("object.resize", long)?.length(in: .point) ?? 0) - 143.39) < 0.1)
        let after = try object("line", bench).rect
        #expect(shown.map { abs($0.width - after.width) < 0.1 && abs($0.height - after.height) < 0.1 } == true)
        // ⇧와 화살표도 그쪽만 바꾼다.
        bench.page.doCommand(by: isFlat ? #selector(NSResponder.moveRightAndModifySelection(_:)) : #selector(NSResponder.moveDownAndModifySelection(_:)))
        #expect(bench.value("object.resize", thin) == "0pt")
        #expect(abs((bench.value("object.resize", long)?.length(in: .point) ?? 0) - 146.22) < 0.1)
        let now = try object("line", bench)
        _ = try drag(now.page, CGPoint(x: now.rect.maxX, y: now.rect.maxY), by: CGSize(width: 20, height: 20), in: bench)
        #expect(abs((bench.value("object.resize", thin)?.length(in: .point) ?? 0) - 20) < 0.1)
    }

    @Test("얇은 도형의 옆을 끌어도 두께는 그대로다")
    func thinShape() throws {
        let bench = try open(.caret("s1/p13@4"))
        bench.window.run(EngineCall(.shapeInsert, with: ["kind": "rectangle", "width": "40mm", "height": "2pt", "as_character": false]))
        let own = try object(bench) { $0.kind == "rectangle" && $0.object != Report.box }
        try bench.pick(.object(own.address))
        _ = try drag(own.page, CGPoint(x: own.rect.maxX, y: own.rect.maxY), by: CGSize(width: 30, height: 0), [.shift], in: bench)
        #expect(bench.value("object.resize", "height") == "2pt")
        #expect(abs((bench.value("object.resize", "width")?.length(in: .point) ?? 0) - 143.39) < 0.1)
    }

    @Test("어느 손잡이를 끌어도 맞은편이 제자리고, 놓은 자리가 미리 보인 자리다", arguments: ["start", "center", "end"], [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1)])
    func handles(align: String, knob: (Int, Int)) throws {
        let bench = try open()
        try bench.session.run([EngineOperation("object.format", ["object": .string(Report.box), "set": ["wrap": "in_front_of_text", "horizontal": ["from": "page", "align": .string(align), "offset": "20pt"], "vertical": ["from": "page", "align": .string(align), "offset": "30pt"]]])])
        try bench.pick(.object(Report.box))
        func now() throws -> (page: Int, address: String, rect: CGRect) { try object(bench) { $0.object == Report.box } }
        let (page, _, rect) = try now()
        let grip = CGPoint(x: rect.midX + CGFloat(knob.0) * rect.width / 2, y: rect.midY + CGFloat(knob.1) * rect.height / 2)
        // ⇧를 누르면 비율을 풀어, 두 변이 끈 만큼 바뀐다. 바깥으로 24, 12만큼 끈다.
        let shown = try drag(page, grip, by: CGSize(width: CGFloat(knob.0) * 24, height: CGFloat(knob.1) * 12), [.shift], in: bench)
        let expected = CGRect(
            x: rect.minX - (knob.0 < 0 ? 24 : 0), y: rect.minY - (knob.1 < 0 ? 12 : 0), width: rect.width + (knob.0 == 0 ? 0 : 24), height: rect.height + (knob.1 == 0 ? 0 : 12)
        )
        func near(_ own: CGRect) -> Bool { abs(own.minX - expected.minX) < 0.1 && abs(own.minY - expected.minY) < 0.1 && abs(own.width - expected.width) < 0.1 && abs(own.height - expected.height) < 0.1 }
        #expect(shown.map(near) == true, "미리 보인 것: \(String(describing: shown)) ≠ \(expected)")
        let after = try now()
        #expect(near(after.rect) && after.page == page, "놓은 뒤: \(after.rect) ≠ \(expected)")
        #expect(bench.session.undo())
        #expect(try now().rect == rect, "되돌리기 한 번이다")
    }

    @Test("글자처럼 취급하는 그림은 글 안의 제자리에서 커지고, 미리 보이는 것도 그렇다", arguments: ["left", "center", "right"])
    func inlineHandles(alignment: String) throws {
        let bench = try open()
        try bench.session.run([EngineOperation("para.format", ["from": "s1/p10", "to": "s1/p10", "set": ["alignment": .string(alignment)]])])
        try bench.pick(.object(Report.picture))
        let own = try object("picture", bench)
        let shown = try #require(try drag(own.page, CGPoint(x: own.rect.minX, y: own.rect.midY), by: CGSize(width: -40, height: 0), in: bench))
        let after = try object("picture", bench).rect
        #expect(abs(after.width - own.rect.width - 40) < 0.1)
        #expect(abs(shown.minX - after.minX) < 0.5 && abs(shown.width - after.width) < 0.5, "\(shown) ≠ \(after)")
    }

    // MARK: 찾기

    @Test("⌘G는 고친 자리에서 이어 가고, 처음 찾을 때도 커서 뒤의 것이다")
    func findNextAfterEditing() throws {
        let bench = try open(.caret("s1/p5@0"))
        let find = bench.window.workspace.sidebar.find
        bench.window.perform("edit.find")
        find.start(with: "문서")
        let all = find.matches.map(\.from)
        #expect(all.count == 4)
        bench.window.perform("edit.find.next")
        let second = try #require(bench.session.place)
        #expect(second.from == all.first { $0 > "s1/p5" }, "커서 뒤의 첫 것이다")
        // 찾은 것을 고쳐 친다. 남은 것은 셋이고, 다음은 고친 자리의 뒤다.
        bench.page.insertText("글월", replacementRange: NSRange(location: NSNotFound, length: 0))
        bench.window.perform("edit.find.next")
        let index = try #require(all.firstIndex(of: second.from))
        #expect(bench.session.place?.from == all[(index + 1) % all.count], "\(all) \(String(describing: bench.session.place?.from))")
        bench.window.perform("edit.find.previous")
        #expect(bench.session.place?.from == all[(index + all.count - 1) % all.count], "앞의 것도 지금 자리에서 센다")
    }

    /// 사이드바의 찾기와, 거기서 치고 누르는 손
    private func replacing(_ bench: Bench) throws -> (pane: FindPane, type: (TextBox, String) -> Void, press: (String) throws -> Void, says: () -> [String]) {
        // 찾을 말은 창끼리 나눈다. 나란히 도는 다른 시험에서 찾던 말이 넘어오지 않게 한다.
        FindPane.shared = NSPasteboard.withUniqueName()
        bench.window.perform("edit.replace")
        let pane = bench.window.workspace.sidebar.find
        let type = { (box: TextBox, text: String) in
            box.text = text
            box.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification))
        }
        let press = { (title: String) in try #require(pane.descendants(PushButton.self).first { $0.title == title && $0.isEnabled }, "\(title) 단추가 없다").press() }
        return (pane, type, press, { pane.descendants(Label.self).filter { !$0.isHiddenOrHasHiddenAncestor }.map(\.stringValue) })
    }

    @Test("찾아 바꾸기는 본문을 가리지 않고 사이드바에서 한다: 하나씩, 모두, 지우기, 고른 곳에서만")
    func replaceInSidebar() throws {
        let bench = try open(.caret("s1/p1@0"))
        let every = { bench.session.paragraphs.map(\.text).joined(separator: "\n") }
        let count = every().components(separatedBy: "문서").count - 1
        let (pane, type, press, says) = try replacing(bench)
        #expect(bench.window.dialog == nil && pane.isReplacing && bench.window.workspace.sidebar.pane == .find)
        #expect(!pane.descendants(PushButton.self).contains { $0.isEnabled }, "찾을 말이 없으면 바꿀 것도 없다")
        type(pane.box, "문서")
        #expect(pane.descendants(PushButton.self).map(\.title) == ["지우고 다음", "모두 지우기"])
        type(pane.replacementBox, "글월")
        // Return은 다음 찾기다. 문서를 바꾸는 단추에는 키가 없다.
        let before = every()
        for box in [pane.box, pane.replacementBox] {
            #expect(box.control(box.input, textView: NSTextView(), doCommandBy: #selector(NSResponder.insertNewline(_:))))
            #expect((bench.session.paragraphText as NSString).substring(with: bench.session.paragraphSelection) == "문서")
        }
        #expect(every() == before && pane.descendants(PushButton.self).allSatisfy { $0.keyEquivalent.isEmpty })
        try press("바꾸고 다음")
        #expect(every().components(separatedBy: "글월").count - 1 == 1)
        #expect((bench.session.paragraphText as NSString).substring(with: bench.session.paragraphSelection) == "문서", "다음 것이 골라져 있다")
        try press("모두 바꾸기")
        #expect(says().contains("\(count - 1)곳을 바꿨습니다") && !every().contains("문서"))
        #expect(bench.session.undo() && every().components(separatedBy: "문서").count - 1 == count - 1, "모두 바꾸기는 되돌리기 한 번이다")
        bench.window.refreshNow()
        // 고른 곳에서만은 그 안만 바꾸고, 하나씩은 까닭을 말한다.
        let target = try #require(bench.session.paragraphs.first { $0.text.contains("문서") }).at
        try bench.pick(.span("\(target)@0", "\(target)@\(bench.session.paragraphs.first { $0.at == target }!.text.utf16.count)"))
        let inside = bench.session.paragraphs.first { $0.at == target }!.text.components(separatedBy: "문서").count - 1
        try #require(pane.descendants(CheckBox.self).first { $0.title == "고른 곳에서만" }).press()
        try press("바꾸고 다음")
        #expect(says().contains { $0.contains("모두 바꾸기에 쓰입니다") })
        try bench.pick(.span("\(target)@0", "\(target)@\(bench.session.paragraphs.first { $0.at == target }!.text.utf16.count)"))
        try press("모두 바꾸기")
        #expect(says().contains("\(inside)곳을 바꿨습니다") && every().contains("문서"))
        type(pane.box, "글월")
        #expect(!says().contains { $0.contains("바꿨습니다") }, "찾을 말을 고치면 앞의 결과는 지운다")
    }

    @Test("바꿀 말이 찾을 말을 품어도 '바꾸고 다음'은 제자리에서 늘어나지 않고, 되돌리면 한 일의 말을 거둔다. 셀 블록에서도 그 안만 바꾼다")
    func replaceEdges() throws {
        let bench = try open(.caret("s1/p1@0"))
        let every = { bench.session.paragraphs.map(\.text).joined(separator: "\n") }
        let count = every().components(separatedBy: "문서").count - 1
        // 찾기만 열면 바꾸기는 접혀 있다.
        bench.window.perform("edit.find")
        #expect(bench.window.workspace.sidebar.find.replacementBox.isHiddenOrHasHiddenAncestor)
        let (pane, type, press, says) = try replacing(bench)
        #expect(!pane.replacementBox.isHiddenOrHasHiddenAncestor)
        type(pane.box, "문서")
        type(pane.replacementBox, "문서들")
        pane.step(1)
        for _ in 0..<count { try press("바꾸고 다음") }
        #expect(every().components(separatedBy: "문서들").count - 1 == count && !every().contains("들들"))
        type(pane.box, "문서들")
        type(pane.replacementBox, "글")
        try press("모두 바꾸기")
        #expect(says().contains("\(count)곳을 바꿨습니다"))
        bench.page.undo(nil)
        bench.window.refreshNow()
        pane.search()
        #expect(!says().contains { $0.contains("바꿨습니다") })
        // 셀 블록
        try bench.session.run([EngineOperation("text.insert", ["at": .string("\(Report.table)/r2c3/p1"), "text": "문서들"]), EngineOperation("text.insert", ["at": .string("\(Report.table)/r3c4/p1"), "text": "문서들"])])
        try bench.pick(.cells("r1c1:r2c4"))
        try #require(pane.descendants(CheckBox.self).first { $0.title == "고른 곳에서만" }).press()
        try press("모두 바꾸기")
        #expect(says().contains("1곳을 바꿨습니다"), "\(says())")
        #expect(bench.session.paragraphs.first { $0.at == "\(Report.table)/r3c4/p1" }?.text == "문서들")
    }

    @Test("본문에서 조합 중에 바꾸거나 맞춤법을 찾아도, 이어 치는 글자가 찾은 말을 덮지 않는다")
    func composingWhileFinding() throws {
        let nowhere = NSRange(location: NSNotFound, length: 0)
        let bench = try open(.caret("s1/p3@0"))
        let (pane, type, press, _) = try replacing(bench)
        type(pane.box, "문서")
        type(pane.replacementBox, "글월")
        bench.window.window?.makeFirstResponder(bench.page)
        bench.page.setMarkedText("한", selectedRange: NSRange(location: 1, length: 0), replacementRange: nowhere)
        try press("바꾸고 다음")
        #expect(!bench.page.hasMarkedText() && bench.session.paragraphs.contains { $0.text.hasPrefix("한우리") })
        // 끊어 찾는 동안 조합을 시작한다.
        let lines = (1...200).map { $0 == 180 ? "라마바" : "\($0)번째 문단" }.joined(separator: "\n")
        try bench.session.run([EngineOperation("text.insert", ["at": "s1/p3", "text": .string("\n" + lines)])])
        let checker = Words("라마바")
        checker.pause = 0.002
        bench.page.spelling.checker = checker
        try bench.pick(.caret("s1/p3@0"))
        bench.window.perform("tools.spelling.next")
        bench.page.setMarkedText("글", selectedRange: NSRange(location: 1, length: 0), replacementRange: nowhere)
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 1))
        #expect(bench.page.hasMarkedText() && bench.session.place?.from.hasPrefix("s1/p3@") == true, "\(String(describing: bench.session.place))")
        bench.page.finishComposing()
        // 칸을 고른 채로도 그 칸부터 찾는다.
        checker.pause = 0
        try bench.session.run([EngineOperation("text.insert", ["at": .string("s1/p1"), "text": " 라마바"])])
        try bench.pick(.caret("s1/p1@0"))
        #expect(bench.page.spelling.mistakeHere(in: bench.page) == nil)
    }

    @Test("칸에 치던 수는 모양 복사와 저장에 들어가고, 되돌리기는 그 칸의 글을 되돌린다")
    func typedValues() throws {
        let bench = try open(.text("s1/p3", 0, 5), inspector: true)
        let field = try #require(bench.window.workspace.inspector.descendants(NumberField.self).first { $0.input.accessibilityLabel() == "글자 크기" })
        func type(_ text: String) {
            bench.window.window?.makeFirstResponder(field.input)
            (field.input.currentEditor() as? NSTextView)?.insertText(text, replacementRange: NSRange(location: 0, length: field.input.stringValue.utf16.count))
        }
        type("33")
        #expect(NumberField.typing(in: bench.window.window) === field)
        bench.window.perform("edit.undo")
        #expect(bench.value("char.format", "set.size") == "10pt", "되돌리기가 치던 값을 문서에 넣었다")
        type("33")
        bench.window.perform("edit.format.copy")
        #expect(bench.value("char.format", "set.size") == "33pt")
        #expect(FormatBrush.picked?.char[path: "size"] == "33pt", "\(String(describing: FormatBrush.picked?.char))")
        // 다른 데로 가거나 다른 도구를 쓰면, 그보다 먼저 치던 때의 자리에 들어간다.
        type("21")
        bench.window.go(to: "s1/p5@0", "s1/p5@2")
        #expect(bench.value("char.format", "set.size") == "10pt")
        try bench.pick(.text("s1/p3", 0, 5))
        #expect(bench.value("char.format", "set.size") == "21pt")
        // 그림을 골랐으면 그 그림이 달린 문단의 모양을 바꾸지 않는다.
        try bench.pick(.object(Report.picture))
        for id in ["edit.format.paste", "edit.format.brush"] as [CommandID] { #expect(CommandTable[id].unavailable(in: bench.window.state) != nil) }
    }

    @Test("모양으로 찾아 바꾸는 창은 떠 있는 동안 본문을 막지 않고, 사이드바의 말을 이어받고, 다른 창을 열면 비킨다")
    func floatingReplace() throws {
        let bench = try open(.caret("s1/p1@0"))
        let (pane, type, _, _) = try replacing(bench)
        type(pane.box, "문서")
        type(pane.replacementBox, "글월")
        bench.window.perform("edit.replace.shape")
        let first = try #require(bench.window.dialog)
        #expect(first.isFloating && !first.isLive)
        #expect(first.view.form.descendants(TextBox.self).prefix(2).map(\.text) == ["문서", "글월"])
        first.confirm()
        #expect((bench.session.paragraphText as NSString).substring(with: bench.session.paragraphSelection) == "문서")
        bench.page.insertText("고침", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(bench.session.paragraphText.contains("고침") && bench.window.dialog === first)
        bench.window.perform("edit.replace.shape")
        #expect(bench.window.dialog === first)
        bench.window.perform("char.shape")
        #expect(bench.window.dialog !== first && bench.window.dialog?.isLive == true)
        bench.window.dialog?.close()
        #expect(bench.window.dialog == nil)
    }

    @Test("찾을 말을 다른 앱과 나누고, ⌘E는 화면을 두고 고른 글을 찾을 말로 삼는다. 표에서 찾은 곳은 줄과 칸의 이름을 보인다")
    func sharedFindText() throws {
        FindPane.shared = NSPasteboard.withUniqueName()
        let bench = try open(.text("s1/p1", 0, 5))
        let pane = bench.window.workspace.sidebar.find
        let picked = (bench.session.paragraphText as NSString).substring(with: bench.session.paragraphSelection)
        bench.window.setOptions(ViewOptions(sidebar: false))
        bench.window.perform("edit.find.selection")
        #expect(pane.query.text == picked && FindPane.shared.string(forType: .string) == picked && !bench.window.options.sidebar)
        // 다른 앱에서 찾은 뒤에 이어 찾으면 그 말이다.
        FindPane.shared.clearContents()
        FindPane.shared.setString("문서", forType: .string)
        bench.window.perform("edit.find.next")
        #expect(pane.query.text == "문서" && (bench.session.paragraphText as NSString).substring(with: bench.session.paragraphSelection) == "문서")
        // 여기서 친 말이 더 새것이면 그것으로 찾는다.
        FindPane.shared.clearContents()
        FindPane.shared.setString("다른 앱의 말", forType: .string)
        pane.box.text = "완료"
        pane.box.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification))
        bench.window.perform("edit.find.next")
        #expect(pane.query.text == "완료" && FindPane.shared.string(forType: .string) == "완료")
        #expect(pane.matches.first?.cell?.short == "설계 · 1분기")
        // 정규식을 켜 두었어도 다른 앱에서 온 말은 글 그대로다. 새로 연 창도 앞서 찾던 말을 이어받는다.
        try #require(pane.descendants(CheckBox.self).first { $0.title == "정규식" }).press()
        #expect(pane.query.usesPattern)
        FindPane.shared.clearContents()
        FindPane.shared.setString("(주)한빛", forType: .string)
        bench.window.perform("edit.find.next")
        #expect(pane.query.text == "(주)한빛" && !pane.query.usesPattern)
        let second = try open(.caret("s1/p1@0"))
        second.window.perform("edit.find.next")
        #expect(second.window.workspace.sidebar.find.query.text == "(주)한빛")
    }

    @Test("흔한 글자는 앞의 500곳만 늘어놓되, 모두 몇 곳이고 몇 번째인지는 센다")
    func manyMatches() throws {
        let session = try EngineSession(newDocument: "hwpx")
        try session.run([EngineOperation("text.insert", ["at": "s1/p1", "text": .string(Array(repeating: "가나 가", count: 400).joined(separator: "\n"))])])
        let bench = Bench(session)
        bench.resize(CGSize(width: 1240, height: 900))
        let (pane, type, _, says) = try replacing(bench)
        try session.select(from: "s1/p1@0", to: "s1/p1@0")
        type(pane.box, "가")
        #expect(pane.matches.count == 500 && says().contains("800곳 · 목록에는 앞의 500곳"), "\(says())")
        pane.step(-1)
        #expect(says().contains("800 / 800곳 · 목록에는 앞의 500곳"), "\(says())")
        bench.window.refreshNow()
        #expect(says().contains("800 / 800곳 · 목록에는 앞의 500곳"), "화면을 다시 읽어도 몇 번째인지 남는다")
    }

    @Test("다른 탭을 보는 동안 본문을 고쳐도 ⌘G는 진짜 그 말을 고른다")
    func findNextOnAnotherPane() throws {
        let bench = try open(.caret("s1/p1@0"))
        let sidebar = bench.window.workspace.sidebar
        bench.window.perform("edit.find")
        sidebar.find.start(with: "문서")
        sidebar.select(.outline)
        try bench.pick(.caret("s1/p3@0"))
        bench.page.insertText("앞에 끼워 넣은 글 ", replacementRange: NSRange(location: NSNotFound, length: 0))
        for _ in 0..<5 {
            bench.window.perform("edit.find.next")
            #expect((bench.session.paragraphText as NSString).substring(with: bench.session.paragraphSelection) == "문서")
        }
    }

    // MARK: 초점

    /// `#expect`에 창이나 화면을 바로 넘기면, 실패했을 때 시험 틀이 그것을 통째로 풀어 적다가 죽는다. 참거짓만 넘긴다.
    private func check(_ fits: Bool, _ what: String = "", at place: SourceLocation = #_sourceLocation) { #expect(fits, "\(what)", sourceLocation: place) }
    private func isOnPage(_ bench: Bench) -> Bool { bench.window.window?.firstResponder === bench.page }

    private func size(_ bench: Bench) throws -> NumberField { try #require(bench.window.workspace.ribbon.descendants(NumberField.self).first { $0.input.accessibilityLabel() == "글자 크기" && !$0.isHiddenOrHasHiddenAncestor }) }
    private func edit(_ field: NSTextField, _ bench: Bench) throws -> NSTextView {
        #expect(bench.window.window?.makeFirstResponder(field) == true)
        return try #require(field.currentEditor() as? NSTextView)
    }
    private func type(_ text: String, _ editor: NSTextView) { editor.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0)) }

    /// 메뉴가 하듯, 초점이 있는 곳에서 바깥으로 처음 받는 것을 찾는다. 받을 수 있는지도 묻는다.
    private func menu(_ id: CommandID, _ bench: Bench) -> Bool {
        let item = MainMenu.item(CommandTable[id], keymap: bench.window.keymap)
        guard let action = item.action else { return false }
        bench.window.refreshNow()
        var here: NSResponder? = bench.window.window?.firstResponder
        while let own = here, !own.responds(to: action) { here = own.nextResponder }
        guard let here else { return false }
        if let judge = here as? NSMenuItemValidation, !judge.validateMenuItem(item) { return false }
        if !(here is NSMenuItemValidation), let judge = here as? NSUserInterfaceValidations, !judge.validateUserInterfaceItem(item) { return false }
        return here.tryToPerform(action, with: item)
    }

    @Test("리본의 수 칸에서 Return이나 Esc를 누르면 초점이 본문으로 돌아온다")
    func numberFieldGivesFocusBack() throws {
        let bench = try open(.text(Report.body, 0, 5))
        let window = try #require(bench.window.window)
        let field = try size(bench)
        var editor = try edit(field.input, bench)
        editor.selectAll(nil)
        type("14", editor)
        editor.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        check(isOnPage(bench))
        #expect(bench.value("char.format", "set.size") == "14pt")
        editor = try edit(field.input, bench)
        editor.selectAll(nil)
        type("99", editor)
        editor.doCommand(by: #selector(NSResponder.cancelOperation(_:)))
        check(isOnPage(bench))
        #expect(bench.value("char.format", "set.size") == "14pt" && field.input.stringValue == "14 pt", "Esc는 친 것을 버린다")
    }

    @Test("개요, 쪽, 찾은 곳을 고르면 초점이 본문으로 돌아온다")
    func sidebarGivesFocusBack() throws {
        let bench = try open()
        let window = try #require(bench.window.window)
        let sidebar = bench.window.workspace.sidebar
        sidebar.find.start(with: "문서")
        for (pane, list) in [(SidebarView.Pane.outline, sidebar.descendant(OutlinePane.self) as SidebarList?), (.pages, sidebar.descendant(PagesPane.self)), (.find, sidebar.descendant(MatchList.self))] {
            sidebar.select(pane)
            bench.settle()
            let list = try #require(list)
            #expect(window.makeFirstResponder(list.table))
            list.pick(0)
            check(isOnPage(bench), "\(pane)")
        }
        // 찾는 칸의 Return은 다음 것으로 갈 뿐이고, Esc가 본문으로 간다.
        let editor = try edit(sidebar.find.box.input, bench)
        editor.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        check(!isOnPage(bench) && bench.session.hasSelection)
        editor.doCommand(by: #selector(NSResponder.cancelOperation(_:)))
        check(isOnPage(bench))
    }

    @Test("글 칸에서 치는 중이면 되돌리기와 복사가 그 칸의 것이고, 아니면 문서의 것이다")
    func undoFollowsTyping() throws {
        let bench = try open(.text(Report.body, 0, 5))
        let board = RichBoard()
        bench.page.board = board
        bench.window.perform("char.bold")
        #expect(bench.value("char.format", "set.bold") == true)
        let find = bench.window.workspace.sidebar.find
        bench.window.workspace.sidebar.select(.find)
        let editor = try edit(find.box.input, bench)
        // 칸에 들어가기만 했다. 되돌릴 것도 복사할 것도 문서의 것이다.
        check(menu("edit.copy", bench))
        #expect(board.text(.string) == "우리 기관")
        check(menu("edit.undo", bench))
        #expect(bench.value("char.format", "set.bold") == false, "문서가 되돌려지지 않았다")
        bench.window.perform("char.bold")
        // 치는 중이면 친 글이 되돌려지고 문서는 그대로다.
        _ = try edit(find.box.input, bench)
        type("찾는 말", editor)
        #expect(find.box.text == "찾는 말")
        let kept = bench.session.paragraphText
        check(!menu("edit.cut", bench) && !menu("edit.delete", bench) && bench.session.paragraphText == kept, "칸에서 고른 글이 없다고 문서의 글을 자르지 않는다")
        check(menu("edit.undo", bench))
        #expect(find.box.text == "", "친 글이 되돌려지지 않았다: \(find.box.text)")
        check(!menu("edit.undo", bench) && bench.value("char.format", "set.bold") == true, "칸의 것을 다 되돌려도 문서로 넘어가지 않는다")
        check(menu("edit.redo", bench) && find.box.text == "찾는 말")
        // 칸에서 고른 글이 있으면 자르기와 지우기도 그 칸의 것이다.
        editor.selectAll(nil)
        board.clear()
        let text = bench.session.paragraphText
        check(menu("edit.delete", bench))
        #expect(find.box.text == "" && bench.session.paragraphText == text)
    }

    @Test("목록에 초점이 있어도 복사와 되돌리기와 지우기와 치기는 문서의 것이다")
    func listsPassKeysOn() throws {
        let bench = try open(.text(Report.body, 0, 5))
        let board = RichBoard()
        bench.page.board = board
        let window = try #require(bench.window.window)
        let list = try #require(bench.window.workspace.sidebar.descendant(OutlinePane.self))
        #expect(window.makeFirstResponder(list.table))
        check(menu("edit.copy", bench) && board.text(.string) == "우리 기관")
        bench.window.perform("char.bold")
        check(menu("edit.undo", bench) && bench.value("char.format", "set.bold") == false)
        #expect(window.makeFirstResponder(list.table))
        let event = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, characters: "\u{7F}", charactersIgnoringModifiers: "\u{7F}", isARepeat: false, keyCode: 0x33))
        list.table.keyDown(with: event)
        check(!bench.session.paragraphText.contains("우리 기관") && isOnPage(bench))
    }

    @Test("대화상자가 열린 동안에는 메뉴의 붙이기와 지우기가 뒤의 본문에 닿지 않는다")
    func menuBehindDialog() throws {
        let bench = try open(.text(Report.body, 0, 5))
        let items = (["edit.paste", "edit.delete", "edit.cut", "edit.undo", "edit.copy"] as [CommandID]).map { MainMenu.item(CommandTable[$0], keymap: bench.window.keymap) }
        bench.window.perform("char.bold")
        bench.window.refreshNow()
        for item in items where item.action != #selector(NSText.paste(_:)) { check(bench.page.validateMenuItem(item), item.title) }
        bench.window.present(.styles)
        for item in items { check(!bench.page.validateMenuItem(item), item.title) }
        bench.window.dialog?.close()
        // 옆에 떠 있는 모양 창에서는 창을 그만두는 되돌리기와, 보이는 글을 옮겨 가는 복사만 된다.
        bench.window.present(.charShape)
        for item in items { check(bench.page.validateMenuItem(item) == ["되돌리기", "복사하기"].contains(item.title), item.title) }
        bench.window.dialog?.close()
        bench.window.refreshNow()
        check(items.last.map(bench.page.validateMenuItem) == true)
    }

    @Test("글 뒤에 깔린 도형 위의 글을 누르고 끌고 두 번 눌러도 글이 잡히고 도형은 그대로다")
    func textOverGround() throws {
        let bench = try open()
        try bench.session.run([EngineOperation("object.format", ["object": .string(Report.box), "set": ["wrap": "behind_text", "vertical": ["from": "page", "align": "start", "offset": "0pt"], "horizontal": ["from": "page", "align": "start", "offset": "0pt"]]]), EngineOperation("object.resize", ["object": .string(Report.box), "width": "150mm", "height": "200mm"])])
        bench.page.refresh(contentChanged: true)
        let place = { () throws -> CGRect in try #require(bench.session.geometry(ofPage: 0)?.objects.first { $0.object == Report.box }).rect }
        let (rect, count) = (try place(), bench.session.geometry(ofPage: 0)?.objects.count)
        let letter = try #require(bench.session.areas(from: "\(Report.body)@1", to: "\(Report.body)@3").first?.rect)
        let at = CGPoint(x: letter.midX, y: letter.midY)
        for picked in [false, true] {
            if picked {
                // 글이 없는 아래쪽을 누르면 깔린 도형이 골라진다.
                #expect(bench.session.selectObject(onPage: 0, at: CGPoint(x: rect.midX, y: rect.maxY - 5)))
                bench.page.refresh(scrollToCaret: false)
                bench.window.refreshNow()
            }
            #expect((bench.session.context?.isObjectPicked == true) == picked)
            _ = try drag(0, at, by: CGSize(width: 60, height: 0), in: bench)
            #expect(bench.session.context?.selected.kind == .text && bench.session.place?.from.hasPrefix(Report.body) == true, "\(String(describing: bench.session.context?.selected))")
            #expect(try place() == rect)
        }
        bench.page.deleteLine(whole: false)
        #expect(bench.session.geometry(ofPage: 0)?.objects.count == count)
    }

    // MARK: 두 단계 키

    @Test("첫 키를 누르고 다른 곳을 누르거나 창을 떠나면 그 키를 잊는다", arguments: ["누르기", "창", "초점"])
    func forgetsFirstStroke(way: String) throws {
        let bench = try open()
        let window = try #require(bench.window.window)
        func key(_ code: UInt16, _ text: String, _ modifiers: NSEvent.ModifierFlags = []) throws {
            let event = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: modifiers, timestamp: 0, windowNumber: 0, context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: code))
            if !bench.page.performKeyEquivalent(with: event) { bench.page.keyDown(with: event) }
        }
        try key(0x28, "k", .control)
        #expect(bench.window.workspace.status.message?.text.contains("다음 키") == true)
        switch way {
        case "누르기":
            let place = try #require(bench.session.areas(from: "s1/p5@0", to: "s1/p5@1").first)
            bench.page.mouseDown(with: try event(.leftMouseDown, CGPoint(x: place.rect.minX + 1, y: place.rect.midY), page: place.page, in: bench))
            bench.page.mouseUp(with: try event(.leftMouseUp, CGPoint(x: place.rect.minX + 1, y: place.rect.midY), page: place.page, in: bench))
        case "창": NotificationCenter.default.post(name: NSWindow.didResignKeyNotification, object: window)
        default:
            window.makeFirstResponder(bench.window.workspace.sidebar.find.box.input)
            window.makeFirstResponder(bench.page)
        }
        #expect(bench.window.workspace.status.message == nil, "기다린다는 말도 거둔다")
        let second = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: "n", charactersIgnoringModifiers: "n", isARepeat: false, keyCode: 0x2D))
        check(!bench.window.pageView(bench.page, handles: second), "처음 친 글자를 먹었다")
        check(bench.window.dialog == nil)
    }

    @Test("편집 용지에서 친 너비는 방향을 바꿔도 남는다")
    func paperWidthSurvivesTurning() throws {
        let bench = try open()
        bench.window.present(.pageSetup)
        let dialog = try #require(bench.window.dialog)
        let hand = Hand(view: dialog.view)
        try hand.set("너비", "200")
        try hand.set("가로")
        #expect(hand.shown("너비") == "297 mm" && hand.shown("길이") == "200 mm")
        dialog.confirm()
        // 297mm = 841.89pt, 200mm = 566.93pt
        #expect(abs((bench.value("page.setup", "set.width")?.length(in: .millimeter) ?? 0) - 297) < 0.1)
        #expect(abs((bench.value("page.setup", "set.height")?.length(in: .millimeter) ?? 0) - 200) < 0.1)
        #expect(bench.value("page.setup", "set.landscape") == true)
    }

    // MARK: 붙이기

    @Test("그림만 든 HTML과 그림이 함께 오면 그림을, 글이나 표가 든 HTML이면 HTML을 붙인다")
    func copiedPicture() throws {
        let bench = try open(.caret("s1/p5@0"))
        let board = RichBoard()
        bench.page.board = board
        board.picture = Data(base64Encoded: Report.png)
        board.put("<meta charset='utf-8'><!-- 주석 --><img src=\"https://www.example.com/a.png\" alt=\"사진\"/>", .html)
        func pictures() -> Int { (0..<bench.session.pageCount).reduce(0) { $0 + (bench.session.geometry(ofPage: $1)?.objects.filter { $0.kind == "picture" }.count ?? 0) } }
        let before = pictures()
        bench.page.paste(.keep)
        #expect(pictures() == before + 1, "\(bench.window.workspace.status.message?.text ?? "")")
        #expect(bench.session.undo())
        // 표를 복사하면 그 모습을 그린 그림도 함께 오곤 한다.
        for html in ["<table><tr><td>가</td><td></td></tr></table>", "<p>글 <img src=\"https://www.example.com/a.png\"></p>", "<table><tr><td></td></tr></table>"] {
            board.put(html, .html)
            #expect(ClipboardBridge.read(board, look: .keep)?["html"] == .string(html), "\(html)")
        }
    }

    @Test("Finder에서 복사한 그림 파일은 그림으로, 다른 파일은 이름으로 붙는다")
    func copiedFiles() throws {
        let bench = try open(.caret("s1/p5@0"))
        let folder = try temporaryFolder()
        let (picture, note) = (folder.appending(path: "사진.png"), folder.appending(path: "메모.txt"))
        try #require(Data(base64Encoded: Report.png)).write(to: picture)
        try Data("메모의 글".utf8).write(to: note)
        let board = RichBoard()
        bench.page.board = board
        // 파일의 그림이 아니라 아이콘이 함께 온 것으로 친다.
        board.picture = Data("아이콘".utf8)
        (board.files) = [picture]
        board.put("사진.png", .string)
        let own = try #require(ClipboardBridge.read(board, look: .keep))
        #expect(own["image"] == .string(Report.png))
        bench.page.paste(.keep)
        #expect(!bench.session.paragraphs.contains { $0.text.contains("사진.png") }, "파일 이름이 들어갔다")
        #expect(bench.session.undo())
        board.files = [note]
        board.put("메모.txt", .string)
        bench.page.paste(.keep)
        #expect(bench.session.paragraphs.contains { $0.text.contains("메모.txt") })
        #expect(ClipboardBridge.read(board, look: .keep)?["image"] == nil, "아이콘은 붙이지 않는다")
        #expect(bench.session.undo())
        // 그림 둘. 차례를 지키고 한 번에 되돌려진다.
        let small = folder.appending(path: "작은 것.png")
        let image = try #require(NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 20, pixelsHigh: 40, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0))
        try #require(image.representation(using: .png, properties: [:])).write(to: small)
        board.files = [picture, small]
        for picked in [5, 0] {
            try bench.pick(.text("s1/p5", 0, picked))
            let before = bench.session.paragraphText
            bench.page.paste(.keep)
            let shapes = try [1, 2].map { index in try object(bench) { $0.object == "s1/p5/o\(index)" }.rect }
            #expect(shapes[0].width > shapes[0].height && shapes[1].width < shapes[1].height, "\(picked): \(shapes)")
            #expect(bench.session.paragraphs.contains { $0.at == "s1/p5" && $0.text == "\u{FFFC}\u{FFFC}" + (before as NSString).substring(from: picked) }, "\(picked)")
            #expect(bench.session.undo() && bench.session.paragraphs.contains { $0.at == "s1/p5" && $0.text == before })
        }
    }

    // MARK: 긴 문서

    @Test("다음 맞춤법 오류는 보이지 않는 쪽까지 차례로 보고 처음으로 돌아온다. 밑줄을 꺼도 되고, 찾는 동안 고치면 그만둔다")
    func nextMisspelling() throws {
        let bench = try open(.caret("s1/p1@0"))
        let lines = (1...200).map { [50, 180].contains($0) ? "\($0)번째 라마바 그리고 라마바" : "\($0)번째 문단" }.joined(separator: "\n")
        try bench.session.run([EngineOperation("text.insert", ["at": "s1/p1", "text": .string("\n" + lines)])])
        bench.page.refresh(contentChanged: true)
        let checker = Words("라마바")
        bench.page.spelling.checker = checker
        bench.page.spelling.isOn = false
        try bench.pick(.caret("s1/p1@0"))
        func press() -> String? {
            let before = bench.session.place
            bench.window.perform("tools.spelling.next")
            let limit = Date(timeIntervalSinceNow: 5)
            while bench.session.place == before, bench.window.workspace.status.message?.text == "맞춤법을 보는 중입니다…", Date() < limit { RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.005)) }
            return bench.session.place?.from
        }
        let found = (0..<4).compactMap { _ in press() }
        #expect(found.map { $0.split(separator: "@")[0] } == ["s1/p51", "s1/p51", "s1/p181", "s1/p181"] && Set(found).count == 4, "\(found)")
        #expect(press() == found[0] && bench.window.workspace.status.message?.text == "문서의 처음부터 다시 찾았습니다")
        // 무시하면 이 문서에서는 맞는 말이다.
        checker.ignore("라마바")
        #expect(press() == found[0] && bench.window.workspace.status.message?.text == "맞춤법 오류를 찾지 못했습니다")
        // 찾는 동안 글을 고치면 옛 자리를 고르지 않는다.
        checker.ignored = []
        checker.pause = 0.03
        try bench.pick(.caret("s1/p60@0"))
        bench.window.perform("tools.spelling.next")
        bench.page.insertText("고침", replacementRange: NSRange(location: NSNotFound, length: 0))
        let place = bench.session.place
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.5))
        #expect(bench.session.place == place)
    }

    @Test("추천 말 보기는 고른 낱말 아래에 고칠 말과 무시와 배우기를 펼치고, 고르면 바꾼다")
    func suggestSpelling() throws {
        let bench = try open(.caret("s1/p3@0"))
        bench.page.insertText("앞 라마바 뒤 ", replacementRange: NSRange(location: NSNotFound, length: 0))
        let checker = Words("라마바")
        bench.page.spelling.checker = checker
        var menus: [NSMenu] = []
        let popUp = DocumentWindowController.popUp
        defer { DocumentWindowController.popUp = popUp }
        DocumentWindowController.popUp = { menu, _, _ in menus.append(menu) }
        try bench.pick(.caret("s1/p3@0"))
        bench.window.perform("tools.spelling.suggest")
        #expect(menus.isEmpty && bench.window.workspace.status.message?.text.contains("맞춤법 오류가 없습니다") == true)
        bench.window.perform("tools.spelling.next")
        #expect((bench.session.paragraphText as NSString).substring(with: bench.session.paragraphSelection) == "라마바")
        bench.window.perform("tools.spelling.suggest")
        let menu = try #require(menus.first)
        #expect(menu.items.map(\.title) == ["나마바", "이 문서에서 “라마바” 무시", "“라마바” 배우기"])
        menu.performActionForItem(at: 0)
        #expect(bench.session.paragraphText.hasPrefix("앞 나마바 뒤") && !bench.session.paragraphText.contains("라마바"))
        #expect(bench.session.undo() && bench.session.paragraphText.contains("라마바"))
        menu.performActionForItem(at: 1)
        #expect(checker.ignored == ["라마바"])
    }

    @Test("맞춤법과 화면 읽기는 보이는 쪽의 문단만 본다")
    func onlyVisiblePages() throws {
        let bench = try open(.caret("s1/p1@0"))
        // 문단마다 새 쪽인 쪽 스무 개
        let lines = (1...20).map { "\($0)번째 라마바 문단" }.joined(separator: "\n")
        try bench.session.run([EngineOperation("text.insert", ["at": "s1/p13", "text": .string("\n" + lines)])])
        try bench.session.run((14...33).map { EngineOperation("page.break", ["at": .string("s1/p\($0)")]) })
        try bench.pick(.caret("s1/p20@0"))
        let view = bench.page
        view.refresh(contentChanged: true)
        view.scroll(CGPoint(x: 0, y: view.pageFrames[10].minY))
        view.spelling.checker = CountingChecker.shared
        CountingChecker.shared.seen = []
        view.spelling.check(in: view)
        let shown = view.visiblePages
        // 본문의 첫 쪽들 뒤로는 한 쪽에 한 문단이다. 머리말은 고치는 중이 아니면 보지 않는다.
        #expect(CountingChecker.shared.seen.count == shown.count, "\(shown) \(CountingChecker.shared.seen)")
        #expect(view.spelling.mistakes.count == shown.count)
        let text = try #require(view.accessibilityValue() as? String)
        #expect(text.contains("라마바") && text.split(separator: "\n").count <= shown.count + 1, "\(text)")
        // 커서가 있는 문단은 보이지 않아도 든다.
        #expect(view.accessibilitySelectedTextRange().location == (text as NSString).range(of: "7번째").location)
        // 다른 쪽으로 굴리면 그 쪽을 읽는다.
        view.scroll(CGPoint(x: 0, y: view.pageFrames[17].minY))
        let later = try #require(view.accessibilityValue() as? String)
        #expect(later != text && later.contains("7번째"))
    }
}

/// 그림과 파일까지 든 클립보드의 대역
@MainActor
final class RichBoard: ClipboardBoard {
    private var items: [NSPasteboard.PasteboardType: String] = [:]
    var picture: Data?
    var files: [URL] = []
    var png: Data? { picture }
    func clear() { (items, picture, files) = ([:], nil, []) }
    func put(_ text: String, _ type: NSPasteboard.PasteboardType) { items[type] = text }
    func text(_ type: NSPasteboard.PasteboardType) -> String? { items[type] }
}

/// 무엇을 물었는지 적어 두는 검사기
final class Words: SpellChecking {
    let word: String
    var ignored: Set<String> = []
    var pause = 0.0
    init(_ word: String) { self.word = word }
    func mistakes(in text: String) -> [NSRange] {
        if pause > 0 { Thread.sleep(forTimeInterval: pause) }
        guard !ignored.contains(word) else { return [] }
        var (out, from): ([NSRange], Int) = ([], 0)
        while case let own = (text as NSString).range(of: word, range: NSRange(location: from, length: text.utf16.count - from)), own.length > 0 { out.append(own); from = NSMaxRange(own) }
        return out
    }
    func guesses(for word: String) -> [String] { ["나마바"] }
    func learn(_ word: String) {}
    func ignore(_ word: String) { ignored.insert(word) }
}

@MainActor
final class CountingChecker: SpellChecking {
    static let shared = CountingChecker()
    var seen: [String] = []
    func mistakes(in text: String) -> [NSRange] {
        seen.append(text)
        let range = (text as NSString).range(of: "라마바")
        return range.location == NSNotFound ? [] : [range]
    }
    func guesses(for word: String) -> [String] { [] }
    func learn(_ word: String) {}
    func ignore(_ word: String) {}
}
