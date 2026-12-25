import AppKit
import DesignSystem
import DoocomKit

/// 앱을 시작한다. nib이 없으므로 메뉴와 대리자를 직접 잇는다.
@MainActor
public func runDoocom() {
    // 처음 만든 것이 앱 전체의 `NSDocumentController.shared`가 된다.
    _ = DocumentController()
    let app = NSApplication.shared
    let delegate = AppDelegate(preferences: DocumentController.preferences)
    app.delegate = delegate
    app.setActivationPolicy(.regular)
    delegate.installMenu()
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
    }

    /// 단축키가 바뀌면 메뉴도 다시 만든다.
    @objc func installMenu() { NSApplication.shared.mainMenu = MainMenu.make(appName: Brand.current.name, keymap: preferences.keymap) }

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.activate()
        // 앱이 갑자기 끝난 뒤에는 AppKit도 열려 있던 문서를 다시 연다. 그 뒤에 물어야 같은 문서가 두 번 열리지 않는다.
        perform(#selector(offerRecovery), with: nil, afterDelay: 0)
    }

    /// 고치지 않은 문서는 AppKit이 묻지 않고 닫는다. 떠 있는 모양 창이 있으면 먼저 정하게 한다.
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        NSDocumentController.shared.documents.contains { ($0 as? HancomDocument)?.holdsClosing() == true } ? .terminateCancel : .terminateNow
    }

    /// 스스로 끝내는 것은 저장할지 이미 물은 뒤다.
    func applicationWillTerminate(_ notification: Notification) {
        NSDocumentController.shared.documents.forEach { ($0 as? HancomDocument)?.recovery?.discard() }
        DocumentController.recovery?.finish()
    }

    @objc private func offerRecovery() {
        guard let store = DocumentController.recovery else { return }
        let restored = RecoveryOffer.present(store.leftovers())
        if !restored.isEmpty { panels[Brand.current.name]?.close() }
    }

    /// 빈 문서 대신 첫 화면을 띄운다.
    func applicationShouldOpenUntitledFile(_ sender: NSApplication) -> Bool {
        act(.start)
        return false
    }

    func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool { true }

    func act(_ action: ScreenAction) {
        switch action {
        case .about: showAbout()
        case .start: showStart()
        case .settings: show("설정") { [preferences] in SettingsView(preferences: preferences) }
        case .shortcutHelp:
            // 단축키를 바꾼 뒤 열면 바뀐 것이 보이도록 매번 새로 만든다.
            panels["단축키와 도움말"] = nil
            show("단축키와 도움말", isResizable: true) { [preferences] in HelpView(keymap: preferences.keymap) }
        case .website: URL(string: Brand.current.repository).map { _ = NSWorkspace.shared.open($0) }
        default: break
        }
    }

    /// 하나씩만 두는 창. 이미 있으면 앞으로 가져온다.
    private func show(_ title: String, isResizable: Bool = false, _ make: () -> NSView) {
        if panels[title] == nil {
            let view = make()
            let window = NSWindow(contentRect: view.frame, styleMask: isResizable ? [.titled, .closable, .resizable] : [.titled, .closable], backing: .buffered, defer: true)
            window.title = title
            window.contentView = view
            window.isReleasedWhenClosed = false
            window.titlebarAppearsTransparent = true
            window.backgroundColor = Palette.panel
            window.tabbingMode = .disallowed
            window.center()
            panels[title] = window
        }
        panels[title]?.makeKeyAndOrderFront(nil)
    }

    private func showStart() {
        let title = Brand.current.name
        panels[title] = nil
        show(title) {
            let recents = NSDocumentController.shared.recentDocumentURLs.map { url in
                StartView.Recent(url: url, modified: try? url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate)
            }
            let view = StartView(recents: recents)
            view.onNew = { [weak self] template in
                self?.panels[title]?.close()
                (NSDocumentController.shared as? DocumentController)?.make(template)
            }
            view.onOpen = { [weak self] in
                self?.panels[title]?.close()
                NSDocumentController.shared.openDocument(nil)
            }
            view.onRecent = { [weak self] url in
                self?.panels[title]?.close()
                NSDocumentController.shared.openDocument(withContentsOf: url, display: true) { _, _, error in if let error { NSApp.presentError(error) } }
            }
            return view
        }
    }

    private func showAbout() {
        let brand = Brand.current
        let style = NSMutableParagraphStyle()
        style.alignment = .center
        style.paragraphSpacing = 6
        let credits = NSAttributedString(
            string: "\(brand.hancomNotice)\n\(brand.independenceNotice)",
            attributes: [.font: NSFont.systemFont(ofSize: 11), .foregroundColor: NSColor.secondaryLabelColor, .paragraphStyle: style]
        )
        NSApp.orderFrontStandardAboutPanel(options: [.applicationName: brand.name, .applicationVersion: brand.version, .version: "", .credits: credits])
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
        return [.start, .settings, .about, .shortcutHelp, .website].contains(action)
    }
}
