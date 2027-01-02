import AppKit
import DesignSystem

/// 리본: 탭 한 줄과 그 탭의 묶음들. 탭 줄의 양 끝은 도구(`ToolRow`)의 자리다.
@MainActor
final class RibbonView: NSView, ShowsAccent {
    private static let tabHeight = ToolRow.height
    /// 탭이 시작하는 곳과 글자 둘레의 안쪽 여백. 도구가 차지하고 남은 폭에 맞춰 밖에서 정한다.
    var tabPlace: (start: CGFloat, padding: CGFloat) = (Space.small, 24) { didSet { if tabPlace != oldValue { needsDisplay = true } } }

    private let host: CommandHost
    private var controls: ControlSet
    private var groups: [RibbonGroupView] = []
    private(set) var selected = 0
    private var tabs: [RibbonLayout.Tab] = []
    var isOpen = true { didSet { groups.forEach { $0.isHidden = !isOpen }; invalidateIntrinsicContentSize(); needsDisplay = true } }

    init(host: CommandHost) {
        self.host = host
        controls = ControlSet(host: host)
        super.init(frame: .zero)
        setAccessibilityElement(true)
        setAccessibilityRole(.toolbar)
        setAccessibilityLabel("리본")
        update(host.state)
        select(0)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: Self.tabHeight + (isOpen ? RibbonGroupView.height : 0)) }

    func update(_ state: DocumentState) {
        let now = RibbonLayout.tabs.filter { $0.need?.missing(in: state) == nil }
        if now.map(\.title) != tabs.map(\.title) {
            let title = tabs.indices.contains(selected) ? tabs[selected].title : nil
            tabs = now
            // 보고 있던 탭이 사라지면 홈으로 돌아간다.
            select(tabs.firstIndex { $0.title == title } ?? 0)
        }
        controls.update(state)
        groups.forEach { $0.update(state) }
    }

    func select(_ index: Int) {
        guard tabs.indices.contains(index) else { return }
        selected = index
        groups.forEach { $0.removeFromSuperview() }
        // 앞 탭의 단추들은 더 고칠 것이 없으므로 함께 버린다.
        controls = ControlSet(host: host)
        groups = tabs[index].groups.map { RibbonGroupView($0, controls: controls, host: host) }
        for group in groups {
            group.isHidden = !isOpen
            addSubview(group)
        }
        needsLayout = true
        needsDisplay = true
    }

    func select(titled title: String) { tabs.firstIndex { $0.title == title }.map(select) }

    override func layout() {
        super.layout()
        let available = bounds.width - 8 - CGFloat(max(0, groups.count - 1))
        let levels = Folding.levels(groups.map { Folding.Group(widths: $0.widths, importance: $0.group.importance) }, in: available)
        var x: CGFloat = 4
        for (group, level) in zip(groups, levels) {
            group.fold(to: level)
            group.frame.origin = NSPoint(x: x, y: Self.tabHeight)
            x += group.frame.width + 1
        }
        needsDisplay = true
    }

    // MARK: 탭

    private func tabFrames() -> [CGRect] {
        var x = tabPlace.start
        return tabs.map { tab in
            let width = Self.width(tab, tabPlace.padding)
            defer { x += width }
            return CGRect(x: x, y: 0, width: width, height: Self.tabHeight)
        }
    }

    private static func width(_ tab: RibbonLayout.Tab, _ padding: CGFloat) -> CGFloat { ((tab.title as NSString).size(withAttributes: [.font: Typeface.strong]).width + padding).rounded(.up) }

    /// 지금 탭들이 이 여백일 때 차지하는 폭
    func tabsWidth(_ padding: CGFloat) -> CGFloat { tabs.reduce(0) { $0 + Self.width($1, padding) } }

    override func draw(_ dirtyRect: NSRect) {
        for (index, frame) in tabFrames().enumerated() {
            let on = index == selected && isOpen
            let isContextual = tabs[index].need != nil
            let color = on || isContextual ? accents.ink : Activity.isActive(window) ? Palette.text : Palette.secondaryText
            let label = NSAttributedString(string: tabs[index].title, attributes: [.font: on ? Typeface.strong : Typeface.body, .foregroundColor: color])
            let size = label.size()
            label.draw(at: NSPoint(x: frame.midX - size.width / 2, y: frame.midY - size.height / 2))
            if on {
                accents.fill.setFill()
                NSBezierPath(roundedRect: CGRect(x: frame.midX - size.width / 2 - 2, y: frame.maxY - 3, width: size.width + 4, height: 2), xRadius: 1, yRadius: 1).fill()
            }
        }
        guard isOpen else { return }
        Palette.hairline.setFill()
        for group in groups.dropLast() { CGRect(x: group.frame.maxX, y: Self.tabHeight + 8, width: 1, height: RibbonGroupView.height - 18).fill() }
    }

    override func mouseDown(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        guard let index = tabFrames().firstIndex(where: { $0.contains(point) }) else {
            // 탭 줄의 빈 곳은 도구 막대의 빈 곳처럼 윈도우의 손잡이다. 문서 탭이 많으면 맨 윗줄에는 잡을 곳이 거의 없다.
            return point.y < Self.tabHeight ? TitleBar.press(event, in: window) : super.mouseDown(with: event)
        }
        // 고른 탭을 두 번 누르면 접는다.
        if event.clickCount == 2, index == selected { return host.perform("view.ribbon.open") }
        if !isOpen { host.perform("view.ribbon.open") }
        select(index)
    }

    private let spoken = SpokenParts()
    override func accessibilityChildren() -> [Any]? {
        let parts = zip(tabs, tabFrames()).enumerated().map { index, own in
            SpokenParts.Part(own.0.title, .radioButton, .tabButtonSubrole, isChosen: index == selected, frame: own.1) { [weak self] in self?.select(index) }
        }
        return spoken.elements(of: self, parts) + groups
    }
}
