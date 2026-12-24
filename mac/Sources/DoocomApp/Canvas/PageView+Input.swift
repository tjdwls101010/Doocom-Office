import AppKit
import DoocomKit

/// 글자 입력. 조합 중인 글자는 엔진이 조판에만 얹고, 확정될 때 문서에 넣는다.
///
/// 입력기에게는 커서가 있는 문단 하나를 문서 전체인 것처럼 보여 준다. 범위는 모두 그 문단 안의 UTF-16 자리다.
extension PageView: @preconcurrency NSTextInputClient {
    public override func keyDown(with event: NSEvent) {
        NSCursor.setHiddenUntilMouseMoves(true)
        interpretKeyEvents([event])
    }

    /// 지금 시각. 이벤트의 `timestamp`와 같은 시계다.
    private var now: TimeInterval { ProcessInfo.processInfo.systemUptime }

    private func perform(_ work: () throws -> Void) {
        do { try work() } catch { delegate?.pageView(self, refused: error.localizedDescription) }
        refresh()
    }

    /// 조합 중이던 글자를 확정한다. 입력기도 조합이 끝났다는 것을 알아야 다음 글자를 새로 시작한다.
    func finishComposing() {
        guard hasMarkedText() else { return }
        session.commitComposing()
        inputContext?.discardMarkedText()
        refresh(scrollToCaret: false)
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
        refresh()
    }

    public func unmarkText() {
        session.commitComposing()
        refresh()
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
        case #selector(insertTab(_:)): perform { try session.type("\t", at: now) }
        case #selector(deleteBackward(_:)): perform { try session.delete(forward: false) }
        case #selector(deleteForward(_:)): perform { try session.delete(forward: true) }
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
        default: super.doCommand(by: selector)
        }
    }

    private func move(_ motion: Motion, extending: Bool = false) {
        session.move(motion, extending: extending)
        refresh()
    }

    public override func selectAll(_ sender: Any?) {
        finishComposing()
        session.selectAll()
        refresh(scrollToCaret: false)
    }
}
