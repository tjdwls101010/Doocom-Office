import AppKit
import DoocomKit

/// 글자 입력. 조합 중인 글자는 엔진이 조판에만 얹고, 확정될 때 문서에 넣는다.
///
/// 입력기에게는 커서가 있는 문단 하나를 문서 전체인 것처럼 보여 준다. 범위는 모두 그 문단 안의 UTF-16 자리다.
extension PageView: @preconcurrency NSTextInputClient {
    public override func keyDown(with event: NSEvent) {
        if delegate?.pageViewHolds(self) == true { return }
        hovered = nil
        if ignoresHeldReturn {
            if event.isARepeat, event.keyCode == 0x24 || event.keyCode == 0x4C { return }
            ignoresHeldReturn = false
        }
        if event.keyCode == KeyStroke.escape.code, cancelDrag() { return }
        if delegate?.pageView(self, handles: event) == true { return }
        NSCursor.setHiddenUntilMouseMoves(true)
        if moveToLineEdge(event) { return }
        interpretKeyEvents([event])
    }

    /// Home과 End는 한글처럼 줄의 처음과 끝, ⌃나 ⌘과 함께면 문서의 처음과 끝이다. macOS가 정한 뜻(커서를 두고 화면만 옮기기, ⇧와 함께면 문서 끝까지 고르기)은 ⌘↑↓로도 할 수 있다.
    private func moveToLineEdge(_ event: NSEvent) -> Bool {
        let (home, end): (UInt16, UInt16) = (0x73, 0x77)
        guard event.keyCode == home || event.keyCode == end else { return false }
        finishComposing()
        let wholeDocument = !event.modifierFlags.isDisjoint(with: [.control, .command])
        move(event.keyCode == home ? (wholeDocument ? .documentStart : .lineStart) : (wholeDocument ? .documentEnd : .lineEnd), extending: event.modifierFlags.contains(.shift))
        return true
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

    /// 조합 중인 글자를 확정하지 않고 버린다.
    func dropComposing() {
        guard hasMarkedText() else { return }
        inputContext?.discardMarkedText()
        try? session.setComposing("", at: now)
        refresh(scrollToCaret: false, contentChanged: true)
    }

    // MARK: 입력기가 부르는 것

    /// 지우기 글쇠를 누른 것인가. 두벌식은 방금 친 글자를 지울 때도 글을 바꿔 넣어, 글쇠를 보아야 안다. 시험은 이것을 바꾼다.
    static var isErasing: () -> Bool = { NSApplication.shared.currentEvent.map { $0.type == .keyDown && $0.keyCode == 0x33 } ?? false }

    public func insertText(_ string: Any, replacementRange: NSRange) {
        let text = plain(string)
        perform {
            if isElsewhere(replacementRange) {
                try session.type(text, over: replacementRange, at: now, isErasing: Self.isErasing())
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
    ///
    /// 개체나 칸을 고른 채면 그대로 둔다. 범위로 옮기면 고른 것이 풀려, 막았어야 할 글이 옆에 들어간다.
    private func select(_ range: NSRange) {
        guard session.context?.selected.kind != .object, session.context?.selected.kind != .cells else { return }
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

    /// 이 범위의 글자가 놓인 자리. 한자 후보 창과 사전 찾아보기가 여기 뜬다. 조합 중인 글자는 아직 문서에 없어 그 자리를 준다.
    public func firstRect(forCharacterRange range: NSRange, actualRange: NSRangePointer?) -> NSRect {
        let isAsked = !hasMarkedText() && range.length > 0 && range != session.paragraphSelection
        let asked = isAsked ? caretParagraph.flatMap { session.areas(from: "\($0)@\(range.location)", to: "\($0)@\(NSMaxRange(range))").first } : nil
        let place = asked ?? session.composingAreas.first ?? session.selectionAreas.first ?? session.caret
        guard let window else { return .zero }
        return window.convertToScreen(convert(viewRect(place), to: nil))
    }

    /// 화면의 점에 놓인 글자. 입력기에는 커서가 있는 문단이 글의 전부라, 다른 문단이나 빈 곳이면 없다고 답한다.
    public func characterIndex(for point: NSPoint) -> Int {
        guard let window, !hasMarkedText() else { return NSNotFound }
        let target = pagePoint(convert(window.convertPoint(fromScreen: point), from: nil))
        let parts = session.under(onPage: target.page, at: target.point)?.at?.split(separator: "@") ?? []
        guard parts.count == 2, String(parts[0]) == caretParagraph, let index = Int(parts[1]) else { return NSNotFound }
        return index
    }

    private var caretParagraph: String? { session.place.flatMap { $0.caret.split(separator: "@").first.map(String.init) } }

    // MARK: 입력기가 쓰지 않은 키

    public override func doCommand(by selector: Selector) {
        // 조합하던 글자를 두고 온 키다. 엔진만 확정하면 입력기는 조합이 이어지는 줄 안다.
        finishComposing()
        switch selector {
        case #selector(insertNewline(_:)), #selector(insertNewlineIgnoringFieldEditor(_:)): if !enterPicked() { perform { try session.type("\n", at: now) } }
        case #selector(insertLineBreak(_:)): perform { try session.type("\u{2028}", at: now) }
        case #selector(insertTab(_:)): if !moveToCell(forward: true) { perform { try session.type("\t", at: now) } }
        // 표 안에서 ⌥Tab은 탭 글자를 넣는다.
        case #selector(insertTabIgnoringFieldEditor(_:)): perform { try session.type("\t", at: now) }
        case #selector(insertBacktab(_:)): if !moveToCell(forward: false) { super.doCommand(by: selector) }
        case #selector(deleteBackward(_:)): perform { try session.delete(forward: false, at: now) }
        case #selector(deleteForward(_:)): perform { try session.delete(forward: true, at: now) }
        case #selector(deleteWordBackward(_:)): deleteWord(forward: false)
        case #selector(deleteWordForward(_:)): deleteWord(forward: true)
        case #selector(deleteToBeginningOfLine(_:)):
            let isPicked = hasPicked
            if !isPicked { session.move(.lineStart, extending: true) }
            if hasPicked { perform { try deletePassed(forward: false, isPicked) } }
        case #selector(deleteToEndOfLine(_:)): deleteForward { session.move(.lineEnd, extending: true) }
        case #selector(deleteToEndOfParagraph(_:)): deleteForward { session.move(toOffset: session.paragraphText.utf16.count, extending: true) }
        case #selector(cancelOperation(_:)): if delegate?.pageViewDismisses(self) != true, !leaveSelection() { delegate?.pageViewHasNothingToLeave(self) }
        // Mac의 ⌃A와 ⌃E, ⌥↑와 ⌥↓의 둘째 걸음
        case #selector(moveToBeginningOfParagraph(_:)): moveInParagraph(forward: false)
        case #selector(moveToEndOfParagraph(_:)): moveInParagraph(forward: true)
        case #selector(moveToBeginningOfParagraphAndModifySelection(_:)): moveInParagraph(forward: false, extending: true)
        case #selector(moveToEndOfParagraphAndModifySelection(_:)): moveInParagraph(forward: true, extending: true)
        case #selector(moveParagraphBackwardAndModifySelection(_:)): extendParagraph(forward: false)
        case #selector(moveParagraphForwardAndModifySelection(_:)): extendParagraph(forward: true)
        case #selector(moveLeft(_:)), #selector(moveBackward(_:)): move(.left)
        case #selector(moveRight(_:)), #selector(moveForward(_:)): move(.right)
        case #selector(moveUp(_:)): move(.up)
        case #selector(moveDown(_:)): move(.down)
        case #selector(moveLeftAndModifySelection(_:)), #selector(moveBackwardAndModifySelection(_:)): move(.left, extending: true)
        case #selector(moveRightAndModifySelection(_:)), #selector(moveForwardAndModifySelection(_:)): move(.right, extending: true)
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
        case #selector(moveWordLeft(_:)), #selector(moveWordBackward(_:)): moveWord(forward: false)
        case #selector(moveWordRight(_:)), #selector(moveWordForward(_:)): moveWord(forward: true)
        case #selector(moveWordLeftAndModifySelection(_:)), #selector(moveWordBackwardAndModifySelection(_:)): moveWord(forward: false, extending: true)
        case #selector(moveWordRightAndModifySelection(_:)), #selector(moveWordForwardAndModifySelection(_:)): moveWord(forward: true, extending: true)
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
        // 고칠 수 없는 문서에서는 개체를 두고 커서를 옮긴다.
        case .object: if !isEditable || !nudgeObject(motion, resizing: extending) { fallthrough }
        default: session.move(motion, extending: extending || isExtending)
        }
        refresh()
    }

    private func moveInParagraph(forward: Bool, extending: Bool = false) {
        session.move(toOffset: forward ? session.paragraphText.utf16.count : 0, extending: extending || isExtending)
        refresh()
    }

    /// ⌥⇧↑와 ⌥⇧↓. 이미 문단의 끝이면 다음 문단의 끝까지다.
    private func extendParagraph(forward: Bool) {
        let before = session.caretOffset
        moveInParagraph(forward: forward, extending: true)
        guard session.caretOffset == before else { return }
        session.move(forward ? .right : .left, extending: true)
        moveInParagraph(forward: forward, extending: true)
    }

    /// 셀 블록이나 고른 개체에서 글로 돌아간다.
    /// 놓을 것이 없었으면 거짓이다.
    private func leaveSelection() -> Bool {
        let wasExtending = isExtending
        isExtending = false
        guard let context = session.context, context.selected.kind == .cells || context.selected.kind == .object, let place = session.place else {
            // 머리말·꼬리말·바탕쪽에서는 본문으로 나온다.
            guard session.leaveRepeated() else { return wasExtending }
            refresh()
            return true
        }
        try? session.select(from: place.to, to: place.to)
        refresh()
        return true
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
        guard let (page, from) = pickedPlace() else { return false }
        let paper = session.pageSize(page)
        let wanted = resizing ? ObjectMove.resized(session, from, by: delta) : from.offsetBy(dx: delta.width, dy: delta.height)
        let to = wanted.map { resizing ? ObjectMove.fitted($0, from: from, on: paper, keepsRatio: false) : ObjectMove.held($0, from: from, on: paper) }
        guard let to, let call = resizing ? ObjectMove.resize(session, from: from, to: to) : ObjectMove.move(session, from: from, to: to) else {
            delegate?.pageView(self, refused: resizing ? ObjectMove.fixed : ObjectMove.anchored)
            return true
        }
        if !ObjectMove.isSame(to, from) { delegate?.pageView(self, run: call) } else if !resizing || delta.width > 0 || delta.height > 0 { delegate?.pageView(self, refused: ObjectMove.atEdge) }
        return true
    }

    /// 고른 개체가 놓인 쪽과 네모. 거의 언제나 커서가 있는 쪽이나 보이는 쪽이다.
    func pickedPlace() -> (page: Int, rect: CGRect)? {
        guard let object = session.context?.object?.object else { return nil }
        for page in [session.caret.page] + visiblePages + Array(0..<session.pageCount) {
            if let own = handles.geometry(page, self).objects.first(where: { $0.object == object }) { return (page, own.rect) }
        }
        return nil
    }

    /// 표에서 다음 칸으로 간다. 마지막 칸이면 줄을 하나 늘린다. 표의 칸 안이 아니면 거짓이다.
    private func moveToCell(forward: Bool) -> Bool {
        // 칸 안의 글상자나 각주에서는 칸을 옮기지 않는다.
        guard let context = session.context, context.selected.kind != .object, let table = context.table, let place = session.place, place.to.dropFirst(table.count + 1).split(separator: "/").count == 2, place.to.hasPrefix("\(table)/r") else { return false }
        finishComposing()
        if !session.stepCell(forward: forward), forward {
            if !isEditable { delegate?.pageView(self, refused: "배포용 문서에서는 표에 줄을 추가할 수 없습니다") } else if let size = session.size(ofTable: table) {
                delegate?.pageView(self, run: EngineCall(.tableInsertRows, with: ["row": .number(Double(size.rows)), "side": "below"]))
                try? session.select(from: "\(table)/r\(size.rows + 1)c1/p1@0", to: "\(table)/r\(size.rows + 1)c1/p1@0")
            }
        }
        refresh()
        return true
    }

    /// 낱말 하나를 건너뛴다. macOS의 글 상자처럼 빈칸과 문장부호만 지나서는 멈추지 않고, 문단의 끝에서는 다음 문단의 첫 낱말로 이어진다. 표나 그림은 낱말 하나로 센다.
    private func moveWord(forward: Bool, extending: Bool = false) {
        let extending = extending || isExtending
        let step: Motion = forward ? .right : .left
        if !extending, session.hasSelection { session.move(step, extending: false) }
        while true {
            let (text, at) = (NSAttributedString(string: session.paragraphWords), session.caretOffset)
            // 끝에서 끝 너머를 물으면 AppKit이 죽는다.
            if forward ? at < text.length : at > 0 {
                var end = text.nextWord(from: at, forward: forward)
                // `12.5`처럼 두 번 눌러 하나로 골라지는 것의 가운데에는 서지 않는다.
                if end > 0, end < text.length {
                    let word = text.doubleClick(at: end)
                    if word.location < end { end = forward ? NSMaxRange(word) : word.location }
                }
                session.move(toOffset: end, extending: extending)
                // 채우지 않은 누름틀의 안내문 속에는 서지 않는다. 안내문은 글자 하나로 지나간다.
                if session.caretOffset == at { session.move(step, extending: extending); break }
                let passed = (text.string as NSString).substring(with: NSRange(location: min(at, end), length: abs(end - at)))
                if passed.unicodeScalars.contains(where: { CharacterSet.alphanumerics.contains($0) || $0 == "\u{FFFC}" }) { break }
                if session.caretOffset != at { continue }
            }
            let place = session.place
            session.move(step, extending: extending)
            if session.place == place, session.caretOffset == at { break }
        }
        refresh()
    }

    /// 고른 글이나 칸이나 개체가 있는가. 그러면 어느 지우기 글쇠든 그것만 지운다. 개체를 고른 채 줄이나 낱말로 넓히면 개체는 남고 옆의 글이 지워진다.
    private var hasPicked: Bool { session.hasSelection || session.context?.isObjectPicked == true }

    /// 고른 글상자나 칸 하나에서 Return을 누르면 그 안의 글의 끝으로 들어간다. 그런 것이 아니면 거짓이다.
    private func enterPicked() -> Bool {
        guard let context = session.context, isEditable else { return false }
        let inside: String? = switch context.selected.kind {
        case .object: context.object.flatMap { own in own.kind == "text_box" ? session.paragraphs(from: "\(own.object)/p1", limit: 200).last { $0.at.hasPrefix("\(own.object)/p") && !$0.at.dropFirst(own.object.count + 1).contains("/") }?.at : nil }
        // 처음과 끝의 문단이 한 칸 안이면 고른 칸은 하나다. 합친 칸은 범위로는 여럿이어도 하나다.
        case .cells: session.place.flatMap { $0.from.split(separator: "/").dropLast() == $0.to.split(separator: "/").dropLast() ? $0.to : nil }
        case .caret, .text: nil
        }
        guard let inside else { return false }
        isExtending = false
        do { try session.select(from: inside, to: inside) } catch { return false }
        session.move(toOffset: session.paragraphText.utf16.count, extending: false)
        refresh()
        return true
    }

    func deleteWord(forward: Bool) {
        let isPicked = hasPicked
        if !isPicked { moveWord(forward: forward, extending: true) }
        perform { try deletePassed(forward: forward, isPicked) }
    }

    /// 고른 것이 있으면 그것을, 없으면 `extend`가 고르는 데까지 지운다. 이미 끝이라 고를 것이 없으면 다음 줄을 잇는다.
    private func deleteForward(to extend: () -> Void) {
        let isPicked = hasPicked
        if !isPicked { extend() }
        perform { try deletePassed(forward: true, isPicked) }
    }

    /// 사람이 고른 것이면 모두 지우고, 글쇠가 커서를 옮기며 고른 것이면 그 사이에 달린 떠 있는 개체는 남긴다.
    private func deletePassed(forward: Bool, _ isPicked: Bool) throws { if isPicked || !session.hasSelection { try session.delete(forward: forward, at: now) } else { try session.deletePassed() } }

    /// 커서부터 줄의 끝까지, `whole`이면 줄의 처음부터 지운다.
    func deleteLine(whole: Bool) {
        // 고른 글의 ⌃Y는 한글처럼 그 줄을 지운다. 개체와 칸은 줄이 아니라 고른 것이다.
        if let kind = session.context?.selected.kind, kind == .object || kind == .cells { return perform { try session.delete(forward: true, at: now) } }
        // 뒤에서 앞으로 골랐으면 커서가 앞에 있어, 고른 글을 두고 그 뒤만 지우게 된다.
        if !whole, session.hasSelection, let place = session.place { try? session.select(from: place.from, to: place.to) }
        let isPicked = !whole && session.hasSelection
        if whole { session.move(.lineStart, extending: false) }
        session.move(.lineEnd, extending: true)
        guard session.paragraphSelection.length > 0 else { return refresh() }
        perform { try deletePassed(forward: true, isPicked) }
    }

    /// 한 화면만큼 커서와 화면을 함께 옮긴다.
    private func movePage(_ way: CGFloat, extending: Bool = false) {
        let step = max(40, visibleRect.height - 60) * way
        if cells.isOn { return turnPage(way, extending: extending || isExtending) }
        let caret = viewRect(session.caret)
        let target = pagePoint(CGPoint(x: caret.midX, y: min(max(caret.midY + step, 0), bounds.maxY - 1)))
        session.move(toPage: target.page, point: target.point, extending: extending || isExtending)
        scroll(CGPoint(x: visibleRect.minX, y: min(max(visibleRect.minY + step, 0), max(0, bounds.height - visibleRect.height))))
        refresh()
    }

    /// 넘겨 보기의 Page Up과 Down. 화면을 먼저 옮기고, 커서는 새로 보이는 곳에 둔다. 커서를 먼저 옮기면 그것을 보이려고 다시 굴러, 새 쪽의 앞부분을 건너뛴다.
    private func turnPage(_ way: CGFloat, extending: Bool) {
        let before = (caret: session.caret, shown: visibleRect)
        // 휠이나 막대로 넘겨 커서와 다른 쪽을 보고 있었으면, 보던 쪽에서 센다.
        let row = rows[cells.now]
        let isFollowing = row.contains(before.caret.page) && before.shown.intersects(viewRect(before.caret).insetBy(dx: -1, dy: 0))
        let hasTurned = stepPage(way)
        let now = rows[cells.now]
        // 확대하면 한 짝의 한쪽만 보이기도 한다. 커서가 보이지 않는 쪽으로 가면 이어 친 글이 거기 들어간다.
        func seen(_ page: Int) -> CGRect { pageFrames[page].intersection(visibleRect) }
        let column = min(now.lowerBound + before.caret.page - row.lowerBound, now.upperBound - 1)
        let page = isFollowing && !seen(column).isEmpty ? column : now.max { seen($0).width < seen($1).width } ?? now.lowerBound
        let frame = pageFrames[page]
        let x = isFollowing && page == column ? before.caret.rect.midX : seen(page).isEmpty ? session.pageSize(page).width / 2 : (seen(page).midX - frame.minX) / zoom
        // 보이는 곳 안에서, 쪽의 어디쯤인가
        let top = (max(visibleRect.minY, frame.minY) - frame.minY) / zoom, bottom = (min(visibleRect.maxY, frame.maxY) - frame.minY) / zoom
        let isWhole = frame.height <= visibleRect.height
        var y = isFollowing ? before.caret.rect.midY : (top + bottom) / 2
        if hasTurned { if !isWhole { y = way > 0 ? top + 40 : bottom - 40 } } else if visibleRect.minY != before.shown.minY { y += (visibleRect.minY - before.shown.minY) / zoom } else { y = way > 0 ? bottom : top }
        session.move(toPage: page, point: CGPoint(x: x, y: min(max(y, top), bottom)), extending: extending)
        refresh(scrollToCaret: false)
    }

    // MARK: 클립보드

    @objc func copy(_ sender: Any?) { _ = putOnPasteboard() }

    @objc func cut(_ sender: Any?) {
        guard putOnPasteboard() else { return }
        perform { try session.delete(forward: true, at: now) }
    }

    @objc func delete(_ sender: Any?) { perform { try session.delete(forward: true, at: now) } }

    private func putOnPasteboard() -> Bool {
        finishComposing()
        guard let content = session.clipboard else { return false }
        ClipboardBridge.write(content, to: board)
        return true
    }

    @objc func paste(_ sender: Any?) { paste(.keep) }

    // MARK: 서비스 메뉴. 고른 글을 다른 앱에 주고, 돌려받은 글로 바꾼다.

    public override func validRequestor(forSendType sendType: NSPasteboard.PasteboardType?, returnType: NSPasteboard.PasteboardType?) -> Any? {
        let texts: [NSPasteboard.PasteboardType] = [.string, .html]
        let canSend = sendType.map { texts.contains($0) && session.hasSelection } ?? true
        let canTake = returnType.map { texts.contains($0) && delegate?.pageView(self, allows: "edit.paste") == true } ?? true
        return canSend && canTake && (sendType ?? returnType) != nil ? self : super.validRequestor(forSendType: sendType, returnType: returnType)
    }

    @objc func pasteAsPlainText(_ sender: Any?) { paste(.text) }

    func paste(_ look: ClipboardBridge.Look) {
        pasted = KeptBoard(board)
        pasteAgain(look)
    }

    /// 마지막에 붙인 것을 다른 모양으로 다시 붙인다. 그사이 다른 앱에서 복사했으면 클립보드에는 다른 것이 있다.
    func pasteAgain(_ look: ClipboardBridge.Look) {
        finishComposing()
        guard let pasted, let call = ClipboardBridge.call(pasted, look: look) else { return NSSound.beep() }
        delegate?.pageView(self, run: call)
    }

    public override func selectAll(_ sender: Any?) {
        finishComposing()
        session.selectAll()
        refresh(scrollToCaret: false)
    }
}

/// 서비스는 이 규약의 이름으로만 부른다. 이름이 다르면 메뉴는 켜지는데 아무 일도 하지 않는다.
extension PageView: @preconcurrency NSServicesMenuRequestor {
    public func writeSelection(to board: NSPasteboard, types: [NSPasteboard.PasteboardType]) -> Bool {
        finishComposing()
        guard let content = session.clipboard else { return false }
        ClipboardBridge.write(content, to: board)
        return true
    }

    public func readSelection(from board: NSPasteboard) -> Bool {
        guard let call = ClipboardBridge.call(KeptBoard(board), look: .match) else { return false }
        delegate?.pageView(self, run: call)
        return true
    }
}
