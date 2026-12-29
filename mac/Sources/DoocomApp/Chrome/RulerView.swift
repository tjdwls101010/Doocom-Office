import AppKit
import DesignSystem
import DoocomKit

/// 가로 눈금자. 여백과 들여쓰기와 탭을 끌어서 바꾼다. 단위는 밀리미터다.
@MainActor
final class RulerView: Surface, ShowsAccent {
    static let height: CGFloat = 22

    /// 끌 수 있는 것
    enum Handle: Hashable {
        case leftMargin, rightMargin, firstLine, left, right
        case tab(Int)
    }

    private var state = DocumentState()
    /// 문서를 고칠 수 없는 동안에는 자리만 보이고 끌리지 않는다.
    private var isLocked: Bool { state.locked != nil }
    /// 지금 쪽의 왼쪽 끝이 놓인 자리와 확대. 본문의 스크롤을 따라간다.
    private var pageLeft: CGFloat = 0
    private var zoom: CGFloat = 1
    private var dragging: (handle: Handle, points: Double)? { didSet { onDrag(dragging.map { ($0.points, reading($0.handle, $0.points)) }) } }
    /// 끌던 탭이 눈금자를 벗어났는가. 놓으면 없어진다.
    private var isLeaving = false
    /// 손을 놓았을 때 바꿀 것
    var onChange: (EngineCall) -> Void = { _ in }
    /// 끄는 동안의 자리(종이의 왼쪽에서 잰 포인트)와 값. 놓으면 `nil`이다.
    var onDrag: ((points: Double, reading: String)?) -> Void = { _ in }
    /// 하지 못하는 까닭
    var onRefuse: (String) -> Void = { _ in }

    init() {
        super.init(Palette.frame)
        // 종이의 자리는 이 칸보다 넓을 수 있다.
        clipsToBounds = true
        setAccessibilityElement(true)
        setAccessibilityRole(.ruler)
        setAccessibilityLabel("눈금자")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: Self.height) }

    func update(_ state: DocumentState) {
        guard state.paper != self.state.paper || state.column != self.state.column || state.para != self.state.para || state.locked != self.state.locked else { return }
        self.state = state
        toolTip = state.locked ?? "빈 곳을 클릭하면 탭이 추가되고, 탭을 아래로 드래그하면 제거됩니다"
        setAccessibilityHelp(toolTip)
        window?.invalidateCursorRects(for: self)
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
        guard let paper = state.paper, let column else { return nil }
        let left = state.para.points("margin_left")
        switch handle {
        case .leftMargin: return paper.body.x
        case .rightMargin: return paper.body.x + paper.body.width
        case .left: return left.map { column.left + $0 }
        case .firstLine: return left.flatMap { left in state.para.points("indent").map { column.left + left + $0 } }
        case .right: return state.para.points("margin_right").map { column.left + column.width - $0 }
        // 탭은 문단의 왼쪽 여백이 아니라 단이나 칸의 왼쪽 끝에서 잰다.
        case .tab(let index): return tabs.indices.contains(index) ? column.left + tabs[index] : nil
        }
    }

    /// 문단의 여백과 탭을 재는 곳. 커서가 표의 칸이나 둘째 단에 있으면 본문의 왼쪽 끝과 다르다.
    private var column: TextColumn? { state.column ?? state.paper.map { TextColumn(left: $0.body.x, width: $0.body.width) } }

    /// 용지의 여백 손잡이가 고치는 값. 맞쪽 편집의 짝수 쪽에서는 왼쪽에 놓인 것이 오른쪽 여백이고, 제본 여백은 안쪽 여백에 붙어 있다.
    private func margin(_ handle: Handle, _ points: Double, _ paper: Paper) -> (key: String, name: String, value: Double) {
        let isLeft = (handle == .leftMargin) != paper.mirrored
        let room = handle == .leftMargin ? points : paper.width - points
        return isLeft ? ("left", "용지 왼쪽", max(room - paper.gutter, 0)) : ("right", "용지 오른쪽", room)
    }

    /// 끄는 손잡이가 무엇이고 얼마인지. 재는 곳은 문서에 적히는 값과 같다.
    private func reading(_ handle: Handle, _ points: Double) -> String {
        guard let paper = state.paper, let column else { return "" }
        let left = state.para.points("margin_left") ?? 0
        let (name, value): (String, Double) = switch handle {
        case .leftMargin, .rightMargin: { ($0.name, $0.value) }(margin(handle, points, paper))
        case .left: ("문단 왼쪽", points - column.left)
        case .right: ("문단 오른쪽", column.left + column.width - points)
        case .firstLine: (points < column.left + left ? "첫 줄 내어쓰기" : "첫 줄 들여쓰기", abs(points - column.left - left))
        case .tab: ("탭", points - column.left)
        }
        if isLeaving { return "놓으면 탭이 제거됩니다" }
        return "\(name) \(Measure.short(value)) mm"
    }

    private var stops: [JSONValue] { state.para["tabs.stops"]?.array ?? [] }
    private var tabs: [Double] { stops.compactMap { $0["position"]?.length(in: .point) } }
    private var handles: [Handle] { [.firstLine, .left, .right] + tabs.indices.map { .tab($0) } + [.leftMargin, .rightMargin] }
    private func x(_ points: Double) -> CGFloat { pageLeft + CGFloat(points) * zoom }

    /// 들여쓰기 손잡이는 여백의 경계보다 먼저 잡힌다. 첫 줄은 위쪽 반, 나머지 줄은 아래쪽 반이다.
    func handle(at point: CGPoint) -> Handle? {
        guard !isLocked else { return nil }
        let near = handles.filter { handle in
            guard let own = points(handle), abs(x(own) - point.x) <= Self.reach else { return false }
            switch handle {
            case .firstLine: return point.y < bounds.midY
            case .left, .right: return point.y >= bounds.midY
            // 탭의 바로 위를 눌러도 그 탭이다. 새로 만들면 같은 자리에 둘이 겹친다.
            case .tab, .leftMargin, .rightMargin: return true
            }
        }
        // 넓게 잡으면 둘이 함께 걸린다. 가까운 것이고, 같으면 앞의 것이다.
        let away = { (handle: Handle) in self.points(handle).map { abs(self.x($0) - point.x) } ?? .infinity }
        return near.enumerated().min { (away($0.element), $0.offset) < (away($1.element), $1.offset) }?.element
    }

    /// 그림(8pt)보다 넓게 잡는다.
    private static let reach: CGFloat = 8

    // MARK: 끌기

    override func mouseDown(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        isLeaving = false
        guard let handle = handle(at: point), let own = points(handle) else { return addTab(at: point, event) }
        dragging = (handle, own)
    }

    /// 빈 곳을 누르면 거기에 탭이 생긴다. 누른 채 끌어 자리를 고칠 수 있다.
    private func addTab(at point: CGPoint, _ event: NSEvent) {
        guard !isLocked, let column, point.x > x(column.left), point.x < x(column.left + column.width) else { return }
        // 문단마다 탭이 다르면 무엇에 더할지 모른다. 하나로 정해 보내면 있던 탭이 모두 지워진다.
        guard !state.para.isMixed("tabs") else { return onRefuse("선택한 문단의 탭이 서로 달라 눈금자로 추가할 수 없습니다. 한 문단만 선택하거나 탭 설정을 사용하세요") }
        dragging = (.tab(tabs.count), tabPlace(point.x, column, event))
        needsDisplay = true
    }

    /// 탭은 단이나 칸의 안에만 둔다. 왼쪽 끝에 놓은 탭은 아무것도 밀지 않는다.
    private func tabPlace(_ x: CGFloat, _ column: TextColumn, _ event: NSEvent) -> Double {
        min(max(snapped(x, from: column.left, event), column.left + 72 / 25.4), column.left + column.width)
    }

    /// 끄는 중이면 끌기만 버리고 참을 준다. 놓아도 아무 일이 없다.
    func cancelDrag() -> Bool {
        guard dragging != nil else { return false }
        (dragging, isLeaving) = (nil, false)
        needsDisplay = true
        return true
    }

    /// 1mm씩 붙는다. ⌥를 누르면 자유롭게 움직인다.
    private func snapped(_ x: CGFloat, from: Double, _ event: NSEvent) -> Double {
        let raw = Double((x - pageLeft) / zoom)
        let step = event.modifierFlags.contains(.option) ? 0.1 : 72 / 25.4
        return min(max(from + ((raw - from) / step).rounded() * step, 0), state.paper?.width ?? 0)
    }

    override func mouseDragged(with event: NSEvent) {
        guard let dragging, let column else { return }
        let point = convert(event.locationInWindow, from: nil)
        switch dragging.handle {
        case .tab:
            isLeaving = point.y > bounds.maxY + 12 || point.y < -12
            self.dragging?.points = tabPlace(point.x, column, event)
        case .leftMargin, .rightMargin: self.dragging?.points = snapped(point.x, from: 0, event)
        case .firstLine, .left, .right: self.dragging?.points = snapped(point.x, from: column.left, event)
        }
        needsDisplay = true
    }

    override func mouseUp(with event: NSEvent) {
        guard let dragging, let paper = state.paper, let column else { return }
        self.dragging = nil
        needsDisplay = true
        if case .tab(let index) = dragging.handle, isLeaving {
            isLeaving = false
            // 방금 만들던 것이면 없던 일이다.
            guard stops.indices.contains(index) else { return }
            var stops = stops
            stops.remove(at: index)
            return onChange(EngineCall(.paraFormat, with: ["set": ["tabs": ["stops": .array(stops)]]]).named("탭 지우기"))
        }
        guard dragging.points != points(dragging.handle) else { return }
        let left = state.para.points("margin_left") ?? 0
        let millimeters = { (points: Double) in JSONValue.millimeters(points / 72 * 25.4) }
        switch dragging.handle {
        case .leftMargin, .rightMargin:
            let own = margin(dragging.handle, dragging.points, paper)
            onChange(EngineCall(.pageSetup, with: ["set": .object([own.key: millimeters(own.value)])]))
        case .firstLine: paragraph(["indent": .points(dragging.points - column.left - left)])
        // 나머지 줄만 옮기고 첫 줄은 제자리에 둔다. ⇧를 누르면 함께 옮긴다.
        case .left:
            let moved = dragging.points - column.left
            if event.modifierFlags.contains(.shift) { return paragraph(["margin_left": .points(moved)]) }
            // 들여쓰기는 문단마다 다를 수 있어, 값을 정하지 않고 저마다의 것에서 뺀다.
            onChange(EngineCall(.paraAdjust, with: ["by": ["margin_left": .points(moved - left), "indent": .points(left - moved)]]))
        case .right: paragraph(["margin_right": .points(column.left + column.width - dragging.points)])
        case .tab(let index):
            var stops = stops
            let position = JSONValue.points(dragging.points - column.left)
            if stops.indices.contains(index) { stops[index].set("position", position) } else { stops.append(["position": position, "alignment": "left", "leader": "none"]) }
            onChange(EngineCall(.paraFormat, with: ["set": ["tabs": ["stops": .array(stops)]]]).named(stops.count > self.stops.count ? "탭 추가" : "탭 옮기기"))
        }
    }

    private func paragraph(_ set: JSONValue) { onChange(EngineCall(.paraFormat, with: ["set": set])) }

    override func resetCursorRects() {
        guard !isLocked else { return }
        for handle in handles { points(handle).map { addCursorRect(CGRect(x: x($0) - Self.reach, y: 0, width: Self.reach * 2, height: bounds.height), cursor: .resizeLeftRight) } }
    }

    // MARK: 그리기

    override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        Palette.hairline.setFill()
        CGRect(x: 0, y: bounds.maxY - 1, width: bounds.width, height: 1).fill()
        guard let paper = state.paper, let column, let left = points(.leftMargin), let right = points(.rightMargin) else { return }
        let band = CGRect(x: x(0), y: 4, width: CGFloat(paper.width) * zoom, height: 13)
        // 여백은 책상의 색이다. 어두운 화면에서 칸의 색과 뚜렷이 다르다.
        Palette.desk.setFill()
        NSBezierPath(roundedRect: band, xRadius: 3, yRadius: 3).fill()
        Palette.field.setFill()
        CGRect(x: x(left), y: 4, width: x(right) - x(left), height: 13).fill()
        drawTicks(from: column.left, across: paper.width, band)
        // 쉬는 손잡이는 중립색이다. 강조색은 끌고 있는 것에만 쓴다.
        let resting = isLocked ? Palette.disabledText : Palette.secondaryText
        let color = { (handle: Handle) in self.dragging?.handle == handle ? self.accents.fill : resting }
        points(.firstLine).map { marker(x($0), top: true, color(.firstLine)) }
        points(.left).map { marker(x($0), top: false, color(.left)) }
        points(.right).map { marker(x($0), top: false, color(.right)) }
        // 만들고 있는 탭은 아직 문서에 없다.
        let making: Range<Int> = if case .tab(let index)? = dragging?.handle { 0..<max(tabs.count, index + 1) } else { tabs.indices }
        for index in making where !(isLeaving && dragging?.handle == .tab(index)) { points(.tab(index)).map { tab(x($0), color(.tab(index))) } }
    }

    /// 0은 커서가 든 단이나 칸의 왼쪽 끝이다. 숫자가 겹칠 만큼 작아지면 띄엄띄엄 적는다.
    private func drawTicks(from origin: Double, across width: Double, _ band: CGRect) {
        let unit = 72 / 25.4 * zoom
        let labels = unit * 10 >= 22 ? 10 : unit * 20 >= 22 ? 20 : 50
        let ticks = unit * 5 >= 7 ? 5 : 10
        // 손잡이의 자리에는 숫자를 적지 않는다. 겹치면 둘 다 읽히지 않는다.
        let marks = handles.filter { $0 != .leftMargin && $0 != .rightMargin }.compactMap { points($0).map(x) }
        for step in Int((-origin / 72 * 25.4 / Double(ticks)).rounded(.up))...Int(((width - origin) / 72 * 25.4 / Double(ticks)).rounded(.down)) {
            let millimeters = step * ticks
            let at = x(origin) + CGFloat(millimeters) * unit
            guard at > -20, at < bounds.width + 20 else { continue }
            if millimeters % labels == 0 {
                let text = NSAttributedString(string: "\(abs(millimeters))", attributes: [.font: NSFont.monospacedDigitSystemFont(ofSize: 8.5, weight: .regular), .foregroundColor: Palette.secondaryText])
                // 종이의 끝에 걸린 숫자는 반이 잘려 보인다.
                let half = text.size().width / 2
                if at > band.minX + 8, at < band.maxX - 8, !marks.contains(where: { abs($0 - at) < half + 5 }) { text.draw(at: NSPoint(x: at - half, y: 4)) }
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
