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
                menu.insertItem(recentDocuments(), at: open + 1)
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

    /// AppKit은 이 동작이 든 메뉴를 "최근 항목 열기"로 알아보고 스스로 채운다.
    private static func recentDocuments() -> NSMenuItem {
        let holder = NSMenuItem(title: "최근 문서", action: nil, keyEquivalent: "")
        let menu = NSMenu(title: holder.title)
        menu.addItem(withTitle: "목록 지우기", action: #selector(NSDocumentController.clearRecentDocuments(_:)), keyEquivalent: "")
        holder.submenu = menu
        return holder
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
