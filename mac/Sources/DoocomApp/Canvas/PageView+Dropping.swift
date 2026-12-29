import AppKit
import DoocomKit
import UniformTypeIdentifiers

/// 끌어다 놓은 한글 문서를 연다. 본문, 창의 다른 곳, 첫 화면이 함께 쓴다.
@MainActor
enum DocumentDrop {
    /// 끌어온 것이 모두 한글 문서면 그 파일들. 다른 것이 섞여 있으면 받지 않는다.
    static func files(_ board: ClipboardBoard) -> [URL] {
        let own = board.files
        return own.allSatisfy { DocumentController.fileExtensions.contains($0.pathExtension.lowercased()) } ? own : []
    }

    /// 시험은 문서를 열지 않고 이것을 바꾼다.
    static var open: (URL) -> Void = { url in
        NSDocumentController.shared.openDocument(withContentsOf: url, display: true) { _, _, error in if let error { NSApp.presentError(error) } }
    }

    /// 놓은 쪽(Finder)이 끝나기를 기다리지 않게 다음 차례에 연다. 암호를 묻는 창이 뜰 수 있다.
    static func take(_ files: [URL]) -> Bool {
        guard !files.isEmpty else { return false }
        RunLoop.main.perform(inModes: [.common]) { MainActor.assumeIsolated { files.forEach(open) } }
        return true
    }
}

/// 글과 그림을 끌어다 놓기. 놓은 것은 붙이기와 같은 길로 들어가고, 이 본문에서 끌어온 글은 옮겨진다.
extension PageView {
    static let droppable: [NSPasteboard.PasteboardType] = [.fileURL, ClipboardBridge.native, .html, .string, .png, .tiff]

    /// 고른 글을 누른 것인가. 거기서 끌면 글이 따라오고, 끌지 않고 놓으면 커서가 거기에 선다.
    func isOnSelectedText(_ target: (page: Int, point: CGPoint), _ event: NSEvent) -> Bool {
        guard event.clickCount == 1, event.modifierFlags.isDisjoint(with: [.shift, .command, .control]), session.context?.selected.kind == .text else { return false }
        return session.selectionAreas(on: target.page).contains { $0.rect.contains(target.point) }
    }

    /// 고른 글을 끌기 시작한다. 복사할 수 없는 문서면 끌리지 않는다.
    func dragText(with event: NSEvent, from start: CGPoint) {
        guard let content = session.clipboard, let place = session.place else { return }
        let item = NSPasteboardItem()
        for (text, type) in [(content.native, ClipboardBridge.native), (content.html, .html), (content.text, .string)] { item.setString(text, forType: type) }
        let own = NSDraggingItem(pasteboardWriter: item)
        let (image, frame) = Self.picture(of: content.text, at: start)
        own.setDraggingFrame(frame, contents: image)
        draggedText = (place.from, place.to)
        beginDraggingSession(with: [own], event: event, source: self)
    }

    /// 고른 그림을 창 밖으로 끌고 나가면 파일이 되어 따라온다. 창 안에서는 개체를 옮기는 끌기 그대로다.
    func dragPicture(with event: NSEvent) -> Bool {
        // 아래로 굴리려고 가장자리를 조금 벗어난 것은 아직 본문 안의 일이다.
        guard let window, let picked = handles.body, !NSRect(origin: .zero, size: window.frame.size).insetBy(dx: -24, dy: -24).contains(event.locationInWindow) else { return false }
        guard let album = delegate?.pageView(self, picturesIn: picked.object), !album.pictures.isEmpty else { return false }
        _ = cancelDrag()
        let failed: @MainActor @Sendable (String) -> Void = { [weak self] reason in self.map { $0.delegate?.pageView($0, refused: reason) } }
        let shown = viewRect(PagePlace(page: picked.page, rect: picked.rect)).intersection(visibleRect)
        let point = convert(event.locationInWindow, from: nil)
        let items = PicturePromise.providers(album, failed: failed).enumerated().map { index, provider in
            let own = NSDraggingItem(pasteboardWriter: provider)
            let (image, size) = Self.picture(of: shown, in: self)
            own.setDraggingFrame(CGRect(x: point.x - size.width / 2 + CGFloat(index) * 6, y: point.y - size.height / 2 + CGFloat(index) * 6, width: size.width, height: size.height), contents: image)
            return own
        }
        Self.begin(self, items, event)
        return true
    }

    /// 시험은 시스템의 끌기를 시작하지 않고 이것을 바꾼다.
    static var begin: (PageView, [NSDraggingItem], NSEvent) -> Void = { $0.beginDraggingSession(with: $1, event: $2, source: $0) }

    /// 화면에 보이는 그 자리를 작게 줄인 것
    private static func picture(of area: CGRect, in view: PageView) -> (NSImage?, CGSize) {
        guard area.width >= 1, area.height >= 1, let map = view.bitmapImageRepForCachingDisplay(in: area) else { return (nil, CGSize(width: 64, height: 64)) }
        view.cacheDisplay(in: area, to: map)
        let scale = min(1, 128 / max(area.width, area.height))
        let size = CGSize(width: max(8, area.width * scale), height: max(8, area.height * scale))
        let image = NSImage(size: size)
        image.addRepresentation(map)
        return (image, size)
    }

    /// 손끝에 따라다니는 글의 앞부분
    private static func picture(of text: String, at point: CGPoint) -> (NSImage, CGRect) {
        let line = text.split(whereSeparator: \.isNewline).first.map(String.init) ?? text
        let shown = NSAttributedString(string: line.count > 24 ? line.prefix(24) + "…" : line, attributes: [.font: NSFont.systemFont(ofSize: 13), .foregroundColor: NSColor.black, .backgroundColor: NSColor.white.withAlphaComponent(0.85)])
        let size = shown.size()
        let image = NSImage(size: size, flipped: false) { shown.draw(in: $0); return true }
        return (image, CGRect(x: point.x + 6, y: point.y + 6, width: size.width, height: size.height))
    }

    // MARK: 받기

    public override func draggingEntered(_ sender: any NSDraggingInfo) -> NSDragOperation { draggingUpdated(sender) }

    public override func draggingUpdated(_ sender: any NSDraggingInfo) -> NSDragOperation {
        let point = convert(sender.draggingLocation, from: nil)
        let own = operation(sender)
        dropPlace = own.isEmpty || own == .generic ? nil : gap(at: point)
        // 보이지 않는 곳에도 놓을 수 있게 가장자리에서 굴러간다.
        let (edge, step): (CGFloat, CGFloat) = (28, 14)
        let room = visibleRect
        if cells.isOn {
            let range = cells.range(height: room.height)
            let way = point.y < room.minY + edge ? -1 : point.y > room.maxY - edge ? 1 : 0
            if way != 0, let range, case let y = min(max(room.minY + step * CGFloat(way), range.lowerBound), range.upperBound), abs(y - room.minY) > 0.5 { scroll(CGPoint(x: room.minX, y: y)) } else { _ = holdsEdge(way) }
            return own == .generic ? .copy : own
        }
        if point.y < room.minY + edge, room.minY > 0 { scroll(CGPoint(x: room.minX, y: max(0, room.minY - step))) }
        if point.y > room.maxY - edge, room.maxY < bounds.height { scroll(CGPoint(x: room.minX, y: min(bounds.height - room.height, room.minY + step))) }
        return own == .generic ? .copy : own
    }

    public override func draggingExited(_ sender: (any NSDraggingInfo)?) { dropPlace = nil; leavesEdge() }
    public override func draggingEnded(_ sender: any NSDraggingInfo) { dropPlace = nil; leavesEdge() }

    /// 글이 놓일 자리
    private func gap(at point: CGPoint) -> TextGap? {
        let target = pagePoint(point)
        return session.gap(onPage: target.page, at: target.point)
    }

    /// 받을 만한 것인가. 끄는 동안 거듭 불리므로 내용은 읽지 않고 갈래와 확장자만 본다. 사진 하나를 읽어 바꾸는 데 0.4초가 든다. 그림이 아닌 파일은 이름만 글로 붙게 되므로 받지 않는다.
    static func looksDroppable(_ board: NSPasteboard) -> Bool {
        let files = board.files
        if !files.isEmpty { return files.allSatisfy { UTType(filenameExtension: $0.pathExtension)?.conforms(to: .image) == true } }
        return board.availableType(from: droppable.filter { $0 != .fileURL }) != nil
    }

    /// 놓으면 할 일. 문서를 여는 것은 `generic`이다. 받을 수 없으면 비어 있다.
    private func operation(_ sender: any NSDraggingInfo) -> NSDragOperation {
        let board = sender.draggingPasteboard
        if !DocumentDrop.files(board).isEmpty { return .generic }
        // 모양 창이 떠 있거나 대화상자가 덮고 있으면 붙일 수 없을 때와 같다. 끄는 동안 거듭 불리므로 소리를 내거나 창을 부르지 않는다.
        guard isEditable, delegate?.pageView(self, allows: "edit.paste") == true, Self.looksDroppable(board) else { return [] }
        guard draggedText != nil, sender.draggingSource as? PageView === self else { return .copy }
        return sender.draggingSourceOperationMask.contains(.move) ? .move : .copy
    }

    public override func performDragOperation(_ sender: any NSDraggingInfo) -> Bool {
        let board = sender.draggingPasteboard
        let own = operation(sender)
        defer { dropPlace = nil }
        if own == .generic { return DocumentDrop.take(DocumentDrop.files(board)) }
        guard !own.isEmpty, let gap = gap(at: convert(sender.draggingLocation, from: nil)) else { return false }
        // 확장자는 그림인데 읽을 수 없는 파일이면 이름만 글로 붙는다.
        if !board.files.isEmpty, ClipboardBridge.read(board, look: .keep)?["image"] == nil {
            delegate?.pageView(self, refused: "그림으로 읽을 수 없는 파일입니다")
            return false
        }
        finishComposing()
        window?.makeFirstResponder(self)
        if own == .move, let draggedText { return move(draggedText, to: gap.at) }
        do { try session.select(from: gap.at, to: gap.at) } catch { return false }
        pasted = KeptBoard(board)
        pasteAgain(.keep)
        return true
    }

    /// 고른 글을 `at`으로 옮긴다. 주소는 모두 옮기기 전의 것이고, 되돌리기 한 번이다. 제자리면 아무것도 하지 않는다.
    private func move(_ text: (from: String, to: String), to at: String) -> Bool {
        guard session.context?.selected.kind == .text, let content = session.clipboard, session.isOutside(at, from: text.from, to: text.to) else { return false }
        delegate?.pageView(self, run: EngineCall([.textDelete, .textPaste]) { _ in
            [(.textDelete, ["from": .string(text.from), "to": .string(text.to), "objects": true]), (.textPaste, ["from": .string(at), "to": .string(at), "native": .string(content.native), "html": .string(content.html), "text": .string(content.text)])]
        }.named("글 옮기기"))
        return true
    }

    /// 놓일 자리를 세로선으로 보인다. 커서는 그대로 둔다.
    func drawDropPlace() {
        guard let dropPlace else { return }
        NSColor.controlAccentColor.setFill()
        viewRect(dropPlace.place).insetBy(dx: -1, dy: 0).fill()
    }
}

extension PageView: NSDraggingSource {
    /// 이 앱 안에서는 옮기고, ⌥를 누르면 복사한다. 다른 앱에는 복사만 한다. 다른 앱에 놓고 원래 글이 사라지면 놀란다.
    public func draggingSession(_ session: NSDraggingSession, sourceOperationMaskFor context: NSDraggingContext) -> NSDragOperation { context == .withinApplication && isEditable ? [.move, .copy] : .copy }
    public func draggingSession(_ session: NSDraggingSession, endedAt screenPoint: NSPoint, operation: NSDragOperation) { draggedText = nil }
}
