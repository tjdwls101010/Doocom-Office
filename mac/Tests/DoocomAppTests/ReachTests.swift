import AppKit
import Testing
@testable import DesignSystem
@testable import DoocomApp
@testable import DoocomKit

/// 키보드로 닿기와 누르는 곳의 크기
@MainActor
@Suite(.serialized)
struct ReachTests {
    private func open() throws -> Bench {
        let bench = Bench(try Report.make(), view: ViewOptions(sidebar: true, inspector: true))
        bench.resize(CGSize(width: 1400, height: 820))
        try bench.pick(.caret("s1/p3@0"))
        return bench
    }

    @Test("초점이 본문, 사이드바, 속성 패널을 돌고, 닫힌 판은 건너뛴다. 판을 닫으면 초점이 본문으로 온다")
    func panes() throws {
        let bench = try open()
        let (workspace, window) = (bench.window.workspace, try #require(bench.window.window))
        func here() -> String { FocusOrder.holds(workspace.sidebar, in: window) ? "사이드바" : FocusOrder.holds(workspace.inspector, in: window) ? "속성 패널" : window.firstResponder === bench.page ? "본문" : "\(String(describing: window.firstResponder))" }
        window.makeFirstResponder(bench.page)
        var seen: [String] = []
        for _ in 0..<3 {
            bench.window.perform("view.focus.next")
            seen.append(here())
        }
        #expect(seen == ["사이드바", "속성 패널", "본문"])
        bench.window.perform("view.focus.previous")
        #expect(here() == "속성 패널")
        bench.window.perform("view.inspector")
        workspace.layoutSubtreeIfNeeded()
        #expect(here() == "본문", "닫힌 판에 초점이 남지 않는다")
        bench.window.perform("view.focus.next")
        #expect(here() == "사이드바")
        workspace.sidebar.cancelOperation(nil)
        #expect(here() == "본문")
        bench.window.perform("view.sidebar")
        workspace.layoutSubtreeIfNeeded()
        bench.window.perform("view.focus.next")
        #expect(here() == "본문" && workspace.status.message != nil)
    }

    @Test("사이드바와 속성 패널에서 Tab은 그 안의 칸들을 돌아 처음으로 온다", arguments: [SidebarView.Pane.outline, .pages, .find])
    func tabLoop(pane: SidebarView.Pane) throws {
        let bench = try open()
        let workspace = bench.window.workspace
        workspace.sidebar.select(pane)
        workspace.layoutSubtreeIfNeeded()
        for panel in [workspace.sidebar, workspace.inspector] as [NSView] {
            FocusOrder.link(panel)
            let stops = FocusOrder.stops(in: panel)
            #expect(stops.count >= 2)
            var (now, seen): (NSView?, [NSView]) = (stops[0], [])
            for _ in stops { now.map { seen.append($0) }; now = now?.nextKeyView }
            #expect(now === stops[0] && Set(seen.map(ObjectIdentifier.init)).count == stops.count)
            #expect(stops.allSatisfy { $0.isDescendant(of: panel) && !$0.isHiddenOrHasHiddenAncestor })
        }
    }

    @Test("숫자 칸의 화살표를 누르고 있으면 이어서 바뀌고, 놓을 때 한 번만 보낸다. 누르는 곳은 그림보다 넓다")
    func holdingArrows() throws {
        var sent: [Double] = []
        let field = NumberField("크기", unit: .point, range: 0...100, refusal: .clamps) { sent.append($0) }
        field.frame = CGRect(x: 0, y: 0, width: 92, height: 24)
        field.layout()
        field.show(10)
        func mouse(_ type: NSEvent.EventType, x: CGFloat, y: CGFloat) throws -> NSEvent { try #require(NSEvent.mouseEvent(with: type, location: field.convert(CGPoint(x: x, y: y), to: nil), modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)) }
        field.mouseDown(with: try mouse(.leftMouseDown, x: 71, y: 4))
        field.mouseUp(with: try mouse(.leftMouseUp, x: 71, y: 4))
        #expect(sent == [11] && field.input.stringValue == "11 pt")
        field.mouseDown(with: try mouse(.leftMouseDown, x: 88, y: 20))
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.75))
        #expect(sent == [11] && field.input.stringValue != "11 pt" && field.input.stringValue != "10 pt", "누르는 동안 수가 보인다: \(field.input.stringValue)")
        field.mouseUp(with: try mouse(.leftMouseUp, x: 88, y: 20))
        #expect(sent.count == 2 && sent[1] < 10 && field.input.stringValue == Measure.text(sent[1], .point))
        // 글이 화살표 아래로 들어가지 않는다.
        #expect(field.input.frame.maxX <= 92 - 17)
    }

    @Test("눈금자의 손잡이는 8pt 안에서 잡히고, 둘이 가까우면 가까운 것이 잡힌다")
    func rulerGrips() throws {
        let bench = try open()
        try bench.session.run([EngineOperation("para.format", ["from": "s1/p3", "to": "s1/p3", "set": ["margin_left": "10pt", "tabs": ["stops": [["position": "22pt"], ["position": "100pt"]]]]])])
        bench.page.refresh(contentChanged: true)
        bench.window.refreshNow()
        let ruler = bench.window.workspace.ruler
        ruler.follow(pageLeft: 0, zoom: 1)
        let left = try #require(bench.window.state.paper).body.x
        #expect(ruler.handle(at: CGPoint(x: left + 107, y: 15)) == .tab(1) && ruler.handle(at: CGPoint(x: left + 109, y: 15)) == nil)
        #expect(ruler.handle(at: CGPoint(x: left + 14, y: 15)) == .left && ruler.handle(at: CGPoint(x: left + 18, y: 15)) == .tab(0))
    }
}
