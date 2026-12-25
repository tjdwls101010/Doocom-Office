import AppKit

@MainActor
enum FieldFrame {
    static func draw(in bounds: CGRect, isEnabled: Bool) {
        let shape = NSBezierPath(roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: Radius.control, yRadius: Radius.control)
        // 꺼진 칸은 바탕에 녹아들어 값을 넣을 수 없다는 것이 보인다.
        (isEnabled ? Palette.field : Palette.field.withAlphaComponent(0.4)).setFill()
        shape.fill()
        (isEnabled ? Palette.fieldBorder : Palette.hairline).setStroke()
        shape.stroke()
    }

    /// 고르는 칸의 글과 펼침 표시. `note`는 오른쪽에 작게 덧붙이는 말이다.
    static func drawChoice(_ text: String, isPlaceholder: Bool = false, note: String? = nil, in bounds: CGRect, isEnabled: Bool) {
        draw(in: bounds, isEnabled: isEnabled)
        let style = NSMutableParagraphStyle()
        style.lineBreakMode = .byTruncatingTail
        let color = !isEnabled ? Palette.disabledText : isPlaceholder ? Palette.placeholder : Palette.text
        var room = bounds.width - 26
        if let note {
            let own = NSAttributedString(string: note, attributes: [.font: Typeface.caption, .foregroundColor: isEnabled ? Palette.secondaryText : Palette.disabledText])
            room -= own.size().width + 6
            own.draw(at: NSPoint(x: 8 + room + 4, y: (bounds.height - own.size().height) / 2))
        }
        (text as NSString).draw(in: CGRect(x: 8, y: 4, width: room, height: 16), withAttributes: [.font: Typeface.body, .foregroundColor: color, .paragraphStyle: style])
        Chevron.draw(at: NSPoint(x: bounds.maxX - 10, y: bounds.midY), color: isEnabled ? Palette.secondaryText : Palette.disabledText)
    }
}

/// 값을 넣거나 고르는 칸의 공통된 테두리와 바탕
@MainActor
public class FieldBox: NSView {
    public var isEnabled = true { didSet { if isEnabled != oldValue { enabledChanged(); needsDisplay = true } } }
    func enabledChanged() {}

    public override var isFlipped: Bool { true }

    public override func draw(_ dirtyRect: NSRect) { FieldFrame.draw(in: bounds, isEnabled: isEnabled) }

    func fixWidth(_ width: CGFloat) {
        translatesAutoresizingMaskIntoConstraints = false
        setFrameSize(NSSize(width: width, height: Height.control))
        NSLayoutConstraint.activate([widthAnchor.constraint(equalToConstant: width), heightAnchor.constraint(equalToConstant: Height.control)])
    }
}

/// 칸 안의 글. 칸 바깥의 테두리에 초점 표시를 그린다.
@MainActor
final class InnerField: NSTextField {
    init(placeholder: String = "") {
        super.init(frame: .zero)
        placeholderAttributedString = Self.placeholder(placeholder)
        isBordered = false
        drawsBackground = false
        focusRingType = .default
        font = Typeface.body
        textColor = Palette.text
        lineBreakMode = .byTruncatingTail
        usesSingleLineMode = true
        cell?.isScrollable = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    /// 시스템은 꺼진 칸의 글을 거의 흐리지 않는다. 고르는 칸과 같은 색으로 맞춘다.
    override var isEnabled: Bool { didSet { textColor = isEnabled ? Palette.text : Palette.disabledText } }

    /// 안내 글은 넣은 값보다 뚜렷하게 옅어야 한다.
    static func placeholder(_ text: String) -> NSAttributedString { NSAttributedString(string: text, attributes: [.font: Typeface.body, .foregroundColor: Palette.placeholder]) }

    override func drawFocusRingMask() {
        guard let box = superview else { return super.drawFocusRingMask() }
        NSBezierPath(roundedRect: convert(box.bounds, from: box), xRadius: Radius.control, yRadius: Radius.control).fill()
    }
    override var focusRingMaskBounds: NSRect { superview.map { convert($0.bounds, from: $0) } ?? bounds }
}
