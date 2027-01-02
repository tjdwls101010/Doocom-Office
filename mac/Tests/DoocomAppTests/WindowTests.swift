import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 진짜 엔진에 이은 문서 창. 단축키·메뉴·⌘K·찾기가 본문까지 닿는가
@MainActor
struct WindowTests {
    let controller: DocumentWindowController
    private var view: PageView { controller.pageView }
    private var session: EngineSession { controller.session }
    private let anywhere = NSRange(location: NSNotFound, length: 0)

    init() throws {
        controller = DocumentWindowController(session: try EngineSession(opening: fixture("typing.hwpx")), preferences: Preferences(store: nil))
        controller.window?.makeFirstResponder(controller.pageView)
        try controller.session.select(from: "s1/p3@0", to: "s1/p3@0")
        controller.refreshNow()
    }

    private func press(_ code: UInt16, _ typed: String, _ modifiers: NSEvent.ModifierFlags = []) throws {
        let event = try #require(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: modifiers, timestamp: 0, windowNumber: 0, context: nil, characters: typed, charactersIgnoringModifiers: typed, isARepeat: false, keyCode: code
        ))
        if !view.performKeyEquivalent(with: event) { view.keyDown(with: event) }
    }

    @Test("한글 상태에서 친 단축키는 글자를 넣지 않고 기능을 부른다")
    func shortcutsDoNotType() throws {
        try press(0x25, "ㅣ", .option)
        #expect(session.paragraphText == "라마바")
        try press(0x2D, "ㅜ", .control)
        try press(0x07, "ㅌ")
        #expect(session.paragraphText == "라마바", "두 단계 단축키의 둘째 키가 본문에 찍혔다")
        #expect(session.state?.modified == false)
    }

    @Test("조합하던 글자는 기능을 부르기 전에 확정된다")
    func shortcutWhileComposing() throws {
        view.setMarkedText("한", selectedRange: NSRange(location: 1, length: 0), replacementRange: anywhere)
        try press(0x03, "ㄹ", .command)
        #expect(!view.hasMarkedText())
        #expect(session.paragraphText == "한라마바")
        #expect(controller.workspace.sidebar.pane == .find)
    }

    @Test("조합하는 동안 도구들이 상태를 다시 읽어도 조합이 이어진다")
    func composingSurvivesRefresh() {
        for text in ["ㅎ", "하", "한"] {
            view.setMarkedText(text, selectedRange: NSRange(location: 1, length: 0), replacementRange: anywhere)
            controller.refreshNow()
            controller.workspace.sidebar.reload()
            _ = view.accessibilityValue()
            #expect(view.hasMarkedText() && session.paragraphText == "라마바", "\(text)")
        }
        view.insertText("한", replacementRange: anywhere)
        #expect(session.paragraphText == "한라마바")
    }

    @Test("리본의 칸으로 바꿀 때에도 조합하던 글자가 먼저 확정된다")
    func runWhileComposing() {
        view.setMarkedText("한", selectedRange: NSRange(location: 1, length: 0), replacementRange: anywhere)
        controller.run(EngineCall(.textInsert, with: ["text": "!"]))
        #expect(!view.hasMarkedText())
        #expect(session.paragraphText == "한!라마바")
    }

    @Test("엔진이 아직 모르는 기능은 꺼진 채 이유를 보인다")
    func unavailable() {
        guard let missing = CommandTable.all.first(where: { !controller.state.engineCommands.isSuperset(of: $0.action.engineCommands) }) else { return }
        let item = MainMenu.item(missing, keymap: controller.keymap)
        #expect(!controller.validateMenuItem(item))
        #expect(item.toolTip == "아직 준비 중인 기능입니다")
        controller.perform(missing.id)
        #expect(session.state?.modified == false)
    }

    @Test("메뉴의 켜짐 표시는 지금 상태를 따른다")
    func checks() {
        let item = MainMenu.item(CommandTable["view.ruler"], keymap: controller.keymap)
        #expect(controller.validateMenuItem(item) && item.state == .on)
        controller.perform("view.ruler")
        _ = controller.validateMenuItem(item)
        #expect(item.state == .off)
        controller.workspace.layoutSubtreeIfNeeded()
        #expect(controller.workspace.ruler.isHidden)
    }

    @Test("⌘K를 열고 닫으면 초점이 본문으로 돌아온다")
    func palette() throws {
        try press(0x28, "ㅏ", .command)
        #expect(controller.workspace.isPaletteOpen)
        controller.workspace.closePalette()
        #expect(controller.window?.firstResponder === view)
        // 실제 크기로 바꾸는 기능을 이름으로 찾아 실행한다.
        view.setZoom(2)
        let palette = controller.workspace.openPalette(host: controller)
        palette.search("실제")
        #expect(palette.box.onKey?(#selector(NSResponder.insertNewline(_:))) == true)
        #expect(view.zoom == 1 && !controller.workspace.isPaletteOpen)
    }

    @Test("찾기는 진짜 본문에서 찾고, 고르면 그 글이 골라진다")
    func finding() throws {
        // 커서 뒤의 것부터 찾으므로 문서의 처음에서 시작한다.
        try session.select(from: "s1/p1@0", to: "s1/p1@0")
        controller.perform("edit.find")
        let pane = controller.workspace.sidebar.find
        pane.start(with: "문단")
        #expect(pane.matches.first?.before == "는 편집기다. 이 " || pane.matches.first?.before.hasSuffix("이 ") == true)
        // make.py의 긴 문단 둘에 한 번씩, 34글자 뒤에 있다.
        #expect(pane.matches.map(\.from) == ["s1/p2@34", "s1/p6@34"])
        pane.step(1)
        #expect((session.paragraphText as NSString).substring(with: session.paragraphSelection) == "문단")
        pane.step(1)
        pane.step(1)
        #expect(session.place?.from == "s1/p2@34", "끝에 닿으면 처음으로 돌아간다")
    }

    @Test("되돌리기 메뉴는 본문의 것을 되돌린다")
    func undo() {
        view.insertText("새 글", replacementRange: anywhere)
        controller.refreshNow()
        controller.perform("edit.undo")
        #expect(session.paragraphText == "라마바")
    }

    @Test("구성을 바꾸면 창에 바로 반영되고 다음 창도 따른다")
    func layouts() {
        controller.perform("view.compact")
        controller.workspace.layoutSubtreeIfNeeded()
        #expect(controller.workspace.ribbon.isHidden)
        #expect(controller.state.panels.inspector, "간결 구성에는 서식을 바꿀 속성 패널이 있어야 한다")
        #expect(controller.preferences.view.layout == .compact)
        controller.preferences.shortcuts = ["view.compact": ["⌃⌥M"]]
        #expect(controller.keymap.command(for: "⌃⌥M") == "view.compact")
    }

    @Test("한 창의 판과 배율과 구성은 다른 창을 바꾸지 않고, 다음에 여는 창이 따른다")
    func viewsAreOwn() throws {
        let open = { DocumentWindowController(session: try EngineSession(opening: fixture("typing.hwpx")), preferences: self.controller.preferences) }
        let other = try open()
        let before = (other.state.view, other.pageView.zoom)
        controller.perform("view.sidebar")
        controller.perform("view.compact")
        controller.perform("view.ruler")
        controller.pageView.setZoom(2)
        controller.refreshNow()
        other.refreshNow()
        #expect(other.state.view == before.0 && other.pageView.zoom == before.1)
        let next = try open()
        #expect(!next.state.view.sidebar && next.state.view.layout == .compact && !next.state.view.ruler && next.pageView.zoom == 2)
        // 다른 창에서 하나를 바꿔도 나머지는 마지막에 바꾼 것이 남는다.
        other.perform("view.ribbon.open")
        let last = try open()
        #expect(!last.state.view.ribbonOpen && !last.state.view.sidebar && last.state.view.layout == .compact)
    }

    @Test("내용은 제목 막대의 아래까지 깔리고, macOS가 탭으로 묶어도 막대가 나타나거나 내용이 내려오지 않는다")
    func contentUnderTheBar() throws {
        let (one, two) = (try Bench.report(), try Bench.report())
        for own in [one, two] { own.resize(CGSize(width: 1240, height: 700)) }
        let (window, view) = (try #require(one.window.window), one.window.workspace)
        let bar = { window.frame.height - window.contentLayoutRect.height }
        #expect(view.frame.height == window.frame.height && bar() > 20)
        #expect(view.convert(view.ribbon.bounds, from: view.ribbon).minY == bar())
        // 내용이 제목 막대의 뒤에 있어야 거기 놓인 단추가 보이고 눌린다. 모습을 바꿔도 그렇다.
        let obstacle = Look.obstacle
        defer { Look.obstacle = obstacle; Look.wear(.init(.solid)) }
        Look.obstacle = { nil }
        for style in Look.Style.allCases + [.solid] {
            Look.wear(.init(style))
            for own in [window, try #require(try Bench.report().window.window)] {
                own.layoutIfNeeded()
                let button = try #require((own.windowController as? DocumentWindowController)?.workspace.tools.button("view.sidebar"))
                let frame = try #require(own.contentView?.superview)
                let hit = frame.hitTest(frame.convert(button.convert(CGPoint(x: button.bounds.midX, y: button.bounds.midY), to: nil), from: nil))
                #expect(hit === button, "\(style) \(hit.map { "\(type(of: $0))" } ?? "없음")")
                #expect(own.isOpaque == (style == .solid))
            }
        }
        window.addTabbedWindow(try #require(two.window.window), ordered: .above)
        window.tabGroup?.selectedWindow = window
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.2))
        view.layoutSubtreeIfNeeded()
        one.window.refreshNow()
        #expect(view.convert(view.ribbon.bounds, from: view.ribbon).minY == TabBarView.height && window.titlebarAccessoryViewControllers.allSatisfy(\.isHidden))
        two.window.window?.close()
    }

    @Test("폭 맞춤은 창과 판의 폭을 따라가고, 직접 확대하면 풀리며, 다음 창이 따른다. 스크롤 막대가 늘 보이는 Mac에서도 그렇다", arguments: [NSScroller.Style.overlay, .legacy])
    func fitWidth(scrollers: NSScroller.Style) throws {
        let preferences = Preferences(store: nil)
        #expect(preferences.fit == .width, "처음 쓰는 사람은 종이가 창에 다 들어온 채로 연다")
        func window() throws -> DocumentWindowController {
            let own = DocumentWindowController(session: try Report.make(), preferences: preferences)
            own.workspace.scroll.scrollerStyle = scrollers
            own.window?.setContentSize(CGSize(width: 1240, height: 800))
            own.workspace.layoutSubtreeIfNeeded()
            own.refreshNow()
            return own
        }
        let own = try window()
        let view = own.pageView
        func isFitting() -> Bool { abs(view.zoom - view.fittingZoom(wholePage: false)) < 0.01 }
        #expect(isFitting() && own.state.fit == .width && view.zoom > 1)
        // 종이가 작아 숨어 있던 스크롤 막대가 폭을 맞추면서 나타나도, 남은 폭에 맞는다.
        view.setZoom(0.25)
        own.workspace.layoutSubtreeIfNeeded()
        own.refreshNow()
        #expect(own.workspace.scroll.verticalScroller?.isHidden == true || scrollers == .overlay)
        view.fit(.width)
        #expect(isFitting(), "\(view.zoom) \(view.fittingZoom(wholePage: false))")
        let wide = view.zoom
        own.perform("view.inspector")
        own.workspace.layoutSubtreeIfNeeded()
        #expect(isFitting() && view.zoom < wide, "판을 열면 남은 폭에 맞춘다")
        own.window?.setContentSize(CGSize(width: 900, height: 800))
        own.workspace.layoutSubtreeIfNeeded()
        #expect(isFitting())
        // 화면이 아주 넓어도 끝없이 커지지 않는다.
        own.window?.setContentSize(CGSize(width: 3400, height: 1200))
        own.workspace.layoutSubtreeIfNeeded()
        #expect(view.zoom == 2)
        own.refreshNow()
        // 어느 길로든 직접 확대하면 풀리고, 그 배율이 남는다.
        for zoom in [{ own.perform("view.zoom.actual") }, { own.workspace.status.onZoom(1) }, { view.setZoom(1, around: .zero) }] as [() -> Void] {
            view.fit(.width)
            own.refreshNow()
            #expect(own.state.fit == .width && preferences.fit == .width)
            zoom()
            own.refreshNow()
            #expect(view.fit == .none && own.state.fit == .none && preferences.fit == .none && preferences.zoom == 1)
            own.window?.setContentSize(CGSize(width: 1300, height: 800))
            own.workspace.layoutSubtreeIfNeeded()
            #expect(view.zoom == 1)
        }
        #expect(try window().pageView.zoom == 1)
        own.perform("view.zoom.width")
        #expect(try window().pageView.fit == .width)
        // 배율을 정해 쓰던 사람의 설정에는 폭 맞춤이 적혀 있지 않다.
        let store = try #require(UserDefaults(suiteName: "fit-\(UUID())"))
        store.set(1.5, forKey: "zoom")
        let old = Preferences(store: store)
        #expect(old.fit == .none && old.zoom == 1.5)
    }

    @Test("맞춤법 밑줄과 단축키는 앱의 것이라 열린 창이 모두 바로 따른다")
    func sharedSettings() throws {
        let other = DocumentWindowController(session: try EngineSession(opening: fixture("typing.hwpx")), preferences: controller.preferences)
        controller.perform("tools.spelling")
        #expect(!other.pageView.spelling.isOn && !other.state.spelling)
        controller.preferences.shortcuts = ["view.compact": ["⌃⌥M"]]
        #expect(other.keymap.command(for: "⌃⌥M") == "view.compact")
        #expect(!other.pageView.spelling.isOn)
    }

    @Test("속성 패널의 열림은 구성마다 따로 기억한다")
    func inspectors() throws {
        #expect(!controller.state.view.inspector)
        controller.perform("view.compact")
        #expect(controller.state.view.inspector)
        controller.perform("view.inspector")
        controller.perform("view.ribbon")
        controller.perform("view.inspector")
        #expect(controller.state.view.inspector)
        controller.perform("view.compact")
        #expect(!controller.state.view.inspector)
    }

    @Test("상태줄은 줄과 칸을 엔진이 말한 대로 보인다")
    func place() throws {
        try session.select(from: "s1/p3@2", to: "s1/p3@2")
        controller.refreshNow()
        #expect(controller.state.place.column == 3 && controller.state.place.section == 1)
        #expect(controller.state.paper?.left == 85.04)
    }

    @Test("인쇄는 종이마다 한 쪽씩, 종이 크기 그대로 놓는다")
    func printing() throws {
        let view = PrintView(session)
        var range = NSRange()
        #expect(view.knowsPageRange(&range) && range == NSRange(location: 1, length: session.pageCount))
        // make.py의 용지는 595.28 × 841.86pt다.
        #expect(view.rectForPage(1) == CGRect(x: 0, y: 0, width: 595.28, height: 841.86))
        let image = try Screen.shoot(view, "인쇄-첫 쪽", scale: 1)
        #expect(image.pixelsHigh == 841)
    }
}
