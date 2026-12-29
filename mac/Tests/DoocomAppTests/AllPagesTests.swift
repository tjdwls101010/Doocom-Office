import AppKit
import Testing
@testable import DesignSystem
@testable import DoocomApp
@testable import DoocomKit

/// 모든 쪽 보기
@MainActor
@Suite(.serialized)
struct AllPagesTests {
    /// 쪽마다 한 줄씩 `count`쪽인 문서의 창
    private func open(_ count: Int, width: CGFloat = 1240) throws -> Bench {
        let session = try EngineSession(newDocument: "hwpx")
        try session.run([EngineOperation("text.insert", ["at": "s1/p1", "text": .string((1...count).map { "\($0)째 글" }.joined(separator: "\n"))])])
        if count > 1 { try session.run((2...count).map { EngineOperation("page.break", ["at": .string("s1/p\($0)")]) }) }
        try session.select(from: "s1/p1@0", to: "s1/p1@0")
        let bench = Bench(session)
        bench.resize(CGSize(width: width, height: 820))
        return bench
    }

    private func grid(_ bench: Bench) -> PageGrid { bench.window.workspace.grid }

    private func key(_ code: UInt16, _ text: String = "", _ flags: NSEvent.ModifierFlags = []) throws -> NSEvent {
        try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: 0, context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: code))
    }

    private func press(_ bench: Bench, page: Int, clicks: Int = 1) throws {
        let grid = grid(bench)
        let at = CGPoint(x: grid.frames[page].midX, y: grid.frames[page].midY)
        grid.mouseDown(with: try #require(NSEvent.mouseEvent(with: .leftMouseDown, location: grid.convert(at, to: nil), modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: clicks, pressure: 1)))
    }

    @Test("읽던 쪽이 골라진 채 보이는 자리에서 열리고, ⎋를 누르면 보던 자리와 배율과 커서 그대로다")
    func openAndBack() throws {
        let bench = try open(40)
        bench.window.go(toPage: 20)
        bench.page.scroll(CGPoint(x: bench.page.visibleRect.minX, y: bench.page.pageFrames[23].minY + 130))
        let (shown, zoom, place) = (bench.page.visibleRect, bench.page.zoom, bench.session.place)
        bench.window.perform("view.pages.all")
        let grid = grid(bench)
        #expect(grid.selected == 23 && grid.visibleRect.contains(grid.frames[23]) && bench.window.window?.firstResponder === grid)
        #expect(bench.window.workspace.scroll.isHidden && bench.window.workspace.ruler.isHidden)
        let columns = grid.frames.prefix { $0.minY == grid.frames[0].minY }.count
        #expect((4...5).contains(columns), "\(columns)쪽")
        grid.keyDown(with: try key(0x7C))
        grid.keyDown(with: try key(KeyStroke.escape.code, "\u{1b}"))
        #expect(!bench.window.options.allPages && bench.window.window?.firstResponder === bench.page)
        #expect(bench.page.zoom == zoom && bench.session.place == place)
        #expect(abs(bench.page.visibleRect.minY - shown.minY) < 1, "\(bench.page.visibleRect.minY) \(shown.minY)")
    }

    @Test("한 번 누르면 고르고, 두 번 누르거나 Return이면 그 쪽으로 간다")
    func going() throws {
        let bench = try open(12)
        bench.window.perform("view.pages.all")
        try press(bench, page: 5)
        #expect(grid(bench).selected == 5 && bench.window.options.allPages && bench.session.caret.page == 0)
        try press(bench, page: 5, clicks: 2)
        #expect(!bench.window.options.allPages && bench.session.caret.page == 5)
        #expect(bench.page.visibleRect.intersects(bench.page.pageFrames[5]))
        bench.window.perform("view.pages.all")
        #expect(grid(bench).selected == 5)
        grid(bench).keyDown(with: try key(0x7B))
        grid(bench).keyDown(with: try key(0x24, "\r"))
        #expect(bench.session.caret.page == 4)
        // 사이드바의 쪽 목록은 고르기만 하고, 찾은 곳은 본문에서 보인다.
        bench.window.perform("view.pages.all")
        bench.window.go(toPage: 8)
        #expect(grid(bench).selected == 8 && bench.window.options.allPages)
        bench.window.go(to: "s1/p11@0", "s1/p11@2")
        #expect(!bench.window.options.allPages && bench.session.caret.page == 10 && bench.page.visibleRect.intersects(bench.page.pageFrames[10]))
    }

    @Test("화살표와 Home·End·Page Up/Down과 수로 옮긴다")
    func keys() throws {
        let bench = try open(23)
        bench.window.perform("view.pages.all")
        let grid = grid(bench)
        let columns = grid.frames.prefix { $0.minY == grid.frames[0].minY }.count
        func go(_ code: UInt16, _ text: String = "") throws -> Int { grid.keyDown(with: try key(code, text)); return grid.selected }
        #expect(try go(0x7D) == columns)
        #expect(try go(0x7E) == 0)
        #expect(try go(0x7E) == 0)
        #expect(try go(0x77) == 22 && grid.visibleRect.contains(grid.frames[22]))
        #expect(try go(0x7C) == 22)
        #expect(try go(0x7D) == 22)
        #expect(try go(0x73) == 0)
        #expect(try go(0x79) >= columns)
        _ = try go(0x73)
        #expect(try go(0x12, "1") == 0)
        #expect(try go(0x1A, "7") == 16, "17쪽")
        // 마지막 줄이 짧으면 그 위에서 내려가도 마지막 쪽까지다.
        grid.select(columns * (22 / columns) - 1)
        #expect(try go(0x7D) == 22)
    }

    @Test("확대는 이 화면의 것이고 본문의 배율과 따로 기억한다. 가장 크게는 두 쪽이 나란하고, 고른 쪽은 화면에 남는다")
    func zooming() throws {
        let bench = try open(30)
        let body = bench.page.zoom
        bench.window.perform("view.pages.all")
        let grid = grid(bench)
        grid.select(17)
        let first = grid.shownZoom
        for _ in 0..<12 {
            bench.window.perform("view.zoom.in")
            #expect(grid.visibleRect.intersects(grid.frames[17]))
        }
        #expect(grid.frames.prefix { $0.minY == grid.frames[0].minY }.count == 2)
        #expect(bench.window.stateNow.zoom == grid.shownZoom && bench.page.zoom == body && bench.window.preferences.zoom == Double(body))
        for _ in 0..<20 { bench.window.perform("view.zoom.out") }
        #expect(grid.shownZoom < first && grid.visibleRect.contains(grid.frames[17]))
        #expect(bench.window.preferences.gridZoom == Double(grid.zoom))
        grid.setZoom(0.4)
        bench.window.perform("view.pages.all")
        #expect(bench.page.zoom == body)
        bench.window.perform("view.pages.all")
        #expect(grid.zoom == 0.4)
    }

    @Test("고치는 일은 받지 않고 까닭을 말하며, 되돌리기와 인쇄와 저장은 된다. 되돌린 곳의 쪽이 골라진다")
    func notForEditing() throws {
        let bench = try open(9)
        try bench.session.run([EngineOperation("text.insert", ["at": "s1/p8@0", "text": "더한 말 "])])
        bench.page.refresh(contentChanged: true)
        bench.window.perform("view.pages.all")
        let grid = grid(bench)
        grid.select(0)
        let recorded = bench.session.recorded
        for id in ["char.bold", "edit.paste", "edit.select-all", "table.insert", "view.zoom.width"] as [CommandID] {
            #expect(CommandTable[id].unavailable(in: bench.window.stateNow) == Need.allPages, "\(id.name)")
            bench.window.perform(id)
        }
        grid.keyDown(with: try key(0x00, "a"))
        #expect(bench.session.recorded == recorded && bench.window.workspace.status.message != nil)
        for id in ["edit.undo", "file.print", "file.save", "file.pdf", "edit.go-to"] as [CommandID] { #expect(CommandTable[id].unavailable(in: bench.window.stateNow) == nil, "\(id.name)") }
        bench.window.perform("edit.undo")
        #expect(bench.window.options.allPages && grid.selected == 7 && !bench.session.paragraphs.contains { $0.text.contains("더한 말") }, "\(bench.window.options.allPages) \(grid.selected) \(bench.session.caret.page) \(bench.window.workspace.status.message?.text ?? "")")
    }

    @Test("대화상자를 닫아도 초점은 이 화면이고, 리본과 속성 패널의 칸은 보이지 않는 선택을 고치지 못한다")
    func hiddenSelectionIsSafe() throws {
        let bench = try open(9)
        bench.window.setOptions(ViewOptions(inspector: true))
        try bench.pick(.text("s1/p3", 0, 2))
        bench.window.perform("view.pages.all")
        for id in [DialogID.goTo, .information] {
            bench.window.present(id)
            try #require(bench.window.dialog).close()
            #expect(bench.window.window?.firstResponder === grid(bench))
        }
        bench.settle()
        // 상태줄의 배율 칸은 이 화면의 것이라 쓸 수 있다.
        let fields = bench.window.workspace.descendants(NumberField.self).filter { !$0.isHiddenOrHasHiddenAncestor && $0 !== bench.window.workspace.status.percent }
        #expect(!fields.isEmpty && fields.allSatisfy { !$0.isEnabled })
        #expect(bench.window.state.locked == Need.allPages)
        // 돌아오면 다시 쓸 수 있다.
        bench.window.perform("view.pages.all")
        bench.settle()
        #expect(bench.window.workspace.descendants(NumberField.self).contains { $0.isEnabled })
    }

    @Test("찾는 말이 없으면 그대로 있고, 있으면 본문에서 보인다")
    func finding() throws {
        let bench = try open(9)
        bench.window.perform("view.pages.all")
        #expect(try !bench.window.findNext(FindQuery(text: "없는 말"), backward: false) && bench.window.options.allPages)
        #expect(throws: (any Error).self) { try bench.window.findNext(FindQuery(text: "(", usesPattern: true), backward: false) }
        #expect(bench.window.options.allPages)
        #expect(try bench.window.findNext(FindQuery(text: "7째"), backward: false) && !bench.window.options.allPages)
    }

    @Test("보이는 쪽의 그림은 기억할 만큼을 넘어도 버리지 않는다")
    func keepsWhatIsVisible() throws {
        let bench = try open(6)
        let pictures = PagePictures(source: bench.window)
        pictures.visible = [0, 1, 2, 3]
        // 한 장이 2400 × 3394 × 4바이트로 32MB쯤이다.
        for page in 0..<4 { pictures.make(page, width: 2400) }
        #expect((0..<4).allSatisfy { pictures.isSharp($0, width: 2400) })
        pictures.visible = [3]
        pictures.make(4, width: 2400)
        #expect(pictures.isSharp(3, width: 2400) && pictures.isSharp(4, width: 2400) && !pictures.isSharp(0, width: 2400))
    }

    @Test("쪽 아래에는 찍히는 번호가 있고, 화면을 읽어 주는 기능은 차례와 첫 줄을 읽는다")
    func numbers() throws {
        let bench = try open(4)
        try bench.session.run([
            EngineOperation("page.number", ["at": "s1/p1"]), EngineOperation("page.hide", ["at": "s1/p1", "page_number": true]),
            EngineOperation("number.restart", ["at": "s1/p2", "kind": "page", "number": 1]),
        ])
        bench.page.refresh(contentChanged: true)
        #expect(bench.session.printedNumbers == [nil, "1", "2", "3"])
        bench.window.perform("view.pages.all")
        let spoken = try #require(grid(bench).accessibilityChildren() as? [NSAccessibilityElement]).compactMap { $0.accessibilityLabel() }
        #expect(spoken.first == "1쪽, 4쪽 가운데, 번호 없음, 1째 글" && spoken.last == "4쪽, 4쪽 가운데, 찍히는 번호 3, 4째 글", "\(spoken)")
        // 한 쪽짜리에서도 열린다.
        let one = try open(1)
        one.window.perform("view.pages.all")
        #expect(grid(one).frames.count == 1)
    }

    @Test("610쪽에서도 첫 화면이 0.3초 안에 뜨고, 굴리는 동안 한 번에 16ms를 넘게 붙잡지 않는다")
    func longDocument() throws {
        let bench = try open(610)
        let clock = ContinuousClock()
        let grid = grid(bench)
        let opening = clock.measure {
            bench.window.perform("view.pages.all")
            bench.window.workspace.layoutSubtreeIfNeeded()
            grid.finishDrawing()
        }
        #expect(opening < .milliseconds(300), "\(opening)")
        var slowest = Duration.zero
        for page in stride(from: 30, to: 600, by: 45) { slowest = max(slowest, clock.measure { grid.select(page) }) }
        #expect(slowest < .milliseconds(16), "\(slowest)")
    }
}
