import AppKit

/// 그림 단추 여럿 가운데 하나를 고른다(정렬 등). ←→로 옮긴다.
@MainActor
public final class IconPicker: NSView {
    public struct Option: Sendable {
        public let value: String
        public let title: String
        public let icon: Icon
        public init(_ value: String, _ title: String, _ icon: Icon) { (self.value, self.title, self.icon) = (value, title, icon) }
    }

    private static let gap: CGFloat = 2
    private let options: [Option]
    private let change: @MainActor (String) -> Void
    private var buttons: [ToolButton] = []
    public private(set) var value: String?
    public var isEnabled = true { didSet { buttons.forEach { $0.isEnabled = isEnabled } } }

    /// `named`면 그림 옆에 이름도 적는다. 정렬처럼 누구나 아는 그림이 아니면 그렇게 한다.
    public init(_ name: String, _ options: [Option], named: Bool = false, change: @escaping @MainActor (String) -> Void) {
        (self.options, self.change) = (options, change)
        super.init(frame: .zero)
        for option in options {
            let button = ToolButton(option.title, icon: option.icon, look: named ? .named : .icon, isToggle: true) { [weak self] _ in self?.choose(option.value) }
            button.takesFocus = true
            button.toolTip = option.title
            button.setAccessibilityRole(.radioButton)
            buttons.append(button)
            addSubview(button)
        }
        setAccessibilityElement(true)
        setAccessibilityRole(.radioGroup)
        setAccessibilityLabel(name)
        setFrameSize(intrinsicContentSize)
        setContentCompressionResistancePriority(.required, for: .vertical)
        setContentHuggingPriority(.required, for: .horizontal)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    public override var intrinsicContentSize: NSSize { NSSize(width: buttons.reduce(-Self.gap) { $0 + $1.intrinsicContentSize.width + Self.gap }, height: Height.control) }
    public override var isFlipped: Bool { true }

    public override func layout() {
        super.layout()
        var x: CGFloat = 0
        for button in buttons {
            button.frame = CGRect(x: x, y: 0, width: button.intrinsicContentSize.width, height: Height.control)
            x = button.frame.maxX + Self.gap
        }
    }

    public func show(_ value: String?) {
        self.value = value
        for (option, button) in zip(options, buttons) { button.show(option.value == value ? .on : .off) }
    }

    public override func keyDown(with event: NSEvent) {
        let ways: [UInt16: Int] = [0x7B: -1, 0x7C: 1]
        guard isEnabled, let way = ways[event.keyCode], let now = buttons.firstIndex(where: { $0 === window?.firstResponder }) else { return super.keyDown(with: event) }
        let next = now + way
        guard buttons.indices.contains(next) else { return }
        window?.makeFirstResponder(buttons[next])
        choose(options[next].value)
    }

    private func choose(_ value: String) {
        show(value)
        change(value)
    }
}
