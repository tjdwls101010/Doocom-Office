import AppKit
import DoocomKit

@MainActor
protocol PageViewDelegate: AnyObject {
    /// 문서, 커서, 선택 가운데 무엇이든 바뀌었다.
    func pageViewDidChange()
    /// 엔진이 입력을 받지 않았다. `reason`은 사용자에게 보여 줄 문장이다.
    func pageView(_ view: PageView, refused reason: String)
}

/// 쪽들을 세로로 늘어놓고 그린다. 글자 입력은 `PageView+Input.swift`에 있다.
@MainActor
public final class PageView: NSView {
    let session: EngineSession
    weak var delegate: PageViewDelegate?

    /// 쪽 사이와 바깥의 여백(포인트, 확대해도 같다)
    private static let gap: CGFloat = 24
    private static let zoomRange: ClosedRange<CGFloat> = 0.25...5

    private(set) var zoom: CGFloat = 1.25
    /// 쪽마다의 자리. 화면이 바뀔 때마다 다시 만든다.
    private(set) var pageFrames: [CGRect] = []
    private let insertionPoint = NSTextInsertionIndicator()

    public init(session: EngineSession) {
        self.session = session
        super.init(frame: .zero)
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
    func refresh(scrollToCaret: Bool = true) {
        layoutPages()
        updateInsertionPoint()
        needsDisplay = true
        inputContext?.invalidateCharacterCoordinates()
        if scrollToCaret { scrollToVisible(viewRect(session.caret).insetBy(dx: -8, dy: -40)) }
        delegate?.pageViewDidChange()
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
    }

    private func updateInsertionPoint() {
        insertionPoint.frame = viewRect(session.caret).insetBy(dx: -1, dy: 0)
        let focused = window?.firstResponder === self && window?.isKeyWindow == true
        insertionPoint.displayMode = focused && session.selectionAreas.isEmpty ? .automatic : .hidden
    }

    /// 쪽 위의 네모가 이 화면의 어디인가
    func viewRect(_ place: PagePlace) -> CGRect {
        guard pageFrames.indices.contains(place.page) else { return .zero }
        let page = pageFrames[place.page].origin
        let r = place.rect
        return CGRect(x: page.x + r.minX * zoom, y: page.y + r.minY * zoom, width: r.width * zoom, height: r.height * zoom)
    }

    /// 화면의 점에서 가장 가까운 쪽과 그 쪽 위의 점
    private func pagePoint(_ point: CGPoint) -> (page: Int, point: CGPoint) {
        let page = pageFrames.lastIndex { $0.minY - Self.gap / 2 <= point.y } ?? 0
        let origin = pageFrames.indices.contains(page) ? pageFrames[page].origin : .zero
        return (page, CGPoint(x: (point.x - origin.x) / zoom, y: (point.y - origin.y) / zoom))
    }

    // MARK: 그리기

    public override func draw(_ dirtyRect: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        let selection = session.selectionAreas
        let composing = session.composingAreas
        for (index, frame) in pageFrames.enumerated() where frame.insetBy(dx: -12, dy: -12).intersects(dirtyRect) {
            context.saveGState()
            context.setShadow(offset: CGSize(width: 0, height: -1), blur: 6, color: NSColor.black.withAlphaComponent(0.22).cgColor)
            // 종이는 어두운 화면에서도 희다. 인쇄될 모습이기 때문이다.
            context.setFillColor(.white)
            context.fill(frame)
            context.restoreGState()

            context.saveGState()
            context.clip(to: frame)
            NSColor.selectedTextBackgroundColor.setFill()
            for area in selection where area.page == index { context.fill(viewRect(area)) }
            context.translateBy(x: frame.minX, y: frame.minY)
            context.scaleBy(x: zoom, y: zoom)
            session.draw(page: index, in: context)
            context.restoreGState()

            context.setFillColor(NSColor.controlAccentColor.cgColor)
            for area in composing where area.page == index {
                let r = viewRect(area)
                context.fill(CGRect(x: r.minX, y: r.maxY, width: r.width, height: 1.5))
            }
        }
    }

    // MARK: 초점

    public override func becomeFirstResponder() -> Bool {
        // 이 순간에는 창의 firstResponder가 아직 바뀌지 않았다.
        DispatchQueue.main.async { [weak self] in self?.updateInsertionPoint() }
        return true
    }

    public override func resignFirstResponder() -> Bool {
        finishComposing()
        DispatchQueue.main.async { [weak self] in self?.updateInsertionPoint() }
        return true
    }

    public override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        let center = NotificationCenter.default
        center.removeObserver(self)
        guard let window else { return }
        center.addObserver(self, selector: #selector(focusChanged), name: NSWindow.didBecomeKeyNotification, object: window)
        center.addObserver(self, selector: #selector(focusLost), name: NSWindow.didResignKeyNotification, object: window)
    }

    @objc private func focusChanged() { updateInsertionPoint() }

    @objc private func focusLost() {
        finishComposing()
        updateInsertionPoint()
    }

    // MARK: 마우스

    public override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        finishComposing()
        let target = pagePoint(convert(event.locationInWindow, from: nil))
        session.move(toPage: target.page, point: target.point, extending: event.modifierFlags.contains(.shift))
        refresh(scrollToCaret: false)
    }

    public override func mouseDragged(with event: NSEvent) {
        let target = pagePoint(convert(event.locationInWindow, from: nil))
        session.move(toPage: target.page, point: target.point, extending: true)
        autoscroll(with: event)
        refresh(scrollToCaret: false)
    }

    public override func resetCursorRects() {
        for frame in pageFrames { addCursorRect(frame, cursor: .iBeam) }
    }

    // MARK: 메뉴

    @objc func undo(_ sender: Any?) {
        inputContext?.discardMarkedText()
        session.undo()
        refresh()
    }

    @objc func redo(_ sender: Any?) {
        inputContext?.discardMarkedText()
        session.redo()
        refresh()
    }

    @objc func zoomIn(_ sender: Any?) { setZoom(zoom * 1.25) }
    @objc func zoomOut(_ sender: Any?) { setZoom(zoom / 1.25) }
    @objc func zoomToActualSize(_ sender: Any?) { setZoom(1) }

    private func setZoom(_ value: CGFloat) {
        zoom = min(max(value, Self.zoomRange.lowerBound), Self.zoomRange.upperBound)
        refresh()
    }
}

extension PageView: NSMenuItemValidation {
    public func validateMenuItem(_ menuItem: NSMenuItem) -> Bool {
        switch menuItem.action {
        case #selector(undo(_:)): session.state?.canUndo ?? false
        case #selector(redo(_:)): session.state?.canRedo ?? false
        default: true
        }
    }
}
