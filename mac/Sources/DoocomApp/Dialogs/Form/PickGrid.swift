import AppKit
import DesignSystem

/// 그림을 보고 하나를 고르는 모눈(글머리표, 번호 모양, 쪽 번호 자리, 문자표). 화살표로 옮기고 Space로 고른다.
@MainActor
final class PickGrid: NSView {
    struct Option {
        let value: String
        let name: String
        let draw: @MainActor (CGRect, NSColor) -> Void
    }

    private var options: [Option]
    private let columns: Int
    private let cell: CGSize
    private let gap: CGFloat
    private let change: @MainActor (String) -> Void
    /// 두 번 누르거나 Return을 눌렀을 때
    var onOpen: (@MainActor () -> Void)?
    private(set) var value: String?

    init(_ name: String, columns: Int, cell: CGSize, gap: CGFloat = 6, _ options: [Option], change: @escaping @MainActor (String) -> Void) {
        (self.options, self.columns, self.cell, self.gap, self.change) = (options, columns, cell, gap, change)
        super.init(frame: .zero)
        focusRingType = .exterior
        setAccessibilityElement(true)
        setAccessibilityRole(.radioGroup)
        setAccessibilityLabel(name)
        for axis in [NSLayoutConstraint.Orientation.horizontal, .vertical] {
            setContentHuggingPriority(.required, for: axis)
            setContentCompressionResistancePriority(.required, for: axis)
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override var intrinsicContentSize: NSSize {
        let rows = CGFloat((options.count + columns - 1) / columns)
        return NSSize(width: CGFloat(columns) * (cell.width + gap) - gap, height: max(0, rows * (cell.height + gap) - gap))
    }

    func replace(_ options: [Option]) {
        self.options = options
        value = nil
        invalidateIntrinsicContentSize()
        needsDisplay = true
    }

    func show(_ value: String?) {
        self.value = value
        setAccessibilityValue(options.first { $0.value == value }?.name)
        needsDisplay = true
    }

    private func frame(_ index: Int) -> CGRect {
        CGRect(x: CGFloat(index % columns) * (cell.width + gap), y: CGFloat(index / columns) * (cell.height + gap), width: cell.width, height: cell.height)
    }

    override func draw(_ dirtyRect: NSRect) {
        for (index, option) in options.enumerated() where frame(index).intersects(dirtyRect) {
            let rect = frame(index)
            let on = option.value == value
            let shape = NSBezierPath(roundedRect: rect.insetBy(dx: 0.75, dy: 0.75), xRadius: Radius.control, yRadius: Radius.control)
            Palette.field.setFill()
            shape.fill()
            if on { Palette.accentSoft.setFill(); shape.fill() }
            (on ? Palette.accent : Palette.hairline).setStroke()
            shape.lineWidth = on ? 1.5 : 1
            shape.stroke()
            option.draw(rect, on ? Palette.accent : Palette.text)
        }
    }

    override func drawFocusRingMask() {
        let index = options.firstIndex { $0.value == value } ?? 0
        NSBezierPath(roundedRect: frame(index), xRadius: Radius.control, yRadius: Radius.control).fill()
    }
    override var focusRingMaskBounds: NSRect { bounds }

    func revealChosen() { options.firstIndex { $0.value == value }.map { _ = scrollToVisible(frame($0)) } }

    private func choose(_ index: Int) {
        guard options.indices.contains(index) else { return }
        show(options[index].value)
        noteFocusRingMaskChanged()
        scrollToVisible(frame(index))
        change(options[index].value)
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        let point = convert(event.locationInWindow, from: nil)
        guard let index = options.indices.first(where: { frame($0).contains(point) }) else { return }
        choose(index)
        if event.clickCount == 2 { onOpen?() }
    }

    override func keyDown(with event: NSEvent) {
        let index = options.firstIndex { $0.value == value } ?? -1
        switch event.keyCode {
        case 0x7B: choose(index - 1)
        case 0x7C: choose(index + 1)
        case 0x7E: choose(index - columns)
        case 0x7D: choose(index < 0 ? 0 : index + columns)
        case 0x24 where onOpen != nil: onOpen?()
        case 0x31: choose(max(0, index))
        default: super.keyDown(with: event)
        }
    }

    override func accessibilityChildren() -> [Any]? {
        options.enumerated().map { index, option in
            let element = GridElement()
            element.setAccessibilityParent(self)
            element.setAccessibilityRole(.radioButton)
            element.setAccessibilityLabel(option.name)
            element.setAccessibilityValue(option.value == value)
            let own = frame(index)
            element.setAccessibilityFrameInParentSpace(CGRect(x: own.minX, y: bounds.height - own.maxY, width: own.width, height: own.height))
            element.press = { [weak self] in self?.choose(index) }
            return element
        }
    }
}

private final class GridElement: NSAccessibilityElement {
    var press: () -> Void = {}
    override func accessibilityPerformPress() -> Bool { press(); return true }
}
