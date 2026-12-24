import AppKit
import DesignSystem
import DoocomKit

/// 가로 눈금자. 여백과 들여쓰기와 탭을 끌어서 바꾼다. 단위는 밀리미터다.
@MainActor
final class RulerView: Surface {
    static let height: CGFloat = 22

    /// 끌 수 있는 것
    enum Handle: Hashable {
        case leftMargin, rightMargin, firstLine, left, right
        case tab(Int)
    }

    /// 손을 놓았을 때 바꿀 것
    enum Change: Equatable {
        case page([String: JSONValue])
        case paragraph([String: JSONValue])
        case tabs([JSONValue])
    }

    private var state = DocumentState()
    /// 지금 쪽의 왼쪽 끝이 놓인 자리와 확대. 본문의 스크롤을 따라간다.
    private var pageLeft: CGFloat = 0
    private var zoom: CGFloat = 1
    private var dragging: (handle: Handle, points: Double)?
    var onChange: (Change) -> Void = { _ in }

    init() {
        super.init(Palette.chrome)
        setAccessibilityElement(true)
        setAccessibilityRole(.ruler)
        setAccessibilityLabel("눈금자")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: Self.height) }

    func update(_ state: DocumentState) {
        guard state.paper != self.state.paper || state.para != self.state.para || state.engineCommands != self.state.engineCommands else { return }
        self.state = state
        needsDisplay = true
    }

    func follow(pageLeft: CGFloat, zoom: CGFloat) {
        guard (pageLeft, zoom) != (self.pageLeft, self.zoom) else { return }
        (self.pageLeft, self.zoom) = (pageLeft, zoom)
        needsDisplay = true
    }

    // MARK: 손잡이의 자리(종이의 왼쪽에서 잰 포인트)

    private func points(_ handle: Handle) -> Double? {
        if let dragging, dragging.handle == handle { return dragging.points }
        guard let paper = state.paper else { return nil }
        let left = state.para?.number("left_pt")
        switch handle {
        case .leftMargin: return paper.left
        case .rightMargin: return paper.width - paper.right
        case .left: return left.map { paper.left + $0 }
        case .firstLine: return left.flatMap { left in state.para?.number("indent_pt").map { paper.left + left + $0 } }
        case .right: return state.para?.number("right_pt").map { paper.width - paper.right - $0 }
        case .tab(let index): return tabs.indices.contains(index) ? paper.left + (left ?? 0) + tabs[index] : nil
        }
    }

    private var tabs: [Double] { state.para?.values["tabs"]?.array?.compactMap { $0["at_pt"]?.number } ?? [] }
    private var handles: [Handle] { [.firstLine, .left, .right] + tabs.indices.map { .tab($0) } + [.leftMargin, .rightMargin] }
    private func x(_ points: Double) -> CGFloat { pageLeft + CGFloat(points) * zoom }

    private func isAllowed(_ handle: Handle) -> Bool {
        switch handle {
        case .leftMargin, .rightMargin: state.engineCommands.contains(.pageSetup)
        case .tab: state.engineCommands.contains(.paraTabs)
        case .firstLine, .left, .right: state.engineCommands.contains(.paraShape)
        }
    }

    /// 들여쓰기 손잡이는 여백의 경계보다 먼저 잡힌다. 첫 줄은 위쪽 반, 나머지 줄은 아래쪽 반이다.
    func handle(at point: CGPoint) -> Handle? {
        handles.first { handle in
            guard let own = points(handle), abs(x(own) - point.x) <= 5, isAllowed(handle) else { return false }
            switch handle {
            case .firstLine: return point.y < bounds.midY
            case .left, .right, .tab: return point.y >= bounds.midY
            case .leftMargin, .rightMargin: return true
            }
        }
    }

    // MARK: 끌기

    override func mouseDown(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        guard let handle = handle(at: point), let own = points(handle) else { return }
        dragging = (handle, own)
    }

    override func mouseDragged(with event: NSEvent) {
        guard let dragging, let paper = state.paper else { return }
        let raw = Double((convert(event.locationInWindow, from: nil).x - pageLeft) / zoom)
        // 1mm씩 붙는다. ⌥를 누르면 자유롭게 움직인다.
        let step = event.modifierFlags.contains(.option) ? 0.1 : 72 / 25.4
        let from = dragging.handle == .leftMargin || dragging.handle == .rightMargin ? 0 : paper.left
        self.dragging?.points = min(max(from + ((raw - from) / step).rounded() * step, 0), paper.width)
        needsDisplay = true
    }

    override func mouseUp(with event: NSEvent) {
        guard let dragging, let paper = state.paper else { return }
        self.dragging = nil
        needsDisplay = true
        guard dragging.points != points(dragging.handle) else { return }
        let left = state.para?.number("left_pt") ?? 0
        let indent = state.para?.number("indent_pt") ?? 0
        let round = { (value: Double) in JSONValue.number((value * 100).rounded() / 100) }
        let millimeters = { (value: Double) in JSONValue.number((value / 72 * 25.4 * 100).rounded() / 100) }
        switch dragging.handle {
        case .leftMargin: onChange(.page(["left_mm": millimeters(dragging.points)]))
        case .rightMargin: onChange(.page(["right_mm": millimeters(paper.width - dragging.points)]))
        case .firstLine: onChange(.paragraph(["indent_pt": round(dragging.points - paper.left - left)]))
        // 나머지 줄만 옮기고 첫 줄은 제자리에 둔다. ⇧를 누르면 함께 옮긴다.
        case .left:
            let moved = dragging.points - paper.left
            onChange(.paragraph(event.modifierFlags.contains(.shift) ? ["left_pt": round(moved)] : ["left_pt": round(moved), "indent_pt": round(indent + left - moved)]))
        case .right: onChange(.paragraph(["right_pt": round(paper.width - paper.right - dragging.points)]))
        case .tab(let index):
            var tabs = state.para?.values["tabs"]?.array ?? []
            guard case .object(var tab)? = tabs.indices.contains(index) ? tabs[index] : nil else { return }
            tab["at_pt"] = round(dragging.points - paper.left - left)
            tabs[index] = .object(tab)
            onChange(.tabs(tabs))
        }
    }

    override func resetCursorRects() {
        for handle in handles where isAllowed(handle) { points(handle).map { addCursorRect(CGRect(x: x($0) - 4, y: 0, width: 8, height: bounds.height), cursor: .resizeLeftRight) } }
    }

    // MARK: 그리기

    override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        Palette.hairline.setFill()
        CGRect(x: 0, y: bounds.maxY - 1, width: bounds.width, height: 1).fill()
        guard let paper = state.paper, let left = points(.leftMargin), let right = points(.rightMargin) else { return }
        let band = CGRect(x: x(0), y: 4, width: CGFloat(paper.width) * zoom, height: 13)
        Palette.hover.setFill()
        NSBezierPath(roundedRect: band, xRadius: 3, yRadius: 3).fill()
        Palette.field.setFill()
        CGRect(x: x(left), y: 4, width: x(right) - x(left), height: 13).fill()
        drawTicks(from: left, across: paper.width, band)
        let on = state.engineCommands.contains(.paraShape)
        let color = on ? Palette.accent : Palette.disabledText
        points(.firstLine).map { marker(x($0), top: true, color) }
        points(.left).map { marker(x($0), top: false, color) }
        points(.right).map { marker(x($0), top: false, color) }
        for index in tabs.indices { points(.tab(index)).map { tab(x($0), color) } }
    }

    /// 0은 본문의 왼쪽 끝이다. 숫자가 겹칠 만큼 작아지면 띄엄띄엄 적는다.
    private func drawTicks(from origin: Double, across width: Double, _ band: CGRect) {
        let unit = 72 / 25.4 * zoom
        let labels = unit * 10 >= 22 ? 10 : unit * 20 >= 22 ? 20 : 50
        let ticks = unit * 5 >= 7 ? 5 : 10
        for step in Int((-origin / 72 * 25.4 / Double(ticks)).rounded(.up))...Int(((width - origin) / 72 * 25.4 / Double(ticks)).rounded(.down)) {
            let millimeters = step * ticks
            let at = x(origin) + CGFloat(millimeters) * unit
            guard at > -20, at < bounds.width + 20 else { continue }
            if millimeters % labels == 0 {
                let text = NSAttributedString(string: "\(abs(millimeters))", attributes: [.font: NSFont.monospacedDigitSystemFont(ofSize: 8.5, weight: .regular), .foregroundColor: Palette.secondaryText])
                // 종이의 끝에 걸린 숫자는 반이 잘려 보인다.
                if millimeters != 0, at > band.minX + 8, at < band.maxX - 8 { text.draw(at: NSPoint(x: at - text.size().width / 2, y: 4)) }
            } else {
                Palette.fieldBorder.setFill()
                CGRect(x: at, y: 9, width: 1, height: 4).fill()
            }
        }
    }

    private func marker(_ x: CGFloat, top: Bool, _ color: NSColor) {
        let path = NSBezierPath()
        let (base, tip): (CGFloat, CGFloat) = top ? (1, 7) : (20, 14)
        path.move(to: NSPoint(x: x - 4, y: base)); path.line(to: NSPoint(x: x + 4, y: base)); path.line(to: NSPoint(x: x, y: tip))
        path.close()
        color.setFill()
        path.fill()
        Palette.chrome.setStroke()
        path.lineWidth = 0.75
        path.stroke()
    }

    private func tab(_ x: CGFloat, _ color: NSColor) {
        color.setFill()
        CGRect(x: x - 0.75, y: 11, width: 1.5, height: 6).fill()
        CGRect(x: x - 0.75, y: 15.5, width: 6, height: 1.5).fill()
    }
}
