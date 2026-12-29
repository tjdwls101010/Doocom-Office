import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 설정, 첫 화면, 도움말
@MainActor
struct AppWindowTests {
    private func check(_ view: NSView, _ name: String) throws {
        for (look, appearance) in Screen.appearances {
            // 목록은 창에 있어야 줄을 만든다.
            let window = NSWindow(contentRect: view.frame, styleMask: [.titled, .closable], backing: .buffered, defer: true)
            window.contentView = view
            window.appearance = NSAppearance(named: appearance)
            view.layoutSubtreeIfNeeded()
            RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
            #expect(Screen.faults(in: view).isEmpty, "\(name): \(Screen.faults(in: view))")
            try Screen.shoot(view, "앱-\(name)-\(look)")
        }
    }

    @Test("첫 화면")
    func start() throws {
        let day = Date(timeIntervalSinceNow: -86400)
        let recents = ["2026년 사업 추진 계획.hwpx", "회의록(12월 3주).hwp", "출장 신청서 양식.hwp"].enumerated().map { StartView.Recent(url: URL(filePath: "/Users/someone/Documents/업무/2026/\($0.element)"), modified: day.addingTimeInterval(Double($0.offset) * -200_000)) }
        try check(StartView(recents: recents), "첫 화면")
        try check(StartView(recents: []), "첫 화면-처음")
    }

    @Test("이름의 앞을 치면 그 문서가 골라진다. 두벌식의 낱자와 첫소리와 영어를 모두 안다")
    func typingNames() {
        let names = ["2026년 사업 추진 계획.hwpx", "회의록(12월).hwp", "Report.hwp", "값과 몫.hwpx", "사업 회의.hwp"]
        for (typed, row) in [("ㅎㅗㅣㅇㅡㅣ", 1), ("ㅎㅇㄹ", 1), ("ㅎ", 1), ("rep", 2), ("ㄱㅏㅂㅅ", 3), ("ㅅㅏㅇㅓㅂ", 4), ("20", 0), ("추진", 0)] { #expect(Hangul.first(typed: typed, in: names) == row, "\(typed)") }
        #expect(Hangul.first(typed: "ㅎㅇ", in: names.map(\.decomposedStringWithCanonicalMapping)) == 1, "Finder의 이름은 풀어쓴 한글일 때가 많다")
        #expect(Hangul.first(typed: "ㅋㅋ", in: names) == nil && Hangul.first(typed: "", in: names) == nil)
    }

    @Test("첫 화면은 첫 줄에 초점을 두고 Return으로 연다. 문서 창이 나타나야 닫히고, 다시 불러도 창은 하나다")
    func startKeys() throws {
        let picture = StartView.picture
        defer { StartView.picture = picture }
        var asked: [String] = []
        StartView.picture = { url, _, done in asked.append(url.lastPathComponent); done(NSImage(size: CGSize(width: 38, height: 52))) }
        let recents = ["가.hwpx", "나.hwp", "다.hwp"].map { StartView.Recent(url: URL(filePath: "/tmp/\($0)"), modified: nil) }
        let view = StartView(recents: recents)
        let window = NSWindow(contentRect: view.frame, styleMask: [.titled], backing: .buffered, defer: true)
        window.contentView = view
        view.layoutSubtreeIfNeeded()
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
        let table = try #require(view.start as? NSTableView)
        #expect(table.selectedRow == 0 && Set(asked) == ["가.hwpx", "나.hwp", "다.hwp"])
        var opened: [String] = []
        view.onRecent = { opened.append($0.lastPathComponent) }
        func press(_ code: UInt16, _ text: String) throws { table.keyDown(with: try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: code))) }
        try press(0x24, "\r")
        try press(0x25, "ㄷ")
        try press(0x24, "\r")
        #expect(opened == ["가.hwpx", "다.hwp"])
        #expect(table.menu?.items.map(\.title) == ["열기", "Finder에서 보기"])
        // 창은 하나다.
        let app = AppDelegate(preferences: Preferences(store: nil))
        app.show("첫 화면", isFresh: true) { StartView(recents: recents) }
        let first = try #require(app.panel("첫 화면"))
        defer { first.close() }
        app.show("첫 화면", isFresh: true) { StartView(recents: []) }
        #expect(app.panel("첫 화면") === first && (first.contentView as? StartView)?.start is NSButton)
    }

    /// 뒤에서 여는 템플릿을 기다린다.
    private func wait(_ isDone: () -> Bool) {
        let end = Date(timeIntervalSinceNow: 20)
        while !isDone(), Date() < end { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01)) }
    }

    @Test("갤러리")
    func gallery() throws {
        for template in Template.all {
            let view = TemplateGallery(returns: template.key != "plan", onStart: { _ in }, onLeave: {})
            let table = try #require(view.start as? NSTableView)
            let window = NSWindow(contentRect: view.frame, styleMask: [.titled, .closable], backing: .buffered, defer: true)
            window.contentView = view
            table.selectRowIndexes([try #require((table as? NamedList)?.names.firstIndex(of: template.name))], byExtendingSelection: false)
            wait { view.descendants(NSView.self).contains { $0.accessibilityLabel()?.hasPrefix("\(template.name) 미리 보기") == true } }
            try check(view, "갤러리-\(template.key)")
        }
    }

    @Test("갤러리는 글쇠만으로 고르고 연다. 첫 화면에서 왔으면 그 칸으로 돌아가고, 메뉴로 바로 왔으면 닫힌다")
    func galleryKeys() throws {
        func press(_ view: NSView, _ code: UInt16, _ text: String) throws { view.keyDown(with: try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: code))) }
        let app = AppDelegate(preferences: Preferences(store: nil))
        app.act(.templates)
        let window = try #require(app.panel(Brand.current.name))
        defer { window.close() }
        let alone = try #require(window.contentView as? TemplateGallery)
        #expect(!alone.descendants(ToolButton.self).contains { $0.title == "템플릿" }, "돌아갈 첫 화면이 없다")
        try press(try #require(alone.start), 0x35, "\u{1b}")
        #expect(!window.isVisible)
        // 첫 화면에서 들어간 길
        app.act(.start)
        (window.contentView as? StartView)?.onTemplates()
        let gallery = try #require(window.contentView as? TemplateGallery)
        #expect(window.isVisible && window.firstResponder === gallery.start && gallery.descendants(ToolButton.self).contains { $0.title == "템플릿" })
        app.act(.templates)
        #expect(window.contentView === gallery, "보던 것을 다시 만들지 않는다")
        try press(try #require(gallery.start), 0x35, "\u{1b}")
        let start = try #require(window.contentView as? StartView)
        #expect((window.firstResponder as? NSButton)?.title == "템플릿에서 시작하기" && window.firstResponder === start.start)
        // 고르는 글쇠
        var picked: [String] = []
        let view = TemplateGallery(returns: false, onStart: { picked.append($0.key) }, onLeave: {})
        let holder = NSWindow(contentRect: view.frame, styleMask: [.titled], backing: .buffered, defer: true)
        holder.contentView = view
        view.layoutSubtreeIfNeeded()
        let table = try #require(view.start as? NSTableView)
        try press(table, 0x24, "\r")
        try press(table, 0x7D, "\u{F701}")
        try press(table, 0x24, "\r")
        try press(table, 0x05, "ㅎ")
        try press(table, 0x24, "\r")
        #expect(picked == ["short-report", "plan", "minutes"])
        let begin = try #require(view.descendant(PushButton.self))
        begin.sendAction(begin.action, to: begin.target)
        #expect(begin.keyEquivalent == "\r" && picked.last == "minutes" && picked.count == 4)
        // 목록의 빈 곳을 눌러도 고른 것이 남는다.
        table.deselectAll(nil)
        #expect(table.selectedRow >= 0)
        // 좌우 글쇠는 쪽을 넘긴다. 초점이 단추에 있어도 위아래는 템플릿이다.
        table.selectRowIndexes([3], byExtendingSelection: false)
        let paper = try #require(view.descendants(NSScrollView.self).last?.documentView)
        func page(_ number: Int, of count: Int, _ name: String) -> Bool { paper.accessibilityLabel() == "\(name) 미리 보기, 모두 \(count)쪽 가운데 \(number)쪽" }
        wait { page(1, of: 16, "업무보고") }
        #expect(page(1, of: 16, "업무보고") && paper.accessibilityHelp()?.contains("조직도") == true && paper.visibleRect.minX == 0)
        for _ in 0..<3 { try press(table, 0x7C, "\u{F703}") }
        #expect(page(4, of: 16, "업무보고"))
        try press(begin, 0x7B, "\u{F702}")
        #expect(page(3, of: 16, "업무보고"))
        let step = paper.visibleRect.minX / 2
        #expect(step > 300 && step < paper.visibleRect.width, "한 쪽이 다 보이고 다음 쪽이 걸린다: \(step) \(paper.visibleRect)")
        // 세로 바퀴도 쪽을 넘긴다. 종이 위의 바퀴는 굴리는 뷰가 먼저 받는다.
        let scroll = try #require(paper.enclosingScrollView)
        for (turn, number) in [(-3, 4), (3, 3)] as [(Int32, Int)] {
            let wheel = try #require(CGEvent(scrollWheelEvent2Source: nil, units: .line, wheelCount: 1, wheel1: turn, wheel2: 0, wheel3: 0).flatMap(NSEvent.init(cgEvent:)))
            scroll.scrollWheel(with: wheel)
            #expect(page(number, of: 16, "업무보고"), "\(paper.accessibilityLabel() ?? "")")
        }
        // 굴리다 놓으면 가까운 쪽에 맞는다.
        scroll.contentView.scroll(to: NSPoint(x: step * 6.4, y: 0))
        NotificationCenter.default.post(name: NSScrollView.didEndLiveScrollNotification, object: scroll)
        #expect(page(7, of: 16, "업무보고") && abs(paper.visibleRect.minX - step * 6) < 1)
        for _ in 0..<20 { try press(table, 0x7C, "\u{F703}") }
        #expect(page(16, of: 16, "업무보고") && view.descendants(ToolButton.self).filter { !$0.isHiddenOrHasHiddenAncestor && $0.isEnabled }.map(\.title) == ["앞 쪽"])
        try press(begin, 0x7D, "\u{F701}")
        #expect(table.selectedRow == 5, "묶음의 이름은 건너뛴다")
        try press(begin, 0x7E, "\u{F700}")
        try press(begin, 0x7E, "\u{F700}")
        try press(begin, 0x7E, "\u{F700}")
        try press(begin, 0x7E, "\u{F700}")
        #expect(table.selectedRow == 1)
        wait { page(1, of: 1, "짧은 보고서") }
        #expect(page(1, of: 1, "짧은 보고서") && paper.visibleRect.minX == 0 && view.descendants(ToolButton.self).allSatisfy(\.isHiddenOrHasHiddenAncestor), "한 쪽뿐이면 쪽 단추가 없다")
    }

    @Test("템플릿으로 연 문서는 고치지 않은 새 문서다. 첫 채울 자리에서 바로 치고, 두컴 AI를 쓰면 그 입력칸에서 시작한다", arguments: ["hwpx", "hwp"])
    func fromTemplate(format: String) throws {
        for template in Template.all {
            let document = try HancomDocument(template, format: format)
            #expect(document.displayName == template.name && document.savingFormat == format && !document.isDocumentEdited && document.fileURL == nil && document.session?.summary?.format == format)
            document.makeWindowControllers()
            let own = try #require(document.windowControllers.first as? DocumentWindowController)
            defer { document.close() }
            own.startFilling()
            let before = try #require(own.session.unfilled)
            #expect(before.template == template.key && !own.session.isModified)
            // 갤러리에서 누른 Return을 아직 떼지 않았다. 골라 둔 안내 문장이 줄바꿈으로 바뀌지 않는다.
            own.pageView.keyDown(with: try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: "\r", charactersIgnoringModifiers: "\r", isARepeat: true, keyCode: 0x24)))
            #expect(!own.session.isModified)
            own.pageView.insertText("새 글", replacementRange: NSRange(location: NSNotFound, length: 0))
            #expect(own.session.unfilled?.count == before.count - 1 && own.session.paragraphText.contains("새 글"), "\(template.key)")
            own.session.undo()
            #expect(own.session.unfilled == before && !own.session.isModified)
        }
        let preferences = Preferences(store: nil)
        preferences.assistIsOn = true
        let own = DocumentWindowController(session: try EngineSession(newDocument: format, template: "work-report"), preferences: preferences)
        defer { own.close() }
        own.startFilling()
        #expect(own.options.assist && own.state.panels.assist && own.session.chosenParagraphs.isEmpty, "고른 글이 있으면 부탁이 그것만 고친다")
        #expect((own.window?.firstResponder as? NSView)?.isDescendant(of: try #require(own.workspace.assist)) == true)
        // 이미 열려 있던 판을 닫지 않는다.
        own.startFilling()
        #expect(own.options.assist && own.state.panels.assist)
    }

    @Test("설정과 도움말")
    func settings() throws {
        let settings = SettingsView(preferences: Preferences(store: nil))
        try check(settings, "설정-외관")
        settings.select(1)
        try check(settings, "설정-일반")
        settings.select(2)
        try check(settings, "설정-단축키")
        try check(HelpView(keymap: Keymap()), "도움말")
        try check(AboutView(), "관하여")
        // 앱이 여는 창에서는 내용이 제목 막대의 아래까지 깔린다. 첫 글이 막대에 가리지 않아야 한다.
        let app = AppDelegate(preferences: Preferences(store: nil))
        for action in [ScreenAction.settings, .shortcutHelp, .start, .about] {
            app.act(action)
            let window = try #require(["설정", "단축키와 도움말", Brand.current.name, "\(Brand.current.name)에 관하여"].compactMap(app.panel).last { $0.isVisible })
            window.layoutIfNeeded()
            let content = try #require(window.contentView)
            let bar = window.frame.height - window.contentLayoutRect.height
            let tops = content.descendants(NSControl.self).filter { !$0.isHiddenOrHasHiddenAncestor }.map { own in content.frame.height - own.convert(own.bounds, to: nil).maxY }
            #expect(bar > 20 && tops.allSatisfy { $0 >= bar }, "\(action) \(tops.min() ?? 0) \(bar)")
            window.close()
        }
    }

    @Test("고른 적이 없으면 설정은 리퀴드를 보이고, 고른 모습은 남고, 비침은 리퀴드일 때만 움직이며, 시스템이 막으면 까닭을 말하고 고른 것은 지우지 않는다")
    func choosingTheLook() throws {
        let obstacle = Look.obstacle
        defer { Look.obstacle = obstacle }
        Look.obstacle = { nil }
        let store = try #require(UserDefaults(suiteName: "look-\(UUID().uuidString)"))
        let preferences = Preferences(store: store)
        #expect(preferences.look == nil)
        let settings = SettingsView(preferences: preferences)
        let grid = try #require(settings.descendants(PickGrid.self).first { $0.accessibilityLabel() == "창틀의 외관" })
        let slider = try #require(settings.descendant(NSSlider.self))
        let cards = { (grid.accessibilityChildren() ?? []).compactMap { $0 as? NSAccessibilityElement } }
        func says(_ text: String) -> Bool { settings.descendants(NSTextField.self).contains { $0.stringValue.contains(text) } }
        #expect(cards().map { $0.accessibilityLabel() } == ["솔리드, 창틀이 한 가지 색", "리퀴드, 바탕화면이 비침"] && preferences.look == nil)
        #expect(grid.value == "liquid" && slider.isEnabled)
        _ = cards()[0].accessibilityPerformPress()
        #expect(preferences.look == .init(.solid) && !slider.isEnabled && says("한 가지 색"))
        _ = cards()[1].accessibilityPerformPress()
        #expect(preferences.look == .init(.liquid) && slider.isEnabled && abs(slider.doubleValue - (1 - 0.30 / 0.85)) < 0.001)
        slider.doubleValue = 1
        slider.sendAction(slider.action, to: slider.target)
        #expect(preferences.look == .init(.liquid, cover: 0) && Preferences(store: store).look == preferences.look)
        // 시스템이 막아도 고른 것은 그대로다.
        Look.obstacle = { .reducedTransparency }
        NotificationCenter.default.post(name: Preferences.changed, object: preferences)
        #expect(!slider.isEnabled && says("투명도 줄이기") && preferences.look?.style == .liquid)
        // 쓸 수 없는 macOS에서는 카드가 꺼져 있다.
        Look.obstacle = { .oldSystem }
        let old = Preferences(store: nil)
        let pane = LooksPane(preferences: old)
        let two = try #require(pane.descendants(PickGrid.self).first)
        let off = try #require(two.accessibilityChildren()?[1] as? NSAccessibilityElement)
        #expect(off.isAccessibilityEnabled() == false && off.accessibilityHelp()?.contains("macOS 26") == true)
        _ = off.accessibilityPerformPress()
        #expect(old.look == nil && pane.descendants(NSTextField.self).contains { $0.stringValue.contains("macOS 26") })
        #expect(two.value == "solid", "쓸 수 없는 카드가 골라져 보이지 않는다")
    }

    @Test("모습을 고른 적이 없으면 리퀴드로 시작하고 첫 화면이 묻는다. 화살표는 미리 보기이고 누르거나 Return으로 정하며, 정하지 않고 떠나면 리퀴드로 돌아온다")
    func firstLook() throws {
        let obstacle = Look.obstacle
        defer { Look.obstacle = obstacle; Look.wear(.init(.solid)) }
        Look.obstacle = { nil }
        let preferences = Preferences(store: nil)
        let app = AppDelegate(preferences: preferences)
        Look.wear(preferences.shownLook)
        app.act(.start)
        let window = try #require(app.panel(Brand.current.name))
        defer { window.close() }
        func says(_ text: String) -> Bool { window.contentView?.descendant(LookCards.self)?.descendants(NSTextField.self).contains { $0.stringValue.contains(text) } ?? false }
        let start = try #require(window.contentView as? StartView)
        #expect(window.firstResponder === start.start && start.start != nil, "첫 초점은 하려던 일에 둔다")
        let grid = try #require(start.descendant(PickGrid.self))
        func key(_ code: UInt16) throws { grid.keyDown(with: try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: "", charactersIgnoringModifiers: "", isARepeat: false, keyCode: code))) }
        #expect(grid.value == "liquid" && Look.now.cover == Look.usualCover && !window.isOpaque && says("지금은 리퀴드입니다"))
        window.makeFirstResponder(grid)
        try key(0x7B)
        #expect(Look.now.cover == nil && window.isOpaque && preferences.look == nil && says("솔리드를 미리 보고"), "보기만 했다")
        window.makeFirstResponder(start.start)
        #expect(Look.now.cover == Look.usualCover && !window.isOpaque && preferences.look == nil && says("지금은 리퀴드입니다"))
        // 창을 닫거나 첫 화면을 다시 불러도 그렇다. 그때는 초점을 잃었다는 말이 오지 않는다.
        for leaving in [{ window.close() }, { app.act(.start) }, { NotificationCenter.default.post(name: NSWindow.didResignKeyNotification, object: window) }] {
            app.act(.start)
            let own = try #require(window.contentView?.descendant(PickGrid.self))
            window.makeFirstResponder(own)
            do { own.keyDown(with: try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: "", charactersIgnoringModifiers: "", isARepeat: false, keyCode: 0x7B))) }
            #expect(Look.now.cover == nil)
            leaving()
            #expect(Look.now.cover == Look.usualCover && preferences.look == nil)
        }
        app.act(.start)
        let fresh = try #require(window.contentView as? StartView)
        let again = try #require(fresh.descendant(PickGrid.self))
        func key2(_ code: UInt16) throws { again.keyDown(with: try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: "", charactersIgnoringModifiers: "", isARepeat: false, keyCode: code))) }
        window.makeFirstResponder(again)
        try key2(0x7B)
        try key2(0x4C)
        #expect(preferences.look == .init(.solid) && again.value == "solid" && Look.now.cover == nil && says("솔리드로 정했습니다"))
        window.makeFirstResponder(fresh.start)
        #expect(Look.now.cover == nil)
        // 미리 보다가 전에 정한 것으로 돌아와 다시 정해도, 보이는 것과 말이 정한 것과 같다.
        window.makeFirstResponder(again)
        try key2(0x7C)
        #expect(Look.now.cover == Look.usualCover)
        _ = (again.accessibilityChildren()?[0] as? NSAccessibilityElement)?.accessibilityPerformPress()
        #expect(Look.now.cover == nil && says("솔리드로 정했습니다"))
        Look.obstacle = { .increasedContrast }
        NSWorkspace.shared.notificationCenter.post(name: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil)
        #expect(says("대비 증가"))
        Look.obstacle = { nil }
        // 설정에서 비침을 바꾼 뒤에 첫 화면의 카드를 눌러도 그 비침이 남는다. 카드는 설정에서 고른 것을 따라 보인다.
        preferences.look = .init(.solid, cover: 0.1)
        #expect(again.value == "solid")
        _ = (again.accessibilityChildren()?[1] as? NSAccessibilityElement)?.accessibilityPerformPress()
        #expect(preferences.look == .init(.liquid, cover: 0.1))
        // 고른 뒤에 다시 열면 묻지 않는다. 쓸 수 없는 곳에서도 묻지 않는다.
        let tall = window.frame
        app.act(.start)
        #expect(app.panel(Brand.current.name)?.contentView?.descendant(PickGrid.self) == nil)
        // 카드가 빠진 만큼 창도 줄고, 위쪽 끝은 그대로다. 카드가 창의 폭을 넓히지도 않는다.
        window.layoutIfNeeded()
        #expect(window.frame.height == tall.height - 140 && window.frame.maxY == tall.maxY && tall.width == 760 && window.frame.width == 760, "\(tall) \(window.frame)")
        Look.obstacle = { .oldSystem }
        #expect(!LookCards.needed(Preferences(store: nil)))
        Look.obstacle = { nil }
        Look.wear(.init(.solid))
        // 처음부터 골라져 보이는 카드를 눌러도 고른 것이 되고, 화면이 그대로라 말로 알린다.
        let (listening, post) = (Announcer.isListening, Announcer.post)
        defer { (Announcer.isListening, Announcer.post) = (listening, post) }
        var said: [String] = []
        (Announcer.isListening, Announcer.post) = ({ true }, { text, _ in said.append(text) })
        let new = Preferences(store: nil)
        let cards = LookCards(new)
        let grid3 = try #require(cards.descendant(PickGrid.self))
        _ = (grid3.accessibilityChildren()?[1] as? NSAccessibilityElement)?.accessibilityPerformPress()
        #expect(new.look == .init(.liquid) && !LookCards.needed(new) && said.last?.contains("리퀴드로 정했습니다") == true)
        try check(StartView(recents: [], looks: LookCards(Preferences(store: nil))), "첫 화면-모습 고르기")
    }

    @Test("관하여 창에는 만든 사람과 알릴 곳이 있고, 모두 글쇠로 닿는다")
    func about() throws {
        // 단추의 할 일은 앱이 보낸다. 이 시험만 돌리면 아직 앱이 없다.
        _ = NSApplication.shared
        var opened: [String] = []
        let view = AboutView { opened.append($0.absoluteString) }
        let texts = view.descendants(NSTextField.self).map(\.stringValue).joined(separator: "\n")
        let brand = Brand.current
        #expect(texts.contains(brand.author) && texts.contains(brand.version) && texts.contains(brand.independenceNotice))
        let buttons = view.descendants(PushButton.self)
        for own in buttons { own.performClick(nil) }
        #expect(opened == [brand.authorPage, "mailto:\(brand.authorEmail)", brand.repository, brand.repository + "/issues", brand.repository + "/blob/main/CONTRIBUTING.md", brand.repository + "/blob/main/README.md#라이선스".addingPercentEncoding(withAllowedCharacters: .urlFragmentAllowed)!.replacing("%23", with: "#")])
        #expect(FocusOrder.stops(in: view).count == buttons.count)
    }

    @Test("앱 아이콘은 설정에서 고르고, 남고, 켤 때마다 다시 입는다. 정사각형을 시스템에 맞추면 앱 묶음의 아이콘이다")
    func choosingTheIcon() throws {
        let set = AppDelegate.setIcon
        defer { AppDelegate.setIcon = set; Look.wear(.init(.solid)) }
        var shown: [Bool] = []
        AppDelegate.setIcon = { shown.append($0 != nil) }
        let store = try #require(UserDefaults(suiteName: "icon-\(UUID().uuidString)"))
        let preferences = Preferences(store: store)
        let app = AppDelegate(preferences: preferences)
        let grid = try #require(SettingsView(preferences: preferences).descendants(PickGrid.self).first { $0.accessibilityLabel() == "앱 아이콘" })
        #expect(grid.value == "square")
        _ = (grid.accessibilityChildren()?[1] as? NSAccessibilityElement)?.accessibilityPerformPress()
        #expect(shown == [true] && Preferences(store: store).icon == .leaf)
        preferences.spelling.toggle()
        #expect(shown == [true], "다른 설정을 바꿀 때마다 다시 입히지 않는다")
        _ = (grid.accessibilityChildren()?[0] as? NSAccessibilityElement)?.accessibilityPerformPress()
        #expect(shown == [true, false])
        // 색을 정하면 정사각형도 그려 입힌다. macOS가 검게 바꾸는 것은 묶음의 것뿐이다.
        preferences.iconTint = .red
        #expect(shown == [true, false, true] && Preferences(store: store).iconTint == .red)
        preferences.iconTint = nil
        #expect(shown == [true, false, true, false] && Preferences(store: store).iconTint == nil)
        withExtendedLifetime(app) {}
    }

    @Test("아이콘의 색을 시스템에 맞추면 어두운 아이콘 스타일에서 검다. 모르는 값이면 붉다")
    func iconFollowsSystem() throws {
        let set = Preferences.systemIcons
        defer { Preferences.systemIcons = set }
        let preferences = Preferences(store: nil)
        for (style, tint) in [("RegularDark", Logo.Tint.black), ("TintedDark", .black), (nil, .red), ("모름", .red)] as [(String?, Logo.Tint)] {
            Preferences.systemIcons = { style }
            #expect(preferences.shownTint == tint, "\(style ?? "없음")")
        }
        preferences.iconTint = .white
        #expect(preferences.shownTint == .white, "정한 색이 먼저다")
        let sheet = NSImage(size: NSSize(width: 480, height: 330), flipped: true) { rect in
            NSColor(white: 0.62, alpha: 1).setFill()
            rect.fill()
            for (row, logo) in Logo.allCases.enumerated() {
                for (column, tint) in Logo.Tint.allCases.enumerated() { logo.draw(in: CGRect(x: 10 + column * 155, y: 5 + row * 160, width: 150, height: 150), tint) }
            }
            return true
        }
        let view = NSImageView(image: sheet)
        view.frame = CGRect(origin: .zero, size: sheet.size)
        try Screen.shoot(view, "app-icons")
    }

    @Test("로고는 뒤집힌 화면에서도 바로 서고, 16픽셀에서도 획이 또렷하다")
    func logo() throws {
        func bitmap(_ pixels: Int, _ logo: Logo, flipped: Bool = false) throws -> NSBitmapImageRep {
            let image = try #require(NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0))
            let context = try #require(NSGraphicsContext(bitmapImageRep: image))
            if flipped { context.cgContext.translateBy(x: 0, y: CGFloat(pixels)); context.cgContext.scaleBy(x: 1, y: -1) }
            NSGraphicsContext.current = flipped ? NSGraphicsContext(cgContext: context.cgContext, flipped: true) : context
            defer { NSGraphicsContext.current = nil }
            logo.draw(in: CGRect(x: 0, y: 0, width: pixels, height: pixels))
            return image
        }
        func white(_ image: NSBitmapImageRep, _ x: Int, _ y: Int) -> Bool { image.colorAt(x: x, y: y).map { $0.greenComponent > 0.95 && $0.alphaComponent > 0.95 } ?? false }
        for logo in Logo.allCases {
            for flipped in [false, true] {
                let own = try bitmap(512, logo, flipped: flipped)
                // 점은 가로획의 아래에 있다.
                #expect(white(own, 256, 380) && white(own, 256, 300) && !white(own, 256, 318), "\(logo) \(flipped)")
            }
            let small = try bitmap(16, logo)
            let strokes = (0..<16).flatMap { y in (0..<16).map { (x: $0, y: y) } }.filter { white(small, $0.x, $0.y) }
            #expect(strokes.count == 26, "\(logo): 획의 픽셀이 모두 온전한 흰색이다. \(strokes.count)")
        }
    }

    @Test("모두 처음 값으로는 바꾼 수를 묻고, 바꾼 것이 없으면 꺼진다")
    func resettingShortcuts() throws {
        let preferences = Preferences(store: nil)
        let button = { (settings: SettingsView) in try #require(settings.descendants(PushButton.self).first { $0.title == "모두 기본값으로 복원" }) }
        #expect(try !button(SettingsView(preferences: preferences)).isEnabled)
        // 기본값과 같은 키를 다시 정한 것은 바꾼 것이 아니다. ⌘P는 인쇄의 키였으니 빼앗긴 인쇄도 바뀐 것이다.
        preferences.shortcuts = ["char.bold": Keymap().shortcuts(of: "char.bold").map(\.text)]
        #expect(try !button(SettingsView(preferences: preferences)).isEnabled)
        #expect(Keymap().command(for: "⌘P") == "file.print")
        preferences.shortcuts["char.shape"] = ["⌘P"]
        let settings = SettingsView(preferences: preferences)
        let asking = SettingsView.askReset
        defer { SettingsView.askReset = asking }
        var asked: [Int] = []
        SettingsView.askReset = { asked.append($0); return false }
        try button(settings).press()
        #expect(asked == [2] && preferences.shortcuts["char.shape"] == ["⌘P"], "취소하면 그대로다")
        SettingsView.askReset = { _ in true }
        let window = NSWindow(contentRect: settings.frame, styleMask: [.titled], backing: .buffered, defer: true)
        window.contentView = settings
        settings.select(2)
        window.makeFirstResponder(try button(settings))
        try button(settings).press()
        #expect(window.firstResponder is NSTableView, "꺼지는 단추에 초점을 두지 않는다")
        #expect(preferences.shortcuts.isEmpty && (try? button(settings).isEnabled) == false)
    }

    @Test("설정은 남고, 다시 읽으면 같다")
    func persistence() throws {
        let name = "doocom-test-\(UUID().uuidString)"
        let store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        let first = Preferences(store: store)
        first.view.layout = .compact
        first.shortcuts = ["char.shape": ["⌘P"], "file.print": []]
        let second = Preferences(store: store)
        #expect(second.view.layout == .compact)
        #expect(second.keymap.command(for: "⌘P") == "char.shape")
    }

    @Test("구성을 가리지 않던 때의 속성 패널은 그때 쓰던 구성의 것이 된다", arguments: [("ribbon", true, [ChromeLayout.ribbon, .compact]), ("ribbon", false, [.compact]), ("compact", true, [.compact]), ("compact", false, [])])
    func oldInspector(layout: String, wasOpen: Bool, open: [ChromeLayout]) throws {
        let name = "doocom-test-\(UUID().uuidString)"
        let store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        store.set(layout, forKey: "layout")
        store.set(wasOpen, forKey: "inspector")
        let first = Preferences(store: store)
        #expect(first.view.inspectors == Set(open))
        // 새로 적은 것이 옛 값보다 먼저다.
        first.view.inspectors = [.ribbon]
        #expect(Preferences(store: store).view.inspectors == [.ribbon])
    }

    @Test("배율이나 판을 바꿔도 메뉴를 다시 만들지 않고, 단축키를 바꾸면 만든다")
    func notices() async throws {
        let preferences = Preferences(store: nil)
        var told: [Notification.Name] = []
        let names = [Preferences.changed, Preferences.shortcutsChanged]
        let watches = names.map { name in NotificationCenter.default.addObserver(forName: name, object: preferences, queue: nil) { _ in MainActor.assumeIsolated { told.append(name) } } }
        defer { watches.forEach(NotificationCenter.default.removeObserver) }
        preferences.zoom = 2
        preferences.view.sidebar.toggle()
        preferences.newDocumentFormat = "hwp"
        #expect(told.isEmpty)
        preferences.shortcuts = ["file.print": []]
        preferences.spelling.toggle()
        #expect(told == [Preferences.shortcutsChanged, Preferences.changed])
    }

    @Test("누른 키를 그대로 단축키로 받는다")
    func recording() throws {
        let recorder = ShortcutRecorder()
        func press(_ code: UInt16, _ typed: String, _ modifiers: NSEvent.ModifierFlags = []) throws {
            recorder.keyDown(with: try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: modifiers, timestamp: 0, windowNumber: 0, context: nil, characters: typed, charactersIgnoringModifiers: typed, isARepeat: false, keyCode: code)))
        }
        try press(0x25, "ㅣ")
        #expect(recorder.shortcut == nil, "글자 하나는 단축키가 될 수 없다")
        try press(0x2D, "ㅜ", .control)
        #expect(recorder.shortcut?.text == "⌃N")
        // ⎋는 비우기다. 둘째 키로 받으면 본문에서 부를 수 없는 단축키가 된다. ⇧⇥는 앞 칸으로 간다.
        try press(0x35, "\u{1b}")
        #expect(recorder.shortcut == nil)
        try press(0x2D, "ㅜ", .control)
        try press(0x30, "\u{19}", .shift)
        #expect(recorder.shortcut?.text == "⌃N")
        try press(0x25, "ㅣ")
        #expect(recorder.shortcut?.text == "⌃N L")
    }
}
