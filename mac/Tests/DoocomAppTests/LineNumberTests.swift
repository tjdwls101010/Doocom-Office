import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 여백의 줄 번호: 켜고 끄기, 상태줄과 같은 수, 좁은 자리, 두컴 AI의 번호와 비키기, 화면에만 있는가
@MainActor
struct LineNumberTests {
    @Test("처음에는 꺼져 있고, 보기 메뉴로 켜면 새 창과 다음 실행에도 남는다")
    func toggling() throws {
        let store = try #require(UserDefaults(suiteName: "lines-\(UUID().uuidString)"))
        let preferences = Preferences(store: store)
        let window = DocumentWindowController(session: try Report.make(), preferences: preferences)
        #expect(!window.options.lineNumbers && !window.pageView.lineNumbers.isOn)
        let command = CommandTable["view.line-numbers"]
        #expect(command.name == "줄 번호" && command.check?(window.state) == .off)
        window.act(.toggleLineNumbers)
        #expect(window.pageView.lineNumbers.isOn && command.check?(window.state) == .on)
        #expect(Preferences(store: store).view.lineNumbers)
        // 새 창은 켠 채로 열린다.
        #expect(DocumentWindowController(session: try Report.make(), preferences: Preferences(store: store)).pageView.lineNumbers.isOn)
        // 설정의 상자는 눈금자 옆에 있다.
        let box = try #require(LooksPane(preferences: preferences).descendants(NSButton.self).first { $0.title == "줄 번호 보이기" || $0.accessibilityLabel() == "줄 번호 보이기" })
        box.performClickAction()
        #expect(!preferences.view.lineNumbers)
    }

    @Test("커서를 둔 줄의 번호가 상태줄의 줄과 같다. 표를 지나도 같다")
    func sameAsStatus() throws {
        let bench = try Bench.report()
        let lines = bench.session.lineNumbers(onPage: 0)
        #expect(lines.map(\.number) == Array(1...lines.count))
        var seen = 0
        for at in 1...13 {
            try bench.pick(.caret("s1/p\(at)@0"))
            guard bench.window.state.page == 1 else { continue }
            let caret = bench.session.caret
            let own = try #require(lines.first { $0.number == bench.window.state.place.line })
            #expect(caret.rect.minY - 1 <= own.baseline && own.baseline <= caret.rect.maxY + 1, "\(at): \(own.number)번 \(own.baseline) \(caret.rect)")
            seen += 1
        }
        #expect(seen > 10)
        // 칸 안에서는 그 칸의 첫 줄이다.
        try bench.pick(.caret("\(Report.table)/r2c1/p1@0"))
        #expect(bench.window.state.place.line == 1)
    }

    @Test("자리가 모자라면 다섯 줄마다만 두고, 두컴 AI의 번호와 겹치면 그 왼쪽으로 비킨다")
    func placing() throws {
        let line = { NumberedLine(number: $0, left: 100, room: $1, baseline: Double($0) * 20) }
        let numbers = { (room: Double) in LineNumbers.places((1...12).map { line($0, room) }, zoom: 1, origin: .zero, avoiding: []).map(\.number) }
        #expect(numbers(85) == Array(1...12) && numbers(16) == [5, 10])
        #expect(numbers(11) == [5] && numbers(6).isEmpty, "들어가지 않는 번호는 앞 단의 글을 덮으므로 두지 않는다")
        // 작게 줄여 줄이 번호보다 촘촘해져도 다섯 줄마다만 둔다.
        #expect(LineNumbers.places((1...12).map { line($0, 85) }, zoom: 0.25, origin: .zero, avoiding: []).map(\.number) == [5, 10])
        let free = LineNumbers.places([line(3, 85)], zoom: 2, origin: CGPoint(x: 10, y: 30), avoiding: [])[0].rect
        #expect(free.maxX == 10 + 200 - 12 && free.minY < 30 + 120 && free.maxY > 30 + 120)
        let badge = CGRect(x: free.minX - 8, y: free.midY - 8, width: 16, height: 16)
        let moved = LineNumbers.places([line(3, 85)], zoom: 2, origin: CGPoint(x: 10, y: 30), avoiding: [badge])[0].rect
        #expect(moved.maxX == badge.minX - 2 && moved.minY == free.minY && !moved.intersects(badge))
        // 비킬 자리가 없으면 두컴 AI의 번호만 남는다.
        #expect(LineNumbers.places([line(3, 12)], zoom: 2, origin: CGPoint(x: 10, y: 30), avoiding: [badge]).isEmpty)
    }

    @Test("켜도 본문, 인쇄할 쪽, 쪽 목록의 그림이 그대로이고 문서가 고쳐지지 않는다. 화면을 읽는 기능은 번호를 읽지 않는다")
    func onlyOnScreen() throws {
        let bench = try Bench.report()
        bench.resize(CGSize(width: 1240, height: 900))
        func shot() throws -> Data {
            let map = try #require(bench.page.bitmapImageRepForCachingDisplay(in: bench.page.visibleRect))
            bench.page.cacheDisplay(in: bench.page.visibleRect, to: map)
            return try #require(map.tiffRepresentation)
        }
        let folder = FileManager.default.temporaryDirectory
        func printed() throws -> Data {
            let file = folder.appending(path: "\(UUID().uuidString).png")
            defer { try? FileManager.default.removeItem(at: file) }
            try bench.session.printed().exportPNG(page: 0, dpi: 72, to: file)
            return try Data(contentsOf: file)
        }
        let (screen, paper, spoken, recorded) = (try shot(), try printed(), bench.page.accessibilityValue() as? String, bench.session.recorded)
        bench.window.act(.toggleLineNumbers)
        #expect(try shot() != screen && printed() == paper)
        #expect(bench.page.accessibilityValue() as? String == spoken && bench.session.recorded == recorded)
        try Screen.shoot(bench.window.workspace, "본문-줄 번호")
        bench.window.act(.toggleLineNumbers)
        #expect(try shot() == screen)
    }
}

extension NSButton {
    /// 시험에서 `performClick`은 실행 고리를 멈춘다.
    fileprivate func performClickAction() {
        state = state == .on ? .off : .on
        sendAction(action, to: target)
    }
}
