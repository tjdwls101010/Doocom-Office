import AppKit

/// 몇 가지 가운데 하나를 고르는 칸. 누르거나 Space·↓로 펼친다.
@MainActor
public final class ChoiceField: NSButton {
    public struct Option: Equatable, Sendable {
        public let value: String
        public let title: String
        /// 같은 말끼리 선 아래에 이 제목으로 묶인다.
        public let group: String?
        public init(_ value: String, _ title: String, group: String? = nil) { (self.value, self.title, self.group) = (value, title, group) }
    }

    public let options: [Option]
    public private(set) var value: String?
    private let change: @MainActor (String) -> Void
    private let width: CGFloat

    /// `width`가 없으면 가장 긴 것이 잘리지 않는 폭이다.
    public init(_ name: String, _ options: [Option], width: CGFloat? = nil, change: @escaping @MainActor (String) -> Void) {
        (self.options, self.change) = (options, change)
        let widest = options.map { ($0.title as NSString).size(withAttributes: [.font: Typeface.body]).width }.max() ?? 0
        self.width = width ?? max(76, (widest + 32).rounded(.up))
        super.init(frame: .zero)
        isBordered = false
        focusRingType = .exterior
        target = self
        action = #selector(open)
        // 그리지는 않지만, 정하지 않으면 "버튼"이라고 읽힌다.
        title = name
        toolTip = name
        setAccessibilityLabel(name)
        setAccessibilityRole(.popUpButton)
        setContentHuggingPriority(.required, for: .horizontal)
        setContentCompressionResistancePriority(.required, for: .horizontal)
        setContentCompressionResistancePriority(.required, for: .vertical)
        setFrameSize(intrinsicContentSize)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    public override var intrinsicContentSize: NSSize { NSSize(width: width, height: Height.control) }
    public override var isFlipped: Bool { true }
    public override var acceptsFirstResponder: Bool { isEnabled }
    public override var canBecomeKeyView: Bool { isEnabled && !isHiddenOrHasHiddenAncestor }

    public func show(_ value: String?) {
        self.value = value
        setAccessibilityValue(shown)
        needsDisplay = true
    }

    private var shown: String { options.first { $0.value == value }?.title ?? value ?? "" }

    public override func draw(_ dirtyRect: NSRect) { FieldFrame.drawChoice(shown, in: bounds, isEnabled: isEnabled) }

    public override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: Radius.control, yRadius: Radius.control).fill() }
    public override var focusRingMaskBounds: NSRect { bounds }

    public override func mouseDown(with event: NSEvent) { openOnPress() }

    public override func keyDown(with event: NSEvent) {
        // ↑↓(0x7E, 0x7D)
        if event.keyCode == 0x7D || event.keyCode == 0x7E { open() } else { super.keyDown(with: event) }
    }

    /// 시험은 메뉴를 펼치지 않고 이것을 바꾼다. 펼친 메뉴는 고를 때까지 돌아오지 않는다.
    public static var popUp: (NSMenu, NSMenuItem?, NSPoint, NSView) -> Void = { $0.popUp(positioning: $1, at: $2, in: $3) }

    @objc private func open() {
        let menu = NSMenu()
        var group: String?
        for option in options {
            if let own = option.group, own != group {
                menu.addItem(.separator())
                menu.addItem(.sectionHeader(title: own))
            }
            group = option.group
            let item = NSMenuItem(title: option.title, action: #selector(pick(_:)), keyEquivalent: "")
            item.target = self
            item.representedObject = option.value
            item.state = option.value == value ? .on : .off
            menu.addItem(item)
        }
        Self.popUp(menu, menu.items.first { $0.state == .on }, NSPoint(x: 0, y: 2), self)
    }

    @objc private func pick(_ item: NSMenuItem) { (item.representedObject as? String).map(choose) }

    public func choose(_ value: String) {
        show(value)
        change(value)
    }
}
