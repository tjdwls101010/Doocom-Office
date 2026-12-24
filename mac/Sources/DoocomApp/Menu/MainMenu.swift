import AppKit

/// 메뉴 막대. 순서는 한컴을 따르고 단축키는 Mac 표준이다.
@MainActor
enum MainMenu {
    static func make(appName: String) -> NSMenu {
        let bar = NSMenu()
        bar.addItem(submenu(appName, [
            item("\(appName)에 관하여", #selector(AppDelegate.showAbout(_:))),
            .separator(),
            item("\(appName) 가리기", #selector(NSApplication.hide(_:)), "h"),
            item("기타 가리기", #selector(NSApplication.hideOtherApplications(_:)), "h", [.command, .option]),
            item("모두 보기", #selector(NSApplication.unhideAllApplications(_:))),
            .separator(),
            item("\(appName) 종료", #selector(NSApplication.terminate(_:)), "q"),
        ]))
        bar.addItem(submenu("파일", [
            item("열기…", #selector(NSDocumentController.openDocument(_:)), "o"),
            recentDocuments(),
            .separator(),
            item("닫기", #selector(NSWindow.performClose(_:)), "w"),
            item("저장", #selector(NSDocument.save(_:)), "s"),
            item("다른 이름으로 저장…", #selector(NSDocument.saveAs(_:)), "s", [.command, .shift]),
        ]))
        bar.addItem(submenu("편집", [
            item("되돌리기", #selector(PageView.undo(_:)), "z"),
            item("다시 실행", #selector(PageView.redo(_:)), "z", [.command, .shift]),
            .separator(),
            item("모두 선택", #selector(NSResponder.selectAll(_:)), "a"),
        ]))
        bar.addItem(submenu("보기", [
            item("확대", #selector(PageView.zoomIn(_:)), "="),
            item("축소", #selector(PageView.zoomOut(_:)), "-"),
            item("실제 크기", #selector(PageView.zoomToActualSize(_:)), "0"),
        ]))
        let window = submenu("윈도우", [item("최소화", #selector(NSWindow.performMiniaturize(_:)), "m")])
        bar.addItem(window)
        NSApp.windowsMenu = window.submenu
        return bar
    }

    private static func submenu(_ title: String, _ items: [NSMenuItem]) -> NSMenuItem {
        let menu = NSMenu(title: title)
        menu.items = items
        let holder = NSMenuItem(title: title, action: nil, keyEquivalent: "")
        holder.submenu = menu
        return holder
    }

    private static func item(
        _ title: String, _ action: Selector, _ key: String = "", _ modifiers: NSEvent.ModifierFlags = .command
    ) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: action, keyEquivalent: key)
        item.keyEquivalentModifierMask = modifiers
        return item
    }

    /// AppKit은 이 동작이 든 메뉴를 "최근 항목 열기"로 알아보고 스스로 채운다.
    private static func recentDocuments() -> NSMenuItem {
        submenu("최근 문서", [item("목록 지우기", #selector(NSDocumentController.clearRecentDocuments(_:)))])
    }
}
