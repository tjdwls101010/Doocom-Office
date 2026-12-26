import AppKit
import DoocomKit

/// 오른쪽 단추 메뉴. 눌린 곳에서 쓸 수 있는 것만 담는다.
@MainActor
enum ContextMenu {
    /// 무엇을 눌렀는가에 따라 앞에 오는 것이 다르다.
    static func commands(_ state: DocumentState) -> [[CommandID]] { field(state) + place(state) }

    /// 눌린 필드에 하는 일
    private static func field(_ state: DocumentState) -> [[CommandID]] {
        switch state.field?.kind {
        case "hyperlink": [["field.link.open", "field.link.edit", "field.link.remove"]]
        case "click_here": [["field.click-here.edit", "field.click-here.remove"]]
        case "bookmark": [["field.bookmark.edit", "field.bookmark.remove"]]
        default: []
        }
    }

    private static func place(_ state: DocumentState) -> [[CommandID]] {
        let edit: [CommandID] = ["edit.cut", "edit.copy", "edit.paste", "edit.paste.text"]
        if state.context.isObjectPicked { return [edit] + (state.picture == .none ? [] : [["object.picture"]]) + [["object.properties", "object.caption"], ["object.front", "object.forward", "object.backward", "object.back"], ["object.over-text", "object.behind-text"], ["object.delete"]] }
        let shape: [CommandID] = ["char.shape", "para.shape", "style.dialog"]
        guard state.context.table != nil else { return [edit, shape, state.hasSelection ? ["insert.hyperlink", "edit.format.copy", "edit.format.paste"] : ["insert.character", "insert.footnote", "table.create"]] }
        return [
            edit, ["cell.merge", "cell.split", "table.equalize.widths", "table.equalize.heights"], ["table.sum", "table.average"],
            ["table.insert.above", "table.insert.below", "table.insert.left", "table.insert.right"], ["table.delete.row", "table.delete.column", "table.delete"],
            ["table.properties", "cell.border", "object.caption"], shape,
        ]
    }

    static func make(for window: DocumentWindowController, at point: CGPoint) -> NSMenu {
        window.refreshNow()
        let menu = NSMenu()
        if let mistake = window.pageView.spelling.mistake(at: point, in: window.pageView) { addSpelling(mistake, to: menu, window) }
        for group in commands(window.state) {
            if menu.numberOfItems > 0 { menu.addItem(.separator()) }
            for id in group { menu.addItem(MainMenu.item(CommandTable[id], keymap: window.keymap)) }
        }
        return menu
    }

    static func addSpelling(_ mistake: SpellingMarks.Mistake, to menu: NSMenu, _ window: DocumentWindowController) {
        let guesses = window.pageView.spelling.checker.guesses(for: mistake.word).prefix(5)
        let reason = window.state.locked
        for guess in guesses { menu.addItem(ClosureItem(guess, unavailable: reason) { [weak window] in window?.replace(mistake, with: guess) }) }
        if guesses.isEmpty {
            let none = NSMenuItem(title: "추천할 말이 없습니다", action: nil, keyEquivalent: "")
            none.isEnabled = false
            menu.addItem(none)
        }
        for (title, act) in [("이 문서에서 “\(mistake.word)” 무시", { $0.ignore(mistake.word) }), ("“\(mistake.word)” 배우기", { $0.learn(mistake.word) })] as [(String, (SpellChecking) -> Void)] {
            menu.addItem(ClosureItem(title) { [weak window] in
                guard let window else { return }
                act(window.pageView.spelling.checker)
                window.pageView.spelling.check(in: window.pageView)
            })
        }
    }
}

/// 명령 표에 없는, 그 자리에서만 뜻이 있는 항목
final class ClosureItem: NSMenuItem, NSMenuItemValidation {
    private let act: () -> Void
    private let isAvailable: Bool

    /// `unavailable`은 지금 쓸 수 없는 까닭이다.
    init(_ title: String, unavailable: String? = nil, act: @escaping () -> Void) {
        (self.act, isAvailable) = (act, unavailable == nil)
        super.init(title: title, action: #selector(pressed), keyEquivalent: "")
        target = self
        (isEnabled, toolTip) = (isAvailable, unavailable)
    }

    func validateMenuItem(_ menuItem: NSMenuItem) -> Bool { isAvailable }

    @available(*, unavailable)
    required init(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    @objc private func pressed() { act() }
}

extension DocumentWindowController {
    func replace(_ mistake: SpellingMarks.Mistake, with word: String) {
        do {
            try session.select(from: mistake.from, to: mistake.to)
            try session.type(word, at: ProcessInfo.processInfo.systemUptime)
        } catch { say(error.localizedDescription, isUrgent: true) }
        pageView.refresh(contentChanged: true)
    }
}
