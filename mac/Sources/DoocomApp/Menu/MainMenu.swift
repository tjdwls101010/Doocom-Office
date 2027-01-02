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
            if name == .app, let settings = menu.items.firstIndex(where: { ($0.representedObject as? MenuCommand)?.id == "app.settings" }) {
                // 설정과 가리기 사이가 macOS에서 서비스의 자리다. 내용은 시스템이 채운다.
                let services = NSMenuItem(title: "서비스", action: nil, keyEquivalent: "")
                services.submenu = NSMenu(title: services.title)
                menu.insertItem(services, at: settings + 1)
                menu.insertItem(.separator(), at: settings + 1)
                NSApplication.shared.servicesMenu = services.submenu
            }
            holder.submenu = menu
            bar.addItem(holder)
            switch name {
            case .edit: menu.delegate = LiveTitles.shared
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
                // 스타일의 이름은 문서마다 다르다. 펼 때 적는다.
                if command.id.name.hasPrefix("style.apply.") { holder.submenu?.delegate = LiveTitles.shared }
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
        show(command.title, on: item, keymap: keymap)
        return item
    }

    /// 이름과 단축키를 보인다.
    fileprivate static func show(_ name: String, on item: NSMenuItem, keymap: Keymap) {
        guard let command = item.representedObject as? MenuCommand else { return }
        (item.title, item.attributedTitle) = (name, nil)
        let shortcuts = keymap.shortcuts(of: command.id).filter { $0.scope == .anywhere }
        if let key = shortcuts.lazy.compactMap(\.menuKey).first {
            (item.keyEquivalent, item.keyEquivalentModifierMask) = key
        } else if let chord = shortcuts.first {
            // 메뉴는 두 단계 단축키를 스스로 보여 주지 못한다.
            let title = NSMutableAttributedString(string: name, attributes: [.font: NSFont.menuFont(ofSize: 0)])
            title.append(NSAttributedString(string: "    \(chord.text)", attributes: [.font: NSFont.menuFont(ofSize: 0), .foregroundColor: NSColor.tertiaryLabelColor]))
            item.attributedTitle = title
        }
    }
}

/// 파일 메뉴의 "최근 사용 열기". macOS는 열기 바로 아래에 제 것을 스스로 넣는데, 그 목록은 업데이트하면 비워진다(`Recents`). 시스템의 것을 감추고 우리 것을 메뉴를 펼 때마다 채운다.
@MainActor
final class RecentMenu: NSObject, NSMenuDelegate {
    static let shared = RecentMenu()
    var recents: () -> [URL] = { DocumentController.recents.files }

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
        for other in menu.items where other !== holder && other.submenu?.items.contains(where: { $0.action == clear }) == true { other.isHidden = true }
        own.removeAllItems()
        // 더 오래된 것은 홈에 있다.
        for file in recents().prefix(10) {
            // 단축키를 누를 때도 불리므로 디스크에 묻지 않는다.
            let item = own.addItem(withTitle: file.lastPathComponent, action: #selector(open), keyEquivalent: "")
            (item.target, item.representedObject, item.toolTip) = (self, file, file.path)
        }
        if !own.items.isEmpty { own.addItem(.separator()) }
        own.addItem(withTitle: "메뉴 지우기", action: clear, keyEquivalent: "")
    }

    @objc private func open(_ sender: NSMenuItem) {
        guard let file = sender.representedObject as? URL else { return }
        NSDocumentController.shared.openDocument(withContentsOf: DocumentController.recents.find(file), display: true) { _, _, error in if let error { NSApp.presentError(error) } }
    }
}

/// 편집 메뉴의 되돌리기와 다시 실행이 무엇을 할지, 스타일의 메뉴가 무슨 스타일인지 말하게 한다. 글을 치는 칸이나 다른 창에 있으면 본문의 것이 아니므로, 메뉴를 열 때마다 본문이 받을 것인지부터 본다.
@MainActor
private final class LiveTitles: NSObject, NSMenuDelegate {
    static let shared = LiveTitles()

    func menuNeedsUpdate(_ menu: NSMenu) {
        for item in menu.items {
            guard let id = (item.representedObject as? MenuCommand)?.id, let action = item.action else { continue }
            if id.name.hasPrefix("style.apply.") {
                let window = NSApplication.shared.mainWindow?.windowController as? DocumentWindowController
                MainMenu.show(window.map { CommandTable[id].name(in: $0.stateNow) } ?? CommandTable[id].title, on: item, keymap: window?.keymap ?? DocumentController.preferences.keymap)
                continue
            }
            guard ["edit.undo", "edit.redo"].contains(id) else { continue }
            // 목록이나 단추에 초점이 있으면 창이 받아 본문에 넘긴다.
            let taker = NSApplication.shared.target(forAction: action, to: nil, from: item)
            let window = ((taker as? PageView)?.window ?? taker as? DocumentWindow ?? (taker as? LivePanel)?.document)?.windowController as? DocumentWindowController
            MainMenu.show(window.map { CommandTable[id].name(in: $0.stateNow) } ?? CommandTable[id].title, on: item, keymap: window?.keymap ?? DocumentController.preferences.keymap)
        }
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
        return ["↩": ("\r", flags), "⇥": ("\t", flags)][name]
    }
}
