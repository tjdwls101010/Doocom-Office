import AppKit
import DesignSystem

/// 메뉴 항목이 들고 있는 명령
final class MenuCommand: NSObject {
    let id: CommandID
    init(_ id: CommandID) { self.id = id }
}

/// 명령을 받는 쪽. 문서 창과 앱 대리자가 응답 사슬에서 받는다.
@MainActor
@objc protocol CommandReceiver {
    func performMenuCommand(_ sender: NSMenuItem)
}

/// 메뉴 막대. 내용은 모두 명령 표에서 나온다.
@MainActor
enum MainMenu {
    static func make(appName: String, keymap: Keymap) -> NSMenu {
        let bar = NSMenu()
        for name in MenuName.allCases {
            let holder = NSMenuItem(title: name == .app ? appName : name.rawValue, action: nil, keyEquivalent: "")
            let menu = NSMenu(title: holder.title)
            fill(menu, with: CommandTable.all.filter { $0.menu.menu == name }, keymap: keymap)
            if name == .file, let open = menu.items.firstIndex(where: { ($0.representedObject as? MenuCommand)?.id == "file.open" }) {
                menu.insertItem(RecentMenu.shared.item(), at: open + 1)
                menu.delegate = RecentMenu.shared
            }
            holder.submenu = menu
            bar.addItem(holder)
            switch name {
            case .window: NSApplication.shared.windowsMenu = menu
            case .help: NSApplication.shared.helpMenu = menu
            default: break
            }
        }
        return bar
    }

    private static func fill(_ menu: NSMenu, with commands: [Command], keymap: Keymap) {
        var section = commands.first?.menu.section
        var submenus: [String: NSMenu] = [:]
        for command in commands {
            if command.menu.section != section {
                menu.addItem(.separator())
                section = command.menu.section
            }
            let item = item(command, keymap: keymap)
            guard let title = command.menu.submenu else {
                menu.addItem(item)
                continue
            }
            if submenus[title] == nil {
                let holder = NSMenuItem(title: title, action: nil, keyEquivalent: "")
                holder.submenu = NSMenu(title: title)
                submenus[title] = holder.submenu
                menu.addItem(holder)
            }
            submenus[title]?.addItem(item)
        }
    }

    /// 문맥 메뉴와 단추의 펼침 메뉴도 같은 항목을 쓴다.
    static func item(_ command: Command, keymap: Keymap) -> NSMenuItem {
        let item = NSMenuItem(title: command.title, action: #selector(CommandReceiver.performMenuCommand(_:)), keyEquivalent: "")
        if case .system(let selector) = command.action { item.action = selector }
        item.representedObject = MenuCommand(command.id)
        item.image = command.icon.map { $0.image(points: 13) }
        let shortcuts = keymap.shortcuts(of: command.id).filter { $0.scope == .anywhere }
        if let key = shortcuts.lazy.compactMap(\.menuKey).first {
            (item.keyEquivalent, item.keyEquivalentModifierMask) = key
        } else if let chord = shortcuts.first {
            // 메뉴는 두 단계 단축키를 스스로 보여 주지 못한다.
            let title = NSMutableAttributedString(string: command.title, attributes: [.font: NSFont.menuFont(ofSize: 0)])
            title.append(NSAttributedString(string: "    \(chord.text)", attributes: [.font: NSFont.menuFont(ofSize: 0), .foregroundColor: NSColor.tertiaryLabelColor]))
            item.attributedTitle = title
        }
        return item
    }
}

/// 파일 메뉴의 "최근 사용 열기". 어떤 macOS는 열기 바로 아래에 제 것을 스스로 넣는데, 코드로 만든 메뉴에서 늘 그런다는 보장이 없다. 우리 것을 두고 메뉴를 펼 때마다 채우며, 시스템의 것이 있으면 감춘다.
@MainActor
final class RecentMenu: NSObject, NSMenuDelegate {
    static let shared = RecentMenu()
    var recents: () -> [URL] = { NSDocumentController.shared.recentDocumentURLs }

    fileprivate func item() -> NSMenuItem {
        let holder = NSMenuItem(title: "최근 사용 열기", action: nil, keyEquivalent: "")
        holder.submenu = NSMenu(title: holder.title)
        holder.identifier = Self.name
        return holder
    }

    private static let name = NSUserInterfaceItemIdentifier("recent")

    func menuNeedsUpdate(_ menu: NSMenu) {
        guard let holder = menu.items.first(where: { $0.identifier == Self.name }), let own = holder.submenu else { return }
        let clear = #selector(NSDocumentController.clearRecentDocuments(_:))
        holder.isHidden = menu.items.contains { $0 !== holder && $0.submenu?.items.contains { $0.action == clear } == true }
        own.removeAllItems()
        for file in recents() {
            // 단축키를 누를 때도 불리므로 디스크에 묻지 않는다.
            let item = own.addItem(withTitle: file.lastPathComponent, action: #selector(open), keyEquivalent: "")
            (item.target, item.representedObject, item.toolTip) = (self, file, file.path)
        }
        if !own.items.isEmpty { own.addItem(.separator()) }
        own.addItem(withTitle: "메뉴 지우기", action: clear, keyEquivalent: "")
    }

    @objc private func open(_ sender: NSMenuItem) {
        guard let file = sender.representedObject as? URL else { return }
        NSDocumentController.shared.openDocument(withContentsOf: file, display: true) { _, _, error in if let error { NSApp.presentError(error) } }
    }
}

extension Shortcut {
    /// 메뉴가 스스로 듣고 보여 줄 수 있는 꼴. 두 단계 단축키는 `nil`이다.
    fileprivate var menuKey: (String, NSEvent.ModifierFlags)? {
        guard strokes.count == 1, let stroke = strokes.first else { return nil }
        var flags: NSEvent.ModifierFlags = []
        for (own, flag) in [(KeyStroke.Modifiers.control, NSEvent.ModifierFlags.control), (.option, .option), (.shift, .shift), (.command, .command)]
        where stroke.modifiers.contains(own) { flags.insert(flag) }
        let name = KeyStroke(code: stroke.code).text
        if name.count == 1, let character = name.first, character.isASCII { return (name.lowercased(), flags) }
        if name.first == "F", let number = Int(name.dropFirst()), let scalar = Unicode.Scalar(NSF1FunctionKey + number - 1) { return (String(Character(scalar)), flags) }
        return name == "↩" ? ("\r", flags) : nil
    }
}
