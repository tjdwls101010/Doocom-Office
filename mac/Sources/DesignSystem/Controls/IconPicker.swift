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

    private let options: [Option]
    private let change: @MainActor (String) -> Void
    private var buttons: [ToolButton] = []
    public private(set) var value: String?
    public var isEnabled = true { didSet { buttons.forEach { $0.isEnabled = isEnabled } } }

    public init(_ name: String, _ options: [Option], change: @escaping @MainActor (String) -> Void) {
        (self.options, self.change) = (options, change)
        super.init(frame: .zero)
        for option in options {
            let button = ToolButton(option.title, icon: option.icon, isToggle: true) { [weak self] _ in self?.choose(option.value) }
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

    public override var intrinsicContentSize: NSSize { NSSize(width: CGFloat(options.count) * 28 - 2, height: Height.control) }
    public override var isFlipped: Bool { true }

    public override func layout() {
        super.layout()
        for (index, button) in buttons.enumerated() { button.frame = CGRect(x: CGFloat(index) * 28, y: 0, width: 26, height: Height.control) }
    }

    public func show(_ value: String?) {
        self.value = value
        for (option, button) in zip(options, buttons) { button.show(option.value == value ? .on : .off) }
    }

    private func choose(_ value: String) {
        show(value)
        change(value)
    }
}
