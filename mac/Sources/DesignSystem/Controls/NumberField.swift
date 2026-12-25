import AppKit

/// 단위가 붙은 숫자 칸. ↑↓와 오른쪽 화살표로 한 걸음씩 바꾸고, 다른 단위로 쳐도 읽는다.
@MainActor
public final class NumberField: FieldBox, NSTextFieldDelegate {
    public let unit: MeasureUnit
    public let range: ClosedRange<Double>
    public let step: Double
    /// 글자 단위로 친 길이를 바꿀 때 쓸 글자의 크기
    public var em: Double = 10
    private let presets: [Double]
    /// 칸 안 왼쪽에 적는 이름
    private let label: String?
    private let field = InnerField()
    private let change: @MainActor (Double) -> Void
    /// 비었으면 값이 섞였거나 모르는 것이다.
    public private(set) var value: Double?
    /// 칸이 스스로 적은 글. 사용자가 고쳤는지는 이것과 견주어 안다.
    private var shown = ""

    /// `presets`가 있으면 화살표 대신 고를 값을 펼친다.
    public init(
        _ name: String, unit: MeasureUnit, range: ClosedRange<Double>, step: Double = 1, presets: [Double] = [], label: String? = nil, width: CGFloat = 76,
        change: @escaping @MainActor (Double) -> Void
    ) {
        (self.unit, self.range, self.step, self.presets, self.label, self.change) = (unit, range, step, presets, label, change)
        super.init(frame: .zero)
        fixWidth(width)
        field.delegate = self
        field.setAccessibilityLabel(name)
        field.setAccessibilityHelp("위아래 화살표로 \(Measure.text(step, unit))씩 바꿉니다")
        addSubview(field)
        toolTip = name
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    public var input: NSTextField { field }

    public func show(_ value: Double?) {
        // 치는 중인 글은 덮지 않는다.
        guard field.currentEditor() == nil || field.stringValue == shown else { return }
        self.value = value
        write(value.map { Measure.text($0, unit) } ?? "")
    }

    private func write(_ text: String) {
        shown = text
        if field.stringValue != text { field.stringValue = text }
    }

    override func enabledChanged() { field.isEnabled = isEnabled }

    private var arrows: CGRect { CGRect(x: bounds.maxX - 17, y: 0, width: 17, height: bounds.height) }

    public override func layout() {
        super.layout()
        let left = label.map { ($0 as NSString).size(withAttributes: [.font: Typeface.label]).width.rounded(.up) + 8 } ?? 5
        field.frame = CGRect(x: left, y: 4, width: bounds.width - left - 18, height: 16)
    }

    public override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        let color = isEnabled ? Palette.secondaryText : Palette.disabledText
        if let label { (label as NSString).draw(at: NSPoint(x: 8, y: 5), withAttributes: [.font: Typeface.label, .foregroundColor: color]) }
        if presets.isEmpty {
            Chevron.draw(at: NSPoint(x: arrows.midX, y: 8), color: color, up: true)
            Chevron.draw(at: NSPoint(x: arrows.midX, y: 16), color: color)
        } else {
            Chevron.draw(at: NSPoint(x: arrows.midX, y: arrows.midY), color: color)
        }
    }

    public override func mouseDown(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        guard isEnabled, arrows.contains(point) else { return }
        if presets.isEmpty { move(point.y < arrows.midY ? 1 : -1) } else { openPresets() }
    }

    private func openPresets() {
        let menu = NSMenu()
        for preset in presets {
            let item = NSMenuItem(title: Measure.text(preset, unit), action: #selector(pick(_:)), keyEquivalent: "")
            item.target = self
            item.representedObject = preset
            item.state = preset == value ? .on : .off
            menu.addItem(item)
        }
        let current = menu.items.first { $0.state == .on }
        menu.popUp(positioning: current, at: NSPoint(x: 0, y: current == nil ? bounds.maxY + 2 : 0), in: self)
    }

    @objc private func pick(_ item: NSMenuItem) { (item.representedObject as? Double).map(set) }

    private func set(_ value: Double) {
        let value = min(max(value, range.lowerBound), range.upperBound)
        self.value = value
        write(Measure.text(value, unit))
        change(value)
    }

    private func move(_ steps: Double) { set((Measure.parse(field.stringValue, in: unit, em: em) ?? value ?? range.lowerBound) + steps * step) }

    /// 읽을 수 없는 글이면 알리고 앞의 값으로 되돌린다.
    private func commit() {
        // 보이는 글은 값을 반올림한 것이라, 손대지 않은 칸을 다시 읽으면 값이 조금 바뀐다.
        guard field.stringValue != shown else { return }
        guard let typed = Measure.parse(field.stringValue, in: unit, em: em) else {
            if !field.stringValue.isEmpty { NSSound.beep() }
            return write(value.map { Measure.text($0, unit) } ?? "")
        }
        set(typed)
    }

    public func controlTextDidEndEditing(_ notification: Notification) { commit() }

    public func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        switch selector {
        case #selector(NSResponder.moveUp(_:)): move(1)
        case #selector(NSResponder.moveDown(_:)): move(-1)
        default: return false
        }
        return true
    }
}
