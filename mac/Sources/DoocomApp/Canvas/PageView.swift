import AppKit
import DesignSystem
import DoocomKit

@MainActor
protocol PageViewDelegate: AnyObject {
    /// 커서나 선택이 바뀌었다. `contentChanged`면 문서의 내용도 바뀌었을 수 있다.
    func pageViewDidChange(contentChanged: Bool)
    /// 엔진이 입력을 받지 않았다. `reason`은 사용자에게 보여 줄 문장이다.
    func pageView(_ view: PageView, refused reason: String)
    /// 단축키면 처리하고 참을 준다. 거짓이면 입력기에 넘긴다.
    func pageView(_ view: PageView, handles event: NSEvent) -> Bool
    func pageView(_ view: PageView, run call: EngineCall)
    func pageView(_ view: PageView, menuFor event: NSEvent) -> NSMenu?
    func pageViewDidScrollOrZoom()
    /// ⌘을 누른 채 누른 곳에 링크가 있으면 열고 참을 준다.
    func pageView(_ view: PageView, opensLinkOnPage page: Int, at point: CGPoint) -> Bool
    /// 지금 쓸 수 있는 명령인가
    func pageView(_ view: PageView, allows command: CommandID) -> Bool
}

/// 쪽들을 세로로 늘어놓고 그린다. 글자 입력은 `PageView+Input.swift`, 손잡이는 `PageView+Handles.swift`, 접근성은 `PageView+Accessibility.swift`에 있다.
@MainActor
public final class PageView: NSView {
    let session: EngineSession
    weak var delegate: PageViewDelegate?

    /// 쪽 사이와 바깥의 여백(포인트, 확대해도 같다)
    static let gap: CGFloat = 24
    private static let zoomRange: ClosedRange<CGFloat> = 0.25...5

    private(set) var zoom: CGFloat = 1.25
    /// 쪽마다의 자리. 화면이 바뀔 때마다 다시 만든다.
    private(set) var pageFrames: [CGRect] = []
    private let insertionPoint = NSTextInsertionIndicator()
    /// F3 뒤로는 커서를 옮기는 만큼 고른다. Esc나 글자를 치면 끝난다.
    var isExtending = false
    let handles = CanvasHandles()
    /// 끌기 시작한 칸
    private var cellAnchor: (table: String, row: Int, column: Int)?
    /// 두 번이나 세 번 누른 채 끌고 있으면, 누른 횟수와 처음 고른 낱말이나 문단
    private var dragUnit: (clicks: Int, from: String, to: String)?
    let spelling = SpellingMarks()
    /// 복사하고 붙이는 곳. 시험은 사용자의 클립보드 대신 다른 것을 준다.
    var board: ClipboardBoard = NSPasteboard.general
    /// 배포용 문서면 거짓이다. 여는 순간 정해지고 바뀌지 않는다.
    lazy var isEditable = session.state?.editable ?? true
    /// 화면을 읽어 주는 기능이 묻는 동안만 쓰는 문서 전체의 글
    var spokenText: SpokenText?

    public init(session: EngineSession) {
        self.session = session
        super.init(frame: .zero)
        insertionPoint.color = Palette.accent
        addSubview(insertionPoint)
        autoresizingMask = [.width]
        layoutPages()
        updateInsertionPoint()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    public override var isFlipped: Bool { true }
    public override var acceptsFirstResponder: Bool { true }

    // MARK: 바뀐 것을 화면에

    /// 엔진의 상태가 바뀐 뒤에 부른다.
    func refresh(scrollToCaret: Bool = true, contentChanged: Bool = false) {
        if contentChanged {
            layoutPages()
            handles.forget()
            spelling.forget()
            spokenText = nil
        }
        updateInsertionPoint()
        // 보이지 않는 쪽까지 다시 그리게 하면 긴 문서에서 느려진다. 스크롤해 들어올 쪽은 AppKit이 미리 그려 두었을 수 있어 내용이 바뀌면 모두 버린다.
        if contentChanged { needsDisplay = true } else { setNeedsDisplay(visibleRect) }
        inputContext?.invalidateCharacterCoordinates()
        if scrollToCaret { scrollToVisible(viewRect(session.caret).insetBy(dx: -8, dy: -40)) }
        NSAccessibility.post(element: self, notification: contentChanged ? .valueChanged : .selectedTextChanged)
        delegate?.pageViewDidChange(contentChanged: contentChanged)
    }

    func layoutPages() {
        let sizes = (0..<session.pageCount).map { session.pageSize($0) }
        let visibleWidth = enclosingScrollView?.contentSize.width ?? 0
        let widest = (sizes.map(\.width).max() ?? 0) * zoom + Self.gap * 2
        let width = max(widest, visibleWidth)
        var top = Self.gap
        pageFrames = sizes.map { size in
            let scaled = CGSize(width: size.width * zoom, height: size.height * zoom)
            defer { top += scaled.height + Self.gap }
            return CGRect(origin: CGPoint(x: ((width - scaled.width) / 2).rounded(), y: top), size: scaled)
        }
        let size = NSSize(width: width, height: max(top, enclosingScrollView?.contentSize.height ?? 0))
        if frame.size != size { super.setFrameSize(size) }
    }

    /// 스크롤 화면의 너비가 바뀌면 쪽을 다시 가운데에 놓는다.
    public override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        layoutPages()
        updateInsertionPoint()
        delegate?.pageViewDidScrollOrZoom()
    }

    private func updateInsertionPoint() {
        insertionPoint.frame = viewRect(session.caret).insetBy(dx: -1, dy: 0)
        let focused = window?.firstResponder === self && window?.isKeyWindow == true
        insertionPoint.displayMode = focused && !session.hasSelection && handles.selected == nil ? .automatic : .hidden
    }

    /// 쪽 위의 네모가 이 화면의 어디인가
    func viewRect(_ place: PagePlace) -> CGRect {
        guard pageFrames.indices.contains(place.page) else { return .zero }
        let page = pageFrames[place.page].origin
        let r = place.rect
        return CGRect(x: page.x + r.minX * zoom, y: page.y + r.minY * zoom, width: r.width * zoom, height: r.height * zoom)
    }

    /// 화면의 점에서 가장 가까운 쪽과 그 쪽 위의 점
    func pagePoint(_ point: CGPoint) -> (page: Int, point: CGPoint) {
        let page = pageFrames.lastIndex { $0.minY - Self.gap / 2 <= point.y } ?? 0
        let origin = pageFrames.indices.contains(page) ? pageFrames[page].origin : .zero
        return (page, CGPoint(x: (point.x - origin.x) / zoom, y: (point.y - origin.y) / zoom))
    }

    /// 화면에 보이는 쪽들
    var visiblePages: [Int] { pageFrames.indices.filter { pageFrames[$0].intersects(visibleRect) } }

    // MARK: 그리기

    public override func draw(_ dirtyRect: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        for (index, frame) in pageFrames.enumerated() where frame.insetBy(dx: -12, dy: -12).intersects(dirtyRect) {
            context.saveGState()
            context.setShadow(offset: CGSize(width: 0, height: -1), blur: 6, color: NSColor.black.withAlphaComponent(0.22).cgColor)
            // 종이는 어두운 화면에서도 희다. 인쇄될 모습이기 때문이다.
            context.setFillColor(.white)
            context.fill(frame)
            context.restoreGState()

            context.saveGState()
            context.clip(to: frame)
            context.saveGState()
            context.translateBy(x: frame.minX, y: frame.minY)
            context.scaleBy(x: zoom, y: zoom)
            session.draw(page: index, in: context)
            context.restoreGState()
            // 바탕색이 있는 칸과 그림에서도 보이게 내용 위에 곱한다. 글자는 검은 채로 남는다. 종이가 늘 희므로 선택 색도 화면의 밝기를 따르지 않는다.
            context.setBlendMode(.multiply)
            Self.selectionColor(isActive: window?.firstResponder === self).setFill()
            // 줄과 거기 놓인 글상자처럼 겹치는 네모가 두 번 칠해지지 않게 한 번에 채운다.
            context.addRects(session.selectionAreas(on: index).map(viewRect))
            context.fillPath()
            context.restoreGState()

            context.setFillColor(NSColor.black.cgColor)
            for area in session.composingAreas(on: index) {
                let r = viewRect(area)
                context.fill(CGRect(x: r.minX, y: r.maxY, width: r.width, height: 1.5))
            }
        }
        spelling.draw(in: self, dirtyRect)
        handles.draw(in: self)
    }

    private static func selectionColor(isActive: Bool) -> NSColor {
        isActive ? NSColor(srgbRed: 0.70, green: 0.83, blue: 1, alpha: 1) : NSColor(white: 0.86, alpha: 1)
    }

    // MARK: 초점

    public override func becomeFirstResponder() -> Bool {
        // 이 순간에는 창의 firstResponder가 아직 바뀌지 않았다.
        DispatchQueue.main.async { [weak self] in self?.focusChanged() }
        return true
    }

    public override func resignFirstResponder() -> Bool {
        finishComposing()
        DispatchQueue.main.async { [weak self] in self?.focusChanged() }
        return true
    }

    public override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        let center = NotificationCenter.default
        center.removeObserver(self)
        guard let window else { return }
        center.addObserver(self, selector: #selector(focusChanged), name: NSWindow.didBecomeKeyNotification, object: window)
        center.addObserver(self, selector: #selector(focusLost), name: NSWindow.didResignKeyNotification, object: window)
        if let clip = enclosingScrollView?.contentView {
            clip.postsBoundsChangedNotifications = true
            center.addObserver(self, selector: #selector(scrolled), name: NSView.boundsDidChangeNotification, object: clip)
        }
    }

    @objc private func focusChanged() {
        updateInsertionPoint()
        setNeedsDisplay(visibleRect)
    }

    @objc private func focusLost() {
        finishComposing()
        focusChanged()
    }

    @objc private func scrolled() { delegate?.pageViewDidScrollOrZoom() }

    // MARK: 마우스

    public override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        finishComposing()
        isExtending = false
        let point = convert(event.locationInWindow, from: nil)
        let target = pagePoint(point)
        if event.modifierFlags.contains(.command), delegate?.pageView(self, opensLinkOnPage: target.page, at: target.point) == true { return }
        if handles.begin(at: point, in: self) { return }
        if session.selectObject(onPage: target.page, at: target.point) {
            refresh(scrollToCaret: false)
            // 고른 채로 바로 끌면 옮긴다.
            handles.selected = session.context?.object?.object
            _ = handles.begin(at: point, in: self)
            return
        }
        session.move(toPage: target.page, point: target.point, extending: event.modifierFlags.contains(.shift))
        // 두 번 누르면 낱말을, 세 번 누르면 문단을 고른다.
        cellAnchor = cell(at: target.page, target.point)
        selectUnit(event.clickCount, at: target.point)
        dragUnit = event.clickCount < 2 ? nil : session.place.map { (event.clickCount, $0.from, $0.to) }
        refresh(scrollToCaret: false)
    }

    private func selectUnit(_ clicks: Int, at point: CGPoint) { if clicks == 2 { selectWord(at: point) } else if clicks > 2 { selectParagraph() } }

    public override func mouseDragged(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        if handles.isDragging { return handles.drag(to: point, isProportional: !event.modifierFlags.contains(.shift), in: self) }
        let target = pagePoint(point)
        if !dragCells(to: target.page, target.point), !dragUnits(to: target.page, target.point) { session.move(toPage: target.page, point: target.point, extending: true) }
        let isScrolling = autoscroll(with: event)
        refresh(scrollToCaret: false)
        // 화면 밖에서 손을 멈추면 사건이 오지 않는다. 놓거나 더 넘길 것이 없을 때까지 스스로 잇는다.
        stopHolding()
        if isScrolling { perform(#selector(mouseDragged(with:)), with: event, afterDelay: 0.05, inModes: [.common]) }
    }

    private func stopHolding() { NSObject.cancelPreviousPerformRequests(withTarget: self) }

    public override func mouseUp(with event: NSEvent) {
        stopHolding()
        let (still, isDraggingObject) = (handles.isStill, handles.isDragging)
        // 표의 경계는 커서가 어디 있든 끌 수 있다. 명령이 끝나고 커서를 보이러 가면 끌던 표가 사라진다.
        let shown = visibleRect.origin
        defer { if isDraggingObject { scroll(shown) } }
        do { if let call = try handles.end(in: self) { delegate?.pageView(self, run: call) } } catch { delegate?.pageView(self, refused: error.localizedDescription) }
        if still { enterTextBox(at: convert(event.locationInWindow, from: nil)) }
    }

    /// 이미 고른 글상자의 안쪽을 끌지 않고 누르기만 했으면 그 글을 고치려는 것이다. 테두리를 누르면 고른 채로 둔다.
    private func enterTextBox(at point: CGPoint) {
        let target = pagePoint(point)
        guard let picked = session.context, picked.isObjectPicked, picked.object?.kind == "text_box", !session.selectObject(onPage: target.page, at: target.point) else { return }
        session.move(toPage: target.page, point: target.point, extending: false)
        refresh(scrollToCaret: false)
    }

    public override func mouseMoved(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        guard pageFrames.contains(where: { $0.contains(point) }) else { return NSCursor.arrow.set() }
        (handles.cursor(at: point, in: self) ?? .iBeam).set()
    }

    public override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .cursorUpdate, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    public override func cursorUpdate(with event: NSEvent) { mouseMoved(with: event) }

    // MARK: 칸 끌어 고르기

    /// 쪽 위의 점이 든 칸. 줄과 칸의 번호는 이 쪽에 보이는 경계선에서 센다.
    private func cell(at page: Int, _ point: CGPoint, of table: String? = nil) -> (table: String, row: Int, column: Int)? {
        let tables = handles.geometry(page, self).tables
        // 표 안의 표가 뒤에 온다.
        guard let own = tables.last(where: { table == nil ? $0.contains(point) : $0.table == table }) else { return nil }
        func line(_ borders: [PageGeometry.Border], _ at: CGFloat) -> Int { (borders.dropLast().last { $0.at <= at } ?? borders.first).map { $0.number + 1 } ?? 1 }
        return (own.table, line(own.rows, point.y), line(own.columns, point.x))
    }

    /// 누른 칸을 벗어나 끌면 그 사이의 칸들을 고른다. 같은 칸 안이면 거짓이고 글을 고른다.
    private func dragCells(to page: Int, _ point: CGPoint) -> Bool {
        guard let from = cellAnchor, let to = cell(at: page, point, of: from.table) else { return false }
        guard (from.row, from.column) != (to.row, to.column) || session.context?.selected.kind == .cells else { return false }
        let span = CellSpan(rows: min(from.row, to.row)...max(from.row, to.row), columns: min(from.column, to.column)...max(from.column, to.column))
        return (try? session.selectCells(span.text, of: from.table)) != nil
    }

    /// 두 번이나 세 번 누른 채 끄는 동안 처음 고른 것과 지금 자리의 낱말이나 문단을 함께 고른다. 그냥 끄는 중이면 거짓이다.
    private func dragUnits(to page: Int, _ point: CGPoint) -> Bool {
        guard let first = dragUnit else { return false }
        session.move(toPage: page, point: point, extending: false)
        selectUnit(first.clicks, at: point)
        guard let now = session.place else { return true }
        // 어느 쪽이 앞인지는 엔진이 안다. 고른 것의 두 끝은 늘 문서의 차례로 온다.
        try? session.select(from: first.from, to: now.from)
        let isBackward = session.place?.from != first.from
        try? session.select(from: isBackward ? first.to : first.from, to: isBackward ? now.from : now.to)
        return true
    }

    /// 커서 뒤의 글자가 든 낱말을 고른다. `point`를 주면 그 점이 놓인 글자다. 커서는 글자 사이에 서므로 글자의 오른쪽을 눌렀으면 커서 앞의 글자다.
    func selectWord(at point: CGPoint? = nil) {
        let text = NSAttributedString(string: session.paragraphWords)
        guard text.length > 0 else { return }
        let caret = session.caretOffset
        let isBefore = point.map { $0.x < session.caret.rect.minX } ?? false
        // 한 글자를 골라 보면 보이지 않는 표시를 건너뛴 글자의 자리를 안다.
        session.move(isBefore || caret >= text.length ? .left : .right, extending: true)
        let letter = session.paragraphSelection
        session.move(toOffset: caret, extending: false)
        guard letter.length > 0 else { return }
        session.selectInParagraph(text.doubleClick(at: caret == letter.location ? NSMaxRange(letter) - 1 : letter.location))
    }

    func selectParagraph() { session.selectInParagraph(NSRange(location: 0, length: session.paragraphText.utf16.count)) }

    /// 고르지 않은 곳을 오른쪽 단추로 누르면 거기로 커서를 먼저 옮긴다. 메뉴의 기능은 눌린 곳에서 일어나야 한다.
    public override func menu(for event: NSEvent) -> NSMenu? {
        window?.makeFirstResponder(self)
        finishComposing()
        let point = convert(event.locationInWindow, from: nil)
        let target = pagePoint(point)
        if session.selectObject(onPage: target.page, at: target.point) { refresh(scrollToCaret: false) } else if !session.selectionAreas(on: target.page).contains(where: { viewRect($0).contains(point) }) {
            session.move(toPage: target.page, point: target.point, extending: false)
            refresh(scrollToCaret: false)
        }
        return delegate?.pageView(self, menuFor: event)
    }

    // MARK: 확대

    /// 트랙패드에서 두 손가락을 벌린다. 손가락 아래의 글이 제자리에 있어야 한다.
    public override func magnify(with event: NSEvent) { setZoom(zoom * (1 + event.magnification), around: convert(event.locationInWindow, from: nil)) }

    /// 두 손가락으로 두 번 두드리면 폭 맞춤과 실제 크기를 오간다.
    public override func smartMagnify(with event: NSEvent) {
        let fit = fittingZoom(wholePage: false)
        setZoom(abs(zoom - fit) < 0.01 ? 1 : fit, around: convert(event.locationInWindow, from: nil))
    }

    /// `anchor`에 있던 글이 화면의 같은 자리에 남게 확대한다. 없으면 커서가 보이면 커서, 아니면 화면 가운데다.
    func setZoom(_ value: CGFloat, around anchor: CGPoint? = nil) {
        let value = min(max(value, Self.zoomRange.lowerBound), Self.zoomRange.upperBound)
        guard value != zoom else { return }
        let caret = viewRect(session.caret)
        let anchor = anchor ?? (visibleRect.intersects(caret.insetBy(dx: -1, dy: 0)) ? CGPoint(x: visibleRect.midX, y: caret.midY) : CGPoint(x: visibleRect.midX, y: visibleRect.midY))
        let (page, point) = pagePoint(anchor)
        let offset = CGPoint(x: anchor.x - visibleRect.minX, y: anchor.y - visibleRect.minY)
        zoom = value
        layoutPages()
        let now = viewRect(PagePlace(page: page, rect: CGRect(origin: point, size: .zero))).origin
        scroll(CGPoint(x: max(0, now.x - offset.x), y: max(0, now.y - offset.y)))
        updateInsertionPoint()
        needsDisplay = true
        delegate?.pageViewDidScrollOrZoom()
    }

    func fittingZoom(wholePage: Bool) -> CGFloat {
        let size = session.pageSize(session.caret.page)
        guard let room = enclosingScrollView?.contentSize, size.width > 0, size.height > 0 else { return zoom }
        let width = (room.width - Self.gap * 2) / size.width
        return wholePage ? min(width, (room.height - Self.gap * 2) / size.height) : width
    }

    func zoomStep(_ way: CGFloat) { setZoom(way > 0 ? zoom * 1.25 : zoom / 1.25) }

    // MARK: 메뉴가 부르는 것

    @objc func undo(_ sender: Any?) {
        inputContext?.discardMarkedText()
        session.undo()
        refresh(contentChanged: true)
    }

    @objc func redo(_ sender: Any?) {
        inputContext?.discardMarkedText()
        session.redo()
        refresh(contentChanged: true)
    }
}

extension PageView: NSMenuItemValidation {
    public func validateMenuItem(_ menuItem: NSMenuItem) -> Bool {
        guard let command = menuItem.representedObject as? MenuCommand else { return true }
        return delegate?.pageView(self, allows: command.id) ?? true
    }
}
