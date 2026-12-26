import AppKit
import DesignSystem

/// 그림을 보고 하나를 고르는 모눈(글머리표, 번호 모양, 쪽 번호 자리, 문자표). 화살표로 옮기고 Space로 고른다.
@MainActor
final class PickGrid: NSView, ShowsAccent {
    struct Option {
        let value: String
        let name: String
        /// 고를 수 없는 까닭. 화면을 읽어 주는 기능이 말한다.
        var unavailable: String?
        var isEnabled: Bool { unavailable == nil }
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
    /// 있으면 화살표로 지나가는 것은 미리 보기이고, 누르거나 Return으로 정한다. 정하거나 정하지 않고 떠나면 `nil`을 준다.
    var onPreview: (@MainActor (String?) -> Void)?
    /// 화살표가 지나가고 있는 것. 아직 정하지 않았다.
    private var passing: String?

    init(_ name: String, columns: Int, cell: CGSize, gap: CGFloat = Space.small, _ options: [Option], change: @escaping @MainActor (String) -> Void) {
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
            let on = option.value == passing ?? value
            let shape = NSBezierPath(roundedRect: rect.insetBy(dx: 0.75, dy: 0.75), xRadius: Radius.control, yRadius: Radius.control)
            Palette.field.setFill()
            shape.fill()
            if on { accents.soft.setFill(); shape.fill() }
            (on ? accents.fill : Palette.hairline).setStroke()
            shape.lineWidth = on ? 1.5 : 1
            shape.stroke()
            NSGraphicsContext.current?.cgContext.setAlpha(option.isEnabled ? 1 : 0.4)
            option.draw(rect, on ? accents.inkOnField : Palette.text)
            NSGraphicsContext.current?.cgContext.setAlpha(1)
        }
    }

    override func drawFocusRingMask() {
        let index = options.firstIndex { $0.value == passing ?? value } ?? 0
        NSBezierPath(roundedRect: frame(index), xRadius: Radius.control, yRadius: Radius.control).fill()
    }
    override var focusRingMaskBounds: NSRect { bounds }

    func revealChosen() { options.firstIndex { $0.value == value }.map { _ = scrollToVisible(frame($0)) } }

    /// 화살표로 옮겨 간다. 미리 보는 묶음이 아니면 가는 곳을 바로 고른다.
    private func move(_ index: Int) {
        guard let onPreview else { return choose(index) }
        guard options.indices.contains(index), options[index].isEnabled else { return }
        passing = options[index].value
        setAccessibilityValue("\(options[index].name), 미리 보기. Return으로 정합니다")
        noteFocusRingMaskChanged()
        needsDisplay = true
        onPreview(passing)
    }

    /// 정하지 않고 떠났다. 창을 닫거나 내용을 갈아 끼울 때는 초점을 잃었다는 말이 오지 않으므로 그 길에서도 부른다.
    private func leave() {
        guard passing != nil else { return }
        passing = nil
        show(value)
        onPreview?(nil)
    }

    override func resignFirstResponder() -> Bool { leave(); return super.resignFirstResponder() }

    override func viewWillMove(toWindow newWindow: NSWindow?) {
        super.viewWillMove(toWindow: newWindow)
        leave()
        // 다른 창으로 옮겨 가는 것도 떠나는 것이다.
        for name in [NSWindow.willCloseNotification, NSWindow.didResignKeyNotification] {
            NotificationCenter.default.removeObserver(self, name: name, object: nil)
            if let newWindow { NotificationCenter.default.addObserver(self, selector: #selector(windowLeft), name: name, object: newWindow) }
        }
    }

    @objc private func windowLeft() { leave() }

    private func choose(_ index: Int) {
        guard options.indices.contains(index), options[index].isEnabled else { return }
        let wasPassing = passing != nil
        passing = nil
        show(options[index].value)
        noteFocusRingMaskChanged()
        scrollToVisible(frame(index))
        change(options[index].value)
        // 전에 정한 것을 다시 고르면 바뀐 것이 없어 아무도 알리지 않는다. 미리 보던 것은 여기서 거둔다.
        if wasPassing { onPreview?(nil) }
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        let point = convert(event.locationInWindow, from: nil)
        guard let index = options.indices.first(where: { frame($0).contains(point) }) else { return }
        choose(index)
        if event.clickCount == 2 { onOpen?() }
    }

    override func keyDown(with event: NSEvent) {
        // 미리 보는 묶음에서 아직 고른 것이 없으면 초점 테두리가 있는 첫째에서 시작한다.
        let index = options.firstIndex { $0.value == passing ?? value } ?? (onPreview == nil ? -1 : 0)
        switch event.keyCode {
        case 0x7B: move(index - 1)
        case 0x7C: move(index + 1)
        case 0x7E: move(index - columns)
        case 0x7D: move(index < 0 ? 0 : index + columns)
        case 0x24 where onPreview != nil, 0x4C where onPreview != nil: choose(index)
        case 0x24 where onOpen != nil: onOpen?()
        case 0x31: choose(max(0, index))
        default: super.keyDown(with: event)
        }
    }

    private let spoken = SpokenParts()
    override func accessibilityChildren() -> [Any]? {
        spoken.elements(of: self, options.enumerated().map { index, option in
            SpokenParts.Part(option.name, .radioButton, isChosen: option.value == value, frame: frame(index), unavailable: option.unavailable) { [weak self] in self?.choose(index) }
        })
    }
}
