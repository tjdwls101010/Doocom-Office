import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 되돌리기가 하는 말과, 되돌린 뒤에 보이는 곳과 고른 것
@MainActor
struct UndoTests {
    private let anywhere = NSRange(location: NSNotFound, length: 0)

    /// 빈 문단을 넣어 여러 쪽으로 늘린 보고서
    private func long(_ pick: Bench.Pick) throws -> Bench {
        let session = try Report.make()
        try session.run([EngineOperation("text.insert", ["at": "s1/p13", "text": .string(String(repeating: "\n", count: 160))])])
        let bench = Bench(session)
        bench.window.window?.setContentSize(NSSize(width: 1200, height: 700))
        bench.window.window?.contentView?.layoutSubtreeIfNeeded()
        try bench.pick(pick)
        return bench
    }

    private func show(_ y: CGFloat, _ bench: Bench) -> CGRect {
        bench.page.scroll(CGPoint(x: 0, y: y))
        return bench.page.visibleRect
    }

    private func rect(_ object: String, _ bench: Bench) throws -> CGRect {
        for page in 0..<bench.session.pageCount {
            if let own = bench.session.geometry(ofPage: page)?.objects.first(where: { $0.object == object }) { return bench.page.viewRect(PagePlace(page: page, rect: own.rect)) }
        }
        throw EngineError(reason: "\(object)가 없다")
    }

    @Test("메뉴와 도구 막대가 되돌릴 일의 이름을 말한다")
    func names() throws {
        let bench = try Bench.report(.cells("r2c1:r2c2"))
        let tip = { (id: CommandID) in CommandTable[id].name(in: bench.window.state) }
        #expect(tip("edit.redo") == "다시 실행")
        bench.window.perform("cell.merge")
        bench.window.refreshNow()
        #expect(tip("edit.undo") == "되돌리기: 셀 합치기" && tip("edit.redo") == "다시 실행")
        bench.page.undo(nil)
        bench.window.refreshNow()
        #expect(tip("edit.redo") == "다시 실행: 셀 합치기")
        // 엔진의 이름은 '글자 모양'이지만, 사람은 '진하게'를 눌렀다.
        try bench.pick(.text(Report.body, 0, 5))
        bench.window.perform("char.bold")
        bench.window.refreshNow()
        #expect(tip("edit.undo") == "되돌리기: \(CommandTable["char.bold"].name)")
        try bench.pick(.caret("s1/p3@0"))
        bench.page.insertText("가", replacementRange: anywhere)
        bench.window.refreshNow()
        #expect(tip("edit.undo") == "되돌리기: 입력")
    }

    @Test("개체를 끌거나 화살표로 옮긴 것은 '개체 옮기기'다")
    func moving() throws {
        let bench = try Bench.report(.object(Report.box))
        bench.page.doCommand(by: #selector(NSResponder.moveRight(_:)))
        #expect(bench.session.state?.undoName == "개체 옮기기")
    }

    @Test("되돌리면 고른 칸이 되살아나고, 크기를 바꾼 칸은 다시 실행해도 골라져 있다")
    func cells() throws {
        let bench = try Bench.report(.cells("r2c1:r3c2"))
        bench.page.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        bench.page.undo(nil)
        #expect(bench.session.context?.selected.cells == "r2c1:r3c2")
        bench.window.run(EngineCall(.tableResizeRows, with: ["from": 2, "to": 3, "height": "20mm"]))
        #expect(bench.session.context?.selected.cells == "r2c1:r3c2")
        bench.page.undo(nil)
        bench.page.redo(nil)
        #expect(bench.session.context?.selected.cells == "r2c1:r3c2")
    }

    @Test("바뀐 곳이 이미 보이면 커서가 멀리 있어도 화면이 그대로다")
    func staysPut() throws {
        let bench = try long(.caret("s1/p100@0"))
        try bench.session.run([EngineOperation("char.format", ["from": "s1/p3@0", "to": "s1/p3@5", "set": ["bold": true]])])
        try bench.pick(.caret("s1/p100@0"))
        let shown = show(0, bench)
        #expect(!shown.intersects(bench.page.viewRect(bench.session.caret).insetBy(dx: -1, dy: 0)))
        bench.page.undo(nil)
        #expect(bench.page.visibleRect == shown)
        bench.page.redo(nil)
        #expect(bench.page.visibleRect == shown)
    }

    @Test("바뀐 곳이 보이지 않으면 거기로 간다")
    func goesThere() throws {
        let bench = try long(.caret("s1/p100@0"))
        try bench.session.run([EngineOperation("char.format", ["from": "s1/p3@0", "to": "s1/p3@5", "set": ["bold": true]])])
        _ = show(bench.page.pageFrames[2].minY, bench)
        bench.page.undo(nil)
        #expect(bench.page.visiblePages.contains(0))
        #expect(bench.session.touched(near: 0...0).contains { bench.page.viewRect($0).intersects(bench.page.visibleRect) })
    }

    @Test("문서 전체를 바꾼 것이나 용지를 되돌려도 보던 쪽에 머문다", arguments: [("char.format", ["from": "s1/p1", "to": "s1/p173", "set": ["bold": true]]), ("page.setup", ["at": "s1/p1", "set": ["left": "40mm"]])] as [(String, [String: JSONValue])])
    func staysOnPage(command: String, params: [String: JSONValue]) throws {
        let bench = try long(.caret("s1/p1@0"))
        try bench.session.run([EngineOperation(command, params)])
        bench.page.refresh(contentChanged: true)
        try #require(bench.page.pageFrames.count > 3)
        let shown = show(bench.page.pageFrames[2].minY + 100, bench)
        bench.page.undo(nil)
        #expect(bench.page.visibleRect.minY == shown.minY)
    }

    @Test("보이는 빈 문단이 바뀐 것이면 화면이 그대로다")
    func emptyParagraph() throws {
        let bench = try long(.caret("s1/p13"))
        try bench.session.run([EngineOperation("text.insert", ["at": "s1/p60", "text": "가"])])
        bench.page.refresh(contentChanged: true)
        try bench.pick(.caret("s1/p13"))
        let place = try #require(bench.session.areas(from: "s1/p60@0", to: "s1/p60@1").first)
        let shown = show(bench.page.viewRect(place).midY - 300, bench)
        bench.page.undo(nil)
        #expect(bench.page.visibleRect.minY == shown.minY)
    }

    @Test("화살표로 옮기면 멀리 있는 커서가 아니라 고른 개체를 따라간다")
    func followsObject() throws {
        let bench = try long(.object(Report.box))
        // 종이에서 잰 자리를 주어 달린 문단과 떨어뜨린다.
        try bench.session.run([EngineOperation("object.format", ["object": .string(Report.box), "set": ["vertical": ["from": "paper", "align": "start", "offset": "270mm"]]])])
        try bench.pick(.object(Report.box))
        bench.page.setZoom(2)
        let own = try rect(Report.box, bench)
        let shown = show(own.midY - 200, bench)
        #expect(!shown.intersects(bench.page.viewRect(bench.session.caret).insetBy(dx: -1, dy: 0)), "커서도 보이면 시험이 뜻이 없다")
        bench.page.doCommand(by: #selector(NSResponder.moveRight(_:)))
        #expect(abs(bench.page.visibleRect.minY - shown.minY) < 1, "\(shown) → \(bench.page.visibleRect)")
        bench.page.undo(nil)
        #expect(abs(bench.page.visibleRect.minY - shown.minY) < 1)
        #expect(bench.session.context?.object?.object == Report.box)
    }

    @Test("편집 메뉴를 열면 지금 되돌릴 일의 이름이고, 본문이 받을 것이 아니면 이름만이다")
    func menu() throws {
        let menu = try #require(MainMenu.make(appName: "시험", keymap: Keymap()).items.first { $0.title == "편집" }?.submenu)
        let item = try #require(menu.items.first { ($0.representedObject as? MenuCommand)?.id == "edit.undo" })
        item.title = "되돌리기: 낡은 이름"
        menu.delegate?.menuNeedsUpdate?(menu)
        #expect(item.title == "되돌리기", "열린 문서 창이 없을 때")
    }
}
