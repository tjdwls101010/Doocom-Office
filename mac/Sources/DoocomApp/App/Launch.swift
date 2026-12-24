import AppKit
import DoocomKit

/// 앱을 시작한다. nib이 없으므로 메뉴와 대리자를 직접 잇는다.
@MainActor
public func runDoocom() {
    // 처음 만든 것이 앱 전체의 `NSDocumentController.shared`가 된다.
    _ = DocumentController()
    let app = NSApplication.shared
    let delegate = AppDelegate()
    app.delegate = delegate
    app.setActivationPolicy(.regular)
    app.mainMenu = MainMenu.make(appName: Brand.current.name)
    withExtendedLifetime(delegate) { app.run() }
}

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.activate()
    }

    /// 아직 새 문서를 만들지 못하므로 빈 문서 대신 여는 창을 띄운다.
    func applicationShouldOpenUntitledFile(_ sender: NSApplication) -> Bool {
        NSDocumentController.shared.openDocument(nil)
        return false
    }

    func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool { true }

    @objc func showAbout(_ sender: Any?) {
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
