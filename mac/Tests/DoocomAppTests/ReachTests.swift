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

    @Test("초점이 본문, 사이드바, 속성 패널, 탭 줄을 돌고, 닫힌 판은 건너뛴다. 판을 닫으면 초점이 본문으로 온다")
    func panes() throws {
        let bench = try open()
        let (workspace, window) = (bench.window.workspace, try #require(bench.window.window))
        func here() -> String { FocusOrder.holds(workspace.sidebar, in: window) ? "사이드바" : FocusOrder.holds(workspace.inspector, in: window) ? "속성 패널" : window.firstResponder === bench.page ? "본문" : window.firstResponder === workspace.tabs ? "탭 줄" : "\(String(describing: window.firstResponder))" }
        window.makeFirstResponder(bench.page)
        var seen: [String] = []
        for _ in 0..<4 {
            bench.window.perform("view.focus.next")
            seen.append(here())
        }
        #expect(seen == ["사이드바", "속성 패널", "탭 줄", "본문"])
        for _ in 0..<2 { bench.window.perform("view.focus.previous") }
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
        #expect(here() == "탭 줄", "판을 모두 닫아도 탭 줄은 있다")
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

    @Test("모든 목록에서 ⎋는 본문으로 돌아가고, 개요가 없는 문서에서도 초점이 보이는 것에 간다")
    func escapeFromLists() throws {
        let bench = try open()
        let window = try #require(bench.window.window)
        bench.window.perform("edit.find")
        bench.window.workspace.sidebar.find.use("문서")
        let escape = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: "\u{1b}", charactersIgnoringModifiers: "\u{1b}", isARepeat: false, keyCode: 0x35))
        for pane in [SidebarView.Pane.find, .outline, .pages] {
            bench.window.workspace.sidebar.select(pane)
            let list = try #require(bench.window.workspace.sidebar.descendants(SidebarList.self).first { !$0.isHiddenOrHasHiddenAncestor })
            window.makeFirstResponder(list.table)
            list.keyDown(with: escape)
            #expect(window.firstResponder === bench.page, "\(pane)")
        }
        let plain = Bench(try EngineSession(newDocument: "hwpx"), view: ViewOptions(sidebar: true))
        plain.resize(CGSize(width: 1240, height: 760))
        plain.window.workspace.sidebar.select(.outline)
        plain.window.perform("view.focus.next")
        let own = try #require(plain.window.window?.firstResponder as? NSView)
        #expect(own.isDescendant(of: plain.window.workspace.sidebar) && !own.isHiddenOrHasHiddenAncestor)
        // 속성 패널의 장을 바꾼 바로 뒤에도 Tab이 새 칸들을 돈다.
        let inspector = bench.window.workspace.inspector
        inspector.select(1)
        let stops = FocusOrder.stops(in: inspector)
        #expect(stops.first?.nextKeyView === stops[1] && stops.last?.nextKeyView === stops.first)
    }

    @Test("펼치는 칸은 누르는 순간 열리고, 그렇지 않은 단추는 놓을 때 한다")
    func opensOnPress() throws {
        func down(_ view: NSView) throws { view.mouseDown(with: try #require(NSEvent.mouseEvent(with: .leftMouseDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))) }
        let popUp = ChoiceField.popUp
        defer { ChoiceField.popUp = popUp }
        var opened: [String?] = []
        ChoiceField.popUp = { _, current, _, _ in opened.append(current?.title) }
        let choice = ChoiceField("정렬", [.init("left", "왼쪽"), .init("right", "오른쪽")]) { _ in }
        choice.show("right")
        try down(choice)
        #expect(opened == ["오른쪽"], "고른 것이 누른 자리에 온다")
        choice.isEnabled = false
        try down(choice)
        #expect(opened.count == 1)
        var acted = 0
        let menu = ToolButton("표", icon: nil, look: .menu) { button in acted += button.isHighlighted ? 1 : 100 }
        menu.opensMenu = true
        try down(menu)
        #expect(acted == 1 && !menu.isHighlighted, "여는 동안 눌린 모습이다")
    }

    @Test("탭은 누른 채 벗어나 놓으면 바뀌지 않는다")
    func tabCancels() throws {
        let strip = TabStrip(["개요", "쪽", "찾기"], fills: true) { _ in }
        strip.frame = CGRect(x: 0, y: 0, width: 240, height: 26)
        func go(_ steps: (NSEvent.EventType, CGFloat, CGFloat)...) throws {
            for (type, x, y) in steps {
                let event = try #require(NSEvent.mouseEvent(with: type, location: strip.convert(CGPoint(x: x, y: y), to: nil), modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
                switch type { case .leftMouseDown: strip.mouseDown(with: event); case .leftMouseDragged: strip.mouseDragged(with: event); default: strip.mouseUp(with: event) }
            }
        }
        try go((.leftMouseDown, 120, 13))
        #expect(strip.selected == 0, "놓을 때 바뀐다")
        try go((.leftMouseDragged, 120, 90), (.leftMouseUp, 120, 90))
        #expect(strip.selected == 0)
        try go((.leftMouseDown, 120, 13), (.leftMouseDragged, 200, 13), (.leftMouseUp, 200, 13))
        #expect(strip.selected == 0, "다른 장에서 놓아도 그만둔 것이다")
        try go((.leftMouseDown, 120, 13), (.leftMouseDragged, 120, 90), (.leftMouseDragged, 120, 13), (.leftMouseUp, 120, 13))
        #expect(strip.selected == 1)
    }

    @Test("시스템의 키보드 탐색이 켜져 있으면 속성 패널의 단추에도 Tab으로 간다")
    func keyboardNavigation() throws {
        let bench = try open()
        let inspector = bench.window.workspace.inspector
        inspector.select(0)
        #expect(!FocusOrder.stops(in: inspector).contains { $0 is ToolButton })
        defer { KeyboardNavigation.isOn = { false } }
        KeyboardNavigation.isOn = { true }
        inspector.select(1)
        inspector.select(0)
        let stops = FocusOrder.stops(in: inspector)
        #expect(stops.contains { ($0 as? ToolButton)?.title == "진하게" } && stops.contains { $0 is FontField })
        #expect(stops.last?.nextKeyView === stops.first)
    }

    @Test("⌘K의 목록은 어느 창에서나 줄 높이의 배수로 끝난다")
    func paletteEndsOnARow() throws {
        let bench = try open()
        for height in [300, 471, 520, 820] as [CGFloat] {
            bench.resize(CGSize(width: 1000, height: height))
            bench.window.perform("view.palette")
            let palette = try #require(bench.window.workspace.descendant(PaletteView.self))
            palette.layoutSubtreeIfNeeded()
            let scroll = try #require(palette.descendant(NSScrollView.self))
            let table = try #require(palette.descendant(NSTableView.self))
            #expect(scroll.frame.height.truncatingRemainder(dividingBy: table.rowHeight) == 0 && scroll.frame.height >= table.rowHeight, "\(height): \(scroll.frame.height)")
            #expect(bench.window.workspace.bounds.contains(palette.frame), "\(height): \(palette.frame)")
            bench.window.workspace.closePalette()
        }
    }

    @Test("속성 패널의 칸들은 늘 보이는 스크롤 막대가 있을 때만 그만큼 좁아지고, 가려지지 않는다")
    func inspectorKeepsClearOfTheScroller() throws {
        let bench = try open()
        let inspector = bench.window.workspace.inspector
        let scroll = try #require(inspector.descendant(NSScrollView.self))
        for index in 0..<4 {
            inspector.select(index)
            for style in [NSScroller.Style.overlay, .legacy] {
                (scroll.scrollerStyle, scroll.autohidesScrollers) = (style, style == .overlay)
                inspector.layoutSubtreeIfNeeded()
                scroll.tile()
                inspector.layoutSubtreeIfNeeded()
                let room = scroll.contentView.bounds.width
                #expect(style == .overlay ? room == InspectorView.width : room < InspectorView.width - 10)
                let holder = try #require(scroll.documentView)
                #expect(holder.frame.width == room)
                for view in holder.descendants(NSControl.self) where !(view is NSTextField) || (view as? NSTextField)?.isEditable == true {
                    let frame = view.convert(view.bounds, to: holder)
                    #expect(frame.maxX <= room - Space.medium + 0.5 && frame.minX >= Space.medium - 0.5, "\(index) \(style.rawValue) \(type(of: view)): \(frame)")
                }
            }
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
        // 끝에 닿으면 더 세지 않고, 섞인 값에서는 얼마나 바꿀지 보인다. 칸이 사라지면 그만둔다.
        field.show(99)
        field.mouseDown(with: try mouse(.leftMouseDown, x: 88, y: 4))
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.8))
        field.mouseUp(with: try mouse(.leftMouseUp, x: 88, y: 4))
        #expect(sent.last == 100)
        var asked: [Double] = []
        field.adjust = { asked.append($0); return true }
        field.show(nil)
        field.mouseDown(with: try mouse(.leftMouseDown, x: 88, y: 4))
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.55))
        // 모두에 같은 값이 들어가는 칸은 그 값을, 저마다 옮기는 칸은 옮길 만큼을 보인다.
        #expect(!field.input.stringValue.isEmpty && !field.input.stringValue.hasPrefix("+"))
        field.viewDidMoveToWindow()
        field.movesEach = true
        field.show(nil)
        field.mouseDown(with: try mouse(.leftMouseDown, x: 88, y: 4))
        #expect(field.input.stringValue.hasPrefix("+"))
        field.viewDidMoveToWindow()
        field.mouseUp(with: try mouse(.leftMouseUp, x: 88, y: 4))
        #expect(asked.isEmpty)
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
