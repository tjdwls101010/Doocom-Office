import AppKit

/// 문서의 창. 초점이 목록이나 단추나 글 칸에 있어도, 거기서 쓰지 않는 편집 명령과 글쇠는 본문의 것이다.
final class DocumentWindow: NSWindow {
    weak var page: PageView?
    private lazy var ownEditor = FieldEditor.make()

    /// 도구의 글 칸들이 함께 쓰는 편집기
    override func fieldEditor(_ createFlag: Bool, for object: Any?) -> NSText? { object is NSSecureTextField ? super.fieldEditor(createFlag, for: object) : ownEditor }

    var titleEditor: TitleEditor?

    /// 제목을 그 자리에서 고친다. 저장한 적 없는 문서면 저장할 곳을 묻는다. 고칠 수 없으면 거짓이다.
    @discardableResult
    func editTitle() -> Bool {
        guard titleEditor == nil, attachedSheet == nil, let own = windowController as? DocumentWindowController, let document = own.document as? NSDocument else { return titleEditor != nil }
        guard document.fileURL != nil else {
            document.save(nil)
            return true
        }
        titleEditor = TitleEditor(self, document, say: { [weak own] in own?.say($0, isUrgent: true) }, finish: { [weak self] in self?.makeFirstResponder(self?.page) })
        return titleEditor != nil
    }

    /// 제목을 눌렀다 떼면 고치고, 누른 채 끌면 창을 옮긴다. 제목 막대는 AppKit의 것이라 거기까지 가기 전에 본다.
    override func sendEvent(_ event: NSEvent) {
        if Tabs.ignores(event, for: self) || (windowController as? DocumentWindowController)?.peeker.takes(event) == true { return }
        let isPlain = event.modifierFlags.isDisjoint(with: [.command, .control, .option, .shift])
        guard event.type == .leftMouseDown, event.clickCount == 1, isPlain, isKeyWindow, titleEditor == nil, isOnTitle(event.locationInWindow) else { return super.sendEvent(event) }
        while let next = nextEvent(matching: [.leftMouseUp, .leftMouseDragged]) {
            if next.type == .leftMouseUp {
                editTitle()
                return
            }
            if hypot(next.locationInWindow.x - event.locationInWindow.x, next.locationInWindow.y - event.locationInWindow.y) > 3 { return performDrag(with: event) }
        }
    }

    private func isOnTitle(_ point: NSPoint) -> Bool {
        guard let title = TitleEditor.title(of: self) else { return false }
        let width = min(title.frame.width, (title.stringValue as NSString).size(withAttributes: [.font: title.font ?? .titleBarFont(ofSize: 0)]).width + 6)
        let at = title.convert(point, from: nil)
        return title.bounds.contains(at) && at.x <= width
    }

    /// 초점이 본문, 표, 찾기 칸, 목록 어디에 있어도 탭을 바꾸는 글쇠가 먼저다.
    override func performKeyEquivalent(with event: NSEvent) -> Bool { Tabs.ignores(event, for: self) || (windowController as? DocumentWindowController)?.takesTabKey(event) == true || super.performKeyEquivalent(with: event) }

    // MARK: 닫기 단추

    /// 닫기 단추가 원래 하던 일. 이 문서 하나를 닫는다. 원래 받던 것은 이 창 자신이라 붙들지 않는다.
    private var closing: Selector?
    private var closesOne = false

    /// 빨간 단추는 윈도우의 것이라 탭을 모두 닫는다. 그대로 두면 앞의 탭 하나만 닫힌다.
    func adoptCloseButton() {
        guard let button = standardWindowButton(.closeButton) else { return }
        closing = button.action
        (button.target, button.action) = (self, #selector(pressClose(_:)))
    }

    /// ⌘W. macOS는 닫기 단추를 누르는 것으로 하므로, 단추가 탭을 모두 닫지 않게 한다.
    override func performClose(_ sender: Any?) {
        closesOne = true
        defer { closesOne = false }
        super.performClose(sender)
    }

    @objc private func pressClose(_ sender: NSButton) {
        if !closesOne, Tabs.all(with: self).count > 1 { return Tabs.close(Tabs.all(with: self)) }
        closing.map { _ = tryToPerform($0, with: sender) }
    }

    // 응답 사슬의 끝이다. 앞의 것이 받지 않은 명령만 온다.
    @objc func undo(_ sender: Any?) { page?.undo(sender) }
    @objc func redo(_ sender: Any?) { page?.redo(sender) }
    @objc func copy(_ sender: Any?) { page?.copy(sender) }
    @objc func cut(_ sender: Any?) { page?.cut(sender) }
    @objc func delete(_ sender: Any?) { page?.delete(sender) }
    @objc func paste(_ sender: Any?) { page?.paste(sender) }
    @objc func pasteAsPlainText(_ sender: Any?) { page?.pasteAsPlainText(sender) }

    override func validateMenuItem(_ menuItem: NSMenuItem) -> Bool {
        let own = [#selector(undo(_:)), #selector(redo(_:)), #selector(copy(_:)), #selector(cut(_:)), #selector(delete(_:)), #selector(paste(_:)), #selector(pasteAsPlainText(_:))]
        guard let action = menuItem.action, own.contains(action), let page else { return super.validateMenuItem(menuItem) }
        return page.validateMenuItem(menuItem)
    }

    /// 글자와 지우기 키를 받지 않는 것(목록, 탭 띠)에 초점이 있었으면 본문이 받는다.
    override func keyDown(with event: NSEvent) {
        let isPlain = event.modifierFlags.isDisjoint(with: [.command, .control])
        let isErasing = event.keyCode == 0x33 || event.keyCode == 0x75
        // Tab과 Return과 Esc 같은 것은 창이 쓰고, 화살표 같은 기능 키는 U+F700부터다.
        let isTyping = event.characters?.unicodeScalars.first.map { $0.value > 0x20 && $0.value != 0x7F && !(0xF700...0xF8FF).contains($0.value) } ?? false
        guard isPlain, isErasing || isTyping, let page, firstResponder !== page, !page.isHiddenOrHasHiddenAncestor, makeFirstResponder(page) else { return super.keyDown(with: event) }
        page.keyDown(with: event)
    }
}

/// 글 칸의 편집기. 칸에서 글을 치거나 고른 동안에만 되돌리기와 복사를 받고, 아니면 바깥으로 넘긴다.
final class FieldEditor: NSTextView {
    private let history = UndoManager()
    /// 이 칸에 들어온 뒤로 글을 쳤는가. Return으로 넣으면 끝난 것이다.
    private var isTyping = false

    static func make() -> FieldEditor {
        let own = FieldEditor(frame: .zero)
        (own.isFieldEditor, own.allowsUndo, own.isRichText) = (true, true, false)
        return own
    }

    override var undoManager: UndoManager? { history }

    override func becomeFirstResponder() -> Bool {
        isTyping = false
        history.removeAllActions()
        return super.becomeFirstResponder()
    }

    override func didChangeText() {
        super.didChangeText()
        isTyping = true
    }

    override func doCommand(by selector: Selector) {
        if selector == #selector(insertNewline(_:)) { isTyping = false }
        super.doCommand(by: selector)
    }

    override func responds(to selector: Selector!) -> Bool {
        switch selector {
        case #selector(copy(_:)), #selector(cut(_:)), #selector(delete(_:)): isTyping || selectedRange().length > 0
        case #selector(undo(_:)), #selector(redo(_:)): isTyping
        default: super.responds(to: selector)
        }
    }

    @objc func undo(_ sender: Any?) {
        breakUndoCoalescing()
        history.undo()
    }

    @objc func redo(_ sender: Any?) { history.redo() }

    override func validateUserInterfaceItem(_ item: any NSValidatedUserInterfaceItem) -> Bool {
        switch item.action {
        case #selector(undo(_:)): history.canUndo
        case #selector(redo(_:)): history.canRedo
        default: super.validateUserInterfaceItem(item)
        }
    }
}
