import AppKit
import DesignSystem

/// 리본: 탭 한 줄과 그 탭의 묶음들
@MainActor
final class RibbonView: NSView {
    private static let tabHeight: CGFloat = 30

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
        var x: CGFloat = 8
        return tabs.map { tab in
            let width = ((tab.title as NSString).size(withAttributes: [.font: Typeface.strong]).width + 24).rounded(.up)
            defer { x += width }
            return CGRect(x: x, y: 0, width: width, height: Self.tabHeight)
        }
    }

    override func draw(_ dirtyRect: NSRect) {
        for (index, frame) in tabFrames().enumerated() {
            let on = index == selected && isOpen
            let isContextual = tabs[index].need != nil
            let color = on || isContextual ? Palette.accent : Palette.text
            let label = NSAttributedString(string: tabs[index].title, attributes: [.font: on ? Typeface.strong : Typeface.body, .foregroundColor: color])
            let size = label.size()
            label.draw(at: NSPoint(x: frame.midX - size.width / 2, y: frame.midY - size.height / 2))
            if on {
                Palette.accent.setFill()
                NSBezierPath(roundedRect: CGRect(x: frame.midX - size.width / 2 - 2, y: frame.maxY - 3, width: size.width + 4, height: 2), xRadius: 1, yRadius: 1).fill()
            }
        }
        guard isOpen else { return }
        Palette.hairline.setFill()
        for group in groups.dropLast() { CGRect(x: group.frame.maxX, y: Self.tabHeight + 8, width: 1, height: RibbonGroupView.height - 18).fill() }
    }

    override func mouseDown(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        guard let index = tabFrames().firstIndex(where: { $0.contains(point) }) else { return super.mouseDown(with: event) }
        // 고른 탭을 두 번 누르면 접는다.
        if event.clickCount == 2, index == selected { return host.perform("view.ribbon.open") }
        if !isOpen { host.perform("view.ribbon.open") }
        select(index)
    }

    override func accessibilityChildren() -> [Any]? {
        let frames = tabFrames()
        let own = tabs.enumerated().map { index, tab in
            let element = TabElement()
            element.setAccessibilityParent(self)
            element.setAccessibilityRole(.radioButton)
            element.setAccessibilitySubrole(.tabButtonSubrole)
            element.setAccessibilityLabel(tab.title)
            element.setAccessibilityValue(index == selected)
            element.setAccessibilityFrameInParentSpace(CGRect(x: frames[index].minX, y: bounds.height - frames[index].maxY, width: frames[index].width, height: frames[index].height))
            element.press = { [weak self] in self?.select(index) }
            return element
        }
        return own + groups
    }
}

private final class TabElement: NSAccessibilityElement {
    var press: () -> Void = {}
    override func accessibilityPerformPress() -> Bool { press(); return true }
}
