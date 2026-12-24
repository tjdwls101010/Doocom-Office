import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 리본·속성 패널·상태줄이 상태를 보여 주고 일을 맡기는가
@MainActor
struct ChromeTests {
    @Test("리본의 모든 탭은 어느 폭에서도 잘리거나 겹치지 않는다", arguments: [CGFloat(720), 1000, 1240, 1600])
    func ribbonFits(width: CGFloat) throws {
        var state = DocumentState.sample
        state.context.object = .init(at: "s1/p5/o1", kind: "picture")
        let ribbon = RibbonView(host: FakeHost(state))
        for index in RibbonLayout.tabs.indices {
            ribbon.select(index)
            ribbon.frame = CGRect(x: 0, y: 0, width: width, height: ribbon.intrinsicContentSize.height)
            let surface = Surface(Palette.chrome)
            surface.frame = ribbon.frame
            surface.addSubview(ribbon)
            surface.appearance = NSAppearance(named: .aqua)
            ribbon.layoutSubtreeIfNeeded()
            #expect(Screen.faults(in: ribbon).isEmpty, "\(RibbonLayout.tabs[index].title) \(width): \(Screen.faults(in: ribbon))")
            #expect((ribbon.subviews.map(\.frame.maxX).max() ?? 0) <= width, "\(RibbonLayout.tabs[index].title)이 창 밖으로 나갔다")
            if width == 1240 { try Screen.shoot(surface, "부품-리본-\(RibbonLayout.tabs[index].title)") }
        }
    }

    @Test("창 전체가 두 구성, 밝음과 어둠, 세 폭에서 잘리거나 겹치지 않는다", arguments: ChromeLayout.allCases, [CGFloat(1000), 1240, 1600])
    func windowFits(layout: ChromeLayout, width: CGFloat) throws {
        for (look, appearance) in Screen.appearances {
            var state = DocumentState.sample
            state.view.layout = layout
            state.view.inspector = layout == .compact
            state.panels = PanelRule.visible(state.view, width: width)
            let window = try FakeWindow(state, size: CGSize(width: width, height: 760), appearance: appearance)
            #expect(Screen.faults(in: window.workspace).isEmpty, "\(layout) \(width): \(Screen.faults(in: window.workspace))")
            try Screen.shoot(window.frame, "창-\(layout == .ribbon ? "리본" : "간결")-\(look)-\(Int(width))")
        }
    }

    @Test("좁으면 덜 중요한 판부터 접고, 넓어지면 돌아온다")
    func panelsFold() {
        var options = ViewOptions(layout: .ribbon, sidebar: true, inspector: true)
        #expect(PanelRule.visible(options, width: 1240) == Panels(sidebar: true, inspector: true))
        #expect(PanelRule.visible(options, width: 1000) == Panels(sidebar: true, inspector: false))
        #expect(PanelRule.visible(options, width: 700) == Panels(sidebar: false, inspector: false))
        options.layout = .compact
        #expect(PanelRule.visible(options, width: 1000) == Panels(sidebar: false, inspector: true), "간결 구성에서는 속성 패널이 서식의 전부다")
        options.favored = .sidebar
        #expect(PanelRule.visible(options, width: 1000) == Panels(sidebar: true, inspector: false), "마지막에 연 판이 남는다")
        #expect(PanelRule.visible(options, width: 640) == Panels(sidebar: false, inspector: false))
    }

    @Test("⌘K 판, 찾기, 쪽 축소판, 속성 패널의 나머지 장, 아직 준비 중인 상태")
    func otherFaces() throws {
        func shoot(_ name: String, _ state: DocumentState = .sample, _ prepare: (FakeWindow) -> Void) throws {
            for (look, appearance) in Screen.appearances {
                let own = try FakeWindow(state, size: CGSize(width: 1240, height: 760), appearance: appearance)
                prepare(own)
                own.frame.layoutSubtreeIfNeeded()
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
                try Screen.shoot(own.frame, "창-\(name)-\(look)")
            }
        }
        try shoot("기능 검색") { $0.workspace.openPalette(host: $0.host).search("ㅈㄱ") }
        try shoot("기능 검색-처음") { $0.workspace.openPalette(host: $0.host) }
        try shoot("찾기") {
            $0.workspace.sidebar.select(.find)
            $0.workspace.sidebar.find.start(with: "글자")
        }
        var table = DocumentState.sample
        table.view.inspector = true
        table.panels.inspector = true
        table.context = SelectionContext(table: "s1/p4/t1", cells: [2, 3])
        try shoot("표", table) {
            $0.workspace.sidebar.select(.pages)
            $0.workspace.ribbon.select(titled: "표")
            $0.workspace.inspector.select(3)
        }
        var paragraph = DocumentState.sample
        paragraph.view.inspector = true
        paragraph.panels.inspector = true
        paragraph.para?.values["align"] = .null
        paragraph.char?.values["bold"] = .null
        paragraph.char?.values["font"] = .null
        try shoot("섞인 값", paragraph) { $0.workspace.inspector.select(1) }
        // 지금 엔진이 주는 것만으로 본 모습
        var now = DocumentState()
        now.engine = DocumentState.sample.engine
        now.engineCommands = [.textInsert, .textDelete]
        now.paper = DocumentState.sample.paper
        now.view.inspector = true
        now.panels.inspector = true
        try shoot("준비 중", now) { $0.source.outline = nil; $0.workspace.sidebar.reload() }
    }

    @Test("단추와 칸은 명령을 부르고, 값은 단위를 읽어 보낸다")
    func controls() throws {
        let host = FakeHost()
        let controls = ControlSet(host: host)
        controls.button("char.bold").performClick(nil)
        #expect(host.performed == ["char.bold"])
        let size = try #require(controls.field(.size) as? NumberField)
        #expect(size.value == 11)
        size.input.stringValue = "5mm"
        size.controlTextDidEndEditing(Notification(name: NSControl.textDidEndEditingNotification))
        // 5mm = 14.17pt
        #expect(host.ran.first?.0 == .charShape)
        #expect(abs((host.ran.first?.1["size_pt"]?.number ?? 0) - 14.1732) < 0.001)
        size.input.stringValue = "엉뚱한 말"
        size.controlTextDidEndEditing(Notification(name: NSControl.textDidEndEditingNotification))
        #expect(host.ran.count == 1, "읽을 수 없는 값은 보내지 않는다")
    }

    @Test("켜짐·섞임·꺼진 이유가 화면을 읽어 주는 사람에게도 전해진다")
    func buttonStates() {
        let host = FakeHost()
        let controls = ControlSet(host: host)
        let bold = controls.button("char.bold")
        #expect(bold.state == .on && bold.accessibilityValue() as? String == "켬" && bold.accessibilityLabel() == "진하게")
        host.state.char?.values["bold"] = .null
        controls.update(host.state)
        #expect(bold.state == .mixed && bold.accessibilityValue() as? String == "섞임")
        host.state.engineCommands = []
        controls.update(host.state)
        #expect(!bold.isEnabled && bold.accessibilityHelp() == "아직 준비 중인 기능입니다")
    }

    @Test("눈금자에서 끈 자리가 여백과 들여쓰기가 된다")
    func ruler() throws {
        let ruler = RulerView()
        ruler.frame = CGRect(x: 0, y: 0, width: 800, height: RulerView.height)
        let window = NSWindow(contentRect: ruler.frame, styleMask: [.titled], backing: .buffered, defer: true)
        window.contentView = ruler
        var state = DocumentState.sample
        // 왼쪽 여백 30mm = 85.04pt, 왼쪽 0, 첫 줄 10pt
        state.para?.values["tabs"] = [["at_pt": 100, "kind": "left"]]
        ruler.update(state)
        ruler.follow(pageLeft: 100, zoom: 1)
        var changes: [RulerView.Change] = []
        ruler.onChange = { changes.append($0) }
        func drag(_ from: CGPoint, to: CGPoint, _ modifiers: NSEvent.ModifierFlags = []) throws {
            func event(_ type: NSEvent.EventType, _ point: CGPoint) throws -> NSEvent {
                try #require(NSEvent.mouseEvent(with: type, location: ruler.convert(point, to: nil), modifierFlags: modifiers, timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
            }
            ruler.mouseDown(with: try event(.leftMouseDown, from))
            ruler.mouseDragged(with: try event(.leftMouseDragged, to))
            ruler.mouseUp(with: try event(.leftMouseUp, to))
        }
        // 첫 줄을 본문 왼쪽에서 20mm(56.69pt) 떨어진 곳으로
        try drag(CGPoint(x: 195.04, y: 4), to: CGPoint(x: 100 + 85.04 + 56.9, y: 4))
        #expect(changes.last == .paragraph(["indent_pt": 56.69]))
        // 나머지 줄을 10mm로. 첫 줄은 제자리에 남는다: 10 - 28.35 = -18.35
        try drag(CGPoint(x: 185.04, y: 18), to: CGPoint(x: 185.04 + 28.2, y: 18))
        #expect(changes.last == .paragraph(["left_pt": 28.35, "indent_pt": -18.35]))
        try drag(CGPoint(x: 285.04, y: 18), to: CGPoint(x: 185.04 + 85, y: 18))
        #expect(changes.last == .tabs([["at_pt": 85.04, "kind": "left"]]))
        // 엔진이 모르면 끌리지 않는다.
        state.engineCommands = []
        ruler.update(state)
        #expect(ruler.handle(at: CGPoint(x: 195.04, y: 4)) == nil)
    }
}
