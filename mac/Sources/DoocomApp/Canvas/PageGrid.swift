import AppKit
import DesignSystem
import DoocomKit

/// 모든 쪽 보기. 돌려보내기 전에 빈 쪽, 잘린 표, 혼자 남은 제목, 쪽 번호를 한눈에 본다. 고치는 화면이 아니라 쪽을 골라 그리로 간다.
@MainActor
final class PageGrid: NSView {
    /// 쪽 사이의 틈과, 쪽 아래에 번호를 적는 자리
    private static let gap: CGFloat = 24
    private static let caption: CGFloat = 22
    private static let smallest: CGFloat = 0.12
    /// 한 번에 이만큼만 그리고 화면을 돌려준다. 나머지는 빈 종이로 보이다가 채워진다.
    private static let slice: TimeInterval = 0.004

    private weak var source: SidebarSource?
    private let pictures: PagePictures
    private(set) var zoom: CGFloat
    private(set) var selected = 0
    private(set) var frames: [CGRect] = []
    private var columns = 1
    private var numbers: [String?] = []
    /// 잇달아 친 수
    private var typed = ""
    private var elements: [PageElement] = []

    /// 두 번 누르거나 Return으로 고른 쪽으로 간다.
    var onOpen: (Int) -> Void = { _ in }
    var onClose: () -> Void = {}
    var onSelect: () -> Void = {}
    var onZoom: () -> Void = {}
    /// 단축키면 처리하고 참을 준다.
    var onKey: (NSEvent) -> Bool = { _ in false }

    init(source: SidebarSource, pictures: PagePictures, zoom: CGFloat) {
        (self.source, self.pictures, self.zoom) = (source, pictures, zoom)
        super.init(frame: .zero)
        autoresizingMask = [.width]
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override func becomeFirstResponder() -> Bool { needsDisplay = true; return true }
    override func resignFirstResponder() -> Bool { needsDisplay = true; return true }

    private var count: Int { source?.pageCount ?? 0 }
    private var room: CGSize { enclosingScrollView?.contentSize ?? bounds.size }

    // MARK: 자리

    private var widest: CGFloat { (0..<count).compactMap { source?.pageSize($0).width }.max() ?? 0 }

    /// 가장 크게는 두 쪽이 나란하다.
    var zoomRange: ClosedRange<CGFloat> {
        let widest = widest
        guard widest > 0 else { return Self.smallest...1 }
        return Self.smallest...max(Self.smallest, (room.width - Self.gap * 3) / 2 / widest)
    }

    /// 지금 보일 배율. 창이 좁아져 두 쪽이 들어가지 않으면 그동안만 줄인다.
    var shownZoom: CGFloat { min(max(zoom, zoomRange.lowerBound), zoomRange.upperBound) }

    /// 문서가 바뀌었거나 다시 열었다.
    func reload() {
        numbers = source?.printedNumbers ?? []
        elements = []
        selected = min(selected, max(count - 1, 0))
        arrange()
    }

    func arrange() {
        let (zoom, width) = (shownZoom, max(room.width, 1))
        let sizes = (0..<count).map { source?.pageSize($0) ?? .zero }
        let cell = (sizes.map(\.width).max() ?? 0) * zoom
        columns = max(1, Int((width - Self.gap) / (cell + Self.gap)))
        // 한 줄이 다 차지 않는 짧은 문서는 가운데에 모은다.
        let across = min(columns, max(sizes.count, 1))
        let left = (width - CGFloat(across) * (cell + Self.gap) + Self.gap) / 2
        frames = []
        var top = Self.gap
        for row in stride(from: 0, to: sizes.count, by: columns) {
            let own = sizes[row..<min(row + columns, sizes.count)]
            let height = (own.map(\.height).max() ?? 0) * zoom
            for (column, size) in own.enumerated() {
                let scaled = CGSize(width: (size.width * zoom).rounded(), height: (size.height * zoom).rounded())
                // 크기가 다른 쪽은 칸의 가운데에, 번호는 한 줄에 놓이게 아래를 맞춘다.
                let x = left + CGFloat(column) * (cell + Self.gap) + (cell - scaled.width) / 2
                frames.append(CGRect(origin: CGPoint(x: x.rounded(), y: (top + height - scaled.height).rounded()), size: scaled))
            }
            top += height + Self.caption + Self.gap
        }
        let size = CGSize(width: width, height: max(top, room.height))
        if frame.size != size { super.setFrameSize(size) }
        needsDisplay = true
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        arrange()
    }

    /// 쪽과 그 번호를 함께 두른 네모
    private func cell(_ page: Int) -> CGRect {
        let own = frames[page]
        return CGRect(x: own.minX, y: own.minY, width: own.width, height: own.height + Self.caption)
    }

    private func page(at point: CGPoint) -> Int? { frames.indices.first { cell($0).insetBy(dx: -6, dy: -6).contains(point) } }
    private var visible: [Int] { frames.indices.filter { cell($0).intersects(visibleRect) } }

    // MARK: 고르기와 가기

    func select(_ page: Int, reveals: Bool = true) {
        guard count > 0 else { return }
        let page = min(max(page, 0), count - 1)
        let isNew = page != selected
        selected = page
        if reveals, frames.indices.contains(page) { scrollToVisible(cell(page).insetBy(dx: 0, dy: -Self.gap / 2)) }
        needsDisplay = true
        guard isNew else { return }
        onSelect()
        NSAccessibility.post(element: self, notification: .selectedChildrenChanged)
        if window?.firstResponder === self, let own = accessibilitySelectedChildren()?.first { NSAccessibility.post(element: own, notification: .focusedUIElementChanged) }
    }

    /// 고른 쪽을 화면의 가운데에 둔다. 여는 순간에 쓴다.
    func center() {
        guard frames.indices.contains(selected) else { return }
        scroll(CGPoint(x: 0, y: min(max(cell(selected).midY - room.height / 2, 0), max(0, bounds.height - room.height))))
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        guard let page = page(at: convert(event.locationInWindow, from: nil)) else { return }
        select(page, reveals: false)
        if event.clickCount == 2 { onOpen(page) }
    }

    override func keyDown(with event: NSEvent) {
        if onKey(event) { return }
        guard event.modifierFlags.isDisjoint(with: [.command, .control, .option]) else { return super.keyDown(with: event) }
        if let digit = event.characters, digit.count == 1, digit.first?.isASCII == true, digit.first?.isNumber == true { return type(digit) }
        let rows = max(1, Int(room.height / max(1, (frames.first?.height ?? 1) + Self.caption + Self.gap)))
        switch event.keyCode {
        case KeyStroke.escape.code: onClose()
        case 0x24, 0x4C: onOpen(selected)
        case 0x7B: select(selected - 1)
        case 0x7C: select(selected + 1)
        case 0x7E: step(-1)
        case 0x7D: step(1)
        case 0x74: step(-rows)
        case 0x79: step(rows)
        case 0x73: select(0)
        case 0x77: select(count - 1)
        default: return super.keyDown(with: event)
        }
        typed = ""
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool { window?.firstResponder === self && onKey(event) || super.performKeyEquivalent(with: event) }

    /// 같은 열에서 위아래로. 마지막 줄이 짧으면 마지막 쪽까지다.
    private func step(_ rows: Int) {
        let last = (count - 1) / columns
        let row = min(max(selected / columns + rows, 0), last)
        select(min(row * columns + selected % columns, count - 1))
    }

    /// 수를 치면 그 차례의 쪽이다. 찍히는 번호는 새로 시작하면 겹칠 수 있다.
    private func type(_ digit: String) {
        typed += digit
        if let page = Int(typed), page > 0 { select(page - 1) }
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(forgetTyped), object: nil)
        perform(#selector(forgetTyped), with: nil, afterDelay: 1, inModes: [.common])
    }

    @objc private func forgetTyped() { typed = "" }

    // MARK: 크기

    /// 고른 쪽이 화면에서 있던 높이에 남는다. 보이지 않으면 가운데에 둔다.
    func setZoom(_ value: CGFloat) {
        let value = min(max(value, zoomRange.lowerBound), zoomRange.upperBound)
        guard value != zoom, frames.indices.contains(selected) else { return }
        let was = cell(selected)
        let offset = was.intersects(visibleRect) ? was.midY - visibleRect.minY : room.height / 2
        zoom = value
        arrange()
        scroll(CGPoint(x: 0, y: min(max(cell(selected).midY - offset, 0), max(0, bounds.height - room.height))))
        scrollToVisible(cell(selected))
        onZoom()
    }

    func zoomStep(_ way: CGFloat) { setZoom(way > 0 ? shownZoom * 1.25 : shownZoom / 1.25) }
    override func magnify(with event: NSEvent) { setZoom(shownZoom * (1 + event.magnification)) }

    override func scrollWheel(with event: NSEvent) {
        guard event.modifierFlags.contains(.command) else { return super.scrollWheel(with: event) }
        guard event.momentumPhase == [], event.scrollingDeltaY != 0 else { return }
        let by = event.hasPreciseScrollingDeltas ? event.scrollingDeltaY / 200 : event.scrollingDeltaY / 10
        setZoom(shownZoom * exp(min(max(by, -0.25), 0.25)))
    }

    // MARK: 그리기

    private func pixels(_ page: Int) -> Int { Int((frames[page].width * (window?.backingScaleFactor ?? 2)).rounded(.up)) }

    override func draw(_ dirtyRect: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        var isMissing = false
        for page in frames.indices where cell(page).insetBy(dx: -8, dy: -8).intersects(dirtyRect) {
            let rect = frames[page]
            context.saveGState()
            context.setShadow(offset: CGSize(width: 0, height: -1), blur: 4, color: NSColor.black.withAlphaComponent(0.2).cgColor)
            context.setFillColor(.white)
            context.fill(rect)
            context.restoreGState()
            if let image = pictures.drawn(page) { PagePictures.put(image, in: rect, context) }
            if !pictures.isSharp(page, width: pixels(page)) { isMissing = true }
            if page == selected {
                let ring = NSBezierPath(roundedRect: rect.insetBy(dx: -4, dy: -4), xRadius: 4, yRadius: 4)
                ring.lineWidth = 3
                (window?.firstResponder === self && window?.isKeyWindow == true ? Palette.accent : Palette.secondaryText).setStroke()
                ring.stroke()
            }
            let text = caption(page)
            text.draw(at: CGPoint(x: rect.midX - text.size().width / 2, y: rect.maxY + 7))
        }
        if isMissing { schedule() }
    }

    /// 문서에 찍히는 번호. 차례와 다르거나 찍히지 않으면 차례를 옅게 적는다.
    private func caption(_ page: Int) -> NSAttributedString {
        let printed = numbers.indices.contains(page) ? numbers[page] : nil
        let out = NSMutableAttributedString(string: printed ?? "", attributes: [.font: Typeface.digits, .foregroundColor: Palette.text])
        if printed != "\(page + 1)" { out.append(NSAttributedString(string: "\(printed == nil ? "" : " · ")\(page + 1)번째", attributes: [.font: Typeface.digits, .foregroundColor: Palette.secondaryText])) }
        return out
    }

    private func schedule() {
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(drawMore), object: nil)
        perform(#selector(drawMore), with: nil, afterDelay: 0, inModes: [.common])
    }

    /// 보이는 쪽 가운데 아직 그리지 않은 것을 `slice`만큼 그린다.
    @objc private func drawMore() {
        let start = ProcessInfo.processInfo.systemUptime
        pictures.visible = Set(visible)
        for page in visible where !pictures.isSharp(page, width: pixels(page)) {
            // 그리지 못하는 쪽을 다시 그리라고 하면 끝없이 되풀이한다.
            if pictures.make(page, width: pixels(page)) != nil { setNeedsDisplay(frames[page]) }
            if ProcessInfo.processInfo.systemUptime - start > Self.slice { return schedule() }
        }
    }

    /// 보이는 쪽을 모두 그릴 때까지 기다린다.
    func finishDrawing() {
        pictures.visible = Set(visible)
        for page in visible where !pictures.isSharp(page, width: pixels(page)) { pictures.make(page, width: pixels(page)) }
    }

    // MARK: VoiceOver

    override func isAccessibilityElement() -> Bool { true }
    override func accessibilityRole() -> NSAccessibility.Role? { .list }
    override func accessibilityLabel() -> String? { "모든 쪽" }
    override func accessibilityHelp() -> String? { "화살표로 쪽을 옮기고 Return을 누르면 그 쪽으로 갑니다. ⎋를 누르면 본문으로 돌아갑니다" }
    override func accessibilityChildren() -> [Any]? {
        if elements.count != frames.count { elements = frames.indices.map { PageElement(page: $0, in: self) } }
        return elements
    }
    override func accessibilitySelectedChildren() -> [Any]? { (accessibilityChildren() as? [PageElement]).flatMap { $0.indices.contains(selected) ? [$0[selected]] : [] } }

    /// 지금 읽을 쪽인가. 초점은 이 화면에 있고 화살표로 옮기는 것은 쪽이다.
    fileprivate func hasFocus(_ page: Int) -> Bool { page == selected && window?.firstResponder === self }

    /// "7쪽, 23쪽 가운데"와 그 쪽의 첫 줄
    fileprivate func spoken(_ page: Int) -> String {
        let printed = numbers.indices.contains(page) ? numbers[page] : nil
        let number = printed == "\(page + 1)" ? nil : printed.map { "찍히는 번호 \($0)" } ?? "번호 없음"
        return ["\(page + 1)쪽, \(count)쪽 가운데", number, source?.firstLine(ofPage: page)].compactMap { $0 }.joined(separator: ", ")
    }

    fileprivate func place(_ page: Int) -> CGRect { frames.indices.contains(page) ? cell(page) : .zero }
}

/// 화면을 읽어 주는 기능이 보는 쪽 하나. 첫 줄은 물을 때 읽는다.
private final class PageElement: NSAccessibilityElement {
    private let page: Int
    private weak var grid: PageGrid?

    @MainActor
    init(page: Int, in grid: PageGrid) {
        (self.page, self.grid) = (page, grid)
        super.init()
        setAccessibilityParent(grid)
        setAccessibilityRole(.button)
    }

    private func ask<T: Sendable>(_ own: @MainActor (PageGrid) -> T) -> T? {
        let grid = grid
        return MainActor.assumeIsolated { grid.map(own) }
    }

    override func accessibilityLabel() -> String? { ask { [page] in $0.spoken(page) } }
    override func isAccessibilityFocused() -> Bool { ask { [page] in $0.hasFocus(page) } ?? false }
    override func accessibilityFrame() -> NSRect { ask { [page] in NSAccessibility.screenRect(fromView: $0, rect: $0.place(page)) } ?? .zero }
    override func accessibilityPerformPress() -> Bool { ask { [page] in $0.onOpen(page) } != nil }
}
