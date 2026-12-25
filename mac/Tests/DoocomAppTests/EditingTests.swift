import AppKit
import DoocomKit
import Testing

@testable import DoocomApp

/// 본문 위에서 표와 개체를 다루는 일을 진짜 문서에서 한다.
@MainActor
struct EditingTests {
    private var bench: Bench
    private var view: PageView { bench.page }
    private var session: EngineSession { bench.session }

    init() throws {
        bench = try Bench.report(.caret("s1/p3@0"))
        bench.resize(CGSize(width: 1240, height: 900))
    }

    private func mouse(_ type: NSEvent.EventType, _ point: CGPoint, page: Int = 0, _ modifiers: NSEvent.ModifierFlags = []) throws -> NSEvent {
        let place = view.viewRect(PagePlace(page: page, rect: CGRect(origin: point, size: .zero))).origin
        return try #require(NSEvent.mouseEvent(
            with: type, location: view.convert(place, to: nil), modifierFlags: modifiers, timestamp: 0, windowNumber: bench.window.window?.windowNumber ?? 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1
        ))
    }

    private func drag(_ from: CGPoint, _ to: CGPoint, page: Int = 0, _ modifiers: NSEvent.ModifierFlags = []) throws {
        view.mouseDown(with: try mouse(.leftMouseDown, from, page: page, modifiers))
        view.mouseDragged(with: try mouse(.leftMouseDragged, to, page: page, modifiers))
        view.mouseUp(with: try mouse(.leftMouseUp, to, page: page, modifiers))
        bench.window.refreshNow()
    }

    private func press(_ code: UInt16, _ typed: String, _ modifiers: NSEvent.ModifierFlags = []) throws {
        let event = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: modifiers, timestamp: 0, windowNumber: 0, context: nil, characters: typed, charactersIgnoringModifiers: typed, isARepeat: false, keyCode: code))
        if !view.performKeyEquivalent(with: event) { view.keyDown(with: event) }
        bench.window.refreshNow()
    }

    private func table() throws -> PageGeometry.Table { try #require(session.geometry(ofPage: 0)?.tables.first { $0.table == Report.table }) }
    private func object(_ address: String) throws -> (page: Int, rect: CGRect) {
        let found = (0..<session.pageCount).lazy.compactMap { page in session.geometry(ofPage: page)?.objects.first { $0.object == address }.map { (page, $0.rect) } }.first
        return try #require(found)
    }

    // MARK: 표

    @Test("칸을 넘어 끌면 셀 블록이 되고, 한 칸 안에서 끌면 글을 고른다")
    func dragCells() throws {
        let own = try table()
        func middle(_ row: Int, _ column: Int) -> CGPoint { CGPoint(x: (own.columns[column].at + own.columns[column + 1].at) / 2, y: (own.rows[row].at + own.rows[row + 1].at) / 2) }
        try drag(middle(1, 0), middle(2, 2))
        #expect(session.context?.selected.cells == "r2c1:r3c3")
        #expect(session.selectionAreas.count == 6, "여섯 칸이 칠해진다")
        // 거꾸로 끌어도 같다.
        try drag(middle(2, 2), middle(1, 0))
        #expect(session.context?.selected.cells == "r2c1:r3c3")
        let area = try #require(session.areas(from: "\(Report.table)/r1c1/p1@0", to: "\(Report.table)/r1c1/p1@2").first).rect
        try drag(CGPoint(x: area.minX + 1, y: area.midY), CGPoint(x: area.maxX, y: area.midY))
        #expect(session.context?.selected.kind == .text)
    }

    @Test("칸 경계를 끌면 그만큼 옮겨지고 표의 너비는 그대로다. 줄 경계는 표를 키운다")
    func borders() throws {
        let before = try table()
        let y = (before.rows[1].at + before.rows[2].at) / 2
        // 10mm = 28.35pt
        try drag(CGPoint(x: before.columns[1].at, y: y), CGPoint(x: before.columns[1].at + 28.35, y: y))
        let after = try table()
        #expect(abs(after.columns[1].at - before.columns[1].at - 28.35) < 0.05)
        #expect(abs(after.columns[4].at - before.columns[4].at) < 0.05 && abs(after.columns[2].at - before.columns[2].at) < 0.05)
        try drag(CGPoint(x: before.columns[0].at + 5, y: after.rows[2].at), CGPoint(x: before.columns[0].at + 5, y: after.rows[2].at + 20))
        #expect(abs(try table().rows[2].at - after.rows[2].at - 20) < 0.05)
        #expect(session.undo() && session.undo())
        #expect(try table() == before)
        // 표의 왼쪽 끝은 경계가 아니다. 끌면 글이나 칸을 고를 뿐이다.
        try drag(CGPoint(x: before.columns[0].at, y: y), CGPoint(x: before.columns[0].at + 15, y: y))
        #expect(try table() == before)
    }

    @Test("F5로 칸을 잡고 화살표로 옮기고 늘리고, 글쇠 하나로 합치고 나눈다")
    func cellBlock() throws {
        try bench.pick(.caret("\(Report.table)/r2c1/p1@0"))
        try press(0x60, "", .function)
        #expect(session.context?.selected.cells == "r2c1:r2c1" || session.context?.selected.cells == "r2c1")
        try press(0x7C, "\u{F703}", .function)
        #expect(session.context?.cells.flatMap(CellSpan.init) == CellSpan(rows: 2...2, columns: 2...2))
        try press(0x7D, "\u{F701}", [.function, .shift])
        #expect(session.context?.cells.flatMap(CellSpan.init) == CellSpan(rows: 2...3, columns: 2...2))
        try press(0x62, "", .function)
        #expect(session.context?.cells.flatMap(CellSpan.init) == CellSpan(rows: 1...3, columns: 2...2), "F7은 칸 전체다")
        try bench.pick(.cells("r2c2:r3c2"))
        try press(0x2E, "ㅡ")
        #expect(session.paragraphs.contains { $0.at.hasPrefix("\(Report.table)/r2c2/") } && !session.paragraphs.contains { $0.at.hasPrefix("\(Report.table)/r3c2/") }, "M이 셀을 합친다")
        #expect(session.undo())
        try bench.pick(.cells("r2c1:r2c2"))
        try press(0x35, "\u{1b}")
        #expect(session.context?.selected.kind == .caret, "⎋로 셀 블록을 푼다")
    }

    @Test("Tab으로 칸을 옮겨 다니고, 마지막 칸에서는 줄이 는다")
    func tabbing() throws {
        try bench.pick(.caret("\(Report.table)/r1c4/p1@0"))
        view.doCommand(by: #selector(NSResponder.insertTab(_:)))
        #expect(session.place?.from.hasPrefix("\(Report.table)/r2c1/") == true)
        view.doCommand(by: #selector(NSResponder.insertBacktab(_:)))
        #expect(session.place?.from.hasPrefix("\(Report.table)/r1c4/") == true)
        try bench.pick(.caret("\(Report.table)/r3c4/p1@0"))
        view.doCommand(by: #selector(NSResponder.insertTab(_:)))
        #expect(session.size(ofTable: Report.table)! == (4, 4) && session.place?.from.hasPrefix("\(Report.table)/r4c1/") == true)
        view.insertText("새 줄", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(session.paragraphText == "새 줄")
        // 표 밖에서는 탭 글자가 들어간다.
        try bench.pick(.caret("s1/p3@0"))
        view.doCommand(by: #selector(NSResponder.insertTab(_:)))
        #expect(session.paragraphText.hasPrefix("\t"))
    }

    @Test("줄·칸 단추와 표 안의 단축키")
    func tableCommands() throws {
        try bench.pick(.cells("r2c2:r2c2"))
        for (id, size) in [("table.insert.above", (4, 4)), ("table.insert.right", (4, 5)), ("table.delete.column", (4, 4)), ("table.delete.row", (3, 4))] as [(CommandID, (Int, Int))] {
            bench.window.perform(id)
            #expect(session.size(ofTable: Report.table)! == size, "\(id)")
            if id == "table.insert.right" || id == "table.insert.above" { try bench.pick(.cells("r2c3")) }
        }
        try bench.pick(.caret("\(Report.table)/r3c1/p1@0"))
        try press(0x24, "\r", .control)
        #expect(session.size(ofTable: Report.table)! == (4, 4), "표 안의 ⌃↩은 줄 추가다")
        try bench.pick(.caret("\(Report.table)/r2c1/p1@0"))
        bench.window.perform("table.delete")
        #expect(session.size(ofTable: Report.table) == nil)
        #expect(session.undo() && session.size(ofTable: Report.table)! == (4, 4))
    }

    @Test("표를 글로, 글을 표로")
    func tableAndText() throws {
        try bench.pick(.caret("\(Report.table)/r1c1/p1@0"))
        bench.window.perform("table.to-text")
        #expect(session.context?.table == nil && session.paragraphs.contains { $0.text.contains("구분") && $0.text.contains("1분기") })
        #expect(session.undo())
        try bench.pick(.span("s1/p11@0", "s1/p13@3"))
        bench.window.perform("table.from-text")
        #expect(session.paragraphs.contains { $0.at.contains("/t1/") && $0.text == "계획을 세운다" })
        #expect(session.undo())
    }

    // MARK: 개체

    @Test("그림을 눌러 고르고, 손잡이를 끌면 비율을 지켜 커진다")
    func resize() throws {
        let (page, rect) = try object(Report.picture)
        view.mouseDown(with: try mouse(.leftMouseDown, CGPoint(x: rect.midX, y: rect.midY), page: page))
        view.mouseUp(with: try mouse(.leftMouseUp, CGPoint(x: rect.midX, y: rect.midY), page: page))
        #expect(session.context?.object?.kind == "picture" && session.context?.isObjectPicked == true)
        bench.window.refreshNow()
        try drag(CGPoint(x: rect.maxX, y: rect.maxY), CGPoint(x: rect.maxX + rect.width / 2, y: rect.maxY + 2), page: page)
        let after = try object(Report.picture).rect
        #expect(abs(after.width - rect.width * 1.5) < 0.1 && abs(after.height - rect.height * 1.5) < 0.1)
        #expect(session.undo())
        #expect(abs(try object(Report.picture).rect.width - rect.width) < 0.01)
        #expect(CanvasHandles.resized(CGRect(x: 100, y: 0, width: 200, height: 100), -1, 0, by: CGSize(width: 50, height: 0), isProportional: true) == CGRect(x: 150, y: 0, width: 150, height: 100), "왼쪽을 끌면 오른쪽이 제자리다")
    }

    @Test("도형을 끌면 끈 만큼 옮겨지고, 오른쪽에 맞춘 것도 그렇다", arguments: ["start", "end"])
    func move(align: String) throws {
        try session.run([EngineOperation("object.format", ["object": .string(Report.box), "set": ["horizontal": ["align": .string(align), "from": "page", "offset": "30pt"], "vertical": ["from": "paragraph", "offset": "10pt"], "wrap": "in_front_of_text"]])])
        view.refresh(contentChanged: true)
        let (page, rect) = try object(Report.box)
        try drag(CGPoint(x: rect.midX, y: rect.midY), CGPoint(x: rect.midX + 25, y: rect.midY + 12), page: page)
        let after = try object(Report.box).rect
        #expect(abs(after.minX - rect.minX - 25) < 0.1 && abs(after.minY - rect.minY - 12) < 0.1, "\(rect) → \(after)")
        // 화살표는 1mm씩 옮긴다.
        try press(0x7C, "\u{F703}", .function)
        #expect(abs(try object(Report.box).rect.minX - after.minX - 72 / 25.4) < 0.1)
        try press(0x7D, "\u{F701}", [.function, .shift])
        #expect(abs(try object(Report.box).rect.height - after.height - 72 / 25.4) < 0.1)
    }

    @Test("글자처럼 취급하는 그림은 끌리지 않고 까닭을 말한다")
    func anchored() throws {
        let (page, rect) = try object(Report.picture)
        let before = try bench.snapshot()
        try drag(CGPoint(x: rect.midX, y: rect.midY), CGPoint(x: rect.midX + 40, y: rect.midY), page: page)
        try bench.pick(.caret("s1/p3@0"))
        #expect(Bench.changes(before, try bench.snapshot()).isEmpty)
    }

    @Test("고른 개체를 지우고, 순서와 배치를 단추로 바꾼다")
    func objectCommands() throws {
        try bench.pick(.object(Report.box))
        bench.window.perform("object.behind-text")
        #expect(bench.value("object.format", "set.wrap") == "behind_text")
        bench.window.perform("object.caption")
        #expect(bench.value("object.caption", "caption.side") == "bottom")
        bench.window.perform("object.front")
        bench.window.perform("object.delete")
        #expect(!(0..<session.pageCount).contains { session.geometry(ofPage: $0)?.objects.contains { $0.kind == "rectangle" } == true })
        #expect(session.undo())
        try bench.pick(.object(Report.picture))
        view.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        #expect(!(0..<session.pageCount).contains { session.geometry(ofPage: $0)?.objects.contains { $0.kind == "picture" } == true })
    }

    @Test("글상자와 도형을 넣는다", arguments: [("insert.textbox", "text_box"), ("insert.shape.rectangle", "rectangle"), ("insert.shape.ellipse", "ellipse"), ("insert.shape.line", "line"), ("insert.shape.arc", "arc")])
    func shapes(id: String, kind: String) throws {
        let count = { (0..<session.pageCount).reduce(0) { $0 + (session.geometry(ofPage: $1)?.objects.filter { $0.kind == kind }.count ?? 0) } }
        let before = count()
        bench.window.perform(CommandID(id))
        #expect(count() == before + 1)
        #expect(session.undo() && count() == before)
    }

    @Test("각주와 미주, 쪽·단·구역 나누기")
    func notesAndBreaks() throws {
        for id in ["insert.footnote", "insert.endnote"] as [CommandID] {
            try bench.pick(.caret("s1/p5@3"))
            bench.window.perform(id)
            #expect(session.place?.from.contains("/n") == true, "커서가 주석 안으로 간다")
            view.insertText("주석", replacementRange: NSRange(location: NSNotFound, length: 0))
            #expect(session.paragraphText.contains("주석"))
        }
        try bench.pick(.caret("s1/p5@0"))
        let pages = session.pageCount
        bench.window.perform("page.break.page")
        #expect(session.pageCount == pages + 1)
        bench.window.perform("page.break.section")
        #expect(session.statistics?.sections == 2)
        #expect(session.undo() && session.undo() && session.pageCount == pages)
    }

    // MARK: 맥락 메뉴

    @Test("오른쪽 단추는 눌린 것을 고르고, 거기서 쓸 수 있는 것만 담는다")
    func contextMenu() throws {
        func ids(_ point: CGPoint, page: Int = 0) throws -> [CommandID] {
            let menu = try #require(view.menu(for: try mouse(.rightMouseDown, point, page: page)))
            return menu.items.compactMap { ($0.representedObject as? MenuCommand)?.id }
        }
        let own = try table()
        let cell = try ids(CGPoint(x: own.columns[0].at + 20, y: own.rows[1].at + 6))
        #expect(cell.contains("table.insert.above") && cell.contains("cell.border") && !cell.contains("object.over-text"))
        let (page, rect) = try object(Report.picture)
        let picture = try ids(CGPoint(x: rect.midX, y: rect.midY), page: page)
        #expect(session.context?.object?.kind == "picture" && picture.contains("object.properties") && !picture.contains("cell.merge"))
        let text = try ids(CGPoint(x: 100, y: 130))
        #expect(text.contains("char.shape") && !text.contains("cell.merge"))
        #expect((cell + picture + text).allSatisfy { CommandTable.find($0) != nil })
    }

    // MARK: 복사와 붙이기

    /// 진짜 클립보드 대신 엔진이 준 것을 그대로 붙인다. 사용자의 클립보드를 건드리지 않는다.
    private func copied() throws -> ClipboardContent { try #require(session.clipboard) }

    @Test("복사한 글은 모양까지, 글만으로도, HTML로도 붙는다")
    func paste() throws {
        try bench.pick(.text("s1/p1", 3, 8))
        let content = try copied()
        #expect(content.text == "2026년" && content.html.contains("2026년"))
        let board = PasteboardFake(content)
        for (look, size) in [(ClipboardBridge.Look.keep, "20pt"), (.match, "10pt"), (.text, "10pt")] {
            try bench.pick(.caret("s1/p5@0"))
            bench.window.run(EngineCall(.textPaste, with: try #require(ClipboardBridge.read(board, look: look))))
            #expect(session.paragraphText.hasPrefix("2026년지금까지는") || session.paragraphs.contains { $0.at == "s1/p5" && $0.text.hasPrefix("2026년") }, "\(look)")
            try bench.pick(.text("s1/p5", 0, 5))
            #expect(bench.value("char.format", "set.size") == .string(size), "\(look)")
            #expect(session.undo())
        }
        // 다른 앱에서 온 HTML의 표
        try bench.pick(.caret("s1/p5@0"))
        bench.window.run(EngineCall(.textPaste, with: ["html": "<table><tr><td>가</td><td><b>나</b></td></tr></table>", "text": "가\t나", "style": "keep"]))
        #expect(session.paragraphs.contains { $0.at.contains("/t1/r1c2/") && $0.text == "나" })
        #expect(session.undo())
        // 그림
        bench.window.run(EngineCall(.textPaste, with: ["image": .string(Report.png)]))
        #expect(session.geometry(ofPage: 0)!.objects.filter { $0.kind == "picture" }.count + (session.geometry(ofPage: 1)?.objects.filter { $0.kind == "picture" }.count ?? 0) == 2)
    }

    @Test("고른 칸들을 복사해 표로 붙이고, 고른 그림을 복사해 붙인다")
    func pasteCellsAndObjects() throws {
        try bench.pick(.cells("r1c1:r2c2"))
        let cells = PasteboardFake(try copied())
        try bench.pick(.caret("s1/p5@0"))
        bench.window.run(EngineCall(.textPaste, with: try #require(ClipboardBridge.read(cells, look: .keep))))
        #expect(session.paragraphs.contains { $0.at.hasPrefix("s1/p5/t1/r2c1/") && $0.text == "설계" })
        #expect(session.undo())
        try bench.pick(.object(Report.box))
        let box = PasteboardFake(try copied())
        view.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        try bench.pick(.caret("s1/p5@0"))
        bench.window.run(EngineCall(.textPaste, with: try #require(ClipboardBridge.read(box, look: .keep))))
        #expect(session.geometry(ofPage: 0)!.objects.contains { $0.kind == "rectangle" })
    }

    @Test("모양 복사는 글자와 문단의 모양을 옮긴다")
    func copyFormat() throws {
        try bench.pick(.caret("s1/p1@2"))
        bench.window.perform("edit.format.copy")
        try bench.pick(.text("s1/p5", 0, 5))
        bench.window.perform("edit.format.copy")
        #expect(bench.value("char.format", "set.size") == "20pt" && bench.value("para.format", "set.alignment") == "center")
        #expect(session.undo())
        #expect(bench.value("char.format", "set.size") == "10pt" && bench.value("para.format", "set.alignment") == "justify", "되돌리기 한 번이다")
    }

    // MARK: 지우기와 블록

    @Test("단어와 줄을 지운다")
    func deleting() throws {
        try bench.pick(.caret("s1/p11@0"))
        bench.window.perform("edit.delete.word")
        #expect(session.paragraphText == "세운다" || session.paragraphText == " 세운다", "\(session.paragraphText)")
        try bench.pick(.caret("s1/p12@4"))
        bench.window.perform("edit.delete.line-rest")
        #expect(session.paragraphText == "만들고 ")
        try bench.pick(.caret("s1/p13@2"))
        bench.window.perform("edit.delete.line")
        #expect(session.paragraphText == "")
    }

    @Test("F3을 이어 누르면 낱말, 문단, 문서로 넓어진다")
    func blocks() throws {
        try bench.pick(.caret("s1/p11@1"))
        var lengths: [Int] = []
        for _ in 0..<3 {
            bench.window.perform("edit.block")
            lengths.append(session.paragraphSelection.length)
        }
        #expect(lengths == [0, 3, 7], "계획을 → 계획을 세운다: \(lengths)")
        bench.window.perform("edit.block")
        #expect(session.place?.from.hasPrefix("s1/p1@") == true)
    }
}

@MainActor
private final class PasteboardFake: ClipboardBoard {
    private var items: [NSPasteboard.PasteboardType: String] = [:]
    init(_ content: ClipboardContent) { ClipboardBridge.write(content, to: self) }
    func clear() { items = [:] }
    func put(_ text: String, _ type: NSPasteboard.PasteboardType) { items[type] = text }
    func text(_ type: NSPasteboard.PasteboardType) -> String? { items[type] }
    var png: Data? { nil }
}
