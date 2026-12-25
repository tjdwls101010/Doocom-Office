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

    @Test("설정과 도움말")
    func settings() throws {
        let settings = SettingsView(preferences: Preferences(store: nil))
        try check(settings, "설정-일반")
        settings.select(1)
        try check(settings, "설정-단축키")
        try check(HelpView(keymap: Keymap()), "도움말")
    }

    @Test("모두 처음 값으로는 바꾼 수를 묻고, 바꾼 것이 없으면 꺼진다")
    func resettingShortcuts() throws {
        let preferences = Preferences(store: nil)
        let button = { (settings: SettingsView) in try #require(settings.descendants(PushButton.self).first { $0.title == "모두 처음 값으로" }) }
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
        settings.select(1)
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
