import AppKit
import DoocomKit

/// 글자 입력. 조합 중인 글자는 엔진이 조판에만 얹고, 확정될 때 문서에 넣는다.
///
/// 입력기에게는 커서가 있는 문단 하나를 문서 전체인 것처럼 보여 준다. 범위는 모두 그 문단 안의 UTF-16 자리다.
extension PageView: @preconcurrency NSTextInputClient {
    public override func keyDown(with event: NSEvent) {
        if delegate?.pageView(self, handles: event) == true { return }
        NSCursor.setHiddenUntilMouseMoves(true)
        interpretKeyEvents([event])
    }

    /// ⌘나 ⌃가 든 키는 여기로 먼저 온다. 메뉴보다 앞서 보아야 설정에서 바꾼 단축키와 두 단계 단축키가 듣는다.
    public override func performKeyEquivalent(with event: NSEvent) -> Bool {
        guard window?.firstResponder === self, delegate?.pageView(self, handles: event) == true else { return super.performKeyEquivalent(with: event) }
        return true
    }

    /// 지금 시각. 이벤트의 `timestamp`와 같은 시계다.
    private var now: TimeInterval { ProcessInfo.processInfo.systemUptime }

    private func perform(_ work: () throws -> Void) {
        isExtending = false
        do { try work() } catch { delegate?.pageView(self, refused: error.localizedDescription) }
        refresh(contentChanged: true)
    }

    /// 조합 중이던 글자를 확정한다. 입력기도 조합이 끝났다는 것을 알아야 다음 글자를 새로 시작한다.
    func finishComposing() {
        guard hasMarkedText() else { return }
        session.commitComposing()
        inputContext?.discardMarkedText()
        refresh(scrollToCaret: false, contentChanged: true)
    }

    // MARK: 입력기가 부르는 것

    public func insertText(_ string: Any, replacementRange: NSRange) {
        let text = plain(string)
        perform {
            if isElsewhere(replacementRange) {
                try session.type(text, over: replacementRange, at: now)
            } else {
                try session.type(text, at: now)
            }
        }
    }

    public func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) {
        let text = plain(string)
        do {
            select(replacementRange)
            try session.setComposing(text, at: now)
        } catch {
            inputContext?.discardMarkedText()
            delegate?.pageView(self, refused: error.localizedDescription)
        }
        refresh(contentChanged: true)
    }

    public func unmarkText() {
        session.commitComposing()
        refresh(contentChanged: true)
    }

    /// 입력기가 이미 있는 글을 바꾸려 할 때(한자 변환 등) 그 범위를 고른다. 조합 중이면 바꿀 것은 조합 중인 글자뿐이다.
    private func select(_ range: NSRange) {
        if isElsewhere(range) { session.selectInParagraph(range) }
    }

    /// 입력기가 지금 고른 곳이 아닌 다른 곳을 가리키는가
    private func isElsewhere(_ range: NSRange) -> Bool {
        range.location != NSNotFound && !hasMarkedText() && range != session.paragraphSelection
    }

    private func plain(_ string: Any) -> String {
        (string as? NSAttributedString)?.string ?? string as? String ?? ""
    }

    public func hasMarkedText() -> Bool { session.composingLength > 0 }

    public func markedRange() -> NSRange {
        let length = session.composingLength
        return length == 0 ? NSRange(location: NSNotFound, length: 0) : NSRange(location: session.paragraphSelection.location, length: length)
    }

    public func selectedRange() -> NSRange {
        let selection = session.paragraphSelection
        let length = session.composingLength
        return length == 0 ? selection : NSRange(location: selection.location + length, length: 0)
    }

    public func validAttributesForMarkedText() -> [NSAttributedString.Key] { [] }

    public func attributedSubstring(forProposedRange range: NSRange, actualRange: NSRangePointer?) -> NSAttributedString? {
        let text = session.paragraphText as NSString
        let clipped = NSIntersectionRange(range, NSRange(location: 0, length: text.length))
        guard clipped.length > 0 else { return nil }
        actualRange?.pointee = clipped
        return NSAttributedString(string: text.substring(with: clipped))
    }

    /// 한자 후보 창이 뜰 자리
    public func firstRect(forCharacterRange range: NSRange, actualRange: NSRangePointer?) -> NSRect {
        let place = session.composingAreas.first ?? session.selectionAreas.first ?? session.caret
        guard let window else { return .zero }
        return window.convertToScreen(convert(viewRect(place), to: nil))
    }

    public func characterIndex(for point: NSPoint) -> Int { session.paragraphSelection.location }

    // MARK: 입력기가 쓰지 않은 키

    public override func doCommand(by selector: Selector) {
        switch selector {
        case #selector(insertNewline(_:)): perform { try session.type("\n", at: now) }
        case #selector(insertLineBreak(_:)): perform { try session.type("\u{2028}", at: now) }
        case #selector(insertTab(_:)): if !moveToCell(forward: true) { perform { try session.type("\t", at: now) } }
        case #selector(insertBacktab(_:)): if !moveToCell(forward: false) { super.doCommand(by: selector) }
        case #selector(deleteBackward(_:)): perform { try session.delete(forward: false) }
        case #selector(deleteForward(_:)): perform { try session.delete(forward: true) }
        case #selector(deleteWordBackward(_:)): deleteWord(forward: false)
        case #selector(deleteWordForward(_:)): deleteWord(forward: true)
        case #selector(cancelOperation(_:)): leaveSelection()
        // Mac의 ⌃A와 ⌃E
        case #selector(moveToBeginningOfParagraph(_:)): moveInParagraph(to: 0)
        case #selector(moveToEndOfParagraph(_:)): moveInParagraph(to: session.paragraphText.utf16.count)
        case #selector(moveLeft(_:)): move(.left)
        case #selector(moveRight(_:)): move(.right)
        case #selector(moveUp(_:)): move(.up)
        case #selector(moveDown(_:)): move(.down)
        case #selector(moveLeftAndModifySelection(_:)): move(.left, extending: true)
        case #selector(moveRightAndModifySelection(_:)): move(.right, extending: true)
        case #selector(moveUpAndModifySelection(_:)): move(.up, extending: true)
        case #selector(moveDownAndModifySelection(_:)): move(.down, extending: true)
        case #selector(moveToBeginningOfLine(_:)), #selector(moveToLeftEndOfLine(_:)): move(.lineStart)
        case #selector(moveToEndOfLine(_:)), #selector(moveToRightEndOfLine(_:)): move(.lineEnd)
        case #selector(moveToBeginningOfLineAndModifySelection(_:)), #selector(moveToLeftEndOfLineAndModifySelection(_:)):
            move(.lineStart, extending: true)
        case #selector(moveToEndOfLineAndModifySelection(_:)), #selector(moveToRightEndOfLineAndModifySelection(_:)):
            move(.lineEnd, extending: true)
        case #selector(moveToBeginningOfDocument(_:)): move(.documentStart)
        case #selector(moveToEndOfDocument(_:)): move(.documentEnd)
        case #selector(moveToBeginningOfDocumentAndModifySelection(_:)): move(.documentStart, extending: true)
        case #selector(moveToEndOfDocumentAndModifySelection(_:)): move(.documentEnd, extending: true)
        case #selector(moveWordLeft(_:)): moveWord(forward: false)
        case #selector(moveWordRight(_:)): moveWord(forward: true)
        case #selector(moveWordLeftAndModifySelection(_:)): moveWord(forward: false, extending: true)
        case #selector(moveWordRightAndModifySelection(_:)): moveWord(forward: true, extending: true)
        case #selector(pageDown(_:)), #selector(scrollPageDown(_:)): movePage(1)
        case #selector(pageUp(_:)), #selector(scrollPageUp(_:)): movePage(-1)
        case #selector(pageDownAndModifySelection(_:)): movePage(1, extending: true)
        case #selector(pageUpAndModifySelection(_:)): movePage(-1, extending: true)
        default: super.doCommand(by: selector)
        }
    }

    private func move(_ motion: Motion, extending: Bool = false) {
        switch session.context?.selected.kind {
        // 셀 블록에서는 칸을 옮겨 다닌다. 더 갈 칸이 없으면 그대로 있는다.
        case .cells: _ = session.moveCells(motion, extending: extending || isExtending)
        case .object: if !nudgeObject(motion, resizing: extending) { fallthrough }
        default: session.move(motion, extending: extending || isExtending)
        }
        refresh()
    }

    private func moveInParagraph(to offset: Int) {
        session.selectInParagraph(NSRange(location: offset, length: 0))
        refresh()
    }

    /// 셀 블록이나 고른 개체에서 글로 돌아간다.
    private func leaveSelection() {
        isExtending = false
        guard let context = session.context, context.selected.kind == .cells || context.selected.kind == .object, let place = session.place else { return }
        try? session.select(from: place.to, to: place.to)
        refresh()
    }

    /// 고른 개체를 화살표로 1mm씩 옮기고, ⇧와 함께 누르면 크기를 바꾼다.
    private func nudgeObject(_ motion: Motion, resizing: Bool) -> Bool {
        let step = 72 / 25.4
        let delta: CGSize
        switch motion {
        case .left: delta = CGSize(width: -step, height: 0)
        case .right: delta = CGSize(width: step, height: 0)
        case .up: delta = CGSize(width: 0, height: -step)
        case .down: delta = CGSize(width: 0, height: step)
        default: return false
        }
        guard let call = resizing ? ObjectMove.resize(session, by: delta) : ObjectMove.move(session, by: delta) else {
            delegate?.pageView(self, refused: ObjectMove.anchored)
            return true
        }
        delegate?.pageView(self, run: call)
        return true
    }

    /// 표에서 다음 칸으로 간다. 마지막 칸이면 줄을 하나 늘린다. 표 안이 아니면 거짓이다.
    private func moveToCell(forward: Bool) -> Bool {
        guard let context = session.context, context.selected.kind != .object, let table = context.table, let cell = context.cell.flatMap(CellSpan.init), let size = session.size(ofTable: table) else { return false }
        finishComposing()
        func go(_ row: Int, _ column: Int) -> Bool { (try? session.selectCells("r\(row)c\(column)", of: table)) != nil }
        try? session.selectCells(context.cell, of: table)
        var moved = session.moveCells(forward ? .right : .left, extending: false)
        let row = cell.rows.lowerBound + (forward ? 1 : -1)
        if !moved, (1...size.rows).contains(row) { moved = go(row, forward ? 1 : size.columns) }
        if !moved, forward {
            delegate?.pageView(self, run: EngineCall(.tableInsertRows, with: ["row": .number(Double(size.rows)), "side": "below"]))
            moved = go(size.rows + 1, 1)
        }
        // 칸을 고른 채로 두지 않고 그 칸의 글에 커서를 둔다.
        if let place = session.place { try? session.select(from: place.from, to: place.from) }
        refresh()
        return true
    }

    /// 낱말 하나를 건너뛴다. 문단의 끝에서는 다음 문단으로 넘어간다.
    private func moveWord(forward: Bool, extending: Bool = false) {
        let extending = extending || isExtending
        let motion: Motion = forward ? .right : .left
        if !extending, !session.selectionAreas.isEmpty { session.move(motion, extending: false) }
        let text = session.paragraphText
        // 선택이 있으면 커서는 그 한쪽 끝에 있다. 한 글자 옮겨 보지 않고는 어느 쪽인지 알 수 없어 글자마다 다시 묻는다.
        session.move(motion, extending: extending)
        guard session.paragraphText == text else { return refresh() }
        let start = caretOffset(forward: forward)
        let end = NSAttributedString(string: text).nextWord(from: forward ? max(0, start - 1) : start + 1, forward: forward)
        for _ in 0..<text.utf16.count where forward ? caretOffset(forward: true) < end : caretOffset(forward: false) > end { session.move(motion, extending: extending) }
        refresh()
    }

    private func caretOffset(forward: Bool) -> Int {
        let range = session.paragraphSelection
        return forward ? NSMaxRange(range) : range.location
    }

    func deleteWord(forward: Bool) {
        if session.selectionAreas.isEmpty { moveWord(forward: forward, extending: true) }
        perform { try session.delete(forward: forward) }
    }

    /// 커서부터 줄의 끝까지, `whole`이면 줄의 처음부터 지운다.
    func deleteLine(whole: Bool) {
        if whole { session.move(.lineStart, extending: false) }
        session.move(.lineEnd, extending: true)
        guard session.paragraphSelection.length > 0 else { return refresh() }
        perform { try session.delete(forward: true) }
    }

    /// 한 화면만큼 커서와 화면을 함께 옮긴다.
    private func movePage(_ way: CGFloat, extending: Bool = false) {
        let step = max(40, visibleRect.height - 60) * way
        let caret = viewRect(session.caret)
        let target = pagePoint(CGPoint(x: caret.midX, y: min(max(caret.midY + step, 0), bounds.maxY - 1)))
        session.move(toPage: target.page, point: target.point, extending: extending || isExtending)
        scroll(CGPoint(x: visibleRect.minX, y: min(max(visibleRect.minY + step, 0), max(0, bounds.height - visibleRect.height))))
        refresh()
    }

    // MARK: 클립보드

    @objc func copy(_ sender: Any?) { _ = putOnPasteboard() }

    @objc func cut(_ sender: Any?) {
        guard putOnPasteboard() else { return }
        perform { try session.delete(forward: true) }
    }

    @objc func delete(_ sender: Any?) { perform { try session.delete(forward: true) } }

    private func putOnPasteboard() -> Bool {
        finishComposing()
        guard let content = session.clipboard else { return false }
        ClipboardBridge.write(content, to: NSPasteboard.general)
        return true
    }

    @objc func paste(_ sender: Any?) { paste(.keep) }

    @objc func pasteAsPlainText(_ sender: Any?) { paste(.text) }

    func paste(_ look: ClipboardBridge.Look) {
        finishComposing()
        guard let params = ClipboardBridge.read(NSPasteboard.general, look: look) else { return NSSound.beep() }
        delegate?.pageView(self, run: EngineCall(.textPaste, with: params))
    }

    public override func selectAll(_ sender: Any?) {
        finishComposing()
        session.selectAll()
        refresh(scrollToCaret: false)
    }
}
