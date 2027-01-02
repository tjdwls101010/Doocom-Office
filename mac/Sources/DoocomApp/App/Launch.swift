import AppKit
import DesignSystem
import DoocomKit

/// 앱을 시작한다. nib이 없으므로 메뉴와 대리자를 직접 잇는다.
@MainActor
public func runDoocom() {
    // 어디에 열지는 우리 설정이 정한다. 시스템의 '탭 선호'가 새 윈도우를 묶거나 메뉴에 탭의 명령을 더하지 않게 한다. 그러면 macOS는 묶음을 되살리지 않으므로 그것도 우리가 한다(`WindowMemory`).
    NSWindow.allowsAutomaticWindowTabbing = false
    // 처음 만든 것이 앱 전체의 `NSDocumentController.shared`가 된다.
    _ = DocumentController()
    let app = NSApplication.shared
    let delegate = AppDelegate(preferences: DocumentController.preferences)
    app.delegate = delegate
    app.setActivationPolicy(.regular)
    delegate.installMenu()
    FindPane.shared = NSPasteboard(name: .find)
    Activity.watch()
    Look.wear(DocumentController.preferences.shownLook)
    withExtendedLifetime(delegate) { app.run() }
}

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, AppActions {
    private let preferences: Preferences
    private var panels: [String: NSWindow] = [:]

    init(preferences: Preferences) {
        self.preferences = preferences
        super.init()
        NotificationCenter.default.addObserver(self, selector: #selector(installMenu), name: Preferences.shortcutsChanged, object: preferences)
        NotificationCenter.default.addObserver(self, selector: #selector(wearLook), name: Preferences.changed, object: preferences)
        NotificationCenter.default.addObserver(self, selector: #selector(joinTabs), name: NSApplication.didFinishRestoringWindowsNotification, object: nil)
        // 아이콘을 시스템에 맞췄으면 밤낮이 바뀔 때 따라간다.
        DistributedNotificationCenter.default().addObserver(self, selector: #selector(wearLook), name: Notification.Name("AppleInterfaceThemeChangedNotification"), object: nil)
        DocumentController.onShow = { [weak self] in self?.panels[Brand.current.name]?.close() }
    }

    /// macOS가 윈도우를 모두 되살렸다. 묶여 있던 것을 다시 묶는다.
    @objc private func joinTabs() { Tabs.rejoin() }

    /// 고른 모습을 열린 창 모두에 입힌다.
    @objc private func wearLook() {
        Look.wear(preferences.shownLook)
        showIcon()
        followUpdates()
        AssistCenter.shared.fitDoor(preferences.assistIsOn && preferences.assistOpens)
    }

    /// 시험은 Dock을 건드리지 않고 이것을 바꾼다. 없으면 앱 묶음의 아이콘이다.
    static var setIcon: (NSImage?) -> Void = { NSApplication.shared.applicationIconImage = $0 }
    private var shownIcon: (Logo, Logo.Tint)?

    /// 고른 아이콘을 Dock에 입힌다. 끄면 앱 묶음의 것으로 돌아가므로 켤 때마다 다시 입힌다.
    private func showIcon() {
        // 묶음의 것을 그대로 두면 macOS가 아이콘 스타일에 맞춰 준다.
        let own = preferences.icon == .square && preferences.iconTint == nil ? nil : (preferences.icon, preferences.shownTint)
        guard own?.0 != shownIcon?.0 || own?.1 != shownIcon?.1 else { return }
        shownIcon = own
        Self.setIcon(own.map { $0.image(512, $1) })
    }

    /// 단축키가 바뀌면 메뉴도 다시 만든다.
    @objc func installMenu() { NSApplication.shared.mainMenu = MainMenu.make(appName: Brand.current.name, keymap: preferences.keymap) }

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.activate()
        showIcon()
        AssistCenter.shared.fitDoor(preferences.assistIsOn && preferences.assistOpens)
        Updates.shared = Updates(store: .standard, build: Bundle.main.infoDictionary?["CFBundleVersion"] as? String)
        Leaving.shared.onBack = { [weak self] in self?.panels["업데이트"].map { if $0.isVisible { $0.makeKeyAndOrderFront(nil) } } }
        if let engine = SparkleEngine.make(Updates.shared) { Updates.shared.use(engine, checksDaily: preferences.updatesDaily) }
        updatesDaily = preferences.updatesDaily
        NSApp.registerServicesMenuSendTypes([.string, .html], returnTypes: [.string, .html])
        if Openers.isSettled() { SkillLinks.own.repair() }
        // 앱이 갑자기 끝난 뒤에는 AppKit도 열려 있던 문서를 다시 연다. 그 뒤에 물어야 같은 문서가 두 번 열리지 않는다.
        perform(#selector(offerRecovery), with: nil, afterDelay: 0)
    }

    /// 고치지 않은 문서는 AppKit이 묻지 않고 닫는다. 떠 있는 모양 창이 있으면 먼저 정하게 한다. 작업 기록에서 저장한 때를 보고 있으면 그것도 고치지 않은 문서다.
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        if NSDocumentController.shared.documents.contains(where: { ($0 as? HancomDocument).map { $0.holdsClosing() || $0.staysBehind() || $0.waitsForAssistant() } == true }) {
            HancomDocument.keepRequests()
            return .terminateCancel
        }
        return ExportJob.running > 0 ? waitForExports(sender) : .terminateNow
    }

    /// 만들던 파일을 마치고 끝낸다. 중간에 끝내면 PDF는 없고 PNG는 몇 개만 남는다.
    private func waitForExports(_ app: NSApplication) -> NSApplication.TerminateReply {
        ExportJob.onIdle = { app.reply(toApplicationShouldTerminate: true) }
        return .terminateLater
    }

    /// 스스로 끝내는 것은 저장할지 이미 물은 뒤다.
    func applicationWillTerminate(_ notification: Notification) {
        AssistCenter.shared.fitDoor(false)
        // 놓기만 하면 AI의 프로세스를 끝내던 스레드가 앱과 함께 사라져 프로세스가 남을 수 있다.
        for case let own as DocumentWindowController in NSDocumentController.shared.documents.flatMap(\.windowControllers) { own.assistant?.close(waits: true) }
        NSDocumentController.shared.documents.forEach { ($0 as? HancomDocument)?.recovery?.discard() }
        DocumentController.recovery?.finish()
        Leaving.shared.write()
    }

    private var updatesDaily: Bool?

    /// 설정에서 자동 확인을 켜거나 껐다.
    private func followUpdates() {
        guard let updatesDaily, updatesDaily != preferences.updatesDaily else { return }
        self.updatesDaily = preferences.updatesDaily
        try? Updates.shared.engine?.start(checksDaily: preferences.updatesDaily)
    }

    @objc private func offerRecovery() {
        Leaving.shared.reopen()
        guard let store = DocumentController.recovery else { return }
        _ = RecoveryOffer.present(store.leftovers())
    }

    /// Finder에서 여러 문서를 함께 열었다. `application(_:open:)`은 쓰지 않는다: NSDocument가 맡는 파일에는 불리지 않고, 그것이 있으면 이것도 불리지 않아 AppKit이 읽는 대로 여는 바람에 탭의 차례가 섞인다.
    func application(_ sender: NSApplication, openFiles filenames: [String]) {
        Task { await (NSDocumentController.shared as? DocumentController)?.open(filenames.map { URL(filePath: $0) }) }
        // 열지 못한 것은 우리가 말한다.
        sender.reply(toOpenOrPrint: .success)
    }

    /// 빈 문서 대신 첫 화면을 띄운다.
    func applicationShouldOpenUntitledFile(_ sender: NSApplication) -> Bool {
        act(.start)
        return false
    }

    func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool { true }

    func act(_ action: ScreenAction) {
        switch action {
        case .about: show("\(Brand.current.name)에 관하여") { AboutView() }
        case .start: showStart()
        case .templates: showTemplates()
        case .update: showUpdate()
        case .settings:
            Openers.shared.refresh()
            show("설정") { [preferences] in SettingsView(preferences: preferences) }
        case .assistSettings:
            act(.settings)
            (panel("설정")?.contentView as? SettingsView)?.select(SettingsView.assistTab)
        // 단축키를 바꾼 뒤 열면 바뀐 것이 보이도록 매번 새로 만든다.
        case .shortcutHelp: show("단축키와 도움말", isResizable: true, isFresh: true) { [preferences] in HelpView(keymap: preferences.keymap) }
        case .website: URL(string: Brand.current.repository).map { _ = NSWorkspace.shared.open($0) }
        default: break
        }
    }

    /// 하나씩만 두는 창. 이미 있으면 앞으로 가져온다. `isFresh`면 그 창의 내용을 새로 만든다. 창까지 새로 만들면 옛 창 위에 겹친다.
    func show(_ title: String, isResizable: Bool = false, isFresh: Bool = false, _ make: () -> NSView) {
        let plain: NSWindow.StyleMask = isResizable ? [.titled, .closable, .resizable] : [.titled, .closable]
        // 내용이 제목 막대의 아래까지 깔리므로 그만큼 창을 늘린다.
        let room = { (view: NSView) in NSWindow.frameRect(forContentRect: view.frame, styleMask: plain).size }
        if let own = panels[title], isFresh {
            let view = make()
            // 사람이 크기를 바꾼 창이면 그 크기를 지키고, 바꿀 수 없는 창이면 새 내용의 크기를 따른다. 위쪽 끝은 제자리다.
            let size = isResizable ? own.contentView?.frame.size ?? room(view) : room(view)
            let top = own.frame.maxY
            view.setFrameSize(size)
            own.contentView = view
            own.setContentSize(size)
            own.setFrameTopLeftPoint(NSPoint(x: own.frame.minX, y: top))
            Backdrop.dress(own)
        }
        if panels[title] == nil {
            let view = make()
            let window = NSWindow(contentRect: view.frame, styleMask: plain.union(.fullSizeContentView), backing: .buffered, defer: true)
            window.title = title
            window.contentView = view
            window.setContentSize(room(view))
            window.isReleasedWhenClosed = false
            window.titlebarAppearsTransparent = true
            window.backgroundColor = Palette.panel
            Backdrop.dress(window)
            window.tabbingMode = .disallowed
            window.center()
            panels[title] = window
        }
        guard let window = panels[title] else { return }
        let start = (window.contentView as? any OpeningScreen)?.start
        window.initialFirstResponder = start
        window.makeKeyAndOrderFront(nil)
        // 앞으로 나오면서 AppKit이 첫 칸으로 초점을 옮길 수 있다. 하려던 일에 다시 둔다.
        start.map { _ = window.makeFirstResponder($0) }
    }

    /// 업데이트 창을 열고, 하던 일이 없으면 바로 확인한다.
    private func showUpdate() {
        guard Updates.shared.isAvailable else { return }
        Updates.shared.open()
        show("업데이트") { UpdateView(Updates.shared) { [weak self] in self?.panels["업데이트"]?.close() } }
    }

    /// 떠 있는 그 이름의 창
    func panel(_ title: String) -> NSWindow? { panels[title] }

    private func showStart(returning: Bool = false) {
        show(Brand.current.name, isFresh: true) { [preferences] in
            let recents = NSDocumentController.shared.recentDocumentURLs.map { url in
                StartView.Recent(url: url, modified: try? url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate)
            }
            let looks = LookCards.needed(preferences) ? LookCards(preferences) : nil
            Openers.shared.refresh()
            // 한 번에 하나만 묻는다. 옮길 자리에서 켰으면 바꿀 수 없으니 권하지 않는다.
            let offers = looks == nil && !preferences.hasSeenOpener && !Openers.shared.hasTaken && Openers.shared.now != .ours && Openers.isSettled()
            let view = StartView(recents: recents, looks: looks, offer: offers ? OpenerOffer(.shared) { preferences.hasSeenOpener = true } : nil, returning: returning)
            view.onTemplates = { [weak self] in self?.showTemplates() }
            view.onUpdate = { [weak self] in self?.act(.update) }
            view.onNew = { (NSDocumentController.shared as? DocumentController)?.make($0) }
            view.onOpen = { NSDocumentController.shared.openDocument(nil) }
            view.onRecent = { url in
                NSDocumentController.shared.openDocument(withContentsOf: url, display: true) { _, _, error in if let error { NSApp.presentError(error) } }
            }
            return view
        }
    }

    /// 첫 화면과 같은 창에서 고른다. 첫 화면을 보던 중이면 거기로 돌아갈 수 있고, 메뉴로 바로 왔으면 닫는 것이 돌아가는 것이다.
    private func showTemplates() {
        let own = panels[Brand.current.name].flatMap { $0.isVisible ? $0 : nil }
        if let own, own.contentView is TemplateGallery { return own.makeKeyAndOrderFront(nil) }
        let returns = own?.contentView is StartView
        show(Brand.current.name, isFresh: true) {
            TemplateGallery(returns: returns, onStart: { (NSDocumentController.shared as? DocumentController)?.make($0) }, onLeave: { [weak self] in returns ? self?.showStart(returning: true) : self?.panels[Brand.current.name]?.close() })
        }
    }
}

/// 문서 창이 없을 때 메뉴가 닿는 곳
extension AppDelegate: CommandReceiver {
    func performMenuCommand(_ sender: NSMenuItem) {
        guard let own = sender.representedObject as? MenuCommand, case .screen(let action) = CommandTable[own.id].action else { return }
        act(action)
    }
}

extension AppDelegate: NSMenuItemValidation {
    /// 문서가 있어야 하는 기능은 끈다.
    func validateMenuItem(_ menuItem: NSMenuItem) -> Bool {
        guard let own = menuItem.representedObject as? MenuCommand, case .screen(let action) = CommandTable[own.id].action else { return false }
        if action == .update { return Updates.shared.isAvailable }
        return [.start, .templates, .settings, .about, .shortcutHelp, .website].contains(action)
    }
}
